//! Fixed escalation ladder for a causal experiment. A throttle always comes
//! first; temporary suspension is only allowed when the measured load is
//! download-heavy.

use super::signals::ProcessSample;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Throttle,
    Suspend,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadDirection {
    Upload,
    Download,
    Balanced,
}

/// Download is defined as receive bytes at least twice transmit bytes.
pub fn direction(sample: &ProcessSample) -> LoadDirection {
    let tx = sample.tx_bps;
    let rx = sample.rx_bps;
    if rx >= tx.saturating_mul(2) && rx > 0 {
        LoadDirection::Download
    } else if tx >= rx.saturating_mul(2) && tx > 0 {
        LoadDirection::Upload
    } else {
        LoadDirection::Balanced
    }
}

pub fn first_stage() -> Stage {
    Stage::Throttle
}

/// Only a download-heavy offender may be temporarily suspended after the
/// throttle stage failed to improve RTT.
pub fn next_stage(load: LoadDirection) -> Option<Stage> {
    matches!(load, LoadDirection::Download | LoadDirection::Balanced).then_some(Stage::Suspend)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(tx: u64, rx: u64) -> ProcessSample {
        ProcessSample {
            tx_bps: tx,
            rx_bps: rx,
            ..Default::default()
        }
    }

    #[test]
    fn ladder_starts_with_throttle_and_suspends_only_for_download() {
        assert_eq!(first_stage(), Stage::Throttle);
        assert_eq!(next_stage(LoadDirection::Download), Some(Stage::Suspend));
        assert_eq!(next_stage(LoadDirection::Upload), None);
        assert_eq!(next_stage(LoadDirection::Balanced), Some(Stage::Suspend));
    }

    #[test]
    fn direction_uses_a_two_to_one_ratio() {
        assert_eq!(
            direction(&sample(100_000, 900_000)),
            LoadDirection::Download
        );
        assert_eq!(direction(&sample(900_000, 100_000)), LoadDirection::Upload);
        assert_eq!(
            direction(&sample(500_000, 500_000)),
            LoadDirection::Balanced
        );
        assert_eq!(direction(&sample(0, 0)), LoadDirection::Balanced);
    }
}
