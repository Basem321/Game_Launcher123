use super::*;

/// Strict title identity: lowercase alphanumeric words only, so edition
/// words ("Demo", "Remastered") are never stripped.
fn strict_title_eq(a: &str, b: &str) -> bool {
    let key = |s: &str| {
        s.to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let (ka, kb) = (key(a), key(b));
    !ka.is_empty() && ka == kb
}

/// True when a cached media entry can stand for an explicit Fix Match
/// override. A stale entry with conflicting ids, or one missing the
/// overridden id without the override's portrait cover, is re-resolved.
pub(super) fn override_consistent(ov: Option<&OverrideEntry>, hit: &MediaResult) -> bool {
    let Some(ov) = ov else {
        return true;
    };
    let want = [
        ov.igdb_game_id.trim(),
        ov.steam_grid_db_game_id.trim(),
        ov.app_id.trim(),
    ];
    let got = [
        hit.igdb_game_id.trim(),
        hit.steam_grid_db_game_id.trim(),
        hit.app_id.trim(),
    ];
    if want
        .iter()
        .zip(got.iter())
        .any(|(w, g)| !w.is_empty() && !g.is_empty() && w != g)
    {
        return false;
    }
    let missing_id = want
        .iter()
        .zip(got.iter())
        .any(|(w, g)| !w.is_empty() && g.is_empty());
    if !missing_id {
        return true;
    }
    let has_cover = !hit.cover_url.trim().is_empty() && !hit.cover_url.contains("/header.jpg");
    has_cover && strict_title_eq(&ov.display_name, &hit.title)
}

impl<'a> MediaResolver<'a> {
    #[cfg(test)]
    pub(crate) fn with_endpoints(mut self, endpoints: ProviderEndpoints) -> Self {
        self.endpoints = endpoints;
        self
    }

    #[cfg(test)]
    pub(crate) fn with_steam_queue(mut self, queue: crate::steam_queue::SteamRequestQueue) -> Self {
        self.steam_queue = queue;
        self
    }

    pub fn on_rescan_game(&mut self, unique_id: &str, cache_key: &str) {
        // Keep the old entry in `previous_cache` as non-destructive fallback:
        // drop only the active cache hit and negative failure blocks so
        // providers re-run, and only replace on disk when a valid new result lands.
        if let Some(prev) = self.cache.remove(cache_key) {
            self.previous_cache
                .entry(cache_key.to_owned())
                .or_insert(prev);
        }
        self.failures.clear_for_game(unique_id);
        let uid = unique_id.to_owned();
        let _ = MediaFailureCache::update_transaction(&self.paths.failure_cache_file, |cache| {
            cache.clear_for_game(&uid);
            Ok(())
        });
    }

    pub fn on_fix_match(
        &mut self,
        unique_id: &str,
        app_id: &str,
        display_name: &str,
        cache_key: &str,
    ) -> bool {
        if !set_steam_override(&mut self.overrides, unique_id, app_id, display_name) {
            return false;
        }
        self.cache.remove(cache_key);
        self.previous_cache.remove(cache_key);
        self.failures.clear_for_game(unique_id);
        let _ = save_overrides(&self.paths.overrides_file, &self.overrides);
        let keys = [cache_key.to_owned()];
        let _ = crate::cache::remove_media_cache_keys(&self.paths.cache_file, &keys);
        if self.resolved_ids.remove(cache_key) {
            let _ = self.resolved_ids.save(&self.paths.resolved_ids_file);
        }
        let uid = unique_id.to_owned();
        let _ = MediaFailureCache::update_transaction(&self.paths.failure_cache_file, |cache| {
            cache.clear_for_game(&uid);
            Ok(())
        });
        true
    }

    pub(super) fn run_source<F>(
        &mut self,
        unique_id: &str,
        title: &str,
        source_name: &str,
        merged: &mut MediaResult,
        op: F,
    ) where
        F: FnOnce(&str, &str) -> SourceOutcome,
    {
        if let Some((kind, remaining_h)) =
            self.failures.is_blocked(unique_id, source_name, self.clock)
        {
            if matches!(
                kind,
                MediaFailureKind::Network
                    | MediaFailureKind::RateLimited
                    | MediaFailureKind::InvalidKey
            ) {
                self.blocked_transient_in_resolve = true;
            }
            append_media_log(
                &self.paths.log_file,
                title,
                source_name,
                &format!(
                    "skipped: cached {} (retry after {:.1}h)",
                    kind.as_str(),
                    remaining_h
                ),
                self.clock,
            );
            return;
        }
        match op(unique_id, title) {
            SourceOutcome::Found(found) => {
                append_media_log(&self.paths.log_file, title, source_name, "hit", self.clock);
                merge_into(merged, found);
            }
            SourceOutcome::Skipped { reason } => {
                append_media_log(
                    &self.paths.log_file,
                    title,
                    source_name,
                    &reason,
                    self.clock,
                );
            }
            SourceOutcome::Failed { kind, reason } => {
                append_media_log(
                    &self.paths.log_file,
                    title,
                    source_name,
                    &reason,
                    self.clock,
                );
                // BUG-061: the old condition was a tautology recording
                // everything. Keyless sources (Steam/Wikipedia) can never
                // produce an InvalidKey verdict (their 401/403, e.g. WAF
                // pages, is a transient Network failure instead).
                let keyless = matches!(source_name, "Steam" | "Wikipedia");
                let kind = if keyless && kind == MediaFailureKind::InvalidKey {
                    MediaFailureKind::Network
                } else {
                    kind
                };
                self.failures
                    .record(unique_id, source_name, kind, self.clock);
                self.pending_failure_records.push((
                    unique_id.to_owned(),
                    source_name.to_owned(),
                    kind,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{override_consistent, OverrideEntry};
    use crate::models::MediaResult;

    fn hit(title: &str, igdb: &str, sgdb: &str, app: &str, cover: &str) -> MediaResult {
        MediaResult {
            title: title.to_owned(),
            igdb_game_id: igdb.to_owned(),
            steam_grid_db_game_id: sgdb.to_owned(),
            app_id: app.to_owned(),
            cover_url: cover.to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn stale_override_cache_without_matching_id_or_cover_is_rejected() {
        let ov = OverrideEntry {
            display_name: "Run Rob Run!".to_owned(),
            igdb_game_id: "125608".to_owned(),
            ..Default::default()
        };
        let stale = hit("ROB RUN", "", "", "4262460", "");
        assert!(!override_consistent(Some(&ov), &stale));
        let fresh = hit(
            "Run Rob Run!",
            "125608",
            "5529636",
            "4262460",
            "https://cdn2.steamgriddb.com/grid/x.png",
        );
        assert!(override_consistent(Some(&ov), &fresh));
        assert!(override_consistent(None, &stale));
    }

    #[test]
    fn missing_sgdb_id_is_accepted_only_with_portrait_cover_and_strict_title() {
        let ov = OverrideEntry {
            display_name: "Mayday Airways".to_owned(),
            steam_grid_db_game_id: "5559063".to_owned(),
            ..Default::default()
        };
        let cover = "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/codv80.jpg";
        let ok = hit("Mayday Airways", "428713", "", "5480890", cover);
        assert!(override_consistent(Some(&ov), &ok));
        let demo_title = hit("Mayday Airways Demo", "428713", "", "5480890", cover);
        assert!(!override_consistent(Some(&ov), &demo_title));
        let banner_only = hit("Mayday Airways", "428713", "", "5480890", "");
        assert!(!override_consistent(Some(&ov), &banner_only));
        let conflict = hit("Mayday Airways", "428713", "999", "5480890", cover);
        assert!(!override_consistent(Some(&ov), &conflict));
    }
}
