//! Portrait-first card artwork selection tests (shape, manual, borrowing).

use super::super::cache;
use super::super::candidates::{is_foreign_steam_url, steam_url_app_id, PickCandidate};
use super::super::pick::{resolve_with_candidates, Outcome};
use crate::artwork_queue::RetryKind;
use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};
use std::io::Cursor;
use std::path::PathBuf;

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
const HEADER: &str =
    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1/x/header.jpg";
const PORTRAIT: &str = "https://cdn.akamai.steamstatic.com/steam/apps/1/library_600x900.jpg";

#[test]
fn portrait_beats_earlier_landscape_candidate() {
    let dir = test_dir("portrait-wins");
    let candidates = vec![
        PickCandidate::remote("Resolver", HEADER),
        PickCandidate::remote("Steam", PORTRAIT),
    ];
    let mut fetched = Vec::new();
    let mut fetch = |url: &str| {
        fetched.push(url.to_owned());
        Ok(if url == PORTRAIT {
            image_bytes(600, 900, [20, 40, 60, 255])
        } else {
            image_bytes(460, 215, [20, 40, 60, 255])
        })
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
    let Outcome::Ready(_) = outcome else {
        panic!("expected artwork");
    };
    let sidecar = cache::read_sidecar(&dir, "game").expect("sidecar");
    assert_eq!(sidecar.version, 3);
    assert!(!sidecar.is_landscape);
    let raw = std::fs::read_to_string(dir.join("game.json")).unwrap();
    assert!(raw.contains(PORTRAIT), "portrait recorded: {raw}");
    assert!(
        raw.contains("\"width\":600") && raw.contains("\"height\":900"),
        "{raw}"
    );
    assert_eq!(fetched, vec![HEADER.to_owned(), PORTRAIT.to_owned()]);
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn landscape_only_candidate_is_served_and_rechecked_without_freezing() {
    let dir = test_dir("landscape-only");
    let candidates = vec![PickCandidate::remote("Resolver", HEADER)];
    let mut fetch = |_url: &str| Ok(image_bytes(460, 215, [10, 20, 30, 255]));
    let first = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &candidates,
        &mut fetch,
    );
    let Outcome::Ready(path) = first else {
        panic!("landscape-only must still resolve");
    };
    let sidecar = cache::read_sidecar(&dir, "game").unwrap();
    assert_eq!(sidecar.version, 3);
    assert!(sidecar.is_landscape && !sidecar.manual);
    assert!(cache::is_legacy_landscape_sidecar(&dir, "game", "steam:1"));

    let mut calls = 0;
    let mut no_fetch = |_url: &str| {
        calls += 1;
        Err(RetryKind::RateLimited)
    };
    let second = resolve_with_candidates(
        &dir,
        "game",
        "steam:1",
        false,
        false,
        &candidates,
        &mut no_fetch,
    );
    assert!(matches!(second, Outcome::Ready(p) if p == path));
    assert_eq!(calls, 1, "v3 landscape rechecked; 429 keeps old banner");
    assert!(cache::is_legacy_landscape_sidecar(&dir, "game", "steam:1"));
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn manual_choice_wins_regardless_of_shape() {
    let dir = test_dir("manual");
    let candidates = vec![
        PickCandidate::remote("Resolver", HEADER),
        PickCandidate::remote("Steam", PORTRAIT),
    ];
    let mut fetch = |url: &str| {
        Ok(if url == PORTRAIT {
            image_bytes(600, 900, [1, 2, 3, 255])
        } else {
            image_bytes(460, 215, [1, 2, 3, 255])
        })
    };
    let outcome =
        resolve_with_candidates(&dir, "game", "igdb:9", true, false, &candidates, &mut fetch);
    let Outcome::Ready(first) = outcome else {
        panic!("manual landscape must resolve");
    };
    let sidecar = cache::read_sidecar(&dir, "game").unwrap();
    assert!(sidecar.manual && sidecar.is_landscape, "manual flag kept");
    assert_eq!(sidecar.version, 3);
    assert!(!cache::is_legacy_landscape_sidecar(&dir, "game", "igdb:9"));
    let raw = std::fs::read_to_string(dir.join("game.json")).unwrap();
    assert!(raw.contains(HEADER), "explicit landscape wins: {raw}");

    // A manual landscape association is never upgraded over the user's choice.
    let mut calls = 0;
    let mut no_fetch = |_url: &str| {
        calls += 1;
        Ok(image_bytes(600, 900, [9, 9, 9, 255]))
    };
    let again = resolve_with_candidates(
        &dir,
        "game",
        "igdb:9",
        true,
        false,
        &candidates,
        &mut no_fetch,
    );
    assert!(matches!(again, Outcome::Ready(p) if p == first));
    assert_eq!(calls, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn local_landscape_does_not_beat_remote_portrait() {
    let dir = test_dir("local-vs-remote");
    let local_root = dir.join("local");
    std::fs::create_dir_all(&local_root).unwrap();
    let local_file = local_root.join("hero.jpg");
    std::fs::write(&local_file, image_bytes(460, 215, [4, 4, 4, 255])).unwrap();
    let candidates = vec![
        PickCandidate::local("Resolver", local_file),
        PickCandidate::remote("Steam", PORTRAIT),
    ];
    let mut fetch = |_url: &str| Ok(image_bytes(600, 900, [7, 8, 9, 255]));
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
    let raw = std::fs::read_to_string(dir.join("game.json")).unwrap();
    assert!(
        raw.contains(PORTRAIT),
        "portrait beats local landscape: {raw}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn steam_art_scoped_to_another_app_id_is_never_borrowed() {
    let foreign =
        "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/5460910/x/header.jpg";
    let own =
        "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/5480890/x/header.jpg";
    let igdb = "https://images.igdb.com/igdb/image/upload/t_cover_big/x.jpg";
    assert_eq!(steam_url_app_id(foreign), Some("5460910"));
    assert!(is_foreign_steam_url(foreign, "5480890"));
    assert!(!is_foreign_steam_url(own, "5480890"));
    assert!(!is_foreign_steam_url(igdb, "5480890"));
    assert!(!is_foreign_steam_url(foreign, ""));
}
