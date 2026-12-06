use super::{data_dir, read_json_file, write_json_file};
use radial_media::time::{format_iso_utc_ms, Clock, SystemClock};
use std::collections::HashMap;

pub(super) fn record_launch_history(unique_id: &str) {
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

pub(super) fn record_group_launch(label: &str) {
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

pub(super) fn update_group_launch_log(root: &mut serde_json::Value, label: &str, month: &str) {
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

