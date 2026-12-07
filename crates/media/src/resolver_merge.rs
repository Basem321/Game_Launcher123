//! Field-wise merge used by the ordered media source pipeline.

use crate::models::MediaResult;

pub(super) fn merge_into(dst: &mut MediaResult, src: MediaResult) {
    let src_has_image = src.has_image();
    let src_has_video = src.has_video();
    if dst.source.is_empty() {
        dst.source = src.source;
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
        dst.hero_url = src.hero_url;
        dst.poster_url = src.poster_url;
        dst.cover_url = src.cover_url;
        dst.image_source = src.image_source;
        dst.background_candidates = src.background_candidates;
    }
    if dst.logo_url.is_empty() {
        dst.logo_url = src.logo_url;
    }
    if !dst.has_video() && src_has_video {
        dst.video_url = src.video_url;
        dst.video_type = src.video_type;
        dst.video_ids = src.video_ids;
        dst.video_source = src.video_source;
    }
}
