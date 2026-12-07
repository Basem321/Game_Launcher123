//! Measurement-gated tuning. Every candidate is disabled unless the
//! calibration script wrote `tuning_gate.json` with enough measured runs.
//! Keys and values are hardcoded allowlists; the catalog is never consulted.

use super::constants::{
    TCP_ACK_KEY_PREFIX, TCP_ACK_VALUE, TUNING_MIN_IMPROVEMENT_PCT, TUNING_MIN_RUNS,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TuningGate {
    #[serde(default)]
    pub dscp_game: bool,
    #[serde(default)]
    pub dscp_offender: bool,
    #[serde(default)]
    pub tcp_ack: bool,
    #[serde(default)]
    pub core_parking: bool,
    #[serde(default)]
    pub runs: u32,
    #[serde(default)]
    pub improvement_pct: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TuningCandidate {
    DscpGame,
    DscpOffender,
    TcpAck,
    CoreParking,
}

impl TuningCandidate {
    pub fn label(self) -> &'static str {
        match self {
            Self::DscpGame => "dscp_game",
            Self::DscpOffender => "dscp_offender",
            Self::TcpAck => "tcp_ack",
            Self::CoreParking => "core_parking",
        }
    }
}

/// A flag alone is not enough: calibration must also prove enough runs and
/// improvement. This prevents a hand-written gate from enabling tuning.
pub fn allowed(gate: &TuningGate, candidate: TuningCandidate) -> bool {
    let measured =
        gate.runs >= TUNING_MIN_RUNS && gate.improvement_pct >= TUNING_MIN_IMPROVEMENT_PCT;
    measured
        && match candidate {
            TuningCandidate::DscpGame => gate.dscp_game,
            TuningCandidate::DscpOffender => gate.dscp_offender,
            TuningCandidate::TcpAck => gate.tcp_ack,
            TuningCandidate::CoreParking => gate.core_parking,
        }
}

/// Loads the gate written only by `scripts/admin/calibrate-tuning.ps1`.
/// Any read or schema error disables all tuning (fail closed).
pub fn load(path: &Path) -> (TuningGate, Option<String>) {
    match std::fs::read_to_string(path) {
        // Windows PowerShell 5.1 writes UTF-8 with a BOM by default; a BOM is
        // an encoding artifact, not a corrupt gate, so tolerate it.
        Ok(raw) => match serde_json::from_str::<TuningGate>(raw.trim_start_matches('\u{feff}')) {
            Ok(gate) => (gate, None),
            Err(error) => (
                TuningGate::default(),
                Some(format!(
                    "tuning gate ignored: invalid JSON/schema ({error}); all tuning disabled"
                )),
            ),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (TuningGate::default(), None),
        Err(error) => (
            TuningGate::default(),
            Some(format!(
                "tuning gate ignored: read failed ({error}); all tuning disabled"
            )),
        ),
    }
}

/// The only adaptive registry mutation is `TcpAckFrequency` under the active
/// interface's `Tcpip\Parameters\Interfaces\{GUID}` key.
pub fn tcp_ack_allowlisted(key: &str, value: &str) -> bool {
    value == TCP_ACK_VALUE
        && key.starts_with(TCP_ACK_KEY_PREFIX)
        && key.len() > TCP_ACK_KEY_PREFIX.len()
        && !key[TCP_ACK_KEY_PREFIX.len()..].contains('\\')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured_gate() -> TuningGate {
        TuningGate {
            dscp_game: true,
            dscp_offender: true,
            tcp_ack: true,
            core_parking: true,
            runs: TUNING_MIN_RUNS,
            improvement_pct: TUNING_MIN_IMPROVEMENT_PCT,
        }
    }

    #[test]
    fn absent_or_unmeasured_gate_disables_every_candidate() {
        let absent = TuningGate::default();
        for candidate in [
            TuningCandidate::DscpGame,
            TuningCandidate::DscpOffender,
            TuningCandidate::TcpAck,
            TuningCandidate::CoreParking,
        ] {
            assert!(!allowed(&absent, candidate));
        }

        let mut unmeasured = measured_gate();
        unmeasured.runs = TUNING_MIN_RUNS - 1;
        assert!(!allowed(&unmeasured, TuningCandidate::TcpAck));

        let mut weak = measured_gate();
        weak.improvement_pct = TUNING_MIN_IMPROVEMENT_PCT - 0.1;
        assert!(!allowed(&weak, TuningCandidate::TcpAck));
    }

    #[test]
    fn measured_gate_enables_only_flagged_candidates() {
        let mut gate = measured_gate();
        gate.core_parking = false;
        assert!(allowed(&gate, TuningCandidate::TcpAck));
        assert!(!allowed(&gate, TuningCandidate::CoreParking));
    }

    #[test]
    fn corrupt_gate_file_fails_closed() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit/tuning-gate");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tuning_gate.json");
        std::fs::write(&path, b"not-json").unwrap();
        let (gate, warning) = load(&path);
        assert_eq!(gate, TuningGate::default());
        assert!(warning.unwrap().contains("all tuning disabled"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn utf8_bom_gate_is_parsed_but_schema_is_still_enforced() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit/tuning-gate-bom");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tuning_gate.json");
        let measured = "\u{feff}{\"tcp_ack\":true,\"runs\":3,\"improvement_pct\":10}";
        std::fs::write(&path, measured).unwrap();
        let (gate, warning) = load(&path);
        assert!(warning.is_none());
        assert!(allowed(&gate, TuningCandidate::TcpAck));
        assert!(!allowed(&gate, TuningCandidate::CoreParking));

        let weak = "\u{feff}{\"tcp_ack\":true,\"runs\":1,\"improvement_pct\":1}";
        std::fs::write(&path, weak).unwrap();
        let (gate, warning) = load(&path);
        assert!(warning.is_none());
        assert!(!allowed(&gate, TuningCandidate::TcpAck));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn registry_allowlist_is_exact() {
        let key = format!(r"{TCP_ACK_KEY_PREFIX}{{12345678-1234-1234-1234-123456789abc}}");
        assert!(tcp_ack_allowlisted(&key, "TcpAckFrequency"));
        assert!(!tcp_ack_allowlisted(&key, "TcpNoDelay"));
        assert!(!tcp_ack_allowlisted(r"SOFTWARE\Other", "TcpAckFrequency"));
        assert!(!tcp_ack_allowlisted(
            &format!("{key}\\SubKey"),
            "TcpAckFrequency"
        ));
    }
}
