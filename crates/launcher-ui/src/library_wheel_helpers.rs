use super::library_wheel::is_shell_target;
use std::path::Path;

pub(super) fn franchise_item_value(
    item: &serde_json::Value,
    base: &Path,
) -> Option<serde_json::Value> {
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

pub(super) fn load_folder_wheel(folder: &Path) -> Result<serde_json::Value, String> {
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

pub(super) fn manual_item(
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

pub(super) fn group_value(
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

pub(super) fn manual_id(path: &str, name: &str) -> String {
    let basis = if path.trim().is_empty() { name } else { path };
    let slug = basis
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect::<String>();
    format!("Manual_{}", if slug.is_empty() { "Game" } else { &slug })
}

pub(super) fn json_value<'a>(
    value: &'a serde_json::Value,
    key: &str,
) -> Option<&'a serde_json::Value> {
    value
        .as_object()?
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value)
}

pub(super) fn json_string(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        json_value(value, key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    })
}

pub(super) fn resolve_config_path(base: &Path, value: &str) -> String {
    if value.is_empty() || is_shell_target(value) || Path::new(value).is_absolute() {
        value.to_owned()
    } else {
        base.join(value).to_string_lossy().into_owned()
    }
}

#[cfg(windows)]
pub(super) fn is_hidden_or_system(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & 0x6 != 0
}

#[cfg(not(windows))]
pub(super) fn is_hidden_or_system(_: &std::fs::Metadata) -> bool {
    false
}

/// The launcher must never discover ITSELF as a game: Setup installs its
/// binaries under `%ProgramFiles%\RadialGuard` and drops a Start Menu
/// shortcut there. Delegates to the shared pure helper in `radial-core`.
pub(super) fn is_own_launcher_entry(game: &radial_core::models::DetectedGame) -> bool {
    radial_core::naming::is_own_launcher_entry(
        &game.name,
        &game.install_dir,
        &game.exe_path,
        &game.launch_target,
    )
}

/// Replace placeholder `appid_<n>` names (e.g. `appid_17520`) with the
/// resolved metadata title (e.g. `Synergy`) or clean install folder name.
pub(crate) fn resolve_placeholder_display_name(
    mut game: radial_core::models::DetectedGame,
    cache: &std::collections::HashMap<String, radial_media::models::MediaResult>,
) -> radial_core::models::DetectedGame {
    if !radial_core::naming::is_placeholder_appid_title(&game.name) {
        return game;
    }
    if let Some(title) = cache
        .get(&game.unique_id)
        .map(|e| e.title.trim())
        .filter(|t| !t.is_empty() && !radial_core::naming::is_placeholder_appid_title(t))
    {
        game.name = title.to_owned();
        return game;
    }
    if let Some(leaf) = Path::new(&game.install_dir)
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        game.name = leaf.to_owned();
    }
    game
}
