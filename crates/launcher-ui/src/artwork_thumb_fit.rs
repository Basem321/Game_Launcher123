//! Card-canvas fit for `artwork_thumb.rs`.
//!
//! Portrait and near-square artwork (`w / h <= 1.15`) cover-fills the 2:3 card
//! frame cleanly. Wide landscape banners (`w / h > 1.15`) use the sharp-banner
//! layout with a lifted dominant-color gradient (`compose_banner_poster`) —
//! never a blurred copy of the banner and never a letterboxed strip on black.

use image::DynamicImage;

pub(crate) const LANDSCAPE_RATIO_THRESHOLD: f64 = 1.15;

pub(crate) fn is_landscape_ratio(width: u32, height: u32) -> bool {
    height > 0 && (f64::from(width) / f64::from(height)) > LANDSCAPE_RATIO_THRESHOLD
}

pub(super) fn normalize_to_card_canvas(
    source: &DynamicImage,
    target_w: u32,
    target_h: u32,
) -> DynamicImage {
    if source.width() == 0 || source.height() == 0 {
        return DynamicImage::new_rgba8(target_w, target_h);
    }
    if !is_landscape_ratio(source.width(), source.height()) {
        crate::artwork_poster_compose::cover_fill(source, target_w, target_h)
    } else {
        crate::artwork_poster_compose::compose_banner_poster(source, target_w, target_h, None)
    }
}
