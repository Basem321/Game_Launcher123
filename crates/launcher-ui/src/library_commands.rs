use crate::agent_bridge::send_to_agent;
use crate::features::FeaturesConfig;
use crate::launcher_settings::LauncherSettings;
use radial_core::models::DetectedGame;
use radial_discovery::discover_and_deduplicate_with_diagnostics;
use radial_ipc::Request;
use radial_media::time::{format_iso_utc_ms, Clock, SystemClock};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

#[tauri::command]
pub async fn discover_games() -> Result<Vec<DetectedGame>, String> {
    tauri::async_runtime::spawn_blocking(discover_games_sync)
        .await
        .map_err(|err| err.to_string())
}

pub(crate) fn discover_games_sync() -> Vec<DetectedGame> {
    let hidden = read_id_list(&data_dir().join("hidden.json"));
    let (games, diagnostics) = discover_and_deduplicate_with_diagnostics();
    if !diagnostics.is_empty() {
        let log_dir = data_dir().join("Logs");
        if std::fs::create_dir_all(&log_dir).is_ok() {
            let log_path = log_dir.join("discovery.log");
            if std::fs::metadata(&log_path).is_ok_and(|metadata| metadata.len() > 1_048_576) {
                let backup = log_path.with_extension("log.1");
                let _ = std::fs::remove_file(&backup);
                let _ = std::fs::rename(&log_path, backup);
            }
            if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(log_path) {
                for diagnostic in diagnostics {
                    let _ = writeln!(log, "{} {}", format_iso_utc_ms(SystemClock.now_unix_ms()), diagnostic);
                }
            }
        }
    }
    games
        .into_iter()
        .filter(|game| !contains_id(&hidden, &game.unique_id))
        .collect()
}

#[tauri::command]
pub async fn load_startup_wheel() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(load_startup_wheel_sync)
        .await
        .map_err(|err| err.to_string())?
}

fn load_startup_wheel_sync() -> Result<serde_json::Value, String> {
    let target = std::env::var("RADIAL_LAUNCHER_STARTUP_TARGET").unwrap_or_default();
    if target.trim().is_empty() {
        let mut group = group_value("Games", "", "gamble", Vec::new());
        if let Some(object) = group.as_object_mut() {
            object.insert("accent".into(), serde_json::json!("#F33156"));
        }
        return Ok(group);
    }
    load_wheel_value(Path::new(target.trim()))
}

#[tauri::command]
pub async fn load_sub_wheel(name: String, source: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || load_sub_wheel_sync(name, source))
        .await
        .map_err(|err| err.to_string())?
}

fn load_sub_wheel_sync(name: String, source: String) -> Result<serde_json::Value, String> {
    let target = PathBuf::from(name.trim());
    if target.exists() {
        return load_wheel_value(&target);
    }
    let mut candidates = Vec::new();
    if let Some(base) = Path::new(source.trim()).parent() {
        candidates.push(base.join(target.join("radial.json")));
    }
    if let Some(documents) = dirs::document_dir() {
        candidates.push(
            documents
                .join("Game Groups")
                .join(&target)
                .join("radial.json"),
        );
    }
    for path in candidates {
        if path.is_file() {
            return load_wheel_value(&path);
        }
    }
    Err(format!("Could not find sub-wheel '{}'", name.trim()))
}

fn load_wheel_value(target: &Path) -> Result<serde_json::Value, String> {
    if !target.exists() {
        return Err(format!("Wheel target does not exist: {}", target.display()));
    }
    if target.is_dir() {
        let config = target.join("radial.json");
        if config.is_file() {
            return load_group_file(&config);
        }
        return load_folder_wheel(target);
    }
    if target
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return load_group_file(target);
    }
    let name = target
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("File");
    let path = target.to_string_lossy().into_owned();
    let mut open = manual_item(name, &path, "", "", "", "");
    if let Some(object) = open.as_object_mut() {
        object.insert("iconPath".into(), serde_json::json!(&path));
    }
    let explorer = Path::new(r"C:\Windows\explorer.exe")
        .to_string_lossy()
        .into_owned();
    let mut reveal = manual_item(
        "Show in Folder",
        &explorer,
        &format!("/select,\"{path}\""),
        r"C:\Windows",
        "",
        "",
    );
    if let Some(object) = reveal.as_object_mut() {
        object.insert("iconPath".into(), serde_json::json!(&path));
    }
    let mut group = group_value(name, &path, "", vec![open, reveal]);
    if let Some(object) = group.as_object_mut() {
        object.insert("iconPath".into(), serde_json::json!(path));
    }
    Ok(group)
}

