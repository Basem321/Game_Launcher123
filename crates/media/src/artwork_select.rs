//! Per-field best-artwork selection across IGDB, SteamGridDB and Steam.
//!
//! Sources contribute portrait candidates (cover/grids/capsule) and wide
//! candidates (artworks/screenshots/heroes/library hero). Selection is by
//! declared resolution and aspect ratio, not source order alone; equal
//! ranks break by source priority (IGDB, SteamGridDB, Steam). Every chosen
//! URL is still downloaded and validated (magic bytes, decoded size, size
//! cap, aspect ratio) by the artwork pipeline before use.

use crate::models::{GameMediaImageCandidate, MediaResult};

const MAX_BACKGROUND_CANDIDATES: usize = 24;

pub fn is_wide_valid(width: i32, height: i32) -> bool {
    width >= 1280 && height > 0 && (f64::from(width) / f64::from(height)) >= 1.3
}

pub fn is_portrait_valid(width: i32, height: i32) -> bool {
    width >= 200 && height >= 300 && height > width
}

fn valid_url(url: &str) -> bool {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    !trimmed.is_empty()
        && !trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
        && (lower.starts_with("https://") || lower.starts_with("http://"))
}

fn source_priority(source: &str) -> u8 {
    match source.trim().to_ascii_lowercase().as_str() {
        "igdb" => 0,
        "steamgriddb" => 1,
        "steam" => 2,
        _ => 3,
    }
}

pub fn wide_rank(candidate: &GameMediaImageCandidate) -> f64 {
    let ratio = f64::from(candidate.width) / f64::from(candidate.height.max(1));
    let penalty = 1.0 - ((ratio - 16.0 / 9.0).abs() / 4.0).clamp(0.0, 0.6);
    let area = f64::from(candidate.width) * f64::from(candidate.height);
    area * penalty * (1.0 + candidate.score.clamp(0.0, 10.0) * 0.005)
}

pub fn portrait_rank(candidate: &GameMediaImageCandidate) -> f64 {
    let ratio = f64::from(candidate.width) / f64::from(candidate.height.max(1));
    let penalty = 1.0 - ((ratio - 2.0 / 3.0).abs()).clamp(0.0, 0.8);
    let area = f64::from(candidate.width) * f64::from(candidate.height);
    area * penalty * (1.0 + candidate.score.clamp(0.0, 10.0) * 0.005)
}

fn better_wide(a: &GameMediaImageCandidate, b: &GameMediaImageCandidate) -> std::cmp::Ordering {
    wide_rank(b)
        .total_cmp(&wide_rank(a))
        .then_with(|| source_priority(&a.source).cmp(&source_priority(&b.source)))
}

fn better_portrait(a: &GameMediaImageCandidate, b: &GameMediaImageCandidate) -> std::cmp::Ordering {
    portrait_rank(b)
        .total_cmp(&portrait_rank(a))
        .then_with(|| source_priority(&a.source).cmp(&source_priority(&b.source)))
}

fn dedupe(items: impl Iterator<Item = GameMediaImageCandidate>) -> Vec<GameMediaImageCandidate> {
    let mut out: Vec<GameMediaImageCandidate> = Vec::new();
    for item in items {
        if !valid_url(&item.url) || out.iter().any(|existing| existing.url == item.url) {
            continue;
        }
        out.push(item);
    }
    out
}

