//! Tier 5 banner poster builder for the 6-tier card pipeline.

use crate::artwork_commands::thumb;
use crate::artwork_poster_builders::{persist_bytes_and_sidecar, read_art_bytes, FetchFn};
use crate::artwork_poster_measure::{
    dominant_color_in, hex_color, lift_dominant_color, measure_visible_content,
};
use crate::artwork_poster_sources::{banner_sources, ArtSource};
use std::path::{Path, PathBuf};

#[allow(clippy::too_many_arguments)]
pub(crate) fn try_tier5_banner(
    dir: &Path,
    stem: &str,
    match_key: &str,
    media: &radial_media::models::MediaResult,
    art_app_id: &str,
    browse: Option<&radial_media::steam_queue::SteamBrowseAssets>,
    cached_banner: Option<ArtSource>,
    own_banner: Option<PathBuf>,
    inherited_from: &str,
    fetch: &mut FetchFn<'_>,
) -> Option<String> {
    let log = |s: &ArtSource, msg: &str| {
        crate::artwork_log::log_candidate(dir, stem, 5, &s.provider, &s.url, msg);
    };
    for bsrc in banner_sources(media, art_app_id, browse, cached_banner, own_banner)
        .into_iter()
        .take(8)
    {
        let bbytes = match read_art_bytes(&bsrc, fetch) {
            Ok(b) => b,
            Err(k) => {
                log(&bsrc, &format!("reject: fetch {}", k.label()));
                continue;
            }
        };
        let Some(bimg) = thumb::decode_bounded(&bbytes) else {
            log(&bsrc, &format!("reject: decode ({}B)", bbytes.len()));
            continue;
        };
        if !thumb::is_landscape_ratio(bimg.width(), bimg.height()) {
            log(
                &bsrc,
                &format!("reject: {}x{}", bimg.width(), bimg.height()),
            );
            continue;
        }
        let m = measure_visible_content(&bimg);
        if !m.usable {
            log(&bsrc, "reject: dark");
            continue;
        }
        let dom = hex_color(lift_dominant_color(dominant_color_in(&bimg, m.content_box)));
        if let Some(p) = persist_bytes_and_sidecar(
            dir,
            stem,
            &bbytes,
            match_key,
            &bsrc.provider,
            &bsrc.url,
            5,
            false,
            &bsrc.origin,
            "",
            &dom,
            inherited_from,
        ) {
            log(
                &bsrc,
                &format!("accept: banner {}x{}", bimg.width(), bimg.height()),
            );
            return Some(p);
        }
    }
    None
}
