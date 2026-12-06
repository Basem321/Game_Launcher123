use crate::models::{CachedResolution, MediaResult, OverrideEntry};
use crate::time::{format_iso_utc_ms, parse_iso_utc_ms, Clock};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const SUCCESS_TTL_MS: i64 = 30 * 24 * 3_600_000;
pub const NEGATIVE_RESOLUTION_TTL_MS: i64 = 3 * 24 * 3_600_000;
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
pub const CURRENT_LOOKUP_VERSION: i32 = 6;

pub fn resolve_media_data_dir() -> PathBuf {
    std::env::var_os("RADIAL_LAUNCHER_DATA_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join("RadialLauncher")
        })
}

#[derive(Debug, Clone)]
pub struct MediaPaths {
    pub data_dir: PathBuf,
    pub cache_file: PathBuf,
    pub failure_cache_file: PathBuf,
    pub overrides_file: PathBuf,
    pub resolution_cache_file: PathBuf,
    pub log_file: PathBuf,
}

impl MediaPaths {
    pub fn from_env() -> Self {
        Self::from_dir(resolve_media_data_dir())
    }

    pub fn from_dir(data_dir: PathBuf) -> Self {
        Self {
            cache_file: data_dir.join("Cache").join("cache.json"),
            failure_cache_file: data_dir.join("cache_failures.json"),
            overrides_file: data_dir.join("overrides.json"),
            resolution_cache_file: data_dir.join("steam_resolution_cache.json"),
            log_file: data_dir.join("logs").join("media_lookup.log"),
            data_dir,
        }
    }
}

pub fn load_media_cache(path: &Path, clock: &dyn Clock) -> HashMap<String, MediaResult> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(map) = serde_json::from_str::<HashMap<String, MediaResult>>(&raw) else {
        return HashMap::new();
    };
    let now = clock.now_unix_ms();
    map.into_iter()
        .filter(|(_, v)| {
            parse_iso_utc_ms(&v.cached_at).is_some_and(|at| now.saturating_sub(at) < SUCCESS_TTL_MS)
        })
        .collect()
}

pub fn save_media_cache(
    path: &Path,
    entries: &HashMap<String, MediaResult>,
) -> std::io::Result<()> {
    write_pretty_json(path, entries)
}

pub fn validate_image_size(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_IMAGE_BYTES {
        Err(format!("image exceeds 20 MB limit ({} bytes)", bytes.len()))
    } else {
        Ok(())
    }
}

pub fn load_overrides(path: &Path) -> HashMap<String, OverrideEntry> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str::<HashMap<String, OverrideEntry>>(&raw).unwrap_or_default()
}

pub fn save_overrides(
    path: &Path,
    entries: &HashMap<String, OverrideEntry>,
) -> std::io::Result<()> {
    write_pretty_json(path, entries)
}

pub fn set_steam_override(
    overrides: &mut HashMap<String, OverrideEntry>,
    unique_id: &str,
    app_id: &str,
    display_name: &str,
) -> bool {
    let uid = unique_id.trim();
    let aid = app_id.trim();
    if uid.is_empty() || aid.is_empty() || aid == "480" || aid.parse::<u64>().unwrap_or(0) == 0 {
        return false;
    }
    overrides.insert(
        uid.to_owned(),
        OverrideEntry {
            app_id: aid.to_owned(),
            display_name: display_name.trim().to_owned(),
            igdb_game_id: String::new(),
            steam_grid_db_game_id: String::new(),
        },
    );
    true
}

pub fn load_resolution_cache(path: &Path, clock: &dyn Clock) -> HashMap<String, CachedResolution> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(map) = serde_json::from_str::<HashMap<String, CachedResolution>>(&raw) else {
        return HashMap::new();
    };
    let now = clock.now_unix_ms();
    map.into_iter()
        .filter(|(_, v)| {
            let ttl = if v.app_id.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                SUCCESS_TTL_MS
            } else {
                NEGATIVE_RESOLUTION_TTL_MS
            };
            parse_iso_utc_ms(&v.cached_at).is_some_and(|at| now.saturating_sub(at) < ttl)
        })
        .collect()
}

pub fn save_resolution_cache(
    path: &Path,
    entries: &HashMap<String, CachedResolution>,
) -> std::io::Result<()> {
    write_pretty_json(path, entries)
}

pub fn append_media_log(
    log_file: &Path,
    title: &str,
    source: &str,
    result: &str,
    clock: &dyn Clock,
) {
    if let Some(parent) = log_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_file)
    {
        let ts = format_iso_utc_ms(clock.now_unix_ms());
        let _ = writeln!(f, "[{ts}] [{title}] {source}: {result}");
    }
}

pub(crate) fn write_pretty_json<T: serde::Serialize>(
    path: &Path,
    value: &T,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(path, json)
}
