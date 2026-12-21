use super::*;
use std::path::PathBuf;

fn temp_dir(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("radial-online-{tag}-{}-{seq}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn url_precedence_prefers_settings_then_env_then_compiled_and_skips_invalid() {
    assert_eq!(
        resolve_worker_url(
            "https://settings.example",
            "https://env.example",
            "https://compiled.example"
        ),
        "https://settings.example"
    );
    assert_eq!(
        resolve_worker_url(
            "not a url",
            "https://env.example",
            "https://compiled.example"
        ),
        "https://env.example"
    );
    assert_eq!(
        resolve_worker_url("", "http://evil.example", "https://compiled.example"),
        "https://compiled.example"
    );
    assert_eq!(resolve_worker_url("", "", ""), "");
}

#[test]
fn config_reads_toggle_default_on_and_url_override_without_creating_install_id_when_readonly() {
    let dir = temp_dir("config");
    let cfg = load_online_config_readonly_in(&dir);
    assert!(cfg.enabled, "Use online media service defaults to on");
    assert!(
        !dir.join("install_id.txt").exists(),
        "readonly load must not create files"
    );

    std::fs::write(
        dir.join("settings.json"),
        r#"{"OnlineMediaEnabled":false,"MediaProxyUrl":"https://override.example/"}"#,
    )
    .unwrap();
    let cfg = load_online_config_readonly_in(&dir);
    assert!(!cfg.enabled);
    assert_eq!(cfg.worker_url, "https://override.example");

    std::fs::write(dir.join("settings.json"), r#"{"OnlineMediaEnabled":true}"#).unwrap();
    let cfg = load_online_config_in(&dir, true);
    assert!(cfg.enabled);
    assert!(valid_install_id(&cfg.install_id));
    assert_eq!(
        std::fs::read_to_string(dir.join("install_id.txt"))
            .unwrap()
            .trim(),
        cfg.install_id
    );
    // Existing install id is stable across loads.
    assert_eq!(load_online_config_in(&dir, true).install_id, cfg.install_id);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reset_install_id_generates_a_new_valid_id() {
    let dir = temp_dir("reset");
    let first = load_online_config_in(&dir, true).install_id;
    let second = reset_install_id_in(&dir);
    assert!(valid_install_id(&second));
    assert_ne!(first, second);
    assert_eq!(load_online_config_readonly_in(&dir).install_id, second);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn status_never_contains_the_full_install_id_or_any_secret() {
    let cfg = OnlineMediaConfig {
        enabled: true,
        worker_url: "https://radial-media.example.workers.dev".into(),
        install_id: "abcdefgh12345678".into(),
    };
    let status = status_from_config(&cfg);
    assert!(status.online_enabled);
    assert!(status.worker_configured);
    assert_eq!(status.worker_host, "radial-media.example.workers.dev");
    assert_eq!(status.install_id_tail, "5678");
    let json = serde_json::to_string(&status).unwrap();
    assert!(!json.contains("abcdefgh12345678"));
}
