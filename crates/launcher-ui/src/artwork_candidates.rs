//! Candidate paths/URLs for card-artwork resolution: trusted local
//! roots, Game Groups art, shape classification and Steam AppID checks.

use super::thumb;
use std::path::{Path, PathBuf};

pub(crate) struct PickCandidate {
    pub source: String,
    pub url: String,
    pub local: Option<PathBuf>,
}

impl PickCandidate {
    pub(crate) fn remote(source: &str, url: &str) -> Self {
        Self {
            source: source.to_owned(),
            url: url.to_owned(),
            local: None,
        }
    }

    pub(crate) fn local(source: &str, path: PathBuf) -> Self {
        Self {
            source: source.to_owned(),
            url: String::new(),
            local: Some(path),
        }
    }
}

pub(crate) fn redacted_url(raw: &str) -> String {
    match url::Url::parse(raw) {
        Ok(mut parsed) => {
            parsed.set_query(None);
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => raw.split(['?', '#']).next().unwrap_or(raw).to_owned(),
    }
}

pub(crate) fn local_roots() -> Vec<PathBuf> {
    let mut roots = vec![crate::launcher_settings::data_dir()];
    if let Some(docs) = dirs::document_dir() {
        roots.push(docs.join("Game Groups").join("Art"));
    }
    roots
        .into_iter()
        .filter_map(|root| root.canonicalize().ok())
        .collect()
}

/// A resolver-supplied LOCAL path is usable only if it canonicalizes
/// under a trusted root (app data dir or Game Groups art folder).
pub(crate) fn validated_local_file(candidate: &str, roots: &[PathBuf]) -> Option<PathBuf> {
    let path = Path::new(candidate.trim());
    if !path.is_file() {
        return None;
    }
    let canonical = path.canonicalize().ok()?;
    roots
        .iter()
        .any(|root| canonical.starts_with(root))
        .then_some(canonical)
}

/// User local artwork (Documents/Game Groups/Art/<label>.jpg),
/// constructed server-side exactly like `get_local_game_art`.
pub(crate) fn local_groups_art(label: &str) -> Option<PathBuf> {
    let label = label.trim();
    if label.is_empty() {
        return None;
    }
    let safe: String = label
        .chars()
        .map(|ch| if "\\/:*?\"<>|".contains(ch) { ' ' } else { ch })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if safe.is_empty() {
        return None;
    }
    let path = dirs::document_dir()?
        .join("Game Groups")
        .join("Art")
        .join(format!("{safe}.jpg"));
    path.is_file().then_some(path)
}

pub(crate) fn read_dimensions(bytes: &[u8]) -> (u32, u32) {
    crate::artwork_dims::image_dimensions(bytes).unwrap_or((0, 0))
}

pub(crate) fn is_portrait_dimensions(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && !thumb::is_landscape_ratio(width, height)
}

/// Local-candidate pass: first usable portrait local file wins;
/// otherwise the first usable local landscape is used.
#[cfg(test)]
pub(crate) fn thumb_from_local_candidates(
    dir: &Path,
    stem: &str,
    candidates: &[String],
    roots: &[PathBuf],
) -> Option<String> {
    let mut landscape: Option<PathBuf> = None;
    for candidate in candidates {
        if super::resolve::is_remote_candidate(candidate) {
            continue;
        }
        let Some(local) = validated_local_file(candidate, roots) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(&local) else {
            continue;
        };
        let (width, height) = read_dimensions(&bytes);
        if is_portrait_dimensions(width, height) {
            return Some(super::card_artwork_path(dir, stem, &local));
        }
        if landscape.is_none() {
            landscape = Some(local);
        }
    }
    landscape.map(|local| super::card_artwork_path(dir, stem, &local))
}

/// Steam AppID embedded in an app-scoped Steam CDN/store asset URL.
pub(crate) fn steam_url_app_id(url: &str) -> Option<&str> {
    let marker = "/steam/apps/";
    let start = url.find(marker)? + marker.len();
    let rest = &url[start..];
    let end = rest.find('/').unwrap_or(rest.len());
    let id = &rest[..end];
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

/// True when `url` is Steam art for an AppID other than this game's.
pub(crate) fn is_foreign_steam_url(url: &str, own_app_id: &str) -> bool {
    let own = own_app_id.trim();
    if own.is_empty() {
        return false;
    }
    matches!(steam_url_app_id(url), Some(id) if id != own)
}

/// Classify a cached original from declared/actual pixel dimensions;
/// legacy sidecars without dimensions may have mislabeled URLs.
pub(crate) fn stored_is_landscape(
    dir: &Path,
    original_file: &str,
    width: u32,
    height: u32,
    source_url: &str,
) -> Option<bool> {
    if width > 0 && height > 0 {
        return Some(thumb::is_landscape_ratio(width, height));
    }
    let file = std::fs::File::open(dir.join(original_file)).ok()?;
    let mut prefix = Vec::new();
    use std::io::Read;
    file.take(65_536).read_to_end(&mut prefix).ok()?;
    if let Some((w, h)) = crate::artwork_dims::image_dimensions(&prefix) {
        return Some(thumb::is_landscape_ratio(w, h));
    }
    let lower = source_url.to_ascii_lowercase();
    let url_landscape = lower.contains("/header.jpg") || lower.contains("/heroes/");
    if url_landscape {
        return Some(true);
    }
    None
}
