//! Field-scoped persistence for `LauncherSettings` and `FeaturesConfig`.
//!
//! Full-object saves are still available for explicit replace/import
//! flows, but concurrent single-field UI updates use these helpers so a
//! stale snapshot can never overwrite unrelated fields. Callers must
//! hold `settings_tx::lock_settings_transaction()`.

use crate::features::FeaturesConfig;
use crate::json_store::update_json_object;
use crate::launcher_settings::{
    normalize_display_mode, normalize_visual_effects, LauncherSettings,
};
use serde_json::Value;
use std::path::Path;

const SETTINGS_FIELDS: [&str; 17] = [
    "soundsEnabled",
    "soundVolume",
    "muted",
    "uiVolume",
    "wheelVolume",
    "gameVolume",
    "notificationVolume",
    "startupSoundEnabled",
    "spinEnabled",
    "accentColors",
    "slideArtwork",
    "gameGuardEnabled",
    "lowerPingEnabled",
    "displayMode",
    "onlineMediaEnabled",
    "cinematicEffects",
    "visualEffects",
];

const FEATURE_FIELDS: [&str; 15] = [
    "use_tauri_launcher",
    "accent_per_game",
    "playtime_lastplayed",
    "pin_collections",
    "images_per_slice",
    "hotkey_search",
    "tray_single_instance",
    "welcome_first_run",
    "xinput",
    "themes_json",
    "cinematic_mode",
    "settings_export_import",
    "network_path_engine",
    "guard_controls",
    "global_hotkey",
];

fn settings_storage_key(field: &str) -> Result<&'static str, String> {
    match field {
        "soundsEnabled" => Ok("SoundsEnabled"),
        "soundVolume" => Ok("SoundVolume"),
        "muted" => Ok("Muted"),
        "uiVolume" => Ok("UiVolume"),
        "wheelVolume" => Ok("WheelVolume"),
        "gameVolume" => Ok("GameVolume"),
        "notificationVolume" => Ok("NotificationVolume"),
        "startupSoundEnabled" => Ok("StartupSoundEnabled"),
        "spinEnabled" => Ok("SpinEnabled"),
        "accentColors" => Ok("AccentColors"),
        "slideArtwork" => Ok("SlideArtwork"),
        "gameGuardEnabled" => Ok("GameGuardEnabled"),
        "lowerPingEnabled" => Ok("LowerPingEnabled"),
        "displayMode" => Ok("DisplayMode"),
        "onlineMediaEnabled" => Ok("OnlineMediaEnabled"),
        "cinematicEffects" => Ok("CinematicEffects"),
        "visualEffects" => Ok("VisualEffects"),
        _ => Err(format!("unknown settings field: {field}")),
    }
}

fn settings_field_value(settings: &LauncherSettings, field: &str) -> Result<Value, String> {
    let value = match field {
        "soundsEnabled" => Value::Bool(settings.sounds_enabled),
        "soundVolume" => serde_json::json!(settings.sound_volume.clamp(0.0, 1.0)),
        "muted" => Value::Bool(settings.muted),
        "uiVolume" => serde_json::json!(settings.ui_volume.clamp(0.0, 1.0)),
        "wheelVolume" => serde_json::json!(settings.wheel_volume.clamp(0.0, 1.0)),
        "gameVolume" => serde_json::json!(settings.game_volume.clamp(0.0, 1.0)),
        "notificationVolume" => serde_json::json!(settings.notification_volume.clamp(0.0, 1.0)),
        "startupSoundEnabled" => Value::Bool(settings.startup_sound_enabled),
        "spinEnabled" => Value::Bool(settings.spin_enabled),
        "accentColors" => Value::Bool(settings.accent_colors),
        "slideArtwork" => Value::Bool(settings.slide_artwork),
        "gameGuardEnabled" => Value::Bool(settings.game_guard_enabled),
        "lowerPingEnabled" => Value::Bool(settings.lower_ping_enabled),
        "displayMode" => Value::String(normalize_display_mode(&settings.display_mode)),
        "onlineMediaEnabled" => Value::Bool(settings.online_media_enabled),
        "cinematicEffects" => Value::Bool(settings.cinematic_effects),
        "visualEffects" => Value::String(normalize_visual_effects(&settings.visual_effects)),
        _ => return Err(format!("unknown settings field: {field}")),
    };
    Ok(value)
}

