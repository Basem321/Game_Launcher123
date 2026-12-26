//! Normalized 2:3 card derivatives (440x660) with strict resource limits.
//! Originals are preserved; thumbnails are content-addressed by fingerprint
//! and transformation version, written atomically (tmp+rename). When a new
//! thumbnail cannot be generated, the previous valid thumbnail is kept.

use image::{DynamicImage, ImageFormat, ImageReader};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

#[path = "artwork_thumb_cache.rs"]
mod cache;
#[path = "artwork_thumb_fit.rs"]
mod fit;
pub(crate) use fit::is_landscape_ratio;

pub(crate) const THUMB_WIDTH: u32 = 440;
pub(crate) const THUMB_HEIGHT: u32 = 660;
pub(crate) const THUMB_VERSION: u32 = 7;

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
pub(crate) fn decode_bounded(bytes: &[u8]) -> Option<DynamicImage> {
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

fn normalize_to_card_canvas(source: &DynamicImage) -> DynamicImage {
    fit::normalize_to_card_canvas(source, THUMB_WIDTH, THUMB_HEIGHT)
}

fn render_tiered_canvas(
    decoded: &DynamicImage,
    sidecar: Option<&super::cache::ArtworkSidecar>,
    logo_img: Option<&DynamicImage>,
) -> DynamicImage {
    use crate::artwork_poster_compose as compose;
    let Some(s) = sidecar else {
        return normalize_to_card_canvas(decoded);
    };
    let dom = s.dominant_color.as_str();
    let dom_rgb = crate::artwork_poster_measure::color_from_hex(dom);
    match s.tier {
        4 => match logo_img {
            Some(logo) => {
                compose::compose_hero_logo_poster(decoded, logo, THUMB_WIDTH, THUMB_HEIGHT)
            }
            None => compose::compose_banner_poster(decoded, THUMB_WIDTH, THUMB_HEIGHT, dom_rgb),
        },
        5 => compose::compose_banner_poster(decoded, THUMB_WIDTH, THUMB_HEIGHT, dom_rgb),
        6 => {
            let icon = (s.origin != "no-icon").then_some(decoded);
            compose::compose_icon_poster(
                icon,
                dom_rgb.unwrap_or([225, 29, 72]),
                THUMB_WIDTH,
                THUMB_HEIGHT,
            )
        }
        2 | 3 => compose::cover_fill(decoded, THUMB_WIDTH, THUMB_HEIGHT),
        1 if s.manual => normalize_to_card_canvas(decoded),
        _ if s.provider == "Recovered" && s.is_landscape => {
            compose::compose_banner_poster(decoded, THUMB_WIDTH, THUMB_HEIGHT, dom_rgb)
        }
        _ => normalize_to_card_canvas(decoded),
    }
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
        return cache::previous_valid_thumbnail(dir, stem);
    }
    let lock = stem_lock(stem);
    let _stem_guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let _permit = acquire_generation_permit();
    let metadata = std::fs::metadata(source).ok()?;
    if metadata.len() > MAX_SOURCE_BYTES {
        return cache::previous_valid_thumbnail(dir, stem);
    }
    run_read_hook();
    let Some(bytes) = cache::read_source_bounded(source) else {
        return cache::previous_valid_thumbnail(dir, stem);
    };
    let sidecar = super::cache::read_sidecar(dir, stem);
    let mut hash_bytes = bytes.clone();
    let mut logo_img = None;
    if let Some(s) = sidecar.as_ref().filter(|s| s.tier == 4) {
        if !s.logo_file.is_empty() && s.logo_file != s.original_file {
            if let Some(logo_bytes) = cache::read_source_bounded(&dir.join(&s.logo_file)) {
                logo_img = decode_bounded(&logo_bytes);
                if logo_img.is_some() {
                    hash_bytes.extend_from_slice(&logo_bytes);
                }
            }
        }
    }
    let source_sha256 = fingerprint(&hash_bytes);
    if let Some(existing) = cache::existing_thumbnail(dir, stem, &source_sha256) {
        return Some(existing);
    }
    let built = (|| {
        let decoded = decode_bounded(&bytes)?;
        let normalized = render_tiered_canvas(&decoded, sidecar.as_ref(), logo_img.as_ref());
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
            return None;
        }
        Some(destination)
    })();
    // Keep the previous thumbnail on disk and served until the new one exists.
    built.or_else(|| cache::previous_valid_thumbnail(dir, stem))
}

#[cfg(test)]
#[path = "artwork_thumb_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "artwork_thumb_safety_tests.rs"]
mod safety_tests;
