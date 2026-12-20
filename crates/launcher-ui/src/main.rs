#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent_bridge;
mod artwork_commands;
mod artwork_dims;
mod artwork_hero;
mod artwork_ladder;
mod artwork_local;
mod artwork_queue;
mod audio;
mod auto_update;
mod auto_update_verify;
mod command_manifest;
mod features;
mod first_seen;
mod guard_commands;
mod guard_probe;
mod icon_commands;
mod json_store;
mod launch_helpers;
mod launch_target;
mod launcher_settings;
mod legacy_theme;
mod library_commands;
mod lower_ping_commands;
mod lower_ping_consent;
mod lower_ping_remote_commands;
mod lower_ping_remote_runtime;
mod lower_ping_remote_store;
mod lower_ping_results;
mod lower_ping_steering;
mod lower_ping_steering_watch;
mod media_commands;
#[path = "media_dpapi.rs"]
mod media_dpapi;
mod media_health;
mod network_path_commands;
mod network_path_routes;
mod network_path_store;
mod p8_features;
mod playtime;
mod self_test;
mod settings_commands;
mod settings_fields;
mod settings_tx;
mod shell_cli;
mod sound_commands;
mod tray_hotkey;
mod tray_icon;
mod ui_commands;
mod voice_commands;

#[cfg(test)]
#[path = "command_manifest_tests.rs"]
mod command_manifest_tests;

use agent_bridge::SingleInstanceGuard;
use features::FeaturesConfig;

/// BUG-098: visible explanation when single-instance refusal stops a
/// duplicate launch (previously the process vanished with no trace).
fn show_already_running_message() {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
    let text: Vec<u16> = "Radial Launcher is already running."
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = MessageBoxW(
            None,
            windows::core::PCWSTR(text.as_ptr()),
            w!("Radial Launcher"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = shell_cli::handle_early_flags(&args) {
        std::process::exit(code);
    }
    let mut startup_target = None;
    let mut index = 0;
    while index < args.len() {
        if args[index].eq_ignore_ascii_case("--open") {
            if let Some(value) = args.get(index + 1) {
                startup_target = Some(value.clone());
                index += 1;
            }
        } else if startup_target.is_none() && !args[index].starts_with('-') {
            startup_target = Some(args[index].clone());
        }
        index += 1;
    }
    if let Some(target) = startup_target {
        std::env::set_var("RADIAL_LAUNCHER_STARTUP_TARGET", target);
    }

    let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
    let _single_instance = if features.tray_single_instance {
        let guard = SingleInstanceGuard::try_acquire();
        if guard.is_none() {
            // BUG-098: never exit silently on a duplicate launch.
            show_already_running_message();
            return;
        }
        guard
    } else {
        None
    };

    let features_for_setup = features.clone();
    tauri::Builder::default()
        // Artwork files are served by Tauri's asset protocol, whose
        // shipped scope in tauri.conf.json permits ONLY the real
        // roaming profile (`$DATA/RadialLauncher/{artwork,Cache}`)
        // and `$DOCUMENT/Game Groups/Art`. Nothing is broadened at
        // runtime; `get_card_artwork` returns absolute paths inside
        // that scope and the frontend converts them with
        // `convertFileSrc`.
        .setup(move |app| {
            tray_hotkey::init(app.handle(), &features_for_setup);
            Ok(())
        })
        .on_window_event(|_window, event| {
            // Stop the bounded discovery workers from accepting new
            // work and signal in-flight runs to cancel. Workers in
            // uninterruptible OS calls are not joined (they cannot
            // be safely killed); they exit once their call returns.
            if matches!(event, tauri::WindowEvent::Destroyed) {
                radial_discovery::worker_manager::shutdown_discovery_workers();
            }
        })
        .invoke_handler(tauri::generate_handler![
            settings_commands::get_features,
            settings_commands::set_features,
            settings_commands::get_launcher_settings,
            settings_commands::set_launcher_settings,
            lower_ping_commands::set_lower_ping_enabled,
            lower_ping_remote_commands::lower_ping_remote_status,
            lower_ping_remote_commands::lower_ping_remote_import_link,
            lower_ping_remote_commands::lower_ping_remote_confirm_peer,
            lower_ping_remote_commands::lower_ping_remote_remove_peer,
            lower_ping_remote_commands::lower_ping_remote_identity,
            lower_ping_remote_commands::lower_ping_remote_test_connection,
            lower_ping_remote_commands::lower_ping_remote_measure,
            lower_ping_remote_commands::lower_ping_anti_cheat_status,
            lower_ping_remote_commands::lower_ping_set_game_consent,
            lower_ping_steering::lower_ping_steering_status,
            lower_ping_steering::lower_ping_steering_start,
            lower_ping_steering::lower_ping_steering_stop,
            auto_update::auto_update_status,
            auto_update::auto_update_check_now,
            auto_update::auto_update_stage_update,
            auto_update::auto_update_rollback,
            settings_commands::get_ui_theme,
            settings_commands::get_accent_for_game,
            settings_commands::search_games,
            settings_commands::get_theme_override,
            settings_commands::export_settings,
            settings_commands::import_settings,
            settings_commands::poll_gamepad,
            library_commands::discover_games,
            library_commands::get_cached_games,
            library_commands::load_startup_wheel,
            library_commands::load_sub_wheel,
            library_commands::launch_game,
            library_commands::get_pinned_ids,
            library_commands::toggle_pin,
            library_commands::hide_game,
            library_commands::open_game_location,
            library_commands::get_play_history,
            first_seen::get_first_seen,
            first_seen::record_first_seen,
            library_commands::get_imported_playtime,
            library_commands::get_local_game_art,
            artwork_commands::get_card_artwork,
            artwork_hero::get_hero_artwork,
            artwork_local::get_local_source_art,
            icon_commands::get_game_icon,
            media_commands::get_cached_media,
            media_commands::get_media_credential_status,
            media_commands::test_media_connections,
            media_commands::set_media_credentials,
            media_commands::search_steam_matches,
            media_commands::search_media_matches,
            media_commands::resolve_game_media,
            media_commands::rescan_game_media,
            media_commands::save_game_override,
            sound_commands::play_sound,
            sound_commands::audio_loop_start,
            sound_commands::audio_loop_stop,
            sound_commands::audio_loop_fade_stop,
            sound_commands::audio_loop_speed,
            ui_commands::window_control,
            ui_commands::spin_wheel,
            guard_commands::guard_status,
            guard_commands::guard_dry_run,
            guard_commands::guard_metrics,
            guard_commands::guard_stop,
            guard_commands::guard_start,
            guard_commands::guard_restore_offender,
            guard_commands::guard_protect_app,
            guard_commands::get_guard_profile,
            guard_commands::set_guard_profile,
            voice_commands::start_voice_recognition,
            voice_commands::stop_voice_recognition,
            network_path_commands::network_path_status,
            network_path_commands::network_path_capabilities,
            network_path_commands::network_path_validate_profile,
            network_path_commands::network_path_save_profile,
            network_path_commands::network_path_set_secret,
            network_path_commands::network_path_list_adapters,
            network_path_commands::network_path_test_peer,
            network_path_commands::routes::network_path_route_preview,
            network_path_commands::routes::network_path_route_apply,
            network_path_commands::routes::network_path_route_restore,
            network_path_commands::simulation::network_path_simulator_start,
            network_path_commands::simulation::network_path_simulator_stop,
            network_path_commands::simulation::network_path_diagnostics
        ])
        .run(tauri::generate_context!())
        .expect("error while running Radial Launcher Tauri UI");
}
