use rodio::{Decoder, OutputStream, Sink, Source};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufReader, Cursor};
use std::path::Path;
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

/// Volume category of a packaged sound; settings carry one multiplier per
/// category on top of the master volume (see `LauncherSettings`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundCategory {
    Ui,
    Wheel,
    Game,
    Notification,
}

enum AudioMessage {
    Play { data: Vec<u8>, volume: f32 },
    StartLoop { id: String, data: Vec<u8>, volume: f32 },
    StopLoop { id: String, fade: bool },
    SetLoopSpeed { id: String, speed: f32 },
}

type AudioSender = mpsc::Sender<AudioMessage>;

static AUDIO_QUEUE: OnceLock<Result<AudioSender, String>> = OnceLock::new();
static LOGGED_FAILURES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

/// Maps application sound events to bundled Sound Pack V2 assets
/// (`ui/sounds/v2/<Category>/`). Loop assets resolve here too; loop playback
/// itself goes through `start_loop`/`stop_loop`, never one-shot queues.
pub fn resolve_packaged_sound(event: &str) -> Option<(&'static str, SoundCategory)> {
    use SoundCategory::{Game, Notification, Ui, Wheel};
    Some(match event {
        // Wheel
        "wheel_spin_start" => ("Wheel/wheel_spin_start.wav", Wheel),
        "wheel_spin_loop" => ("Wheel/wheel_spin_loop.wav", Wheel),
        "wheel_sector_tick" => ("Wheel/wheel_sector_tick.wav", Wheel),
        "wheel_spin_stop" => ("Wheel/wheel_spin_stop.wav", Wheel),
        "wheel_fast_spin" => ("Wheel/wheel_fast_spin.wav", Wheel),
        "wheel_selection_snap" => ("Wheel/wheel_selection_snap.wav", Wheel),
        // Hover
        "game_hover" => ("Hover/game_hover.wav", Ui),
        "ui_hover" => ("Hover/ui_hover.wav", Ui),
        "button_hover" => ("Hover/button_hover.wav", Ui),
        "menu_item_hover" => ("Hover/menu_item_hover.wav", Ui),
        // Game
        "game_select" => ("Game/game_select.wav", Game),
        "game_launch" => ("Game/game_launch.wav", Game),
        "game_launch_success" => ("Game/game_launch_success.wav", Game),
        "game_launch_failed" => ("Game/game_launch_failed.wav", Game),
        "game_exit" => ("Game/game_exit.wav", Game),
        // Navigation
        "navigation_open" => ("Navigation/navigation_open.wav", Ui),
        "navigation_close" => ("Navigation/navigation_close.wav", Ui),
        "navigation_switch" => ("Navigation/navigation_switch.wav", Ui),
        "panel_expand" => ("Navigation/panel_expand.wav", Ui),
        "panel_collapse" => ("Navigation/panel_collapse.wav", Ui),
        "popup_open" => ("Navigation/popup_open.wav", Ui),
        "popup_close" => ("Navigation/popup_close.wav", Ui),
        // UI
        "button_click" => ("UI/button_click.wav", Ui),
        "button_confirm" => ("UI/button_confirm.wav", Ui),
        "button_disabled" => ("UI/button_disabled.wav", Ui),
        "toggle_on" => ("UI/toggle_on.wav", Ui),
        "toggle_off" => ("UI/toggle_off.wav", Ui),
        "slider_tick" => ("UI/slider_tick.wav", Ui),
        "settings_saved" => ("UI/settings_saved.wav", Ui),
        // Game Guard
        "guard_activate" => ("GameGuard/guard_activate.wav", Notification),
        "guard_deactivate" => ("GameGuard/guard_deactivate.wav", Notification),
        "guard_success" => ("GameGuard/guard_success.wav", Notification),
        "guard_warning" => ("GameGuard/guard_warning.wav", Notification),
        "guard_error" => ("GameGuard/guard_error.wav", Notification),
        "guard_scan" => ("GameGuard/guard_scan.wav", Notification),
        // Notifications
        "notification_info" => ("Notifications/notification_info.wav", Notification),
        "notification_success" => ("Notifications/notification_success.wav", Notification),
        "notification_warning" => ("Notifications/notification_warning.wav", Notification),
        "notification_error" => ("Notifications/notification_error.wav", Notification),
        "notification_update" => ("Notifications/notification_update.wav", Notification),
        "loading_start" => ("Notifications/loading_start.wav", Notification),
        "loading_complete" => ("Notifications/loading_complete.wav", Notification),
        // System
        "application_startup" => ("System/application_startup.wav", Notification),
        "application_shutdown" => ("System/application_shutdown.wav", Notification),
        "library_refresh" => ("System/library_refresh.wav", Notification),
        "library_discovered" => ("System/library_discovered.wav", Notification),
        _ => return None,
    })
}

