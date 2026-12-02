use rodio::{Decoder, OutputStream, Sink};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct SoundEventEntry {
    pub file: String,
    #[serde(default = "default_one")]
    pub volume: f32,
    #[serde(default)]
    pub easter_egg: bool,
}

fn default_one() -> f32 {
    1.0
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SoundMap {
    #[serde(default)]
    pub events: HashMap<String, SoundEventEntry>,
}

impl SoundMap {
    pub fn load_from(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .map(|val| {
                let mut events = HashMap::new();
                if let Some(obj) = val.get("events").and_then(|v| v.as_object()) {
                    for (k, v) in obj {
                        if let Ok(entry) = serde_json::from_value::<SoundEventEntry>(v.clone()) {
                            events.insert(k.clone(), entry);
                        }
                    }
                }
                Self { events }
            })
            .unwrap_or_default()
    }

    pub fn resolve_entry(&self, event: &str, easter_egg_enabled: bool) -> Option<&SoundEventEntry> {
        let entry = self.events.get(event)?;
        if entry.easter_egg && !easter_egg_enabled {
            return None;
        }
        Some(entry)
    }

    #[cfg(test)]
    pub fn resolve_file(&self, event: &str, easter_egg_enabled: bool) -> Option<&str> {
        self.resolve_entry(event, easter_egg_enabled)
            .map(|e| e.file.as_str())
    }
}

pub fn play_wav_in_process(path: &Path, volume: f32) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("missing wav: {}", path.display()));
    }
    let (_stream, handle) = OutputStream::try_default().map_err(|e| format!("audio device: {e}"))?;
    let sink = Sink::try_new(&handle).map_err(|e| format!("audio sink: {e}"))?;
    let file = BufReader::new(File::open(path).map_err(|e| format!("open wav: {e}"))?);
    let source = Decoder::new(file).map_err(|e| format!("decode wav: {e}"))?;
    sink.set_volume(volume.clamp(0.0, 1.0));
    sink.append(source);
    sink.detach();
    Ok(())
}

pub fn resolve_sound_asset(base_dir: &Path, file_name: &str) -> PathBuf {
    let robot = base_dir.join("Robot_sounds").join(file_name);
    if robot.exists() {
        return robot;
    }
    base_dir.join("assets").join("sounds").join(file_name)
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
                volume: 0.8,
                easter_egg: true,
            },
        );
        map.events.insert(
            "click".into(),
            SoundEventEntry {
                file: "click.wav".into(),
                volume: 1.0,
                easter_egg: false,
            },
        );
        assert_eq!(map.resolve_file("taunt", false), None);
        assert_eq!(map.resolve_file("taunt", true), Some("robot_voice_angry.wav"));
        assert_eq!(map.resolve_file("click", false), Some("click.wav"));
    }
}