fn load_group_file(path: &Path) -> Result<serde_json::Value, String> {
    let raw = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let root: serde_json::Value = serde_json::from_str(&raw).map_err(|error| error.to_string())?;
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let name = json_string(&root, &["group", "name"]).unwrap_or_else(|| {
        path.file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("Games")
            .to_owned()
    });
    let center = json_string(&root, &["center"]).unwrap_or_default();
    let items = json_value(&root, "items")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| group_item_value(item, base))
        .collect();
    let mut group = group_value(&name, &path.to_string_lossy(), &center, items);
    if let Some(object) = group.as_object_mut() {
        if let Some(accent) = json_string(&root, &["accent"]) {
            object.insert("accent".into(), serde_json::json!(accent));
        }
        if let Some(theme) = json_string(&root, &["theme"]) {
            object.insert("theme".into(), serde_json::json!(theme));
        }
        if let Some(icon) = json_string(&root, &["icon"]) {
            object.insert(
                "iconPath".into(),
                serde_json::json!(resolve_config_path(base, &icon)),
            );
        }
    }
    Ok(group)
}

fn group_item_value(item: &serde_json::Value, base: &Path) -> Option<serde_json::Value> {
    let raw_path = json_string(item, &["path"]).unwrap_or_default();
    let wheel = json_string(item, &["wheel"]).unwrap_or_default();
    if raw_path.trim().is_empty() && wheel.trim().is_empty() {
        return None;
    }
    let path = resolve_config_path(base, raw_path.trim());
    let label = json_string(item, &["label", "name"])
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            if !path.is_empty() {
                Path::new(&path)
                    .file_stem()
                    .and_then(|value| value.to_str())
                    .map(str::to_owned)
            } else {
                Some(wheel.clone())
            }
        })?;
    let working_dir =
        json_string(item, &["workingDir"]).map(|value| resolve_config_path(base, &value));
    let icon =
        json_string(item, &["icon", "iconPath"]).map(|value| resolve_config_path(base, &value));
    let exe = json_string(item, &["exePath"])
        .map(|value| resolve_config_path(base, &value))
        .unwrap_or_default();
    let steam_id = json_string(item, &["steamAppId"]).unwrap_or_default();
    let uid = json_string(item, &["uniqueId"]).unwrap_or_else(|| manual_id(&path, &label));
    let source = json_string(item, &["source"]).unwrap_or_else(|| "Manual".to_owned());
    let media_name = json_string(item, &["mediaLookupName"]).unwrap_or_else(|| label.clone());
    let mut result = manual_item(
        &label,
        &path,
        &json_string(item, &["args"]).unwrap_or_default(),
        &working_dir.unwrap_or_default(),
        &steam_id,
        &uid,
    );
    let directory_wheel = !path.is_empty() && Path::new(&path).is_dir() && wheel.is_empty();
    if let Some(object) = result.as_object_mut() {
        object.insert("Source".into(), serde_json::json!(source));
        object.insert(
            "iconPath".into(),
            serde_json::json!(icon.unwrap_or_default()),
        );
        object.insert(
            "ExePath".into(),
            serde_json::json!(if directory_wheel {
                String::new()
            } else if exe.is_empty() {
                path.clone()
            } else {
                exe
            }),
        );
        object.insert("RawName".into(), serde_json::json!(media_name));
        object.insert(
            "Wheel".into(),
            serde_json::json!(if directory_wheel { path.clone() } else { wheel }),
        );
        for (key, json_key) in [
            ("Date", "date"),
            ("Desc", "desc"),
            ("Universe", "universe"),
            ("Genre", "genre"),
        ] {
            if let Some(value) = json_value(item, json_key) {
                object.insert(key.into(), value.clone());
            }
        }
        if let Some(franchise) = json_value(item, "franchise").and_then(serde_json::Value::as_array)
        {
            let children = franchise
                .iter()
                .filter_map(|child| franchise_item_value(child, base))
                .collect::<Vec<_>>();
            object.insert("Franchise".into(), serde_json::json!(children));
        }
    }
    Some(result)
}

