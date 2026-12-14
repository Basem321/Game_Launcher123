use super::library_launch::is_shell_target as launch_is_shell_target;
use super::library_wheel_helpers::{
    franchise_item_value, group_value, json_string, json_value, load_folder_wheel, manual_id,
    manual_item, resolve_config_path,
};
use std::path::{Path, PathBuf};

pub(super) fn is_shell_target(target: &str) -> bool {
    launch_is_shell_target(target)
}

pub(super) fn load_startup_wheel_sync() -> Result<serde_json::Value, String> {
    let target = std::env::var("RADIAL_LAUNCHER_STARTUP_TARGET").unwrap_or_default();
    if target.trim().is_empty() {
        let mut group = group_value("Games", "", "gamble", Vec::new());
        if let Some(object) = group.as_object_mut() {
            object.insert("accent".into(), serde_json::json!("#E11D48"));
        }
        return Ok(group);
    }
    load_wheel_value(Path::new(target.trim()))
}

#[tauri::command]

pub(super) fn load_sub_wheel_sync(
    name: String,
    source: String,
) -> Result<serde_json::Value, String> {
    let target = PathBuf::from(name.trim());
    // BUG-088: a frontend-supplied name must resolve inside a known
    // wheel base (the source file's folder or Documents\Game Groups).
    // Absolute paths and `..` escapes outside those bases are refused;
    // an absolute target previously replaced the base via Path::join.
    if target.is_absolute() {
        let mut bases: Vec<PathBuf> = Vec::new();
        if let Some(base) = Path::new(source.trim()).parent() {
            bases.push(base.to_path_buf());
        }
        if let Some(documents) = dirs::document_dir() {
            bases.push(documents.join("Game Groups"));
        }
        if !wheel_path_allowed(&target, &bases) {
            return Err("Sub-wheel path is outside the known wheel folders".to_owned());
        }
        return load_wheel_value(&target);
    }
    if target
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Sub-wheel name must not contain '..'".to_owned());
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

/// Canonical-prefix membership used by `load_sub_wheel_sync` (BUG-088).
fn wheel_path_allowed(path: &Path, bases: &[PathBuf]) -> bool {
    let Ok(canonical) = path.canonicalize() else {
        return false;
    };
    bases.iter().any(|base| {
        base.canonicalize()
            .map(|root| canonical.starts_with(&root))
            .unwrap_or(false)
    })
}

pub(super) fn load_wheel_value(target: &Path) -> Result<serde_json::Value, String> {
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

pub(super) fn load_group_file(path: &Path) -> Result<serde_json::Value, String> {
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

pub(super) fn group_item_value(item: &serde_json::Value, base: &Path) -> Option<serde_json::Value> {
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
