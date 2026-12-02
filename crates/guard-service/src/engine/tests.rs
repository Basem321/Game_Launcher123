use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn new_session_is_rejected_while_unreadable_journal_remains() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!("radial-guard-engine-{nonce}"));
        fs::create_dir_all(&data_dir).unwrap();
        let journal_file = data_dir.join("journal.json");
        fs::write(&journal_file, b"not valid json").unwrap();
        let paths = GuardPaths {
            data_dir: data_dir.clone(),
            config_file: data_dir.join("config.json"),
            catalog_file: data_dir.join("catalog.json"),
            profiles_file: data_dir.join("profiles.json"),
            journal_file: journal_file.clone(),
            log_file: data_dir.join("guard-service.log"),
        };
        let mut engine = GuardEngine {
            paths,
            cfg: ServiceConfig::default(),
            catalog: Catalog::default_builtin(),
            profiles: GuardProfiles::default(),
            profile_load_warnings: Vec::new(),
            active_journal: None,
            session_counter: 0,
            active_game_exe: Arc::new(Mutex::new(None)),
            telemetry: None,
            agent_last_seen: None,
        };

        let response = engine.on_game_started("sample.exe".into(), "balanced".into());
        assert!(matches!(
            response,
            Response::Error { code, .. } if code == "ROLLBACK_PENDING"
        ));
        assert!(journal_file.exists());

        fs::remove_dir_all(data_dir).unwrap();
    }

    #[test]
    fn status_reports_profile_targets_outside_catalog() {
        let mut profiles = GuardProfiles::default();
        profiles
            .profiles
            .get_mut("balanced")
            .unwrap()
            .services
            .push("DoSvc".into());
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!("radial-guard-status-{nonce}"));
        fs::create_dir_all(&dir).unwrap();
        let engine = GuardEngine {
            paths: GuardPaths {
                data_dir: dir.clone(),
                config_file: dir.join("config.json"),
                catalog_file: dir.join("catalog.json"),
                profiles_file: dir.join("profiles.json"),
                journal_file: dir.join("journal.json"),
                log_file: dir.join("guard-service.log"),
            },
            cfg: ServiceConfig::default(),
            catalog: Catalog::default_builtin(),
            profiles,
            profile_load_warnings: Vec::new(),
            active_journal: None,
            session_counter: 0,
            active_game_exe: Arc::new(Mutex::new(None)),
            telemetry: None,
            agent_last_seen: None,
        };

        assert!(matches!(
            engine.status_response(),
            Response::Status { warnings, .. } if warnings.iter().any(|warning| warning.contains("DoSvc"))
        ));
        fs::remove_dir_all(dir).unwrap();
    }

