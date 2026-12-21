use super::*;

impl<'a> MediaResolver<'a> {
    #[cfg(test)]
    pub(crate) fn with_endpoints(mut self, endpoints: ProviderEndpoints) -> Self {
        self.endpoints = endpoints;
        self
    }

    pub fn on_rescan_game(&mut self, unique_id: &str, cache_key: &str) {
        self.cache.remove(cache_key);
        self.failures.clear_for_game(unique_id);
        let _ = save_media_cache(&self.paths.cache_file, &self.cache);
        if self.resolved_ids.remove(cache_key) {
            let _ = self.resolved_ids.save(&self.paths.resolved_ids_file);
        }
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
        self.failures.clear_for_game(unique_id);
        let _ = save_overrides(&self.paths.overrides_file, &self.overrides);
        let _ = save_media_cache(&self.paths.cache_file, &self.cache);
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
