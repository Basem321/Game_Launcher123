use super::*;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; 64];
    bytes[..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    bytes[8..12].copy_from_slice(&13u32.to_be_bytes());
    bytes[12..16].copy_from_slice(b"IHDR");
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    bytes
}

fn jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08];
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&[0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01]);
    bytes.extend_from_slice(&[0xff, 0xd9]);
    bytes
}

fn webp_vp8x(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; 40];
    bytes[..4].copy_from_slice(b"RIFF");
    bytes[8..12].copy_from_slice(b"WEBP");
    bytes[12..16].copy_from_slice(b"VP8X");
    let w = (width - 1).to_le_bytes();
    let h = (height - 1).to_le_bytes();
    bytes[24..27].copy_from_slice(&w[..3]);
    bytes[27..30].copy_from_slice(&h[..3]);
    bytes
}

#[test]
fn parses_png_jpeg_gif_and_webp_dimensions() {
    assert_eq!(image_dimensions(&png(1920, 1080)), Some((1920, 1080)));
    assert_eq!(image_dimensions(&jpeg(1280, 720)), Some((1280, 720)));
    let mut gif = b"GIF89a".to_vec();
    gif.extend_from_slice(&600u16.to_le_bytes());
    gif.extend_from_slice(&900u16.to_le_bytes());
    assert_eq!(image_dimensions(&gif), Some((600, 900)));
    assert_eq!(image_dimensions(&webp_vp8x(1600, 900)), Some((1600, 900)));
}

#[test]
fn rejects_truncated_or_unknown_headers() {
    assert_eq!(image_dimensions(b"not-an-image"), None);
    assert_eq!(
        image_dimensions(&[0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04]),
        None
    );
    assert_eq!(image_dimensions(&png(0, 0)), None);
}

#[test]
fn wide_rule_requires_width_and_ratio() {
    assert!(is_wide_dimensions(1920, 1080));
    assert!(is_wide_dimensions(1280, 720));
    assert!(is_wide_dimensions(1280, 960)); // 4:3 exactly 1.333
    assert!(!is_wide_dimensions(1280, 986)); // just below 1.3
    assert!(!is_wide_dimensions(1024, 576)); // too narrow
    assert!(!is_wide_dimensions(600, 900)); // portrait
    assert!(!is_wide_dimensions(1920, 0));
}
