use super::*;
use std::io::Cursor;

#[test]
fn wire_json_matches_master_plan_example() {
    let raw = r#"{"v":1,"type":"GameStarted","exe_hint":"game.exe","profile":"balanced"}"#;
    let parsed: RequestEnvelope = serde_json::from_str(raw).unwrap();
    assert_eq!(parsed.v, 1);
    assert_eq!(
        parsed.kind,
        Request::GameStarted {
            exe_hint: "game.exe".into(),
            profile: "balanced".into()
        }
    );
}

#[test]
fn request_frame_rejects_client_supplied_pid() {
    let value = serde_json::json!({
        "v": 1,
        "type": "GameStarted",
        "pid": 4120,
        "exe_hint": "game.exe",
        "profile": "balanced"
    });
    let mut cursor = Cursor::new(encode_frame(&value).unwrap());
    let error = read_request_frame(&mut cursor).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(error.to_string().contains("client-supplied pid"));
}

#[test]
fn frame_round_trip_and_limit_enforcement() {
    let req = RequestEnvelope::new(Request::DryRun {
        profile: "balanced".into(),
    });
    let frame = encode_frame(&req).unwrap();
    let mut cursor = Cursor::new(frame);
    let decoded: RequestEnvelope = read_frame(&mut cursor).unwrap();
    assert_eq!(decoded, req);

    // Reject oversized frame length header
    let mut bad = Vec::new();
    bad.extend_from_slice(&((MAX_FRAME_BYTES as u32) + 1).to_le_bytes());
    let mut bad_cur = Cursor::new(bad);
    let err = read_frame::<_, RequestEnvelope>(&mut bad_cur).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn response_variants_round_trip() {
    let resp = Response::DryRunReport {
        would_touch: vec!["service:BITS".into()],
        skipped: vec!["service:vgc".into()],
        warnings: vec![],
    };
    let mut buf = Vec::new();
    write_frame(&mut buf, &resp).unwrap();
    let mut cur = Cursor::new(buf);
    let decoded: Response = read_frame(&mut cur).unwrap();
    assert_eq!(decoded, resp);
}

#[test]
fn older_status_payloads_default_to_no_warnings() {
    let old = r#"{"type":"Status","active":false,"profile":null,"game_pid":null,"game_exe":null,"changes":[],"rollback_pending":false}"#;
    let response: Response = serde_json::from_str(old).unwrap();
    assert!(
        matches!(response, Response::Status { warnings, adaptive, .. } if warnings.is_empty() && adaptive.is_none())
    );
}

#[test]
fn protect_and_restore_requests_are_whitelisted_and_validated() {
    assert!(Request::ProtectApp {
        exe: "sync.exe".into()
    }
    .validate()
    .is_ok());
    assert!(Request::ProtectApp {
        exe: r"C:\Apps\sync.exe".into()
    }
    .validate()
    .is_err());
    assert!(Request::RestoreOffender {
        id: "adaptive-1".into()
    }
    .validate()
    .is_ok());
    for id in [String::new(), "a b".into(), "a/b".into(), "x".repeat(65)] {
        assert!(Request::RestoreOffender { id }.validate().is_err());
    }

    for (value, message) in [
        (
            serde_json::json!({"v": 1, "type": "ProtectApp", "exe": "sync.exe", "path": "C:/sync.exe"}),
            "unknown request field",
        ),
        (
            serde_json::json!({"v": 1, "type": "RestoreOffender", "id": "adaptive-1", "exe": "sync.exe"}),
            "unknown request field",
        ),
    ] {
        let mut cursor = Cursor::new(encode_frame(&value).unwrap());
        let error = read_request_frame(&mut cursor).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains(message));
    }
}

#[test]
fn request_validation_rejects_paths_but_accepts_executable_names() {
    assert!(Request::GameStarted {
        exe_hint: "game.exe".into(),
        profile: "balanced".into(),
    }
    .validate()
    .is_ok());
    for exe in [r"C:\Games\game.exe", r"..\game.exe", "/tmp/game.exe"] {
        assert!(Request::AddUserThrottle {
            exe: exe.into(),
            kbps: 256,
        }
        .validate()
        .is_err());
    }
    assert!(Request::DryRun {
        profile: r"C:\profile.json".into(),
    }
    .validate()
    .is_err());
    assert!(Request::AddUserProtected {
        exe: format!("{}.exe", "a".repeat(MAX_EXE_NAME_BYTES)),
    }
    .validate()
    .is_err());
    assert!(Request::GameStarted {
        exe_hint: "game\n.exe".into(),
        profile: "balanced".into(),
    }
    .validate()
    .is_err());
    assert!(Request::DryRun {
        profile: "p".repeat(MAX_PROFILE_NAME_BYTES + 1),
    }
    .validate()
    .is_err());
    assert!(Request::AddUserThrottle {
        exe: "game.exe".into(),
        kbps: 0,
    }
    .validate()
    .is_err());
    assert!(Request::AddUserThrottle {
        exe: "game.exe".into(),
        kbps: MAX_THROTTLE_KBPS + 1,
    }
    .validate()
    .is_err());
}

#[test]
fn request_frame_rejects_unknown_fields() {
    let value = serde_json::json!({"v": 1, "type": "Status", "unexpected": "value"});
    let mut cursor = Cursor::new(encode_frame(&value).unwrap());
    let error = read_request_frame(&mut cursor).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(error.to_string().contains("unknown request field"));
}
