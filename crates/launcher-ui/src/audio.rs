use rodio::{Decoder, OutputStream, Sink, Source};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufReader, Cursor};
use std::path::Path;
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

#[path = "audio_assets.rs"]
mod packaged_assets;
use packaged_assets::embedded_sound;
pub use packaged_assets::{resolve_packaged_sound, SoundCategory};

enum AudioMessage {
    Play {
        data: Vec<u8>,
        volume: f32,
    },
    StartLoop {
        id: String,
        data: Vec<u8>,
        volume: f32,
    },
    StopLoop {
        id: String,
        fade: bool,
    },
    SetLoopSpeed {
        id: String,
        speed: f32,
    },
}

type AudioSender = mpsc::Sender<AudioMessage>;

static AUDIO_QUEUE: OnceLock<Result<AudioSender, String>> = OnceLock::new();
static LOGGED_FAILURES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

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
    let settings =
        crate::launcher_settings::LauncherSettings::load(&crate::launcher_settings::data_dir());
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
    let settings =
        crate::launcher_settings::LauncherSettings::load(&crate::launcher_settings::data_dir());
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
                                if let Ok(source) = Decoder::new(BufReader::new(Cursor::new(data)))
                                {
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
                                if let Ok(source) = Decoder::new(BufReader::new(Cursor::new(data)))
                                {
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
                    // silence), then the sink is dropped Ã¢â‚¬â€ loop ids can never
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
