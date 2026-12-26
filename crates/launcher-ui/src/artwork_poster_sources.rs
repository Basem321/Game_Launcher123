//! Ordered art-source candidate lists for the 6-tier poster pipeline.
//! Pure list construction (no network). Foreign Steam AppIDs are never used.

use crate::artwork_commands::{is_foreign_steam_url, steam_capsule_url};
use crate::artwork_poster_compose::trim_transparent;
use radial_media::models::MediaResult;
use radial_media::steam_queue::SteamBrowseAssets;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct ArtSource {
    pub provider: String,
    pub url: String,
    pub local: Option<PathBuf>,
    pub origin: String,
}

impl ArtSource {
    pub fn remote(provider: &str, url: &str) -> Self {
        Self {
            provider: provider.to_owned(),
            url: url.to_owned(),
            local: None,
            origin: "remote".to_owned(),
        }
    }

    pub fn local_owned(provider: &str, path: PathBuf, origin: &str) -> Self {
        Self {
            provider: provider.to_owned(),
            url: String::new(),
            local: Some(path),
            origin: origin.to_owned(),
        }
    }
}

pub fn valid_steam_id(app_id: &str) -> bool {
    app_id
        .trim()
        .parse::<u64>()
        .is_ok_and(|n| n > 0 && n != 480)
}

pub fn is_remote(url: &str) -> bool {
    let l = url.trim().to_ascii_lowercase();
    l.starts_with("https://") || l.starts_with("http://")
}

pub fn provider_label(raw: &str, url: &str) -> String {
    let u = url.to_ascii_lowercase();
    if u.contains("steamgriddb.com/") {
        return "SteamGridDB".to_owned();
    }
    if u.contains("steamstatic.com/") || u.contains("akamaized.net/") {
        return "Steam".to_owned();
    }
    if u.contains("igdb.com/") {
        return "IGDB".to_owned();
    }
    let s = raw.trim();
    if s.is_empty() {
        "Resolver".to_owned()
    } else {
        s.to_owned()
    }
}

pub fn steam_store_asset_url(app_id: &str, file: &str) -> Option<String> {
    let id = app_id.trim();
    if !valid_steam_id(id) {
        return None;
    }
    Some(format!(
        "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{id}/{file}"
    ))
}

fn legacy_steam_url(app_id: &str, file: &str) -> Option<String> {
    let id = app_id.trim();
    if !valid_steam_id(id) {
        return None;
    }
    Some(format!(
        "https://cdn.akamai.steamstatic.com/steam/apps/{id}/{file}"
    ))
}

fn push_remote(out: &mut Vec<ArtSource>, provider: &str, url: &str, art_app_id: &str) {
    let u = url.trim();
    if u.is_empty() || !is_remote(u) || is_foreign_steam_url(u, art_app_id) {
        return;
    }
    if out.iter().any(|s| s.url == u) {
        return;
    }
    out.push(ArtSource::remote(provider, u));
}

/// Tier 2 real portrait cover candidates for one game's media.
pub fn portrait_sources(
    media: &MediaResult,
    art_app_id: &str,
    browse: Option<&SteamBrowseAssets>,
) -> Vec<ArtSource> {
    let mut out: Vec<ArtSource> = Vec::new();
    let cover = media.cover_url.trim();
    if is_remote(cover) {
        if cover.contains("/t_cover_big/") {
            push_remote(
                &mut out,
                &provider_label(&media.image_source, cover),
                &cover.replace("/t_cover_big/", "/t_cover_big_2x/"),
                art_app_id,
            );
        }
        push_remote(
            &mut out,
            &provider_label(&media.image_source, cover),
            cover,
            art_app_id,
        );
    }
    for c in &media.portrait_candidates {
        push_remote(
            &mut out,
            &provider_label(&c.source, &c.url),
            &c.url,
            art_app_id,
        );
    }
    if let Some(b) = browse {
        for u in [&b.library_capsule_2x, &b.library_capsule]
            .into_iter()
            .flatten()
        {
            push_remote(&mut out, "Steam", u, art_app_id);
        }
    }
    if let Some(u) = steam_store_asset_url(art_app_id, "library_600x900.jpg") {
        push_remote(&mut out, "Steam", &u, art_app_id);
    }
    if let Some(u) = steam_capsule_url(art_app_id) {
        push_remote(&mut out, "Steam", &u, art_app_id);
    }
    out
}

