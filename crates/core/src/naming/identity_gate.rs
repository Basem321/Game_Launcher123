//! Library identity gate matching C# `GameIdentityGate`.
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