pub fn play_embedded_sound(file_name: &str, volume: f32) -> Result<(), String> {
    let bytes = embedded_sound(file_name)
        .ok_or_else(|| {
            log_failure_once(&format!("missing packaged sound asset: {file_name}"));
            format!("sound asset is not bundled: {file_name}")
        })?
        .to_vec();
    queue_sound(bytes, volume)
}

pub fn play_sound_file(path: &Path, volume: f32) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    queue_sound(bytes, volume)
}

/// Plays a packaged event with the current user settings applied. Used by the
/// `play_sound` command path and by backend-only triggers (tray exit,
/// playtime-tracked game exit) that have no JS call site.
pub fn play_event(event: &str) -> Result<(), String> {
    let settings = crate::launcher_settings::LauncherSettings::load(
        &crate::launcher_settings::data_dir(),
    );
    if !settings.sounds_audible() {
        return Ok(());
    }
    let Some((file, category)) = resolve_packaged_sound(event) else {
        return Ok(());
    };
    play_embedded_sound(file, settings.category_volume(category))
}

/// Starts (or replaces) the single named loop instance with a packaged asset.
pub fn start_loop(id: &str, event: &str) -> Result<(), String> {
    let settings = crate::launcher_settings::LauncherSettings::load(
        &crate::launcher_settings::data_dir(),
    );
    if !settings.sounds_audible() {
        return Ok(());
    }
    let Some((file, category)) = resolve_packaged_sound(event) else {
        return Ok(());
    };
    let data = embedded_sound(file)
        .ok_or_else(|| format!("loop asset is not bundled: {file}"))?
        .to_vec();
    send(AudioMessage::StartLoop {
        id: id.to_owned(),
        data,
        volume: settings.category_volume(category),
    })
}

pub fn stop_loop(id: &str, fade: bool) -> Result<(), String> {
    send(AudioMessage::StopLoop {
        id: id.to_owned(),
        fade,
    })
}

pub fn set_loop_speed(id: &str, speed: f32) -> Result<(), String> {
    send(AudioMessage::SetLoopSpeed {
        id: id.to_owned(),
        speed: speed.clamp(0.25, 2.5),
    })
}

fn queue_sound(bytes: Vec<u8>, volume: f32) -> Result<(), String> {
    send(AudioMessage::Play {
        data: bytes,
        volume: volume.clamp(0.0, 1.0),
    })
}

fn send(message: AudioMessage) -> Result<(), String> {
    let queue = audio_sender()?;
    queue
        .send(message)
        .map_err(|error| format!("audio output is unavailable: {error}"))
}

