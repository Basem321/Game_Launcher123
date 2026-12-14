// Backend-owned trusted game records for launch binding (BUG-087).
// Sources: library.json discovery cache, games.json manual registry,
// Documents\Game Groups radial.json wheel configs, startup wheel.
use super::library_wheel::{load_group_file, load_wheel_value};
use radial_core::models::DetectedGame;
use std::path::Path;

/// One backend-owned game record a launch may bind to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TrustedRecord {
    pub unique_id: String,
    pub name: String,
    pub source: String,
    pub launch_target: String,
    pub exe_path: String,
    pub launch_args: String,
    pub working_dir: String,
    pub install_dir: String,
    pub steam_app_id: String,
}

impl TrustedRecord {
    pub(super) fn from_detected(game: &DetectedGame) -> Self {
        Self {
            unique_id: game.unique_id.clone(),
            name: game.name.clone(),
            source: game.source.clone(),
            launch_target: game.launch_target.clone(),
            exe_path: game.exe_path.clone(),
            launch_args: game.launch_args.clone(),
            working_dir: String::new(),
            install_dir: game.install_dir.clone(),
            steam_app_id: game.steam_app_id.clone(),
        }
    }

    fn from_wheel_item(value: &serde_json::Value) -> Option<Self> {
        let unique_id = json_string_ci(value, &["UniqueId"])?;
        if unique_id.trim().is_empty() {
            return None;
        }
        Some(Self {
            unique_id,
            name: json_string_ci(value, &["Name", "Label"]).unwrap_or_default(),
            source: json_string_ci(value, &["Source"]).unwrap_or_else(|| "Manual".to_owned()),
            launch_target: json_string_ci(value, &["LaunchTarget", "Path"]).unwrap_or_default(),
            exe_path: json_string_ci(value, &["ExePath"]).unwrap_or_default(),
            launch_args: json_string_ci(value, &["LaunchArgs", "Args"]).unwrap_or_default(),
            working_dir: json_string_ci(value, &["WorkingDir"]).unwrap_or_default(),
            install_dir: json_string_ci(value, &["InstallDir"]).unwrap_or_default(),
            steam_app_id: json_string_ci(value, &["SteamAppId"]).unwrap_or_default(),
        })
    }
}

fn json_string_ci(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    let object = value.as_object()?;
    keys.iter().find_map(|key| {
        object
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .and_then(|(_, v)| v.as_str())
            .map(str::to_owned)
    })
}

fn detected_games_from_value(value: &serde_json::Value) -> Vec<DetectedGame> {
    let items: Vec<serde_json::Value> = match value {
        serde_json::Value::Array(items) => items.clone(),
        serde_json::Value::Object(_) => value
            .as_object()
            .and_then(|o| {
                o.iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("games"))
                    .and_then(|(_, v)| v.as_array())
            })
            .cloned()
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    items
        .iter()
        .filter_map(|item| serde_json::from_value::<DetectedGame>(item.clone()).ok())
        .collect()
}

/// `library.json` v2 cache (discovery-written). Tolerant of the
/// wrapped `{schema, games}` and bare-array shapes.
pub(super) fn records_from_library_cache(path: &Path) -> Vec<TrustedRecord> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    detected_games_from_value(&value)
        .iter()
        .map(TrustedRecord::from_detected)
        .collect()
}

/// `games.json` manual registry â€” the explicit trusted registration
/// mechanism the ManualProvider already reads. A hand-written entry
/// claiming an official store source is forced to Manual, mirroring
/// the provider (BUG-083).
pub(super) fn records_from_manual_registry(path: &Path) -> Vec<TrustedRecord> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    detected_games_from_value(&value)
        .iter()
        .map(|game| {
            let mut record = TrustedRecord::from_detected(game);
            record.source = "Manual".to_owned();
            record
        })
        .collect()
}

fn collect_wheel_items(value: &serde_json::Value, out: &mut Vec<TrustedRecord>) {
    match value {
        serde_json::Value::Array(items) => {
            for item in items {
                collect_wheel_items(item, out);
            }
        }
        serde_json::Value::Object(_) => {
            if let Some(record) = TrustedRecord::from_wheel_item(value) {
                out.push(record);
            }
            for key in ["items", "Franchise"] {
                if let Some(child) = value
                    .as_object()
                    .and_then(|o| o.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
                    .map(|(_, v)| v.clone())
                {
                    collect_wheel_items(&child, out);
                }
            }
        }
        _ => {}
    }
}

/// Wheel-config records: every `radial.json` under
/// Documents\Game Groups (parsed by the same backend loaders the
/// frontend wheel rendering uses), plus the startup-target wheel.
pub(super) fn wheel_records() -> Vec<TrustedRecord> {
    let mut records = Vec::new();
    if let Some(documents) = dirs::document_dir() {
        let root = documents.join("Game Groups");
        let mut stack = vec![root];
        let mut files_seen = 0usize;
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("radial.json"))
                {
                    files_seen += 1;
                    if files_seen > 200 {
                        break;
                    }
                    if let Ok(group) = load_group_file(&path) {
                        collect_wheel_items(&group, &mut records);
                    }
                }
            }
        }
    }
    let startup_target = std::env::var("RADIAL_LAUNCHER_STARTUP_TARGET").unwrap_or_default();
    if !startup_target.trim().is_empty() {
        if let Ok(group) = load_wheel_value(Path::new(startup_target.trim())) {
            collect_wheel_items(&group, &mut records);
        }
    }
    records
}

/// All backend-owned records from the persistent trusted stores.
/// Order matters only for duplicate ids (first match wins):
/// discovery cache, manual registry, wheel configs.
pub(super) fn trusted_records() -> Vec<TrustedRecord> {
    let data_dir = super::data_dir();
    let mut records = records_from_library_cache(&data_dir.join("library.json"));
    records.extend(records_from_manual_registry(&data_dir.join("games.json")));
    records.extend(wheel_records());
    records
}
