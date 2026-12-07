//! Adaptive status payload carried in `Response::Status.adaptive`. The wire
//! types live in `radial_ipc` so clients and the service share one schema.

pub use radial_ipc::{AdaptiveActionReport, AdaptiveDecision, AdaptiveReport};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_round_trips_with_optional_fields_absent() {
        let report = AdaptiveReport {
            active: true,
            actions: vec![AdaptiveActionReport {
                id: "adaptive-1".into(),
                exe: "sync.exe".into(),
                kind: "throttle".into(),
                ping_before_ms: Some(120.0),
                ping_after_ms: Some(41.0),
                bytes_bps: 900_000,
                reason: "upload contention".into(),
                active: true,
            }],
            decisions: vec![AdaptiveDecision {
                at: "2026-12-06T00:00:00Z".into(),
                exe: "sync.exe".into(),
                action: "throttle".into(),
                ping_before_ms: Some(120.0),
                ping_after_ms: Some(41.0),
                bytes_bps: 900_000,
                reason: "improved and near baseline".into(),
            }],
            ..Default::default()
        };
        let json = serde_json::to_string(&report).unwrap();
        let back: AdaptiveReport = serde_json::from_str(&json).unwrap();
        assert_eq!(back, report);
    }

    #[test]
    fn legacy_status_payload_without_adaptive_fields_still_parses() {
        let report: AdaptiveReport = serde_json::from_str("{}").unwrap();
        assert!(!report.active);
        assert!(report.actions.is_empty());
        assert!(report.external_cause.is_none());
    }
}
