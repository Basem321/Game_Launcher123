//! Persistence + build helpers for tiers 3–6 of the poster pipeline.
//! Originals are stored content-addressed; sidecars are replaced atomically
//! only AFTER the new original bytes exist; thumbnails build from stored
//! originals so offline rebuilds work after a THUMB_VERSION bump.

use crate::artwork_commands::{cache, thumb};
pub(crate) use crate::artwork_poster_banner::try_tier5_banner;
use crate::artwork_poster_measure::{
    dominant_color_in, hex_color, lift_dominant_color, measure_visible_content,
};
use crate::artwork_poster_sources::{
    hero_sources, logo_png_bytes, logo_sources, redacted_url, ArtSource,
};
use crate::artwork_queue::RetryKind;
use image::{DynamicImage, ImageFormat};
use std::io::Cursor;
use std::path::{Path, PathBuf};

pub(crate) type FetchFn<'a> = dyn FnMut(&str) -> Result<Vec<u8>, RetryKind> + 'a;

#[derive(Debug, Clone)]
pub struct PosterResult {
    pub path: String,
    pub tier: u8,
    pub provider: String,
    pub source_url: String,
    pub inherited_from: String,
    pub manual: bool,
    pub is_landscape: bool,
    pub show_title: bool,
    pub retryable: bool,
}

