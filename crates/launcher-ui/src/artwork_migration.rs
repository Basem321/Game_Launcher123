//! Non-destructive matcher-version migration for derived card and hero artwork
//! sidecars plus safe orphan recovery for already-migrated profiles.
//!
//! Never deletes a working `<stem>.json` sidecar before a valid replacement is
//! downloaded. Never touches Game Groups art, `overrides.json`, or manual entries.

use radial_media::cache::MediaPaths;
use std::fs;
use std::path::Path;
use std::sync::Once;

#[path = "artwork_cache_cleanup.rs"]
mod cache_cleanup;

/// Run the matcher-version migration and orphan-sidecar recovery once per process.
pub(crate) fn run_once(data_dir: &Path) {
    static INIT: Once = Once::new();
    let dir = data_dir.to_path_buf();
    INIT.call_once(move || {
        let _ = migrate_all_in(&dir);
        let _ = recover_orphaned_artwork_in(&dir);
        crate::artwork_provenance::purge_unprovenanced_sidecars(&dir);
    });
}

/// Migrate media caches once without removing valid artwork/hero sidecars.
/// Returns `true` when the media matcher migration actually ran.
pub(crate) fn migrate_all_in(data_dir: &Path) -> bool {
    let paths = MediaPaths::from_dir(data_dir.to_path_buf());
    let report = radial_media::migration::migrate_matcher_caches_once(&paths);
    if !report.ran {
        return false;
    }
    let _ = cache_cleanup::clean_rejected_and_own_sidecars(data_dir, &report);

    // Clear only negative failure records so stale entries can retry cleanly;
    // keep every existing positive `<stem>.json` and hero sidecar until a new
    // valid image actually replaces it.
    let artwork = data_dir.join("artwork");
    if let Ok(entries) = fs::read_dir(&artwork) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".fail.json") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    let hero = artwork.join("hero");
    if let Ok(entries) = fs::read_dir(&hero) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".retry.json") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    true
}

/// Recover orphaned content-addressed originals (`<stem>-<hash>.<ext>`) left
/// behind when an earlier migration deleted `<stem>.json`. Only recovers stems
/// belonging to a known game in `library.json` (never touching manual entries).
pub(crate) fn recover_orphaned_artwork_in(data_dir: &Path) -> usize {
    let artwork = data_dir.join("artwork");
    let Ok(raw_lib) = fs::read_to_string(data_dir.join("library.json")) else {
        return 0;
    };
    let Ok(lib_val) = serde_json::from_str::<serde_json::Value>(&raw_lib) else {
        return 0;
    };
    let Some(games) = lib_val
        .as_array()
        .or_else(|| lib_val.get("games").and_then(|g| g.as_array()))
    else {
        return 0;
    };

    let mut recovered = 0usize;
    for game in games {
        let uid = game
            .get("UniqueId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let name = game
            .get("Name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let app_id = game
            .get("SteamAppId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let identity = if uid.is_empty() { name } else { uid };
        if identity.is_empty() || radial_media::migration::is_manual_key(identity) {
            continue;
        }
        let stem = crate::artwork_commands::cache_stem(identity);
        let sidecar = artwork.join(format!("{stem}.json"));
        if sidecar.exists() {
            continue;
        }
        // Pick the newest valid content-addressed original `<stem>-<hash>.<ext>`.
        let prefix = format!("{stem}-");
        let Ok(entries) = fs::read_dir(&artwork) else {
            continue;
        };
        let mut newest: Option<(std::time::SystemTime, std::path::PathBuf, String)> = None;
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().into_owned();
            if !fname.starts_with(&prefix) {
                continue;
            }
            let lower = fname.to_ascii_lowercase();
            if !(lower.ends_with(".jpg")
                || lower.ends_with(".png")
                || lower.ends_with(".webp")
                || lower.ends_with(".gif"))
            {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() || meta.len() < 512 {
                continue;
            }
            let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            if newest.as_ref().is_none_or(|(best_t, _, _)| mtime > *best_t) {
                newest = Some((mtime, entry.path(), fname));
            }
        }
        let Some((_, orig_path, orig_name)) = newest else {
            continue;
        };
        let Ok(bytes) = fs::read(&orig_path) else {
            continue;
        };
        if crate::artwork_commands::image_extension(&bytes).is_none() {
            continue;
        }
        let (width, height) = crate::artwork_dims::image_dimensions(&bytes).unwrap_or((0, 0));
        let match_key = if !app_id.is_empty() && app_id != "480" {
            format!("steam:{app_id}")
        } else {
            format!("name:{}", crate::artwork_commands::strict_title_key(name))
        };
        let url_hint = if !app_id.is_empty() && app_id != "480" {
            format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/header.jpg")
        } else {
            String::new()
        };
        let artwork_type =
            if width > 0 && height > 0 && (f64::from(width) / f64::from(height)) > 1.15 {
                "landscape"
            } else {
                "portrait"
            };
        let record = serde_json::json!({
            "version": 3,
            "matchKey": match_key,
            "originalFile": orig_name,
            "provider": "Recovered",
            "sourceUrl": url_hint,
            "artworkType": artwork_type,
            "manual": false,
            "width": width,
            "height": height,
            "fetchedAtUnix": std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        });
        if fs::write(&sidecar, record.to_string()).is_ok() {
            let _ = fs::remove_file(artwork.join(format!("{stem}.fail.json")));
            recovered += 1;
        }
    }
    recovered
}

#[cfg(test)]
mod tests {
    use super::{migrate_all_in, recover_orphaned_artwork_in};

    #[test]
    fn migration_keeps_positive_sidecars_and_recovers_orphans() {
        let dir = std::env::temp_dir().join(format!("radial-art-mig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let art = dir.join("artwork");
        let hero = art.join("hero");
        std::fs::create_dir_all(&hero).unwrap();
        let stem = crate::artwork_commands::cache_stem("Steam_5208630");
        std::fs::write(
            dir.join("library.json"),
            r#"{"schema":2,"games":[{"Name":"Sample Demo","SteamAppId":"5208630","UniqueId":"Steam_5208630"}]}"#,
        )
        .unwrap();
        // Valid 460x215 JPEG stub for orphan recovery.
        let mut jpg = vec![0u8; 600];
        jpg[..7].copy_from_slice(&[0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08]);
        jpg[7..9].copy_from_slice(&215u16.to_be_bytes());
        jpg[9..11].copy_from_slice(&460u16.to_be_bytes());
        jpg[11] = 0x03;
        std::fs::write(art.join(format!("{stem}-0123456789abcdef.jpg")), &jpg).unwrap();
        std::fs::write(art.join(format!("{stem}.fail.json")), "{}").unwrap();
        std::fs::write(hero.join(format!("{stem}.json")), "{}").unwrap();
        std::fs::write(hero.join(format!("{stem}.retry.json")), "{}").unwrap();

        assert!(migrate_all_in(&dir));
        assert!(hero.join(format!("{stem}.json")).exists(), "hero kept");
        assert!(!hero.join(format!("{stem}.retry.json")).exists());
        assert!(!art.join(format!("{stem}.fail.json")).exists());
        assert_eq!(recover_orphaned_artwork_in(&dir), 1);
        assert!(art.join(format!("{stem}.json")).exists());
        assert!(!migrate_all_in(&dir), "runs once");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
