//! Post-launch safe helpers for the `lower_ping_enabled` master switch.
//!
//! Only two independent side effects are ever possible here: a Guard
//! `GameStarted` notification when the legacy `game_guard_enabled`
//! setting is on, and a deterministic in-memory loopback reference
//! simulation when `lower_ping_enabled` and the Network Path feature
//! gate are on. Neither depends on the other. Routes, profiles,
//! secrets, adapters, DNS/firewall, elevation, game launch behavior,
//! and Guard profile settings are never touched. Everything runs on a
//! detached thread after a successful launch; failures are logged
//! without secrets and never fail the launch.

use crate::features::FeaturesConfig;
use crate::launcher_settings::LauncherSettings;
use radial_ipc::Request;
use radial_network_path::config::SchedulingPolicy;
use std::path::PathBuf;

/// Fixed auto-start simulation inputs (master switch ON + feature gate ON).
pub(crate) const AUTO_SIMULATION_SEED: u64 = 1;
pub(crate) const AUTO_SIMULATION_POLICY: SchedulingPolicy = SchedulingPolicy::SingleBest;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LaunchAutoRunPlan {
    pub notify_guard: bool,
    pub start_loopback_simulation: bool,
}

pub(crate) fn plan_launch_auto_run(
    lower_ping_enabled: bool,
    game_guard_enabled: bool,
) -> LaunchAutoRunPlan {
    LaunchAutoRunPlan {
        // Guard lifecycle events are owned exclusively by Game Guard's
        // own enablement setting; Lower the Ping! never activates Guard.
        notify_guard: game_guard_enabled,
        // Network Path auto-start is owned by Lower the Ping! plus its
        // own feature gate applied below; it never touches Guard state.
        start_loopback_simulation: lower_ping_enabled,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GuardGameStarted {
    pub exe_hint: String,
    pub profile: String,
}

pub(crate) fn guard_exe_basename(resolved_exe: &str) -> String {
    PathBuf::from(resolved_exe.trim())
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| name.to_ascii_lowercase().ends_with(".exe"))
        .unwrap_or("")
        .to_owned()
}

/// Executes the post-launch plan with injected side effects. Returns
/// non-secret failure descriptions (empty on full success); never
/// returns an error or blocks the launch result.
pub(crate) fn run_post_launch_helpers<G, S>(
    settings: &LauncherSettings,
    features: &FeaturesConfig,
    exe_hint: &str,
    guard_profile: &str,
    mut notify_guard: G,
    mut start_simulation: S,
) -> Vec<String>
where
    G: FnMut(GuardGameStarted) -> Result<(), String>,
    S: FnMut(u64, SchedulingPolicy) -> Result<(), String>,
{
    let plan = plan_launch_auto_run(settings.lower_ping_enabled, settings.game_guard_enabled);
    let mut failures = Vec::new();
    if plan.notify_guard {
        if exe_hint.is_empty() {
            failures.push("Guard GameStarted skipped: no .exe hint".to_owned());
        } else {
            let notice = GuardGameStarted {
                exe_hint: exe_hint.to_owned(),
                profile: guard_profile.to_owned(),
            };
            if let Err(error) = notify_guard(notice) {
                failures.push(format!("Guard GameStarted notification failed: {error}"));
            }
        }
    }
    if plan.start_loopback_simulation {
        // Same opt-in gate as `network_path_simulator_start`; never bypassed.
        let result =
            crate::network_path_commands::ensure_network_path_engine(features.network_path_engine)
                .and_then(|()| start_simulation(AUTO_SIMULATION_SEED, AUTO_SIMULATION_POLICY));
        if let Err(error) = result {
            failures.push(format!("Loopback simulation auto-start skipped: {error}"));
        }
    }
    failures
}

pub(crate) fn spawn_post_launch_helpers(resolved_guard_exe: String) {
    std::thread::spawn(move || {
        let settings = LauncherSettings::load(&crate::launcher_settings::data_dir());
        if !settings.game_guard_enabled && !settings.lower_ping_enabled {
            return;
        }
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        let exe_hint = guard_exe_basename(&resolved_guard_exe);
        let profile = if settings.game_guard_enabled {
            crate::guard_commands::load_guard_profile_sync()
        } else {
            String::new()
        };
        let failures = run_post_launch_helpers(
            &settings,
            &features,
            &exe_hint,
            &profile,
            |notice| {
                crate::agent_bridge::send_to_agent(Request::GameStarted {
                    exe_hint: notice.exe_hint,
                    profile: notice.profile,
                })
                .map(|_| ())
                .map_err(|error| error.to_string())
            },
            |seed, policy| {
                crate::network_path_commands::simulation::start_reference_simulation_sync(
                    seed, policy,
                )
                .map(|_| ())
            },
        );
        for failure in failures {
            eprintln!("{failure}");
        }
    });
}

#[cfg(test)]
#[path = "launch_helpers_tests.rs"]
mod tests;
