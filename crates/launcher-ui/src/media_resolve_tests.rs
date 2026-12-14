//! Credential-save ordering tests (FIX 3): persistence first,
//! artwork invalidation second, legacy cleanup last — a legacy
//! cleanup failure must never skip invalidation, and a failed
//! persistence must never invalidate.

use super::persist_override;
use super::set_media_credentials_sync;
use crate::artwork_commands::{
    artwork_config_revision, cache_stem, clear_artwork_fail_records, fail_record_blocks_retry,
    read_fail_record, write_fail_record, write_fail_record_guarded,
};
use std::path::{Path, PathBuf};

/// Points `RADIAL_LAUNCHER_DATA_DIR` at a disposable profile for
/// the duration of the test, restoring the previous value after.
struct DataDirGuard {
    previous: Option<std::ffi::OsString>,
}

impl DataDirGuard {
    fn new(profile: &Path) -> Self {
        let previous = std::env::var_os("RADIAL_LAUNCHER_DATA_DIR");
        std::env::set_var("RADIAL_LAUNCHER_DATA_DIR", profile);
        Self { previous }
    }
}

impl Drop for DataDirGuard {
    fn drop(&mut self) {
        match &self.previous {
            Some(value) => std::env::set_var("RADIAL_LAUNCHER_DATA_DIR", value),
            None => std::env::remove_var("RADIAL_LAUNCHER_DATA_DIR"),
        }
    }
}

fn profile_dir(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "radiallauncher-credflow-{tag}-{}-{seq}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("artwork")).unwrap();
    dir
}

fn seed_artwork(dir: &Path) {
    write_fail_record(dir, "gamea", false);
    std::fs::write(dir.join("gamea.jpg"), b"positive").unwrap();
}

#[test]
fn credential_save_ordering_under_cleanup_and_persistence_failures() {
    let profile = profile_dir("order");
    let artwork = profile.join("artwork");
    let _env = DataDirGuard::new(&profile);
    std::fs::write(profile.join("settings.json"), "{}").unwrap();
    std::fs::write(profile.join("keys.json"), "{}").unwrap();

    // Scenario 1: save succeeds, legacy cleanup succeeds.
    seed_artwork(&artwork);
    let rev_before = artwork_config_revision();
    let result =
        set_media_credentials_sync(String::new(), String::new(), String::new(), false, true);
    assert!(result.is_ok(), "{result:?}");
    assert_ne!(artwork_config_revision(), rev_before);
    assert!(read_fail_record(&artwork, "gamea").is_none());
    assert!(artwork.join("gamea.jpg").exists(), "positive preserved");

    // Scenario 2: save succeeds, legacy cleanup FAILS (corrupt
    // legacy file). Invalidation must already have happened.
    seed_artwork(&artwork);
    let rev_before = artwork_config_revision();
    std::fs::write(profile.join("keys.json"), "{ not json").unwrap();
    let result =
        set_media_credentials_sync(String::new(), String::new(), String::new(), false, true);
    assert!(
        result.is_err(),
        "cleanup error must be reported: {result:?}"
    );
    let rev_after = artwork_config_revision();
    assert_ne!(
        rev_after, rev_before,
        "generation bumped despite cleanup error"
    );
    assert!(
        read_fail_record(&artwork, "gamea").is_none(),
        "negative record invalidated despite cleanup error"
    );
    assert!(artwork.join("gamea.jpg").exists(), "positive preserved");

    // Even if the stale record file somehow survives/resurrects
    // on disk, its old generation must keep it logically invalid.
    let resurrected = serde_json::json!({
        "atMs": crate::artwork_commands::now_ms(),
        "gen": rev_before,
        "hadSgdbKey": false,
    });
    std::fs::write(artwork.join("gamea.fail.json"), resurrected.to_string()).unwrap();
    assert!(
        !fail_record_blocks_retry(&artwork, "gamea", rev_after, false),
        "stale-generation record must not block retries"
    );

    // Scenario 3: persistence FAILS (corrupt settings). Nothing
    // may be invalidated: the seeded record remains intact.
    std::fs::write(profile.join("keys.json"), "{}").unwrap();
    seed_artwork(&artwork);
    let (_, _, seeded_gen) = read_fail_record(&artwork, "gamea").unwrap();
    std::fs::write(profile.join("settings.json"), "{ broken").unwrap();
    let result =
        set_media_credentials_sync(String::new(), String::new(), String::new(), false, true);
    assert!(result.is_err(), "corrupt settings must refuse the update");
    let settings_raw = std::fs::read_to_string(profile.join("settings.json")).unwrap();
    assert_eq!(settings_raw, "{ broken", "corrupt settings preserved");
    assert!(
        fail_record_blocks_retry(&artwork, "gamea", seeded_gen, false),
        "failed persistence leaves the existing record logically valid"
    );
    assert!(artwork.join("gamea.jpg").exists());

    let _ = std::fs::remove_dir_all(&profile);
}

