//! Field-wise merge used by the ordered media source pipeline.

use crate::models::MediaResult;

/// BUG-074: only http(s) or image data URLs from remote providers may
/// enter merged results (and thus the 30-day cache/UI). Other schemes
/// (file:, javascript:, blob: from metadata) are dropped field-wise.
fn valid_media_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("data:image/")
}

pub(super) fn merge_into(dst: &mut MediaResult, src: MediaResult) {
    let src_has_image = src.has_image();
    let src_has_video = src.has_video();
    let first_source = dst.source.is_empty();
    if !first_source {
        // keep existing source attribution
    } else {
        dst.source = src.source.clone();
    }
    // BUG-080: the first source's canonical title wins over the raw
    // input name preset by the resolver.
    if first_source && !src.title.is_empty() {
        dst.title = src.title.clone();
    }
    if dst.app_id.is_empty() {
        dst.app_id = src.app_id;
    }
    if dst.igdb_game_id.is_empty() {
        dst.igdb_game_id = src.igdb_game_id;
    }
    if dst.steam_grid_db_game_id.is_empty() {
        dst.steam_grid_db_game_id = src.steam_grid_db_game_id;
    }
    if dst.genre.is_empty() {
        dst.genre = src.genre;
    }
    if dst.description.is_empty() {
        dst.description = src.description;
    }
    if !dst.has_image() && src_has_image {
        if valid_media_url(&src.hero_url) {
            dst.hero_url = src.hero_url;
        }
        if valid_media_url(&src.poster_url) {
            dst.poster_url = src.poster_url;
        }
        if valid_media_url(&src.cover_url) {
            dst.cover_url = src.cover_url;
        }
        dst.image_source = src.image_source;
        dst.background_candidates = src
            .background_candidates
            .into_iter()
            .filter(|c| valid_media_url(&c.url))
            .collect();
    }
    if dst.logo_url.is_empty() && valid_media_url(&src.logo_url) {
        dst.logo_url = src.logo_url;
    }
    // BUG-080: local fallback paths + dominant color were dropped.
    if dst.local_hero_path.is_empty() {
        dst.local_hero_path = src.local_hero_path;
    }
    if dst.local_logo_path.is_empty() {
        dst.local_logo_path = src.local_logo_path;
    }
    if dst.dominant_color == "#191624" && src.dominant_color != "#191624" {
        dst.dominant_color = src.dominant_color;
    }
    if !dst.has_video() && src_has_video {
        // Non-http video URLs are not trusted from metadata;
        // YouTube-ID-only results carry ids with an empty video_url.
        if valid_media_url(&src.video_url) {
            dst.video_url = src.video_url;
            dst.video_type = src.video_type.clone();
            dst.video_source = src.video_source.clone();
        }
        if !src.video_ids.is_empty() && dst.video_ids.is_empty() {
            dst.video_ids = src.video_ids;
            if dst.video_type.is_empty() {
                dst.video_type = src.video_type;
            }
            if dst.video_source.is_empty() {
                dst.video_source = src.video_source;
            }
        }
    }
}
