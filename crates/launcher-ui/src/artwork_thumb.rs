//! Normalized card-artwork derivatives with strict resource limits.
//!
//! Every source image (Steam, SteamGridDB, resolver media, local
//! files) converges here: the original is preserved untouched and
//! a fixed 440×550 (4:5, 2× for the ~220×275 CSS frame) derivative
//! is rendered into `artwork/thumbnails/`:
//!
//! - the ENTIRE source is contain-fitted preserving aspect ratio
//!   (never stretched, never cropped, foreground never upscaled;
//!   Lanczos3 downscale only);
//! - the remaining canvas is a blurred, darkened, directly
//!   resized-to-canvas copy of the same image (bounded-size
//!   intermediate — never a giant cover bitmap);
//! - decoding is resource-bounded BEFORE allocation: byte cap,
//!   format allowlist (JPEG/PNG/WebP/GIF-first-frame), header
//!   dimension + checked pixel-count limits, and decoder
//!   allocation limits, so decompression bombs and pathological
//!   dimensions fail closed without exhausting memory;
//! - cache identity is a SHA-256 content fingerprint of the exact
//!   bytes decoded (never size/mtime alone), plus transformation
//!   version; generation is serialized per stem, globally bounded
//!   to a few concurrent decodes, and written atomically
//!   (tmp+rename) — readers never see partial output and a source
//!   changed mid-generation is never mislabeled (metadata is tied
//!   to the hashed bytes actually used);
//! - metadata holds only non-secret numbers/hashes — provenance
//!   stays in the original's sidecar.
//!
//! Any failure returns `None`; callers fall back gracefully.

use image::{DynamicImage, ImageFormat, ImageReader};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

#[path = "artwork_thumb_cache.rs"]
mod cache;

pub(crate) const THUMB_WIDTH: u32 = 440;
pub(crate) const THUMB_HEIGHT: u32 = 550;
const THUMB_VERSION: u32 = 3;

/// Resource ceilings for untrusted artwork bytes. The byte cap
/// bounds compressed input; dimension/pixel/allocation caps
/// bound the DECODED image (a small file can claim gigapixels).
pub(crate) const MAX_SOURCE_BYTES: u64 = 20 * 1024 * 1024;
pub(crate) const MAX_IMAGE_DIMENSION: u32 = 16_384;
pub(crate) const MAX_IMAGE_PIXELS: u64 = 40_000_000;
/// Decoder allocation ceiling: 40M RGBA pixels ≈ 160MB plus
/// decoder working set.
const MAX_DECODE_ALLOC: u64 = 192 * 1024 * 1024;
/// Bounded concurrent generations (large decodes cannot pile up).
const MAX_CONCURRENT_GENERATIONS: usize = 3;

fn fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Decode `bytes` under strict limits. Reads header dimensions
/// and validates them (checked arithmetic) BEFORE allocating the
/// full image; decoder allocation limits apply during decode.
/// GIF yields its first frame (existing application behaviour).
fn decode_bounded(bytes: &[u8]) -> Option<DynamicImage> {
    if bytes.len() as u64 > MAX_SOURCE_BYTES {
        return None;
    }
    let guessed = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let format = guessed.format()?;
    match format {
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP | ImageFormat::Gif => {}
        _ => return None,
    }
    let (width, height) = guessed.into_dimensions().ok()?;
    if width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return None;
    }
    let pixels = u64::from(width).checked_mul(u64::from(height))?;
    if pixels > MAX_IMAGE_PIXELS {
        return None;
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);
    reader.decode().ok()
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

/// Fit `source` entirely inside the 440×550 canvas. The blurred
/// background is produced by resizing the source DIRECTLY into
/// the bounded canvas (distortion is irrelevant under heavy
/// blur) — no oversized cover intermediate is ever allocated.
/// The sharp foreground preserves aspect, is Lanczos3-downscaled
/// only (never upscaled), composited centered with alpha.
fn normalize_to_card_canvas(source: &DynamicImage) -> DynamicImage {
    let (sw, sh) = (source.width(), source.height());
    if sw == 0 || sh == 0 {
        return DynamicImage::new_rgba8(THUMB_WIDTH, THUMB_HEIGHT);
    }
    let mut background = source
        .resize_exact(
            THUMB_WIDTH,
            THUMB_HEIGHT,
            image::imageops::FilterType::Lanczos3,
        )
        .to_rgba8();
    background = image::imageops::blur(&background, 18.0);
    let mut background = DynamicImage::ImageRgba8(background)
        .brighten(-55)
        .to_rgba8();

    let fit_scale = (f64::from(THUMB_WIDTH) / f64::from(sw))
        .min(f64::from(THUMB_HEIGHT) / f64::from(sh))
        .min(1.0);
    let fg_w = ((f64::from(sw) * fit_scale).round() as u32).max(1);
    let fg_h = ((f64::from(sh) * fit_scale).round() as u32).max(1);
    let foreground = if fg_w == sw && fg_h == sh {
        source.to_rgba8()
    } else {
        source
            .resize_exact(fg_w, fg_h, image::imageops::FilterType::Lanczos3)
            .to_rgba8()
    };
    let offset_x = ((THUMB_WIDTH - fg_w) / 2) as i64;
    let offset_y = ((THUMB_HEIGHT - fg_h) / 2) as i64;
    image::imageops::overlay(&mut background, &foreground, offset_x, offset_y);
    DynamicImage::ImageRgba8(background)
}

