use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherSettings {
    pub sounds_enabled: bool,
    pub sound_volume: f64,
    pub muted: bool,
    pub ui_volume: f64,
    pub wheel_volume: f64,
    pub game_volume: f64,
    pub notification_volume: f64,
    pub startup_sound_enabled: bool,
    pub spin_enabled: bool,
    pub accent_colors: bool,
    pub slide_artwork: bool,
    pub game_guard_enabled: bool,
    pub media_proxy_url: String,
    /// Library display mode: "wheel" (default) or "cards".
    #[serde(default = "default_display_mode")]
    pub display_mode: String,
}

fn default_display_mode() -> String {
    "wheel".to_owned()
}

/// Normalize a stored/user display mode; anything unknown is "wheel".
pub fn normalize_display_mode(value: &str) -> String {
    if value.eq_ignore_ascii_case("cards") {
        "cards".to_owned()
    } else {
        "wheel".to_owned()
    }
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            sounds_enabled: true,
            sound_volume: 0.7,
            muted: false,
            ui_volume: 1.0,
            wheel_volume: 1.0,
            game_volume: 1.0,
            notification_volume: 1.0,
            startup_sound_enabled: true,
            spin_enabled: true,
            // Matches the established AccentColors default (and radial-core).
            accent_colors: true,
            slide_artwork: true,
            game_guard_enabled: false,
            media_proxy_url: String::new(),
            display_mode: default_display_mode(),
        }
    }
}

impl LauncherSettings {
    pub fn sounds_audible(&self) -> bool {
        self.sounds_enabled && !self.muted
    }

    /// Master × category volume multiplier (0.0..=1.0), applied at play time
    /// so slider changes take effect immediately without restart.
    pub fn category_volume(&self, category: crate::audio::SoundCategory) -> f32 {
        let category_volume = match category {
            crate::audio::SoundCategory::Ui => self.ui_volume,
            crate::audio::SoundCategory::Wheel => self.wheel_volume,
            crate::audio::SoundCategory::Game => self.game_volume,
            crate::audio::SoundCategory::Notification => self.notification_volume,
        };
        (self.sound_volume.clamp(0.0, 1.0) * category_volume.clamp(0.0, 1.0)) as f32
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
        read_bool(obj, "Muted", &mut settings.muted);
        read_number(obj, "UiVolume", &mut settings.ui_volume);
        read_number(obj, "WheelVolume", &mut settings.wheel_volume);
        read_number(obj, "GameVolume", &mut settings.game_volume);
        read_number(obj, "NotificationVolume", &mut settings.notification_volume);
        read_bool(
            obj,
            "StartupSoundEnabled",
            &mut settings.startup_sound_enabled,
        );
        read_bool(obj, "SpinEnabled", &mut settings.spin_enabled);
        read_bool(obj, "AccentColors", &mut settings.accent_colors);
        read_bool(obj, "SlideArtwork", &mut settings.slide_artwork);
        read_bool(obj, "GameGuardEnabled", &mut settings.game_guard_enabled);
        if let Some(url) = obj.get("MediaProxyUrl").and_then(Value::as_str) {
            settings.media_proxy_url = url.to_owned();
        }
        if let Some(mode) = obj.get("DisplayMode").and_then(Value::as_str) {
            settings.display_mode = normalize_display_mode(mode);
        }
        settings.sound_volume = settings.sound_volume.clamp(0.0, 1.0);
        settings.ui_volume = settings.ui_volume.clamp(0.0, 1.0);
        settings.wheel_volume = settings.wheel_volume.clamp(0.0, 1.0);
        settings.game_volume = settings.game_volume.clamp(0.0, 1.0);
        settings.notification_volume = settings.notification_volume.clamp(0.0, 1.0);
        settings
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        let path = settings_path(data_dir);
        // BUG-090: locked, atomic read-modify-write via the shared store;
        // corrupt files are preserved and refused, never reset to {}.
        crate::json_store::update_json_object(&path, |obj| {
            obj.insert("SoundsEnabled".into(), Value::Bool(self.sounds_enabled));
            obj.insert(
                "SoundVolume".into(),
                serde_json::json!(self.sound_volume.clamp(0.0, 1.0)),
            );
            obj.insert("Muted".into(), Value::Bool(self.muted));
            for (key, value) in [
                ("UiVolume", self.ui_volume),
                ("WheelVolume", self.wheel_volume),
                ("GameVolume", self.game_volume),
                ("NotificationVolume", self.notification_volume),
            ] {
                obj.insert(key.into(), serde_json::json!(value.clamp(0.0, 1.0)));
            }
            obj.insert(
                "StartupSoundEnabled".into(),
                Value::Bool(self.startup_sound_enabled),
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
            obj.insert(
                "DisplayMode".into(),
                Value::String(normalize_display_mode(&self.display_mode)),
            );
            Ok(())
        })?;
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::SoundCategory;

    #[test]
    fn category_volumes_round_trip_and_multiply_master() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/audio-settings");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("settings.json"),
            r#"{"SoundsEnabled":true,"SoundVolume":0.5,"Muted":false,"UiVolume":0.8,"WheelVolume":0.6,"GameVolume":0.4,"NotificationVolume":2.0,"StartupSoundEnabled":false,"UnknownFutureKey":7}"#,
        )
        .unwrap();
        let loaded = LauncherSettings::load(&dir);
        assert!((loaded.category_volume(SoundCategory::Ui) - 0.4).abs() < 0.001);
        assert!((loaded.category_volume(SoundCategory::Wheel) - 0.3).abs() < 0.001);
        assert!((loaded.category_volume(SoundCategory::Game) - 0.2).abs() < 0.001);
        // Out-of-range stored values clamp to 1.0.
        assert!((loaded.category_volume(SoundCategory::Notification) - 0.5).abs() < 0.001);
        assert!(!loaded.startup_sound_enabled);
        assert!(loaded.sounds_audible());

        let mut muted = loaded.clone();
        muted.muted = true;
        assert!(!muted.sounds_audible());
        muted.save(&dir).unwrap();
        let raw = fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(
            raw.contains("\"UnknownFutureKey\": 7"),
            "unknown keys are preserved: {raw}"
        );
        assert!(raw.contains("\"WheelVolume\": 0.6"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn display_mode_defaults_to_wheel_and_round_trips_cards() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/display-mode");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // Legacy file without DisplayMode loads as wheel.
        fs::write(dir.join("settings.json"), r#"{"SoundsEnabled":true}"#).unwrap();
        assert_eq!(LauncherSettings::load(&dir).display_mode, "wheel");
        // Unknown stored values normalize to wheel instead of breaking.
        fs::write(dir.join("settings.json"), r#"{"DisplayMode":"grid"}"#).unwrap();
        assert_eq!(LauncherSettings::load(&dir).display_mode, "wheel");

        let cards = LauncherSettings {
            display_mode: "cards".to_owned(),
            ..Default::default()
        };
        cards.save(&dir).unwrap();
        assert_eq!(LauncherSettings::load(&dir).display_mode, "cards");
        let raw = fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(
            raw.contains("\"DisplayMode\": \"cards\""),
            "saved mode: {raw}"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
