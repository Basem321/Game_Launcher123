use radial_core::models::{DetectedGame, GroupConfig, ItemConfig, LauncherSettings};
use serde::Deserialize;
use std::path::PathBuf;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
        .join(name)
}

#[derive(Deserialize)]
struct ModelsFixture {
    game: DetectedGame,
    item: ItemConfig,
    group: GroupConfig,
    settings: LauncherSettings,
    #[serde(rename = "settingsSchema")]
    settings_schema: Vec<String>,
    #[serde(rename = "gameSchema")]
    game_schema: Vec<String>,
    #[serde(rename = "itemSchema")]
    item_schema: Vec<String>,
    #[serde(rename = "groupSchema")]
    group_schema: Vec<String>,
    #[serde(rename = "mediaProxyCases")]
    media_proxy_cases: Vec<MediaProxyCase>,
}

#[derive(Deserialize)]
struct MediaProxyCase {
    url: String,
    expected: bool,
}

#[test]
fn model_fixture_matches_csharp_json_shape() {
    let raw = std::fs::read_to_string(fixture_path("models.json")).unwrap();
    let fixture: ModelsFixture = serde_json::from_str(&raw).unwrap();
    assert_eq!(fixture.game.get_media_lookup_name(), "Example Game");
    assert!(fixture.game.raw_name.is_none());
    assert_eq!(fixture.item.franchise.as_ref().unwrap().len(), 1);
    assert_eq!(fixture.item.genre.as_deref(), Some("Action"));
    assert_eq!(fixture.group.accent.as_deref(), Some("#FF7A2E"));
    assert!(!fixture.settings.game_guard_enabled);
    assert!(fixture.settings.sounds_enabled);
    assert_eq!(fixture.settings.sound_volume, 0.7);

    let game = serde_json::to_value(&fixture.game).unwrap();
    assert!(game.get("RawName").unwrap().is_null());
    let game_keys = game
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    let mut expected_game_keys = fixture.game_schema;
    expected_game_keys.sort();
    assert_eq!(game_keys, expected_game_keys);
    let item = serde_json::to_value(&fixture.item).unwrap();
    let item_keys = item
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    let mut expected_item_keys = fixture.item_schema;
    expected_item_keys.sort();
    assert_eq!(item_keys, expected_item_keys);
    let group = serde_json::to_value(&fixture.group).unwrap();
    assert_eq!(group["Accent"], serde_json::json!("#FF7A2E"));
    let group_keys = group
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    let mut expected_group_keys = fixture.group_schema;
    expected_group_keys.sort();
    assert_eq!(group_keys, expected_group_keys);

    let settings = serde_json::to_value(&fixture.settings).unwrap();
    assert_eq!(settings["GameGuardEnabled"], serde_json::json!(false));
    assert_eq!(settings["IgdbClientId"], serde_json::json!(""));
    let settings_keys = settings
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    let mut expected_settings_keys = fixture.settings_schema;
    expected_settings_keys.sort();
    assert_eq!(settings_keys, expected_settings_keys);
    assert_eq!(settings["IgdbClientSecretEncrypted"], serde_json::json!(""));
    assert_eq!(
        settings["SteamGridDbApiKeyEncrypted"],
        serde_json::json!("")
    );

    for case in fixture.media_proxy_cases {
        let mut settings = fixture.settings.clone();
        settings.media_proxy_url = case.url;
        let value = serde_json::to_value(settings).unwrap();
        assert_eq!(value["HasMediaProxy"], serde_json::json!(case.expected));
    }
}
