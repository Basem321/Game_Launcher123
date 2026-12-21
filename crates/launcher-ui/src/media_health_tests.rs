use super::*;
use std::path::PathBuf;

fn temp_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("radial-media-health-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn health_summary_counts_assets_and_retries_without_secret_values() {
    let dir = temp_dir("counts");
    let artwork = dir.join("artwork");
    let hero = artwork.join("hero");
    std::fs::create_dir_all(&hero).unwrap();
    std::fs::write(artwork.join("abc.jpg"), b"img").unwrap();
    std::fs::write(artwork.join("abc.json"), b"{}").unwrap();
    std::fs::write(artwork.join("abc.fail.json"), b"{}").unwrap();
    std::fs::write(hero.join("stem.jpg"), b"img").unwrap();
    std::fs::write(hero.join("stem.json"), b"{}").unwrap();
    std::fs::write(
        hero.join("stem.retry.json"),
        r#"{"attempts":2,"nextAtMs":123,"kind":"rate_limited","longCache":false}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("library.json"),
        r#"[{"Name":"Fixture A"},{"Name":"Fixture B"}]"#,
    )
    .unwrap();

    let health = health_json_in(&dir);
    assert_eq!(health["schema"], 1);
    assert_eq!(health["libraryGames"], 2);
    assert_eq!(health["artworkOriginals"], 1);
    assert_eq!(health["artworkSidecars"], 1);
    assert_eq!(health["cardFailRecords"], 1);
    assert_eq!(health["heroCached"], 1);
    assert_eq!(health["heroBackoffActive"], 1);
    assert_eq!(health["heroRetries"][0]["kind"], "rate_limited");

    assert!(health["providers"]["onlineMediaEnabled"].is_boolean());
    assert!(health["providers"]["onlineMediaConfigured"].is_boolean());
    assert!(health["providers"]["igdbViaOnlineService"].is_boolean());
    assert!(health["providers"]["steamGridDbViaOnlineService"].is_boolean());
    assert_eq!(
        health["retryPolicy"]["rateLimitedOrNetworkLongCache"],
        false
    );
    let text = health.to_string();
    assert!(!text.contains("dpapi:"));
    assert!(text.contains("booleans"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_data_dir_yields_zero_counts() {
    let health = health_json_in(std::path::Path::new("Z:/radial-missing-data-dir"));
    assert_eq!(health["libraryGames"], 0);
    assert_eq!(health["heroCached"], 0);
    assert_eq!(health["heroRetries"].as_array().unwrap().len(), 0);
}