pub(crate) fn result_from_sidecar(
    dir: &Path,
    stem: &str,
    thumb_path: PathBuf,
) -> Option<PosterResult> {
    let s = cache::read_sidecar(dir, stem)?;
    let tier = match s.tier {
        1..=6 => s.tier,
        _ if s.manual => 1,
        _ if s.is_landscape => 5,
        _ => 2,
    };
    let tier4_missing_logo = tier == 4
        && (s.logo_file.trim().is_empty()
            || s.logo_file == s.original_file
            || !dir.join(&s.logo_file).is_file());
    // Banner cards (tier 5, tier 6, logo-less tier 4 rendered as a banner, or
    // non-manual landscape sidecars) must always display their large title.
    // Valid tier 4 (hero + logo) displays its logo instead of the HTML title.
    let show_title = tier == 5
        || tier == 6
        || tier4_missing_logo
        || (!s.manual && tier != 4 && s.is_landscape)
        || (s.manual && thumb::is_landscape_ratio(s.width, s.height));
    let retryable = !s.manual
        && (s.provider == "Recovered"
            || (tier >= 4 && crate::artwork_poster_recheck::read_state(dir, stem).fetch_failed));
    Some(PosterResult {
        path: thumb_path.to_string_lossy().into_owned(),
        tier,
        provider: if s.provider.is_empty() {
            "Resolver".to_owned()
        } else {
            s.provider
        },
        source_url: s.source_url,
        inherited_from: s.inherited_from,
        manual: s.manual,
        is_landscape: s.is_landscape,
        show_title,
        retryable,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn persist_bytes_and_sidecar(
    dir: &Path,
    stem: &str,
    bytes: &[u8],
    match_key: &str,
    provider: &str,
    source_url: &str,
    tier: u8,
    manual: bool,
    origin: &str,
    logo_file: &str,
    dominant_hex: &str,
    inherited_from: &str,
) -> Option<String> {
    let (original, _) = cache::store_original(dir, stem, bytes)?;
    let original_name = original.file_name()?.to_str()?.to_owned();
    let (width, height) = crate::artwork_commands::candidates::read_dimensions(bytes);
    if width == 0 || height == 0 {
        return None;
    }
    crate::artwork_provenance::write_poster_sidecar(
        dir,
        stem,
        &crate::artwork_provenance::PosterSidecarSpec {
            match_key,
            original_file: &original_name,
            provider,
            source_url: &redacted_url(source_url),
            width,
            height,
            tier,
            manual,
            origin,
            logo_file,
            dominant_color: dominant_hex,
            inherited_from,
        },
    )?;
    thumb::ensure_card_thumbnail(dir, stem, &original).map(|p| p.to_string_lossy().into_owned())
}

pub(crate) fn read_art_bytes(
    source: &ArtSource,
    fetch: &mut FetchFn<'_>,
) -> Result<Vec<u8>, RetryKind> {
    if let Some(local) = &source.local {
        return std::fs::read(local).map_err(|_| RetryKind::NotFound);
    }
    fetch(&source.url)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn try_tier4_hero_logo(
    dir: &Path,
    stem: &str,
    match_key: &str,
    media: &radial_media::models::MediaResult,
    art_app_id: &str,
    browse: Option<&radial_media::steam_queue::SteamBrowseAssets>,
    inherited_from: &str,
    fetch: &mut FetchFn<'_>,
) -> Option<String> {
    let logos = logo_sources(media, art_app_id);
    if logos.is_empty() {
        return None;
    }
    let log = |t: u8, s: &ArtSource, msg: &str| {
        crate::artwork_log::log_candidate(dir, stem, t, &s.provider, &s.url, msg);
    };
    let mut logo_cache: Option<Option<Vec<u8>>> = None;
    for hero_src in hero_sources(media, art_app_id, browse).into_iter().take(6) {
        let hbytes = match read_art_bytes(&hero_src, fetch) {
            Ok(b) => b,
            Err(k) => {
                log(4, &hero_src, &format!("reject: hero {}", k.label()));
                continue;
            }
        };
        let Some(himg) = thumb::decode_bounded(&hbytes) else {
            log(
                4,
                &hero_src,
                &format!("reject: hero decode ({}B)", hbytes.len()),
            );
            continue;
        };
        if !thumb::is_landscape_ratio(himg.width(), himg.height()) {
            log(
                4,
                &hero_src,
                &format!("reject: hero {}x{}", himg.width(), himg.height()),
            );
            continue;
        }
        let m = measure_visible_content(&himg);
        if !m.usable {
            log(4, &hero_src, "reject: hero dark");
            continue;
        }
        if logo_cache.is_none() {
            let mut found = None;
            for lsrc in logos.iter().take(3) {
                match fetch(&lsrc.url) {
                    Ok(lb) => match logo_png_bytes(&lb) {
                        Some(png) => {
                            found = Some(png);
                            break;
                        }
                        None => log(4, lsrc, &format!("reject: logo decode ({}B)", lb.len())),
                    },
                    Err(k) => log(4, lsrc, &format!("reject: logo {}", k.label())),
                }
            }
            logo_cache = Some(found);
        }
        let Some(Some(logo_png)) = logo_cache.as_ref() else {
            return None;
        };
        let Some((logo_path, _)) = cache::store_original(dir, stem, logo_png) else {
            continue;
        };
        let logo_name = logo_path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let dom = hex_color(lift_dominant_color(dominant_color_in(&himg, m.content_box)));
        let saved = persist_bytes_and_sidecar(
            dir,
            stem,
            &hbytes,
            match_key,
            &hero_src.provider,
            &hero_src.url,
            4,
            false,
            "remote",
            logo_name,
            &dom,
            inherited_from,
        );
        if saved.is_some() {
            log(
                4,
                &hero_src,
                &format!("accept: hero+logo {}x{}", himg.width(), himg.height()),
            );
            return saved;
        }
    }
    None
}

pub(crate) fn build_tier6_poster(
    dir: &Path,
    stem: &str,
    match_key: &str,
    icon_png: Option<&[u8]>,
    theme_color: [u8; 3],
    inherited_from: &str,
) -> Option<String> {
    let dom_hex = hex_color(lift_dominant_color(theme_color));
    let (bytes, origin) = match icon_png {
        Some(png) if image::load_from_memory(png).is_ok() => (png.to_vec(), "icon"),
        _ => {
            let swatch = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
                256,
                256,
                image::Rgba([theme_color[0], theme_color[1], theme_color[2], 255]),
            ));
            let mut out = Vec::new();
            swatch
                .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
                .ok()?;
            (out, "no-icon")
        }
    };
    persist_bytes_and_sidecar(
        dir,
        stem,
        &bytes,
        match_key,
        "Designed",
        "",
        6,
        false,
        origin,
        "",
        &dom_hex,
        inherited_from,
    )
}
