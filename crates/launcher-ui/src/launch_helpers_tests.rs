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

fn run(settings: &LauncherSettings, exe_hint: &str) -> (Vec<GuardGameStarted>, Vec<String>) {
    let mut guards = Vec::new();
    let failures = run_post_launch_helpers(settings, exe_hint, "balanced", |notice| {
        guards.push(notice);
        Ok(())
    });
    (guards, failures)
}

#[test]
fn truth_table_guard_game_started_depends_only_on_game_guard_enabled() {
    let cases = [
        (false, false, 0),
        (true, false, 0),
        (false, true, 1),
        (true, true, 1),
    ];
    for (lower, guard, guard_calls) in cases {
        let (guards, failures) = run(&settings(lower, guard), "Game.exe");
        assert!(failures.is_empty(), "({lower},{guard}): {failures:?}");
        assert_eq!(guards.len(), guard_calls, "guard calls ({lower},{guard})");
        if guard_calls == 1 {
            assert_eq!(
                guards[0],
                GuardGameStarted {
                    exe_hint: "Game.exe".to_owned(),
                    profile: "balanced".to_owned(),
                }
            );
        }
    }
}

#[test]
fn lower_ping_on_with_guard_off_never_sends_game_started() {
    let plan = plan_launch_auto_run(false);
    assert!(!plan.notify_guard, "Guard off plans no notification");
    let plan = plan_launch_auto_run(true);
    assert!(plan.notify_guard, "Guard on plans one notification");
    let (guards, failures) = run(&settings(true, false), "Game.exe");
    assert!(guards.is_empty(), "no Guard request when Guard is off");
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn guard_on_with_lower_ping_off_notifies_once() {
    let (guards, failures) = run(&settings(false, true), "Legacy.exe");
    assert_eq!(guards.len(), 1);
    assert_eq!(guards[0].exe_hint, "Legacy.exe");
    assert_eq!(guards[0].profile, "balanced");
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn both_on_notify_guard_once() {
    let (guards, failures) = run(&settings(true, true), "Game.exe");
    assert_eq!(guards.len(), 1, "no duplicate Guard lifecycle events");
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn guard_error_is_reported_without_panicking_or_blocking_launch() {
    let failures = run_post_launch_helpers(&settings(true, true), "Game.exe", "balanced", |_| {
        Err("agent pipe unavailable".to_owned())
    });
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("Guard GameStarted notification failed"));
}

#[test]
fn missing_exe_hint_skips_guard_only() {
    let (guards, failures) = run(&settings(true, true), "");
    assert!(guards.is_empty());
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("no .exe hint"));

    // Guard off: empty hint is irrelevant and no failure is recorded.
    let (guards, failures) = run(&settings(true, false), "");
    assert!(guards.is_empty());
    assert!(failures.is_empty(), "{failures:?}");

    assert_eq!(guard_exe_basename(r"C:\Games\Sub\Game.EXE"), "Game.EXE");
    assert_eq!(guard_exe_basename(r"C:\Games\Sub"), "");
    assert_eq!(guard_exe_basename("not-an-exe.dll"), "");
}

#[test]
fn post_launch_helper_only_notifies_guard_and_starts_nothing_else() {
    let src = source();
    assert!(
        !src.contains("lower_ping"),
        "Lower the Ping! must never participate in post-launch helpers"
    );
    for forbidden in [
        "CreateIpForwardEntry",
        "DeleteIpForwardEntry",
        "WinDivert",
        "Npcap",
    ] {
        assert!(
            !src.contains(forbidden),
            "launch helper must not touch {forbidden}"
        );
    }
    assert!(src.contains("notify_guard: game_guard_enabled"));
    assert!(src.contains("Request::GameStarted"));
    assert!(src.contains("load_guard_profile_sync"));
    assert!(src.contains("spawn_post_launch_helpers"));
    assert!(src.contains("std::thread::spawn"));
    assert!(src.contains("if !settings.game_guard_enabled {"));
    assert!(
        src.find("if !settings.game_guard_enabled {").unwrap()
            < src.find("guard_exe_basename(&resolved_guard_exe)").unwrap()
    );
}