/// Choose the best portrait cover and wide backdrop from all collected
/// candidates, then persist the ranked lists. Existing `hero_url` /
/// `poster_url` are kept only when no wide candidate is usable (the UI
/// still refuses to stretch low-resolution backdrops fullscreen).
pub fn select_best_artwork(media: &mut MediaResult) {
    let mut portraits: Vec<GameMediaImageCandidate> = dedupe(
        media
            .portrait_candidates
            .iter()
            .filter(|c| valid_url(&c.url) && is_portrait_valid(c.width, c.height))
            .cloned(),
    );
    portraits.sort_by(better_portrait);
    portraits.truncate(12);

    let mut wides: Vec<GameMediaImageCandidate> = dedupe(
        media
            .background_candidates
            .iter()
            .filter(|c| valid_url(&c.url) && is_wide_valid(c.width, c.height))
            .cloned(),
    );
    wides.sort_by(better_wide);
    wides.truncate(MAX_BACKGROUND_CANDIDATES);

    let mut chosen_source = String::new();
    if let Some(best) = portraits.first() {
        media.cover_url = best.url.clone();
        chosen_source = best.source.clone();
    }
    if let Some(best) = wides.first() {
        media.hero_url = best.url.clone();
        media.poster_url = best.url.clone();
        if chosen_source.is_empty() {
            chosen_source = best.source.clone();
        }
    } else if media.hero_url.trim().is_empty()
        && !media.cover_url.trim().is_empty()
        && media.poster_url.trim().is_empty()
    {
        media.poster_url = media.cover_url.clone();
    }
    if !wides.is_empty() {
        media.background_candidates = wides;
    } else {
        media.background_candidates.retain(|c| valid_url(&c.url));
    }
    media.portrait_candidates = portraits;
    if !chosen_source.is_empty() {
        media.image_source = chosen_source;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(
        url: &str,
        source: &str,
        width: i32,
        height: i32,
        score: f64,
    ) -> GameMediaImageCandidate {
        GameMediaImageCandidate {
            url: url.into(),
            source: source.into(),
            is_panoramic_fallback: false,
            width,
            height,
            score,
        }
    }

    #[test]
    fn low_resolution_candidates_are_never_chosen_as_wide_backdrops() {
        let mut media = MediaResult {
            hero_url: "https://cdn.akamai.steamstatic.com/steam/apps/1/header.jpg".into(),
            poster_url: "https://cdn.akamai.steamstatic.com/steam/apps/1/header.jpg".into(),
            background_candidates: vec![
                candidate(
                    "https://cdn.akamai.steamstatic.com/steam/apps/1/header.jpg",
                    "Steam",
                    460,
                    215,
                    9.0,
                ),
                candidate(
                    "https://cdn.akamai.steamstatic.com/steam/apps/1/library_hero.jpg",
                    "Steam",
                    1920,
                    620,
                    10.0,
                ),
            ],
            ..Default::default()
        };
        select_best_artwork(&mut media);
        assert_eq!(
            media.hero_url,
            "https://cdn.akamai.steamstatic.com/steam/apps/1/library_hero.jpg"
        );
        assert_eq!(media.background_candidates.len(), 1);
        assert!(!is_wide_valid(460, 215));
    }

    #[test]
    fn portrait_and_wide_are_chosen_by_resolution_and_aspect_across_sources() {
        let mut media = MediaResult {
            portrait_candidates: vec![
                candidate(
                    "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/co1.jpg",
                    "IGDB",
                    528,
                    748,
                    8.5,
                ),
                candidate(
                    "https://cdn2.steamgriddb.com/grid/big.png",
                    "SteamGridDB",
                    1024,
                    1536,
                    7.0,
                ),
                candidate(
                    "https://cdn.akamai.steamstatic.com/steam/apps/1/library_600x900.jpg",
                    "Steam",
                    600,
                    900,
                    9.0,
                ),
            ],
            background_candidates: vec![
                candidate(
                    "https://images.igdb.com/igdb/image/upload/t_1080p/art1.jpg",
                    "IGDB",
                    1920,
                    1080,
                    8.0,
                ),
                candidate(
                    "https://cdn2.steamgriddb.com/hero/1.png",
                    "SteamGridDB",
                    3840,
                    2160,
                    9.0,
                ),
                candidate(
                    "https://cdn.akamai.steamstatic.com/steam/apps/1/library_hero.jpg",
                    "Steam",
                    1920,
                    620,
                    10.0,
                ),
            ],
            ..Default::default()
        };
        select_best_artwork(&mut media);
        assert_eq!(
            media.cover_url, "https://cdn2.steamgriddb.com/grid/big.png",
            "largest near-2:3 portrait wins"
        );
        assert_eq!(
            media.hero_url, "https://cdn2.steamgriddb.com/hero/1.png",
            "largest 16:9 wide wins"
        );
        assert_eq!(media.poster_url, media.hero_url);
        assert_eq!(media.image_source, "SteamGridDB");
    }

    #[test]
    fn equal_rank_breaks_by_source_priority_igdb_then_sgdb_then_steam() {
        let mut media = MediaResult {
            background_candidates: vec![
                candidate(
                    "https://cdn.akamai.steamstatic.com/steam/apps/1/ss.jpg",
                    "Steam",
                    1920,
                    1080,
                    8.0,
                ),
                candidate(
                    "https://cdn2.steamgriddb.com/hero/1.png",
                    "SteamGridDB",
                    1920,
                    1080,
                    8.0,
                ),
                candidate(
                    "https://images.igdb.com/igdb/image/upload/t_1080p/art1.jpg",
                    "IGDB",
                    1920,
                    1080,
                    8.0,
                ),
            ],
            ..Default::default()
        };
        select_best_artwork(&mut media);
        assert_eq!(
            media.hero_url,
            "https://images.igdb.com/igdb/image/upload/t_1080p/art1.jpg"
        );
        assert_eq!(media.background_candidates.len(), 3);
        assert_eq!(media.background_candidates[1].source, "SteamGridDB");
        assert_eq!(media.background_candidates[2].source, "Steam");
    }

    #[test]
    fn wikipedia_only_media_keeps_its_image_when_no_ranked_candidates_exist() {
        let mut media = MediaResult {
            source: "Wikipedia".into(),
            hero_url: "https://upload.wikimedia.org/x.jpg".into(),
            poster_url: "https://upload.wikimedia.org/x.jpg".into(),
            image_source: "Wikipedia".into(),
            ..Default::default()
        };
        select_best_artwork(&mut media);
        assert_eq!(media.hero_url, "https://upload.wikimedia.org/x.jpg");
        assert_eq!(media.image_source, "Wikipedia");
    }
}
