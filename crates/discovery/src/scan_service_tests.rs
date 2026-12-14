use super::*;

struct SlowProvider;
impl GameProvider for SlowProvider {
    fn name(&self) -> &'static str {
        "SlowTest"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        std::thread::sleep(Duration::from_millis(300));
        vec![]
    }
}

#[test]
fn timed_out_provider_preserves_cached_games_and_atomic_cache_round_trips() {
    let cached: Vec<DetectedGame> = vec![serde_json::from_value(serde_json::json!({
        "Name": "Cached Title",
        "Source": "SlowTest",
        "UniqueId": "slow_1",
        "LaunchTarget": r"C:\Games\Slow\game.exe",
        "ExePath": r"C:\Games\Slow\game.exe",
        "InstallDir": r"C:\Games\Slow",
        "LaunchArgs": "",
        "SteamAppId": ""
    }))
    .unwrap()];
    let cancel = AtomicBool::new(false);
    let (games, diags) = discover_with_timeouts(
        vec![Box::new(SlowProvider)],
        &cached,
        Duration::from_millis(40),
        &cancel,
    );
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].unique_id, "slow_1");
    assert!(diags.iter().any(|d| d.contains("SlowTest")));

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit/scan-service");
    let path = dir.join("library.json");
    save_library_cache_atomic(&path, &games).unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    let written: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(written["schema"], 2);
    let generated_at = written["generatedAt"]
        .as_str()
        .expect("generatedAt written");
    assert!(
        generated_at.contains('T'),
        "generatedAt must be ISO-8601: {generated_at}"
    );
    let reloaded = load_library_cache(&path);
    assert_eq!(reloaded.len(), 1);
    assert_eq!(reloaded[0].unique_id, "slow_1");
    let _ = fs::remove_dir_all(&dir);
}
