use radial_core::models::DetectedGame;
use radial_discovery::dedup::{merge_and_dedup, source_priority};
use serde::Deserialize;
use std::path::PathBuf;

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
        .join("dedup.json")
}

#[derive(Deserialize)]
struct DedupFixture {
    cases: Vec<DedupCase>,
}

#[derive(Deserialize)]
struct DedupCase {
    name: String,
    groups: Vec<Vec<DetectedGame>>,
    #[serde(rename = "expectedUniqueIds")]
    expected_unique_ids: Vec<String>,
}

#[test]
fn dedup_fixture_matches_rust() {
    let raw = std::fs::read_to_string(fixture_path()).unwrap();
    let fixture: DedupFixture = serde_json::from_str(&raw).unwrap();

    for case in fixture.cases {
        let actual = merge_and_dedup(&case.groups);
        let ids: Vec<_> = actual.into_iter().map(|game| game.unique_id).collect();
        assert_eq!(ids, case.expected_unique_ids, "{}", case.name);
    }
}

#[test]
fn source_priority_matches_csharp_provider_order() {
    let sources = [
        "Steam",
        "Epic",
        "GOG",
        "Xbox",
        "EA",
        "Ubisoft",
        "Battle.net",
        "Registry",
        "FolderScan",
        "Manual",
    ];
    let priorities: Vec<_> = sources
        .iter()
        .map(|source| source_priority(source))
        .collect();
    assert_eq!(priorities, (0..10).collect::<Vec<_>>());
}