/// Tier 4 wide hero sources (Steam library_hero + SteamGridDB/IGDB heroes).
pub fn hero_sources(
    media: &MediaResult,
    art_app_id: &str,
    browse: Option<&SteamBrowseAssets>,
) -> Vec<ArtSource> {
    let mut out: Vec<ArtSource> = Vec::new();
    if let Some(b) = browse {
        for u in [&b.library_hero_2x, &b.library_hero].into_iter().flatten() {
            push_remote(&mut out, "Steam", u, art_app_id);
        }
    }
    if let Some(u) = steam_store_asset_url(art_app_id, "library_hero.jpg") {
        push_remote(&mut out, "Steam", &u, art_app_id);
    }
    for c in &media.background_candidates {
        push_remote(
            &mut out,
            &provider_label(&c.source, &c.url),
            &c.url,
            art_app_id,
        );
    }
    push_remote(
        &mut out,
        &provider_label(&media.image_source, &media.hero_url),
        &media.hero_url,
        art_app_id,
    );
    if let Some(u) = legacy_steam_url(art_app_id, "library_hero.jpg") {
        push_remote(&mut out, "Steam", &u, art_app_id);
    }
    out
}

/// Tier 4 logo sources (Steam logo.png real asset URL + SteamGridDB logo).
pub fn logo_sources(media: &MediaResult, art_app_id: &str) -> Vec<ArtSource> {
    let mut out: Vec<ArtSource> = Vec::new();
    if let Some(u) = steam_store_asset_url(art_app_id, "logo.png") {
        push_remote(&mut out, "Steam", &u, art_app_id);
    }
    push_remote(
        &mut out,
        &provider_label("SteamGridDB", &media.logo_url),
        &media.logo_url,
        art_app_id,
    );
    if let Some(u) = legacy_steam_url(art_app_id, "logo.png") {
        push_remote(&mut out, "Steam", &u, art_app_id);
    }
    out
}

/// Tier 5 banner sources: linked stored banner, own poster/header, heroes, own root banner.
pub fn banner_sources(
    media: &MediaResult,
    art_app_id: &str,
    browse: Option<&SteamBrowseAssets>,
    cached_banner: Option<ArtSource>,
    own_banner: Option<PathBuf>,
) -> Vec<ArtSource> {
    let mut out: Vec<ArtSource> = Vec::new();
    if let Some(cached) = cached_banner {
        if !out
            .iter()
            .any(|s| s.local.is_some() && s.local == cached.local)
        {
            out.push(cached);
        }
    }
    push_remote(
        &mut out,
        &provider_label("Steam", &media.poster_url),
        &media.poster_url,
        art_app_id,
    );
    if let Some(b) = browse {
        if let Some(h) = &b.header {
            push_remote(&mut out, "Steam", h, art_app_id);
        }
    }
    if let Some(u) = steam_store_asset_url(art_app_id, "header.jpg") {
        push_remote(&mut out, "Steam", &u, art_app_id);
    }
    for c in &media.background_candidates {
        push_remote(
            &mut out,
            &provider_label(&c.source, &c.url),
            &c.url,
            art_app_id,
        );
    }
    push_remote(
        &mut out,
        &provider_label(&media.image_source, &media.hero_url),
        &media.hero_url,
        art_app_id,
    );
    if let Some(u) = legacy_steam_url(art_app_id, "header.jpg") {
        push_remote(&mut out, "Steam", &u, art_app_id);
    }
    if let Some(path) = own_banner {
        let in_launcher_subdir = path.ancestors().skip(1).any(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("launcher"))
        });
        if !in_launcher_subdir && !out.iter().any(|s| s.local.as_ref() == Some(&path)) {
            out.push(ArtSource::local_owned("Local", path, "own-banner"));
        }
    }
    out
}

pub fn is_real_portrait(img: &image::DynamicImage) -> bool {
    img.width() >= 200 && img.height() >= 300 && img.height() > img.width()
}

/// Convert arbitrary fetched logo bytes into valid PNG bytes (trimmed of alpha border
/// only during composition so original aspect is preserved). Never cuts the logo.
pub fn logo_png_bytes(bytes: &[u8]) -> Option<Vec<u8>> {
    crate::artwork_commands::image_extension(bytes)?;
    let img = image::load_from_memory(bytes).ok()?;
    let trimmed = trim_transparent(&img);
    if trimmed.width() == 0 || trimmed.height() == 0 {
        return None;
    }
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

pub fn redacted_url(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    match url::Url::parse(raw) {
        Ok(mut u) => {
            u.set_query(None);
            u.set_fragment(None);
            u.to_string()
        }
        Err(_) => raw.split(['?', '#']).next().unwrap_or(raw).to_owned(),
    }
}
