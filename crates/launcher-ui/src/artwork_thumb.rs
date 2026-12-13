//! Normalized card-artwork derivatives.
//!
//! Every downloaded original (Steam capsule/header, SteamGridDB)
//! is preserved untouched; this module additionally renders a
//! fixed 440×550 (4:5, 2× for the ~220×275 CSS frame) derivative
//! into `artwork/thumbnails/`:
//!
//! - the ENTIRE source is fitted inside the canvas preserving
//!   aspect ratio (contain, never stretch, never crop content,
//!   never upscale small sources — the foreground keeps its
//!   native resolution and is centered);
//! - the remaining canvas is filled with a blurred, darkened
//!   cover-extension of the same image, so no letterbox bars or
//!   distracting backgrounds appear;
//! - downscaling uses Lanczos3;
//! - derivatives are cached with a transformation version and
//!   source fingerprint (length + mtime); generation is
//!   serialized and written atomically (tmp + rename), so
//!   concurrent requests never duplicate work or observe
//!   partial files;
//! - metadata holds only non-secret numbers (no URLs with keys,
//!   no credential material) — provenance stays in the original
//!   sidecar next to the preserved original.
//!
//! Any failure returns `None`; callers fall back to rendering
//! the original in the fixed CSS frame with `object-fit: contain`.

use image::{DynamicImage, ImageFormat};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

pub(crate) const THUMB_WIDTH: u32 = 440;
pub(crate) const THUMB_HEIGHT: u32 = 550;
const THUMB_VERSION: u32 = 1;

static THUMB_GENERATION_LOCK: Mutex<()> = Mutex::new(());

fn source_fingerprint(path: &Path) -> Option<(u64, u64)> {
    let metadata = std::fs::metadata(path).ok()?;
    let mtime_ms = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    Some((metadata.len(), mtime_ms))
}

fn thumb_base(dir: &Path, stem: &str) -> PathBuf {
    dir.join("thumbnails")
        .join(format!("{stem}-card-v{THUMB_VERSION}"))
}

