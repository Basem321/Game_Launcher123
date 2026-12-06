use crate::audio::{play_embedded_sound, play_sound_file, resolve_ui_sound_file, SoundMap};
use crate::launcher_settings::{data_dir, LauncherSettings};
use crate::legacy_theme::LegacyUiTheme;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

static MASCOT_SOUNDS: OnceLock<Mutex<SoundMap>> = OnceLock::new();

#[tauri::command]
pub async fn play_sound(event: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || play_sound_sync(event))
        .await
        .map_err(|err| err.to_string())?
}

fn play_sound_sync(event: String) -> Result<(), String> {
    let settings = LauncherSettings::load(&data_dir());
    if !settings.sounds_enabled {
        return Ok(());
    }
    let theme = LegacyUiTheme::load();
    if !theme.sounds {
        return Ok(());
    }
    if let Some(path) = theme.sound_path(&event) {
        return play_sound_file(&path, settings.sound_volume as f32 * 0.6);
    }
    let (file, scale) = if let Some(file) = resolve_ui_sound_file(&event) {
        (file.to_owned(), 1.0)
    } else {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos() as u64)
            .unwrap_or_default();
        let roll = (now % 1_000_000) as f32 / 1_000_000.0;
        let map = MASCOT_SOUNDS.get_or_init(|| Mutex::new(SoundMap::bundled()));
        let mut guard = map
            .lock()
            .map_err(|_| "sound map is unavailable".to_owned())?;
        let Some(selected) = guard.choose_file(
            &event,
            settings.mascot_easter_egg_voice,
            roll,
            now / 1_000_000,
        ) else {
            return Ok(());
        };
        selected
    };
    play_embedded_sound(&file, settings.sound_volume as f32 * scale)
}