#[test]
fn fix_match_invalidates_association_only_when_identity_changes() {
    let root = profile_dir("fixmatch");
    let uid = "fixmatch-game";
    let stem = cache_stem(uid);
    let artwork = root.join("artwork");
    let sidecar = artwork.join(format!("{stem}.json"));
    let original = artwork.join("original.jpg");
    std::fs::write(&original, b"preserved original").unwrap();
    std::fs::write(
        &sidecar,
        serde_json::json!({
            "matchKey": "steam:10",
            "originalFile": "original.jpg",
        })
        .to_string(),
    )
    .unwrap();

    let cache_clears = std::sync::atomic::AtomicUsize::new(0);
    let on_change = || {
        cache_clears.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    };

    // First Fix Match (none -> steam:10) must invalidate.
    assert!(persist_override(&root, uid, "Game", "steam", "10", &on_change).unwrap());
    assert!(!sidecar.exists(), "old association removed");
    assert!(original.is_file(), "originals are preserved");
    assert_eq!(cache_clears.load(std::sync::atomic::Ordering::SeqCst), 1);

    // Saving the SAME match (even with a rename) must not invalidate
    // and must not clear resolver caches.
    std::fs::write(
        &sidecar,
        serde_json::json!({"matchKey": "steam:10", "originalFile": "original.jpg"}).to_string(),
    )
    .unwrap();
    assert!(!persist_override(&root, uid, "Game Renamed", "steam", "10", &on_change).unwrap());
    assert!(sidecar.exists(), "same match keeps its association");
    assert_eq!(cache_clears.load(std::sync::atomic::Ordering::SeqCst), 1);

    // A real change removes it.
    assert!(persist_override(&root, uid, "Game", "steam", "20", &on_change).unwrap());
    assert!(!sidecar.exists());
    assert_eq!(cache_clears.load(std::sync::atomic::Ordering::SeqCst), 2);

    // Provider switches keep exactly one identity in the file.
    persist_override(&root, uid, "Game", "steam", "20", &on_change).unwrap();
    persist_override(&root, uid, "Game", "igdb", "99", &on_change).unwrap();
    let overrides: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("overrides.json")).unwrap())
            .unwrap();
    let entry = &overrides[uid];
    assert!(entry.get("AppId").is_none(), "stale Steam id removed");
    assert_eq!(entry["IgdbGameId"], "99");
    assert!(entry.get("SteamGridDbGameId").is_none());

    // steamgriddb/sgdb aliases are the same identity: no invalidation.
    persist_override(&root, uid, "Game", "steamgriddb", "7", &on_change).unwrap();
    std::fs::write(
        &sidecar,
        serde_json::json!({"matchKey": "sgdb:7", "originalFile": "original.jpg"}).to_string(),
    )
    .unwrap();
    assert!(!persist_override(&root, uid, "Game", "sgdb", "7", &on_change).unwrap());
    assert!(sidecar.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn generation_check_ignores_resurrected_stale_records() {
    let dir = std::env::temp_dir().join(format!("radiallauncher-gen-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    write_fail_record(&dir, "gamea", true);
    let (_, _, seeded_gen) = read_fail_record(&dir, "gamea").unwrap();
    assert!(fail_record_blocks_retry(&dir, "gamea", seeded_gen, true));

    // Invalidation deletes the record and bumps generation.
    clear_artwork_fail_records(&dir);
    let current_rev = artwork_config_revision();
    assert_ne!(current_rev, seeded_gen);
    assert!(read_fail_record(&dir, "gamea").is_none());

    // Simulate a failed deletion: the old file reappears verbatim.
    let stale = serde_json::json!({
        "atMs": crate::artwork_commands::now_ms(),
        "gen": seeded_gen,
        "hadSgdbKey": true,
    });
    std::fs::write(dir.join("gamea.fail.json"), stale.to_string()).unwrap();
    assert!(
        !fail_record_blocks_retry(&dir, "gamea", current_rev, true),
        "generation mismatch alone must invalidate the record"
    );

    // A record written under the current generation is valid.
    // (Re-capture on rejection: parallel tests may bump the
    // process-wide generation between capture and write, which
    // is exactly the stale-revision case the guard rejects.)
    let mut written_rev = current_rev;
    for _ in 0..50 {
        if write_fail_record_guarded(&dir, "gamea", true, written_rev) {
            break;
        }
        written_rev = artwork_config_revision();
    }
    let (_, _, written_gen) = read_fail_record(&dir, "gamea").unwrap();
    assert_eq!(written_gen, written_rev);
    assert!(fail_record_blocks_retry(&dir, "gamea", written_rev, true));

    let _ = std::fs::remove_dir_all(&dir);
}

/// Compound-failure injection: persisting the generation fails
/// (a directory sits at the generation-file path, so the atomic
/// tmp+rename cannot land) AND the stale record file is
/// resurrected afterwards. In-process the bumped counter still
/// makes the stale record logically invalid. (Residual: after a
/// restart in this exact double-failure state the persisted old
/// generation would be reloaded — documented limitation.)
#[test]
fn generation_persist_failure_still_invalidates_in_process() {
    let dir = std::env::temp_dir().join(format!(
        "radiallauncher-gen-persist-fail-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("negcache.gen")).unwrap();

    write_fail_record(&dir, "gamea", true);
    let (_, _, seeded_gen) = read_fail_record(&dir, "gamea").unwrap();
    assert!(fail_record_blocks_retry(&dir, "gamea", seeded_gen, true));

    clear_artwork_fail_records(&dir);
    let current_rev = artwork_config_revision();
    assert!(read_fail_record(&dir, "gamea").is_none());

    let stale = serde_json::json!({
        "atMs": crate::artwork_commands::now_ms(),
        "gen": seeded_gen,
        "hadSgdbKey": true,
    });
    std::fs::write(dir.join("gamea.fail.json"), stale.to_string()).unwrap();
    assert!(
        !fail_record_blocks_retry(&dir, "gamea", current_rev, true),
        "in-memory generation must invalidate despite persist failure"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