fn existing_thumbnail(dir: &Path, stem: &str, source: &Path) -> Option<PathBuf> {
    let (len, mtime_ms) = source_fingerprint(source)?;
    let meta_raw = std::fs::read_to_string(thumb_base(dir, stem).with_extension("json")).ok()?;
    let meta: serde_json::Value = serde_json::from_str(&meta_raw).ok()?;
    if meta.get("version").and_then(|v| v.as_u64()) != Some(THUMB_VERSION as u64)
        || meta.get("sourceLen").and_then(|v| v.as_u64()) != Some(len)
        || meta.get("sourceMtimeMs").and_then(|v| v.as_u64()) != Some(mtime_ms)
    {
        return None;
    }
    for ext in ["webp", "png"] {
        let candidate = thumb_base(dir, stem).with_extension(ext);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn write_atomic(destination: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = destination.with_extension(format!("tmp-{}-{seq}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    match std::fs::rename(&tmp, destination) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = std::fs::remove_file(&tmp);
            Err(err)
        }
    }
}

fn encode_thumbnail(img: &DynamicImage) -> Option<(Vec<u8>, &'static str)> {
    let mut webp = Vec::new();
    if img
        .write_to(&mut Cursor::new(&mut webp), ImageFormat::WebP)
        .is_ok()
        && webp.len() > 16
    {
        return Some((webp, "webp"));
    }
    let mut png = Vec::new();
    if img
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .is_ok()
    {
        return Some((png, "png"));
    }
    None
}

/// Fit `source` entirely inside the 440×550 canvas: blurred
/// cover-extension background + centered native-resolution
/// foreground (Lanczos3 downscale only, never upscale).
fn normalize_to_card_canvas(source: &DynamicImage) -> DynamicImage {
    let src = source.to_rgba8();
    let (sw, sh) = (src.width(), src.height());
    if sw == 0 || sh == 0 {
        return DynamicImage::new_rgba8(THUMB_WIDTH, THUMB_HEIGHT);
    }
    // Background: cover-resize (may upscale — it is only a
    // blurred backdrop), center-crop, blur, darken.
    let cover_scale =
        (f64::from(THUMB_WIDTH) / f64::from(sw)).max(f64::from(THUMB_HEIGHT) / f64::from(sh));
    let cover_w = ((f64::from(sw) * cover_scale).ceil() as u32).max(THUMB_WIDTH);
    let cover_h = ((f64::from(sh) * cover_scale).ceil() as u32).max(THUMB_HEIGHT);
    let cover = DynamicImage::ImageRgba8(src.clone()).resize_exact(
        cover_w,
        cover_h,
        image::imageops::FilterType::Lanczos3,
    );
    let crop_x = (cover_w - THUMB_WIDTH) / 2;
    let crop_y = (cover_h - THUMB_HEIGHT) / 2;
    let mut background =
        image::imageops::crop_imm(&cover, crop_x, crop_y, THUMB_WIDTH, THUMB_HEIGHT).to_image();
    background = image::imageops::blur(&background, 18.0);
    let mut background = DynamicImage::ImageRgba8(background)
        .brighten(-55)
        .to_rgba8();

    // Foreground: contain-fit, Lanczos3, never upscale.
    let fit_scale = (f64::from(THUMB_WIDTH) / f64::from(sw))
        .min(f64::from(THUMB_HEIGHT) / f64::from(sh))
        .min(1.0);
    let fg_w = ((f64::from(sw) * fit_scale).round() as u32).max(1);
    let fg_h = ((f64::from(sh) * fit_scale).round() as u32).max(1);
    let foreground = if fg_w == sw && fg_h == sh {
        src
    } else {
        DynamicImage::ImageRgba8(src)
            .resize_exact(fg_w, fg_h, image::imageops::FilterType::Lanczos3)
            .to_rgba8()
    };
    let offset_x = ((THUMB_WIDTH - fg_w) / 2) as i64;
    let offset_y = ((THUMB_HEIGHT - fg_h) / 2) as i64;
    image::imageops::overlay(&mut background, &foreground, offset_x, offset_y);
    DynamicImage::ImageRgba8(background)
}

/// Return the normalized thumbnail for `source`, generating and
/// caching it when missing or stale. `None` on any failure
/// (caller falls back to the original image).
pub(crate) fn ensure_card_thumbnail(dir: &Path, stem: &str, source: &Path) -> Option<PathBuf> {
    if let Some(existing) = existing_thumbnail(dir, stem, source) {
        return Some(existing);
    }
    let _generation = THUMB_GENERATION_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    // Re-check under the generation lock: a concurrent request
    // may have produced it while we waited.
    if let Some(existing) = existing_thumbnail(dir, stem, source) {
        return Some(existing);
    }
    let bytes = std::fs::read(source).ok()?;
    let decoded = image::load_from_memory(&bytes).ok()?;
    let normalized = normalize_to_card_canvas(&decoded);
    let (encoded, ext) = encode_thumbnail(&normalized)?;
    let thumbs_dir = dir.join("thumbnails");
    std::fs::create_dir_all(&thumbs_dir).ok()?;
    let destination = thumb_base(dir, stem).with_extension(ext);
    write_atomic(&destination, &encoded).ok()?;
    // Non-secret metadata: version + source fingerprint only.
    let (len, mtime_ms) = source_fingerprint(source)?;
    let meta = serde_json::json!({
        "version": THUMB_VERSION,
        "sourceLen": len,
        "sourceMtimeMs": mtime_ms,
        "width": THUMB_WIDTH,
        "height": THUMB_HEIGHT,
    });
    let _ = write_atomic(
        &thumb_base(dir, stem).with_extension("json"),
        meta.to_string().as_bytes(),
    );
    Some(destination)
}

#[cfg(test)]
#[path = "artwork_thumb_tests.rs"]
mod tests;
