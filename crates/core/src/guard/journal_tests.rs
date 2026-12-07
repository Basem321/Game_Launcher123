use super::*;

#[test]
fn journal_round_trips_and_reverses_for_rollback() {
    let mut j = Journal::new(
        "sess-1".into(),
        "2026-11-27T12:00:00Z".into(),
        "balanced".into(),
        GameRef {
            pid: Some(4120),
            exe: "game.exe".into(),
        },
    );
    j.changes.push(JournalChange::Service {
        name: "BITS".into(),
        original_start: ServiceStartKind::DelayedAuto,
        was_running: true,
    });
    j.changes.push(JournalChange::Registry {
        key: r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization".into(),
        value: "DODownloadMode".into(),
        original: None,
        key_created: true,
    });
    j.changes.push(JournalChange::ProcessSuspended {
        pid: 5100,
        exe: "OneDrive.exe".into(),
        start_time: 1337000000,
        action_id: String::new(),
    });
    j.changes.push(JournalChange::QosPolicy {
        name: "RG_Throttle_steamwebhelper".into(),
        action_id: String::new(),
    });

    let json = serde_json::to_string_pretty(&j).unwrap();
    let back: Journal = serde_json::from_str(&json).unwrap();
    assert_eq!(back, j);

    let rev: Vec<_> = back.rollback_order().collect();
    assert!(matches!(rev[0], JournalChange::QosPolicy { .. }));
    assert!(matches!(rev[1], JournalChange::ProcessSuspended { .. }));
    assert!(matches!(rev[2], JournalChange::Registry { .. }));
    assert!(matches!(rev[3], JournalChange::Service { .. }));
}

#[test]
fn failed_rollback_retains_only_failed_changes_in_retryable_state() {
    let mut j = Journal::new(
        "sess-2".into(),
        "2026-11-27T12:00:00Z".into(),
        "balanced".into(),
        GameRef {
            pid: Some(4120),
            exe: "game.exe".into(),
        },
    );
    j.changes.push(JournalChange::Service {
        name: "BITS".into(),
        original_start: ServiceStartKind::Auto,
        was_running: true,
    });
    j.changes.push(JournalChange::QosPolicy {
        name: "RG_Throttle_example".into(),
        action_id: String::new(),
    });

    let mut restored = Vec::new();
    let errors = j.rollback_with(|change| {
        restored.push(change.clone());
        if matches!(change, JournalChange::QosPolicy { .. }) {
            Err("QoS restore failed".into())
        } else {
            Ok(())
        }
    });

    assert_eq!(restored.len(), 2);
    assert!(matches!(restored[0], JournalChange::QosPolicy { .. }));
    assert_eq!(errors, ["QoS restore failed"]);
    assert_eq!(j.state, JournalState::Open);
    assert_eq!(j.changes.len(), 1);
    assert!(matches!(j.changes[0], JournalChange::QosPolicy { .. }));
}

#[test]
fn failed_rollback_retries_in_lifo_order_not_fifo() {
    let mut j = Journal::new(
        "sess-3".into(),
        "2026-11-27T12:00:00Z".into(),
        "balanced".into(),
        GameRef {
            pid: Some(4120),
            exe: "game.exe".into(),
        },
    );
    j.changes.push(JournalChange::Registry {
        key: "HKLM\\A".into(),
        value: "First".into(),
        original: Some(1),
        key_created: false,
    });
    j.changes.push(JournalChange::Registry {
        key: "HKLM\\B".into(),
        value: "Second".into(),
        original: Some(2),
        key_created: false,
    });

    let mut first_pass = Vec::new();
    j.rollback_with(|change| {
        first_pass.push(change.clone());
        Err("transient".into())
    });
    assert!(
        matches!(first_pass[0], JournalChange::Registry { ref value, .. } if value == "Second")
    );
    assert!(matches!(first_pass[1], JournalChange::Registry { ref value, .. } if value == "First"));

    let mut retry_pass = Vec::new();
    j.rollback_with(|change| {
        retry_pass.push(change.clone());
        Ok(())
    });
    assert!(
        matches!(retry_pass[0], JournalChange::Registry { ref value, .. } if value == "Second")
    );
    assert!(matches!(retry_pass[1], JournalChange::Registry { ref value, .. } if value == "First"));
    assert!(j.changes.is_empty());
}

#[test]
fn legacy_registry_journal_without_key_created_deserializes_as_false() {
    let legacy = r#"{
        "schema": 1,
        "session_id": "sess-legacy",
        "started_utc": "2026-11-27T12:00:00Z",
        "profile": "balanced",
        "game": { "pid": 4120, "exe": "game.exe" },
        "state": "open",
        "changes": [
            {
                "type": "registry",
                "key": "SOFTWARE\\Policies\\Microsoft\\Windows\\DeliveryOptimization",
                "value": "DODownloadMode",
                "original": null
            }
        ]
    }"#;
    let parsed: Journal = serde_json::from_str(legacy).unwrap();
    assert!(matches!(
        parsed.changes.as_slice(),
        [JournalChange::Registry {
            original: None,
            key_created: false,
            ..
        }]
    ));
}

#[test]
fn tuning_journal_variants_round_trip_and_default_action_id() {
    let mut j = Journal::new(
        "sess-tuning".into(),
        "2026-12-06T00:00:00Z".into(),
        "balanced".into(),
        GameRef {
            pid: Some(7),
            exe: "game.exe".into(),
        },
    );
    j.changes.push(JournalChange::TuningRegistry {
        key: r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{iface}".into(),
        value: "TcpAckFrequency".into(),
        original: Some(2),
        action_id: "adaptive-tuning-tcp-ack".into(),
    });
    j.changes.push(JournalChange::CoreParking {
        original: Some(100),
        action_id: "adaptive-tuning-core-parking".into(),
    });
    let back: Journal = serde_json::from_str(&serde_json::to_string(&j).unwrap()).unwrap();
    assert_eq!(back, j);

    let legacy_variant = r#"{"type":"core_parking","original":null}"#;
    assert_eq!(
        serde_json::from_str::<JournalChange>(legacy_variant).unwrap(),
        JournalChange::CoreParking {
            original: None,
            action_id: String::new()
        }
    );
}
