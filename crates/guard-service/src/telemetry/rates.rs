//! Pure per-process byte history used by the adaptive telemetry sampler.
//! Each tick records drained ETW bytes (zero when idle) so 3 s and 10 s
//! averages decay naturally instead of pinning the last burst.

use std::collections::{HashMap, VecDeque};

use crate::adaptive::constants::BPS_WINDOW_SECS;

/// One second of drained bytes, split by transport.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetBytes {
    pub tcp_rx: u64,
    pub tcp_tx: u64,
    pub udp_rx: u64,
    pub udp_tx: u64,
}

impl NetBytes {
    pub fn total(&self) -> u64 {
        self.tcp_rx
            .saturating_add(self.tcp_tx)
            .saturating_add(self.udp_rx)
            .saturating_add(self.udp_tx)
    }

    pub fn rx(&self) -> u64 {
        self.tcp_rx.saturating_add(self.udp_rx)
    }

    pub fn tx(&self) -> u64 {
        self.tcp_tx.saturating_add(self.udp_tx)
    }

    fn add(&mut self, other: NetBytes) {
        self.tcp_rx = self.tcp_rx.saturating_add(other.tcp_rx);
        self.tcp_tx = self.tcp_tx.saturating_add(other.tcp_tx);
        self.udp_rx = self.udp_rx.saturating_add(other.udp_rx);
        self.udp_tx = self.udp_tx.saturating_add(other.udp_tx);
    }
}

/// Per-PID averages over the fixed 3 s and 10 s windows, in bytes per second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AveragedBytes {
    pub avg_3s: NetBytes,
    pub avg_10s: NetBytes,
}

/// Rolling byte history. Each sample carries the real elapsed seconds
/// since the previous drain (BUG-015): sampler ticks are nominally 1 s
/// but include up to three sequential 1 s ICMP timeouts, so dividing
/// by sample count inflated rates under packet loss.
#[derive(Debug, Default)]
pub struct RateHistory {
    samples: HashMap<u32, VecDeque<(NetBytes, f64)>>,
    capacity: usize,
}

impl RateHistory {
    pub fn new(capacity: usize) -> Self {
        Self {
            samples: HashMap::new(),
            capacity: capacity.max(3),
        }
    }

    /// Records this tick's drained bytes for every tracked PID and returns
    /// per-PID 3 s / 10 s averages. PIDs absent from `drained` record zero.
    pub fn push(
        &mut self,
        drained: &HashMap<u32, NetBytes>,
        interval_secs: f64,
    ) -> HashMap<u32, AveragedBytes> {
        let interval = if interval_secs.is_finite() && interval_secs > 0.0 {
            interval_secs
        } else {
            1.0
        };
        let mut keys: Vec<u32> = self.samples.keys().copied().collect();
        for pid in drained.keys() {
            if !self.samples.contains_key(pid) {
                keys.push(*pid);
            }
        }
        let mut out = HashMap::with_capacity(keys.len());
        for pid in keys {
            let entry = self.samples.entry(pid).or_default();
            entry.push_back((drained.get(&pid).copied().unwrap_or_default(), interval));
            if entry.len() > self.capacity {
                entry.pop_front();
            }
            // Prune samples older than the 10 s window (plus grace).
            prune_old(entry, 12.0);
            let avg_3s = average_window(entry.iter().rev(), BPS_WINDOW_SECS as f64);
            let avg_10s = average_window(entry.iter().rev(), 10.0);
            out.insert(pid, AveragedBytes { avg_3s, avg_10s });
        }
        self.samples
            .retain(|_, history| history.iter().any(|(sample, _)| sample.total() > 0));
        out
    }
}

fn prune_old(entry: &mut VecDeque<(NetBytes, f64)>, max_secs: f64) {
    let mut total: f64 = entry.iter().map(|(_, secs)| secs).sum();
    while entry.len() > 1 && total > max_secs {
        if let Some((_, secs)) = entry.pop_front() {
            total -= secs;
        } else {
            break;
        }
    }
}

/// Averages newest-first samples covering at least `window_secs`,
/// dividing by the ACTUAL covered seconds (not the sample count).
fn average_window<'a>(
    samples: impl Iterator<Item = &'a (NetBytes, f64)>,
    window_secs: f64,
) -> NetBytes {
    let mut sum = NetBytes::default();
    let mut covered = 0.0f64;
    for (sample, secs) in samples {
        sum.add(*sample);
        covered += secs;
        if covered >= window_secs {
            break;
        }
    }
    if covered <= 0.0 {
        return NetBytes::default();
    }
    let per_sec = |total: u64| (total as f64 / covered).round() as u64;
    NetBytes {
        tcp_rx: per_sec(sum.tcp_rx),
        tcp_tx: per_sec(sum.tcp_tx),
        udp_rx: per_sec(sum.udp_rx),
        udp_tx: per_sec(sum.udp_tx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(tx: u64, rx: u64) -> NetBytes {
        NetBytes {
            tcp_tx: tx,
            tcp_rx: rx,
            ..Default::default()
        }
    }

    #[test]
    fn three_second_window_drops_old_bursts() {
        let mut history = RateHistory::new(10);
        let mut drained = HashMap::new();
        drained.insert(7u32, bytes(900, 0));
        history.push(&drained, 1.0);

        let mut idle = HashMap::new();
        idle.insert(7u32, bytes(0, 0));
        history.push(&idle, 1.0);
        history.push(&idle, 1.0);
        let averaged = history.push(&idle, 1.0);
        assert_eq!(averaged[&7].avg_3s, bytes(0, 0));
        assert_eq!(averaged[&7].avg_10s, bytes(225, 0));
    }

    #[test]
    fn zero_history_is_forgotten_and_new_pids_are_tracked() {
        let mut history = RateHistory::new(10);
        let mut drained = HashMap::new();
        drained.insert(9u32, bytes(100, 50));
        let averaged = history.push(&drained, 1.0);
        assert_eq!(averaged[&9].avg_3s, bytes(100, 50));

        for _ in 0..11 {
            history.push(&HashMap::new(), 1.0);
        }
        let mut fresh = HashMap::new();
        fresh.insert(11u32, bytes(1, 2));
        assert!(history.push(&fresh, 1.0).contains_key(&11));
    }

    #[test]
    fn long_interval_does_not_inflate_rate() {
        // BUG-015: 400 bytes drained over a 4 s tick (slow ICMP round)
        // is 100 B/s, not 400 B/s.
        let mut history = RateHistory::new(10);
        let mut drained = HashMap::new();
        drained.insert(5u32, bytes(400, 0));
        let averaged = history.push(&drained, 4.0);
        assert_eq!(averaged[&5].avg_3s, bytes(100, 0));
        assert_eq!(averaged[&5].avg_10s, bytes(100, 0));
    }

    #[test]
    fn transport_split_is_preserved() {
        let mut history = RateHistory::new(10);
        let mut drained = HashMap::new();
        drained.insert(
            3u32,
            NetBytes {
                tcp_rx: 10,
                tcp_tx: 20,
                udp_rx: 30,
                udp_tx: 40,
            },
        );
        let averaged = history.push(&drained, 1.0);
        assert_eq!(averaged[&3].avg_3s.total(), 100);
        assert_eq!(averaged[&3].avg_3s.tx(), 60);
        assert_eq!(averaged[&3].avg_3s.rx(), 40);
    }
}
