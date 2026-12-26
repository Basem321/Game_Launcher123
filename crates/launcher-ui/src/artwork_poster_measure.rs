//! Visible-content measurement and border trimming for tier 4/5 sources.
//!
//! Trims uniform dark / flat borders, then checks whether what remains is
//! mostly empty (tiny content in huge black padding, or featureless blocks)
//! or too small to stay sharp at card width. Dark-but-detailed covers pass
//! because detail is measured from local pixel variation/gradients, never
//! from mean brightness alone. Pure and network-free.

use image::imageops::FilterType;
use image::{DynamicImage, Rgba, RgbaImage};

/// Minimum visible content width in ORIGINAL pixels so the banner does not
/// have to upscale more than ~1.47x to fill the 440 px card width.
pub(crate) const MIN_CONTENT_WIDTH: u32 = 300;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ContentMeasure {
    /// `(x, y, w, h)` bounding box of non-border content in ORIGINAL pixels.
    pub content_box: (u32, u32, u32, u32),
    pub trimmed_width: u32,
    pub trimmed_height: u32,
    pub trimmed_area_ratio: f32,
    pub detailed_ratio: f32,
    pub mean_gradient: f32,
    pub usable: bool,
}

fn lum(p: &Rgba<u8>) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

/// A border row/col is flat (uniform solid color across EVERY channel, so a
/// colourful strip with only small luminance variation is never treated as a
/// border) or uniformly dark with only JPEG noise. Detailed dark art rows
/// have strong highlights/edges and fail.
fn line_is_flat_or_dark(pixels: impl Iterator<Item = Rgba<u8>>, count: u32) -> bool {
    let (mut min_c, mut max_c) = ([255u8; 3], [0u8; 3]);
    let (mut sum, mut min_l, mut max_l) = (0.0f32, 255.0f32, 0.0f32);
    let mut lums = Vec::new();
    for p in pixels {
        for c in 0..3 {
            min_c[c] = min_c[c].min(p[c]);
            max_c[c] = max_c[c].max(p[c]);
        }
        let l = lum(&p);
        min_l = min_l.min(l);
        max_l = max_l.max(l);
        sum += l;
        lums.push(l);
    }
    let mean_l = sum / count.max(1) as f32;
    let max_dev = lums
        .iter()
        .map(|l| (l - mean_l).abs())
        .fold(0.0f32, f32::max);
    let flat = (0..3).all(|c| max_c[c] - min_c[c] <= 10);
    flat || (mean_l < 32.0 && max_dev <= 16.0)
}

fn is_flat_or_dark_row(buf: &RgbaImage, y: u32) -> bool {
    line_is_flat_or_dark((0..buf.width()).map(|x| *buf.get_pixel(x, y)), buf.width())
}

fn is_flat_or_dark_col(buf: &RgbaImage, x: u32) -> bool {
    line_is_flat_or_dark(
        (0..buf.height()).map(|y| *buf.get_pixel(x, y)),
        buf.height(),
    )
}

fn detail_metrics(buf: &RgbaImage, x0: u32, y0: u32, tw: u32, th: u32) -> (f32, f32) {
    let mut detailed_blocks = 0u32;
    let mut total_blocks = 0u32;
    let block = 8u32;
    let mut by = y0;
    while by < y0 + th {
        let mut bx = x0;
        while bx < x0 + tw {
            total_blocks += 1;
            let mut min_l = 255.0f32;
            let mut max_l = 0.0f32;
            for dy in 0..block.min(y0 + th - by) {
                for dx in 0..block.min(x0 + tw - bx) {
                    let l = lum(buf.get_pixel(bx + dx, by + dy));
                    min_l = min_l.min(l);
                    max_l = max_l.max(l);
                }
            }
            if max_l - min_l >= 12.0 {
                detailed_blocks += 1;
            }
            bx += block;
        }
        by += block;
    }
    let mut grad_sum = 0.0f64;
    let mut grad_count = 0u32;
    let mut y = y0;
    while y < y0 + th {
        let mut x = x0 + 1;
        while x < x0 + tw {
            grad_sum += f64::from((lum(buf.get_pixel(x, y)) - lum(buf.get_pixel(x - 1, y))).abs());
            grad_count += 1;
            x += 2;
        }
        y += 2;
    }
    let detailed_ratio = detailed_blocks as f32 / total_blocks.max(1) as f32;
    let mean_gradient = (grad_sum / f64::from(grad_count.max(1))) as f32;
    (detailed_ratio, mean_gradient)
}

