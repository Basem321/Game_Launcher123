//! Name-keyed cached-media fallback cover with strict title provenance.
//!
//! Older caches stored media under the game name (no unique id). A cover
//! from such an entry is used only when the provider's actually matched
//! title strictly equals the effective title (Fix Match display name when
//! present, otherwise the library name). Edition words are never stripped.

use radial_media::models::MediaResult;
use std::path::Path;

pub(crate) struct NameKeyedCover {
    pub cover_url: String,
    pub matched_title: String,
}

/// True when the resolver already produced a portrait source that belongs
/// to this game: a cover/portrait URL that is not Steam art for another
/// AppID (a foreign Steam cover must not suppress the strict fallback).
pub(crate) fn has_usable_art(media: &MediaResult, own_app_id: &str) -> bool {
    let usable = |url: &str| {
        let url = url.trim();
        !url.is_empty() && !crate::artwork_commands::is_foreign_steam_url(url, own_app_id)
    };
    usable(&media.cover_url)
        || media
            .portrait_candidates
            .iter()
            .any(|candidate| usable(&candidate.url))
}

fn matched_title_from_lookup(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("matched ")?;
    let end = rest.find(" (")?;
    let title = rest[..end].trim();
    (!title.is_empty()).then_some(title)
}

/// Strict title match against the name-keyed IGDB entry's cover URL.
pub(crate) fn strict_name_keyed_cover(
    root: &Path,
    name: &str,
    effective_title: &str,
) -> Option<NameKeyedCover> {
    let raw = std::fs::read_to_string(root.join("Cache").join("cache.json")).ok()?;
    let cache: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let entry = cache.get(name.trim())?;
    let key = crate::artwork_commands::strict_title_key;
    let entry_title = entry.get("Title").and_then(|v| v.as_str()).unwrap_or("");
    if key(entry_title) != key(name) {
        return None;
    }
    let lookup = entry
        .get("IgdbLookupResult")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let matched = matched_title_from_lookup(lookup).unwrap_or(entry_title);
    let want = key(effective_title);
    if want.is_empty() || key(matched) != want {
        return None;
    }
    let cover = entry
        .get("CoverUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if !cover.starts_with("https://images.igdb.com/") {
        return None;
    }
    Some(NameKeyedCover {
        cover_url: cover.to_owned(),
        matched_title: matched.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::strict_name_keyed_cover;

    fn fixture(tag: &str, entry: serde_json::Value) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "radiallauncher-namecover-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Cache")).unwrap();
        std::fs::write(
            dir.join("Cache").join("cache.json"),
            serde_json::json!({ "Mayday Airways Demo": entry }).to_string(),
        )
        .unwrap();
        dir
    }

    fn mayday_entry() -> serde_json::Value {
        serde_json::json!({
            "Title": "Mayday Airways Demo",
            "IgdbLookupResult": "matched Mayday Airways (100%) with candidate 'Mayday Airways' after 2 candidate search(es); artwork=28, video=YouTube",
            "CoverUrl": "https://images.igdb.com/igdb/image/upload/t_cover_big/codv80.jpg"
        })
    }

    #[test]
    fn demo_name_does_not_strictly_match_full_game_cover() {
        let dir = fixture("demo", mayday_entry());
        assert!(
            strict_name_keyed_cover(&dir, "Mayday Airways Demo", "Mayday Airways Demo").is_none()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn override_display_name_matching_provider_title_uses_cover_with_provenance() {
        let dir = fixture("override", mayday_entry());
        let found = strict_name_keyed_cover(&dir, "Mayday Airways Demo", "Mayday Airways").unwrap();
        assert_eq!(found.matched_title, "Mayday Airways");
        assert!(found.cover_url.ends_with("/codv80.jpg"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn foreign_steam_cover_does_not_count_as_usable_portrait_art() {
        use super::has_usable_art;
        use radial_media::models::MediaResult;
        let mut media = MediaResult::default();
        assert!(!has_usable_art(&media, "5480890"));
        media.cover_url =
            "https://cdn.akamai.steamstatic.com/steam/apps/5460910/library_600x900.jpg".to_owned();
        assert!(!has_usable_art(&media, "5480890"));
        assert!(has_usable_art(&media, "5460910"));
        media.cover_url =
            "https://images.igdb.com/igdb/image/upload/t_cover_big/codv80.jpg".to_owned();
        assert!(has_usable_art(&media, "5480890"));
        media.cover_url.clear();
        media.portrait_candidates = vec![radial_media::models::GameMediaImageCandidate {
            url: "https://cdn2.steamgriddb.com/grid/x.png".to_owned(),
            ..Default::default()
        }];
        assert!(has_usable_art(&media, "5480890"));
    }

    #[test]
    fn non_igdb_cover_and_mismatched_entry_title_are_rejected() {
        let mut entry = mayday_entry();
        entry["CoverUrl"] = serde_json::json!("https://evil.example/cover.jpg");
        let dir = fixture("host", entry);
        assert!(strict_name_keyed_cover(&dir, "Mayday Airways Demo", "Mayday Airways").is_none());
        let _ = std::fs::remove_dir_all(&dir);

        let mut entry = mayday_entry();
        entry["Title"] = serde_json::json!("Some Other Game");
        let dir = fixture("title", entry);
        assert!(strict_name_keyed_cover(&dir, "Mayday Airways Demo", "Mayday Airways").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
