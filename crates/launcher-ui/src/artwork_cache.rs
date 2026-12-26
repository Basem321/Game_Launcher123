//! Authoritative card-artwork cache association (BUG-A).
//! `<stem>.json` names the exact `originalFile` and `matchKey`; content-addressed
//! originals are never deleted. Associations are serialized by `stem_lock`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use super::image_extension;

/// Serialize association + generation decisions for one cache stem.
pub(crate) fn stem_lock(stem: &str) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<std::collections::HashMap<String, Arc<Mutex<()>>>>> =
        OnceLock::new();
    let registry = LOCKS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let mut guard = registry.lock().unwrap_or_else(|p| p.into_inner());
    guard
        .entry(stem.to_owned())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

/// v3 records validated dimensions and the manual flag; `tier` (0 = legacy)
/// records the 6-tier poster pipeline tier.
pub(crate) const SIDECAR_VERSION: u64 = 3;

pub(crate) use super::identity::{match_key_for, override_match_key_in};

fn default_version() -> u64 {
    1
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArtworkSidecar {
    pub match_key: String,
    pub original_file: String,
    #[serde(default = "default_version")]
    #[cfg_attr(not(test), allow(dead_code))]
    pub version: u64,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub manual: bool,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub artwork_type: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub tier: u8,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub logo_file: String,
    #[serde(default)]
    pub dominant_color: String,
    #[serde(default)]
    pub inherited_from: String,
    #[serde(skip)]
    pub is_landscape: bool,
}

pub(super) fn sidecar_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.json"))
}

/// A sidecar may name a file only (no separators / `..`), and it
/// must exist under `dir`; anything else is treated as corruption.
fn safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && Path::new(name).components().count() == 1
}

