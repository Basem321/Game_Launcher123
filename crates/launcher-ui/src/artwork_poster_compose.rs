//! Deterministic 2:3 poster composition for the card pipeline.
//!
//! - Portrait covers: center cover-fill (never letterboxed, never stretched).
//! - Tier 4 hero + logo: hero cover-cropped to 2:3, logo trimmed of transparent
//!   margins and contained with uniform scale (never stretched or cut).
//! - Tier 5 banner layout: banner sharp, border-trimmed and edge-to-edge in the
//!   upper part, fading into a lifted dominant-color gradient below. Title is
//!   NOT painted into the image — HTML/CSS draws it in the card.
//! - Tier 6 icon layout: exe icon contained on the lifted theme-colored
//!   gradient background; title is drawn by HTML/CSS.
//!
//! Pure and network-free: rebuilds work offline from stored originals.

use crate::artwork_poster_measure::{
    dominant_color_in, hsl_to_rgb, lift_dominant_color, measure_visible_content, rgb_to_hsl,
};
use image::imageops::FilterType;
use image::{imageops, DynamicImage, Rgba, RgbaImage};

pub(crate) fn cover_fill(source: &DynamicImage, target_w: u32, target_h: u32) -> DynamicImage {
    let (sw, sh) = (source.width().max(1), source.height().max(1));
    let scale = (f64::from(target_w) / f64::from(sw)).max(f64::from(target_h) / f64::from(sh));
    let scaled_w = ((f64::from(sw) * scale).round() as u32).max(target_w);
    let scaled_h = ((f64::from(sh) * scale).round() as u32).max(target_h);
    let resized = source.resize_exact(scaled_w, scaled_h, FilterType::Lanczos3);
    let crop_x = (scaled_w - target_w) / 2;
    let crop_y = (scaled_h - target_h) / 2;
    DynamicImage::ImageRgba8(
        imageops::crop_imm(&resized.to_rgba8(), crop_x, crop_y, target_w, target_h).to_image(),
    )
}

/// Remove only fully transparent outer rows/cols from a logo/icon.
pub(crate) fn trim_transparent(image: &DynamicImage) -> DynamicImage {
    let rgba = image.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    if w == 0 || h == 0 {
        return image.clone();
    }
    let row_opaque = |y: u32| (0..w).any(|x| rgba.get_pixel(x, y)[3] > 8);
    let col_opaque = |x: u32| (0..h).any(|y| rgba.get_pixel(x, y)[3] > 8);
    let (mut top, mut bottom, mut left, mut right) = (0u32, h, 0u32, w);
    while top < bottom && !row_opaque(top) {
        top += 1;
    }
    while bottom > top && !row_opaque(bottom - 1) {
        bottom -= 1;
    }
    while left < right && !col_opaque(left) {
        left += 1;
    }
    while right > left && !col_opaque(right - 1) {
        right -= 1;
    }
    if bottom <= top || right <= left {
        return image.clone();
    }
    DynamicImage::ImageRgba8(
        imageops::crop_imm(&rgba, left, top, right - left, bottom - top).to_image(),
    )
}

fn contain_dims(img: &DynamicImage, max_w: u32, max_h: u32, max_upscale: f32) -> (u32, u32) {
    let (w, h) = (
        f64::from(img.width().max(1)),
        f64::from(img.height().max(1)),
    );
    let fit = (f64::from(max_w) / w)
        .min(f64::from(max_h) / h)
        .min(f64::from(max_upscale))
        .max(0.01);
    let nw = ((w * fit).round() as u32).max(1).min(max_w.max(1));
    let nh = ((h * fit).round() as u32).max(1).min(max_h.max(1));
    (nw, nh)
}

fn with_shadow(canvas: &mut RgbaImage, fg: &DynamicImage, ox: u32, oy: u32) {
    let mut shadow = fg.to_rgba8();
    for px in shadow.pixels_mut() {
        px[3] = (f32::from(px[3]) * 0.62).round() as u8;
    }
    let shadow = DynamicImage::ImageRgba8(shadow).blur(5.0);
    imageops::overlay(canvas, &shadow.to_rgba8(), ox as i64, (oy + 4) as i64);
    imageops::overlay(canvas, &fg.to_rgba8(), ox as i64, oy as i64);
}

fn vertical_gradient(top: [u8; 3], bottom: [u8; 3], w: u32, h: u32) -> RgbaImage {
    let mut buf = RgbaImage::new(w, h);
    for y in 0..h {
        let t = y as f32 / (h.saturating_sub(1).max(1)) as f32;
        let px = Rgba([
            (f32::from(top[0]) * (1.0 - t) + f32::from(bottom[0]) * t).round() as u8,
            (f32::from(top[1]) * (1.0 - t) + f32::from(bottom[1]) * t).round() as u8,
            (f32::from(top[2]) * (1.0 - t) + f32::from(bottom[2]) * t).round() as u8,
            255,
        ]);
        for x in 0..w {
            buf.put_pixel(x, y, px);
        }
    }
    buf
}

