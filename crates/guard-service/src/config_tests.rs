use super::*;
use radial_core::guard::{CatalogEntry, CatalogEntryKind};

#[test]
fn config_and_catalog_fallbacks_are_reported() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit")
        .join(format!("guard-config-diagnostics-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let paths = GuardPaths::from_data_dir(dir.clone());
    fs::write(&paths.config_file, b"not json").unwrap();
    fs::write(&paths.catalog_file, b"not json").unwrap();

    let (_, config_warnings) = load_config_with_warnings(&paths);
    let (_, catalog_warnings) = load_catalog_with_warnings(&paths);
    assert!(config_warnings
        .iter()
        .any(|w| w.contains("config file ignored")));
    assert!(catalog_warnings
        .iter()
        .any(|w| w.contains("catalog file ignored")));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ping_target_parser_accepts_only_dotted_ipv4_and_defaults_safely() {
    assert_eq!(parse_ipv4("1.1.1.1"), Some([1, 1, 1, 1]));
    assert_eq!(parse_ipv4("192.168.0.1"), Some([192, 168, 0, 1]));
    assert_eq!(parse_ipv4("256.1.1.1"), None);
    assert_eq!(parse_ipv4("example.com"), None);
    assert_eq!(parse_ipv4("1.1.1"), None);
    assert_eq!(parse_ipv4("1.1.1.1.1"), None);

    let mut config = ServiceConfig::default();
    assert_eq!(config.ping_target_v4(), [1, 1, 1, 1]);
    config.ping_target = Some("8.8.8.8".into());
    assert_eq!(config.ping_target_v4(), [8, 8, 8, 8]);
    config.game_ping_target = Some("bad".into());
    assert_eq!(config.game_ping_target_v4(), None);
}

#[test]
fn old_catalog_entries_for_dosvc_and_deprecated_upload_value_are_filtered() {
    let catalog = Catalog {
        schema: 1,
        entries: vec![
            CatalogEntry {
                id: "svc:DoSvc".into(),
                kind: CatalogEntryKind::Service,
                target: "DoSvc".into(),
                registry_key: None,
                registry_value: None,
                desired_dword: None,
                default_kbps: None,
            },
            CatalogEntry {
                id: "reg:DOMaxUploadBandwidth".into(),
                kind: CatalogEntryKind::RegistryPolicy,
                target: "DOMaxUploadBandwidth".into(),
                registry_key: Some(
                    "SOFTWARE\\Policies\\Microsoft\\Windows\\DeliveryOptimization".into(),
                ),
                registry_value: Some("DOMaxUploadBandwidth".into()),
                desired_dword: Some(0),
                default_kbps: None,
            },
        ],
    };
    let filtered = sanitize_catalog(catalog);
    assert!(filtered.entries.is_empty());
}

#[test]
fn catalog_keeps_only_builtin_service_and_registry_targets() {
    let builtin = Catalog::default_builtin();
    let mut entries = builtin.entries.clone();
    entries.push(CatalogEntry {
        id: "svc:WinDefend".into(),
        kind: CatalogEntryKind::Service,
        target: "WinDefend".into(),
        registry_key: None,
        registry_value: None,
        desired_dword: None,
        default_kbps: None,
    });
    entries.push(CatalogEntry {
        id: "reg:Run".into(),
        kind: CatalogEntryKind::RegistryPolicy,
        target: "Run".into(),
        registry_key: Some(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run".into()),
        registry_value: Some("Evil".into()),
        desired_dword: Some(1),
        default_kbps: None,
    });
    let filtered = sanitize_catalog(Catalog { schema: 1, entries });

    assert!(filtered.find(CatalogEntryKind::Service, "BITS").is_some());
    assert!(filtered
        .find(CatalogEntryKind::Service, "WinDefend")
        .is_none());
    let registry: Vec<_> = filtered.registry_policies().collect();
    assert_eq!(registry.len(), 1);
    assert_eq!(
        registry[0].registry_value.as_deref(),
        Some("DODownloadMode")
    );
}

#[test]
fn catalog_rejects_registry_policy_with_modified_desired_dword() {
    let mut catalog = Catalog::default_builtin();
    for entry in &mut catalog.entries {
        if entry.kind == CatalogEntryKind::RegistryPolicy {
            entry.desired_dword = Some(99);
        }
    }
    let filtered = sanitize_catalog(catalog);
    assert_eq!(filtered.registry_policies().count(), 0);
}

#[test]
fn corrupt_profiles_fail_closed_unless_valid_backup_exists() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit")
        .join(format!("guard-profiles-fail-closed-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let paths = GuardPaths::from_data_dir(dir.clone());

    fs::write(&paths.profiles_file, b"{corrupt").unwrap();
    let (_, warnings, unreadable) = load_profiles_with_warnings(&paths);
    assert!(unreadable);
    assert!(warnings.iter().any(|w| w.contains("PROFILES_UNREADABLE")));

    let mut valid = GuardProfiles::default();
    valid.user_protected.push("voice.exe".into());
    fs::write(
        paths.profiles_file.with_extension("json.bak"),
        serde_json::to_vec(&valid).unwrap(),
    )
    .unwrap();
    let (restored, bak_warnings, bak_unreadable) = load_profiles_with_warnings(&paths);
    assert!(!bak_unreadable);
    assert!(restored.user_protected.contains(&"voice.exe".to_string()));
    assert!(bak_warnings.iter().any(|w| w.contains("profiles.json.bak")));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn corrupt_config_warns_about_system_and_admin_only_pipe_acl() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit")
        .join(format!("guard-config-acl-warn-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let paths = GuardPaths::from_data_dir(dir.clone());
    fs::write(&paths.config_file, b"{corrupt").unwrap();

    let (_, warnings) = load_config_with_warnings(&paths);
    assert!(warnings
        .iter()
        .any(|w| w.contains("SYSTEM and Administrators only")));

    fs::remove_dir_all(dir).unwrap();
}
