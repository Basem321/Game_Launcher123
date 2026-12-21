//! Post-launch safe helper for the Game Guard `GameStarted` notification.
//!
//! The only side effect possible here is a Guard `GameStarted` notification
//! when the `game_guard_enabled` setting is on. Guard lifecycle events are
//! owned exclusively by Game Guard's own enablement setting; Lower the
//! Ping! never activates Guard and starts no helper, route, profile,
//! secret, adapter, DNS/firewall change, or traffic simulation. Everything
//! runs on a detached thread after a successful launch; failures are logged
//! without secrets and never fail the launch.

use crate::launcher_settings::LauncherSettings;
use radial_ipc::Request;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LaunchAutoRunPlan {
    pub notify_guard: bool,
}

pub(crate) fn plan_launch_auto_run(game_guard_enabled: bool) -> LaunchAutoRunPlan {
    LaunchAutoRunPlan {
        // Guard lifecycle events are owned exclusively by Game Guard's
        // own enablement setting; Lower the Ping! never activates Guard.
        notify_guard: game_guard_enabled,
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
pub(crate) fn run_post_launch_helpers<G>(
    settings: &LauncherSettings,
    exe_hint: &str,
    guard_profile: &str,
    mut notify_guard: G,
) -> Vec<String>
where
    G: FnMut(GuardGameStarted) -> Result<(), String>,
{
    let plan = plan_launch_auto_run(settings.game_guard_enabled);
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
    failures
}

pub(crate) fn spawn_post_launch_helpers(resolved_guard_exe: String) {
    std::thread::spawn(move || {
        let settings = LauncherSettings::load(&crate::launcher_settings::data_dir());
        if !settings.game_guard_enabled {
            return;
        }
        let exe_hint = guard_exe_basename(&resolved_guard_exe);
        let profile = if settings.game_guard_enabled {
            crate::guard_commands::load_guard_profile_sync()
        } else {
            String::new()
        };
        let failures = run_post_launch_helpers(&settings, &exe_hint, &profile, |notice| {
            crate::agent_bridge::send_to_agent(Request::GameStarted {
                exe_hint: notice.exe_hint,
                profile: notice.profile,
            })
            .map(|_| ())
            .map_err(|error| error.to_string())
        });
        for failure in failures {
            eprintln!("{failure}");
        }
    });
}

#[cfg(test)]
#[path = "launch_helpers_tests.rs"]
mod tests;
