//! Offline tests: shared folders (Desktop, Downloads, Documents, profile,
//! Program Files, drive roots, Steam container, Games) never count as a
//! base game's specific install folder, even when deep.

use super::*;

fn entry(id: &str, name: &str, install: &str, exe: &str) -> CompanionEntry {
    CompanionEntry {
        unique_id: id.to_owned(),
        name: name.to_owned(),
        steam_app_id: String::new(),
        install_dir: install.to_owned(),
        exe_path: exe.to_owned(),
        launch_target: exe.to_owned(),
    }
}

#[test]
fn games_in_downloads_and_desktop_are_not_linked_to_each_other() {
    for shared in [
        r"C:/Users/basem123/Downloads",
        r"C:/Users/basem123/Desktop",
        r"C:/Users/basem123/Documents",
        r"C:/Users/basem123/OneDrive/Desktop",
        r"C:/Users/basem123/OneDrive - Work/Documents",
    ] {
        let base = entry("base", "Some Game", shared, &format!(r"{shared}\Game.exe"));
        let other = entry(
            "other",
            "Other Tool",
            shared,
            &format!(r"{shared}\Sub\Other.exe"),
        );
        assert!(
            !target_inside_base_folder_with(&other, &base, &[]),
            "shared folder must never be a base folder: {shared}"
        );
        assert!(
            classify_companion_in_library(&other, &[base.clone(), other.clone()]).is_none(),
            "unrelated games in {shared} must not be linked"
        );
    }
}

#[test]
fn profile_program_files_drive_and_container_roots_never_count() {
    for shared in [
        r"C:/Users/basem123",
        r"C:/Users",
        r"D:/",
        r"C:/Program Files",
        r"C:/Program Files (x86)",
        r"C:/Program Files (x86)/Steam/steamapps/common",
        r"C:/Program Files (x86)/Steam/steamapps",
        r"C:/Games",
        r"D:/Games",
    ] {
        let base = entry("base", "Base Game", shared, &format!(r"{shared}\Base.exe"));
        let other = entry(
            "other",
            "Other",
            shared,
            &format!(r"{shared}\Folder\Other.exe"),
        );
        assert!(
            !target_inside_base_folder_with(&other, &base, &[]),
            "must not be a base folder: {shared}"
        );
        let lib = [base, other.clone()];
        assert!(classify_companion_in_library(&other, &lib).is_none());
    }
}

#[test]
fn tool_inside_specific_game_folder_still_links_and_yharnam_links_by_title() {
    let base = entry(
        "base",
        "Some Game",
        r"C:/Program Files (x86)/Steam/steamapps/common/Some Game",
        r"C:/Program Files (x86)/Steam/steamapps/common/Some Game/SomeGame.exe",
    );
    let tool = entry(
        "tool",
        "Mod Hub",
        r"C:/Program Files (x86)/Steam/steamapps/common/Some Game/mod",
        r"C:/Program Files (x86)/Steam/steamapps/common/Some Game/mod/Hub.exe",
    );
    let found = classify_companion_in_library(&tool, &[base, tool.clone()])
        .expect("tool in game folder links");
    assert_eq!(found.reason, "install-folder");
    assert_eq!(found.base_unique_id, "base");

    let blood = entry(
        "FS_bloodborne",
        "Bloodborne",
        r"C:/Games/Bloodborne",
        r"C:/Games/Bloodborne/Bloodborne.exe",
    );
    let yharnam = entry(
        "Reg_yharnam",
        "Yharnam Together: Bloodborne Seamless Co-op",
        r"C:/Games/Yharnam Together",
        r"C:/Games/Yharnam Together/BLauncher.exe",
    );
    let yfound = classify_companion_in_library(&yharnam, &[blood, yharnam.clone()])
        .expect("yharnam title link");
    assert_eq!(yfound.base_unique_id, "FS_bloodborne");
    assert_eq!(yfound.reason, "title");
}

#[test]
fn explicit_shared_roots_block_moved_or_redirected_known_folders() {
    let base = entry(
        "base",
        "Base Game",
        r"D:/Moved/MyDownloads",
        r"D:/Moved/MyDownloads/Base.exe",
    );
    let other = entry(
        "other",
        "Other",
        r"D:/Moved/MyDownloads",
        r"D:/Moved/MyDownloads/Sub/Other.exe",
    );
    assert!(
        target_inside_base_folder_with(&other, &base, &[]),
        "arbitrary moved path is only shared when injected"
    );
    let shared = vec![r"D:/Moved/MyDownloads".to_owned()];
    assert!(!target_inside_base_folder_with(&other, &base, &shared));
    let lib = [base, other.clone()];
    assert!(classify_companion_in_library_with(&other, &lib, &shared).is_none());
}
