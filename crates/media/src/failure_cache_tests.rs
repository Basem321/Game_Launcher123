use super::*;
use std::fs;
use std::path::PathBuf;

fn test_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit/failure-cache-migration");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

struct FixedClock(i64);
impl Clock for FixedClock {
    fn now_unix_ms(&self) -> i64 {
        self.0
    }
}

#[test]
fn legacy_identity_gate_migration_preserves_media_failures() {
    let dir = test_dir();
    let path = dir.join("cache_failures.json");
    // Realistic legacy file: an old GameIdentityGate verdict for a
    // valid game, plus unrelated per-provider media failures.
    // Timestamps are generated relative to the real clock so the
    // save-prune TTLs (24h retryable / 7d NotFound) don't eat the
    // "preserved" entries while this test runs on any date.
    let now = crate::time::SystemClock.now_unix_ms();
    let iso = |ago_ms: i64| crate::time::format_iso_utc_ms(now - ago_ms);
    let legacy = serde_json::json!({
        "schema": 2,
        "entries": {
            "steam_570|gameidentitygate": {"kind": "NotAGame", "at": iso(11 * 86_400_000)},
            "reg_valorant|gameidentitygate": {"kind": "NotAGame", "at": iso(7 * 86_400_000)},
            "steam_570|steam": {"kind": "NotFound", "at": iso(3_600_000)},
            "reg_valorant|igdb": {"kind": "Network", "at": iso(3_600_000)},
            "manual_1|steamgriddb": {"kind": "RateLimited", "at": iso(3_600_000)}
        }
    });
    fs::write(&path, serde_json::to_string_pretty(&legacy).unwrap()).unwrap();

    let mut cache = MediaFailureCache::load(&path);
    assert_eq!(cache.len(), 5);
    let clock = FixedClock(crate::time::SystemClock.now_unix_ms());

    let removed = cache.remove_identity_gate_entries();
    assert_eq!(removed, 2, "only the two legacy gate records are dropped");
    assert_eq!(cache.len(), 3);

    // The previously gated games are no longer blocked by anything.
    assert!(cache
        .is_blocked("steam_570", "GameIdentityGate", &clock)
        .is_none());
    assert!(cache
        .is_blocked("reg_valorant", "GameIdentityGate", &clock)
        .is_none());
    // Unrelated media-provider failure behavior is intact.
    assert_eq!(
        cache
            .is_blocked("steam_570", "Steam", &clock)
            .map(|(k, _)| k),
        Some(MediaFailureKind::NotFound)
    );
    assert_eq!(
        cache
            .is_blocked("reg_valorant", "IGDB", &clock)
            .map(|(k, _)| k),
        Some(MediaFailureKind::Network)
    );
    assert_eq!(
        cache
            .is_blocked("manual_1", "SteamGridDB", &clock)
            .map(|(k, _)| k),
        Some(MediaFailureKind::RateLimited)
    );

    // Migration persists and survives a reload; a second run is a no-op.
    cache.save(&path).unwrap();
    let mut reloaded = MediaFailureCache::load(&path);
    assert_eq!(reloaded.len(), 3);
    assert_eq!(reloaded.remove_identity_gate_entries(), 0);

    // A BOM-prefixed legacy file still loads (and migrates).
    let bom_path = dir.join("bom_cache_failures.json");
    let mut bommed = vec![0xEF, 0xBB, 0xBF];
    bommed.extend_from_slice(fs::read(&path).unwrap().as_slice());
    fs::write(&bom_path, &bommed).unwrap();
    let bom_cache = MediaFailureCache::load(&bom_path);
    assert_eq!(bom_cache.len(), 3);
    let _ = fs::remove_dir_all(&dir);
}
