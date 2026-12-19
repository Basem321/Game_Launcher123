//! Narrow, validated Tauri commands for the user-mode Network Path engine.
//! Mutations are gated on `network_path_engine`; rollback/stop/read-only
//! diagnostics stay available so the user can always recover or inspect.

pub(crate) mod routes;
pub(crate) mod simulation;

use crate::features::FeaturesConfig;
use crate::launcher_settings::data_dir;
use crate::network_path_routes::{journal_path, make_route_service};
use crate::network_path_store as store;
use radial_network_path::adapters::{enumerate_adapters, AdapterSnapshot};
use radial_network_path::capability::CapabilityReport;
use radial_network_path::config::{GameIntegrationProfile, SchedulingPolicy};
use radial_network_path::routes::RouteService;
use radial_network_path::simulation::{run_reference_scenario, SimulationSummary, REFERENCE_NOTE};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub const BOUNDARY_NOTE: &str = "User-mode explicit integration only: no packet interception, driver, DNS, firewall, adapter reset, or game-launch change. Custom remote peers and live multipath are unavailable; simulation is deterministic and loopback-only.";

pub struct SimulatorState {
    pub active: bool,
    pub summary: SimulationSummary,
}

pub struct RouteRuntime {
    pub path: PathBuf,
    pub service: RouteService,
}

#[derive(Default)]
pub struct Runtime {
    pub simulator: Option<SimulatorState>,
    pub route: Option<RouteRuntime>,
}

static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();

pub fn runtime() -> MutexGuard<'static, Runtime> {
    RUNTIME
        .get_or_init(|| Mutex::new(Runtime::default()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn feature_enabled() -> bool {
    FeaturesConfig::load_from(&FeaturesConfig::default_path()).network_path_engine
}

pub fn ensure_network_path_engine(enabled: bool) -> Result<(), String> {
    if enabled {
        Ok(())
    } else {
        Err("network_path_engine is disabled in features.json".into())
    }
}

pub(super) async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| format!("network path task failed: {error}"))?
}

pub(super) fn with_route_service<T>(
    work: impl FnOnce(&mut RouteService) -> radial_network_path::Result<T>,
) -> Result<T, String> {
    let mut runtime = runtime();
    let path = journal_path(&data_dir());
    let needs_new = runtime
        .route
        .as_ref()
        .is_none_or(|route| route.path != path);
    if needs_new {
        runtime.route = Some(RouteRuntime {
            path: path.clone(),
            service: make_route_service(path),
        });
    }
    work(
        &mut runtime
            .route
            .as_mut()
            .expect("route runtime initialized")
            .service,
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn network_path_status() -> Result<Value, String> {
    run_blocking(|| {
        let dir = data_dir();
        let config = store::load_config_from(&store::config_path(&dir))?;
        let summary = store::config_summary(&config, &store::secrets_path(&dir))?;
        let (sim_active, sim_brief) = {
            let guarded = runtime();
            let active = guarded.simulator.as_ref().is_some_and(|sim| sim.active);
            let brief = guarded.simulator.as_ref().map(|sim| {
                json!({
                    "seed": sim.summary.seed,
                    "policy": sim.summary.policy,
                    "healthy_paths": sim.summary.healthy_paths,
                    "forwarded_messages": sim.summary.forwarded_messages,
                    "forwarded_bytes": sim.summary.forwarded_bytes,
                })
            });
            (active, brief)
        };
        let owned_routes = with_route_service(|service| service.owned_routes())?;
        Ok(json!({
            "feature_enabled": feature_enabled(),
            "boundary": BOUNDARY_NOTE,
            "config": summary,
            "simulation": {
                "active": sim_active,
                "note": REFERENCE_NOTE,
                "last": sim_brief,
            },
            "routes": { "owned": owned_routes },
        }))
    })
    .await
}

#[tauri::command]
pub async fn network_path_capabilities(
    unique_id: Option<String>,
) -> Result<Vec<CapabilityReport>, String> {
    run_blocking(move || {
        let config = store::load_config_from(&store::config_path(&data_dir()))?;
        Ok(match unique_id {
            Some(id) => vec![config
                .games
                .iter()
                .find(|game| game.unique_id == id)
                .map(CapabilityReport::from_profile)
                .unwrap_or_else(|| CapabilityReport::unsupported(id))],
            None => config
                .games
                .iter()
                .map(CapabilityReport::from_profile)
                .collect(),
        })
    })
    .await
}

#[tauri::command]
pub async fn network_path_validate_profile(
    profile: GameIntegrationProfile,
) -> Result<store::ProfileValidation, String> {
    run_blocking(move || {
        let dir = data_dir();
        store::validate_profile_in(
            &store::config_path(&dir),
            &store::secrets_path(&dir),
            &profile,
        )
    })
    .await
}

#[tauri::command]
pub async fn network_path_save_profile(
    profile: GameIntegrationProfile,
) -> Result<store::ProfileValidation, String> {
    ensure_network_path_engine(feature_enabled())?;
    run_blocking(move || {
        let dir = data_dir();
        store::save_profile_in(
            &store::config_path(&dir),
            &store::secrets_path(&dir),
            &profile,
        )
    })
    .await
}

#[tauri::command]
pub async fn network_path_set_secret(
    secret_ref: String,
    username: Option<String>,
    password: String,
) -> Result<Value, String> {
    ensure_network_path_engine(feature_enabled())?;
    run_blocking(move || {
        let path = store::secrets_path(&data_dir());
        store::set_secret_to(&path, &secret_ref, username.as_deref(), &password)?;
        Ok(json!({ "secret_ref": secret_ref, "configured": true }))
    })
    .await
}

#[tauri::command]
pub async fn network_path_list_adapters() -> Result<AdapterSnapshot, String> {
    run_blocking(|| enumerate_adapters().map_err(|error| error.to_string())).await
}

#[tauri::command]
pub async fn network_path_test_peer(seed: Option<u64>) -> Result<Value, String> {
    run_blocking(move || {
        let summary =
            run_reference_scenario(seed.unwrap_or(1), SchedulingPolicy::ControlledDuplication)
                .map_err(|error| error.to_string())?;
        Ok(json!({
            "peer_test": "loopback_simulation_only",
            "live_peer_available": false,
            "summary": summary,
        }))
    })
    .await
}

#[cfg(test)]
#[path = "network_path_commands_tests.rs"]
mod tests;