fn audio_sender() -> Result<AudioSender, String> {
    let queue = AUDIO_QUEUE.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<AudioMessage>();
        let (ready_sender, ready_receiver) = mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("radial-audio".to_owned())
            .spawn(move || {
                let Ok((_stream, handle)) = OutputStream::try_default() else {
                    let _ = ready_sender.send(false);
                    return;
                };
                let _ = ready_sender.send(true);
                let mut active_sinks: Vec<Sink> = Vec::new();
                let mut loops: HashMap<String, Sink> = HashMap::new();
                let mut loop_volumes: HashMap<String, f32> = HashMap::new();
                let mut fading: Vec<String> = Vec::new();
                loop {
                    match receiver.recv_timeout(Duration::from_millis(20)) {
                        Ok(AudioMessage::Play { data, volume }) => {
                            if let Ok(sink) = Sink::try_new(&handle) {
                                if let Ok(source) = Decoder::new(BufReader::new(Cursor::new(data))) {
                                    sink.set_volume(volume);
                                    sink.append(source);
                                    active_sinks.push(sink);
                                }
                            }
                        }
                        Ok(AudioMessage::StartLoop { id, data, volume }) => {
                            // Exactly one instance per loop id: replace first.
                            loops.remove(&id);
                            loop_volumes.remove(&id);
                            fading.retain(|fading_id| fading_id != &id);
                            if let Ok(sink) = Sink::try_new(&handle) {
                                if let Ok(source) = Decoder::new(BufReader::new(Cursor::new(data))) {
                                    sink.set_volume(volume);
                                    sink.append(source.repeat_infinite());
                                    loops.insert(id.clone(), sink);
                                    loop_volumes.insert(id, volume);
                                }
                            }
                        }
                        Ok(AudioMessage::StopLoop { id, fade }) => {
                            if fade {
                                if !fading.contains(&id) {
                                    fading.push(id);
                                }
                            } else {
                                loops.remove(&id);
                                loop_volumes.remove(&id);
                                fading.retain(|fading_id| fading_id != &id);
                            }
                        }
                        Ok(AudioMessage::SetLoopSpeed { id, speed }) => {
                            if let Some(sink) = loops.get(&id) {
                                sink.set_speed(speed);
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                    // Fade-outs decay the tracked volume each tick (~180ms to
                    // silence), then the sink is dropped — loop ids can never
                    // leak past the interaction that started them.
                    let mut finished: Vec<String> = Vec::new();
                    for id in &fading {
                        if let Some(sink) = loops.get(id) {
                            match loop_volumes.get_mut(id) {
                                Some(volume) => {
                                    *volume *= 0.82;
                                    if *volume < 0.02 {
                                        finished.push(id.clone());
                                    } else {
                                        sink.set_volume(*volume);
                                    }
                                }
                                None => finished.push(id.clone()),
                            }
                        } else {
                            finished.push(id.clone());
                        }
                    }
                    for id in finished {
                        loops.remove(&id);
                        loop_volumes.remove(&id);
                        fading.retain(|fading_id| fading_id != &id);
                    }
                    active_sinks.retain(|sink| !sink.empty());
                }
            });
        if let Err(error) = worker {
            return Err(format!("audio worker could not start: {error}"));
        }
        match ready_receiver.recv() {
            Ok(true) => Ok(sender),
            Ok(false) => Err("audio output device is unavailable".to_owned()),
            Err(error) => Err(format!("audio worker failed to initialize: {error}")),
        }
    });
    queue.as_ref().map_err(Clone::clone).cloned()
}

fn log_failure_once(message: &str) {
    let logged = LOGGED_FAILURES.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut set) = logged.lock() {
        if set.insert(message.to_owned()) {
            eprintln!("radial-audio: {message}");
        }
    }
}

