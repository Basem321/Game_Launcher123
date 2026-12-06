use crate::audio::{play_embedded_sound, play_sound_file, resolve_ui_sound_file, SoundMap};
use crate::launcher_settings::{data_dir, LauncherSettings};
use crate::legacy_theme::LegacyUiTheme;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const HOVER_THROTTLE_MS: u64 = 60;
static MASCOT_SOUNDS: OnceLock<Mutex<SoundMap>> = OnceLock::new();
static LAST_HOVER_MS: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
pub async fn play_sound(event: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || play_sound_sync(event))
        .await
        .map_err(|err| err.to_string())?
}

fn is_hover_event(event: &str) -> bool {
    event == "hover" || event.starts_with("hover_")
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
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default();
    if is_hover_event(&event) {
        let prev = LAST_HOVER_MS.load(Ordering::Relaxed);
        if now_ms.saturating_sub(prev) < HOVER_THROTTLE_MS {
            return Ok(());
        }
        LAST_HOVER_MS.store(now_ms, Ordering::Relaxed);
    } else if event == "click" || event == "launch" {
        LAST_HOVER_MS.store(now_ms, Ordering::Relaxed);
    }

    if let Some(path) = theme.sound_path(&event) {
        return play_sound_file(&path, (settings.sound_volume as f32 * 0.6).clamp(0.0, 1.0));
    }
    let (file, scale) = if let Some((file, scale)) = resolve_ui_sound_file(&event) {
        (file.to_owned(), scale)
    } else {
        let roll = ((now_ms % 1000) as f32) / 1000.0;
        let map = MASCOT_SOUNDS.get_or_init(|| Mutex::new(SoundMap::bundled()));
        let mut guard = map
            .lock()
            .map_err(|_| "sound map is unavailable".to_owned())?;
        let Some(selected) = guard.choose_file(
            &event,
            settings.mascot_easter_egg_voice,
            roll,
            now_ms,
        ) else {
            return Ok(());
        };
        selected
    };
    let final_volume = (settings.sound_volume as f32 * scale).clamp(0.0, 1.0);
    play_embedded_sound(&file, final_volume)
}
