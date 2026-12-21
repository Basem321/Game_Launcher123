use super::{DetectedGame, GroupConfig, ItemConfig, LauncherSettings};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Fixture {
    game: Value,
    group: Value,
    item: Value,
    settings: Value,
    #[serde(rename = "settingsSchema")]
    settings_schema: Vec<String>,
}

#[test]
fn model_and_settings_fixtures_match_json_contracts() {
    let fixture: Fixture =
        serde_json::from_str(include_str!("../../../tests/fixtures/models.json")).unwrap();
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
fn legacy_media_proxy_keys_are_tolerated_and_round_trip_via_extra() {
    let raw =
        r#"{"SoundVolume":0.5,"LegacyProxyUrl":"https://legacy.example","HasLegacyProxy":true}"#;
    let settings: LauncherSettings = serde_json::from_str(raw).unwrap();
    assert_eq!(settings.sound_volume, 0.5);
    let written = serde_json::to_value(settings).unwrap();
    assert_eq!(written["LegacyProxyUrl"], "https://legacy.example");
    assert_eq!(written["HasLegacyProxy"], true);
    assert!(written.get("media_proxy_url").is_none());
    assert_eq!(written.as_object().unwrap().len(), 15 + 2);
}
