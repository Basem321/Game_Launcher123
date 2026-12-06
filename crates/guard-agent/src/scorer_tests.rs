    use super::*;

    #[test]
    fn browser_video_fullscreen_plus_d3d_does_not_trigger() {
        let sig = DetectionSignals {
            fullscreen_d3d: true, // +2
            graphics_dll_loaded: true, // +1
            ..Default::default()
        };
        assert_eq!(sig.score(), 3);
        assert!(!sig.is_game());
    }

    #[test]
    fn discovered_game_with_d3d_or_fullscreen_triggers() {
        let sig_alone = DetectionSignals {
            in_discovered_library: true, // +3
            ..Default::default()
        };
        assert_eq!(sig_alone.score(), 3);
        assert!(!sig_alone.is_game());
        assert!(sig_alone.is_game_with_threshold(3));

        let sig_graphics = DetectionSignals {
            in_discovered_library: true, // +3
            graphics_dll_loaded: true, // +1
            ..Default::default()
        };
        assert_eq!(sig_graphics.score(), 4);
        assert!(sig_graphics.is_game());

        let sig_fullscreen = DetectionSignals {
            in_discovered_library: true, // +3
            fullscreen_d3d: true, // +2
            ..Default::default()
        };
        assert_eq!(sig_fullscreen.score(), 5);
        assert!(sig_fullscreen.is_game());

        let sig_ac = DetectionSignals {
            in_discovered_library: true, // +3
            anti_cheat_active: true, // +3
            ..Default::default()
        };
        assert!(sig_ac.score() >= 4);
        assert!(sig_ac.is_game());
    }

    #[test]
    fn debounce_requires_8s_start_and_30s_stop() {
        let mut db = GameDebounce::new();
        let t0 = Instant::now();

        assert_eq!(
            db.step(Some((100, "game.exe".into())), t0),
            DebounceAction::None
        );
        assert_eq!(
            db.step(Some((100, "game.exe".into())), t0 + Duration::from_secs(7)),
            DebounceAction::None
        );
        assert_eq!(
            db.step(Some((100, "game.exe".into())), t0 + Duration::from_secs(8)),
            DebounceAction::Activate {
                pid: 100,
                exe: "game.exe".into()
            }
        );

        // Disappears for 20s, then returns -> stays active without Deactivate
        assert_eq!(
            db.step(None, t0 + Duration::from_secs(10)),
            DebounceAction::None
        );
        assert_eq!(
            db.step(Some((101, "game.exe".into())), t0 + Duration::from_secs(25)),
            DebounceAction::None
        );
        assert!(db.is_active());

        // Disappears for 30s -> Deactivate
        assert_eq!(
            db.step(None, t0 + Duration::from_secs(30)),
            DebounceAction::None
        );
        assert_eq!(
            db.step(None, t0 + Duration::from_secs(60)),
            DebounceAction::Deactivate { pid: 101 }
        );
        assert!(!db.is_active());
    }

    #[test]
    fn custom_profile_delays_replace_the_default_constants() {
        let mut db =
            GameDebounce::with_delays(Duration::from_secs(3), Duration::from_secs(12));
        let t0 = Instant::now();
        db.observe(Some((55, "game.exe".into())), t0);
        assert_eq!(db.next_deadline(), Some(t0 + Duration::from_secs(3)));
        assert_eq!(
            db.advance(t0 + Duration::from_secs(3)),
            DebounceAction::Activate {
                pid: 55,
                exe: "game.exe".into()
            }
        );

        let stopped_at = t0 + Duration::from_secs(5);
        db.observe(None, stopped_at);
        assert_eq!(db.next_deadline(), Some(stopped_at + Duration::from_secs(12)));
        assert_eq!(
            db.advance(stopped_at + Duration::from_secs(12)),
            DebounceAction::Deactivate { pid: 55 }
        );
    }

    #[test]
    fn event_driven_debounce_waits_for_start_and_stop_deadlines() {
        let mut db = GameDebounce::new();
        let t0 = Instant::now();
        db.observe(Some((77, "game.exe".into())), t0);
        assert_eq!(db.next_deadline(), Some(t0 + START_DEBOUNCE));
        assert_eq!(db.advance(t0 + START_DEBOUNCE - Duration::from_millis(1)), DebounceAction::None);
        assert_eq!(
            db.advance(t0 + START_DEBOUNCE),
            DebounceAction::Activate { pid: 77, exe: "game.exe".into() }
        );

        let stopped_at = t0 + START_DEBOUNCE + Duration::from_secs(2);
        db.observe(None, stopped_at);
        assert_eq!(db.next_deadline(), Some(stopped_at + STOP_DEBOUNCE));
        assert_eq!(db.advance(stopped_at + STOP_DEBOUNCE - Duration::from_millis(1)), DebounceAction::None);
        assert_eq!(
            db.advance(stopped_at + STOP_DEBOUNCE),
            DebounceAction::Deactivate { pid: 77 }
        );
    }
