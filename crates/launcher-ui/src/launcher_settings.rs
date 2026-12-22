use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    pub lower_ping_enabled: bool,
    /// Library display mode: "wheel" (default) or "cards".
    #[serde(default = "default_display_mode")]
    pub display_mode: String,
    /// "Use online media service" toggle (default on). Off = keyless only.
    #[serde(default = "default_online_media")]
    pub online_media_enabled: bool,
    /// Subtle background depth, ambient motion, and card hover effects (default on).
    #[serde(default = "default_cinematic_effects")]
    pub cinematic_effects: bool,
    /// Visual effects intensity: "full" (default), "subtle", or "off".
    #[serde(default = "default_visual_effects")]
    pub visual_effects: String,
}

fn default_display_mode() -> String {
    "wheel".to_owned()
}

fn default_online_media() -> bool {
    true
}

fn default_cinematic_effects() -> bool {
    true
}

fn default_visual_effects() -> String {
    "full".to_owned()
}

/// Normalize a stored/user visual effects mode; anything unknown is "full".
pub fn normalize_visual_effects(value: &str) -> String {
    let lower = value.trim().to_ascii_lowercase();
    if lower == "subtle" || lower == "off" {
        lower
    } else {
        "full".to_owned()
    }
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
            lower_ping_enabled: false,
            display_mode: default_display_mode(),
            online_media_enabled: default_online_media(),
            cinematic_effects: default_cinematic_effects(),
            visual_effects: default_visual_effects(),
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
        read_bool(obj, "LowerPingEnabled", &mut settings.lower_ping_enabled);
        read_bool(
            obj,
            "OnlineMediaEnabled",
            &mut settings.online_media_enabled,
        );
        read_bool(obj, "CinematicEffects", &mut settings.cinematic_effects);
        if let Some(fx) = obj.get("VisualEffects").and_then(Value::as_str) {
            settings.visual_effects = normalize_visual_effects(fx);
        } else if !settings.cinematic_effects {
            settings.visual_effects = "off".to_owned();
        }
        // Legacy keys from removed features (e.g. old proxy/media fields) are ignored.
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

    #[cfg(test)]
    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        // BUG-090: locked, atomic read-modify-write via the shared store;
        // corrupt files are preserved and refused, never reset to {}.
        self.save_all(data_dir).map(|_| ())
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
#[path = "launcher_settings_tests.rs"]
mod tests;
