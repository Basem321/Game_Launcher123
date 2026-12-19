use super::*;

fn source() -> &'static str {
    include_str!("launch_helpers.rs")
}

fn settings(lower_ping: bool, game_guard: bool) -> LauncherSettings {
    LauncherSettings {
        lower_ping_enabled: lower_ping,
        game_guard_enabled: game_guard,
        ..Default::default()
    }
}

fn features(network_path_engine: bool) -> FeaturesConfig {
    FeaturesConfig {
        network_path_engine,
        ..Default::default()
    }
}

type Calls = (
    Vec<GuardGameStarted>,
    Vec<(u64, SchedulingPolicy)>,
    Vec<String>,
);

fn run(settings: &LauncherSettings, features: &FeaturesConfig, exe_hint: &str) -> Calls {
    let mut guards = Vec::new();
    let mut sims = Vec::new();
    let failures = run_post_launch_helpers(
        settings,
        features,
        exe_hint,
        "balanced",
        |notice| {
            guards.push(notice);
            Ok(())
        },
        |seed, policy| {
            sims.push((seed, policy));
            Ok(())
        },
    );
    (guards, sims, failures)
}

#[test]
fn truth_table_guard_game_started_depends_only_on_game_guard_enabled() {
    // (lower_ping, game_guard, expected_guard_calls, expected_sim_calls)
    let cases = [
        (false, false, 0, 0),
        (true, false, 0, 1),
        (false, true, 1, 0),
        (true, true, 1, 1),
    ];
    for (lower, guard, guard_calls, sim_calls) in cases {
        let (guards, sims, failures) = run(&settings(lower, guard), &features(true), "Game.exe");
        assert!(failures.is_empty(), "({lower},{guard}): {failures:?}");
        assert_eq!(guards.len(), guard_calls, "guard calls ({lower},{guard})");
        assert_eq!(sims.len(), sim_calls, "sim calls ({lower},{guard})");
        if guard_calls == 1 {
            assert_eq!(
                guards[0],
                GuardGameStarted {
                    exe_hint: "Game.exe".to_owned(),
                    profile: "balanced".to_owned(),
                }
            );
        }
        if sim_calls == 1 {
            assert_eq!(sims, vec![(AUTO_SIMULATION_SEED, AUTO_SIMULATION_POLICY)]);
            assert_eq!(AUTO_SIMULATION_SEED, 1);
            assert_eq!(AUTO_SIMULATION_POLICY, SchedulingPolicy::SingleBest);
        }
    }
}

#[test]
fn lower_ping_on_with_guard_off_never_sends_game_started() {
    let plan = plan_launch_auto_run(true, false);
    assert!(
        !plan.notify_guard,
        "Lower the Ping! must never enable Guard"
    );
    assert!(plan.start_loopback_simulation);
    let (guards, sims, failures) = run(&settings(true, false), &features(true), "Game.exe");
    assert!(guards.is_empty(), "no Guard request when Guard is off");
    assert_eq!(sims.len(), 1);
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn guard_on_with_lower_ping_off_notifies_once_without_simulation() {
    let (guards, sims, failures) = run(&settings(false, true), &features(true), "Legacy.exe");
    assert_eq!(guards.len(), 1);
    assert_eq!(guards[0].exe_hint, "Legacy.exe");
    assert_eq!(guards[0].profile, "balanced");
    assert!(sims.is_empty(), "Guard never starts Network Path");
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn both_on_notify_guard_once_and_start_simulation_once() {
    let (guards, sims, failures) = run(&settings(true, true), &features(true), "Game.exe");
    assert_eq!(guards.len(), 1, "no duplicate Guard lifecycle events");
    assert_eq!(sims.len(), 1);
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn feature_gate_skips_simulation_without_affecting_guard() {
    let (guards, sims, failures) = run(&settings(false, true), &features(false), "Game.exe");
    assert_eq!(guards.len(), 1, "Guard independent of Network Path gate");
    assert!(sims.is_empty(), "simulation skipped without opt-in");
    assert!(
        failures.is_empty(),
        "no simulation planned, so no skip failure: {failures:?}"
    );

    // Lower the Ping! ON with the gate off: no Guard call and no simulation.
    let (guards, sims, failures) = run(&settings(true, false), &features(false), "Game.exe");
    assert!(guards.is_empty(), "gate failure must not activate Guard");
    assert!(sims.is_empty());
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("network_path_engine"));
    assert!(crate::network_path_commands::ensure_network_path_engine(false).is_err());
}

#[test]
fn guard_error_does_not_prevent_independent_simulation() {
    let mut sims = 0;
    let failures = run_post_launch_helpers(
        &settings(true, true),
        &features(true),
        "Game.exe",
        "balanced",
        |_| Err("agent pipe unavailable".to_owned()),
        |_, _| {
            sims += 1;
            Ok(())
        },
    );
    assert_eq!(sims, 1, "simulation still runs after Guard error");
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("Guard GameStarted notification failed"));
}

#[test]
fn simulation_error_does_not_prevent_independent_guard_notification() {
    let mut guards = 0;
    let failures = run_post_launch_helpers(
        &settings(true, true),
        &features(true),
        "Game.exe",
        "balanced",
        |_| {
            guards += 1;
            Ok(())
        },
        |_, _| Err("scenario failed".to_owned()),
    );
    assert_eq!(
        guards, 1,
        "Guard notification still sent after simulation error"
    );
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("Loopback simulation auto-start skipped"));
}

#[test]
fn missing_exe_hint_skips_guard_only_and_never_blocks_simulation() {
    let (guards, sims, failures) = run(&settings(true, true), &features(true), "");
    assert!(guards.is_empty());
    assert_eq!(sims.len(), 1);
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("no .exe hint"));

    // Guard off: empty hint is irrelevant and no failure is recorded.
    let (guards, sims, failures) = run(&settings(true, false), &features(true), "");
    assert!(guards.is_empty());
    assert_eq!(sims.len(), 1);
    assert!(failures.is_empty(), "{failures:?}");

    assert_eq!(guard_exe_basename(r"C:\Games\Sub\Game.EXE"), "Game.EXE");
    assert_eq!(guard_exe_basename(r"C:\Games\Sub"), "");
    assert_eq!(guard_exe_basename("not-an-exe.dll"), "");
}

#[test]
fn post_launch_helper_never_mutates_routes_profiles_secrets_or_adapters() {
    let src = source();
    assert!(
        !src.contains("lower_ping_enabled || game_guard_enabled"),
        "Lower the Ping! must never be OR-ed into Guard activation"
    );
    for forbidden in [
        "network_path_route_apply",
        "network_path_route_restore",
        "network_path_route_preview",
        "network_path_save_profile",
        "network_path_set_secret",
        "save_guard_profile",
        "CreateIpForwardEntry",
        "DeleteIpForwardEntry",
        "Wintun",
        "WinDivert",
        "Npcap",
    ] {
        assert!(
            !src.contains(forbidden),
            "launch helper must not touch {forbidden}"
        );
    }
    assert!(src.contains("notify_guard: game_guard_enabled"));
    assert!(src.contains("start_loopback_simulation: lower_ping_enabled"));
    assert!(src.contains("ensure_network_path_engine(features.network_path_engine)"));
    assert!(src.contains("start_reference_simulation_sync"));
    assert!(src.contains("Request::GameStarted"));
    assert!(src.contains("load_guard_profile_sync"));
    assert!(src.contains("spawn_post_launch_helpers"));
    assert!(src.contains("std::thread::spawn"));
}
