use super::super::cache;
use super::super::candidates::PickCandidate;
use super::super::pick::{resolve_with_candidates, Outcome};
use super::*;
use crate::artwork_queue::RetryKind;
use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};
use std::io::Cursor;

fn test_dir(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "radiallauncher-resolve-{tag}-{}-{seq}",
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

#[test]
fn resolver_candidates_follow_cover_poster_localhero_precedence() {
    let media = radial_media::models::MediaResult {
        cover_url: "https://cdn.akamai.steamstatic.com/steam/apps/1/library_600x900.jpg".into(),
        poster_url: "https://images.igdb.com/igdb/image/upload/t_cover_big/x.jpg".into(),
        local_hero_path: r"C:\art\hero.jpg".into(),
        ..Default::default()
    };
    let ordered = ordered_resolver_candidates(&media);
    assert_eq!(ordered.len(), 3);
    assert!(ordered[0].1.contains("steamstatic"), "{ordered:?}");
    assert!(ordered[1].1.contains("igdb"), "{ordered:?}");
    assert!(ordered[2].1.contains("hero"), "{ordered:?}");

    let sparse = radial_media::models::MediaResult {
        poster_url: "https://images.igdb.com/p.jpg".into(),
        ..Default::default()
    };
    let ordered = ordered_resolver_candidates(&sparse);
    assert_eq!(ordered.len(), 1);
    assert!(ordered[0].1.contains("igdb"));
}

#[test]
fn remote_url_validation_rejects_unsafe_destinations() {
    let accepted = [
        "https://cdn.akamai.steamstatic.com/steam/apps/570/header.jpg",
        "https://images.igdb.com/igdb/image/upload/t_cover_big/abc.jpg",
        "https://upload.wikimedia.org/wikipedia/en/thumb/x.jpg",
        "https://cdn.steamgriddb.com/grid/1.png",
    ];
    for url in accepted {
        assert!(validate_remote_image_url(url).is_some(), "accept {url}");
    }

    let rejected = [
        "http://cdn.akamai.steamstatic.com/x.jpg", // not HTTPS
        "https://localhost/x.jpg",
        "https://127.0.0.1/x.jpg",
        "https://10.0.0.5/x.jpg",
        "https://192.168.1.20/x.jpg",
        "https://172.16.0.9/x.jpg",
        "https://[::1]/x.jpg",
        "https://user:pass@cdn.akamai.steamstatic.com/x.jpg", // credentials in URL
        "https://evil.example.com/x.jpg",                     // unlisted host
        "https://evilsteamstatic.com/x.jpg",                  // lookalike suffix
        "https://steamstatic.com.evil.com/x.jpg",             // suffix trick
        "file:///C:/Windows/win.ini",
        "not a url",
    ];
    for url in rejected {
        assert!(validate_remote_image_url(url).is_none(), "reject {url}");
    }
    assert!(
        validate_remote_image_url("https://media.example.com/img/1.jpg").is_none(),
        "only allowlisted provider CDN hosts are accepted"
    );
}

#[test]
fn local_candidates_require_trusted_roots_and_prefer_portrait_files() {
    let base = test_dir("locals");
    let allowed_root = base.join("profile");
    let outside = base.join("outside");
    std::fs::create_dir_all(&allowed_root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    let outside_file = outside.join("evil.jpg");
    std::fs::write(&outside_file, image_bytes(120, 90, [255, 0, 0, 255])).unwrap();
    let inside_file = allowed_root.join("cover.jpg");
    std::fs::write(&inside_file, image_bytes(120, 90, [0, 180, 0, 255])).unwrap();
    let portrait_file = allowed_root.join("portrait.jpg");
    let portrait_bytes = image_bytes(320, 480, [20, 40, 220, 255]);
    std::fs::write(&portrait_file, &portrait_bytes).unwrap();

    let roots = vec![allowed_root.canonicalize().unwrap()];
    // Outside-root file rejected even when listed first.
    let only_outside = vec![outside_file.to_string_lossy().into_owned()];
    assert!(thumb_from_local_candidates(&base, "game", &only_outside, &roots).is_none());

    // Single usable landscape still yields the normalized derivative.
    let single = vec![
        outside_file.to_string_lossy().into_owned(),
        inside_file.to_string_lossy().into_owned(),
    ];
    let thumb = thumb_from_local_candidates(&base, "game", &single, &roots).unwrap();
    assert!(thumb.contains("thumbnails"), "{thumb}");
    let decoded = image::load_from_memory(&std::fs::read(&thumb).unwrap()).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (440, 660));
    assert!(inside_file.is_file(), "original inside file untouched");

    // A later portrait local file beats the earlier landscape local file.
    let ordered = vec![
        inside_file.to_string_lossy().into_owned(),
        portrait_file.to_string_lossy().into_owned(),
    ];
    let candidates = vec![
        PickCandidate::local("Resolver", inside_file.clone()),
        PickCandidate::local("Resolver", portrait_file.clone()),
    ];
    let mut never_called = |_url: &str| -> Result<Vec<u8>, RetryKind> {
        panic!("local candidate must not touch the network");
    };
    let outcome = resolve_with_candidates(
        &base,
        "pick",
        "steam:1",
        false,
        false,
        &candidates,
        &mut never_called,
    );
    assert!(matches!(outcome, Outcome::Ready(_)));
    let sidecar = cache::read_sidecar(&base, "pick").expect("local pick sidecar");
    assert_eq!(
        std::fs::read(base.join(&sidecar.original_file)).unwrap(),
        portrait_bytes,
        "portrait bytes won over the earlier landscape"
    );
    assert!(!sidecar.is_landscape);
    let _ = thumb_from_local_candidates(&base, "game2", &ordered, &roots);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn remote_candidate_stores_original_and_redacts_sidecar_url() {
    let dir = test_dir("remote");
    let jpeg = std::sync::Arc::new(image_bytes(320, 480, [200, 60, 60, 255]));
    let url =
        "https://cdn.akamai.steamstatic.com/steam/apps/1/library_600x900.jpg?token=SECRET&x=1";
    let download = move |requested: &str| {
        assert_eq!(requested, url);
        Some((*jpeg).clone())
    };
    let result = artwork_from_remote_candidate(&dir, "game", "steam:1", "Resolver", url, &download)
        .expect("remote candidate normalized");
    assert!(result.contains("game-card-v7."), "{result}");
    assert!(
        std::path::Path::new(&result).is_file(),
        "derivative file exists: {result}"
    );
    // Original preserved alongside; the sidecar names it exactly
    // and has no secret query.
    let sidecar = super::super::cache::read_sidecar(&dir, "game").expect("association sidecar");
    let original = dir.join(&sidecar.original_file);
    assert!(original.is_file(), "original stored: {original:?}");
    assert!(original.extension().unwrap().eq_ignore_ascii_case("jpg"));
    let sidecar_raw = std::fs::read_to_string(dir.join("game.json")).unwrap();
    assert!(
        !sidecar_raw.contains("SECRET"),
        "sidecar must not carry query secrets: {sidecar_raw}"
    );
    assert!(
        sidecar_raw.contains("Resolver"),
        "provenance label kept: {sidecar_raw}"
    );

    // Failed download yields no association and no original.
    let failed =
        artwork_from_remote_candidate(&dir, "game2", "steam:1", "Resolver", url, &|_| None);
    assert!(failed.is_none());
    assert!(!dir.join("game2.json").exists());
    assert!(
        !std::fs::read_dir(&dir).unwrap().any(|entry| entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("game2-")),
        "no orphan original for a failed download"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_cached_original_is_quarantined_not_served() {
    let dir = test_dir("corrupt");
    let stem = "game";
    let match_key = "steam:1";
    // Valid JPEG magic, garbage body: `find_cached`'s signature
    // check alone would happily return it.
    let mut broken = vec![0xff, 0xd8, 0xff, 0xe0];
    broken.resize(700, 0);
    let file_name = format!("{stem}-corrupt.jpg");
    std::fs::write(dir.join(&file_name), &broken).unwrap();
    std::fs::write(
        dir.join(format!("{stem}.json")),
        serde_json::json!({"matchKey": match_key, "originalFile": file_name, "provider": "Steam", "sourceUrl": "https://cdn.akamai.steamstatic.com/steam/apps/1/x/library_600x900.jpg"}).to_string(),
    )
    .unwrap();

    assert!(
        cached_derivative(&dir, stem, match_key).is_none(),
        "undecodable cached original must never be served"
    );
    assert!(
        dir.join(format!("{stem}.json")).exists(),
        "sidecar kept until a valid replacement is obtained"
    );
    assert!(
        dir.join(&file_name).is_file(),
        "original bytes are preserved, never deleted"
    );

    // A valid cached original yields the 440x550 derivative.
    let good = format!("{stem}-good.jpg");
    std::fs::write(dir.join(&good), image_bytes(320, 480, [10, 20, 30, 255])).unwrap();
    std::fs::write(
        dir.join(format!("{stem}.json")),
        serde_json::json!({"matchKey": match_key, "originalFile": good, "provider": "Steam", "sourceUrl": "https://cdn.akamai.steamstatic.com/steam/apps/1/x/library_600x900.jpg"}).to_string(),
    )
    .unwrap();
    let derivative = cached_derivative(&dir, stem, match_key).expect("valid cached derivative");
    let decoded = image::load_from_memory(&std::fs::read(&derivative).unwrap()).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (440, 660));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn prioritized_remote_attempts_prefer_portrait_covers_over_steam_header() {
    let media = radial_media::models::MediaResult {
        app_id: "1245620".into(),
        poster_url: "https://cdn.akamai.steamstatic.com/steam/apps/1245620/header.jpg".into(),
        ..Default::default()
    };
    let attempts = prioritized_remote_attempts(&media, "1245620", None);
    let urls: Vec<&str> = attempts.iter().map(|(_, u)| u.as_str()).collect();
    assert_eq!(
        urls[0],
        "https://cdn.akamai.steamstatic.com/steam/apps/1245620/library_600x900.jpg"
    );
    assert_eq!(
        urls[1],
        "https://cdn.akamai.steamstatic.com/steam/apps/1245620/capsule_616x353.jpg"
    );
    assert_eq!(
        urls.last().copied(),
        Some("https://cdn.akamai.steamstatic.com/steam/apps/1245620/header.jpg")
    );

    let igdb = radial_media::models::MediaResult {
        cover_url: "https://images.igdb.com/igdb/image/upload/t_cover_big/co1234.jpg".into(),
        poster_url: "https://images.igdb.com/igdb/image/upload/t_1080p/sc9999.jpg".into(),
        ..Default::default()
    };
    let igdb_attempts = prioritized_remote_attempts(&igdb, "", None);
    assert_eq!(
        igdb_attempts[0].1,
        "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/co1234.jpg"
    );
    assert_eq!(
        igdb_attempts[1].1,
        "https://images.igdb.com/igdb/image/upload/t_cover_big/co1234.jpg"
    );
}