// --- Per-stem generation locks + bounded global concurrency ---

static STEM_LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();

fn stem_lock(stem: &str) -> Arc<Mutex<()>> {
    let registry = STEM_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = registry.lock().unwrap_or_else(|p| p.into_inner());
    guard
        .entry(stem.to_owned())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

struct GenerationGate {
    active: Mutex<usize>,
    freed: Condvar,
}

static GENERATION_GATE: OnceLock<GenerationGate> = OnceLock::new();

struct GenerationPermit;

impl Drop for GenerationPermit {
    fn drop(&mut self) {
        let gate = GENERATION_GATE.get().expect("gate initialized");
        let mut active = gate.active.lock().unwrap_or_else(|p| p.into_inner());
        *active -= 1;
        gate.freed.notify_one();
    }
}

fn acquire_generation_permit() -> GenerationPermit {
    let gate = GENERATION_GATE.get_or_init(|| GenerationGate {
        active: Mutex::new(0),
        freed: Condvar::new(),
    });
    let mut active = gate.active.lock().unwrap_or_else(|p| p.into_inner());
    while *active >= MAX_CONCURRENT_GENERATIONS {
        active = gate
            .freed
            .wait(active)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
    }
    *active += 1;
    GenerationPermit
}

#[cfg(test)]
thread_local! {
    static READ_HOOK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(super) fn set_read_hook_for_test(hook: Option<Box<dyn FnOnce()>>) {
    READ_HOOK.with(|slot| *slot.borrow_mut() = hook);
}

fn run_read_hook() {
    #[cfg(test)]
    READ_HOOK.with(|slot| {
        if let Some(hook) = slot.borrow_mut().take() {
            hook();
        }
    });
}

/// Return the normalized thumbnail for the source file at
/// `source`, generating/caching it when missing or stale.
///
/// The metadata precheck is only an optimization; the actual read
/// is bounded to `MAX_SOURCE_BYTES + 1` and happens under the
/// per-stem lock AND a global generation permit, so read + hash +
/// decode concurrency stays capped. The bytes read ONCE are the
/// bytes hashed and decoded; a source that grows or changes during
/// generation can never produce a mislabeled derivative. Cached
/// derivatives are integrity-checked (full decode + exact 440×550)
/// and regenerated when corrupt/truncated/missing.
/// `None` on any failure.
pub(crate) fn ensure_card_thumbnail(dir: &Path, stem: &str, source: &Path) -> Option<PathBuf> {
    let metadata = std::fs::metadata(source).ok()?;
    if metadata.len() > MAX_SOURCE_BYTES {
        return None;
    }
    let lock = stem_lock(stem);
    let _stem_guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let _permit = acquire_generation_permit();
    // Re-stat under the permit: the file may have grown/been
    // replaced between the fast precheck and now. The bounded read
    // below is still the authoritative cap.
    let metadata = std::fs::metadata(source).ok()?;
    if metadata.len() > MAX_SOURCE_BYTES {
        return None;
    }
    run_read_hook();
    let bytes = cache::read_source_bounded(source)?;
    let source_sha256 = fingerprint(&bytes);
    if let Some(existing) = cache::existing_thumbnail(dir, stem, &source_sha256) {
        return Some(existing);
    }
    let decoded = decode_bounded(&bytes)?;
    let normalized = normalize_to_card_canvas(&decoded);
    let (encoded, ext) = encode_thumbnail(&normalized)?;
    let thumbs_dir = dir.join("thumbnails");
    std::fs::create_dir_all(&thumbs_dir).ok()?;
    let file_name = format!("{stem}-card-v{THUMB_VERSION}.{ext}");
    let destination = thumbs_dir.join(&file_name);
    cache::write_atomic(&destination, &encoded).ok()?;
    let meta = serde_json::json!({
        "version": THUMB_VERSION,
        "sourceSha256": source_sha256,
        "width": THUMB_WIDTH,
        "height": THUMB_HEIGHT,
        "file": file_name,
    });
    if cache::write_atomic(
        &cache::thumb_base(dir, stem).with_extension("json"),
        meta.to_string().as_bytes(),
    )
    .is_err()
    {
        let _ = std::fs::remove_file(&destination);
        return None;
    }
    Some(destination)
}

#[cfg(test)]
#[path = "artwork_thumb_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "artwork_thumb_safety_tests.rs"]
mod safety_tests;
