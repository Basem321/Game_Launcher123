use rodio::{Decoder, OutputStream, Sink};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::{BufReader, Cursor};
use std::path::Path;
use std::sync::{mpsc, OnceLock};
use std::time::Duration;

type AudioMessage = (Vec<u8>, f32);
type AudioSender = mpsc::Sender<AudioMessage>;

static AUDIO_QUEUE: OnceLock<Result<AudioSender, String>> = OnceLock::new();

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundEventEntry {
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default = "default_one", alias = "volumeScale")]
    pub volume_scale: f32,
    #[serde(default = "default_one")]
    pub probability: f32,
    #[serde(default)]
    pub cooldown_ms: u64,
    #[serde(default)]
    pub alternate: bool,
    #[serde(default, alias = "easterEgg")]
    pub easter_egg: bool,
}

fn default_one() -> f32 {
    1.0
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SoundMap {
    #[serde(default)]
    pub events: HashMap<String, SoundEventEntry>,
    #[serde(skip)]
    last_played_ms: HashMap<String, u64>,
    #[serde(skip)]
    alternate_index: HashMap<String, usize>,
}

impl SoundMap {
    pub fn bundled() -> Self {
        serde_json::from_str(include_str!("../ui/mascot/sounds.json")).unwrap_or_default()
    }

    pub fn resolve_entry(&self, event: &str, easter_egg_enabled: bool) -> Option<&SoundEventEntry> {
        let entry = self
            .events
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(event))
            .map(|(_, entry)| entry)?;
        if entry.easter_egg && !easter_egg_enabled {
            return None;
        }
        Some(entry)
    }

    pub fn choose_file(
        &mut self,
        event: &str,
        easter_egg_enabled: bool,
        roll: f32,
        now_ms: u64,
    ) -> Option<(String, f32)> {
        let entry = self.resolve_entry(event, easter_egg_enabled)?.clone();
        if entry.files.is_empty() && entry.file.is_empty() || roll > entry.probability {
            return None;
        }
        if entry.cooldown_ms > 0
            && self
                .last_played_ms
                .get(event)
                .is_some_and(|last| now_ms.saturating_sub(*last) < entry.cooldown_ms)
        {
            return None;
        }

        let file = if !entry.file.is_empty() {
            entry.file
        } else if entry.alternate {
            let index = self.alternate_index.entry(event.to_owned()).or_default();
            let selected = entry.files[*index % entry.files.len()].clone();
            *index = (*index + 1) % entry.files.len();
            selected
        } else {
            let index = ((roll.clamp(0.0, 0.999_999) * entry.files.len() as f32) as usize)
                .min(entry.files.len() - 1);
            entry.files[index].clone()
        };
        self.last_played_ms.insert(event.to_owned(), now_ms);
        Some((file, entry.volume_scale.clamp(0.0, 1.0)))
    }
}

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
        "click.wav" | "robot_click.wav" => {
            if file_name == "click.wav" {
                include_bytes!("../ui/sounds/click.wav")
            } else {
                include_bytes!("../ui/sounds/robot_click.wav")
            }
        }
        "hover.wav" => include_bytes!("../ui/sounds/hover.wav"),
        "hover_1_soft_tick.wav" => include_bytes!("../ui/sounds/hover_1_soft_tick.wav"),
        "hover_2_glass_chime.wav" => include_bytes!("../ui/sounds/hover_2_glass_chime.wav"),
        "hover_3_star_whoosh.wav" => include_bytes!("../ui/sounds/hover_3_star_whoosh.wav"),
        "hover_4_deep_pulse.wav" => include_bytes!("../ui/sounds/hover_4_deep_pulse.wav"),
        "robot_angry_babble.wav" => include_bytes!("../ui/sounds/robot_angry_babble.wav"),
        "robot_appear.wav" => include_bytes!("../ui/sounds/robot_appear.wav"),
        "robot_bye_cute.wav" => include_bytes!("../ui/sounds/robot_bye_cute.wav"),
        "robot_celebrate.wav" => include_bytes!("../ui/sounds/robot_celebrate.wav"),
        "robot_exit.wav" => include_bytes!("../ui/sounds/robot_exit.wav"),
        "robot_servo.wav" => include_bytes!("../ui/sounds/robot_servo.wav"),
        "robot_step_1.wav" => include_bytes!("../ui/sounds/robot_step_1.wav"),
        "robot_step_2.wav" => include_bytes!("../ui/sounds/robot_step_2.wav"),
        "robot_voice_angry.wav" => include_bytes!("../ui/sounds/robot_voice_angry.wav"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easter_egg_voice_is_blocked_when_disabled() {
        let mut map = SoundMap::default();
        map.events.insert(
            "taunt".into(),
            SoundEventEntry {
                file: "robot_voice_angry.wav".into(),
                files: Vec::new(),
                volume_scale: 0.8,
                probability: 1.0,
                cooldown_ms: 0,
                alternate: false,
                easter_egg: true,
            },
        );
        assert!(map.choose_file("taunt", false, 0.0, 100).is_none());
        assert_eq!(
            map.choose_file("taunt", true, 0.0, 100),
            Some(("robot_voice_angry.wav".to_owned(), 0.8))
        );
    }
}
