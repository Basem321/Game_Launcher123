//! Smart card-canvas composition for `artwork_thumb.rs`.
//!
//! Portrait and near-square artwork (`w / h <= 1.15`) cover-fills the
//! 2:3 card frame cleanly. Wide landscape banners (`w / h > 1.15`, e.g.
//! Steam `460×215` `header.jpg` or `16:9` art) are never sliced: a
//! static blurred/darkened cover fill with an obsidian vignette sits
//! behind the centered, fully contained foreground image.

use image::imageops::{self, FilterType};
use image::{DynamicImage, Rgba, RgbaImage};

pub(crate) const LANDSCAPE_RATIO_THRESHOLD: f64 = 1.15;

pub(crate) fn is_landscape_ratio(width: u32, height: u32) -> bool {
    height > 0 && (f64::from(width) / f64::from(height)) > LANDSCAPE_RATIO_THRESHOLD
}

/// Composite `source` onto a `target_w × target_h` RGBA canvas without
/// slicing off title text on wide landscape banners.
pub(super) fn normalize_to_card_canvas(
    source: &DynamicImage,
    target_w: u32,
    target_h: u32,
) -> DynamicImage {
    let (sw, sh) = (source.width(), source.height());
    if sw == 0 || sh == 0 {
        return DynamicImage::new_rgba8(target_w, target_h);
    }
    if !is_landscape_ratio(sw, sh) {
        return cover_fill(source, target_w, target_h);
    }
    let mut canvas = blurred_obsidian_backdrop(source, target_w, target_h);
    // Keep a small breathing margin around contained landscape logos/banners.
    let pad = (target_w as f64 * 0.03).round() as u32;
    let max_w = target_w.saturating_sub(pad * 2).max(1);
    let max_h = target_h.saturating_sub(pad * 2).max(1);
    let contain_scale = (f64::from(max_w) / f64::from(sw)).min(f64::from(max_h) / f64::from(sh));
    let fg_w = ((f64::from(sw) * contain_scale).round() as u32).clamp(1, max_w);
    let fg_h = ((f64::from(sh) * contain_scale).round() as u32).clamp(1, max_h);
    let fg = source
        .resize_exact(fg_w, fg_h, FilterType::Lanczos3)
        .to_rgba8();
    let ox = i64::from((target_w - fg_w) / 2);
    let oy = i64::from((target_h - fg_h) / 2);
    imageops::overlay(&mut canvas, &fg, ox, oy);
    DynamicImage::ImageRgba8(canvas)
}

fn cover_fill(source: &DynamicImage, target_w: u32, target_h: u32) -> DynamicImage {
    let (sw, sh) = (source.width(), source.height());
    let cover_scale =
        (f64::from(target_w) / f64::from(sw)).max(f64::from(target_h) / f64::from(sh));
    let scaled_w = ((f64::from(sw) * cover_scale).round() as u32).max(target_w);
    let scaled_h = ((f64::from(sh) * cover_scale).round() as u32).max(target_h);
    let resized = if scaled_w == sw && scaled_h == sh {
        source.to_rgba8()
    } else {
        source
            .resize_exact(scaled_w, scaled_h, FilterType::Lanczos3)
            .to_rgba8()
    };
    let crop_x = (scaled_w - target_w) / 2;
    let crop_y = (scaled_h - target_h) / 2;
    let cropped = imageops::crop_imm(&resized, crop_x, crop_y, target_w, target_h).to_image();
    let mut canvas = RgbaImage::from_pixel(target_w, target_h, Rgba([13, 16, 22, 255]));
    imageops::overlay(&mut canvas, &cropped, 0, 0);
    DynamicImage::ImageRgba8(canvas)
}

fn blurred_obsidian_backdrop(source: &DynamicImage, target_w: u32, target_h: u32) -> RgbaImage {
    let (sw, sh) = (source.width(), source.height());
    // Oversize slightly (1.15x) before cropping so blur edges stay clean.
    let scale =
        ((f64::from(target_w) / f64::from(sw)).max(f64::from(target_h) / f64::from(sh))) * 1.15;
    let scaled_w = ((f64::from(sw) * scale).round() as u32).max(target_w);
    let scaled_h = ((f64::from(sh) * scale).round() as u32).max(target_h);
    // Blur at reduced resolution for fast thumbnail generation on low-spec PCs.
    let work_w = (scaled_w / 4).max(1);
    let work_h = (scaled_h / 4).max(1);
    let small = source
        .resize_exact(work_w, work_h, FilterType::Triangle)
        .blur(6.0);
    let big = small
        .resize_exact(scaled_w, scaled_h, FilterType::Triangle)
        .to_rgba8();
    let crop_x = (scaled_w - target_w) / 2;
    let crop_y = (scaled_h - target_h) / 2;
    let mut bg = imageops::crop_imm(&big, crop_x, crop_y, target_w, target_h).to_image();
    // Darken toward obsidian (#08090d) with a subtle vertical vignette.
    let h_f = f64::from(target_h.max(1));
    for (x, y, px) in bg.enumerate_pixels_mut() {
        let ny = f64::from(y) / h_f;
        let nx = f64::from(x) / f64::from(target_w.max(1));
        let edge_dist = ((nx - 0.5) * 1.4).abs().max((ny - 0.5) * 1.4);
        let dim = (0.34 - edge_dist * 0.14).clamp(0.14, 0.36);
        let r = (f64::from(px[0]) * dim + 8.0 * (1.0 - dim)).round() as u8;
        let g = (f64::from(px[1]) * dim + 9.0 * (1.0 - dim)).round() as u8;
        let b = (f64::from(px[2]) * dim + 13.0 * (1.0 - dim)).round() as u8;
        *px = Rgba([r, g, b, 255]);
    }
    bg
}
