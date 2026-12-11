use super::library_history::{record_group_launch, record_launch_history};
use super::{data_dir, discover_games_sync};
use crate::agent_bridge::send_to_agent;
use crate::features::FeaturesConfig;
use crate::launcher_settings::LauncherSettings;
use radial_ipc::Request;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn launch_game_sync(
    launch_target: String,
    launch_args: String,
    exe_path: String,
    working_dir: String,
    name: String,
    unique_id: String,
    steam_app_id: String,
) -> Result<(), String> {
    let requested = if launch_target.trim().is_empty() {
        exe_path.trim()
    } else {
        launch_target.trim()
    };
    let mut target = resolve_target(requested);
    if !Path::new(&target).exists() && !is_shell_target(&target) {
        let app_id = steam_app_id.trim();
        if !app_id.is_empty() && app_id != "480" && app_id.parse::<u64>().is_ok_and(|id| id > 0) {
            target = format!("steam://rungameid/{app_id}");
        } else {
            return Err(format!("Could not find a valid launch target for {name}"));
        }
    }
    // BUG-087: backend-side validation â€” frontend input is untrusted.
    // Files must be exe/lnk; URIs must match the store allowlist shapes.
    if Path::new(&target).exists() {
        crate::launch_target::validate_file_target(Path::new(&target))?;
    } else {
        crate::launch_target::validate_shell_target(&target)?;
    }

    let target_wide: Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
    let args_wide: Vec<u16> = launch_args.trim().encode_utf16().chain(Some(0)).collect();
    let working_path = if working_dir.trim().is_empty() {
        PathBuf::from(&exe_path).parent().map(Path::to_path_buf)
    } else {
        Some(PathBuf::from(working_dir.trim()))
    };
    let working_dir = working_path
        .as_deref()
        .and_then(Path::to_str)
        .map(|path| path.encode_utf16().chain(Some(0)).collect::<Vec<_>>());
    let operation: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
    let result = unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            windows::core::PCWSTR(operation.as_ptr()),
            windows::core::PCWSTR(target_wide.as_ptr()),
            windows::core::PCWSTR(args_wide.as_ptr()),
            working_dir
                .as_ref()
                .map_or(windows::core::PCWSTR::null(), |path| {
                    windows::core::PCWSTR(path.as_ptr())
                }),
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        )
    };
    let shell_result = result.0 as isize;
    if shell_result <= 32 {
        return Err(format!(
            "Failed to launch {name} (ShellExecute error {})",
            shell_result
        ));
    }

    if !unique_id.trim().is_empty() {
        record_launch_history(&unique_id);
    }
    record_group_launch(&name);

    let resolved_exe = resolve_guard_exe_path(&exe_path, &launch_target, &unique_id);
    if FeaturesConfig::load_from(&FeaturesConfig::default_path()).playtime_lastplayed {
        crate::playtime::track_launched_game(name.clone(), resolved_exe.clone());
    }

    let hint = PathBuf::from(resolved_exe.trim())
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| name.to_ascii_lowercase().ends_with(".exe"))
        .unwrap_or("")
        .to_owned();
    if !hint.is_empty() && LauncherSettings::load(&data_dir()).game_guard_enabled {
        let profile = crate::guard_commands::load_guard_profile_sync();
        std::thread::spawn(move || {
            if let Err(err) = send_to_agent(Request::GameStarted {
                exe_hint: hint,
                profile,
            }) {
                eprintln!("Guard GameStarted notification failed: {err}");
            }
        });
    }
    Ok(())
}

pub(super) fn resolve_guard_exe_path(
    exe_path: &str,
    launch_target: &str,
    unique_id: &str,
) -> String {
    if !exe_path.trim().is_empty() {
        return exe_path.trim().to_owned();
    }
    if launch_target.trim().to_ascii_lowercase().ends_with(".exe") {
        return launch_target.trim().to_owned();
    }
    if !unique_id.trim().is_empty() {
        if let Some(found) = discover_games_sync()
            .into_iter()
            .find(|g| g.unique_id.eq_ignore_ascii_case(unique_id.trim()))
        {
            if !found.exe_path.trim().is_empty() {
                return found.exe_path;
            }
        }
    }
    String::new()
}

#[tauri::command]

pub(super) fn open_game_location_sync(
    launch_target: String,
    exe_path: String,
) -> Result<(), String> {
    let target = if exe_path.trim().is_empty() {
        launch_target.trim()
    } else {
        exe_path.trim()
    };
    if target.is_empty() {
        return Err("No file location is available".to_owned());
    }
    let path = PathBuf::from(target);
    if !path.exists() {
        return Err("The game file or folder no longer exists".to_owned());
    }
    // BUG-088: only game exe/lnk files or paths inside discovered game
    // install roots may be opened â€” never arbitrary directories.
    let roots = crate::launch_target::library_install_roots();
    if !crate::launch_target::open_location_allowed(&path, &roots) {
        return Err("That location is not inside a known game folder".to_owned());
    }
    let mut explorer = Command::new(crate::launch_target::explorer_exe_path());
    if path.is_file() {
        explorer.arg(format!("/select,{}", path.display()));
    } else {
        explorer.arg(path);
    }
    explorer
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[tauri::command]

pub(super) fn get_imported_playtime_sync() -> HashMap<String, f64> {
    let Some(groups_dir) = dirs::document_dir().map(|path| path.join("Game Groups")) else {
        return HashMap::new();
    };
    let Ok(raw) = std::fs::read_to_string(groups_dir.join("_playtime.json")) else {
        return HashMap::new();
    };
    let Ok(values) = serde_json::from_str::<HashMap<String, serde_json::Value>>(&raw) else {
        return HashMap::new();
    };
    values
        .into_iter()
        .filter_map(|(name, value)| {
            let minutes = value.as_f64()?;
            (minutes.is_finite() && minutes > 0.0).then_some((name, minutes))
        })
        .collect()
}

#[tauri::command]

pub(super) fn get_local_game_art_sync(label: String) -> Option<String> {
    let label = label.trim();
    if label.is_empty() {
        return None;
    }
    let safe = label
        .chars()
        .map(|ch| if "\\/:*?\"<>|".contains(ch) { ' ' } else { ch })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let path = dirs::document_dir()?
        .join("Game Groups")
        .join("Art")
        .join(format!("{safe}.jpg"));
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

pub(super) fn resolve_target(requested: &str) -> String {
    let path = PathBuf::from(requested);
    if !path.is_dir() {
        return requested.to_owned();
    }
    find_executable(&path).unwrap_or_else(|| requested.to_owned())
}

pub(super) fn find_executable(dir: &Path) -> Option<String> {
    let is_helper = |path: &Path| {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        [
            "unins",
            "crash",
            "report",
            "setup",
            "installer",
            "touchup",
            "cleanup",
            "update",
            "patch",
            "redist",
            "dxsetup",
            "vcredist",
            "easyanticheat",
            "battleye",
            "helper",
            "agent",
        ]
        .iter()
        .any(|part| name.contains(part))
    };
    let entries = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .collect::<Vec<_>>();
    for entry in &entries {
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            && !is_helper(&path)
        {
            return path.to_str().map(str::to_owned);
        }
    }
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            if let Ok(children) = std::fs::read_dir(path) {
                for child in children.filter_map(Result::ok) {
                    let exe = child.path();
                    if exe.is_file()
                        && exe
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                        && !is_helper(&exe)
                    {
                        return exe.to_str().map(str::to_owned);
                    }
                }
            }
        }
    }
    None
}

pub(super) use crate::launch_target::is_shell_target;
