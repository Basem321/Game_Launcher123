//! Online media service chain (IGDB first, SteamGridDB art second) plus the
//! hidden developer own-key path. Split from `resolver.rs` for line limits.

use super::*;
use crate::sources::igdb::resolve_igdb_with_endpoints;
use crate::sources::sgdb::resolve_sgdb_with_endpoints;
use crate::sources::worker::{resolve_worker_igdb, resolve_worker_sgdb};
use radial_core::naming::NameCandidate;

impl<'a> MediaResolver<'a> {
    pub fn with_online(mut self, online: OnlineMediaConfig, circuit: CircuitBreaker) -> Self {
        self.online = online;
        self.worker_circuit = circuit;
        self
    }

    pub fn with_developer_keys(mut self, enabled: bool) -> Self {
        self.developer_keys = enabled;
        self
    }

    /// Persist resolved provider ids permanently so later runs call only
    /// `/v1/game/{id}` and `/v1/sgdb/art/{id}`.
    pub(super) fn remember_resolved_ids(&mut self, cache_key: &str, merged: &MediaResult) {
        let mut changed = false;
        if !merged.igdb_game_id.trim().is_empty() {
            changed |= self.resolved_ids.set_igdb(cache_key, &merged.igdb_game_id);
        }
        if !merged.steam_grid_db_game_id.trim().is_empty() {
            changed |= self
                .resolved_ids
                .set_sgdb(cache_key, &merged.steam_grid_db_game_id);
        }
        if changed {
            let _ = self.resolved_ids.save(&self.paths.resolved_ids_file);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn resolve_igdb_source(
        &mut self,
        unique_id: &str,
        cache_key: &str,
        effective_name: &str,
        effective_app_id: Option<&str>,
        ov: Option<&OverrideEntry>,
        candidates: &[NameCandidate],
        merged: &mut MediaResult,
    ) {
        let igdb_ov = ov.map(|o| o.igdb_game_id.clone());
        if self.developer_keys {
            let (creds, clock, sleep_fn) = (self.creds.clone(), self.clock, self.sleep_fn);
            let mut igdb_state = std::mem::take(&mut self.igdb_state);
            let endpoints = self.endpoints.clone();
            let transport = self.transport;
            self.run_source(unique_id, effective_name, "IGDB", merged, |_, _| {
                resolve_igdb_with_endpoints(
                    effective_name,
                    igdb_ov.as_deref(),
                    candidates,
                    &creds,
                    &mut igdb_state,
                    clock,
                    sleep_fn,
                    transport,
                    &endpoints,
                )
            });
            self.igdb_state = igdb_state;
            if !merged.igdb_game_id.is_empty() {
                return;
            }
        }
        if !self.online.worker_active() {
            if !self.developer_keys {
                append_media_log(
                    &self.paths.log_file,
                    effective_name,
                    "IGDB",
                    "skipped: online media service disabled",
                    self.clock,
                );
            }
            return;
        }
        let stored = self
            .resolved_ids
            .get(cache_key)
            .map(|e| e.igdb_game_id.clone());
        let (online, circuit, endpoints) = (
            self.online.clone(),
            self.worker_circuit.clone(),
            self.endpoints.clone(),
        );
        let (transport, clock, sleep_fn) = (self.transport, self.clock, self.sleep_fn);
        self.run_source(unique_id, effective_name, "IGDB", merged, |_, _| {
            resolve_worker_igdb(
                effective_name,
                igdb_ov.as_deref(),
                stored.as_deref(),
                effective_app_id,
                candidates,
                &online,
                transport,
                clock,
                sleep_fn,
                &circuit,
                &endpoints,
            )
        });
        let mut ids_changed = self.resolved_ids.set_igdb(cache_key, &merged.igdb_game_id);
        if merged.igdb_game_id.trim().is_empty()
            && igdb_ov.as_deref().is_none_or(|s| s.trim().is_empty())
            && stored.as_deref().is_some_and(|s| !s.trim().is_empty())
        {
            ids_changed |= self.resolved_ids.clear_igdb(cache_key);
        }
        if ids_changed {
            let _ = self.resolved_ids.save(&self.paths.resolved_ids_file);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn resolve_sgdb_source(
        &mut self,
        unique_id: &str,
        cache_key: &str,
        effective_name: &str,
        effective_app_id: Option<&str>,
        ov: Option<&OverrideEntry>,
        candidates: &[NameCandidate],
        merged: &mut MediaResult,
    ) {
        let sgdb_ov = ov.map(|o| o.steam_grid_db_game_id.clone());
        if self.developer_keys {
            let (key, transport, endpoints) = (
                self.creds.steam_grid_db_api_key.clone(),
                self.transport,
                self.endpoints.clone(),
            );
            self.run_source(unique_id, effective_name, "SteamGridDB", merged, |_, _| {
                resolve_sgdb_with_endpoints(
                    effective_name,
                    sgdb_ov.as_deref(),
                    &key,
                    candidates,
                    transport,
                    &endpoints,
                )
            });
            if !merged.steam_grid_db_game_id.is_empty() {
                return;
            }
        }
        if !self.online.worker_active() {
            if !self.developer_keys {
                append_media_log(
                    &self.paths.log_file,
                    effective_name,
                    "SteamGridDB",
                    "skipped: online media service disabled",
                    self.clock,
                );
            }
            return;
        }
        let stored = self
            .resolved_ids
            .get(cache_key)
            .map(|e| e.steam_grid_db_game_id.clone());
        let (online, circuit) = (self.online.clone(), self.worker_circuit.clone());
        let (transport, clock, sleep_fn) = (self.transport, self.clock, self.sleep_fn);
        self.run_source(unique_id, effective_name, "SteamGridDB", merged, |_, _| {
            resolve_worker_sgdb(
                effective_name,
                sgdb_ov.as_deref(),
                stored.as_deref(),
                effective_app_id,
                candidates,
                &online,
                transport,
                clock,
                sleep_fn,
                &circuit,
            )
        });
        let mut ids_changed = self
            .resolved_ids
            .set_sgdb(cache_key, &merged.steam_grid_db_game_id);
        if merged.steam_grid_db_game_id.trim().is_empty()
            && sgdb_ov.as_deref().is_none_or(|s| s.trim().is_empty())
            && stored.as_deref().is_some_and(|s| !s.trim().is_empty())
        {
            ids_changed |= self.resolved_ids.clear_sgdb(cache_key);
        }
        if ids_changed {
            let _ = self.resolved_ids.save(&self.paths.resolved_ids_file);
        }
    }
}
