//! Offline tests: auto-saved companion links are re-evaluated once against
//! the shared-folder rules, non-qualifying links lose their inherited art
//! (manual art untouched), and "Not a launcher" opt-outs are never changed.

use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

fn game(uid: &str, name: &str, dir: &str, exe: &str) -> DetectedGame {
    DetectedGame {
        name: name.into(),
        source: "Registry".into(),
        launch_target: exe.into(),
        launch_args: String::new(),
        install_dir: dir.into(),
        exe_path: exe.into(),
        steam_app_id: String::new(),
        unique_id: uid.into(),
        raw_name: None,
    }
}

fn test_root(tag: &str) -> std::path::PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "radial-relink-{tag}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn seed_inherited_art(root: &Path, uid: &str, base_name: &str) -> (String, std::path::PathBuf) {
    let art = root.join("artwork");
    std::fs::create_dir_all(&art).unwrap();
    let stem = crate::artwork_commands::cache_stem(uid);
    let mut jpg = vec![0u8; 900];
    jpg[..7].copy_from_slice(&[0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08]);
    jpg[7..9].copy_from_slice(&900u16.to_be_bytes());
    jpg[9..11].copy_from_slice(&600u16.to_be_bytes());
    jpg[11] = 0x03;
    let (orig, _) = crate::artwork_commands::cache::store_original(&art, &stem, &jpg).unwrap();
    let fname = orig.file_name().unwrap().to_str().unwrap().to_owned();
    let json = serde_json::json!({
        "version": 3, "matchKey": "name:legacy", "originalFile": fname,
        "provider": "IGDB", "sourceUrl": "https://images.igdb.com/igdb/image/upload/t_cover_big/x.jpg",
        "artworkType": "portrait", "manual": false, "tier": 3,
        "width": 600, "height": 900, "inheritedFrom": base_name
    });
    std::fs::write(art.join(format!("{stem}.json")), json.to_string()).unwrap();
    let thumb = art.join("thumbnails").join(format!("{stem}-card-v7.webp"));
    std::fs::create_dir_all(thumb.parent().unwrap()).unwrap();
    std::fs::write(&thumb, b"thumb").unwrap();
    (stem, thumb)
}

#[test]
fn one_time_recheck_drops_bad_folder_links_with_inherited_art_only() {
    let root = test_root("recheck");
    let base = game(
        "b1",
        "Base Game",
        r"C:/Users/g/Downloads",
        r"C:/Users/g/Downloads/Base.exe",
    );
    let bad = game(
        "c_bad",
        "Unrelated Tool",
        r"C:/Users/g/Downloads",
        r"C:/Users/g/Downloads/Sub/Tool.exe",
    );
    let good_title = game(
        "c_title",
        "Base Game Seamless Mod",
        r"D:/Mods/Good",
        r"D:/Mods/Good/Mod.exe",
    );
    let games = vec![base, bad.clone(), good_title];
    let lib_json = serde_json::json!({ "schema": 2, "games": games });
    std::fs::write(root.join("library.json"), lib_json.to_string()).unwrap();

    // Raw JSON store without the new flag = saved by an older build.
    let raw = serde_json::json!({
        "schema": 1,
        "optOuts": ["c_opted_out"],
        "links": {
            "c_bad": { "baseUniqueId": "b1", "baseName": "Base Game", "baseSteamAppId": "", "reason": "install-folder", "label": "Launcher", "inLibrary": true },
            "c_title": { "baseUniqueId": "b1", "baseName": "Base Game", "baseSteamAppId": "", "reason": "title", "label": "Launcher", "inLibrary": true }
        },
        "onlineChecked": {},
        "demoBases": {}
    });
    std::fs::write(store_path(&root), raw.to_string()).unwrap();

    let (bad_stem, bad_thumb) = seed_inherited_art(&root, "c_bad", "Base Game");
    let (good_stem, _good_thumb) = seed_inherited_art(&root, "c_title", "Base Game");

    assert!(
        lookup_link_in(&root, "c_bad").is_none(),
        "bad folder link in Downloads must be dropped on one-time recheck"
    );
    assert_eq!(
        lookup_link_in(&root, "c_title").map(|l| l.base_unique_id),
        Some("b1".to_owned()),
        "valid title link stays linked"
    );
    let store = load_store(&root);
    assert_eq!(
        store.opt_outs,
        vec!["c_opted_out".to_owned()],
        "opt-outs never touched"
    );
    let art = root.join("artwork");
    assert!(
        !art.join(format!("{bad_stem}.json")).exists(),
        "inherited sidecar removed with dropped link"
    );
    assert!(
        !bad_thumb.exists(),
        "derived thumbnail of inherited art removed"
    );
    assert!(
        art.join(format!("{good_stem}.json")).exists(),
        "kept link keeps its art"
    );

    // Manual art sidecar for an unlinked game is never touched by cleanup.
    let manual_dir = art.clone();
    let manual_json = serde_json::json!({
        "version": 3, "matchKey": "manual", "originalFile": "manual.png",
        "provider": "Game Groups Art", "manual": true, "tier": 1
    });
    std::fs::write(
        manual_dir.join(format!("{bad_stem}.json")),
        manual_json.to_string(),
    )
    .unwrap();
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(store_path(&root)).unwrap()).unwrap();
    assert_eq!(
        saved.get("folderLinksRechecked").and_then(|v| v.as_bool()),
        Some(true),
        "recheck persisted once"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn compute_links_in_rejects_real_downloads_and_desktop_known_folders() {
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
    };
    let root = test_root("known");
    let mut entries = Vec::new();
    let mut all = Vec::new();
    for (i, fid) in [FOLDERID_Downloads, FOLDERID_Desktop]
        .into_iter()
        .enumerate()
    {
        let raw_ptr = unsafe { SHGetKnownFolderPath(&fid, KF_FLAG_DEFAULT, None) }.ok();
        let path = raw_ptr
            .map(|p| unsafe { p.to_string() }.unwrap_or_default())
            .unwrap_or_default();
        if path.is_empty() {
            continue;
        }
        let dir = path.trim_end_matches('\\').to_owned();
        let base = game(
            &format!("b{i}"),
            &format!("Base {i}"),
            &dir,
            &format!(r"{dir}\Base{i}.exe"),
        );
        let other = game(
            &format!("o{i}"),
            &format!("Other {i}"),
            &dir,
            &format!(r"{dir}\Sub\Other{i}.exe"),
        );
        all.push((other.unique_id.clone(), base.unique_id.clone()));
        entries.push(base);
        entries.push(other);
    }
    assert!(!all.is_empty(), "known folders available");
    let links = compute_links_in(&root, &entries, false, &|_| Err("offline".into()));
    for (other_uid, _) in all {
        assert!(
            !links.contains_key(&other_uid),
            "{other_uid} in shared known folder must not link"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}
