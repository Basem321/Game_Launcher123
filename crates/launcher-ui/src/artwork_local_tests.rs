use super::*;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("radial-local-art-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const CONFIG: &str = r#"<Game>
  <ShellVisuals DefaultDisplayName="Fixture" SplashScreenImage="Assets\Splash.png"
    Square150x150Logo="Assets\Logo.png" Square44x44Logo="Assets\Small.png" />
</Game>"#;

#[test]
fn parses_xbox_config_attributes_in_priority_order() {
    assert_eq!(
        microsoft_game_config_assets(CONFIG),
        vec![
            "Assets\\Splash.png",
            "Assets\\Logo.png",
            "Assets\\Small.png"
        ]
    );
    assert_eq!(
        xml_attr(CONFIG, "DefaultDisplayName").as_deref(),
        Some("Fixture")
    );
    assert_eq!(xml_attr(CONFIG, "Missing"), None);
    // Prefix collision must not match a different attribute name.
    assert_eq!(
        xml_attr(r#"<A XSplashScreenImage="x.png" />"#, "SplashScreenImage"),
        None
    );
    assert_eq!(
        xml_attr(r#"<A SplashScreenImage='y.png' />"#, "SplashScreenImage").as_deref(),
        Some("y.png")
    );
}

#[test]
fn xbox_splash_then_logo_are_found_and_paths_must_stay_inside_the_game_dir() {
    let dir = temp_dir("xbox");
    let assets = dir.join("Assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("Splash.png"), b"img").unwrap();
    std::fs::write(assets.join("Logo.png"), b"img").unwrap();
    std::fs::write(
        dir.join("MicrosoftGame.Config"),
        r#"<Game><ShellVisuals SplashScreenImage="Assets\Missing.png" Square150x150Logo="Assets\Logo.png" /></Game>"#,
    )
    .unwrap();
    let found = local_art_candidates(&dir);
    assert_eq!(found.len(), 1);
    assert!(found[0].ends_with("Logo.png"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn traversal_absolute_and_non_image_assets_are_rejected() {
    let dir = temp_dir("traversal");
    let outside = temp_dir("outside");
    std::fs::write(outside.join("secret.png"), b"img").unwrap();
    std::fs::write(dir.join("note.txt"), b"text").unwrap();
    std::fs::write(
        dir.join("MicrosoftGame.Config"),
        r#"<Game><ShellVisuals SplashScreenImage="..\secret.png" Square150x150Logo="C:\Windows\win.ini" Square44x44Logo="note.txt" /></Game>"#,
    )
    .unwrap();
    assert!(local_art_candidates(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn url_shortcut_icon_is_used_when_no_xbox_assets_exist() {
    let dir = temp_dir("url");
    std::fs::write(dir.join("Game.exe"), b"exe").unwrap();
    std::fs::write(dir.join("Game.ico"), b"ico").unwrap();
    std::fs::write(
        dir.join("Game.url"),
        "[InternetShortcut]\r\nURL=steam://rungameid/9900001\r\nIconFile=Game.ico\r\n",
    )
    .unwrap();
    let exe = dir.join("Game.exe");
    let found = local_art_candidates(&exe);
    assert_eq!(found.len(), 1);
    assert!(found[0].ends_with("Game.ico"));
    assert_eq!(
        parse_url_icon("IconFile=\"C:\\x\\a.ico\"").as_deref(),
        Some("C:\\x\\a.ico")
    );
    assert_eq!(parse_url_icon("URL=x"), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_or_empty_targets_return_no_candidates() {
    assert!(local_art_candidates(Path::new("")).is_empty());
    assert!(local_art_candidates(Path::new("Z:/definitely/missing/path")).is_empty());
}

fn png_header(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; 33];
    bytes[..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    bytes[12..16].copy_from_slice(b"IHDR");
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    bytes
}

fn wide_jpeg() -> Vec<u8> {
    let mut bytes = vec![0u8; 600];
    bytes[..7].copy_from_slice(&[0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08]);
    bytes[7..9].copy_from_slice(&900u16.to_be_bytes());
    bytes[9..11].copy_from_slice(&1600u16.to_be_bytes());
    bytes[11] = 0x03;
    bytes
}

#[test]
fn own_banner_is_found_inside_game_dir_before_url_icon_and_fake_images_ignored() {
    let dir = temp_dir("own-banner");
    let art = dir.join("launcher").join("art");
    std::fs::create_dir_all(&art).unwrap();
    std::fs::write(art.join("home-banner.jpg"), wide_jpeg()).unwrap();
    std::fs::write(art.join("side-moon.png"), png_header(64, 64)).unwrap();
    std::fs::write(dir.join("Game.exe"), b"exe").unwrap();
    std::fs::write(dir.join("Game.ico"), b"ico").unwrap();
    std::fs::write(
        dir.join("Game.url"),
        "[InternetShortcut]\r\nIconFile=Game.ico\r\n",
    )
    .unwrap();
    let exe = dir.join("Game.exe");
    let found = local_art_candidates(&exe);
    assert!(found[0].ends_with("home-banner.jpg"));
    assert!(found.iter().any(|p| p.ends_with("Game.ico")));
    assert_eq!(
        own_banner_for_target(&exe).as_deref(),
        Some(found[0].as_path())
    );
    let fake = dir.join("fake");
    std::fs::create_dir_all(fake.join("launcher").join("art")).unwrap();
    std::fs::write(
        fake.join("launcher").join("art").join("home-banner.jpg"),
        b"text",
    )
    .unwrap();
    assert!(own_banner_for_target(&fake).is_none());
    let other = dir.join("nested").join("game");
    std::fs::create_dir_all(&other).unwrap();
    assert!(own_banner_for_target(&other).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wide_local_banner_is_copied_into_asset_scope_and_non_wide_rejected() {
    let dir = temp_dir("wide-copy");
    let game = dir.join("game");
    let art = game.join("launcher").join("art");
    std::fs::create_dir_all(&art).unwrap();
    let banner = art.join("home-banner.jpg");
    std::fs::write(&banner, wide_jpeg()).unwrap();
    let dest = dir.join("artwork").join("local-art");
    let copied = cache_wide_local_image(&banner, &dest).unwrap();
    assert!(copied.starts_with(&dest));
    assert_eq!(std::fs::read(&copied).unwrap(), wide_jpeg());
    let small = game.join("small.png");
    std::fs::write(&small, png_header(64, 64)).unwrap();
    assert!(cache_wide_local_image(&small, &dest).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn library_lookup_finds_launch_target_by_id_then_name() {
    let dir = temp_dir("library");
    let exe = dir.join("Game.exe");
    std::fs::write(&exe, b"exe").unwrap();
    let raw = serde_json::json!({
        "games": [{"UniqueId": "Reg_x", "Name": "Game X", "ExePath": exe}]
    })
    .to_string();
    assert_eq!(
        scan::library_launch_target(&raw, "reg_x", "Other").as_deref(),
        Some(exe.as_path())
    );
    assert_eq!(
        scan::library_launch_target(&raw, "missing", "game x").as_deref(),
        Some(exe.as_path())
    );
    assert!(scan::library_launch_target(&raw, "missing", "nope").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
