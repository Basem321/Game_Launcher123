use super::*;
use image::{DynamicImage, ImageBuffer, Rgba};

fn source_bytes(width: u32, height: u32, color: [u8; 4], format: ImageFormat) -> Vec<u8> {
    let img = DynamicImage::ImageRgba8(ImageBuffer::from_pixel(width, height, Rgba(color)));
    let mut bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut bytes), format).unwrap();
    bytes
}

fn test_dir(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "radiallauncher-thumb-{tag}-{}-{seq}",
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

#[test]
fn derivatives_are_exact_card_size_for_all_source_ratios() {
    let cases: [(&str, u32, u32, ImageFormat); 5] = [
        ("portrait23", 300, 450, ImageFormat::Jpeg),
        ("portrait45", 440, 550, ImageFormat::Jpeg),
        ("landscape32", 900, 600, ImageFormat::Png),
        ("landscape169", 1280, 720, ImageFormat::Jpeg),
        ("square", 500, 500, ImageFormat::Png),
    ];
    for (stem, w, h, format) in cases {
        let dir = test_dir(stem);
        let source = dir.join(format!("{stem}.src"));
        let original = source_bytes(w, h, [200, 40, 60, 255], format);
        std::fs::write(&source, &original).unwrap();

        let thumb = ensure_card_thumbnail(&dir, stem, &source)
            .unwrap_or_else(|| panic!("{stem} thumbnail generated"));
        assert_eq!(
            thumb_dimensions(&thumb),
            (THUMB_WIDTH, THUMB_HEIGHT),
            "{stem}"
        );
        assert!(
            thumb.starts_with(dir.join("thumbnails")),
            "{stem} in thumbs dir"
        );
        // Original preserved byte-for-byte.
        assert_eq!(
            std::fs::read(&source).unwrap(),
            original,
            "{stem} original intact"
        );

        // Cache reuse: second call returns the same file without
        // rewriting it (bytes unchanged).
        let first_bytes = std::fs::read(&thumb).unwrap();
        let again = ensure_card_thumbnail(&dir, stem, &source).unwrap();
        assert_eq!(again, thumb);
        assert_eq!(std::fs::read(&thumb).unwrap(), first_bytes, "{stem} reused");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn small_sources_fill_canvas_and_transparency_survives() {
    let dir = test_dir("small");
    let source = dir.join("small.src");
    // 80x100 solid red, scaled to fill the full 440x550 card with no blur.
    std::fs::write(
        &source,
        source_bytes(80, 100, [220, 30, 30, 255], ImageFormat::Png),
    )
    .unwrap();
    let thumb = ensure_card_thumbnail(&dir, "small", &source).unwrap();
    let img = image::load_from_memory(&std::fs::read(&thumb).unwrap())
        .unwrap()
        .to_rgba8();
    for (x, y) in [(220, 275), (4, 4), (435, 4), (4, 545), (435, 545)] {
        let px = img.get_pixel(x, y);
        assert!(
            px[0] > 180 && px[1] < 90,
            "full canvas filled with foreground at ({x},{y}), got {px:?}"
        );
    }

    // Half-transparent source: generation succeeds, canvas exact.
    let mut half = ImageBuffer::new(120, 120);
    for y in 0..120 {
        for x in 0..120 {
            half.put_pixel(x, y, Rgba([30, 120, 220, if x < 60 { 255 } else { 0 }]));
        }
    }
    let transparent = dir.join("alpha.src");
    let mut bytes = Vec::new();
    DynamicImage::ImageRgba8(half)
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    std::fs::write(&transparent, bytes).unwrap();
    let thumb = ensure_card_thumbnail(&dir, "alpha", &transparent).unwrap();
    assert_eq!(thumb_dimensions(&thumb), (THUMB_WIDTH, THUMB_HEIGHT));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn source_change_regenerates_and_corrupt_source_is_none() {
    let dir = test_dir("regen");
    let source = dir.join("game.src");
    std::fs::write(
        &source,
        source_bytes(200, 300, [255, 0, 0, 255], ImageFormat::Png),
    )
    .unwrap();
    let first = ensure_card_thumbnail(&dir, "game", &source).unwrap();
    let first_bytes = std::fs::read(&first).unwrap();

    std::fs::write(
        &source,
        source_bytes(200, 300, [0, 0, 255, 255], ImageFormat::Png),
    )
    .unwrap();
    let second = ensure_card_thumbnail(&dir, "game", &source).unwrap();
    assert_eq!(second, first);
    assert_ne!(
        std::fs::read(&second).unwrap(),
        first_bytes,
        "changed source must regenerate the derivative"
    );

    let corrupt = dir.join("bad.src");
    std::fs::write(&corrupt, b"not an image at all").unwrap();
    assert!(ensure_card_thumbnail(&dir, "bad", &corrupt).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn normalize_fills_canvas_preserving_aspect_without_blur() {
    // Portrait 2:3 source with a horizontal stripe across the top half:
    // cover-fit fills all 440x550 edges without blur bars or stretching.
    let mut src_buf = ImageBuffer::from_pixel(600, 900, Rgba([20, 40, 200, 255]));
    for y in 0..450 {
        for x in 0..600 {
            src_buf.put_pixel(x, y, Rgba([210, 40, 40, 255]));
        }
    }
    let src = DynamicImage::ImageRgba8(src_buf);
    let canvas = normalize_to_card_canvas(&src).to_rgba8();
    assert_eq!((canvas.width(), canvas.height()), (440, 660));
    let top_left = canvas.get_pixel(4, 10);
    let top_right = canvas.get_pixel(435, 10);
    let bottom = canvas.get_pixel(220, 645);
    assert!(
        top_left[0] > 170 && top_left[2] < 100,
        "top-left edge filled with red foreground: {top_left:?}"
    );
    assert!(
        top_right[0] > 170 && top_right[2] < 100,
        "top-right edge filled with red foreground: {top_right:?}"
    );
    assert!(
        bottom[2] > 170 && bottom[0] < 100,
        "bottom edge filled with blue foreground: {bottom:?}"
    );
}

#[test]
fn landscape_banner_uses_sharp_banner_and_lifted_gradient_without_blur() {
    // Wide 460x215 banner with textured detail: left half green, right half blue.
    // Sharp-banner layout puts intact green left / blue right edge-to-edge at top,
    // and a lifted non-black dominant-color gradient below (no blurred bars).
    let mut src_buf = ImageBuffer::from_pixel(460, 215, Rgba([20, 220, 40, 255]));
    for y in 0..215 {
        for x in 0..460 {
            let shade = ((x * 7 + y * 13) % 19) as u8;
            if x < 230 {
                src_buf.put_pixel(x, y, Rgba([20 + shade, 200, 40 + shade, 255]));
            } else {
                src_buf.put_pixel(x, y, Rgba([30 + shade, 60 + shade, 210, 255]));
            }
        }
    }
    let canvas = normalize_to_card_canvas(&DynamicImage::ImageRgba8(src_buf)).to_rgba8();
    assert_eq!((canvas.width(), canvas.height()), (440, 660));
    let left_fg = canvas.get_pixel(24, 60);
    let right_fg = canvas.get_pixel(416, 60);
    assert!(
        left_fg[1] > 150 && left_fg[0] < 90,
        "left banner sharp: {left_fg:?}"
    );
    assert!(
        right_fg[2] > 170 && right_fg[0] < 90,
        "right banner sharp: {right_fg:?}"
    );
    // Bottom gradient lifted from dominant color (never near-black obsidian).
    let bottom = canvas.get_pixel(220, 640);
    let max_c = bottom[0].max(bottom[1]).max(bottom[2]);
    assert!(
        max_c >= 90,
        "dominant gradient lifted and readable, not black: {bottom:?}"
    );
}

#[test]
fn same_size_content_change_regenerates_via_fingerprint() {
    let dir = test_dir("fingerprint");
    let source = dir.join("game.src");
    let red = source_bytes(200, 300, [255, 0, 0, 255], ImageFormat::Png);
    std::fs::write(&source, &red).unwrap();
    let first = ensure_card_thumbnail(&dir, "game", &source).unwrap();
    let first_bytes = std::fs::read(&first).unwrap();

    // Same byte LENGTH, different pixels: size+mtime alone could
    // miss this; the content hash must catch it.
    let mut blue = source_bytes(200, 300, [0, 0, 255, 255], ImageFormat::Png);
    if blue.len() < red.len() {
        blue.resize(red.len(), 0);
    }
    assert_eq!(
        blue.len(),
        red.len(),
        "test requires equal-length solid-color PNGs ({} vs {})",
        blue.len(),
        red.len()
    );
    std::fs::write(&source, &blue).unwrap();
    let second = ensure_card_thumbnail(&dir, "game", &source).unwrap();
    assert_eq!(second, first);
    assert_ne!(
        std::fs::read(&second).unwrap(),
        first_bytes,
        "equal-size content change must regenerate"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn concurrent_generation_same_source_is_consistent() {
    let dir = test_dir("concurrent");
    let source = dir.join("game.src");
    std::fs::write(
        &source,
        source_bytes(600, 400, [90, 60, 200, 255], ImageFormat::Jpeg),
    )
    .unwrap();
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let dir = dir.clone();
            let source = source.clone();
            std::thread::spawn(move || ensure_card_thumbnail(&dir, "game", &source))
        })
        .collect();
    let mut results = Vec::new();
    for t in threads {
        results.push(t.join().unwrap().expect("thumbnail generated"));
    }
    assert!(
        results.windows(2).all(|w| w[0] == w[1]),
        "one shared derivative"
    );
    assert_eq!(thumb_dimensions(&results[0]), (THUMB_WIDTH, THUMB_HEIGHT));
    let _ = std::fs::remove_dir_all(&dir);
}
