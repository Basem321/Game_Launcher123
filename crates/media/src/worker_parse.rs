//! Normalization of media Worker JSON into bounded client models.
//! Every field is validated again on the client: numeric ids, image-id
//! character sets, allowed image hosts, size caps and finite numbers.

use crate::models::{GameMediaImageCandidate, MediaResult};
use serde_json::Value;

pub const IGDB_COVER_WIDTH: i32 = 528;
pub const IGDB_COVER_HEIGHT: i32 = 748;

#[derive(Debug, Clone, PartialEq)]
pub struct WorkerCandidate {
    pub id: String,
    pub name: String,
    pub release_year: Option<i32>,
    pub score: f64,
}

pub(crate) fn schema_ok(value: &Value) -> bool {
    value.get("schema").and_then(Value::as_u64) == Some(1)
}

pub(crate) fn bounded_text(value: Option<&Value>, max: usize) -> String {
    let Some(text) = value.and_then(Value::as_str) else {
        return String::new();
    };
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(max)
        .collect()
}

pub(crate) fn numeric_id(value: Option<&Value>) -> Option<String> {
    let text = match value? {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.as_u64()?.to_string(),
        _ => return None,
    };
    if text.is_empty() || text.len() > 12 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    (text.parse::<u64>().ok()? > 0).then_some(text)
}

pub fn valid_igdb_image_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 120
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Build an IGDB image URL from a validated image id and an allowed size token.
pub fn igdb_image_url(image_base: &str, image_id: &str, size_token: &str) -> Option<String> {
    if !valid_igdb_image_id(image_id) {
        return None;
    }
    if !matches!(
        size_token,
        "t_1080p" | "t_cover_big_2x" | "t_cover_big" | "t_720p"
    ) {
        return None;
    }
    Some(format!(
        "{}/igdb/image/upload/{size_token}/{image_id}.jpg",
        image_base.trim_end_matches('/')
    ))
}

fn igdb_page_url(value: Option<&Value>, id: &str) -> String {
    let fallback = format!("https://www.igdb.com/games/{id}");
    let Some(raw) = value.and_then(Value::as_str) else {
        return fallback;
    };
    let trimmed = raw.trim();
    if trimmed.len() <= 300
        && !trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
        && (trimmed.starts_with("https://www.igdb.com/")
            || trimmed.starts_with("https://igdb.com/"))
    {
        trimmed.to_owned()
    } else {
        fallback
    }
}

pub fn parse_worker_candidates(value: &Value) -> Vec<WorkerCandidate> {
    if !schema_ok(value) {
        return Vec::new();
    }
    let Some(items) = value.get("candidates").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<WorkerCandidate> = items
        .iter()
        .take(5)
        .filter_map(|item| {
            let id = numeric_id(item.get("id"))?;
            let name = bounded_text(item.get("name"), 200);
            if name.is_empty() {
                return None;
            }
            let release_year = item
                .get("releaseYear")
                .and_then(Value::as_i64)
                .filter(|year| (1950..=2100).contains(year))
                .map(|year| year as i32);
            let score = item
                .get("score")
                .and_then(Value::as_f64)
                .filter(|s| s.is_finite())
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            Some(WorkerCandidate {
                id,
                name,
                release_year,
                score,
            })
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

fn parse_igdb_images(
    value: &Value,
    field: &str,
    image_base: &str,
    score: f64,
    out: &mut Vec<GameMediaImageCandidate>,
) {
    let Some(items) = value.get(field).and_then(Value::as_array) else {
        return;
    };
    for item in items.iter().take(8) {
        let Some(image_id) = item.get("imageId").and_then(Value::as_str) else {
            continue;
        };
        let Some(url) = igdb_image_url(image_base, image_id, "t_1080p") else {
            continue;
        };
        if out.iter().any(|existing| existing.url == url) {
            continue;
        }
        let width = item
            .get("width")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .clamp(0, 100_000) as i32;
        let height = item
            .get("height")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .clamp(0, 100_000) as i32;
        out.push(GameMediaImageCandidate {
            url,
            source: String::from("IGDB"),
            is_panoramic_fallback: false,
            width,
            height,
            score,
        });
    }
}

/// Parse `/v1/game/{id}` into a MediaResult (metadata + cover + wide art).
pub fn parse_worker_game(
    value: &Value,
    requested_id: &str,
    image_base: &str,
) -> Option<MediaResult> {
    if !schema_ok(value) {
        return None;
    }
    let id = numeric_id(value.get("id"))?;
    if id != requested_id {
        return None;
    }
    let name = bounded_text(value.get("name"), 200);
    if name.is_empty() {
        return None;
    }
    let genre = value
        .get("genres")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .take(12)
                .filter_map(|item| {
                    let text = bounded_text(Some(item), 80);
                    (!text.is_empty()).then_some(text)
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();

    let mut media = MediaResult {
        title: name,
        igdb_game_id: id.clone(),
        igdb_url: igdb_page_url(value.get("url"), &id),
        source: String::from("IGDB"),
        genre,
        description: bounded_text(value.get("summary"), 4000),
        image_source: String::from("IGDB"),
        video_source: String::from("none"),
        ..Default::default()
    };

    if let Some(cover_id) = value
        .get("cover")
        .and_then(|cover| cover.get("imageId"))
        .and_then(Value::as_str)
    {
        if let Some(url) = igdb_image_url(image_base, cover_id, "t_cover_big_2x") {
            media.cover_url = url.clone();
            media.portrait_candidates.push(GameMediaImageCandidate {
                url,
                source: String::from("IGDB"),
                is_panoramic_fallback: false,
                width: IGDB_COVER_WIDTH,
                height: IGDB_COVER_HEIGHT,
                score: 8.5,
            });
        }
    }
    let mut wide = Vec::new();
    parse_igdb_images(value, "artworks", image_base, 8.0, &mut wide);
    parse_igdb_images(value, "screenshots", image_base, 7.0, &mut wide);
    wide.truncate(12);
    media.background_candidates = wide;
    Some(media)
}
