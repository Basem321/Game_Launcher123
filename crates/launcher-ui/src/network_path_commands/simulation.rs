//! Loopback simulation lifecycle and bounded, secret-free diagnostics.

use super::*;
use radial_network_path::telemetry::{EngineDiagnostics, EngineMode};

#[tauri::command]
pub async fn network_path_simulator_start(
    seed: Option<u64>,
    policy: Option<SchedulingPolicy>,
) -> Result<SimulationSummary, String> {
    ensure_network_path_engine(feature_enabled())?;
    let seed = seed.unwrap_or(1);
    let policy = policy.unwrap_or(SchedulingPolicy::SingleBest);
    run_blocking(move || run_reference_simulation_sync(seed, policy)).await
}

/// Runs and registers the deterministic loopback reference simulation.
/// Callers must apply `ensure_network_path_engine(feature_enabled())`.
pub(crate) fn run_reference_simulation_sync(
    seed: u64,
    policy: SchedulingPolicy,
) -> Result<SimulationSummary, String> {
    let summary = run_reference_scenario(seed, policy).map_err(|error| error.to_string())?;
    let mut guarded = runtime();
    guarded.simulator = Some(SimulatorState {
        active: true,
        summary: summary.clone(),
    });
    Ok(summary)
}

/// Shared gated entry for post-launch auto-start and other non-command
/// callers; uses the exact same validation as `network_path_simulator_start`.
pub(crate) fn start_reference_simulation_sync(
    seed: u64,
    policy: SchedulingPolicy,
) -> Result<SimulationSummary, String> {
    ensure_network_path_engine(feature_enabled())?;
    run_reference_simulation_sync(seed, policy)
}

/// Stops the local simulator without consulting `network_path_engine`.
/// Shared by `network_path_simulator_stop` and the transactional OFF path.
pub(crate) fn stop_reference_simulation_sync() -> Value {
    crate::lower_ping_remote_runtime::stop_remote_activation_sync();
    let mut guarded = runtime();
    let was_active = guarded.simulator.as_ref().is_some_and(|sim| sim.active);
    if let Some(sim) = guarded.simulator.as_mut() {
        sim.active = false;
    }
    json!({
        "stopped": true,
        "was_active": was_active,
        "active": false,
    })
}

#[tauri::command]
pub async fn network_path_simulator_stop() -> Result<Value, String> {
    // Rollback/stop safety: never gated on the feature flag.
    run_blocking(|| Ok(stop_reference_simulation_sync())).await
}

#[tauri::command]
pub async fn network_path_diagnostics() -> Result<Value, String> {
    run_blocking(|| {
        let enabled = feature_enabled();
        let (sim_active, summary, diagnostics) = {
            let guarded = runtime();
            let active = guarded.simulator.as_ref().is_some_and(|sim| sim.active);
            let summary = guarded.simulator.as_ref().map(|sim| sim.summary.clone());
            let diagnostics = build_diagnostics(guarded.simulator.as_ref());
            (active, summary, diagnostics)
        };
        let routes = match with_route_service(|service| service.owned_routes()) {
            Ok(records) => json!({ "owned_count": records.len(), "records": records }),
            Err(error) => json!({ "owned_count": null, "error": error }),
        };
        Ok(json!({
            "feature_enabled": enabled,
            "boundary": BOUNDARY_NOTE,
            "simulation_active": sim_active,
            "diagnostics": diagnostics,
            "last_simulation": summary,
            "routes": routes,
        }))
    })
    .await
}

pub(crate) fn build_diagnostics(simulator: Option<&SimulatorState>) -> EngineDiagnostics {
    let mut diagnostics = EngineDiagnostics::default();
    let active = simulator.is_some_and(|state| state.active);
    diagnostics.active = active;
    diagnostics.mode = Some(if active {
        EngineMode::Simulation
    } else {
        EngineMode::Disabled
    });
    if let Some(state) = simulator {
        let summary = &state.summary;
        let stats = &summary.stats;
        diagnostics.configured_paths = summary.path_ids.len().min(u32::MAX as usize) as u32;
        diagnostics.healthy_paths = summary.healthy_paths.min(u32::MAX as usize) as u32;
        diagnostics.datagrams_in = stats.network.delivered;
        diagnostics.datagrams_out = stats.datagrams_forwarded;
        diagnostics.duplicates_dropped = stats.duplicates_dropped;
        diagnostics.authentication_failures = stats.auth_failures;
        diagnostics.invalid_packets = stats.invalid_packets;
        diagnostics.queue_dropped = stats.network.queue_dropped;
        diagnostics.sessions = u32::from(stats.established && !stats.closed);
        for event in summary.events.iter().rev().take(64).rev() {
            if let Ok(text) = serde_json::to_string(event) {
                diagnostics.events.push(text);
            }
        }
    }
    diagnostics
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_are_bounded_and_never_claim_live_mode() {
        assert_eq!(build_diagnostics(None).mode, Some(EngineMode::Disabled));
        let summary = run_reference_scenario(7, SchedulingPolicy::SingleBest).unwrap();
        let state = SimulatorState {
            active: true,
            summary,
        };
        let diagnostics = build_diagnostics(Some(&state));
        assert_eq!(diagnostics.mode, Some(EngineMode::Simulation));
        assert!(diagnostics.active);
        assert!(diagnostics.events.len() <= 64);
        assert!(diagnostics.configured_paths <= 4);
        assert_eq!(diagnostics.authentication_failures, 0);
    }
}
