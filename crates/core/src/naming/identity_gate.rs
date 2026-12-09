//! Library identity gate from the established identity-gate rules.
use super::normalizer::NameNormalizer;

pub struct GameIdentityGate;

impl GameIdentityGate {
    pub const GATE_SOURCE: &'static str = "GameGate";

    pub fn is_placeholder_title(name: Option<&str>, app_id: Option<&str>) -> bool {
        if let Some(id) = app_id {
            if id.trim() == "480" {
                return true;
            }
        }
        NameNormalizer::normalize(name.unwrap_or("")) == "spacewar"
    }

    pub fn should_drop_as_not_a_game(
        is_manual: bool,
        has_manual_override: bool,
        steam_not_found: bool,
        igdb_not_found: bool,
    ) -> bool {
        !is_manual && !has_manual_override && steam_not_found && igdb_not_found
    }
}

#[cfg(test)]
mod tests {
    use super::GameIdentityGate;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        name: Option<String>,
        #[serde(rename = "appId")]
        app_id: Option<String>,
        placeholder: bool,
    }

    #[test]
    fn app_id_480_matches_fixture() {
        let fixture: Fixture =
            serde_json::from_str(include_str!("../../../../tests/fixtures/appid_480.json"))
                .unwrap();
        for case in fixture.cases {
            assert_eq!(
                GameIdentityGate::is_placeholder_title(
                    case.name.as_deref(),
                    case.app_id.as_deref()
                ),
                case.placeholder
            );
        }
    }
}
