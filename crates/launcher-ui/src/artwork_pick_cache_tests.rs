//! Legacy landscape recheck / offline-retry tests for the card picker.

use super::super::cache;
use super::super::candidates::PickCandidate;
use super::super::pick::{resolve_with_candidates, Outcome};
use super::cached_derivative;
use crate::artwork_queue::RetryKind;
use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};
use std::io::Cursor;
use std::path::{Path, PathBuf};

fn test_dir(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "radiallauncher-pick-{tag}-{}-{seq}",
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

fn seed_v2_landscape(dir: &Path, stem: &str, match_key: &str) -> String {
    let bytes = image_bytes(460, 215, [90, 40, 30, 255]);
    let (original, _) = cache::store_original(dir, stem, &bytes).unwrap();
    let file = original.file_name().unwrap().to_str().unwrap();
    let raw = serde_json::json!({
        "version": 2,
        "matchKey": match_key,
        "originalFile": file,
        "provider": "Resolver",
        "sourceUrl": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1/x/header.jpg",
        "artworkType": "landscape",
        "manual": false,
        "fetchedAtUnix": 1
    });
    std::fs::write(dir.join(format!("{stem}.json")), raw.to_string()).unwrap();
    cached_derivative(dir, stem, match_key).expect("seeded legacy derivative")
}

const HEADER: &str =
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1/x/header.jpg";
const PORTRAIT: &str = "https://cdn.akamai.steamstatic.com/steam/apps/1/library_600x900.jpg";
#[test]
fn v2_landscape_is_rechecked_and_upgraded_once() {
    let dir = test_dir("v2-upgrade");
    let old = seed_v2_landscape(&dir, "game", "steam:1");
    assert!(cache::is_legacy_landscape_sidecar(&dir, "game", "steam:1"));
    let candidates = vec![PickCandidate::remote("Steam", PORTRAIT)];
    let mut calls = 0;
    let mut fetch = |url: &str| {
        calls += 1;
        assert_eq!(url, PORTRAIT);
        Ok(image_bytes(600, 900, [5, 6, 7, 255]))
    };
    let outcome = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &candidates,
        &mut fetch,
    );
    let Outcome::Ready(upgraded) = outcome else {
        panic!("v2 landscape must upgrade when a portrait exists");
    };
    assert_eq!(calls, 1);
    let sidecar = cache::read_sidecar(&dir, "game").unwrap();
    assert_eq!(sidecar.version, 3);
    assert!(!sidecar.is_landscape);
    assert!(
        std::path::Path::new(&old).exists(),
        "old original preserved"
    );

    let mut second_calls = 0;
    let mut second_fetch = |_url: &str| {
        second_calls += 1;
        Err(RetryKind::Network)
    };
    let second = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &candidates,
        &mut second_fetch,
    );
    assert!(matches!(second, Outcome::Ready(p) if p == upgraded));
    assert_eq!(
        second_calls, 0,
        "upgraded portrait is cached, not rechecked"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn v2_landscape_without_portrait_is_rechecked_only_once() {
    let dir = test_dir("v2-once");
    let old = seed_v2_landscape(&dir, "game", "steam:1");
    let candidates = vec![PickCandidate::remote("Resolver", HEADER)];
    let mut calls = 0;
    let mut fetch = |_url: &str| {
        calls += 1;
        Ok(image_bytes(460, 215, [8, 8, 8, 255]))
    };
    let first = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &candidates,
        &mut fetch,
    );
    assert!(
        matches!(first, Outcome::Ready(p) if p == old),
        "old image kept"
    );
    assert_eq!(calls, 1, "rechecked without portrait hit");
    let sidecar = cache::read_sidecar(&dir, "game").unwrap();
    assert!(sidecar.is_landscape);
    assert!(
        cache::is_legacy_landscape_sidecar(&dir, "game", "steam:1"),
        "landscape is never marked final"
    );

    let mut second_calls = 0;
    let mut second_fetch = |_url: &str| {
        second_calls += 1;
        Err(RetryKind::Network)
    };
    let second = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &candidates,
        &mut second_fetch,
    );
    assert!(matches!(second, Outcome::Ready(p) if p == old));
    assert_eq!(
        second_calls, 1,
        "still retryable on next call; old banner kept"
    );
    assert_eq!(
        cache::read_sidecar(&dir, "game").unwrap().original_file,
        sidecar.original_file,
        "old sidecar association untouched on failure"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn offline_recheck_keeps_old_image_and_stays_retryable() {
    let dir = test_dir("offline");
    let old = seed_v2_landscape(&dir, "game", "steam:1");
    let old_file = cache::read_sidecar(&dir, "game").unwrap().original_file;
    let candidates = vec![PickCandidate::remote("Steam", PORTRAIT)];
    let mut offline = |_url: &str| Err(RetryKind::Network);
    let first = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &candidates,
        &mut offline,
    );
    assert!(
        matches!(first, Outcome::Ready(p) if p == old),
        "old landscape kept while offline"
    );
    assert!(
        cache::is_legacy_landscape_sidecar(&dir, "game", "steam:1"),
        "entry left retryable (still v2)"
    );
    assert_eq!(cache::read_sidecar(&dir, "game").unwrap().version, 2);

    let mut online = |_url: &str| Ok(image_bytes(600, 900, [15, 25, 35, 255]));
    let second = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &candidates,
        &mut online,
    );
    let Outcome::Ready(_) = second else {
        panic!("retry must upgrade once online");
    };
    let sidecar = cache::read_sidecar(&dir, "game").unwrap();
    assert_eq!(sidecar.version, 3);
    assert!(!sidecar.is_landscape);
    assert_ne!(
        sidecar.original_file, old_file,
        "portrait replaced old original"
    );
    assert!(std::path::Path::new(&old).exists());
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn network_failures_leave_no_cache_block_while_definitive_misses_do() {
    let dir = test_dir("transient");
    let candidates = vec![PickCandidate::remote("Steam", HEADER)];
    let mut network = |_url: &str| Err(RetryKind::Network);
    let transient = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &candidates,
        &mut network,
    );
    assert!(matches!(
        transient,
        Outcome::Unavailable { transient: true }
    ));
    let mut missing = |_url: &str| Err(RetryKind::NotFound);
    let definitive = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &candidates,
        &mut missing,
    );
    assert!(matches!(
        definitive,
        Outcome::Unavailable { transient: false }
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[path = "artwork_portrait_upgrade_tests.rs"]
mod upgrade_tests;
