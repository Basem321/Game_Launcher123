//! BUG-087 (backend binding) regression tests. Resolution is
//! exercised exactly as `launch_game_sync` uses it, minus the final
//! ShellExecute: find the backend record by id, then derive and
//! validate target/args/working-dir from that record alone.

use super::trusted_launch::{find_record, resolve_from_record};
use super::trusted_records::{
    records_from_library_cache, records_from_manual_registry, TrustedRecord,
};
use radial_core::models::DetectedGame;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "radial-trusted-{tag}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temp root");
    dir
}

fn touch(path: &Path) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(path, b"").expect("touch fixture");
}

fn record() -> TrustedRecord {
    TrustedRecord {
        unique_id: "steam_440".to_owned(),
        name: "Team Fortress 2".to_owned(),
        source: "Steam".to_owned(),
        launch_target: String::new(),
        exe_path: String::new(),
        launch_args: String::new(),
        working_dir: String::new(),
        install_dir: String::new(),
        steam_app_id: "440".to_owned(),
    }
}

fn detected(exe_path: &str, install_dir: &str) -> DetectedGame {
    DetectedGame {
        name: "Fixture Game".to_owned(),
        source: "Steam".to_owned(),
        launch_target: String::new(),
        launch_args: "-windowed".to_owned(),
        install_dir: install_dir.to_owned(),
        exe_path: exe_path.to_owned(),
        steam_app_id: "440".to_owned(),
        unique_id: "steam_440".to_owned(),
        raw_name: None,
    }
}

fn resolve(
    records: &[TrustedRecord],
    uid: &str,
) -> Result<super::trusted_launch::ResolvedLaunch, String> {
    let found = find_record(records, uid, "").ok_or_else(|| "not registered".to_owned())?;
    resolve_from_record(&found)
}

