use super::api_client_support::{spawn_mock_http, MockReply};
use crate::cache::MediaPaths;
use crate::models::{MediaCredentials, UreqTransport};
use crate::resolver::MediaResolver;
use crate::sources::endpoints::ProviderEndpoints;
use crate::time::FakeClock;

#[test]
fn real_resolver_isolates_provider_responses_and_cache_between_games() {
    let (base, _) = spawn_mock_http(|path, _| {
        if path.starts_with("/steam/api/storesearch/") {
            let (id, name) = if path.contains("term=Alpha") {
                ("111", "Alpha")
            } else if path.contains("term=Beta") {
                ("222", "Beta")
            } else {
                return MockReply::Raw(404, "application/json", "{}".into(), vec![]);
            };
            MockReply::Raw(
                200,
                "application/json",
                format!(r#"{{"items":[{{"id":{id},"name":"{name}"}}]}}"#),
                vec![],
            )
        } else if path.starts_with("/steam/api/appdetails?appids=111") {
            MockReply::Raw(
                200,
                "application/json",
                r#"{"111":{"success":true,"data":{"name":"Alpha","short_description":"Alpha desc"}}}"#.into(),
                vec![],
            )
        } else if path.starts_with("/steam/api/appdetails?appids=222") {
            MockReply::Raw(
                200,
                "application/json",
                r#"{"222":{"success":true,"data":{"name":"Beta","short_description":"Beta desc"}}}"#.into(),
                vec![],
            )
        } else {
            MockReply::Raw(404, "application/json", "{}".into(), vec![])
        }
    });
    let dir = std::env::temp_dir().join(format!("radial-api-cross-game-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = UreqTransport;
    let mut resolver = MediaResolver::load(
        MediaPaths::from_dir(dir.clone()),
        MediaCredentials::default(),
        &clock,
        &transport,
        &|_| {},
    )
    .with_endpoints(ProviderEndpoints::for_mock_base(&base));

    let alpha = resolver.resolve("uid_alpha", "Alpha", None);
    let beta = resolver.resolve("uid_beta", "Beta", None);
    assert_eq!(
        (
            alpha.title.as_str(),
            alpha.app_id.as_str(),
            alpha.source.as_str()
        ),
        ("Alpha", "111", "Steam")
    );
    assert_eq!(
        (
            beta.title.as_str(),
            beta.app_id.as_str(),
            beta.source.as_str()
        ),
        ("Beta", "222", "Steam")
    );
    // Cached resolutions remain keyed and isolated per game.
    let alpha_again = resolver.resolve("uid_alpha", "Alpha", None);
    let beta_again = resolver.resolve("uid_beta", "Beta", None);
    assert_eq!(alpha_again.app_id, "111");
    assert_eq!(beta_again.app_id, "222");
    let _ = std::fs::remove_dir_all(&dir);
}
