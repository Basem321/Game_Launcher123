//! On-disk derivative cache helpers: bounded source reads, exact
//! file metadata, integrity validation, and atomic writes.
//!
//! A cached derivative is trusted only when metadata names the
//! exact file AND that file fully decodes to exactly 440×550.
//! Truncated, corrupt, mislabeled, or missing derivatives are
//! removed so `ensure_card_thumbnail` regenerates instead of
//! serving a broken `<img>`.

use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_DERIVATIVE_BYTES: u64 = 8 * 1024 * 1024;

pub(super) fn thumb_base(dir: &Path, stem: &str) -> PathBuf {
    dir.join("thumbnails")
        .join(format!("{stem}-card-v{}", super::THUMB_VERSION))
}

fn read_capped(path: &Path, cap: u64) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(cap + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= cap).then_some(bytes)
}

/// Read a source under the 20 MiB cap. The metadata precheck in
/// `ensure_card_thumbnail` is only an optimization: a file that
/// grows afterwards is still rejected here (at most cap+1 bytes
/// are ever allocated/read).
pub(super) fn read_source_bounded(path: &Path) -> Option<Vec<u8>> {
    read_capped(path, super::MAX_SOURCE_BYTES)
}

fn remove(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// Return the cached derivative only if metadata names this exact
/// file, its source hash/version match, and the file fully decodes
/// to the required dimensions. Invalid files are quarantined by
/// removal (regeneration is the recovery path).
pub(super) fn existing_thumbnail(dir: &Path, stem: &str, source_sha256: &str) -> Option<PathBuf> {
    let base = thumb_base(dir, stem);
    let meta_path = base.with_extension("json");
    let meta: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&meta_path).ok()?).ok()?;
    if meta.get("version").and_then(|v| v.as_u64()) != Some(super::THUMB_VERSION as u64)
        || meta.get("sourceSha256").and_then(|v| v.as_str()) != Some(source_sha256)
    {
        return None;
    }
    let file_name = meta.get("file").and_then(|v| v.as_str())?.trim();
    let expected_prefix = format!("{stem}-card-v{}.", super::THUMB_VERSION);
    let safe = !file_name.is_empty()
        && !file_name.contains(['/', '\\', ':'])
        && Path::new(file_name).components().count() == 1
        && file_name.starts_with(&expected_prefix);
    if !safe {
        remove(&meta_path);
        return None;
    }
    let candidate = base.with_file_name(file_name);
    let ext_ok = candidate
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("webp") || e.eq_ignore_ascii_case("png"));
    if !ext_ok {
        remove(&meta_path);
        return None;
    }
    let Some(bytes) = read_capped(&candidate, MAX_DERIVATIVE_BYTES) else {
        remove(&candidate);
        remove(&meta_path);
        return None;
    };
    let Some(image) = super::decode_bounded(&bytes) else {
        remove(&candidate);
        remove(&meta_path);
        return None;
    };
    if image.width() != super::THUMB_WIDTH || image.height() != super::THUMB_HEIGHT {
        remove(&candidate);
        remove(&meta_path);
        return None;
    }
    Some(candidate)
}

/// Highest older card derivative still on disk and valid. Used when a new
/// thumbnail cannot be generated yet so callers keep showing the old image.
pub(super) fn previous_valid_thumbnail(dir: &Path, stem: &str) -> Option<PathBuf> {
    let thumbs = dir.join("thumbnails");
    let mut versions: Vec<u32> = std::fs::read_dir(&thumbs)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let rest = name.strip_prefix(&format!("{stem}-card-v"))?;
            let ver: u32 = rest.split('.').next()?.parse().ok()?;
            (ver < super::THUMB_VERSION).then_some(ver)
        })
        .collect();
    versions.sort_unstable();
    versions.dedup();
    for v in versions.into_iter().rev() {
        for ext in ["webp", "png"] {
            let candidate = thumbs.join(format!("{stem}-card-v{v}.{ext}"));
            if let Ok(meta) = std::fs::metadata(&candidate) {
                if meta.len() > MAX_DERIVATIVE_BYTES {
                    continue;
                }
            } else {
                continue;
            }
            if let Some(bytes) = read_capped(&candidate, MAX_DERIVATIVE_BYTES) {
                if let Some(img) = super::decode_bounded(&bytes) {
                    if img.width() == super::THUMB_WIDTH && img.height() == super::THUMB_HEIGHT {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    None
}

/// Write tmp + fsync + rename so readers never see a partial file.
pub(super) fn write_atomic(destination: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = destination.with_extension(format!("tmp-{}-{seq}", std::process::id()));
    let result = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, destination)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}
