use super::*;

use radial_core::guard::ProtectedContext;

fn sample(exe: &str) -> ProcessSample {
    ProcessSample {
        pid: 4000,
        exe: exe.into(),
        tx_bps: 1_000_000,
        rx_bps: 100_000,
        start_time: Some(133_700_000_000_000_000),
        full_path: Some(format!(r"C:\Tools\{exe}")),
        in_active_session: true,
        ..Default::default()
    }
}

fn signals() -> SessionSignals {
    SessionSignals {
        protected: ProtectedContext {
            game_pid: Some(100),
            game_exe: Some("game.exe".into()),
            game_tree_pids: vec![101],
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn deny_list_and_game_processes_are_rejected_first() {
    let s = signals();
    assert_eq!(
        evaluate(&sample("vgc.exe"), &s),
        Err(ExclusionReason::DenyList)
    );
    assert_eq!(
        evaluate(&sample("game.exe"), &s),
        Err(ExclusionReason::GameProcess)
    );

    let mut child = sample("helper.exe");
    child.pid = 101;
    assert_eq!(evaluate(&child, &s), Err(ExclusionReason::GameProcess));
}

#[test]
fn unverifiable_identity_fails_closed() {
    let mut missing_path = sample("sync.exe");
    missing_path.full_path = None;
    assert_eq!(
        evaluate(&missing_path, &signals()),
        Err(ExclusionReason::UnverifiableIdentity)
    );

    let mut missing_start = sample("sync.exe");
    missing_start.start_time = None;
    assert_eq!(
        evaluate(&missing_start, &signals()),
        Err(ExclusionReason::UnverifiableIdentity)
    );
}

#[test]
fn foreground_audio_service_and_other_sessions_are_excluded() {
    let s = signals();
    for (mut sample, reason) in [
        (sample("sync.exe"), ExclusionReason::ForegroundOwner),
        (sample("sync.exe"), ExclusionReason::AudioSession),
        (sample("sync.exe"), ExclusionReason::SystemService),
        (sample("sync.exe"), ExclusionReason::OtherSession),
    ] {
        match reason {
            ExclusionReason::ForegroundOwner => sample.is_foreground = true,
            ExclusionReason::AudioSession => sample.has_audio = true,
            ExclusionReason::SystemService => sample.is_service = true,
            ExclusionReason::OtherSession => sample.in_active_session = false,
            _ => unreachable!(),
        }
        assert_eq!(evaluate(&sample, &s), Err(reason));
    }
}

#[test]
fn security_and_tunnel_owners_are_excluded() {
    let s = signals();
    assert_eq!(
        evaluate(&sample("MsMpEng.exe"), &s),
        Err(ExclusionReason::SecurityTool)
    );
    assert_eq!(
        evaluate(&sample("WireGuard.exe"), &s),
        Err(ExclusionReason::DenyList)
    );
}

#[test]
fn shipped_tunnel_list_parses_and_covers_common_owners() {
    let shipped: Vec<String> = serde_json::from_str(TUNNEL_PROCESSES_JSON).unwrap();
    for owner in [
        "openvpn",
        "wireguard",
        "tailscale",
        "zerotier",
        "mullvad",
        "lower-ping-helper",
        "radial-relay",
    ] {
        assert!(
            shipped.iter().any(|name| name == owner),
            "missing {owner} from assets/data/tunnel_processes.json"
        );
    }
    assert_eq!(
        evaluate(&sample("clash.exe"), &signals()),
        Err(ExclusionReason::TunnelOwner)
    );
}

#[test]
fn browsers_can_be_throttled_but_only_network_service_suspended() {
    let mut browser = sample("chrome.exe");
    browser.is_browser = true;
    assert_eq!(
        evaluate(&browser, &signals()),
        Ok(Permission {
            throttle: true,
            suspend: false,
            tcp_only: false
        })
    );
    browser.browser_network_service = true;
    assert_eq!(
        evaluate(&browser, &signals()),
        Ok(Permission {
            throttle: true,
            suspend: true,
            tcp_only: false
        })
    );
}

#[test]
fn launcher_is_tcp_only_and_never_suspended() {
    let mut s = signals();
    s.launcher_exe = Some("RadialLauncher.exe".into());
    assert_eq!(
        evaluate(&sample("RadialLauncher.exe"), &s),
        Ok(Permission {
            throttle: true,
            suspend: false,
            tcp_only: true
        })
    );
}

#[test]
fn ordinary_background_process_is_eligible() {
    assert_eq!(
        evaluate(&sample("sync.exe"), &signals()),
        Ok(Permission {
            throttle: true,
            suspend: true,
            tcp_only: false
        })
    );
}

#[test]
fn why_excluded_reports_only_observed_processes() {
    let mut s = signals();
    s.launcher_exe = Some("RadialLauncher.exe".into());
    s.processes = vec![sample("game.exe"), sample("RadialLauncher.exe")];
    assert_eq!(why_excluded(&s, 4000), Some(ExclusionReason::GameProcess));
    let mut eligible = sample("sync.exe");
    eligible.pid = 5000;
    s.processes.push(eligible);
    assert_eq!(why_excluded(&s, 5000), None);
    assert_eq!(why_excluded(&s, 9999), None);
}

#[test]
fn voice_and_call_apps_are_throttled_but_never_suspended() {
    // The live Core Audio signal is session-scoped and the service runs in
    // session 0, so a call is invisible to it. These apps must never be
    // suspended on the strength of that unverifiable signal.
    let s = signals();
    for exe in [
        "Teams.exe",
        "ms-teams.exe",
        "Discord.exe",
        "Zoom.exe",
        "Skype.exe",
        "webexmta.exe",
        "slack.exe",
        "Telegram.exe",
        "WhatsApp.exe",
        "Teamspeak3.exe",
    ] {
        // Some of these are also on the shipped deny list; the invariant under
        // test is only that a call app is never suspended.
        if let Ok(permission) = evaluate(&sample(exe), &s) {
            assert!(permission.throttle, "{exe} must stay throttlable");
            assert!(!permission.suspend, "{exe} must never be suspended");
        }
    }
}

#[test]
fn radial_lower_ping_helper_and_relay_are_protected_from_adaptive_actions() {
    let s = signals();
    for exe in ["lower-ping-helper.exe", "radial-relay.exe"] {
        assert_eq!(
            evaluate(&sample(exe), &s),
            Err(ExclusionReason::TunnelOwner),
            "{exe} must be excluded from throttle/suspend"
        );
    }
}
