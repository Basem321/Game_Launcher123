use crate::cache::{
    append_media_log, load_media_cache, load_overrides, load_resolution_cache, save_media_cache,
    save_overrides, save_resolution_cache, set_steam_override, MediaPaths,
};
use crate::failure_cache::{MediaFailureCache, MediaFailureKind};
use crate::models::{
    CachedResolution, HttpTransport, MediaCredentials, MediaResult, OverrideEntry,
};
use crate::sources::igdb::{resolve_igdb, IgdbClientState};
use crate::sources::local::build_local_fallback;
use crate::sources::proxy::resolve_proxy;
use crate::sources::sgdb::resolve_sgdb;
use crate::sources::steam::resolve_steam;
use crate::sources::wikipedia::resolve_wikipedia;
use crate::sources::SourceOutcome;
use crate::time::{format_iso_utc_ms, Clock};
use radial_core::naming::NameCandidateGenerator;
use std::collections::HashMap;

#[path = "resolver_merge.rs"]
mod resolver_merge;
use resolver_merge::merge_into;
#[path = "resolver_run.rs"]
mod resolver_run;

pub struct MediaResolver<'a> {
    pub paths: MediaPaths,
    pub creds: MediaCredentials,
    pub clock: &'a dyn Clock,
    pub transport: &'a dyn HttpTransport,
    pub sleep_fn: &'a dyn Fn(i64),
    pub igdb_state: IgdbClientState,
    pub cache: HashMap<String, MediaResult>,
    pub failures: MediaFailureCache,
    /// Failure deltas recorded during this resolve, persisted via
    /// one `update_transaction` at the end (never by overwriting
    /// the file from this process's loaded snapshot).
    pub pending_failure_records: Vec<(String, String, MediaFailureKind)>,
    pub overrides: HashMap<String, OverrideEntry>,
    pub resolutions: HashMap<String, CachedResolution>,
}

impl<'a> MediaResolver<'a> {
    pub fn load(
        paths: MediaPaths,
        creds: MediaCredentials,
        clock: &'a dyn Clock,
        transport: &'a dyn HttpTransport,
        sleep_fn: &'a dyn Fn(i64),
    ) -> Self {
        let cache = load_media_cache(&paths.cache_file, clock);
        let failures = MediaFailureCache::load(&paths.failure_cache_file);
        let overrides = load_overrides(&paths.overrides_file);
        let resolutions = load_resolution_cache(&paths.resolution_cache_file, clock);
        Self {
            paths,
            creds,
            clock,
            transport,
            sleep_fn,
            igdb_state: IgdbClientState::default(),
            cache,
            failures,
            pending_failure_records: Vec::new(),
            overrides,
            resolutions,
        }
    }

    pub fn on_credentials_changed(&mut self, new_creds: MediaCredentials) {
        self.creds = new_creds;
        self.igdb_state.invalidate_token();
        self.failures.clear_all();
        let _ = MediaFailureCache::update_transaction(&self.paths.failure_cache_file, |cache| {
            cache.clear_all();
            Ok(())
        });
        // BUG-056: drop cached no-artwork placeholders written by older
        // builds so new credentials can actually resolve artwork now.
        let before = self.cache.len();
        self.cache
            .retain(|_, entry| entry.has_image() || entry.has_video());
        if self.cache.len() != before {
            let _ = save_media_cache(&self.paths.cache_file, &self.cache);
        }
    }

    pub fn on_rescan_game(&mut self, unique_id: &str, cache_key: &str) {
        self.cache.remove(cache_key);
        self.failures.clear_for_game(unique_id);
        let _ = save_media_cache(&self.paths.cache_file, &self.cache);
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
        let uid = unique_id.to_owned();
        let _ = MediaFailureCache::update_transaction(&self.paths.failure_cache_file, |cache| {
            cache.clear_for_game(&uid);
            Ok(())
        });
        true
    }