fn franchise_item_value(item: &serde_json::Value, base: &Path) -> Option<serde_json::Value> {
    let raw_path = json_string(item, &["path", "launchTarget"]).unwrap_or_default();
    let path = resolve_config_path(base, raw_path.trim());
    let exe_path = json_string(item, &["exePath"])
        .map(|value| resolve_config_path(base, &value))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| path.clone());
    let label = json_string(item, &["label", "name"])
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            Path::new(if exe_path.is_empty() {
                &path
            } else {
                &exe_path
            })
            .file_stem()
            .and_then(|value| value.to_str())
            .map(str::to_owned)
        })?;
    let args = json_string(item, &["args", "launchArgs"]).unwrap_or_default();
    let working_dir = json_string(item, &["workingDir", "installDir"])
        .map(|value| resolve_config_path(base, &value))
        .unwrap_or_default();
    let icon = json_string(item, &["icon", "iconPath"])
        .map(|value| resolve_config_path(base, &value))
        .unwrap_or_default();
    let unique_id = json_string(item, &["uniqueId"]).unwrap_or_else(|| manual_id(&path, &label));
    let source = json_string(item, &["source"]).unwrap_or_else(|| "Manual".to_owned());
    Some(serde_json::json!({
        "Label": label,
        "Name": label,
        "Path": path,
        "LaunchTarget": path,
        "Args": args,
        "LaunchArgs": args,
        "WorkingDir": working_dir,
        "InstallDir": working_dir,
        "ExePath": exe_path,
        "IconPath": icon,
        "SteamAppId": json_string(item, &["steamAppId"]).unwrap_or_default(),
        "UniqueId": unique_id,
        "Source": source,
        "Date": json_string(item, &["date"]).unwrap_or_default(),
        "Desc": json_string(item, &["desc"]).unwrap_or_default(),
        "Universe": json_string(item, &["universe"]).unwrap_or_default(),
        "Genre": json_string(item, &["genre"]).unwrap_or_default(),
    }))
}

fn load_folder_wheel(folder: &Path) -> Result<serde_json::Value, String> {
    let mut entries = std::fs::read_dir(folder)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.file_name().to_string_lossy().to_lowercase());
    let mut items = Vec::new();
    for entry in entries {
        let path = entry.path();
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if is_hidden_or_system(&metadata) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if metadata.is_dir() {
            let full = path.to_string_lossy().into_owned();
            let mut item = manual_item(&name, &full, "", "", "", "");
            if let Some(object) = item.as_object_mut() {
                object.insert("Wheel".into(), serde_json::json!(full));
                object.insert("ExePath".into(), serde_json::json!(""));
            }
            items.push(item);
        } else if path.extension().is_some_and(|ext| {
            ["exe", "lnk", "url", "bat", "cmd", "msc"]
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        }) {
            let full = path.to_string_lossy().into_owned();
            let label = path
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or(&name);
            items.push(manual_item(label, &full, "", "", "", ""));
        }
    }
    let name = folder
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("Folder");
    let mut group = group_value(name, &folder.to_string_lossy(), "", items);
    if let Some(object) = group.as_object_mut() {
        object.insert(
            "iconPath".into(),
            serde_json::json!(folder.to_string_lossy().into_owned()),
        );
    }
    Ok(group)
}