/// Tier 4: hero cover-cropped to 2:3, logo fully visible (contained) over a
/// gentle readability scrim. Never stretches or crops the logo.
pub(crate) fn compose_hero_logo_poster(
    hero: &DynamicImage,
    logo: &DynamicImage,
    target_w: u32,
    target_h: u32,
) -> DynamicImage {
    let m = measure_visible_content(hero);
    let (bx, by, bw, bh) = m.content_box;
    let trimmed_hero =
        imageops::crop_imm(&hero.to_rgba8(), bx, by, bw.max(1), bh.max(1)).to_image();
    let mut canvas =
        cover_fill(&DynamicImage::ImageRgba8(trimmed_hero), target_w, target_h).to_rgba8();
    let start = target_h * 45 / 100;
    for y in start..target_h {
        let t = (y - start) as f32 / (target_h - start).max(1) as f32;
        let alpha = t * 0.38;
        for x in 0..target_w {
            let px = canvas.get_pixel_mut(x, y);
            for c in 0..3 {
                px[c] = (f32::from(px[c]) * (1.0 - alpha)).round() as u8;
            }
        }
    }
    let trimmed_logo = trim_transparent(logo);
    let max_w = target_w * 78 / 100;
    let max_h = target_h * 28 / 100;
    let (lw, lh) = contain_dims(&trimmed_logo, max_w, max_h, 1.5);
    let placed = trimmed_logo.resize_exact(lw, lh, FilterType::Lanczos3);
    let ox = (target_w - lw) / 2;
    let oy = (target_h * 72 / 100)
        .saturating_sub(lh / 2)
        .min(target_h - lh);
    with_shadow(&mut canvas, &placed, ox, oy);
    DynamicImage::ImageRgba8(canvas)
}

/// Tier 5: sharp border-trimmed banner edge-to-edge in the upper part, fading
/// into a gradient from the lifted dominant color. Lower half is a clean
/// title zone for the HTML/CSS overlay (no text burned into the image).
pub(crate) fn compose_banner_poster(
    banner: &DynamicImage,
    target_w: u32,
    target_h: u32,
    dominant_override: Option<[u8; 3]>,
) -> DynamicImage {
    let m = measure_visible_content(banner);
    let (bx, by, bw, bh) = m.content_box;
    let cropped = imageops::crop_imm(&banner.to_rgba8(), bx, by, bw.max(1), bh.max(1)).to_image();
    // Scale uniformly to exact card width (edge-to-edge horizontally, never stretched).
    let full_h =
        ((f64::from(bh.max(1)) * f64::from(target_w) / f64::from(bw.max(1))).round() as u32).max(1);
    let resized = DynamicImage::ImageRgba8(cropped)
        .resize_exact(target_w, full_h, FilterType::Lanczos3)
        .to_rgba8();
    let top_h = full_h.min(target_h * 48 / 100).max(target_h * 28 / 100);
    let oy = (full_h.saturating_sub(top_h)) / 2;
    let fitted =
        imageops::crop_imm(&resized, 0, oy.min(full_h - top_h), target_w, top_h).to_image();

    let dom = dominant_override.unwrap_or_else(|| {
        dominant_color_in(
            &DynamicImage::ImageRgba8(fitted.clone()),
            (0, 0, target_w, top_h.max(1)),
        )
    });
    let lifted = lift_dominant_color(dom);
    let edge = dominant_color_in(
        &DynamicImage::ImageRgba8(fitted.clone()),
        (0, top_h.saturating_sub(8), target_w, 8),
    );
    let grad_top = [
        ((f32::from(edge[0]) * 0.35) + (f32::from(lifted[0]) * 0.65)).round() as u8,
        ((f32::from(edge[1]) * 0.35) + (f32::from(lifted[1]) * 0.65)).round() as u8,
        ((f32::from(edge[2]) * 0.35) + (f32::from(lifted[2]) * 0.65)).round() as u8,
    ];
    let mut canvas = vertical_gradient(grad_top, lifted, target_w, target_h);
    let feather = (top_h / 5).clamp(8, 40).min(top_h);
    for y in 0..top_h {
        let alpha = if y >= top_h - feather {
            (top_h - 1 - y) as f32 / feather as f32
        } else {
            1.0
        };
        for x in 0..target_w {
            let fg = fitted.get_pixel(x, y);
            let bg = canvas.get_pixel(x, y);
            let mix =
                |f: u8, b: u8| (f32::from(f) * alpha + f32::from(b) * (1.0 - alpha)).round() as u8;
            canvas.put_pixel(
                x,
                y,
                Rgba([mix(fg[0], bg[0]), mix(fg[1], bg[1]), mix(fg[2], bg[2]), 255]),
            );
        }
    }
    DynamicImage::ImageRgba8(canvas)
}

/// Tier 6: exe icon (contained, never cut) on the lifted theme-colored gradient.
pub(crate) fn compose_icon_poster(
    icon: Option<&DynamicImage>,
    dominant: [u8; 3],
    target_w: u32,
    target_h: u32,
) -> DynamicImage {
    let (h, s, _) = rgb_to_hsl(lift_dominant_color(dominant));
    let top = hsl_to_rgb(h, s.max(0.35), 0.38);
    let bottom = hsl_to_rgb(h, s.max(0.35), 0.27);
    let mut canvas = vertical_gradient(top, bottom, target_w, target_h);
    if let Some(icon) = icon {
        let trimmed = trim_transparent(icon);
        let (iw, ih) = contain_dims(&trimmed, target_w * 42 / 100, target_h * 28 / 100, 2.0);
        let placed = trimmed.resize_exact(iw, ih, FilterType::Lanczos3);
        let ox = (target_w - iw) / 2;
        let oy = (target_h * 40 / 100).saturating_sub(ih / 2);
        with_shadow(&mut canvas, &placed, ox, oy);
    }
    DynamicImage::ImageRgba8(canvas)
}