    pub fn resolve(
        &mut self,
        unique_id: &str,
        raw_name: &str,
        known_steam_app_id: Option<&str>,
    ) -> MediaResult {
        let cache_key = if unique_id.trim().is_empty() {
            raw_name.trim().to_owned()
        } else {
            unique_id.trim().to_owned()
        };
        if let Some(hit) = self.cache.get(&cache_key) {
            return hit.clone();
        }

        let ov = self.overrides.get(unique_id).cloned();
        let effective_name = ov
            .as_ref()
            .map(|o| o.display_name.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(raw_name);
        let effective_app_id = ov
            .as_ref()
            .map(|o| o.app_id.trim())
            .filter(|s| !s.is_empty())
            .or(known_steam_app_id);

        let candidates = NameCandidateGenerator::generate(Some(effective_name), 6);
        let mut merged = MediaResult {
            title: effective_name.to_owned(),
            ..Default::default()
        };

        // 1. Steam (keyless)
        self.run_source(unique_id, effective_name, "Steam", &mut merged, |_, _| {
            resolve_steam(
                effective_name,
                effective_app_id,
                &candidates,
                self.transport,
            )
        });

        // 2. Media Proxy (optional, before IGDB per contract)
        if !merged.has_image() || !merged.has_video() {
            let proxy_url = self.creds.media_proxy_url.clone();
            let proxy_token = self.creds.media_proxy_token.clone();
            let transport = self.transport;
            self.run_source(unique_id, effective_name, "Proxy", &mut merged, |_, _| {
                resolve_proxy(
                    effective_name,
                    &proxy_url,
                    &proxy_token,
                    &candidates,
                    transport,
                )
            });
        }

        // 3. IGDB
        if !merged.has_image() || !merged.has_video() {
            let igdb_ov = ov.as_ref().map(|o| o.igdb_game_id.clone());
            let creds = self.creds.clone();
            let clock = self.clock;
            let sleep_fn = self.sleep_fn;
            let transport = self.transport;
            let mut igdb_state = std::mem::take(&mut self.igdb_state);
            self.run_source(unique_id, effective_name, "IGDB", &mut merged, |_, _| {
                resolve_igdb(
                    effective_name,
                    igdb_ov.as_deref(),
                    &candidates,
                    &creds,
                    &mut igdb_state,
                    clock,
                    sleep_fn,
                    transport,
                )
            });
            self.igdb_state = igdb_state;
        }

        // 4. SteamGridDB
        if !merged.has_image() {
            let sgdb_ov = ov.as_ref().map(|o| o.steam_grid_db_game_id.clone());
            let key = self.creds.steam_grid_db_api_key.clone();
            let transport = self.transport;
            self.run_source(
                unique_id,
                effective_name,
                "SteamGridDB",
                &mut merged,
                |_, _| {
                    resolve_sgdb(
                        effective_name,
                        sgdb_ov.as_deref(),
                        &key,
                        &candidates,
                        transport,
                    )
                },
            );
        }

        // 5. Wikipedia
        if !merged.has_image() {
            let transport = self.transport;
            self.run_source(
                unique_id,
                effective_name,
                "Wikipedia",
                &mut merged,
                |_, _| resolve_wikipedia(effective_name, &candidates, transport),
            );
        }

        // 6. Local fallback
        if !merged.has_image() {
            let fb = build_local_fallback(effective_name);
            merge_into(&mut merged, fb);
            append_media_log(
                &self.paths.log_file,
                effective_name,
                "Local",
                "fallback applied",
                self.clock,
            );
        }

        merged.cached_at = format_iso_utc_ms(self.clock.now_unix_ms());
        if !merged.app_id.is_empty() {
            self.resolutions.insert(
                unique_id.to_owned(),
                CachedResolution {
                    app_id: Some(merged.app_id.clone()),
                    display_name: merged.title.clone(),
                    confidence: 1.0,
                    method: String::from("MediaPipeline"),
                    cached_at: merged.cached_at.clone(),
                    resolver_version: 2,
                },
            );
            let _ = save_resolution_cache(&self.paths.resolution_cache_file, &self.resolutions);
        }
        // BUG-056: only real artwork/video results enter the 30-day
        // success cache. A local/no-image fallback (offline, no keys)
        // must be retried next time, not frozen for a month â€” and
        // adding valid credentials later must revive artwork.
        if merged.has_image() || merged.has_video() {
            self.cache.insert(cache_key, merged.clone());
            let _ = save_media_cache(&self.paths.cache_file, &self.cache);
        }
        // Persist only THIS resolve's failure deltas, merged into
        // the latest committed file under the transaction lock —
        // never a whole-snapshot overwrite from our loaded copy.
        if !self.pending_failure_records.is_empty() {
            let pending = std::mem::take(&mut self.pending_failure_records);
            let clock = self.clock;
            let _ =
                MediaFailureCache::update_transaction(&self.paths.failure_cache_file, |cache| {
                    for (uid, source, kind) in &pending {
                        cache.record(uid, source, *kind, clock);
                    }
                    Ok(())
                });
        }
        merged
    }
}
