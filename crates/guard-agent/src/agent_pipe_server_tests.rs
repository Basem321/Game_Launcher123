use super::{enforce_configured_profile, is_client_allowed};
use radial_ipc::Request;

#[test]
fn agent_relays_only_user_facing_requests() {
    assert!(is_client_allowed(&Request::Status));
    assert!(is_client_allowed(&Request::GetMetrics));
    assert!(is_client_allowed(&Request::Off));
    assert!(is_client_allowed(&Request::DryRun {
        profile: "balanced".into()
    }));
    assert!(is_client_allowed(&Request::GameStarted {
        exe_hint: "game.exe".into(),
        profile: "balanced".into()
    }));
    assert!(is_client_allowed(&Request::ProtectApp {
        exe: "sync.exe".into()
    }));
    assert!(is_client_allowed(&Request::RestoreOffender {
        id: "adaptive-1".into()
    }));

    assert!(!is_client_allowed(&Request::Recover));
    assert!(!is_client_allowed(&Request::RecoverForceClear));
    assert!(!is_client_allowed(&Request::AddUserProtected {
        exe: "game.exe".into()
    }));
    assert!(!is_client_allowed(&Request::AddUserThrottle {
        exe: "game.exe".into(),
        kbps: 64
    }));
    assert!(!is_client_allowed(&Request::AgentHeartbeat));
    assert!(!is_client_allowed(&Request::SessionContext {
        active_audio_pids: vec![120],
        foreground_pid: Some(9988)
    }));
}

#[test]
fn launcher_profile_is_overridden_by_the_agent_configuration() {
    let request = Request::GameStarted {
        exe_hint: "game.exe".into(),
        profile: "balanced".into(),
    };
    assert_eq!(
        enforce_configured_profile(request, "aggressive"),
        Request::GameStarted {
            exe_hint: "game.exe".into(),
            profile: "aggressive".into(),
        }
    );
}
