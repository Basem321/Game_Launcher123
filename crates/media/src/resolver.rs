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

pub struct MediaResolver<'a> {
    pub paths: MediaPaths,
    pub creds: MediaCredentials,
    pub clock: &'a dyn Clock,
    pub transport: &'a dyn HttpTransport,
    pub sleep_fn: &'a dyn Fn(i64),
    pub igdb_state: IgdbClientState,
    pub cache: HashMap<String, MediaResult>,
    pub failures: MediaFailureCache,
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
            overrides,
            resolutions,
        }
    }

    pub fn on_credentials_changed(&mut self, new_creds: MediaCredentials) {
        self.creds = new_creds;
        self.igdb_state.invalidate_token();
        self.failures.clear_all();
        let _ = self.failures.save(&self.paths.failure_cache_file);
    }

    pub fn on_rescan_game(&mut self, unique_id: &str, cache_key: &str) {
        self.cache.remove(cache_key);
        self.failures.clear_for_game(unique_id);
        let _ = save_media_cache(&self.paths.cache_file, &self.cache);
        let _ = self.failures.save(&self.paths.failure_cache_file);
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
        let _ = self.failures.save(&self.paths.failure_cache_file);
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

        // 2. IGDB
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

        // 3. Media Proxy (optional)
        if !merged.has_image() || !merged.has_video() {
            let proxy_url = self.creds.media_proxy_url.clone();
            let transport = self.transport;
            self.run_source(unique_id, effective_name, "Proxy", &mut merged, |_, _| {
                resolve_proxy(effective_name, &proxy_url, &candidates, transport)
            });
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
        self.cache.insert(cache_key, merged.clone());
        let _ = save_media_cache(&self.paths.cache_file, &self.cache);
        let _ = self.failures.save(&self.paths.failure_cache_file);
        merged
    }

    fn run_source<F>(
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
                if !matches!(kind, MediaFailureKind::InvalidKey)
                    || kind == MediaFailureKind::InvalidKey
                {
                    self.failures
                        .record(unique_id, source_name, kind, self.clock);
                }
            }
        }
    }
}

fn merge_into(dst: &mut MediaResult, src: MediaResult) {
    let src_has_image = src.has_image();
    let src_has_video = src.has_video();
    if dst.source.is_empty() {
        dst.source = src.source;
    }
    if dst.app_id.is_empty() {
        dst.app_id = src.app_id;
    }
    if dst.igdb_game_id.is_empty() {
        dst.igdb_game_id = src.igdb_game_id;
    }
    if dst.steam_grid_db_game_id.is_empty() {
        dst.steam_grid_db_game_id = src.steam_grid_db_game_id;
    }
    if dst.genre.is_empty() {
        dst.genre = src.genre;
    }
    if dst.description.is_empty() {
        dst.description = src.description;
    }
    if !dst.has_image() && src_has_image {
        dst.hero_url = src.hero_url;
        dst.poster_url = src.poster_url;
        dst.cover_url = src.cover_url;
        dst.image_source = src.image_source;
        dst.background_candidates = src.background_candidates;
    }
    if dst.logo_url.is_empty() {
        dst.logo_url = src.logo_url;
    }
    if !dst.has_video() && src_has_video {
        dst.video_url = src.video_url;
        dst.video_type = src.video_type;
        dst.video_ids = src.video_ids;
        dst.video_source = src.video_source;
    }
}
