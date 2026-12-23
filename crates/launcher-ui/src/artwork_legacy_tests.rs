//! Legacy sidecar classification and manual/explicit-choice regression tests.

use super::super::cache;
use super::super::candidates::PickCandidate;
use super::super::pick::{resolve_with_candidates, Outcome};
use super::cached_derivative;
use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};
use std::io::Cursor;
use std::path::{Path, PathBuf};

fn test_dir(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "radiallauncher-legacy-{tag}-{}-{seq}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn image_bytes(w: u32, h: u32, color: [u8; 4]) -> Vec<u8> {
    let img = DynamicImage::ImageRgba8(ImageBuffer::from_pixel(w, h, Rgba(color)));
    let mut bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Jpeg)
        .unwrap();
    bytes
}

fn seed_sidecar(dir: &Path, stem: &str, match_key: &str, json: serde_json::Value) -> String {
    seed_sidecar_px(dir, stem, match_key, json, 460, 215)
}

fn seed_sidecar_px(
    dir: &Path,
    stem: &str,
    match_key: &str,
    json: serde_json::Value,
    w: u32,
    h: u32,
) -> String {
    let bytes = image_bytes(w, h, [90, 40, 30, 255]);
    let (original, _) = cache::store_original(dir, stem, &bytes).unwrap();
    let file = original.file_name().unwrap().to_str().unwrap();
    let mut raw = json;
    raw["matchKey"] = serde_json::json!(match_key);
    raw["originalFile"] = serde_json::json!(file);
    std::fs::write(dir.join(format!("{stem}.json")), raw.to_string()).unwrap();
    cached_derivative(dir, stem, match_key).expect("seeded derivative")
}

const HEADER: &str =
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1/x/header.jpg";
const PORTRAIT: &str = "https://cdn.akamai.steamstatic.com/steam/apps/1/library_600x900.jpg";

#[test]
fn mislabeled_v2_portrait_with_wide_pixels_is_rechecked_once() {
    let dir = test_dir("mislabeled");
    let old = seed_sidecar(
        &dir,
        "game",
        "steam:1",
        serde_json::json!({
            "version": 2,
            "provider": "Resolver",
            "sourceUrl": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1/x/header.jpg",
            "artworkType": "portrait",
            "manual": false,
            "fetchedAtUnix": 1
        }),
    );
    let sidecar = cache::read_sidecar(&dir, "game").unwrap();
    assert!(sidecar.is_landscape, "wide pixels win over mislabeled type");
    assert!(cache::is_legacy_landscape_sidecar(&dir, "game", "steam:1"));

    let candidates = vec![PickCandidate::remote("Steam", PORTRAIT)];
    let mut fetch = |_url: &str| Ok(image_bytes(600, 900, [5, 6, 7, 255]));
    let outcome = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &candidates,
        &mut fetch,
    );
    assert!(matches!(outcome, Outcome::Ready(_)));
    let sidecar = cache::read_sidecar(&dir, "game").unwrap();
    assert_eq!(sidecar.version, 3);
    assert!(!sidecar.is_landscape);
    assert!(
        sidecar.source_url.contains(PORTRAIT),
        "portrait replaced it"
    );
    assert!(Path::new(&old).exists(), "old original preserved");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn id_only_fix_match_landscape_is_rechecked_and_manual_entries_are_repaired() {
    let candidates = vec![PickCandidate::remote("Steam", PORTRAIT)];
    let legacy_json = serde_json::json!({
        "version": 2,
        "provider": "Resolver",
        "sourceUrl": HEADER,
        "artworkType": "landscape",
        "manual": false,
        "fetchedAtUnix": 1
    });
    let manual_json = serde_json::json!({
        "version": 3,
        "provider": "Resolver",
        "sourceUrl": HEADER,
        "artworkType": "landscape",
        "manual": true,
        "fetchedAtUnix": 1
    });

    // v2 landscape from an ID-only Fix Match: rechecked and upgraded to portrait.
    let dir = test_dir("override-v2");
    let old = seed_sidecar(&dir, "game", "igdb:9", legacy_json.clone());
    let mut fetch = |_url: &str| Ok(image_bytes(600, 900, [5, 6, 7, 255]));
    let outcome = resolve_with_candidates(
        &dir,
        "game",
        "igdb:9",
        false,
        false,
        &candidates,
        &mut fetch,
    );
    assert!(matches!(outcome, Outcome::Ready(_)));
    let sidecar = cache::read_sidecar(&dir, "game").unwrap();
    assert_eq!(sidecar.version, 3);
    assert!(!sidecar.is_landscape && !sidecar.manual);
    assert!(
        sidecar.source_url.contains(PORTRAIT),
        "portrait replaced v2 banner"
    );
    assert!(Path::new(&old).exists(), "old original preserved");

    // Erroneously manual-marked v3 landscape: repaired and rechecked once.
    let dir2 = test_dir("repair-manual-landscape");
    let old2 = seed_sidecar(&dir2, "game", "igdb:125608", manual_json);
    let mut calls = 0;
    let mut fetch2 = |_url: &str| {
        calls += 1;
        Ok(image_bytes(600, 900, [8, 8, 8, 255]))
    };
    let outcome2 = resolve_with_candidates(
        &dir2,
        "game",
        "igdb:125608",
        false,
        false,
        &candidates,
        &mut fetch2,
    );
    assert!(matches!(outcome2, Outcome::Ready(_)));
    assert_eq!(calls, 1, "manual landscape repaired and rechecked");
    let sidecar2 = cache::read_sidecar(&dir2, "game").unwrap();
    assert_eq!(sidecar2.version, 3);
    assert!(!sidecar2.is_landscape && !sidecar2.manual);
    assert!(sidecar2.source_url.contains(PORTRAIT));
    assert!(Path::new(&old2).exists());

    // Erroneously manual-marked portrait: flag cleared, image untouched, no fetch.
    let dir3 = test_dir("repair-manual-portrait");
    let old3 = seed_sidecar_px(
        &dir3,
        "game",
        "igdb:7334",
        serde_json::json!({
            "version": 3,
            "provider": "Resolver",
            "sourceUrl": "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/cob99l.jpg",
            "artworkType": "portrait",
            "manual": true,
            "fetchedAtUnix": 1
        }),
        600,
        900,
    );
    let mut no_fetch = |_url: &str| -> Result<Vec<u8>, crate::artwork_queue::RetryKind> {
        panic!("repaired portrait must not be refetched")
    };
    let again = resolve_with_candidates(
        &dir3,
        "game",
        "igdb:7334",
        false,
        false,
        &candidates,
        &mut no_fetch,
    );
    assert!(matches!(again, Outcome::Ready(p) if p == old3));
    let sidecar3 = cache::read_sidecar(&dir3, "game").unwrap();
    assert_eq!(sidecar3.version, 3);
    assert!(!sidecar3.manual && !sidecar3.is_landscape);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
    let _ = std::fs::remove_dir_all(&dir3);
}
