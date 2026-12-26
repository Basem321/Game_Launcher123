//! Shared offline helpers for the poster pipeline tests (no network).

use crate::artwork_poster::PosterRequest;
use crate::artwork_queue::RetryKind;
use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};
use radial_media::models::MediaResult;
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) fn test_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("radial-poster-{tag}-{}-{seq}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(crate) fn media() -> MediaResult {
    serde_json::from_str("{}").expect("default media")
}

fn png(img: &DynamicImage) -> Vec<u8> {
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .unwrap();
    out
}

/// Strong per-pixel variation (>= 512 bytes, detailed content) so measurement
/// sees real detail and the image survives the magic-byte minimum size.
pub(crate) fn textured(w: u32, h: u32, base: [u8; 3]) -> Vec<u8> {
    let mut buf = ImageBuffer::from_pixel(w, h, Rgba([base[0], base[1], base[2], 255]));
    for y in 0..h {
        for x in 0..w {
            let t = ((x * 7 + y * 13) % 64) as u8;
            let c = |v: u8| v.saturating_add(t);
            buf.put_pixel(x, y, Rgba([c(base[0]), c(base[1]), c(base[2]), 255]));
        }
    }
    png(&DynamicImage::ImageRgba8(buf))
}

pub(crate) fn portrait_bytes() -> Vec<u8> {
    textured(600, 900, [40, 70, 140])
}

/// Left half green / right half blue with shade variation on every pixel:
/// no flat border may be trimmed and both edges must stay sharp.
pub(crate) fn banner_bytes() -> Vec<u8> {
    let (w, h) = (460u32, 215u32);
    let mut buf = ImageBuffer::from_pixel(w, h, Rgba([20, 220, 40, 255]));
    for y in 0..h {
        for x in 0..w {
            let shade = ((x * 7 + y * 13) % 19) as u8;
            if x < 230 {
                buf.put_pixel(x, y, Rgba([20 + shade, 200, 40 + shade, 255]));
            } else {
                buf.put_pixel(x, y, Rgba([30 + shade, 60 + shade, 210, 255]));
            }
        }
    }
    png(&DynamicImage::ImageRgba8(buf))
}

pub(crate) fn logo_bytes() -> Vec<u8> {
    let mut buf = ImageBuffer::from_pixel(300, 100, Rgba([0u8, 0, 0, 0]));
    for y in 25..75 {
        for x in 40..260 {
            let s = ((x * 5 + y * 3) % 55) as u8;
            buf.put_pixel(x, y, Rgba([190 + s, 210 + s / 2, 235, 255]));
        }
    }
    png(&DynamicImage::ImageRgba8(buf))
}

pub(crate) fn dark_empty_bytes() -> Vec<u8> {
    let mut buf = ImageBuffer::from_pixel(800, 400, Rgba([3u8, 3, 4, 255]));
    for y in 0..6 {
        for x in 0..6 {
            buf.put_pixel(x, y, Rgba([18, 18, 22, 255]));
        }
    }
    png(&DynamicImage::ImageRgba8(buf))
}

pub(crate) fn fetch_from(
    map: HashMap<String, Vec<u8>>,
) -> impl FnMut(&str) -> Result<Vec<u8>, RetryKind> {
    move |url: &str| map.get(url).cloned().ok_or(RetryKind::NotFound)
}

pub(crate) fn own_request<'a>(
    dir: &'a Path,
    stem: &'a str,
    key: &'a str,
    media: &'a MediaResult,
    app_id: &'a str,
) -> PosterRequest<'a> {
    PosterRequest {
        dir,
        stem,
        own_match_key: key,
        own_steam_app_id: app_id,
        own_media: media,
        browse_own: None,
        base: None,
        manual_art: None,
        own_banner: None,
        icon_png: None,
        theme_color: [225, 29, 72],
        upgrade: false,
        recheck: false,
    }
}

pub(crate) fn thumb_rgba(path: &str) -> image::RgbaImage {
    let img = image::load_from_memory(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(
        (img.width(), img.height()),
        (440, 660),
        "card derivative is 2:3"
    );
    img.to_rgba8()
}
