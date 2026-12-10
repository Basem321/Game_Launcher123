use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

#[path = "audio_worker.rs"]
mod audio_worker;
#[path = "audio_assets.rs"]
mod packaged_assets;
use audio_worker::{AudioMessage, MixState, FADE_MS};
use packaged_assets::embedded_sound;
pub use packaged_assets::{resolve_packaged_sound, SoundCategory};

type AudioSender = mpsc::Sender<AudioMessage>;

static AUDIO_QUEUE: OnceLock<Result<AudioSender, String>> = OnceLock::new();
static LOGGED_FAILURES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

/// The one effective-audio decision shared by every playback path (one-shot
/// commands, backend `play_event`, loops, tray shutdown): user settings,
/// mute, and the legacy theme sound switch must all agree before anything
/// sounds. Category/master volumes are applied on top of this gate.
#[derive(Debug, Clone)]
pub struct EffectiveAudio {
    pub audible: bool,
    pub settings: crate::launcher_settings::LauncherSettings,
}

pub fn audio_audible(
    settings: &crate::launcher_settings::LauncherSettings,
    theme_sounds: bool,
) -> bool {
    settings.sounds_audible() && theme_sounds
}

pub fn effective_audio() -> EffectiveAudio {
    let settings =
        crate::launcher_settings::LauncherSettings::load(&crate::launcher_settings::data_dir());
    let theme_sounds = crate::legacy_theme::LegacyUiTheme::load().sounds;
    let audible = audio_audible(&settings, theme_sounds);
    EffectiveAudio { audible, settings }
}

fn mix_from(effective: &EffectiveAudio) -> MixState {
    let s = &effective.settings;
    MixState {
        audible: effective.audible,
        master: s.sound_volume.clamp(0.0, 1.0) as f32,
        categories: [
            s.ui_volume.clamp(0.0, 1.0) as f32,
            s.wheel_volume.clamp(0.0, 1.0) as f32,
            s.game_volume.clamp(0.0, 1.0) as f32,
            s.notification_volume.clamp(0.0, 1.0) as f32,
        ],
    }
}

fn category_index(category: SoundCategory) -> usize {
    match category {
        SoundCategory::Ui => 0,
        SoundCategory::Wheel => 1,
        SoundCategory::Game => 2,
        SoundCategory::Notification => 3,
    }
}

/// Pushes the current effective mix into the worker so already-running
/// loops (and queued one-shots) follow mute/volume changes immediately.
/// Called after settings are persisted and before every loop start.
pub fn apply_settings_mix() {
    let effective = effective_audio();
    let _ = send(AudioMessage::UpdateMix {
        mix: mix_from(&effective),
    });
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

/// Plays a packaged event with the centralized effective-audio gate applied.
/// Used by backend-only triggers (tray exit, playtime-tracked game exit).
pub fn play_event(event: &str) -> Result<(), String> {
    let effective = effective_audio();
    if !effective.audible {
        return Ok(());
    }
    let Some((file, category)) = resolve_packaged_sound(event) else {
        return Ok(());
    };
    play_embedded_sound(file, effective.settings.category_volume(category))
}

/// Starts (or replaces) the single named loop instance with a packaged asset,
/// after refreshing the worker mix from current settings.
pub fn start_loop(id: &str, event: &str) -> Result<(), String> {
    let effective = effective_audio();
    let _ = send(AudioMessage::UpdateMix {
        mix: mix_from(&effective),
    });
    if !effective.audible {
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
        category: category_index(category),
    })
}

pub fn stop_loop(id: &str, fade: bool) -> Result<(), String> {
    send(AudioMessage::StopLoop {
        id: id.to_owned(),
        fade_ms: if fade { FADE_MS as u32 } else { 0 },
        done: None,
    })
}