fn manual_item(
    name: &str,
    path: &str,
    args: &str,
    working_dir: &str,
    steam_id: &str,
    uid: &str,
) -> serde_json::Value {
    let unique_id = if uid.trim().is_empty() {
        manual_id(path, name)
    } else {
        uid.trim().to_owned()
    };
    serde_json::json!({
        "Name": name,
        "Source": "Manual",
        "LaunchTarget": path,
        "LaunchArgs": args,
        "InstallDir": working_dir,
        "ExePath": path,
        "SteamAppId": steam_id,
        "UniqueId": unique_id,
        "RawName": name
    })
}

fn group_value(
    name: &str,
    source: &str,
    center: &str,
    items: Vec<serde_json::Value>,
) -> serde_json::Value {
    serde_json::json!({
        "name": name,
        "source": source,
        "center": center,
        "accent": "#FF7A2E",
        "theme": "neon",
        "iconPath": "",
        "items": items
    })
}

fn manual_id(path: &str, name: &str) -> String {
    let basis = if path.trim().is_empty() { name } else { path };
    let slug = basis
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect::<String>();
    format!("Manual_{}", if slug.is_empty() { "Game" } else { &slug })
}

fn json_value<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    value
        .as_object()?
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value)
}

fn json_string(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        json_value(value, key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    })
}

fn resolve_config_path(base: &Path, value: &str) -> String {
    if value.is_empty() || is_shell_target(value) || Path::new(value).is_absolute() {
        value.to_owned()
    } else {
        base.join(value).to_string_lossy().into_owned()
    }
}

#[cfg(windows)]
fn is_hidden_or_system(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & 0x6 != 0
}

#[cfg(not(windows))]
fn is_hidden_or_system(_: &std::fs::Metadata) -> bool {
    false
}

#[tauri::command]
pub async fn launch_game(
    launch_target: String,
    launch_args: String,
    exe_path: String,
    working_dir: String,
    name: String,
    unique_id: String,
    steam_app_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        launch_game_sync(
            launch_target,
            launch_args,
            exe_path,
            working_dir,
            name,
            unique_id,
            steam_app_id,
        )
    })
    .await
    .map_err(|err| err.to_string())?
}

fn launch_game_sync(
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

fn resolve_guard_exe_path(exe_path: &str, launch_target: &str, unique_id: &str) -> String {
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
pub async fn get_pinned_ids() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(|| read_id_list(&data_dir().join("pins.json")))
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn toggle_pin(unique_id: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || toggle_pin_sync(unique_id))
        .await
        .map_err(|err| err.to_string())?
}

fn toggle_pin_sync(unique_id: String) -> Result<bool, String> {
    if unique_id.trim().is_empty() {
        return Err("game ID is empty".to_owned());
    }
    let path = data_dir().join("pins.json");
    let mut ids = read_id_list(&path);
    let pinned = if let Some(index) = ids
        .iter()
        .position(|id| id.eq_ignore_ascii_case(&unique_id))
    {
        ids.remove(index);
        false
    } else {
        ids.push(unique_id);
        true
    };
    write_json_file(&path, &ids)?;
    Ok(pinned)
}

#[tauri::command]
pub async fn hide_game(unique_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || hide_game_sync(unique_id))
        .await
        .map_err(|err| err.to_string())?
}