impl LauncherSettings {
    pub fn save_fields(
        &self,
        data_dir: &Path,
        fields: &[String],
    ) -> Result<LauncherSettings, String> {
        if fields.is_empty() {
            return Ok(Self::load(data_dir));
        }
        let mut validated = Vec::with_capacity(fields.len());
        for field in fields {
            validated.push((
                settings_storage_key(field)?,
                settings_field_value(self, field)?,
            ));
        }
        let path = data_dir.join("settings.json");
        update_json_object(&path, |obj| {
            for (key, value) in &validated {
                obj.insert((*key).to_owned(), value.clone());
            }
            Ok(())
        })?;
        let loaded = Self::load(data_dir);
        for field in fields {
            if settings_field_value(&loaded, field)? != settings_field_value(self, field)? {
                return Err(format!(
                    "saved settings field {field} could not be verified after writing"
                ));
            }
        }
        Ok(loaded)
    }

    pub fn save_all(&self, data_dir: &Path) -> Result<LauncherSettings, String> {
        let fields: Vec<String> = SETTINGS_FIELDS.iter().map(|f| (*f).to_owned()).collect();
        self.save_fields(data_dir, &fields)
    }

    pub fn save_lower_ping_enabled(
        data_dir: &Path,
        enabled: bool,
    ) -> Result<LauncherSettings, String> {
        let path = data_dir.join("settings.json");
        update_json_object(&path, |obj| {
            obj.insert("LowerPingEnabled".into(), Value::Bool(enabled));
            Ok(())
        })?;
        let loaded = Self::load(data_dir);
        if loaded.lower_ping_enabled != enabled {
            return Err("saved LowerPingEnabled could not be verified after writing".to_owned());
        }
        Ok(loaded)
    }
}

impl FeaturesConfig {
    pub fn save_fields_to(&self, path: &Path, fields: &[String]) -> Result<FeaturesConfig, String> {
        let mut effective = self.clone();
        effective.lock_core_flags();
        let known = serde_json::to_value(&effective).map_err(|e| e.to_string())?;
        let known = known
            .as_object()
            .ok_or_else(|| "features must be an object".to_owned())?;
        let mut validated = Vec::with_capacity(fields.len());
        for field in fields {
            let value = known
                .get(field)
                .ok_or_else(|| format!("unknown feature field: {field}"))?
                .clone();
            validated.push((field.clone(), value));
        }
        if fields.is_empty() {
            return Ok(Self::load_from(path));
        }
        update_json_object(path, |obj| {
            for (key, value) in &validated {
                obj.insert(key.clone(), value.clone());
            }
            Ok(())
        })?;
        let loaded = Self::load_from(path);
        let loaded_json = serde_json::to_value(&loaded).map_err(|e| e.to_string())?;
        let loaded_obj = loaded_json
            .as_object()
            .ok_or_else(|| "features must be an object".to_owned())?;
        for (key, expected) in &validated {
            if loaded_obj.get(key) != Some(expected) {
                return Err(format!(
                    "saved feature field {key} could not be verified after writing"
                ));
            }
        }
        Ok(loaded)
    }

    pub fn save_all_to(&self, path: &Path) -> Result<FeaturesConfig, String> {
        let fields: Vec<String> = FEATURE_FIELDS.iter().map(|f| (*f).to_owned()).collect();
        self.save_fields_to(path, &fields)
    }

    pub fn save_network_path_engine(path: &Path, enabled: bool) -> Result<FeaturesConfig, String> {
        update_json_object(path, |obj| {
            obj.insert("network_path_engine".into(), Value::Bool(enabled));
            Ok(())
        })?;
        let loaded = Self::load_from(path);
        if loaded.network_path_engine != enabled {
            return Err("saved network_path_engine could not be verified after writing".to_owned());
        }
        Ok(loaded)
    }
}
