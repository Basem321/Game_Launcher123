    use super::{DetectedGame, GroupConfig, ItemConfig, LauncherSettings};
    use serde::Deserialize;
    use serde_json::Value;

    #[derive(Deserialize)] struct Fixture { game: Value, group: Value, item: Value, settings: Value, #[serde(rename="settingsSchema")] settings_schema: Vec<String> }

    #[test]
    fn model_and_settings_fixtures_match_csharp_json_contracts() {
        let fixture: Fixture = serde_json::from_str(include_str!("../../../tests/fixtures/models.json")).unwrap();
        let game: DetectedGame = serde_json::from_value(fixture.game).unwrap();
        assert_eq!(game.get_media_lookup_name(), "Example Game");
        let item: ItemConfig = serde_json::from_value(fixture.item).unwrap();
        assert_eq!(item.label.as_deref(), Some("Example Game"));
        let group: GroupConfig = serde_json::from_value(fixture.group).unwrap();
        assert_eq!(group.accent.as_deref(), Some("#FF7A2E"));
        let settings: LauncherSettings = serde_json::from_value(fixture.settings).unwrap();
        assert!(!settings.game_guard_enabled);
        assert_eq!(settings.sound_volume, 0.7);
        let written = serde_json::to_value(settings).unwrap();
        let mut actual: Vec<String> = written.as_object().unwrap().keys().cloned().collect();
        let mut expected = fixture.settings_schema;
        actual.sort();
        expected.sort();
        assert_eq!(actual, expected);
    }

    #[test]
    fn launcher_settings_round_trip_unknown_fields_without_overwriting_them() {
        let raw = r#"{"SoundVolume":0.4,"FutureLauncherOption":{"enabled":true,"label":"keep"}}"#;
        let settings: LauncherSettings = serde_json::from_str(raw).unwrap();
        let written = serde_json::to_value(settings).unwrap();

        assert_eq!(written["FutureLauncherOption"]["enabled"], true);
        assert_eq!(written["FutureLauncherOption"]["label"], "keep");
    }

    #[test]
    fn media_proxy_matches_csharp_http_scheme_validation() {
        let mut settings = LauncherSettings::default();
        for value in ["ftp://proxy.example", "file:///tmp/proxy", "http:/proxy", "http://"] {
            settings.media_proxy_url = value.into();
            assert!(!settings.has_media_proxy(), "accepted {value}");
        }
        for value in ["http://proxy.example", "https://proxy.example/path"] {
            settings.media_proxy_url = value.into();
            assert!(settings.has_media_proxy(), "rejected {value}");
        }
    }