fn hide_game_sync(unique_id: String) -> Result<(), String> {
    if unique_id.trim().is_empty() {
        return Err("game ID is empty".to_owned());
    }
    let path = data_dir().join("hidden.json");
    let mut ids = read_id_list(&path);
    if !contains_id(&ids, &unique_id) {
        ids.push(unique_id);
        write_json_file(&path, &ids)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn open_game_location(launch_target: String, exe_path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || open_game_location_sync(launch_target, exe_path))
        .await
        .map_err(|err| err.to_string())?
}

fn open_game_location_sync(launch_target: String, exe_path: String) -> Result<(), String> {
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
    let mut explorer = Command::new("explorer.exe");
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
pub async fn get_play_history() -> Result<HashMap<String, serde_json::Value>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        read_json_file(&data_dir().join("launch_history.json")).unwrap_or_default()
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn get_imported_playtime() -> Result<HashMap<String, f64>, String> {
    tauri::async_runtime::spawn_blocking(get_imported_playtime_sync)
        .await
        .map_err(|err| err.to_string())
}

fn get_imported_playtime_sync() -> HashMap<String, f64> {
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
pub async fn get_local_game_art(label: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || get_local_game_art_sync(label))
        .await
        .map_err(|err| err.to_string())
}

fn get_local_game_art_sync(label: String) -> Option<String> {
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

fn resolve_target(requested: &str) -> String {
    let path = PathBuf::from(requested);
    if !path.is_dir() {
        return requested.to_owned();
    }
    find_executable(&path).unwrap_or_else(|| requested.to_owned())
}

fn find_executable(dir: &Path) -> Option<String> {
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

fn is_shell_target(target: &str) -> bool {
    let value = target.to_ascii_lowercase();
    [
        "steam:",
        "com.epicgames.launcher:",
        "uplay:",
        "battlenet:",
        "origin:",
        "goggalaxy:",
        "shell:appsfolder",
        "http://",
        "https://",
    ]
    .iter()
    .any(|prefix| value.starts_with(prefix))
        || value.contains("://")
}

fn data_dir() -> PathBuf {
    FeaturesConfig::resolve_data_dir()
}

fn read_id_list(path: &Path) -> Vec<String> {
    read_json_file(path).unwrap_or_default()
}

fn contains_id(ids: &[String], id: &str) -> bool {
    ids.iter().any(|value| value.eq_ignore_ascii_case(id))
}

fn read_json_file<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
}

fn write_json_file<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let json = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    std::fs::write(path, json).map_err(|error| error.to_string())
}

fn record_launch_history(unique_id: &str) {
    let path = data_dir().join("launch_history.json");
    let mut history: HashMap<String, serde_json::Value> = read_json_file(&path).unwrap_or_default();
    let entry = history.entry(unique_id.to_owned()).or_insert_with(|| {
        serde_json::json!({
            "uniqueId": unique_id,
            "lastLaunchedUtc": null,
            "launchCount": 0,
            "minutes": 0.0
        })
    });
    let Some(object) = entry.as_object_mut() else {
        return;
    };
    object.insert("uniqueId".to_owned(), serde_json::json!(unique_id));
    object.insert(
        "lastLaunchedUtc".to_owned(),
        serde_json::json!(format_iso_utc_ms(SystemClock.now_unix_ms())),
    );
    let count = object
        .get("launchCount")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    object.insert(
        "launchCount".to_owned(),
        serde_json::json!(count.saturating_add(1)),
    );
    object
        .entry("minutes".to_owned())
        .or_insert(serde_json::json!(0.0));
    let _ = write_json_file(&path, &history);
}

fn record_group_launch(label: &str) {
    let label = label.trim();
    let Some(groups_dir) = dirs::document_dir().map(|path| path.join("Game Groups")) else {
        return;
    };
    if label.is_empty() {
        return;
    }
    let path = groups_dir.join("_launches.json");
    let mut root = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    update_group_launch_log(
        &mut root,
        label,
        &chrono::Local::now().format("%Y-%m").to_string(),
    );
    if std::fs::create_dir_all(&groups_dir).is_err() {
        return;
    }
    if let Ok(json) = serde_json::to_string(&root) {
        let _ = std::fs::write(path, json);
    }
}

fn update_group_launch_log(root: &mut serde_json::Value, label: &str, month: &str) {
    if label.trim().is_empty() {
        return;
    }
    let Some(object) = root.as_object_mut() else {
        return;
    };
    let key = label.to_lowercase();
    let counts = object
        .entry("counts")
        .or_insert_with(|| serde_json::json!({}));
    if !counts.is_object() {
        *counts = serde_json::json!({});
    }
    if let Some(counts) = counts.as_object_mut() {
        let count = counts
            .get(&key)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);
        counts.insert(key, serde_json::json!(count + 1.0));
    }
    let months = object
        .entry("months")
        .or_insert_with(|| serde_json::json!({}));
    if !months.is_object() {
        *months = serde_json::json!({});
    }
    if let Some(months) = months.as_object_mut() {
        let count = months
            .get(month)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);
        months.insert(month.to_owned(), serde_json::json!(count + 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_radial_json_maps_csharp_fields_and_relative_paths() {
        let root = std::env::temp_dir().join(format!(
            "radiallauncher-custom-wheel-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("radial.json");
        std::fs::write(
            &file,
            r#"{
                "group":"Action & Combat",
                "center":"back",
                "items":[{
                    "label":"Sample Game",
                    "path":"bin\\sample.exe",
                    "args":"-windowed",
                    "workingDir":"bin",
                    "steamAppId":"1234",
                    "uniqueId":"Manual_Sample",
                    "date":"2020"
                }]
            }"#,
        )
        .unwrap();

        let wheel = load_group_file(&file).unwrap();
        let item = &wheel["items"][0];
        assert_eq!(wheel["name"], "Action & Combat");
        assert_eq!(wheel["center"], "back");
        assert_eq!(item["Name"], "Sample Game");
        assert_eq!(
            item["LaunchTarget"],
            root.join("bin")
                .join("sample.exe")
                .to_string_lossy()
                .as_ref()
        );
        assert_eq!(item["LaunchArgs"], "-windowed");
        assert_eq!(
            item["InstallDir"],
            root.join("bin").to_string_lossy().as_ref()
        );
        assert_eq!(item["SteamAppId"], "1234");
        assert_eq!(item["UniqueId"], "Manual_Sample");
        assert_eq!(item["Date"], "2020");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn radial_wheel_reference_without_path_is_retained_for_subwheel_navigation() {
        let item = serde_json::json!({ "label": "Action", "wheel": "Action & Combat" });
        let mapped = group_item_value(&item, Path::new("C:\\Game Groups\\Games")).unwrap();
        assert_eq!(mapped["Name"], "Action");
        assert_eq!(mapped["Wheel"], "Action & Combat");
        assert_eq!(mapped["LaunchTarget"], "");
    }

    #[test]
    fn franchise_children_keep_csharp_fields_and_resolve_relative_launch_paths() {
        let base = Path::new(r"C:\Game Groups\Action");
        let parent = serde_json::json!({
            "label": "Series Root",
            "path": "root.exe",
            "franchise": [{
                "label": "Series Entry",
                "path": "entries\\entry.exe",
                "args": "-safe",
                "workingDir": "entries",
                "icon": "entries\\cover.jpg",
                "date": "2020"
            }]
        });
        let mapped = group_item_value(&parent, base).unwrap();
        let child = &mapped["Franchise"][0];
        assert_eq!(child["Label"], "Series Entry");
        assert_eq!(
            child["LaunchTarget"],
            r"C:\Game Groups\Action\entries\entry.exe"
        );
        assert_eq!(child["LaunchArgs"], "-safe");
        assert_eq!(child["InstallDir"], r"C:\Game Groups\Action\entries");
        assert_eq!(
            child["IconPath"],
            r"C:\Game Groups\Action\entries\cover.jpg"
        );
        assert_eq!(child["Date"], "2020");
    }

    #[test]
    fn group_launch_log_preserves_and_increments_the_csharp_schema() {
        let mut log = serde_json::json!({
            "counts": { "game one": 2 },
            "months": { "2026-12": 4 },
            "other": "preserved"
        });
        update_group_launch_log(&mut log, "Game One", "2026-12");
        update_group_launch_log(&mut log, "Game Two", "2026-12");
        assert_eq!(log["counts"]["game one"], 3.0);
        assert_eq!(log["counts"]["game two"], 1.0);
        assert_eq!(log["months"]["2026-12"], 6.0);
        assert_eq!(log["other"], "preserved");
    }
}
