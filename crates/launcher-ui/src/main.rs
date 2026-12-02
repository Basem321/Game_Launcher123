#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent_bridge;
mod audio;
mod features;
mod mascot_stage;
mod p8_features;

use agent_bridge::{send_to_agent, PlayStatsStore, SingleInstanceGuard};
use audio::{play_wav_in_process, resolve_sound_asset, resolve_ui_sound_file, SoundMap};
use features::FeaturesConfig;
use mascot_stage::plan_immediate_spin;
use radial_core::models::DetectedGame;
use radial_discovery::discover_and_deduplicate;
use radial_ipc::{Request, Response};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use tauri::Manager;

#[tauri::command]
fn get_features() -> FeaturesConfig {
    FeaturesConfig::load_from(&FeaturesConfig::default_path())
}

#[tauri::command]
fn set_features(features: FeaturesConfig) -> Result<(), String> {
    features
        .save_to(&FeaturesConfig::default_path())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn discover_games() -> Vec<DetectedGame> {
    discover_and_deduplicate()
}

#[tauri::command]
fn get_cached_media() -> HashMap<String, serde_json::Value> {
    let dir = FeaturesConfig::default_path()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let cache_path = dir.join("Cache").join("cache.json");
    std::fs::read_to_string(cache_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<HashMap<String, serde_json::Value>>(&raw).ok())
        .unwrap_or_default()
}

#[tauri::command]
fn launch_game(
    launch_target: String,
    launch_args: String,
    exe_path: String,
    name: String,
) -> Result<(), String> {
    let target = if !launch_target.trim().is_empty() {
        launch_target.trim()
    } else {
        exe_path.trim()
    };
    if target.is_empty() {
        return Err("No launch target available for this game".to_string());
    }
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", "start", "", target]);
    if !launch_args.trim().is_empty() {
        cmd.args(launch_args.split_whitespace());
    }
    cmd.spawn().map_err(|e| format!("Failed to launch {name}: {e}"))?;
    let hint = if !exe_path.trim().is_empty() {
        PathBuf::from(exe_path.trim())
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    };
    if !hint.is_empty() {
        let _ = send_to_agent(Request::GameStarted {
            exe_hint: hint,
            profile: "balanced".to_string(),
        });
    }
    Ok(())
}

#[tauri::command]
fn window_control(window: tauri::WebviewWindow, action: String) {
    match action.as_str() {
        "minimize" => {
            let _ = window.minimize();
        }
        "close" => {
            let _ = window.close();
        }
        _ => {}
    }
}

#[tauri::command]
fn spin_wheel(slice_count: usize, target_slice: usize, mascot_ready: bool) -> serde_json::Value {
    let (plan, used_null) = plan_immediate_spin(slice_count, target_slice, mascot_ready);
    serde_json::json!({
        "targetSlice": plan.target_slice,
        "totalDurationSeconds": plan.total_duration_seconds,
        "usedNullMascotStage": used_null
    })
}

#[tauri::command]
fn play_sound(event: String, easter_egg_enabled: bool) -> Result<(), String> {
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    if let Some(ui_file) = resolve_ui_sound_file(&event) {
        let wav = resolve_sound_asset(&base, ui_file);
        if wav.exists() {
            let _ = play_wav_in_process(&wav, 0.75);
            return Ok(());
        }
    }
    let map = SoundMap::load_from(&base.join("assets").join("web").join("mascot").join("sounds.json"));
    if let Some(entry) = map.resolve_entry(&event, easter_egg_enabled) {
        if let Some(file) = entry.first_file() {
            let wav = resolve_sound_asset(&base, file);
            if wav.exists() {
                let _ = play_wav_in_process(&wav, entry.volume * 0.75);
            }
        }
    }
    Ok(())
}

#[tauri::command]
fn save_game_override(unique_id: String, title: String, steam_app_id: String) -> Result<(), String> {
    let dir = FeaturesConfig::default_path()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let path = dir.join("overrides.json");
    let mut map: HashMap<String, serde_json::Value> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    map.insert(
        unique_id,
        serde_json::json!({ "CustomTitle": title, "SteamAppId": steam_app_id }),
    );
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&map).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

#[tauri::command]
fn guard_status() -> Result<Response, String> {
    send_to_agent(Request::Status)
}

#[tauri::command]
fn guard_dry_run(profile: String) -> Result<Response, String> {
    send_to_agent(Request::DryRun { profile })
}

#[tauri::command]
fn guard_metrics() -> Result<Response, String> {
    send_to_agent(Request::GetMetrics)
}

#[tauri::command]
fn notify_game_started(exe_hint: String, profile: String) -> Result<Response, String> {
    send_to_agent(Request::GameStarted { exe_hint, profile })
}

#[tauri::command]
fn get_accent_for_game(candidate_hex: String) -> String {
    let f = get_features();
    p8_features::contrast_safe_accent(&candidate_hex, f.accent_per_game)
}

#[tauri::command]
fn search_games(query: String) -> Vec<DetectedGame> {
    let f = get_features();
    let all = discover_and_deduplicate();
    p8_features::filter_games_by_query(&all, &query, f.hotkey_search)
        .into_iter()
        .cloned()
        .collect()
}

#[tauri::command]
fn get_theme_override() -> Option<p8_features::ThemeOverride> {
    let f = get_features();
    let dir = FeaturesConfig::default_path().parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let path = dir.join("themes.json");
    p8_features::load_theme_override(&path, f.themes_json)
}

#[tauri::command]
fn export_settings(dest_path: String) -> Result<(), String> {
    let f = get_features();
    p8_features::export_settings_file(PathBuf::from(dest_path).as_path(), &f, f.settings_export_import)
}

#[tauri::command]
fn import_settings(src_path: String) -> Result<FeaturesConfig, String> {
    let f = get_features();
    p8_features::import_settings_file(PathBuf::from(src_path).as_path(), f.settings_export_import)
}

#[tauri::command]
fn poll_gamepad() -> Option<u16> {
    let f = get_features();
    p8_features::poll_xinput_buttons(f.xinput)
}

#[tauri::command]
fn record_play_session(unique_id: String, duration_minutes: f64, utc_now: String) -> Result<(), String> {
    let f = get_features();
    if !f.playtime_lastplayed {
        return Ok(());
    }
    let dir = FeaturesConfig::default_path().parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let path = PlayStatsStore::default_path(&dir);
    let mut store = PlayStatsStore::load(&path);
    store.record_session(&unique_id, duration_minutes, &utc_now);
    store.save(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_p8_ui_state(
    pinned_ids: Vec<String>,
    first_run_seen: bool,
    slice_image: Option<String>,
) -> serde_json::Value {
    let f = get_features();
    let all = discover_and_deduplicate();
    let ordered_ids: Vec<String> = p8_features::apply_pinned_first(&all, &pinned_ids, f.pin_collections)
        .into_iter()
        .map(|g| g.unique_id.clone())
        .collect();
    serde_json::json!({
        "orderedIds": ordered_ids,
        "sliceImage": p8_features::resolve_slice_image(slice_image.as_deref(), f.images_per_slice),
        "showWelcome": p8_features::should_show_welcome(first_run_seen, f.welcome_first_run),
        "chromeOpacity": p8_features::cinematic_chrome_opacity(f.cinematic_mode),
        "mascotExtras": p8_features::active_mascot_extras(&f)
    })
}

fn main() {
    let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
    let _single_instance = if features.tray_single_instance {
        let guard = SingleInstanceGuard::try_acquire();
        if guard.is_none() {
            return;
        }
        guard
    } else {
        None
    };

    tauri::Builder::default()
        .setup(|app| {
            if let Some(mascot) = app.get_webview_window("mascot") {
                let _ = mascot.set_ignore_cursor_events(true);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_features,
            set_features,
            discover_games,
            get_cached_media,
            launch_game,
            window_control,
            spin_wheel,
            play_sound,
            save_game_override,
            guard_status,
            guard_dry_run,
            guard_metrics,
            notify_game_started,
            get_accent_for_game,
            search_games,
            get_theme_override,
            export_settings,
            import_settings,
            poll_gamepad,
            record_play_session,
            get_p8_ui_state
        ])
        .run(tauri::generate_context!())
        .expect("error while running Radial Launcher Tauri UI");
}
