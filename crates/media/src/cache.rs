use crate::models::{CachedResolution, MediaResult, OverrideEntry};
use crate::time::{format_iso_utc_ms, parse_iso_utc_ms, Clock};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const SUCCESS_TTL_MS: i64 = 30 * 24 * 3_600_000;
pub const NEGATIVE_RESOLUTION_TTL_MS: i64 = 3 * 24 * 3_600_000;
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
pub const CURRENT_MATCHER_VERSION: i32 = 8;
pub const CURRENT_LOOKUP_VERSION: i32 = CURRENT_MATCHER_VERSION;
pub const CURRENT_RESOLUTION_VERSION: i32 = 3;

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
    pub resolved_ids_file: PathBuf,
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
            resolved_ids_file: data_dir.join("media_ids.json"),
            log_file: data_dir.join("logs").join("media_lookup.log"),
            data_dir,
        }
    }
}

pub fn load_media_cache(path: &Path, clock: &dyn Clock) -> HashMap<String, MediaResult> {
    let now = clock.now_unix_ms();
    load_media_cache_raw(path)
        .into_iter()
        .filter(|(key, v)| {
            let manual = crate::migration::is_manual_key(key);
            let fresh = parse_iso_utc_ms(&v.cached_at)
                .is_some_and(|at| now.saturating_sub(at) < SUCCESS_TTL_MS);
            fresh && (manual || v.lookup_version >= CURRENT_MATCHER_VERSION)
        })
        .collect()
}

/// Load all readable entries from `cache.json` regardless of matcher version
/// or TTL, so re-resolves can preserve valid art/description/video if a new
/// lookup fails or returns partial data.
pub fn load_media_cache_raw(path: &Path) -> HashMap<String, MediaResult> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str::<HashMap<String, MediaResult>>(&raw).unwrap_or_default()
}

#[path = "cache_tx.rs"]
mod cache_tx;
pub use cache_tx::{
    remove_media_cache_keys, retain_media_cache_art_entries, update_media_cache_entry,
    update_resolution_cache_entry,
};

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
    // BUG-080: numeric 480 check (covers "0480"); merge into any
    // existing entry instead of wiping IGDB/SGDB override ids.
    let aid_num = aid.parse::<u64>().unwrap_or(0);
    if uid.is_empty() || aid.is_empty() || aid_num == 480 || aid_num == 0 {
        return false;
    }
    let entry = overrides.entry(uid.to_owned()).or_default();
    entry.app_id = aid.to_owned();
    entry.display_name = display_name.trim().to_owned();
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
        .filter(|(key, v)| {
            let manual = crate::migration::is_manual_key(key);
            let ttl = if v.app_id.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                SUCCESS_TTL_MS
            } else {
                NEGATIVE_RESOLUTION_TTL_MS
            };
            let fresh =
                parse_iso_utc_ms(&v.cached_at).is_some_and(|at| now.saturating_sub(at) < ttl);
            fresh && (manual || v.resolver_version >= CURRENT_RESOLUTION_VERSION)
        })
        .collect()
}

pub fn save_resolution_cache(
    path: &Path,
    entries: &HashMap<String, CachedResolution>,
) -> std::io::Result<()> {
    write_pretty_json(path, entries)
}

/// Serialize append + rotate for log files so concurrent threads never
/// interleave or corrupt lines.
pub fn append_serialized_log(log_file: &Path, line: &str) {
    use std::sync::{Mutex, OnceLock};
    static LOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let _guard = LOG_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    if let Some(parent) = log_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
    if fs::metadata(log_file).is_ok_and(|m| m.len() >= MAX_LOG_BYTES) {
        let rotated = log_file.with_extension("log.1");
        let _ = fs::remove_file(&rotated);
        let _ = fs::rename(log_file, &rotated);
    }
    let clean = line.replace(['\r', '\n'], " ");
    let mut payload = String::with_capacity(clean.len() + 1);
    payload.push_str(&clean);
    payload.push('\n');
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_file)
    {
        let _ = f.write_all(payload.as_bytes());
    }
}

pub fn append_media_log(
    log_file: &Path,
    title: &str,
    source: &str,
    result: &str,
    clock: &dyn Clock,
) {
    // BUG-082: sanitize embedded newlines (a crafted title must not
    // forge log lines) and rotate cleanly under the shared log lock.
    let sanitize = |s: &str| s.replace(['\r', '\n'], " ");
    let ts = format_iso_utc_ms(clock.now_unix_ms());
    let line = format!(
        "[{ts}] [{}] {}: {}",
        sanitize(title),
        sanitize(source),
        sanitize(result)
    );
    append_serialized_log(log_file, &line);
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
    // BUG-057: atomic replace via unique temp + fsync + rename. The
    // previous in-place fs::write truncated the destination first, so
    // a crash/power loss mid-write destroyed the whole cache file.
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("cache.json");
    let mut tmp_path = None;
    let mut tmp_file = None;
    for _ in 0..100 {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate =
            path.with_file_name(format!("{file_name}.tmp-{}-{seq}", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                tmp_path = Some(candidate);
                tmp_file = Some(file);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    let tmp_path = tmp_path.ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "could not reserve a unique temp file",
        )
    })?;
    let cleanup = TempCleanup(tmp_path.clone());
    let mut file = tmp_file.expect("temp reserved above");
    file.write_all(json.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp_path, path)?;
    drop(cleanup);
    Ok(())
}

struct TempCleanup(PathBuf);
impl Drop for TempCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
