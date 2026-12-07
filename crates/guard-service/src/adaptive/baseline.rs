//! Persisted idle RTT baseline. Measurement only happens during a session, so
//! the trusted baseline is the quiet median exported from a previous session.

use super::constants::{BASELINE_MAX_AGE_SECS, MIN_BASELINE_SAMPLES};
use super::signals::RttSample;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Saved idle RTT reference, written only after a quiet measured session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Baseline {
    pub internet_ms: f64,
    #[serde(default)]
    pub gateway_ms: Option<f64>,
    #[serde(default)]
    pub samples: u32,
    /// Unix seconds when the baseline was captured.
    #[serde(default)]
    pub saved_unix_s: u64,
}

impl Baseline {
    /// A baseline is usable only when it has enough samples and is not stale.
    pub fn is_usable(&self, now_unix_s: u64) -> bool {
        self.internet_ms.is_finite()
            && self.internet_ms > 0.0
            && self.samples >= MIN_BASELINE_SAMPLES
            && now_unix_s.saturating_sub(self.saved_unix_s) <= BASELINE_MAX_AGE_SECS
    }
}

/// Builds a baseline from a quiet session. Returns `None` when the median is
/// missing or too few samples were collected.
pub fn from_quiet_session(rtt: RttSample, samples: u32, now_unix_s: u64) -> Option<Baseline> {
    let internet_ms = rtt.internet_ms.filter(|v| v.is_finite() && *v > 0.0)?;
    if samples < MIN_BASELINE_SAMPLES {
        return None;
    }
    Some(Baseline {
        internet_ms,
        gateway_ms: rtt.gateway_ms,
        samples,
        saved_unix_s: now_unix_s,
    })
}

/// Loads `adaptive_baseline.json`. Missing file is normal; corrupt content is
/// reported and treated as "no baseline" (measurement-only session).
pub fn load(path: &Path) -> (Option<Baseline>, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<Baseline>(&raw) {
            Ok(baseline) => (Some(baseline), None),
            Err(error) => (
                None,
                Some(format!(
                    "adaptive baseline ignored: invalid JSON/schema ({error})"
                )),
            ),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (None, None),
        Err(error) => (
            None,
            Some(format!("adaptive baseline ignored: read failed ({error})")),
        ),
    }
}

pub fn save(path: &Path, baseline: &Baseline) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(baseline)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    crate::paths::write_atomic_fsync(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Baseline {
        Baseline {
            internet_ms: 42.0,
            gateway_ms: Some(3.0),
            samples: MIN_BASELINE_SAMPLES,
            saved_unix_s: 1_000,
        }
    }

    #[test]
    fn stale_or_thin_baselines_are_not_trusted() {
        assert!(sample().is_usable(1_000 + BASELINE_MAX_AGE_SECS));
        assert!(!sample().is_usable(1_001 + BASELINE_MAX_AGE_SECS));

        let mut thin = sample();
        thin.samples = MIN_BASELINE_SAMPLES - 1;
        assert!(!thin.is_usable(1_000));

        let mut invalid = sample();
        invalid.internet_ms = f64::NAN;
        assert!(!invalid.is_usable(1_000));
    }

    #[test]
    fn quiet_session_requires_enough_samples() {
        let rtt = RttSample {
            internet_ms: Some(30.0),
            gateway_ms: Some(2.0),
            game_ms: None,
        };
        assert!(from_quiet_session(rtt, MIN_BASELINE_SAMPLES, 5).is_some());
        assert!(from_quiet_session(rtt, MIN_BASELINE_SAMPLES - 1, 5).is_none());
        assert!(from_quiet_session(RttSample::default(), MIN_BASELINE_SAMPLES, 5).is_none());
    }

    #[test]
    fn corrupt_baseline_file_is_reported_and_ignored() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit/adaptive-baseline");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("adaptive_baseline.json");
        std::fs::write(&path, b"not-json").unwrap();
        let (baseline, warning) = load(&path);
        assert!(baseline.is_none());
        assert!(warning.unwrap().contains("invalid JSON"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
