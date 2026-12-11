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
    _launch_target: String,
    _launch_args: String,
    _exe_path: String,
    _working_dir: String,
    name: String,
    unique_id: String,
    steam_app_id: String,
) -> Result<(), String> {
    // BUG-087 (backend binding): the frontend-supplied target, args,
    // exe path and working directory are untrusted and IGNORED. The
    // launch is re-derived from a backend-owned trusted record
    // matched by game id (see trusted_launch.rs); an arbitrary
    // existing .exe path is not launchable, and a malicious working
    // directory never reaches ShellExecute.
    let record = lookup_trusted_record(&unique_id, &steam_app_id, &[]).ok_or_else(|| {
        "This game is not a registered or discovered game; refusing to launch an arbitrary path"
            .to_owned()
    })?;
    let resolved = super::trusted_launch::resolve_from_record(&record)?;
    let display_name = if resolved.name.trim().is_empty() {
        name.clone()
    } else {
        resolved.name.clone()
    };
    let target = resolved.target.clone();

    let target_wide: Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
    let args_wide: Vec<u16> = resolved.args.encode_utf16().chain(Some(0)).collect();
    let working_dir = resolved
        .working_dir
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
            "Failed to launch {display_name} (ShellExecute error {})",
            shell_result
        ));
    }

    if !resolved.unique_id.trim().is_empty() {
        record_launch_history(&resolved.unique_id);
    }
    record_group_launch(&display_name);

    let resolved_exe = resolved.guard_exe.clone();
    if FeaturesConfig::load_from(&FeaturesConfig::default_path()).playtime_lastplayed {
        crate::playtime::track_launched_game(display_name.clone(), resolved_exe.clone());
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

/// Resolve a trusted record by game id (Steam AppID fallback),
/// then by exact recorded-path equality for legacy callers. On a
/// persistent-store miss, run one fresh discovery pass — the
/// providers (Steam/Epic/Ubisoft/GOG/Battle.net/… and the manual
/// registry) are backend-owned trust anchors, so their output may
/// bind a launch the caches have not caught up with yet.
fn lookup_trusted_record(
    unique_id: &str,
    steam_app_id: &str,
    path_hints: &[&str],
) -> Option<super::trusted_records::TrustedRecord> {
    use super::trusted_launch::{find_record, find_record_by_path};
    use super::trusted_records::{trusted_records, TrustedRecord};
    fn search(
        records: &[TrustedRecord],
        unique_id: &str,
        steam_app_id: &str,
        path_hints: &[&str],
    ) -> Option<TrustedRecord> {
        if let Some(record) = find_record(records, unique_id, steam_app_id) {
            return Some(record);
        }
        for hint in path_hints {
            if let Some(record) = find_record_by_path(records, hint) {
                return Some(record);
            }
        }
        None
    }
    if let Some(record) = search(&trusted_records(), unique_id, steam_app_id, path_hints) {
        return Some(record);
    }
    if unique_id.trim().is_empty()
        && steam_app_id.trim().is_empty()
        && path_hints.iter().all(|h| h.trim().is_empty())
    {
        return None;
    }
    let fresh: Vec<TrustedRecord> = discover_games_sync()
        .iter()
        .map(TrustedRecord::from_detected)
        .collect();
    search(&fresh, unique_id, steam_app_id, path_hints)
}

#[tauri::command]

pub(super) fn open_game_location_sync(
    launch_target: String,
    exe_path: String,
    unique_id: String,
) -> Result<(), String> {
    // BUG-087/088 (backend binding): the location comes from the
    // trusted record for this game id — frontend path strings may
    // only *select* a record by exact recorded-path equality, never
    // name an arbitrary file or folder to reveal.
    let record =
        lookup_trusted_record(&unique_id, "", &[exe_path.as_str(), launch_target.as_str()])
            .ok_or_else(|| "That game is not in the registered library".to_owned())?;
    let target = if !record.exe_path.trim().is_empty() {
        record.exe_path.trim().to_owned()
    } else {
        record.launch_target.trim().to_owned()
    };
    let path = if Path::new(&target).is_file() {
        PathBuf::from(&target)
    } else if !record.install_dir.trim().is_empty() && Path::new(record.install_dir.trim()).is_dir()
    {
        PathBuf::from(record.install_dir.trim())
    } else {
        PathBuf::from(&target)
    };
    if !path.exists() {
        return Err("The game file or folder no longer exists".to_owned());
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
