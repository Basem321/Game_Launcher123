//! Pure image-dimension parsing for artwork validation (PNG, JPEG, GIF,
//! WebP). No external decoder: only the header bytes needed to accept or
//! reject a wide hero asset (width >= 1280 and aspect ratio >= 1.3).

/// Returns `(width, height)` from a raster image header, if recognized.
pub(crate) fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 10 {
        return None;
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return png_dimensions(bytes);
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return jpeg_dimensions(bytes);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        let width = u32::from(u16::from_le_bytes([bytes[6], bytes[7]]));
        let height = u32::from(u16::from_le_bytes([bytes[8], bytes[9]]));
        return (width > 0 && height > 0).then_some((width, height));
    }
    if bytes.len() >= 16 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return webp_dimensions(bytes);
    }
    None
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    (width > 0 && height > 0).then_some((width, height))
}

fn webp_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    match &bytes[12..16] {
        b"VP8X" => {
            if bytes.len() < 30 {
                return None;
            }
            let width = 1 + u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0]);
            let height = 1 + u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0]);
            (width > 0 && height > 0).then_some((width, height))
        }
        b"VP8L" => {
            if bytes.len() < 25 || bytes[20] != 0x2f {
                return None;
            }
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let width = (bits & 0x3fff) + 1;
            let height = ((bits >> 14) & 0x3fff) + 1;
            Some((width, height))
        }
        b"VP8 " => {
            if bytes.len() < 30 {
                return None;
            }
            let width = u32::from_le_bytes([bytes[26], bytes[27], 0, 0]) & 0x3fff;
            let height = u32::from_le_bytes([bytes[28], bytes[29], 0, 0]) & 0x3fff;
            (width > 0 && height > 0).then_some((width, height))
        }
        _ => None,
    }
}

fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut index = 2usize;
    while index + 3 < bytes.len() {
        if bytes[index] != 0xff {
            index += 1;
            continue;
        }
        let marker = bytes[index + 1];
        index += 2;
        // Standalone markers and byte stuffing carry no length.
        if marker == 0xff || marker == 0x00 || (0xd0..=0xd9).contains(&marker) || marker == 0x01 {
            continue;
        }
        if marker == 0xda || marker == 0xd9 {
            return None;
        }
        let length = usize::from(u16::from_be_bytes([bytes[index], bytes[index + 1]]));
        if length < 2 || index + length > bytes.len() {
            return None;
        }
        let is_sof = matches!(
            marker,
            0xc0 | 0xc1
                | 0xc2
                | 0xc3
                | 0xc5
                | 0xc6
                | 0xc7
                | 0xc9
                | 0xca
                | 0xcb
                | 0xcd
                | 0xce
                | 0xcf
        );
        if is_sof {
            if length < 7 {
                return None;
            }
            let height = u32::from(u16::from_be_bytes([bytes[index + 3], bytes[index + 4]]));
            let width = u32::from(u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]));
            return (width > 0 && height > 0).then_some((width, height));
        }
        index += length;
    }
    None
}

/// A wide hero asset must be at least 1280px wide with an aspect ratio of
/// at least 1.3 (4:3 or wider; 16:9 preferred).
pub(crate) fn is_wide_dimensions(width: u32, height: u32) -> bool {
    height > 0 && width >= 1280 && u64::from(width) * 10 >= u64::from(height) * 13
}

#[cfg(test)]
#[path = "artwork_dims_tests.rs"]
mod tests;
