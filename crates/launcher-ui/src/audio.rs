use rodio::{Decoder, OutputStream, Sink};
use std::fs;
use std::io::{BufReader, Cursor};
use std::path::Path;
use std::sync::{mpsc, OnceLock};
use std::time::Duration;

type AudioMessage = (Vec<u8>, f32);
type AudioSender = mpsc::Sender<AudioMessage>;

static AUDIO_QUEUE: OnceLock<Result<AudioSender, String>> = OnceLock::new();

/// Maps launcher UI events to bundled WAV files.
pub fn resolve_ui_sound_file(event: &str) -> Option<(&'static str, f32)> {
    match event {
        "hover" => Some(("hover.wav", 1.0)),
        "spin_tick" => Some(("hover.wav", 0.40)),
        "hover_1" => Some(("hover_1_soft_tick.wav", 1.0)),
        "hover_2" => Some(("hover_2_glass_chime.wav", 1.0)),
        "hover_3" => Some(("hover_3_star_whoosh.wav", 1.0)),
        "hover_4" => Some(("hover_4_deep_pulse.wav", 1.0)),
        "click" => Some(("click.wav", 1.35)),
        "launch" => Some(("click_launch.wav", 1.35)),
        "open" => Some(("hover_2_glass_chime.wav", 0.65)),
        "dice" => Some(("hover_3_star_whoosh.wav", 0.85)),
        "exit" => Some(("click.wav", 0.90)),
        _ => None,
    }
}

pub fn play_embedded_sound(file_name: &str, volume: f32) -> Result<(), String> {
    let bytes = embedded_sound(file_name)
        .ok_or_else(|| format!("sound asset is not bundled: {file_name}"))?
        .to_vec();
    queue_sound(bytes, volume)
}

pub fn play_sound_file(path: &Path, volume: f32) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    queue_sound(bytes, volume)
}

fn queue_sound(bytes: Vec<u8>, volume: f32) -> Result<(), String> {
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
                loop {
                    match receiver.recv_timeout(Duration::from_millis(20)) {
                        Ok((data, volume)) => {
                            let Ok(sink) = Sink::try_new(&handle) else {
                                active_sinks.retain(|sink| !sink.empty());
                                continue;
                            };
                            let Ok(source) = Decoder::new(BufReader::new(Cursor::new(data))) else {
                                active_sinks.retain(|sink| !sink.empty());
                                continue;
                            };
                            sink.set_volume(volume);
                            sink.append(source);
                            active_sinks.push(sink);
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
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
    let queue = queue.as_ref().map_err(Clone::clone)?;
    queue
        .send((bytes, volume.clamp(0.0, 1.0)))
        .map_err(|error| format!("audio output is unavailable: {error}"))
}

fn embedded_sound(file_name: &str) -> Option<&'static [u8]> {
    Some(match file_name {
        "click_launch.wav" => include_bytes!("../ui/sounds/click_launch.wav"),
        "click.wav" => include_bytes!("../ui/sounds/click.wav"),
        "hover.wav" => include_bytes!("../ui/sounds/hover.wav"),
        "hover_1_soft_tick.wav" => include_bytes!("../ui/sounds/hover_1_soft_tick.wav"),
        "hover_2_glass_chime.wav" => include_bytes!("../ui/sounds/hover_2_glass_chime.wav"),
        "hover_3_star_whoosh.wav" => include_bytes!("../ui/sounds/hover_3_star_whoosh.wav"),
        "hover_4_deep_pulse.wav" => include_bytes!("../ui/sounds/hover_4_deep_pulse.wav"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_events_resolve_only_to_bundled_ui_sounds() {
        for event in [
            "hover",
            "spin_tick",
            "hover_1",
            "hover_2",
            "hover_3",
            "hover_4",
            "click",
            "launch",
            "open",
            "dice",
            "exit",
        ] {
            let (file, _) = resolve_ui_sound_file(event).expect("known UI event");
            assert!(embedded_sound(file).is_some(), "missing asset for {event}");
        }
        assert!(resolve_ui_sound_file("unknown_event").is_none());
    }
}
