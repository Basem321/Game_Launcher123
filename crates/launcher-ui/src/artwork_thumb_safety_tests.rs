//! Adversarial image-safety tests for the thumbnail pipeline:
//! crafted headers claiming extreme dimensions must be rejected
//! before any large allocation.

use super::*;
use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};
use std::io::Cursor;

fn source_bytes(w: u32, h: u32, color: [u8; 4], format: ImageFormat) -> Vec<u8> {
    let img = DynamicImage::ImageRgba8(ImageBuffer::from_pixel(w, h, Rgba(color)));
    let mut bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut bytes), format).unwrap();
    bytes
}

fn test_dir(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "radiallauncher-thumb-safety-{tag}-{}-{seq}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn thumb_dimensions(path: &Path) -> (u32, u32) {
    let bytes = std::fs::read(path).unwrap();
    let img = image::load_from_memory(&bytes).unwrap();
    (img.width(), img.height())
}

fn crc32_png(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}

/// Minimal PNG signature + IHDR claiming `width`×`height` (no
/// pixel data): dimension/pixel limits must reject from the
/// header alone, without allocating the claimed image.
fn png_header(width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(b"IHDR");
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(&ihdr);
    out.extend_from_slice(&crc32_png(&ihdr).to_be_bytes());
    out
}

#[test]
fn oversized_header_dimensions_are_rejected_without_decode() {
    let dir = test_dir("bomb");
    let cases: [(&str, u32, u32); 5] = [
        ("tall", 1, 100_000),
        ("wide", 100_000, 1),
        ("overdim", 16_385, 10),
        ("overpixel", 16_384, 3_000), // 49M pixels > 40M cap
        ("overflow", u32::MAX, 2),
    ];
    for (stem, w, h) in cases {
        let source = dir.join(format!("{stem}.src"));
        std::fs::write(&source, png_header(w, h)).unwrap();
        assert!(
            ensure_card_thumbnail(&dir, stem, &source).is_none(),
            "{stem} {w}x{h} must be rejected from its header"
        );
    }
    // One pixel under the cap by header is still rejected later
    // at decode (no pixel data) — safely, without panic.
    let source = dir.join("trunc.src");
    std::fs::write(&source, png_header(100, 100)).unwrap();
    assert!(ensure_card_thumbnail(&dir, "trunc", &source).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn malformed_oversized_and_unsupported_inputs_fail_safely() {
    let dir = test_dir("malformed");
    // Oversized byte length (valid PNG prefix, then padding):
    // rejected by the byte cap before any decode attempt.
    let mut oversized = source_bytes(10, 10, [1, 2, 3, 255], ImageFormat::Png);
    oversized.resize((MAX_SOURCE_BYTES + 1) as usize, 0);
    let big = dir.join("big.src");
    std::fs::write(&big, &oversized).unwrap();
    assert!(ensure_card_thumbnail(&dir, "big", &big).is_none());

    // Truncated JPEG.
    let mut jpeg = source_bytes(120, 90, [10, 200, 10, 255], ImageFormat::Jpeg);
    jpeg.truncate(jpeg.len() / 2);
    let trunc = dir.join("truncjpg.src");
    std::fs::write(&trunc, &jpeg).unwrap();
    assert!(ensure_card_thumbnail(&dir, "truncjpg", &trunc).is_none());

    // Unsupported format (BMP magic): rejected explicitly even
    // though the decoder library could read it.
    let mut bmp = Vec::new();
    bmp.extend_from_slice(b"BM");
    bmp.resize(128, 0);
    let bmp_path = dir.join("img.bmp");
    std::fs::write(&bmp_path, &bmp).unwrap();
    assert!(ensure_card_thumbnail(&dir, "bmp", &bmp_path).is_none());

    // GIF: first frame is used (documented existing behaviour).
    let gif_path = dir.join("anim.gif");
    {
        let frame =
            DynamicImage::ImageRgba8(ImageBuffer::from_pixel(120, 80, Rgba([40, 80, 200, 255])));
        let mut bytes = Vec::new();
        frame
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Gif)
            .unwrap();
        std::fs::write(&gif_path, bytes).unwrap();
    }
    let thumb = ensure_card_thumbnail(&dir, "gif", &gif_path).unwrap();
    assert_eq!(thumb_dimensions(&thumb), (THUMB_WIDTH, THUMB_HEIGHT));
    let _ = std::fs::remove_dir_all(&dir);
}
