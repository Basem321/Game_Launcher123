//! Offline tests for companion links, "Not a launcher" opt-outs, Demo
//! strict-match inheritance and base-media resolution (injected lookups).

use super::*;
use radial_core::models::DetectedGame;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn game(uid: &str, name: &str, app: &str, dir: &str, exe: &str) -> DetectedGame {
    DetectedGame {
        name: name.into(),
        source: "Steam".into(),
        launch_target: exe.into(),
        launch_args: String::new(),
        install_dir: dir.into(),
        exe_path: exe.into(),
        steam_app_id: app.into(),
        unique_id: uid.into(),
        raw_name: None,
    }
}

fn test_root(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "radial-companions-{tag}-{}-{seq}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn companion_inherits_base_media_but_keeps_own_launch_target_and_identity() {
    let root = test_root("inherit");
    let base = game(
        "FS_bloodborne",
        "Bloodborne",
        "",
        r"C:\Games\Bloodborne",
        r"C:\Games\Bloodborne\Bloodborne.exe",
    );
    let comp = game(
        "Reg_yharnam",
        "Yharnam Together: Bloodborne Seamless Co-op",
        "",
        r"C:\Games\Yharnam Together",
        r"C:\Games\Yharnam Together\BLauncher.exe",
    );
    let games = vec![base.clone(), comp.clone()];
    let links = compute_links_in(&root, &games, false, &|_| Err("offline".into()));
    let link = links.get("Reg_yharnam").expect("companion link");
    assert_eq!(link.label, "Launcher");
    assert_eq!(link.base_unique_id, "FS_bloodborne");
    assert_eq!(link.base_name, "Bloodborne");
    assert!(link.in_library);
    assert!(
        lookup_link_in(&root, "FS_bloodborne").is_none(),
        "base is never a companion"
    );
    // The companion keeps its own name, exe, identity and therefore playtime.
    assert_eq!(comp.name, "Yharnam Together: Bloodborne Seamless Co-op");
    assert_eq!(comp.exe_path, r"C:\Games\Yharnam Together\BLauncher.exe");
    assert_ne!(comp.exe_path, base.exe_path);
    assert_eq!(comp.unique_id, "Reg_yharnam");
    // Media inheritance resolves to the base game, and Fix Match disables it.
    let base_ref = link_as_base_ref(&root, "Reg_yharnam").expect("base ref");
    assert_eq!(base_ref.unique_id, "FS_bloodborne");
    assert_eq!(base_ref.steam_app_id, "");
    assert!(crate::companion_commands::media_inheritance_base(&root, "Reg_yharnam").is_some());
    std::fs::write(
        root.join("overrides.json"),
        r#"{"Reg_yharnam":"steam:999"}"#,
    )
    .unwrap();
    assert!(
        crate::companion_commands::media_inheritance_base(&root, "Reg_yharnam").is_none(),
        "an explicit user match overrides inherited media"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn store_entry_with_own_app_id_stays_normal_in_companion_links() {
    let root = test_root("store");
    let base = game(
        "FS_bloodborne",
        "Bloodborne",
        "",
        r"C:\Games\Bloodborne",
        r"C:\Games\Bloodborne\bb.exe",
    );
    let steam_comp = game(
        "Steam_99999",
        "Bloodborne Seamless Co-op",
        "99999",
        r"C:\Steam\Mod",
        r"C:\Steam\Mod\launcher.exe",
    );
    let links = compute_links_in(
        &root,
        &[base, steam_comp],
        false,
        &|_| Err("offline".into()),
    );
    assert!(
        links.is_empty(),
        "own store AppID entry is never linked as a companion"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn not_a_launcher_opt_out_survives_rescans_and_never_relinks() {
    let root = test_root("optout");
    let base = game(
        "FS_bloodborne",
        "Bloodborne",
        "",
        r"C:\Games\Bloodborne",
        r"C:\Games\Bloodborne\bb.exe",
    );
    let comp = game(
        "Reg_yharnam",
        "Yharnam Together: Bloodborne Seamless Co-op",
        "",
        r"C:\Games\Yharnam",
        r"C:\Games\Yharnam\BLauncher.exe",
    );
    let games = vec![base, comp];
    let first = compute_links_in(&root, &games, false, &|_| Err("offline".into()));
    assert!(first.contains_key("Reg_yharnam"));
    unlink_companion_in(&root, "Reg_yharnam").unwrap();
    assert!(lookup_link_in(&root, "Reg_yharnam").is_none());
    assert!(load_store(&root)
        .opt_outs
        .iter()
        .any(|id| id == "Reg_yharnam"));
    // A rescan recomputes links (even with online lookup available): opt-out wins.
    let again = compute_links_in(&root, &games, true, &|_| {
        Ok(Some(("Bloodborne".into(), "12345".into())))
    });
    assert!(
        !again.contains_key("Reg_yharnam"),
        "opt-out must survive rescans"
    );
    assert!(lookup_link_in(&root, "Reg_yharnam").is_none());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn companion_without_library_base_links_only_on_exact_full_title_online_match() {
    let root = test_root("online");
    let comp = game(
        "Reg_yharnam",
        "Yharnam Together: Bloodborne Seamless Co-op",
        "",
        r"C:\Games\Yharnam",
        r"C:\Games\Yharnam\BLauncher.exe",
    );
    let links = compute_links_in(&root, std::slice::from_ref(&comp), true, &|q| {
        if q == "Bloodborne" {
            Ok(Some(("Bloodborne".into(), "12345".into())))
        } else {
            Ok(None)
        }
    });
    let link = links.get("Reg_yharnam").expect("online companion link");
    assert_eq!(link.base_unique_id, "Steam_12345");
    assert_eq!(link.base_name, "Bloodborne");
    assert_eq!(link.reason, "online-title");
    assert!(!link.in_library);

    // A non-identical online title never links (no fuzzy/partial matching).
    let root2 = test_root("online2");
    let links2 = compute_links_in(&root2, &[comp], true, &|_| {
        Ok(Some(("Bloodborne Remastered".into(), "777".into())))
    });
    assert!(links2.is_empty());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&root2);
}

#[test]
fn demo_inherits_only_on_strict_full_title_match() {
    let root = test_root("demo");
    let lib = vec![game(
        "g1",
        "Fart Together",
        "123",
        r"C:\Games\Fart",
        r"C:\Games\Fart\Fart.exe",
    )];
    let hit = demo_base_in(&root, "demo1", "Fart Together Demo", &lib, false, &|_| {
        Err("offline".into())
    });
    assert_eq!(hit.expect("strict demo base").unique_id, "g1");
    for name in [
        "Fart Together 2 Demo",
        "Fart Demo",
        "Fart Together Deluxe Demo",
    ] {
        let none = demo_base_in(&root, "d", name, &lib, false, &|_| Err("offline".into()));
        assert!(none.is_none(), "{name} must not inherit");
    }
    // Online: only an exact full-title result is accepted.
    let online_hit = demo_base_in(&root, "demo2", "Fart Together Playtest", &[], true, &|q| {
        assert_eq!(q, "Fart Together");
        Ok(Some(("Fart Together".into(), "123".into())))
    });
    assert_eq!(online_hit.expect("online demo base").steam_app_id, "123");
    let fuzzy = demo_base_in(&root, "demo3", "Fart Together Beta", &[], true, &|_| {
        Ok(Some(("Fart Together Deluxe".into(), "123".into())))
    });
    assert!(
        fuzzy.is_none(),
        "non-identical online title is never inherited"
    );
    let _ = std::fs::remove_dir_all(&root);
}