/// Waits for the worker's fade-completion acknowledgement. Success is
/// reported ONLY on an explicit acknowledgement; a timeout or a disconnected
/// channel (worker gone) is an error, never silent success.
fn await_fade_ack(done_receiver: mpsc::Receiver<()>, timeout: Duration) -> Result<(), String> {
    match done_receiver.recv_timeout(timeout) {
        Ok(()) => Ok(()),
        Err(mpsc::RecvTimeoutError::Timeout) => Err(format!(
            "audio loop fade acknowledgement timed out after {} ms",
            timeout.as_millis()
        )),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(
            "audio loop fade acknowledgement channel disconnected before the worker confirmed completion"
                .to_owned(),
        ),
    }
}

/// Fades the named loop out over `FADE_MS` and blocks (on a blocking thread)
/// until the worker confirms the sink was dropped — so follow-up sounds
/// (e.g. `wheel_spin_stop`) are sequenced after the fade, never over it.
/// On timeout/disconnect it makes a best-effort immediate stop request and
/// returns the acknowledgement error instead of claiming success. A loop
/// that does not exist is acknowledged immediately by the worker.
pub fn stop_loop_and_wait(id: &str) -> Result<(), String> {
    let (done_sender, done_receiver) = mpsc::sync_channel(1);
    send(AudioMessage::StopLoop {
        id: id.to_owned(),
        fade_ms: FADE_MS as u32,
        done: Some(done_sender),
    })?;
    match await_fade_ack(done_receiver, Duration::from_millis(1500)) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = send(AudioMessage::StopLoop {
                id: id.to_owned(),
                fade_ms: 0,
                done: None,
            });
            Err(error)
        }
    }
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
        let initial_mix = mix_from(&effective_audio());
        audio_worker::spawn_worker(receiver, ready_sender, initial_mix);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher_settings::LauncherSettings;

    #[test]
    fn gate_matrix_blocks_every_path_consistently() {
        let settings = LauncherSettings::default();
        assert!(audio_audible(&settings, true));
        assert!(
            !audio_audible(&settings, false),
            "theme switch blocks all paths"
        );
        let muted = LauncherSettings {
            muted: true,
            ..Default::default()
        };
        assert!(!audio_audible(&muted, true), "mute blocks all paths");
        let disabled = LauncherSettings {
            sounds_enabled: false,
            ..Default::default()
        };
        assert!(
            !audio_audible(&disabled, true),
            "SoundsEnabled=false blocks all paths"
        );
    }

    #[test]
    fn fade_acknowledgement_outcomes_are_explicit() {
        // Successful acknowledgement (incl. the missing-loop case, which the
        // worker acknowledges immediately) returns Ok.
        let (tx, rx) = mpsc::sync_channel(1);
        tx.send(()).unwrap();
        assert!(await_fade_ack(rx, Duration::from_millis(50)).is_ok());

        // Timeout is an error, never silent success.
        let (_tx, rx) = mpsc::sync_channel::<()>(1);
        let err = await_fade_ack(rx, Duration::from_millis(10)).unwrap_err();
        assert!(err.contains("timed out"), "unexpected error: {err}");

        // Disconnected channel (worker gone) is an error too.
        let (tx, rx) = mpsc::sync_channel::<()>(1);
        drop(tx);
        let err = await_fade_ack(rx, Duration::from_millis(50)).unwrap_err();
        assert!(err.contains("disconnected"), "unexpected error: {err}");
    }

    #[test]
    fn zero_volumes_are_silent_without_affecting_other_categories() {
        let silent_master = LauncherSettings {
            sound_volume: 0.0,
            ..Default::default()
        };
        for category in [
            SoundCategory::Ui,
            SoundCategory::Wheel,
            SoundCategory::Game,
            SoundCategory::Notification,
        ] {
            assert_eq!(silent_master.category_volume(category), 0.0);
        }
        let wheel_muted = LauncherSettings {
            wheel_volume: 0.0,
            ..Default::default()
        };
        assert_eq!(wheel_muted.category_volume(SoundCategory::Wheel), 0.0);
        assert!(wheel_muted.category_volume(SoundCategory::Ui) > 0.0);
    }
}