/// Measure visible content of `img`, returning content box in original pixels.
pub(crate) fn measure_visible_content(img: &DynamicImage) -> ContentMeasure {
    let (ow, oh) = (img.width().max(1), img.height().max(1));
    let scale = (512.0 / f64::from(ow.max(oh))).min(1.0);
    let sw = ((f64::from(ow) * scale).round() as u32).max(4);
    let sh = ((f64::from(oh) * scale).round() as u32).max(4);
    let small = img.resize_exact(sw, sh, FilterType::Triangle).to_rgba8();

    let mut top = 0u32;
    let mut bottom = sh;
    let mut left = 0u32;
    let mut right = sw;
    while top + 4 < bottom && is_flat_or_dark_row(&small, top) {
        top += 1;
    }
    while bottom > top + 4 && is_flat_or_dark_row(&small, bottom - 1) {
        bottom -= 1;
    }
    while left + 4 < right && is_flat_or_dark_col(&small, left) {
        left += 1;
    }
    while right > left + 4 && is_flat_or_dark_col(&small, right - 1) {
        right -= 1;
    }

    // Never trim away >75% of the frame as "borders": a minimalist image with
    // large flat color blocks is not a tiny object inside black padding.
    if u64::from(right - left) * u64::from(bottom - top) * 4 < u64::from(sw) * u64::from(sh) {
        top = 0;
        bottom = sh;
        left = 0;
        right = sw;
    }
    let tw_s = right - left;
    let th_s = bottom - top;
    let (detailed_ratio, mean_gradient) = detail_metrics(&small, left, top, tw_s, th_s);

    let to_orig_x = |x: u32| ((u64::from(x) * u64::from(ow)) / u64::from(sw)) as u32;
    let to_orig_y = |y: u32| ((u64::from(y) * u64::from(oh)) / u64::from(sh)) as u32;
    let x0 = to_orig_x(left).min(ow.saturating_sub(1));
    let y0 = to_orig_y(top).min(oh.saturating_sub(1));
    let x1 = to_orig_x(right).max(x0 + 1).min(ow);
    let y1 = to_orig_y(bottom).max(y0 + 1).min(oh);
    let (tw, th) = (x1 - x0, y1 - y0);
    let area_ratio =
        (u64::from(tw) * u64::from(th)) as f32 / (u64::from(ow) * u64::from(oh)) as f32;
    let usable = tw >= MIN_CONTENT_WIDTH
        && th >= 80
        && area_ratio >= 0.20
        && (detailed_ratio >= 0.12 || mean_gradient >= 2.5);
    ContentMeasure {
        content_box: (x0, y0, tw, th),
        trimmed_width: tw,
        trimmed_height: th,
        trimmed_area_ratio: area_ratio,
        detailed_ratio,
        mean_gradient,
        usable,
    }
}

/// Dominant color from non-near-black pixels of a region (`(x,y,w,h)`).
pub(crate) fn dominant_color_in(img: &DynamicImage, region: (u32, u32, u32, u32)) -> [u8; 3] {
    let rgba = img.to_rgba8();
    let (x0, y0, w, h) = region;
    let x1 = (x0 + w).min(rgba.width());
    let y1 = (y0 + h).min(rgba.height());
    let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
    let step_y = ((y1 - y0.min(y1)) / 64).max(1);
    let step_x = ((x1 - x0.min(x1)) / 96).max(1);
    let mut y = y0.min(y1);
    while y < y1 {
        let mut x = x0.min(x1);
        while x < x1 {
            let p = rgba.get_pixel(x, y);
            if lum(p) >= 16.0 {
                r += u64::from(p[0]);
                g += u64::from(p[1]);
                b += u64::from(p[2]);
                n += 1;
            }
            x += step_x;
        }
        y += step_y;
    }
    if n == 0 {
        return [72, 84, 120];
    }
    [(r / n) as u8, (g / n) as u8, (b / n) as u8]
}

pub(crate) fn rgb_to_hsl([r, g, b]: [u8; 3]) -> (f32, f32, f32) {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) / 2.0;
    if (max - min).abs() < 1e-5 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - rf).abs() < 1e-5 {
        (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() < 1e-5 {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        return p + (q - p) * 6.0 * t;
    }
    if t < 0.5 {
        return q;
    }
    if t < 2.0 / 3.0 {
        return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
    }
    p
}

pub(crate) fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0);
    if s <= 1e-4 {
        let v = (l.clamp(0.0, 1.0) * 255.0).round() as u8;
        return [v, v, v];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    [
        (hue_to_rgb(p, q, h + 1.0 / 3.0).clamp(0.0, 1.0) * 255.0).round() as u8,
        (hue_to_rgb(p, q, h).clamp(0.0, 1.0) * 255.0).round() as u8,
        (hue_to_rgb(p, q, h - 1.0 / 3.0).clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// Lift a too-dark dominant color to a readable level (HSL lightness >= 0.30)
/// and guarantee saturation is visible so the gradient is never near-black.
pub(crate) fn lift_dominant_color(color: [u8; 3]) -> [u8; 3] {
    let (h, s, l) = rgb_to_hsl(color);
    let lifted_l = l.clamp(0.30, 0.62);
    let lifted_s = s.clamp(0.28, 0.85);
    hsl_to_rgb(h, lifted_s, lifted_l)
}

pub(crate) fn hex_color(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

pub(crate) fn color_from_hex(hex: &str) -> Option<[u8; 3]> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some([r, g, b])
}
