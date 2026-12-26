//! Regression tests for the authoritative artwork association
//! (Issue A): stale match keys must invalidate, extension scans
//! must never shadow, legacy sidecars must fail closed, and
//! concurrent association writes must never tear.

use super::*;

fn test_dir(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "radiallauncher-assoc-{tag}-{}-{seq}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fake_png(seed: u8) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.resize(1024, seed);
    bytes
}

#[test]
fn stale_match_key_invalidates_sidecar_but_keeps_original() {
    let dir = test_dir("stale");
    let (original, _) = store_original(&dir, "game", &fake_png(1)).unwrap();
    write_sidecar(
        &dir,
        "game",
        "steam:10",
        "Steam",
        "https://cdn.akamai.steamstatic.com/x.jpg",
        original.file_name().unwrap().to_str().unwrap(),
    )
    .unwrap();
    assert_eq!(
        find_cached(&dir, "game", "steam:10").as_deref(),
        Some(original.as_path())
    );

    // Fix Match changed the match: the OLD association must not be
    // served for the new key, and is never deleted on lookup either.
    assert!(find_cached(&dir, "game", "steam:20").is_none());
    assert!(dir.join("game.json").exists(), "sidecar kept");
    assert_eq!(
        find_cached(&dir, "game", "steam:10").as_deref(),
        Some(original.as_path())
    );
    assert!(original.is_file(), "original preserved");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_extension_never_shadows_because_sidecar_names_the_file() {
    let dir = test_dir("shadow");
    let (jpg, _) = store_original(&dir, "game", &fake_png(1)).unwrap();
    // Force a different extension by using a real JPEG signature.
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0];
    jpeg.resize(1024, 7);
    let (new, _) = store_original(&dir, "game", &jpeg).unwrap();
    assert!(new.extension().unwrap().eq_ignore_ascii_case("jpg"));

    // Old sidecar points at the old PNG; a new match writes a new
    // sidecar pointing at the new JPEG. The exact file wins even
    // though a .jpg scan would also see the old file.
    write_sidecar(
        &dir,
        "game",
        "steam:1",
        "Steam",
        "https://cdn.akamai.steamstatic.com/x.jpg",
        jpg.file_name().unwrap().to_str().unwrap(),
    )
    .unwrap();
    write_sidecar(
        &dir,
        "game",
        "steam:2",
        "Steam",
        "https://cdn.akamai.steamstatic.com/y.jpg",
        new.file_name().unwrap().to_str().unwrap(),
    )
    .unwrap();
    assert_eq!(
        find_cached(&dir, "game", "steam:2").as_deref(),
        Some(new.as_path())
    );
    assert!(jpg.is_file(), "previous original preserved");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn legacy_or_traversing_sidecars_fail_closed() {
    let dir = test_dir("legacy");
    let (original, _) = store_original(&dir, "game", &fake_png(3)).unwrap();
    std::fs::write(dir.join("game.json"), "{}").unwrap();
    assert!(find_cached(&dir, "game", "steam:1").is_none());
    assert!(
        dir.join("game.json").exists(),
        "unreadable sidecar not deleted on lookup"
    );
    assert!(original.is_file());

    let outside = dir.parent().unwrap().join("outside-assoc.png");
    std::fs::write(&outside, fake_png(4)).unwrap();
    std::fs::write(
        dir.join("game.json"),
        serde_json::json!({
            "matchKey": "steam:1",
            "originalFile": "../outside-assoc.png",
        })
        .to_string(),
    )
    .unwrap();
    assert!(
        find_cached(&dir, "game", "steam:1").is_none(),
        "path traversal must never resolve"
    );
    assert!(outside.is_file());
    let _ = std::fs::remove_file(&outside);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn concurrent_association_writes_leave_one_consistent_record() {
    let dir = test_dir("concurrent");
    let threads: Vec<_> = (0..8u8)
        .map(|seed| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let (original, _) = store_original(&dir, "game", &fake_png(seed)).unwrap();
                write_sidecar(
                    &dir,
                    "game",
                    &format!("steam:{seed}"),
                    "Steam",
                    "https://cdn.akamai.steamstatic.com/x.jpg",
                    original.file_name().unwrap().to_str().unwrap(),
                )
                .unwrap();
                original
            })
        })
        .collect();
    let mut originals = Vec::new();
    for thread in threads {
        originals.push(thread.join().unwrap());
    }
    let sidecar = read_sidecar(&dir, "game").expect("one intact sidecar");
    let referenced = dir.join(&sidecar.original_file);
    assert!(
        originals.contains(&referenced),
        "sidecar must reference one of the atomically written originals"
    );
    assert!(referenced.is_file());
    let key_id: u8 = sidecar
        .match_key
        .strip_prefix("steam:")
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        std::fs::read(&referenced).unwrap(),
        fake_png(key_id),
        "referenced original belongs to the recorded match"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn match_key_identity_is_stable_and_association_scoped() {
    let media = radial_media::models::MediaResult {
        app_id: "570".into(),
        ..Default::default()
    };
    // The override lookup is read-only; use an identity that cannot
    // collide with a real Fix Match entry.
    let uid = "test-association-never-overridden-9f3c";
    assert_eq!(
        match_key_for(uid, "Dota 2", "", &media),
        "steam:570",
        "resolver-matched Steam identity wins"
    );
    let igdb = radial_media::models::MediaResult {
        igdb_game_id: "1234".into(),
        ..Default::default()
    };
    assert_eq!(match_key_for(uid, "Game", "", &igdb), "igdb:1234");
    let none = radial_media::models::MediaResult::default();
    assert_eq!(match_key_for(uid, "Some Game!", "999", &none), "steam:999");
    assert_eq!(
        match_key_for(uid, "Some Game!", "", &none),
        "name:some game"
    );
}

