//! Group (`radial.json`) configuration shape.

use crate::models::ItemConfig;
use serde::{Deserialize, Serialize};

/// Matches the public fields in the established `GroupConfig` shape used by wheel JSON files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GroupConfig {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub icon_path: Option<String>,
    #[serde(default = "default_accent", deserialize_with = "accent_or_default")]
    pub accent: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub center: Option<String>,
    #[serde(default)]
    pub items: Vec<ItemConfig>,
}

fn default_accent() -> Option<String> {
    Some("#FF7A2E".into())
}

/// BUG-051: an explicit JSON `null` means the same as a missing accent
/// (the historical default), not a divergent `None`.
fn accent_or_default<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.or_else(default_accent))
}

impl Default for GroupConfig {
    fn default() -> Self {
        Self {
            name: None,
            icon_path: None,
            accent: default_accent(),
            theme: None,
            source: None,
            center: None,
            items: Vec::new(),
        }
    }
}
