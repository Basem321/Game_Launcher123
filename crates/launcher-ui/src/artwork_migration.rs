//! Non-destructive matcher-version migration for derived card and hero artwork
//! sidecars.
//!
//! Never deletes a working `<stem>.json` sidecar before a valid replacement is
//! downloaded. Never touches Game Groups art, `overrides.json`, or manual
//! entries. Unknown-origin leftover originals are never turned into sidecars
//! (no invented provider or sourceUrl).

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
        // Unknown-origin leftovers stay on disk without a fabricated sidecar;
        // the poster pipeline fetches verified art again on demand.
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

/// Leftover content-addressed originals (`<stem>-<hash>.<ext>`) carry no
/// recorded provider or source URL. Never fabricate a sidecar from them:
/// they stay untouched on disk and the poster pipeline fetches again.
#[cfg(test)]
pub(crate) fn recover_orphaned_artwork_in(_data_dir: &Path) -> usize {
    0
}

#[cfg(test)]
#[path = "artwork_migration_provenance_tests.rs"]
mod provenance_tests;

#[cfg(test)]
mod tests {
    use super::migrate_all_in;

    #[test]
    fn migration_keeps_positive_sidecars_and_clears_fail_retry_records() {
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
        std::fs::write(art.join(format!("{stem}.fail.json")), "{}").unwrap();
        std::fs::write(hero.join(format!("{stem}.json")), "{}").unwrap();
        std::fs::write(hero.join(format!("{stem}.retry.json")), "{}").unwrap();

        assert!(migrate_all_in(&dir));
        assert!(hero.join(format!("{stem}.json")).exists(), "hero kept");
        assert!(!hero.join(format!("{stem}.retry.json")).exists());
        assert!(!art.join(format!("{stem}.fail.json")).exists());
        assert!(!migrate_all_in(&dir), "runs once");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
