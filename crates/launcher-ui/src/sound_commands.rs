use crate::audio::{
    audio_audible, play_embedded_sound, play_sound_file, resolve_packaged_sound, stop_loop_and_wait,
};
use crate::audio::{set_loop_speed, start_loop, stop_loop};
use crate::launcher_settings::{data_dir, LauncherSettings};
use crate::legacy_theme::LegacyUiTheme;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static LAST_HOVER_MS: AtomicU64 = AtomicU64::new(0);
static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
static LAST_SLIDER_MS: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThrottleKind {
    Hover,
    Tick,
    Slider,
}

/// Independent throttle policies: hover, wheel sector ticks, and slider
/// ticks never suppress each other. The frontend additionally dedupes
/// sector crossings at 45 ms; this backend guard (40 ms) is the last line
/// against frame-rate spam, tuned independently of hover/slider windows.
fn throttle_policy(event: &str) -> Option<(ThrottleKind, u64)> {
    match event {
        "wheel_sector_tick" => Some((ThrottleKind::Tick, 40)),
        "slider_tick" => Some((ThrottleKind::Slider, 80)),
        "game_hover" | "ui_hover" | "button_hover" | "menu_item_hover" => {
            Some((ThrottleKind::Hover, 60))
        }
        _ => None,
    }
}

fn throttle_allows(kind: ThrottleKind, window_ms: u64, now_ms: u64) -> bool {
    let last = match kind {
        ThrottleKind::Hover => &LAST_HOVER_MS,
        ThrottleKind::Tick => &LAST_TICK_MS,
        ThrottleKind::Slider => &LAST_SLIDER_MS,
    };
    // BUG-102: atomic compare-exchange so concurrent hover/tick calls
    // cannot both pass the window check.
    loop {
        let prev = last.load(Ordering::Relaxed);
        if now_ms.saturating_sub(prev) < window_ms {
            return false;
        }
        if last
            .compare_exchange(prev, now_ms, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            return true;
        }
    }
}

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

/// Fades the named loop out on the audio worker's clock and resolves only
/// after the sink is gone, so follow-up sounds can be sequenced after it.
#[tauri::command]
pub async fn audio_loop_fade_stop(loop_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || stop_loop_and_wait(&loop_id))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn audio_loop_speed(loop_id: String, speed: f32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || set_loop_speed(&loop_id, speed))
        .await
        .map_err(|err| err.to_string())?
}

fn play_sound_sync(event: String) -> Result<(), String> {
    let settings = LauncherSettings::load(&data_dir());
    let theme = LegacyUiTheme::load();
    if !audio_audible(&settings, theme.sounds) {
        return Ok(());
    }
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default();
    if let Some((kind, window_ms)) = throttle_policy(&event) {
        if !throttle_allows(kind, window_ms, now_ms) {
            return Ok(());
        }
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

#[cfg(test)]
mod tests {
    use super::{throttle_allows, throttle_policy, ThrottleKind};

    #[test]
    fn throttle_policies_are_independent_per_event_family() {
        assert_eq!(
            throttle_policy("wheel_sector_tick"),
            Some((ThrottleKind::Tick, 40))
        );
        assert_eq!(
            throttle_policy("slider_tick"),
            Some((ThrottleKind::Slider, 80))
        );
        assert_eq!(
            throttle_policy("game_hover"),
            Some((ThrottleKind::Hover, 60))
        );
        assert_eq!(throttle_policy("button_click"), None);

        // A hover play at t=1000 must not suppress a tick at t=1010 (and a
        // slider tick at t=1020), and each family throttles only itself.
        assert!(throttle_allows(ThrottleKind::Hover, 60, 1000));
        assert!(throttle_allows(ThrottleKind::Tick, 40, 1010));
        assert!(throttle_allows(ThrottleKind::Slider, 80, 1020));
        assert!(!throttle_allows(ThrottleKind::Hover, 60, 1030));
        assert!(!throttle_allows(ThrottleKind::Tick, 40, 1040));
        assert!(throttle_allows(ThrottleKind::Tick, 40, 1051));
        assert!(throttle_allows(ThrottleKind::Hover, 60, 1061));
        assert!(!throttle_allows(ThrottleKind::Slider, 80, 1090));
        assert!(throttle_allows(ThrottleKind::Slider, 80, 1101));
    }
}
