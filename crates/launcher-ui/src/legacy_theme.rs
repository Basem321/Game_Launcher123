use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LegacyUiTheme {
    pub center_radius: f64,
    pub inner_gap: f64,
    pub slice_pad: f64,
    pub tile_size: f64,
    pub anim_speed: f64,
    pub open_ease: f64,
    pub font_scale: f64,
    pub dim_alpha: f64,
    pub font_family: String,
    pub accent: String,
    pub adaptive: bool,
    pub sounds: bool,
    pub open_sound: String,
    pub dice_sound: String,
}

impl Default for LegacyUiTheme {
    fn default() -> Self {
        Self {
            center_radius: 82.0,
            inner_gap: 10.0,
            slice_pad: 1.6,
            tile_size: 50.0,
            anim_speed: 1.0,
            open_ease: 3.0,
            font_scale: 1.0,
            dim_alpha: 0.48,
            font_family: "Segoe UI".to_owned(),
            accent: String::new(),
            adaptive: true,
            sounds: true,
            open_sound: String::new(),
            dice_sound: String::new(),
        }
    }
}

impl LegacyUiTheme {
    pub fn load() -> Self {
        let Some(path) = groups_root().map(|root| root.join("theme.json")) else {
            return Self::default();
        };
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn sound_path(&self, event: &str) -> Option<PathBuf> {
        let configured = match event {
            "open" => &self.open_sound,
            "dice" => &self.dice_sound,
            _ => return None,
        };
        let value = configured.trim();
        if value.is_empty() {
            return None;
        }
        let path = Path::new(value);
        let resolved = if path.is_absolute() {
            path.to_path_buf()
        } else {
            groups_root()?.join(path)
        };
        resolved.is_file().then_some(resolved)
    }
}

pub fn groups_root() -> Option<PathBuf> {
    dirs::document_dir().map(|path| path.join("Game Groups"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_theme_defaults_match_csharp_theme() {
        let theme = LegacyUiTheme::default();
        assert_eq!(theme.center_radius, 82.0);
        assert_eq!(theme.inner_gap, 10.0);
        assert_eq!(theme.slice_pad, 1.6);
        assert_eq!(theme.anim_speed, 1.0);
        assert_eq!(theme.font_family, "Segoe UI");
        assert!(theme.adaptive && theme.sounds);
    }

    #[test]
    fn theme_json_accepts_the_csharp_camel_case_contract() {
        let theme: LegacyUiTheme = serde_json::from_str(
            r#"{"centerRadius":91,"fontFamily":"Arial","sounds":false,"diceSound":"dice.wav"}"#,
        )
        .unwrap();
        assert_eq!(theme.center_radius, 91.0);
        assert_eq!(theme.font_family, "Arial");
        assert!(!theme.sounds);
        assert_eq!(theme.dice_sound, "dice.wav");
        assert_eq!(theme.inner_gap, 10.0);
    }
}