#[cfg(test)]
pub(super) fn read_json(dir: &Path, stem: &str) -> Option<serde_json::Value> {
    let raw = std::fs::read_to_string(sidecar_path(dir, stem)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub(crate) fn read_sidecar(dir: &Path, stem: &str) -> Option<ArtworkSidecar> {
    let raw = std::fs::read_to_string(sidecar_path(dir, stem)).ok()?;
    let mut sidecar: ArtworkSidecar = serde_json::from_str(&raw).ok()?;
    sidecar.match_key = sidecar.match_key.trim().to_owned();
    sidecar.original_file = sidecar.original_file.trim().to_owned();
    sidecar.source_url = sidecar.source_url.trim().to_owned();
    if sidecar.match_key.is_empty() || !safe_file_name(&sidecar.original_file) {
        return None;
    }
    if !sidecar.logo_file.is_empty() && !safe_file_name(&sidecar.logo_file) {
        return None;
    }
    sidecar.is_landscape = super::candidates::stored_is_landscape(
        dir,
        &sidecar.original_file,
        sidecar.width,
        sidecar.height,
        &sidecar.source_url,
    )
    .unwrap_or(sidecar.artwork_type == "landscape");
    Some(sidecar)
}

/// True for ANY non-manual sidecar holding landscape art for the current
/// match: always eligible for non-destructive portrait rechecks.
#[cfg(test)]
pub(crate) fn is_legacy_landscape_sidecar(dir: &Path, stem: &str, match_key: &str) -> bool {
    let Some(sidecar) = read_sidecar(dir, stem) else {
        return false;
    };
    sidecar.tier == 0 && sidecar.match_key == match_key && !sidecar.manual && sidecar.is_landscape
}

/// Mark a legacy association final (v3; `manual` records an explicit Fix Match).
#[cfg(test)]
pub(crate) fn mark_sidecar_final(dir: &Path, stem: &str, match_key: &str, manual: bool) -> bool {
    let Some(mut value) = read_json(dir, stem) else {
        return false;
    };
    if value.get("matchKey").and_then(|v| v.as_str()) != Some(match_key) {
        return false;
    }
    value["version"] = serde_json::json!(SIDECAR_VERSION);
    value["manual"] = serde_json::json!(manual);
    if read_sidecar(dir, stem).is_some_and(|sidecar| sidecar.is_landscape) {
        value["artworkType"] = serde_json::json!("landscape");
    }
    write_atomic(&sidecar_path(dir, stem), value.to_string().as_bytes()).is_some()
}

fn read_prefix(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

pub(super) fn write_atomic(destination: &Path, bytes: &[u8]) -> Option<()> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = destination.with_extension(format!("tmp-{}-{seq}", std::process::id()));
    let result = (|| {
        use std::io::Write;
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, destination)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    Some(())
}

/// Store downloaded bytes as a NEW content-addressed original and
/// return its path plus the exact file name for the sidecar. An
/// older original for the same stem is left untouched.
pub(crate) fn store_original(
    dir: &Path,
    stem: &str,
    bytes: &[u8],
) -> Option<(PathBuf, &'static str)> {
    use sha2::{Digest, Sha256};
    let ext = image_extension(bytes)?;
    let digest = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let file_name = format!("{stem}-{}.{ext}", &digest[..16]);
    let final_path = dir.join(&file_name);
    write_atomic(&final_path, bytes)?;
    Some((final_path, ext))
}

/// Exact-file cache lookup. Returns the sidecar's original only
/// when its match key is current and the file still starts with a
/// supported image signature. Non-destructive: a stale/mismatched or
/// unreadable sidecar is never removed here — only a validated new
/// pick (atomic `write_sidecar_entry`) or an explicit invalidation
/// replaces it. Originals are never deleted here.
pub(crate) fn find_cached(dir: &Path, stem: &str, expected_match_key: &str) -> Option<PathBuf> {
    let sidecar = read_sidecar(dir, stem)?;
    if sidecar.match_key != expected_match_key {
        return None;
    }
    if !crate::artwork_provenance::sidecar_basic_provenance_ok(&sidecar) {
        return None;
    }
    let candidate = dir.join(&sidecar.original_file);
    let prefix = read_prefix(&candidate, 512)?;
    image_extension(&prefix)?;
    Some(candidate)
}

pub(crate) fn invalidate(dir: &Path, stem: &str) {
    let _ = std::fs::remove_file(sidecar_path(dir, stem));
}

/// Persist the association atomically. The original file name is
/// stored verbatim (single component only) so lookups never scan
/// extensions.
#[cfg(test)]
pub(crate) fn write_sidecar(
    dir: &Path,
    stem: &str,
    match_key: &str,
    source: &str,
    url: &str,
    original_file: &str,
) -> Option<()> {
    write_sidecar_sized(dir, stem, match_key, source, url, original_file, 0, 0)
}

/// Same association plus the validated image dimensions (width/height in
/// pixels) so the cache records the verified URL and size.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_sidecar_sized(
    dir: &Path,
    stem: &str,
    match_key: &str,
    source: &str,
    url: &str,
    original_file: &str,
    width: u32,
    height: u32,
) -> Option<()> {
    write_sidecar_entry(
        dir,
        stem,
        match_key,
        source,
        url,
        original_file,
        width,
        height,
        false,
        SIDECAR_VERSION,
    )
}

/// Full association record: dimensions, explicit-choice flag and schema
/// version (v2 is only written for landscape picks awaiting a recheck).
#[allow(clippy::too_many_arguments)]
#[cfg(test)]
pub(crate) fn write_sidecar_entry(
    dir: &Path,
    stem: &str,
    match_key: &str,
    source: &str,
    url: &str,
    original_file: &str,
    width: u32,
    height: u32,
    manual: bool,
    version: u64,
) -> Option<()> {
    if match_key.trim().is_empty() || !safe_file_name(original_file) {
        return None;
    }
    let fetched_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let landscape = if width > 0 && height > 0 {
        super::thumb::is_landscape_ratio(width, height)
    } else {
        let lower = url.to_ascii_lowercase();
        lower.contains("/header.jpg") || lower.contains("/heroes/")
    };
    let artwork_type = if landscape { "landscape" } else { "portrait" };
    let mut meta = serde_json::json!({
        "version": version,
        "matchKey": match_key.trim(),
        "originalFile": original_file,
        "provider": source,
        "sourceUrl": url,
        "artworkType": artwork_type,
        "manual": manual,
        "fetchedAtUnix": fetched_at,
    });
    if width > 0 && height > 0 {
        meta["width"] = serde_json::json!(width);
        meta["height"] = serde_json::json!(height);
    }
    write_atomic(&sidecar_path(dir, stem), meta.to_string().as_bytes())
}

#[cfg(test)]
#[path = "artwork_cache_tests.rs"]
mod tests;
