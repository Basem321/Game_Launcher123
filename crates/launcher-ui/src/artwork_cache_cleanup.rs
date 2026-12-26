//! One-time non-destructive cleanup of non-manual card sidecars that belong to
//! rejected wrong matches or the launcher's own entries. Never touches manual
//! sidecars, `Manual_*` / override cache entries, or original downloaded files.

use radial_media::migration::{is_manual_key, MigrationReport};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

fn game_field<'a>(game: &'a serde_json::Value, key: &str) -> &'a str {
    game.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

fn is_own_game_json(g: &serde_json::Value) -> bool {
    radial_core::naming::is_own_launcher_entry(
        game_field(g, "Name"),
        game_field(g, "InstallDir"),
        game_field(g, "ExePath"),
        game_field(g, "LaunchTarget"),
    )
}

pub(super) fn clean_rejected_and_own_sidecars(data_dir: &Path, report: &MigrationReport) -> usize {
    if !report.ran {
        return 0;
    }
    let mut own_stems: HashSet<String> = HashSet::new();
    purge_own_from_library_cache(data_dir, &mut own_stems);
    let rejected: HashSet<&str> = report
        .rejected_match_keys
        .iter()
        .map(String::as_str)
        .collect();
    let artwork = data_dir.join("artwork");
    let Ok(entries) = fs::read_dir(&artwork) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().into_owned();
        if fname.ends_with(".fail.json") || fname.ends_with(".retry.json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        if value
            .get("manual")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            continue;
        }
        let match_key = value.get("matchKey").and_then(|v| v.as_str()).unwrap_or("");
        let own_name_key = match_key
            .strip_prefix("name:")
            .is_some_and(radial_core::naming::is_own_app_name);
        if own_stems.contains(stem) || own_name_key || rejected.contains(match_key) {
            if fs::remove_file(&path).is_ok() {
                removed += 1;
            }
            remove_sidecar_extras(&artwork, stem);
        }
    }
    removed
}

fn remove_sidecar_extras(artwork: &Path, stem: &str) {
    let _ = fs::remove_file(artwork.join(format!("{stem}.fail.json")));
    let thumbs = artwork.join("thumbnails");
    let thumb_prefix = format!("{stem}-card-v");
    if let Ok(files) = fs::read_dir(&thumbs) {
        for file in files.flatten() {
            let fname = file.file_name().to_string_lossy().into_owned();
            // Only derived card thumbnails — originals are `<stem>-<hex16>.<ext>`.
            if fname.starts_with(&thumb_prefix) {
                let _ = fs::remove_file(file.path());
            }
        }
    }
}

fn purge_own_from_library_cache(data_dir: &Path, own_stems: &mut HashSet<String>) {
    let lib_path = data_dir.join("library.json");
    let Ok(raw) = fs::read_to_string(&lib_path) else {
        return;
    };
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let games_opt = if value.is_array() {
        value.as_array_mut()
    } else {
        value.get_mut("games").and_then(|g| g.as_array_mut())
    };
    let Some(games) = games_opt else { return };
    let before = games.len();
    games.retain(|g| {
        let uid = game_field(g, "UniqueId");
        let identity = if uid.is_empty() {
            game_field(g, "Name")
        } else {
            uid
        };
        if is_manual_key(uid) || !is_own_game_json(g) {
            return true;
        }
        own_stems.insert(crate::artwork_commands::cache_stem(identity));
        false
    });
    if games.len() != before {
        if let Ok(out) = serde_json::to_string_pretty(&value) {
            let tmp = lib_path.with_extension("json.migtmp");
            if fs::write(&tmp, out).is_ok() {
                let _ = fs::rename(&tmp, &lib_path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_only_non_manual_rejected_and_own_sidecars() {
        let dir = std::env::temp_dir().join(format!("radial-sidecar-clean-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let art = dir.join("artwork");
        fs::create_dir_all(&art).unwrap();
        fs::write(
            dir.join("library.json"),
            r#"{"schema":2,"games":[{"UniqueId":"LNK_own","Name":"Radial Launcher","ExePath":"C:\\Program Files\\RadialGuard\\launcher-ui.exe"}]}"#,
        )
        .unwrap();
        let own_stem = crate::artwork_commands::cache_stem("LNK_own");
        let rejected_key = "igdb:999";
        fs::write(
            art.join(format!("{own_stem}.json")),
            r#"{"matchKey":"igdb:5","manual":false}"#,
        )
        .unwrap();
        fs::write(
            art.join("wrong.json"),
            format!(r#"{{"matchKey":"{rejected_key}","manual":false}}"#),
        )
        .unwrap();
        fs::write(
            art.join("manual.json"),
            format!(r#"{{"matchKey":"{rejected_key}","manual":true}}"#),
        )
        .unwrap();
        fs::write(
            art.join("keep.json"),
            r#"{"matchKey":"steam:2475490","manual":false}"#,
        )
        .unwrap();
        fs::write(art.join("wrong-0123456789abcdef.jpg"), b"original").unwrap();
        let report = MigrationReport {
            ran: true,
            rejected_match_keys: vec![rejected_key.into()],
            ..Default::default()
        };
        assert_eq!(clean_rejected_and_own_sidecars(&dir, &report), 2);
        assert!(!art.join(format!("{own_stem}.json")).exists());
        assert!(!art.join("wrong.json").exists());
        assert!(art.join("manual.json").exists());
        assert!(art.join("keep.json").exists());
        assert!(
            art.join("wrong-0123456789abcdef.jpg").exists(),
            "original kept"
        );
        let lib_after: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join("library.json")).unwrap()).unwrap();
        assert_eq!(lib_after["games"].as_array().unwrap().len(), 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
