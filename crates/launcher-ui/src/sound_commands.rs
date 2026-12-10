use crate::audio::{
    play_embedded_sound, play_sound_file, resolve_packaged_sound, set_loop_speed, start_loop,
    stop_loop,
};
use crate::launcher_settings::{data_dir, LauncherSettings};
use crate::legacy_theme::LegacyUiTheme;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const HOVER_THROTTLE_MS: u64 = 60;
static LAST_HOVER_MS: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
pub async fn play_sound(event: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || play_sound_sync(event))
        .await
        .map_err(|err| err.to_string())?
}

/// Starts a named seamless loop (single instance per id; replaces any
/// already-running loop with the same id). Used for the wheel spin loop and
/// the Game Guard scan loop.
#[tauri::command]
pub async fn audio_loop_start(loop_id: String, event: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || start_loop(&loop_id, &event))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn audio_loop_stop(loop_id: String, fade: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || stop_loop(&loop_id, fade))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn audio_loop_speed(loop_id: String, speed: f32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || set_loop_speed(&loop_id, speed))
        .await
        .map_err(|err| err.to_string())?
}

fn is_throttled_event(event: &str) -> bool {
    matches!(
        event,
        "game_hover"
            | "ui_hover"
            | "button_hover"
            | "menu_item_hover"
            | "slider_tick"
            | "wheel_sector_tick"
    )
}

fn play_sound_sync(event: String) -> Result<(), String> {
    let settings = LauncherSettings::load(&data_dir());
    if !settings.sounds_audible() {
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
    if is_throttled_event(&event) {
        let prev = LAST_HOVER_MS.load(Ordering::Relaxed);
        if now_ms.saturating_sub(prev) < HOVER_THROTTLE_MS {
            return Ok(());
        }
        LAST_HOVER_MS.store(now_ms, Ordering::Relaxed);
    } else if event == "button_click" || event == "game_launch" {
        LAST_HOVER_MS.store(now_ms, Ordering::Relaxed);
    }

    let Some((file, category)) = resolve_packaged_sound(&event) else {
        return Ok(());
    };
    // User theme sound overrides still win for their event, at the same
    // category volume the packaged asset would have used (times the legacy
    // 0.6 headroom factor custom files historically used).
    if let Some(path) = theme.sound_path(&event) {
        let volume = settings.category_volume(category) * 0.6;
        return play_sound_file(&path, volume.clamp(0.0, 1.0));
    }
    play_embedded_sound(file, settings.category_volume(category))
}