fn embedded_sound(file_name: &str) -> Option<&'static [u8]> {
    Some(match file_name {
        "Wheel/wheel_spin_start.wav" => include_bytes!("../ui/sounds/v2/Wheel/wheel_spin_start.wav"),
        "Wheel/wheel_spin_loop.wav" => include_bytes!("../ui/sounds/v2/Wheel/wheel_spin_loop.wav"),
        "Wheel/wheel_sector_tick.wav" => include_bytes!("../ui/sounds/v2/Wheel/wheel_sector_tick.wav"),
        "Wheel/wheel_spin_stop.wav" => include_bytes!("../ui/sounds/v2/Wheel/wheel_spin_stop.wav"),
        "Wheel/wheel_fast_spin.wav" => include_bytes!("../ui/sounds/v2/Wheel/wheel_fast_spin.wav"),
        "Wheel/wheel_selection_snap.wav" => {
            include_bytes!("../ui/sounds/v2/Wheel/wheel_selection_snap.wav")
        }
        "Hover/game_hover.wav" => include_bytes!("../ui/sounds/v2/Hover/game_hover.wav"),
        "Hover/ui_hover.wav" => include_bytes!("../ui/sounds/v2/Hover/ui_hover.wav"),
        "Hover/button_hover.wav" => include_bytes!("../ui/sounds/v2/Hover/button_hover.wav"),
        "Hover/menu_item_hover.wav" => include_bytes!("../ui/sounds/v2/Hover/menu_item_hover.wav"),
        "Game/game_select.wav" => include_bytes!("../ui/sounds/v2/Game/game_select.wav"),
        "Game/game_launch.wav" => include_bytes!("../ui/sounds/v2/Game/game_launch.wav"),
        "Game/game_launch_success.wav" => include_bytes!("../ui/sounds/v2/Game/game_launch_success.wav"),
        "Game/game_launch_failed.wav" => include_bytes!("../ui/sounds/v2/Game/game_launch_failed.wav"),
        "Game/game_exit.wav" => include_bytes!("../ui/sounds/v2/Game/game_exit.wav"),
        "Navigation/navigation_open.wav" => {
            include_bytes!("../ui/sounds/v2/Navigation/navigation_open.wav")
        }
        "Navigation/navigation_close.wav" => {
            include_bytes!("../ui/sounds/v2/Navigation/navigation_close.wav")
        }
        "Navigation/navigation_switch.wav" => {
            include_bytes!("../ui/sounds/v2/Navigation/navigation_switch.wav")
        }
        "Navigation/panel_expand.wav" => include_bytes!("../ui/sounds/v2/Navigation/panel_expand.wav"),
        "Navigation/panel_collapse.wav" => {
            include_bytes!("../ui/sounds/v2/Navigation/panel_collapse.wav")
        }
        "Navigation/popup_open.wav" => include_bytes!("../ui/sounds/v2/Navigation/popup_open.wav"),
        "Navigation/popup_close.wav" => include_bytes!("../ui/sounds/v2/Navigation/popup_close.wav"),
        "UI/button_click.wav" => include_bytes!("../ui/sounds/v2/UI/button_click.wav"),
        "UI/button_confirm.wav" => include_bytes!("../ui/sounds/v2/UI/button_confirm.wav"),
        "UI/button_disabled.wav" => include_bytes!("../ui/sounds/v2/UI/button_disabled.wav"),
        "UI/toggle_on.wav" => include_bytes!("../ui/sounds/v2/UI/toggle_on.wav"),
        "UI/toggle_off.wav" => include_bytes!("../ui/sounds/v2/UI/toggle_off.wav"),
        "UI/slider_tick.wav" => include_bytes!("../ui/sounds/v2/UI/slider_tick.wav"),
        "UI/settings_saved.wav" => include_bytes!("../ui/sounds/v2/UI/settings_saved.wav"),
        "GameGuard/guard_activate.wav" => include_bytes!("../ui/sounds/v2/GameGuard/guard_activate.wav"),
        "GameGuard/guard_deactivate.wav" => {
            include_bytes!("../ui/sounds/v2/GameGuard/guard_deactivate.wav")
        }
        "GameGuard/guard_success.wav" => include_bytes!("../ui/sounds/v2/GameGuard/guard_success.wav"),
        "GameGuard/guard_warning.wav" => include_bytes!("../ui/sounds/v2/GameGuard/guard_warning.wav"),
        "GameGuard/guard_error.wav" => include_bytes!("../ui/sounds/v2/GameGuard/guard_error.wav"),
        "GameGuard/guard_scan.wav" => include_bytes!("../ui/sounds/v2/GameGuard/guard_scan.wav"),
        "Notifications/notification_info.wav" => {
            include_bytes!("../ui/sounds/v2/Notifications/notification_info.wav")
        }
        "Notifications/notification_success.wav" => {
            include_bytes!("../ui/sounds/v2/Notifications/notification_success.wav")
        }
        "Notifications/notification_warning.wav" => {
            include_bytes!("../ui/sounds/v2/Notifications/notification_warning.wav")
        }
        "Notifications/notification_error.wav" => {
            include_bytes!("../ui/sounds/v2/Notifications/notification_error.wav")
        }
        "Notifications/notification_update.wav" => {
            include_bytes!("../ui/sounds/v2/Notifications/notification_update.wav")
        }
        "Notifications/loading_start.wav" => {
            include_bytes!("../ui/sounds/v2/Notifications/loading_start.wav")
        }
        "Notifications/loading_complete.wav" => {
            include_bytes!("../ui/sounds/v2/Notifications/loading_complete.wav")
        }
        "System/application_startup.wav" => {
            include_bytes!("../ui/sounds/v2/System/application_startup.wav")
        }
        "System/application_shutdown.wav" => {
            include_bytes!("../ui/sounds/v2/System/application_shutdown.wav")
        }
        "System/library_refresh.wav" => include_bytes!("../ui/sounds/v2/System/library_refresh.wav"),
        "System/library_discovered.wav" => {
            include_bytes!("../ui/sounds/v2/System/library_discovered.wav")
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_EVENTS: &[&str] = &[
        "wheel_spin_start", "wheel_spin_loop", "wheel_sector_tick", "wheel_spin_stop",
        "wheel_fast_spin", "wheel_selection_snap", "game_hover", "ui_hover", "button_hover",
        "menu_item_hover", "game_select", "game_launch", "game_launch_success",
        "game_launch_failed", "game_exit", "navigation_open", "navigation_close",
        "navigation_switch", "panel_expand", "panel_collapse", "popup_open", "popup_close",
        "button_click", "button_confirm", "button_disabled", "toggle_on", "toggle_off",
        "slider_tick", "settings_saved", "guard_activate", "guard_deactivate", "guard_success",
        "guard_warning", "guard_error", "guard_scan", "notification_info",
        "notification_success", "notification_warning", "notification_error",
        "notification_update", "loading_start", "loading_complete", "application_startup",
        "application_shutdown", "library_refresh", "library_discovered",
    ];

    #[test]
    fn every_packaged_event_resolves_to_a_bundled_wav() {
        assert_eq!(ALL_EVENTS.len(), 46);
        for event in ALL_EVENTS {
            let (file, _) = resolve_packaged_sound(event).expect("known packaged event");
            let bytes = embedded_sound(file).unwrap_or_else(|| panic!("missing asset for {event}"));
            assert!(bytes.starts_with(b"RIFF"), "asset for {event} is not a WAV");
            assert!(bytes.len() > 1024, "asset for {event} looks truncated");
        }
        assert!(resolve_packaged_sound("unknown_event").is_none());
        assert!(embedded_sound("hover.wav").is_none(), "legacy assets must not resolve");
    }

    #[test]
    fn categories_match_the_pack_layout() {
        assert_eq!(resolve_packaged_sound("wheel_sector_tick").unwrap().1, SoundCategory::Wheel);
        assert_eq!(resolve_packaged_sound("game_hover").unwrap().1, SoundCategory::Ui);
        assert_eq!(resolve_packaged_sound("game_launch").unwrap().1, SoundCategory::Game);
        assert_eq!(resolve_packaged_sound("guard_error").unwrap().1, SoundCategory::Notification);
        assert_eq!(resolve_packaged_sound("application_startup").unwrap().1, SoundCategory::Notification);
    }
}
