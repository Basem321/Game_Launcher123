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

/// A source that grows between the metadata precheck and the real
/// read must be rejected by the bounded reader — never fully read,
/// hashed, or decoded.
#[test]
fn growing_source_during_read_is_bounded_and_rejected() {
    use std::io::Write;
    let dir = test_dir("grow");
    let source = dir.join("grow.src");
    let initial = source_bytes(120, 90, [20, 120, 200, 255], ImageFormat::Png);
    std::fs::write(&source, &initial).unwrap();
    let initial_len = initial.len() as u64;
    let hook_path = source.clone();
    set_read_hook_for_test(Some(Box::new(move || {
        let padding = vec![0u8; (MAX_SOURCE_BYTES + 1 - initial_len) as usize];
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&hook_path)
            .unwrap();
        file.write_all(&padding).unwrap();
    })));
    assert!(
        ensure_card_thumbnail(&dir, "grow", &source).is_none(),
        "growth past the cap must fail closed"
    );
    assert!(std::fs::metadata(&source).unwrap().len() > MAX_SOURCE_BYTES);
    let _ = std::fs::remove_dir_all(&dir);
}

fn overwrite_image(path: &Path, width: u32, height: u32) {
    let img =
        DynamicImage::ImageRgba8(ImageBuffer::from_pixel(width, height, Rgba([1, 2, 3, 255])));
    let mut bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn meta_path(dir: &Path, stem: &str) -> PathBuf {
    super::cache::thumb_base(dir, stem).with_extension("json")
}

#[test]
fn corrupt_truncated_missing_and_wrong_size_derivatives_regenerate() {
    let dir = test_dir("derivative");
    let source = dir.join("game.src");
    std::fs::write(
        &source,
        source_bytes(300, 450, [180, 60, 200, 255], ImageFormat::Jpeg),
    )
    .unwrap();
    let thumb = ensure_card_thumbnail(&dir, "game", &source).unwrap();
    assert_eq!(thumb_dimensions(&thumb), (THUMB_WIDTH, THUMB_HEIGHT));

    // Corrupt/truncated derivative: rejected and regenerated.
    std::fs::write(&thumb, b"not a complete image").unwrap();
    let regenerated = ensure_card_thumbnail(&dir, "game", &source).unwrap();
    assert_eq!(regenerated, thumb);
    assert_eq!(thumb_dimensions(&regenerated), (THUMB_WIDTH, THUMB_HEIGHT));

    // Valid image, wrong dimensions: rejected and regenerated.
    overwrite_image(&thumb, 220, 275);
    let regenerated = ensure_card_thumbnail(&dir, "game", &source).unwrap();
    assert_eq!(thumb_dimensions(&regenerated), (THUMB_WIDTH, THUMB_HEIGHT));

    // Missing derivative file: metadata alone can never serve it.
    std::fs::remove_file(&thumb).unwrap();
    let regenerated = ensure_card_thumbnail(&dir, "game", &source).unwrap();
    assert!(regenerated.is_file());
    assert_eq!(thumb_dimensions(&regenerated), (THUMB_WIDTH, THUMB_HEIGHT));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn metadata_must_name_the_exact_derivative_file() {
    let dir = test_dir("meta");
    let source = dir.join("game.src");
    std::fs::write(
        &source,
        source_bytes(200, 300, [40, 200, 80, 255], ImageFormat::Png),
    )
    .unwrap();
    let thumb = ensure_card_thumbnail(&dir, "game", &source).unwrap();
    let meta = meta_path(&dir, "game");
    let mut value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&meta).unwrap()).unwrap();
    assert!(
        value.get("file").and_then(|v| v.as_str()).is_some(),
        "new metadata records the exact derivative file"
    );

    // A legacy record without `file` cannot guess by extension.
    value.as_object_mut().unwrap().remove("file");
    std::fs::write(&meta, value.to_string()).unwrap();
    let regenerated = ensure_card_thumbnail(&dir, "game", &source).unwrap();
    assert_eq!(regenerated, thumb);
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&meta).unwrap()).unwrap();
    assert!(value.get("file").is_some(), "metadata rewritten with file");

    // Path traversal in metadata must never resolve outside.
    let outside = dir.parent().unwrap().join("outside-derivative.png");
    overwrite_image(&outside, 440, 550);
    let mut value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&meta).unwrap()).unwrap();
    value["file"] = serde_json::json!("../outside-derivative.png");
    std::fs::write(&meta, value.to_string()).unwrap();
    let regenerated = ensure_card_thumbnail(&dir, "game", &source).unwrap();
    assert_eq!(regenerated, thumb);
    assert!(outside.is_file(), "outside file never touched");
    let _ = std::fs::remove_file(&outside);
    let _ = std::fs::remove_dir_all(&dir);
}
