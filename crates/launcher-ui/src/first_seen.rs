//! First-seen registry for Cards View sorting.
//!
//! The game model carries no authoritative date-added timestamp, so
//! this records when Radial Launcher first observed each game
//! (stable identity = UniqueId when available, else name) in
//! `%APPDATA%\RadialLauncher\first_seen.json` through the shared
//! locked/atomic JSON store. It must never be presented as the
//! game's historical install/add date.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 10_000;
const MAX_KEY_LEN: usize = 512;

fn first_seen_path(data_dir: &Path) -> PathBuf {
    data_dir.join("first_seen.json")
}

fn valid_entry(key: &str, value: u64) -> bool {
    !key.trim().is_empty() && key.chars().count() <= MAX_KEY_LEN && value > 0
}

/// Merge `incoming` into `existing`, keeping the EARLIEST timestamp
/// per key. Also used for one-time migration of legacy localStorage
/// entries: union by identity, earliest wins, nothing is reset.
pub(crate) fn merge_first_seen(
    existing: &HashMap<String, u64>,
    incoming: &HashMap<String, u64>,
) -> HashMap<String, u64> {
    let mut merged: HashMap<String, u64> = existing
        .iter()
        .filter(|(k, v)| valid_entry(k, **v))
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    for (key, value) in incoming {
        if !valid_entry(key, *value) {
            continue;
        }
        let entry = merged.entry(key.clone()).or_insert(*value);
        *entry = (*entry).min(*value);
    }
    if merged.len() > MAX_ENTRIES {
        // Keep the most recent observations; identity count is
        // bounded by library size in practice.
        let mut entries: Vec<(String, u64)> = merged.into_iter().collect();
        entries.sort_by_key(|(_, v)| *v);
        let drop = entries.len() - MAX_ENTRIES;
        merged = entries.into_iter().skip(drop).collect();
    }
    merged
}

fn load_first_seen(data_dir: &Path) -> HashMap<String, u64> {
    let raw = std::fs::read_to_string(first_seen_path(data_dir)).unwrap_or_default();
    let parsed: HashMap<String, u64> = serde_json::from_str(&raw).unwrap_or_default();
    parsed
        .into_iter()
        .filter(|(k, v)| valid_entry(k, *v))
        .collect()
}

fn record_first_seen_in(
    data_dir: &Path,
    incoming: &HashMap<String, u64>,
) -> Result<HashMap<String, u64>, String> {
    let path = first_seen_path(data_dir);
    let prepared: HashMap<String, u64> = incoming.clone();
    let stored = crate::json_store::update_json_object(&path, |obj| {
        let mut existing = HashMap::new();
        for (key, value) in obj.iter() {
            if let Some(n) = value.as_u64() {
                existing.insert(key.clone(), n);
            }
        }
        let merged = merge_first_seen(&existing, &prepared);
        obj.clear();
        for (key, value) in &merged {
            obj.insert(key.clone(), serde_json::json!(value));
        }
        Ok(())
    })?;
    let mut result = HashMap::new();
    if let Some(obj) = stored.as_object() {
        for (key, value) in obj {
            if let Some(n) = value.as_u64() {
                result.insert(key.clone(), n);
            }
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn get_first_seen() -> Result<HashMap<String, u64>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        Ok(load_first_seen(&crate::launcher_settings::data_dir()))
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn record_first_seen(
    entries: HashMap<String, u64>,
) -> Result<HashMap<String, u64>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        record_first_seen_in(&crate::launcher_settings::data_dir(), &entries)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn merge_keeps_earliest_and_ignores_invalid() {
        let existing = HashMap::from([("a".to_string(), 100u64), ("b".to_string(), 200u64)]);
        let incoming = HashMap::from([
            ("a".to_string(), 50u64),  // earlier wins (migration)
            ("b".to_string(), 300u64), // later loses
            ("c".to_string(), 400u64), // new
            ("".to_string(), 10u64),   // empty key rejected
            ("d".to_string(), 0u64),   // zero timestamp rejected
        ]);
        let merged = merge_first_seen(&existing, &incoming);
        assert_eq!(merged.get("a"), Some(&50));
        assert_eq!(merged.get("b"), Some(&200));
        assert_eq!(merged.get("c"), Some(&400));
        assert!(!merged.contains_key(""));
        assert!(!merged.contains_key("d"));
        assert_eq!(merged.len(), 3);
    }

    #[test]
    fn merge_is_migration_safe_union() {
        // Legacy localStorage entries migrating in must never move
        // a recorded first-seen later or drop existing identities.
        let stored = HashMap::from([("steam:1".to_string(), 1000u64)]);
        let legacy = HashMap::from([
            ("steam:1".to_string(), 900u64),
            ("folder:2".to_string(), 800u64),
        ]);
        let merged = merge_first_seen(&stored, &legacy);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged["steam:1"], 900);
        assert_eq!(merged["folder:2"], 800);
    }

    #[test]
    fn record_round_trips_through_the_json_store() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/first-seen");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let first =
            record_first_seen_in(&dir, &HashMap::from([("steam:1".to_string(), 111u64)])).unwrap();
        assert_eq!(first.get("steam:1"), Some(&111));
        let second = record_first_seen_in(
            &dir,
            &HashMap::from([
                ("steam:1".to_string(), 999u64),
                ("steam:2".to_string(), 222u64),
            ]),
        )
        .unwrap();
        assert_eq!(
            second.get("steam:1"),
            Some(&111),
            "later write must not move first-seen"
        );
        assert_eq!(second.get("steam:2"), Some(&222));
        assert_eq!(load_first_seen(&dir), second);
        let _ = fs::remove_dir_all(&dir);
    }
}
