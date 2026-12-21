//! Pure SteamGridDB artwork helpers (grid ranking + strict title identity).
//! Network access moved to the online media service; these pure functions
//! keep the existing ranking/identity contract unit-tested.

/// Pick the best SteamGridDB grid: portrait near 2:3 first, then the
/// largest area; score (community rating) only breaks near-ties.
#[cfg(test)]
pub(crate) fn select_grid_url(candidates: &[(String, i64, i64, f64)]) -> Option<String> {
    let portrait_ratio = |w: i64, h: i64| -> f64 {
        if w <= 0 || h <= 0 || h <= w {
            return f64::MAX;
        }
        ((2.0 / 3.0) - (w as f64 / h as f64)).abs()
    };
    candidates
        .iter()
        .filter(|(_, w, h, _)| *h > *w && *w >= 200 && *h >= 300)
        .max_by(|a, b| {
            portrait_ratio(b.1, b.2)
                .total_cmp(&portrait_ratio(a.1, a.2))
                .then_with(|| {
                    (a.1 * a.2)
                        .cmp(&(b.1 * b.2))
                        .then_with(|| a.3.total_cmp(&b.3))
                })
        })
        .map(|(url, _, _, _)| url.clone())
}

/// Strict title identity for artwork matching: lowercase
/// alphanumeric words only. Unlike the resolver's `NameNormalizer`,
/// edition/remaster words are NOT stripped, so "Game X" and
/// "Game X Remastered" never match each other here.
pub(crate) fn strict_title_key(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The single SteamGridDB id whose name strictly matches `title`.
/// Zero matches (unknown/similar-but-different) or several distinct
/// ids (ambiguous) both yield None â€” wrong artwork is never risked.
#[cfg(test)]
pub(crate) fn unique_strict_match_id(results: &[(String, u64)], title: &str) -> Option<u64> {
    let key = strict_title_key(title);
    if key.is_empty() {
        return None;
    }
    let mut found: Option<u64> = None;
    for (name, id) in results {
        if strict_title_key(name) == key {
            match found {
                None => found = Some(*id),
                Some(existing) if existing != *id => return None,
                _ => {}
            }
        }
    }
    found
}
