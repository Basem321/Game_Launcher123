use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherSettings {
    pub sounds_enabled: bool,
    pub sound_volume: f64,
    pub mascot_animation_enabled: bool,
    pub mascot_easter_egg_voice: bool,
    pub spin_enabled: bool,
    pub accent_colors: bool,
    pub slide_artwork: bool,
    pub game_guard_enabled: bool,
    pub media_proxy_url: String,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            sounds_enabled: true,
            sound_volume: 0.7,
            mascot_animation_enabled: true,
            mascot_easter_egg_voice: false,
            spin_enabled: true,
            accent_colors: false,
            slide_artwork: true,
            game_guard_enabled: false,
            media_proxy_url: String::new(),
        }
    }
}

impl LauncherSettings {
    pub fn load(data_dir: &Path) -> Self {
        let path = settings_path(data_dir);
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(value) = serde_json::from_str::<Value>(&raw) else {
            return Self::default();
        };
        let mut settings = Self::default();
        let Some(obj) = value.as_object() else {
            return settings;
        };
        read_bool(obj, "SoundsEnabled", &mut settings.sounds_enabled);
        read_number(obj, "SoundVolume", &mut settings.sound_volume);
        read_bool(
            obj,
            "MascotAnimationEnabled",
            &mut settings.mascot_animation_enabled,
        );
        read_bool(
            obj,
            "MascotEasterEggVoice",
            &mut settings.mascot_easter_egg_voice,
        );
        read_bool(obj, "SpinEnabled", &mut settings.spin_enabled);
        read_bool(obj, "AccentColors", &mut settings.accent_colors);
        read_bool(obj, "SlideArtwork", &mut settings.slide_artwork);
        read_bool(obj, "GameGuardEnabled", &mut settings.game_guard_enabled);
        if let Some(url) = obj.get("MediaProxyUrl").and_then(Value::as_str) {
            settings.media_proxy_url = url.to_owned();
        }
        settings.sound_volume = settings.sound_volume.clamp(0.0, 1.0);
        settings
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        let path = settings_path(data_dir);
        let mut value = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| Value::Object(Map::new()));
        let obj = value
            .as_object_mut()
            .ok_or_else(|| "settings.json root must be an object".to_owned())?;
        obj.insert("SoundsEnabled".into(), Value::Bool(self.sounds_enabled));
        obj.insert(
            "SoundVolume".into(),
            serde_json::json!(self.sound_volume.clamp(0.0, 1.0)),
        );
        obj.insert(
            "MascotAnimationEnabled".into(),
            Value::Bool(self.mascot_animation_enabled),
        );
        obj.insert(
            "MascotEasterEggVoice".into(),
            Value::Bool(self.mascot_easter_egg_voice),
        );
        obj.insert("SpinEnabled".into(), Value::Bool(self.spin_enabled));
        obj.insert("AccentColors".into(), Value::Bool(self.accent_colors));
        obj.insert("SlideArtwork".into(), Value::Bool(self.slide_artwork));
        obj.insert(
            "GameGuardEnabled".into(),
            Value::Bool(self.game_guard_enabled),
        );
        obj.insert(
            "MediaProxyUrl".into(),
            Value::String(self.media_proxy_url.trim().to_owned()),
        );
        fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| e.to_string())
    }
}

pub fn data_dir() -> PathBuf {
    crate::features::FeaturesConfig::resolve_data_dir()
}

fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

fn read_bool(obj: &Map<String, Value>, key: &str, target: &mut bool) {
    if let Some(value) = obj.get(key).and_then(Value::as_bool) {
        *target = value;
    }
}

fn read_number(obj: &Map<String, Value>, key: &str, target: &mut f64) {
    if let Some(value) = obj
        .get(key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
    {
        *target = value;
    }
}
