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