fn raw_sidecar(dir: &Path, version: u64, file_name: &str, url: &str, manual: bool) -> String {
    let raw = serde_json::json!({
        "version": version,
        "matchKey": "steam:1245620",
        "originalFile": file_name,
        "sourceUrl": url,
        "artworkType": "portrait",
        "manual": manual,
    })
    .to_string();
    std::fs::write(dir.join("game.json"), &raw).unwrap();
    raw
}

#[test]
fn non_manual_landscape_sidecars_always_flag_but_v3_portrait_and_manual_do_not() {
    let dir = test_dir("legacy-v2-header");
    let (original, _) = store_original(&dir, "game", &fake_png(5)).unwrap();
    let file_name = original.file_name().unwrap().to_str().unwrap().to_owned();
    let header =
        "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1245620/x/header.jpg";

    // v1 header flagged.
    raw_sidecar(&dir, 1, &file_name, header, false);
    assert!(is_legacy_landscape_sidecar(&dir, "game", "steam:1245620"));

    // v2 sidecar mislabeled as "portrait" (old URL-only heuristic): its
    // header URL still marks it as a legacy landscape.
    raw_sidecar(&dir, 2, &file_name, header, false);
    assert!(is_legacy_landscape_sidecar(&dir, "game", "steam:1245620"));

    // A v2 portrait URL is not a landscape and is never rechecked.
    raw_sidecar(
        &dir,
        2,
        &file_name,
        "https://images.igdb.com/igdb/image/upload/t_cover_big/x.jpg",
        false,
    );
    assert!(!is_legacy_landscape_sidecar(&dir, "game", "steam:1245620"));

    // Explicit/manual landscape art always wins: never rechecked.
    raw_sidecar(&dir, 2, &file_name, header, true);
    assert!(!is_legacy_landscape_sidecar(&dir, "game", "steam:1245620"));

    // Non-manual v3 landscape is rechecked too; manual never is.
    write_sidecar(
        &dir,
        "game",
        "steam:1245620",
        "Steam",
        "https://cdn.akamai.steamstatic.com/steam/apps/1245620/header.jpg",
        &file_name,
    )
    .unwrap();
    assert_eq!(read_sidecar(&dir, "game").unwrap().version, 3);
    assert!(read_sidecar(&dir, "game").unwrap().is_landscape);
    assert!(is_legacy_landscape_sidecar(&dir, "game", "steam:1245620"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sidecar_v3_classifies_shape_from_pixels_over_url_hints() {
    let dir = test_dir("legacy-dims");
    let (original, _) = store_original(&dir, "game", &fake_png(6)).unwrap();
    let file_name = original.file_name().unwrap().to_str().unwrap().to_owned();
    let header = "https://shared.akamai.steamstatic.com/steam/apps/1245620/x/header.jpg";
    // Validated 600x900 pixels win over a misleading header URL.
    write_sidecar_entry(
        &dir,
        "game",
        "steam:1245620",
        "Resolver",
        header,
        &file_name,
        600,
        900,
        false,
        SIDECAR_VERSION,
    )
    .unwrap();
    assert!(!read_sidecar(&dir, "game").unwrap().is_landscape);
    // Validated 460x215 pixels are landscape regardless of URL.
    write_sidecar_entry(
        &dir,
        "game",
        "steam:1245620",
        "Resolver",
        "https://images.igdb.com/x.jpg",
        &file_name,
        460,
        215,
        false,
        SIDECAR_VERSION,
    )
    .unwrap();
    assert!(read_sidecar(&dir, "game").unwrap().is_landscape);
    let _ = std::fs::remove_dir_all(&dir);
}
