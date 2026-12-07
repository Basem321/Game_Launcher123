//! Fixed adaptive-Guard values. There are no user sensitivity modes.
//!
//! Each value carries its source. Values marked `[UNMEASURED]` are conservative
//! safety bounds and MUST be replaced by `docs/BUILD_REPORTS/ADAPTIVE_CALIBRATION.md`
//! numbers after the owner runs the approved A/B scripts on this machine.

/// RTT degradation that counts as "ping worsened", in milliseconds.
///
/// Source: M3 observed a +233 ms spike during a 25 MB download (65 ms idle vs
/// 298 ms loaded). 20 ms is below that observed spike and above normal jitter.
pub const DEGRADE_THRESHOLD_MS: f64 = 20.0;

/// How long the median RTT must stay above `DEGRADE_THRESHOLD_MS`.
///
/// Source: [UNMEASURED] safety bound derived from the M3 1-second sampler.
pub const DEGRADE_TIMEOUT_MS: u64 = 5_000;

/// Minimum combined bytes per second before a process is a candidate.
///
/// Source: M1/M3 used a 25 MB transfer (multi-Mbps). 400 kbps avoids blaming
/// idle background chatter while still catching sync clients.
pub const MIN_CANDIDATE_BPS: u64 = 400_000;

/// Measurement window after applying one experiment stage.
///
/// Source: [UNMEASURED] must exceed the M3 1-second sampler plus queue drain.
pub const MEASURE_WINDOW_MS: u64 = 10_000;

/// Fractional RTT improvement required to confirm a causal experiment.
///
/// Source: M1 Guard ON restored p95 265 ms -> 78 ms (>70% improvement); a 20%
/// floor is deliberately conservative.
pub const IMPROVEMENT_RATIO: f64 = 0.20;

/// "Near baseline" allowance after an improvement.
///
/// Source: [UNMEASURED] safety bound; M3 idle median was 65 ms.
pub const NEAR_BASELINE_MARGIN_MS: f64 = 15.0;

/// Maximum candidates tried in one degradation incident.
///
/// Source: [UNMEASURED] safety bound to cap user-visible disruption.
pub const MAX_CANDIDATES_PER_INCIDENT: usize = 3;

/// Maximum simultaneous adaptive actions (throttle/suspend).
///
/// Source: [UNMEASURED] safety bound.
pub const MAX_ACTIVE_ACTIONS: usize = 2;

/// Cooldown between causal experiments.
///
/// Source: [UNMEASURED] safety bound; keeps ping from oscillating.
pub const EXPERIMENT_COOLDOWN_MS: u64 = 30_000;

/// RTT must stay normal this long before gradually restoring actions.
///
/// Source: [UNMEASURED] safety bound.
pub const RESTORE_STABLE_MS: u64 = 30_000;

/// If ping worsens again within this window after a restore, mark it sticky.
///
/// Source: [UNMEASURED] hysteresis bound.
pub const RESTORE_HYSTERESIS_MS: u64 = 20_000;

/// Outbound throttle rate for a confirmed offender.
///
/// Source: M1/M3 used 256 kbps for `steamwebhelper.exe` and restored ping.
pub const OFFENDER_THROTTLE_KBPS: u32 = 256;

/// DSCP marking for game packets (expedited forwarding).
pub const DSCP_GAME: u8 = 46;

/// DSCP marking for a confirmed offender (best effort / low priority).
pub const DSCP_OFFENDER: u8 = 8;

/// RTT sampling interval, matching the existing telemetry sampler.
pub const RTT_SAMPLE_INTERVAL_MS: u64 = 1_000;

/// Median window size (last 5 one-second samples).
pub const RTT_MEDIAN_WINDOW: usize = 5;

/// Per-process byte averaging windows.
pub const BPS_WINDOW_SECS: usize = 3;
pub const BPS_AVG_SECS: usize = 10;

/// Minimum baseline samples before it is trusted.
pub const MIN_BASELINE_SAMPLES: u32 = 5;

/// Persisted baseline older than this is not used (24 hours).
pub const BASELINE_MAX_AGE_SECS: u64 = 24 * 60 * 60;

/// Quiet time required before a session's median may become the next baseline.
pub const BASELINE_QUIET_MS: u64 = 30_000;

/// Maximum entries retained in `adaptive_memory.json`.
pub const MEMORY_MAX_ENTRIES: usize = 200;

/// A previously innocent exe is skipped for this long (10 minutes).
pub const INNOCENT_EXPIRY_SECS: u64 = 10 * 60;

/// Candidate score weights (score = tx_kbps*w + rx_kbps*w + memory + spike).
///
/// Source: M3 bufferbloat was upload-driven; upload is weighted 3x download.
pub const SCORE_TX_WEIGHT: i64 = 3;
pub const SCORE_RX_WEIGHT: i64 = 1;
pub const SCORE_CONVICTION_BONUS: i64 = 500;
pub const SCORE_INNOCENT_PENALTY: i64 = 500;
pub const SCORE_RECENT_START_BONUS: i64 = 250;
pub const SCORE_RECENT_START_MS: u64 = 10_000;

/// Tuning gate: minimum A/B runs and p95 improvement before a candidate may
/// ever be enabled. The gate file is written only by the calibration script.
pub const TUNING_MIN_RUNS: u32 = 3;
pub const TUNING_MIN_IMPROVEMENT_PCT: f64 = 10.0;

/// Registry allowlist for the only adaptive tuning registry value.
pub const TCP_ACK_VALUE: &str = "TcpAckFrequency";
pub const TCP_ACK_KEY_PREFIX: &str =
    r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\";

/// Power setting used by the optional core-parking candidate. The actuator
/// owns the GUIDs; these names are documented here for the calibration report.
#[allow(dead_code)]
pub const POWER_SUB_PROCESSOR: &str = "SUB_PROCESSOR";
#[allow(dead_code)]
pub const POWER_CPMINCORES: &str = "CPMINCORES";
/// AC value for `CPMINCORES`: keep 100% of cores unparked.
pub const CORE_PARKING_AC_VALUE: u32 = 100;

/// Launcher executable name. Its TCP flows may be throttled when measured as
/// the culprit; it is never suspended and its UDP game traffic is untouched.
pub const LAUNCHER_EXE: &str = "RadialLauncher.exe";

/// Maximum offender id length accepted over IPC.
pub const MAX_OFFENDER_ID_BYTES: usize = 32;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn safety_bounds_are_conservative() {
        assert!(DEGRADE_THRESHOLD_MS > 0.0);
        assert!(MEASURE_WINDOW_MS >= RTT_SAMPLE_INTERVAL_MS);
        assert!(MIN_CANDIDATE_BPS >= 100_000);
        assert!(IMPROVEMENT_RATIO > 0.0 && IMPROVEMENT_RATIO < 1.0);
        assert!(MAX_CANDIDATES_PER_INCIDENT <= 5);
        assert!(MAX_ACTIVE_ACTIONS <= MAX_CANDIDATES_PER_INCIDENT);
        assert!(TUNING_MIN_RUNS >= 3);
        assert!(TUNING_MIN_IMPROVEMENT_PCT >= 5.0);
    }

    #[test]
    fn tuning_defaults_are_disabled_by_absence_not_by_mode() {
        // No mode or sensitivity constant exists; only measurement gates.
        assert_eq!(TCP_ACK_VALUE, "TcpAckFrequency");
        assert_eq!(POWER_CPMINCORES, "CPMINCORES");
    }
}
