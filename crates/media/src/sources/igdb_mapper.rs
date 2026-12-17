use crate::models::{GameMediaImageCandidate, MediaResult};
use serde_json::Value;

fn is_valid_igdb_image_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub(super) fn map_igdb_game(
    entry: &Value,
    fallback_title: &str,
    igdb_image_base: &str,
) -> MediaResult {
    let image_base = igdb_image_base.trim_end_matches('/');
    let mut media = MediaResult {
        title: entry
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(fallback_title)
            .to_owned(),
        ..Default::default()
    };
    if let Some(id) = entry.get("id").and_then(Value::as_u64) {
        media.igdb_game_id = id.to_string();
    }
    media.source = String::from("IGDB");
    media.description = entry
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    media.genre = entry
        .get("genres")
        .and_then(Value::as_array)
        .map(|genres| {
            genres
                .iter()
                .filter_map(|g| g.get("name").and_then(Value::as_str))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();

    let mut urls = Vec::new();
    for field in ["artworks", "screenshots"] {
        if let Some(arr) = entry.get(field).and_then(Value::as_array) {
            // BUG-076: cap candidate arrays (was unbounded into cache).
            for item in arr.iter().take(20) {
                if let Some(img_id) = item.get("image_id").and_then(Value::as_str) {
                    // BUG-074: image ids are interpolated into a URL —
                    // only IGDB id characters are accepted.
                    if is_valid_igdb_image_id(img_id) {
                        urls.push(format!(
                            "{image_base}/igdb/image/upload/t_1080p/{img_id}.jpg"
                        ));
                    }
                }
            }
        }
    }
    if let Some(cover_id) = entry
        .get("cover")
        .and_then(|c| c.get("image_id"))
        .and_then(Value::as_str)
        .filter(|id| is_valid_igdb_image_id(id))
    {
        media.cover_url = format!("{image_base}/igdb/image/upload/t_cover_big/{cover_id}.jpg");
        if urls.is_empty() {
            urls.push(format!(
                "{image_base}/igdb/image/upload/t_1080p/{cover_id}.jpg"
            ));
        }
    }
    if let Some(first_url) = urls.first() {
        media.hero_url = first_url.clone();
        media.poster_url = first_url.clone();
        media.image_source = String::from("IGDB");
    }
    for url in urls {
        media.background_candidates.push(GameMediaImageCandidate {
            url,
            source: String::from("IGDB"),
            is_panoramic_fallback: false,
            width: 1920,
            height: 1080,
            score: 8.0,
        });
    }

    if let Some(videos) = entry.get("videos").and_then(Value::as_array) {
        for v in videos.iter().take(3) {
            if let Some(vid) = v
                .get("video_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                media.video_ids.push(vid.to_owned());
            }
        }
    }
    if let Some(first_vid) = media.video_ids.first() {
        media.video_url = first_vid.clone();
        media.video_type = String::from("youtube");
        media.video_source = String::from("IGDB");
    } else {
        media.video_source = String::from("none");
    }
    media
}
