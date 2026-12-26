//! Extra no-network card portrait upgrade contract tests (split for line limits).

use super::*;

#[test]
fn current_version_landscape_upgrades_to_portrait_and_manual_never_replaced() {
    let dir = test_dir("v3-portrait-upgrade");
    let mut seed_fetch = |_url: &str| Ok(image_bytes(460, 215, [9, 9, 9, 255]));
    resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &[PickCandidate::remote("Steam", HEADER)],
        &mut seed_fetch,
    );
    assert_eq!(cache::read_sidecar(&dir, "game").unwrap().version, 3);

    // 429 on portrait recheck: old banner still returned, sidecar unchanged.
    let mut limited = |_url: &str| Err(RetryKind::RateLimited);
    let third = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &[PickCandidate::remote("Steam", PORTRAIT)],
        &mut limited,
    );
    assert!(matches!(third, Outcome::Ready(ref p) if !p.is_empty()));
    assert!(cache::read_sidecar(&dir, "game").unwrap().is_landscape);

    // Reachable portrait replaces landscape sidecar non-destructively.
    let mut online = |_url: &str| Ok(image_bytes(600, 900, [3, 4, 5, 255]));
    let upgraded = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &[PickCandidate::remote("Steam", PORTRAIT)],
        &mut online,
    );
    assert!(matches!(upgraded, Outcome::Ready(ref p) if !p.is_empty()));
    let sidecar = cache::read_sidecar(&dir, "game").unwrap();
    assert!(!sidecar.is_landscape);
    assert!(sidecar.source_url.contains(PORTRAIT));
}

#[test]
fn manual_landscape_sidecar_is_never_auto_replaced() {
    let dir = test_dir("manual-never-replaced");
    let mut manual_fetch = |_url: &str| Ok(image_bytes(460, 215, [8, 8, 8, 255]));
    resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        true,
        false,
        &[PickCandidate::remote("Steam", HEADER)],
        &mut manual_fetch,
    );
    let mut manual_calls = 0;
    let mut later_portrait = |_url: &str| {
        manual_calls += 1;
        Ok(image_bytes(600, 900, [1, 1, 1, 255]))
    };
    resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        true,
        false,
        &[PickCandidate::remote("Steam", PORTRAIT)],
        &mut later_portrait,
    );
    assert_eq!(manual_calls, 0, "manual landscape never rechecked");
    assert!(cache::read_sidecar(&dir, "game").unwrap().manual);
    let _ = std::fs::remove_dir_all(&dir);
}
