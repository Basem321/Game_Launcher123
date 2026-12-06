use super::*;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
            profiles_unreadable: false,
            profile_load_warnings: Vec::new(),
            active_journal: None,
            session_counter: 0,
            active_game_exe: Arc::new(Mutex::new(None)),
            manual_off_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            telemetry: None,
            agent_last_seen: None,
            session_started: None,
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
    fn corrupt_journal_is_backed_up_and_retained() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!("radial-guard-corrupt-{nonce}"));
        fs::create_dir_all(&dir).unwrap();
        let journal_file = dir.join("journal.json");
        fs::write(&journal_file, b"{ not a journal").unwrap();
        let mut engine = GuardEngine {
            paths: GuardPaths {
                data_dir: dir.clone(),
                config_file: dir.join("config.json"),
                catalog_file: dir.join("catalog.json"),
                profiles_file: dir.join("profiles.json"),
                journal_file: journal_file.clone(),
                log_file: dir.join("guard-service.log"),
            },
            cfg: ServiceConfig::default(),
            catalog: Catalog::default_builtin(),
            profiles: GuardProfiles::default(),
            profiles_unreadable: false,
            profile_load_warnings: Vec::new(),
            active_journal: None,
            session_counter: 0,
            active_game_exe: Arc::new(Mutex::new(None)),
            manual_off_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            telemetry: None,
            agent_last_seen: None,
            session_started: None,
        };

        engine.recover_open_journal();

        assert!(journal_file.exists());
        assert_eq!(
            fs::read(dir.join("journal.json.bak")).unwrap(),
            b"{ not a journal"
        );
        let log = fs::read_to_string(dir.join("guard-service.log")).unwrap();
        assert!(log.contains("CORRUPT journal.json"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn completed_rolled_back_journal_is_removed_on_startup() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!("radial-guard-completed-{nonce}"));
        fs::create_dir_all(&dir).unwrap();
        let journal_file = dir.join("journal.json");
        let mut journal = Journal::new(
            "completed-session".into(),
            "2026-11-27T00:00:00Z".into(),
            "balanced".into(),
            GameRef {
                pid: None,
                exe: "synthetic-test.exe".into(),
            },
        );
        journal.state = JournalState::RolledBack;
        fs::write(&journal_file, serde_json::to_vec(&journal).unwrap()).unwrap();
        let mut engine = GuardEngine {
            paths: GuardPaths {
                data_dir: dir.clone(),
                config_file: dir.join("config.json"),
                catalog_file: dir.join("catalog.json"),
                profiles_file: dir.join("profiles.json"),
                journal_file: journal_file.clone(),
                log_file: dir.join("guard-service.log"),
            },
            cfg: ServiceConfig::default(),
            catalog: Catalog::default_builtin(),
            profiles: GuardProfiles::default(),
            profiles_unreadable: false,
            profile_load_warnings: Vec::new(),
            active_journal: None,
            session_counter: 0,
            active_game_exe: Arc::new(Mutex::new(None)),
            manual_off_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            telemetry: None,
            agent_last_seen: None,
            session_started: None,
        };

        engine.recover_open_journal();

        assert!(!journal_file.exists());
        assert!(engine.active_journal.is_none());
        fs::remove_dir_all(dir).unwrap();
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
            profiles_unreadable: false,
            profile_load_warnings: Vec::new(),
            active_journal: None,
            session_counter: 0,
            active_game_exe: Arc::new(Mutex::new(None)),
            manual_off_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            telemetry: None,
            agent_last_seen: None,
            session_started: None,
        };

        assert!(matches!(
            engine.status_response(),
            Response::Status { warnings, .. } if warnings.iter().any(|warning| warning.contains("DoSvc"))
        ));
        fs::remove_dir_all(dir).unwrap();
    }

    fn test_engine(
        dir: &std::path::Path,
        journal: Journal,
        session_started: Instant,
        agent_last_seen: Instant,
    ) -> GuardEngine {
        GuardEngine {
            paths: GuardPaths {
                data_dir: dir.to_path_buf(),
                config_file: dir.join("config.json"),
                catalog_file: dir.join("catalog.json"),
                profiles_file: dir.join("profiles.json"),
                journal_file: dir.join("journal.json"),
                log_file: dir.join("guard-service.log"),
            },
            cfg: ServiceConfig::default(),
            catalog: Catalog::default_builtin(),
            profiles: GuardProfiles::default(),
            profiles_unreadable: false,
            profile_load_warnings: Vec::new(),
            active_journal: Some(journal),
            session_counter: 0,
            active_game_exe: Arc::new(Mutex::new(None)),
            manual_off_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            telemetry: None,
            agent_last_seen: Some(agent_last_seen),
            session_started: Some(session_started),
        }
    }

    fn test_dir(label: &str) -> std::path::PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!("radial-guard-{label}-{nonce}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn current_game_journal(pid: Option<u32>) -> Journal {
        let exe = std::env::current_exe()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        Journal::new(
            "watchdog-session".into(),
            "2026-12-05T00:00:00Z".into(),
            "balanced".into(),
            GameRef { pid, exe },
        )
    }

    #[test]
    fn watchdog_keeps_guard_active_while_the_recorded_pid_and_exe_exist() {
        let dir = test_dir("watchdog-alive");
        let now = Instant::now();
        let mut engine = test_engine(
            &dir,
            current_game_journal(Some(std::process::id())),
            now,
            now,
        );

        let errors = engine.rollback_after_agent_disconnect_at(now + Duration::from_secs(31));

        assert!(errors.is_empty());
        assert!(engine.active_journal.is_some());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn watchdog_rolls_back_when_the_recorded_pid_is_gone() {
        let dir = test_dir("watchdog-pid-mismatch");
        let now = Instant::now();
        let mut engine = test_engine(
            &dir,
            current_game_journal(Some(u32::MAX)),
            now,
            now,
        );

        let errors = engine.rollback_after_agent_disconnect_at(now + Duration::from_secs(31));

        assert!(errors.is_empty());
        assert!(engine.active_journal.is_none());
        assert!(!engine.paths.journal_file.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn watchdog_session_ttl_rolls_back_even_while_the_game_is_running() {
        let dir = test_dir("watchdog-ttl");
        let now = Instant::now();
        let mut engine = test_engine(
            &dir,
            current_game_journal(Some(std::process::id())),
            now,
            now,
        );

        let errors = engine.rollback_after_agent_disconnect_at(
            now + Duration::from_secs(12 * 60 * 60 + 1),
        );

        assert!(errors.is_empty());
        assert!(engine.active_journal.is_none());
        assert!(engine.session_started.is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_profiles_rejects_game_started_without_mutating_system() {
        let dir = test_dir("profiles-unreadable");
        fs::write(dir.join("profiles.json"), b"{corrupt").unwrap();
        let paths = GuardPaths::from_data_dir(dir.clone());
        let (profiles, profile_load_warnings, profiles_unreadable) =
            crate::config::load_profiles_with_warnings(&paths);
        assert!(profiles_unreadable);

        let mut engine = GuardEngine {
            paths,
            cfg: ServiceConfig::default(),
            catalog: Catalog::default_builtin(),
            profiles,
            profiles_unreadable,
            profile_load_warnings,
            active_journal: None,
            session_counter: 0,
            active_game_exe: Arc::new(Mutex::new(None)),
            manual_off_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            telemetry: None,
            agent_last_seen: None,
            session_started: None,
        };

        let resp = engine.handle(Request::GameStarted {
            exe_hint: "game.exe".into(),
            profile: "balanced".into(),
        });
        assert!(matches!(resp, Response::Error { code, .. } if code == "PROFILES_UNREADABLE"));
        assert!(engine.active_journal.is_none());
        assert!(!engine.paths.journal_file.exists());
        fs::remove_dir_all(dir).unwrap();
    }

