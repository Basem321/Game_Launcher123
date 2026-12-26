//! Offline tests: unknown-origin leftover originals are never turned into
//! trusted sidecars, and Recovered sidecars keep showing until replaced.

use super::recover_orphaned_artwork_in;
use crate::artwork_provenance::purge_unprovenanced_sidecars;
use std::sync::atomic::{AtomicU64, Ordering};

fn test_dir(tag: &str) -> std::path::PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "radial-mig-prov-{tag}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("artwork")).unwrap();
    dir
}

fn fake_jpeg() -> Vec<u8> {
    let mut jpg = vec![0u8; 900];
    jpg[..7].copy_from_slice(&[0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08]);
    jpg[7..9].copy_from_slice(&215u16.to_be_bytes());
    jpg[9..11].copy_from_slice(&460u16.to_be_bytes());
    jpg[11] = 0x03;
    jpg
}

#[test]
fn unknown_origin_leftover_is_left_on_disk_and_never_given_invented_source() {
    let dir = test_dir("orphan");
    let stem = crate::artwork_commands::cache_stem("Steam_5208630");
    std::fs::write(
        dir.join("library.json"),
        r#"{"schema":2,"games":[{"Name":"Sample Demo","SteamAppId":"5208630","UniqueId":"Steam_5208630"}]}"#,
    )
    .unwrap();
    let orig_name = format!("{stem}-0123456789abcdef.jpg");
    let orig_path = dir.join("artwork").join(&orig_name);
    std::fs::write(&orig_path, fake_jpeg()).unwrap();

    let n = recover_orphaned_artwork_in(&dir);
    assert_eq!(
        n, 0,
        "unknown-origin orphan is not recovered into a sidecar"
    );
    assert!(
        !dir.join("artwork").join(format!("{stem}.json")).exists(),
        "no sidecar with invented provider/sourceUrl may be written"
    );
    assert!(orig_path.is_file(), "leftover original stays on disk");
    // And no Recovered sidecar with a fabricated URL exists in the directory.
    for e in std::fs::read_dir(dir.join("artwork")).unwrap().flatten() {
        let raw = std::fs::read_to_string(e.path()).unwrap_or_default();
        assert!(
            !raw.contains("\"Recovered\""),
            "must not record invented Recovered provider"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recheck_entries_with_recovered_provider_are_kept_until_replaced() {
    let dir = test_dir("rec-keep");
    let art = dir.join("artwork");
    let stem = "deadbeefcafebabe";
    let orig_name = format!("{stem}-0011223344556677.jpg");
    std::fs::write(art.join(&orig_name), fake_jpeg()).unwrap();
    // Non-Steam Recovered sidecar (name: key, empty sourceUrl) previously purged at startup.
    let rec_json = serde_json::json!({
        "version": 3, "matchKey": "name:legacy game", "originalFile": orig_name,
        "provider": "Recovered", "sourceUrl": "", "artworkType": "landscape",
        "manual": false, "width": 460, "height": 215
    });
    std::fs::write(art.join(format!("{stem}.json")), rec_json.to_string()).unwrap();

    purge_unprovenanced_sidecars(&dir);
    assert!(
        art.join(format!("{stem}.json")).exists(),
        "Recovered sidecar must keep showing until a verified image replaces it"
    );
    assert!(art.join(&orig_name).is_file(), "original not removed");
    let _ = std::fs::remove_dir_all(&dir);
}
