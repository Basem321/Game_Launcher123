use rodio::{Decoder, OutputStream, Sink};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct SoundEventEntry {
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default = "default_one", alias = "volumeScale")]
    pub volume: f32,
    #[serde(default, alias = "easterEgg")]
    pub easter_egg: bool,
}

impl SoundEventEntry {
    pub fn first_file(&self) -> Option<&str> {
        if !self.file.is_empty() {
            Some(self.file.as_str())
        } else {
            self.files.first().map(String::as_str)
        }
    }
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
            .and_then(|e| e.first_file())
    }
}

pub fn resolve_ui_sound_file(event: &str) -> Option<&'static str> {
    match event {
        "hover" => Some("hover.wav"),
        "hover_1" => Some("hover_1_soft_tick.wav"),
        "hover_2" => Some("hover_2_glass_chime.wav"),
        "hover_3" => Some("hover_3_star_whoosh.wav"),
        "hover_4" => Some("hover_4_deep_pulse.wav"),
        "click" => Some("click.wav"),
        "launch" => Some("click_launch.wav"),
        _ => None,
    }
}

pub fn play_wav_in_process(path: &Path, volume: f32) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("missing wav: {}", path.display()));
    }
    let path = path.to_path_buf();
    let vol = volume.clamp(0.0, 1.0);
    std::thread::spawn(move || {
        let Ok((_stream, handle)) = OutputStream::try_default() else {
            return;
        };
        let Ok(sink) = Sink::try_new(&handle) else {
            return;
        };
        let Ok(file) = File::open(&path) else {
            return;
        };
        let Ok(source) = Decoder::new(BufReader::new(file)) else {
            return;
        };
        sink.set_volume(vol);
        sink.append(source);
        sink.sleep_until_end();
    });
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
                files: Vec::new(),
                volume: 0.8,
                easter_egg: true,
            },
        );
        map.events.insert(
            "click".into(),
            SoundEventEntry {
                file: "click.wav".into(),
                files: Vec::new(),
                volume: 1.0,
                easter_egg: false,
            },
        );
        assert_eq!(map.resolve_file("taunt", false), None);
        assert_eq!(map.resolve_file("taunt", true), Some("robot_voice_angry.wav"));
        assert_eq!(map.resolve_file("click", false), Some("click.wav"));
    }
}
