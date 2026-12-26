use crate::cache::{
    append_media_log, load_media_cache, load_media_cache_raw, load_overrides,
    load_resolution_cache, save_overrides, update_media_cache_entry, update_resolution_cache_entry,
    MediaPaths,
};
use crate::failure_cache::{MediaFailureCache, MediaFailureKind};
use crate::models::{
    CachedResolution, HttpTransport, MediaCredentials, MediaResult, OverrideEntry,
};
use crate::online::OnlineMediaConfig;
use crate::resolved_ids::ResolvedIds;
use crate::sources::endpoints::ProviderEndpoints;
use crate::sources::igdb::IgdbClientState;
use crate::sources::local::build_local_fallback;
use crate::sources::steam::resolve_steam_queued;
use crate::sources::wikipedia::resolve_wikipedia_with_endpoints;
use crate::sources::SourceOutcome;
use crate::steam_queue::SteamRequestQueue;
use crate::time::{format_iso_utc_ms, Clock};
use crate::worker_client::CircuitBreaker;
use radial_core::naming::NameCandidateGenerator;
use std::collections::HashMap;

#[path = "resolver_merge.rs"]
mod resolver_merge;
use crate::cache::set_steam_override;
use resolver_merge::{merge_into, preserve_missing_fields};
#[path = "resolver_online.rs"]
mod resolver_online;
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
    /// All previously saved entries (including older matcher versions), kept
    /// only as a non-destructive fallback if a re-resolve fails or is partial.
    pub previous_cache: HashMap<String, MediaResult>,
    pub failures: MediaFailureCache,
    /// Failure deltas recorded during this resolve, persisted via one
    /// `update_transaction` at the end (never overwriting loaded snapshot).
    pub pending_failure_records: Vec<(String, String, MediaFailureKind)>,
    /// A provider skipped due to a transient failure block: result stays retryable.
    pub blocked_transient_in_resolve: bool,
    pub overrides: HashMap<String, OverrideEntry>,
    pub resolutions: HashMap<String, CachedResolution>,
    /// Resolved IGDB/SteamGridDB ids stored permanently per game.
    pub resolved_ids: ResolvedIds,
    /// Online media service (Worker) configuration; disabled by default
    /// until the launcher applies settings + the public Worker URL.
    pub online: OnlineMediaConfig,
    pub worker_circuit: CircuitBreaker,
    /// Shared Steam request queue (global in production; isolated per test).
    pub steam_queue: SteamRequestQueue,
    /// Developer-only own-key path (`RADIAL_MEDIA_DEV_OWN_KEYS=1`); never
    /// reachable from the normal UI, which has no key entry at all.
    pub developer_keys: bool,
    pub(crate) endpoints: ProviderEndpoints,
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
        let previous_cache = load_media_cache_raw(&paths.cache_file);
        let failures = MediaFailureCache::load(&paths.failure_cache_file);
        let overrides = load_overrides(&paths.overrides_file);
        let resolutions = load_resolution_cache(&paths.resolution_cache_file, clock);
        let resolved_ids = ResolvedIds::load(&paths.resolved_ids_file);
        Self {
            paths,
            creds,
            clock,
            transport,
            sleep_fn,
            igdb_state: IgdbClientState::default(),
            cache,
            previous_cache,
            failures,
            pending_failure_records: Vec::new(),
            blocked_transient_in_resolve: false,
            overrides,
            resolutions,
            resolved_ids,
            online: OnlineMediaConfig::default(),
            worker_circuit: CircuitBreaker::new(),
            steam_queue: SteamRequestQueue::global().clone(),
            developer_keys: false,
            endpoints: ProviderEndpoints::default(),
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
        // BUG-056: drop only no-artwork placeholders on disk; never wipe
        // unrelated preserved entries when clearing invalid cache hits.
        self.cache
            .retain(|_, entry| entry.has_image() || entry.has_video());
        let _ = crate::cache::retain_media_cache_art_entries(&self.paths.cache_file);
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
        let ov = self.overrides.get(unique_id).cloned();
        if let Some(hit) = self.cache.get(&cache_key) {
            if resolver_run::override_consistent(ov.as_ref(), hit) {
                return hit.clone();
            }
        }
        let failure_start = self.pending_failure_records.len();
        self.blocked_transient_in_resolve = false;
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

        // 1. IGDB through the online media service (developer own keys are a
        //    hidden opt-in path that takes precedence when enabled).
        self.resolve_igdb_source(
            unique_id,
            &cache_key,
            effective_name,
            effective_app_id,
            ov.as_ref(),
            &candidates,
            &mut merged,
        );

        // 2. SteamGridDB through the online media service (art only).
        self.resolve_sgdb_source(
            unique_id,
            &cache_key,
            effective_name,
            effective_app_id,
            ov.as_ref(),
            &candidates,
            &mut merged,
        );

        // 3. Steam keyless (metadata + video + verified asset ladder).
        let endpoints = self.endpoints.clone();
        let transport = self.transport;
        let steam_queue = self.steam_queue.clone();
        let clock = self.clock;
        let sleep_fn = self.sleep_fn;
        self.run_source(unique_id, effective_name, "Steam", &mut merged, |_, _| {
            resolve_steam_queued(
                effective_name,
                effective_app_id,
                &candidates,
                transport,
                &endpoints,
                &steam_queue,
                clock,
                sleep_fn,
            )
        });

        // Pick the best portrait cover and wide backdrop across every source
        // by declared resolution and aspect ratio before deciding fallbacks.
        crate::artwork_select::select_best_artwork(&mut merged);

        // 4. Wikipedia (last remote source, only when still no image).
        if !merged.has_image() {
            self.run_source(
                unique_id,
                effective_name,
                "Wikipedia",
                &mut merged,
                |_, _| {
                    resolve_wikipedia_with_endpoints(
                        effective_name,
                        &candidates,
                        transport,
                        &endpoints,
                    )
                },
            );
        }

        let had_new_data = resolver_merge::has_new_data(&merged);
        // 5. Local fallback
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

        crate::artwork_select::select_best_artwork(&mut merged);

        let had_transient_failure = self.blocked_transient_in_resolve
            || self.pending_failure_records[failure_start..]
                .iter()
                .any(|(_, _, k)| {
                    matches!(k, MediaFailureKind::RateLimited | MediaFailureKind::Network)
                });

        // Keep valid fields from a plausible previous entry when a re-resolve fails/is partial.
        if let Some(prev) = self.previous_cache.get(&cache_key) {
            let plausible =
                crate::migration::is_plausible_previous(effective_name, effective_app_id, prev);
            if ov.is_some() || plausible {
                // Keep preserved URLs verbatim (re-running select_best_artwork here
                // could overwrite prev's valid poster with a dead hero candidate).
                preserve_missing_fields(&mut merged, prev);
            }
        }

        merged.cached_at = format_iso_utc_ms(self.clock.now_unix_ms());
        merged.lookup_version = crate::cache::CURRENT_MATCHER_VERSION;
        merged.retryable = had_transient_failure
            || !had_new_data
            || (!merged.has_image() && merged.source.eq_ignore_ascii_case("Local"));
        if !merged.retryable {
            self.remember_resolved_ids(&cache_key, &merged);
            if !merged.app_id.is_empty() {
                let entry = CachedResolution {
                    app_id: Some(merged.app_id.clone()),
                    display_name: merged.title.clone(),
                    confidence: 1.0,
                    method: String::from("MediaPipeline"),
                    cached_at: merged.cached_at.clone(),
                    resolver_version: crate::cache::CURRENT_RESOLUTION_VERSION,
                };
                self.resolutions.insert(unique_id.to_owned(), entry.clone());
                let _ = update_resolution_cache_entry(
                    &self.paths.resolution_cache_file,
                    unique_id,
                    entry,
                );
            }
            if merged.has_image() || merged.has_video() {
                self.cache.insert(cache_key.clone(), merged.clone());
                self.previous_cache
                    .insert(cache_key.clone(), merged.clone());
                let _ =
                    update_media_cache_entry(&self.paths.cache_file, &cache_key, merged.clone());
            }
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