#[test]
fn arbitrary_existing_exe_path_is_rejected_without_a_matching_record() {
    let root = temp_root("arbitrary");
    let evil = root.join("evil.exe");
    touch(&evil);
    let install = root.join("game");
    let legit = install.join("Game.exe");
    touch(&legit);
    let mut legit_record = record();
    legit_record.exe_path = legit.to_string_lossy().into_owned();
    legit_record.install_dir = install.to_string_lossy().into_owned();
    let records = vec![legit_record];
    // A frontend-supplied path used AS the id finds no record…
    assert!(find_record(&records, evil.to_str().unwrap(), "").is_none());
    assert!(resolve(&records, evil.to_str().unwrap()).is_err());
    // …and neither does an unknown id, however plausible.
    assert!(find_record(&records, "steam_999999", "").is_none());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn discovered_game_resolves_from_its_record_not_from_frontend_strings() {
    let root = temp_root("discovered");
    let install = root.join("game");
    let exe = install.join("Game.exe");
    touch(&exe);
    let mut rec = record();
    rec.exe_path = exe.to_string_lossy().into_owned();
    rec.install_dir = install.to_string_lossy().into_owned();
    rec.launch_args = "-windowed -dx11".to_owned();
    let records = vec![rec];
    // Case-insensitive id match, exactly like the real frontend ids.
    let resolved = resolve(&records, "STEAM_440").expect("discovered game resolves");
    assert_eq!(resolved.target, exe.to_string_lossy());
    assert_eq!(
        resolved.args, "-windowed -dx11",
        "recorded args stay compatible"
    );
    assert_eq!(
        resolved.working_dir.as_deref(),
        Some(install.as_path()),
        "working dir derives from the record's install dir"
    );
    assert_eq!(resolved.unique_id, "steam_440");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn manual_entries_resolve_via_shortcut_and_bare_records() {
    let root = temp_root("manual");
    let shortcut = root.join("Desktop").join("Fixture Game.lnk");
    touch(&shortcut);
    let mut rec = record();
    rec.unique_id = "Manual_FixtureGame".to_owned();
    rec.source = "Manual".to_owned();
    rec.steam_app_id.clear();
    rec.launch_target = shortcut.to_string_lossy().into_owned();
    rec.exe_path = shortcut.to_string_lossy().into_owned();
    // No install dir at all: the exact recorded shortcut must pass.
    let resolved = resolve_from_record(&rec).expect("manual shortcut record resolves");
    assert_eq!(resolved.target, shortcut.to_string_lossy());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn manual_registry_file_is_an_explicit_trusted_registration() {
    let root = temp_root("registry");
    let install = root.join("game");
    let exe = install.join("Game.exe");
    touch(&exe);
    let mut game = detected(exe.to_str().unwrap(), install.to_str().unwrap());
    game.source = "Steam".to_owned(); // hand-written claim…
    let path = root.join("games.json");
    std::fs::write(&path, serde_json::to_string(&vec![game]).unwrap()).unwrap();
    let records = records_from_manual_registry(&path);
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0].source, "Manual",
        "…is forced back to Manual, mirroring the ManualProvider"
    );
    let resolved = resolve(&records, "steam_440").expect("registered manual game resolves");
    assert_eq!(resolved.target, exe.to_string_lossy());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn library_cache_records_resolve() {
    let root = temp_root("cache");
    let install = root.join("game");
    let exe = install.join("Game.exe");
    touch(&exe);
    let game = detected(exe.to_str().unwrap(), install.to_str().unwrap());
    let path = root.join("library.json");
    let wrapped = serde_json::json!({
        "schema": 2,
        "games": serde_json::to_value(vec![game]).unwrap(),
    });
    std::fs::write(&path, wrapped.to_string()).unwrap();
    let records = records_from_library_cache(&path);
    let resolved = resolve(&records, "steam_440").expect("cached discovered game resolves");
    assert_eq!(resolved.target, exe.to_string_lossy());
    assert_eq!(resolved.args, "-windowed");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn steam_and_store_protocols_from_records_still_work() {
    // Steam record with only an AppID: rungameid fallback from the record.
    let steam = resolve_from_record(&record()).expect("steam record resolves");
    assert_eq!(steam.target, "steam://rungameid/440");

    for (label, target) in [
        (
            "epic",
            "com.epicgames.launcher://apps/fortnite?action=launch",
        ),
        ("gog", "goggalaxy://openGameView/123"),
        ("ubisoft", "uplay://launch/123/0"),
        ("ea", "origin://launchgame/123"),
        ("battlenet", "battlenet://12345"),
        ("xbox", r"shell:AppsFolder\Microsoft.X!App"),
        ("steam-uri", "steam://rungameid/570"),
    ] {
        let mut rec = record();
        rec.unique_id = format!("{label}_1");
        rec.steam_app_id.clear();
        rec.launch_target = target.to_owned();
        let resolved =
            resolve_from_record(&rec).unwrap_or_else(|e| panic!("{label} must resolve: {e}"));
        assert_eq!(resolved.target, target, "{label}");
    }

    // Unsupported protocols and the blocked Spacewar id never resolve.
    // (With no Steam fallback on the record there is nothing legal
    // left; the mshta URI itself is never executed either way.)
    let mut evil = record();
    evil.steam_app_id.clear();
    evil.launch_target = "mshta://evil.example".to_owned();
    assert!(resolve_from_record(&evil).is_err());
    let mut spacewar = record();
    spacewar.steam_app_id = "480".to_owned();
    assert!(resolve_from_record(&spacewar).is_err());
}

#[test]
fn steam_app_id_is_only_a_record_lookup_key() {
    let root = temp_root("steamlookup");
    let mut rec = record();
    rec.install_dir = root.to_string_lossy().into_owned();
    let records = vec![rec.clone()];
    assert_eq!(
        find_record(&records, "", "440").unwrap().unique_id,
        "steam_440"
    );
    assert!(find_record(&records, "", "480").is_none());
    assert!(find_record(&records, "", "not-a-number").is_none());
    rec.steam_app_id = "440".to_owned();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn malicious_working_dir_and_traversal_targets_are_rejected() {
    let root = temp_root("evilwd");
    let install = root.join("game");
    let exe = install.join("Game.exe");
    touch(&exe);
    let elsewhere = root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();

    // Recorded working dir outside the game folder: never used.
    let mut rec = record();
    rec.exe_path = exe.to_string_lossy().into_owned();
    rec.install_dir = install.to_string_lossy().into_owned();
    rec.working_dir = elsewhere.to_string_lossy().into_owned();
    let resolved = resolve_from_record(&rec).expect("game itself still resolves");
    assert_ne!(resolved.working_dir.as_deref(), Some(elsewhere.as_path()));
    assert_eq!(resolved.working_dir.as_deref(), Some(install.as_path()));

    // Traversal launch target escaping the install dir: rejected
    // even though the file exists and the record names it.
    let evil = root.join("evil.exe");
    touch(&evil);
    let traversal = install.join("..").join("evil.exe");
    let mut rec2 = record();
    rec2.install_dir = install.to_string_lossy().into_owned();
    rec2.launch_target = traversal.to_string_lossy().into_owned();
    assert!(resolve_from_record(&rec2).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn folder_target_searches_only_inside_the_registered_folder() {
    let root = temp_root("folder");
    let install = root.join("game");
    let exe = install.join("Binaries").join("Game.exe");
    touch(&exe);
    let mut rec = record();
    rec.install_dir = install.to_string_lossy().into_owned();
    rec.launch_target = install.to_string_lossy().into_owned();
    let resolved = resolve_from_record(&rec).expect("folder record resolves");
    assert_eq!(resolved.target, exe.to_string_lossy());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn invalid_recorded_args_are_rejected() {
    let root = temp_root("args");
    let exe = root.join("Game.exe");
    touch(&exe);
    let mut rec = record();
    rec.exe_path = exe.to_string_lossy().into_owned();
    rec.install_dir = root.to_string_lossy().into_owned();
    rec.launch_args = "-windowed\u{0000}-evil".to_owned();
    assert!(resolve_from_record(&rec).is_err());
    rec.launch_args = "-windowed -screen-fullscreen".to_owned();
    assert!(resolve_from_record(&rec).is_ok());
    let _ = std::fs::remove_dir_all(&root);
}
