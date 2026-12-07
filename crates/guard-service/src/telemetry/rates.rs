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

/// Rolling byte history. Bounded to the 10 s window plus one tick.
#[derive(Debug, Default)]
pub struct RateHistory {
    samples: HashMap<u32, VecDeque<NetBytes>>,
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
    pub fn push(&mut self, drained: &HashMap<u32, NetBytes>) -> HashMap<u32, AveragedBytes> {
        let mut keys: Vec<u32> = self.samples.keys().copied().collect();
        for pid in drained.keys() {
            if !self.samples.contains_key(pid) {
                keys.push(*pid);
            }
        }
        let mut out = HashMap::with_capacity(keys.len());
        for pid in keys {
            let entry = self.samples.entry(pid).or_default();
            entry.push_back(drained.get(&pid).copied().unwrap_or_default());
            if entry.len() > self.capacity {
                entry.pop_front();
            }
            let avg_3s = average(entry.iter().rev().take(BPS_WINDOW_SECS));
            let avg_10s = average(entry.iter());
            out.insert(pid, AveragedBytes { avg_3s, avg_10s });
        }
        self.samples
            .retain(|_, history| history.iter().any(|sample| sample.total() > 0));
        out
    }
}

fn average<'a>(samples: impl Iterator<Item = &'a NetBytes>) -> NetBytes {
    let mut sum = NetBytes::default();
    let mut count = 0u64;
    for sample in samples {
        sum.add(*sample);
        count += 1;
    }
    if count == 0 {
        return sum;
    }
    NetBytes {
        tcp_rx: sum.tcp_rx / count,
        tcp_tx: sum.tcp_tx / count,
        udp_rx: sum.udp_rx / count,
        udp_tx: sum.udp_tx / count,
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
        history.push(&drained);

        let mut idle = HashMap::new();
        idle.insert(7u32, bytes(0, 0));
        history.push(&idle);
        history.push(&idle);
        let averaged = history.push(&idle);
        assert_eq!(averaged[&7].avg_3s, bytes(0, 0));
        assert_eq!(averaged[&7].avg_10s, bytes(225, 0));
    }

    #[test]
    fn zero_history_is_forgotten_and_new_pids_are_tracked() {
        let mut history = RateHistory::new(10);
        let mut drained = HashMap::new();
        drained.insert(9u32, bytes(100, 50));
        let averaged = history.push(&drained);
        assert_eq!(averaged[&9].avg_3s, bytes(100, 50));

        for _ in 0..11 {
            history.push(&HashMap::new());
        }
        let mut fresh = HashMap::new();
        fresh.insert(11u32, bytes(1, 2));
        assert!(history.push(&fresh).contains_key(&11));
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
        let averaged = history.push(&drained);
        assert_eq!(averaged[&3].avg_3s.total(), 100);
        assert_eq!(averaged[&3].avg_3s.tx(), 60);
        assert_eq!(averaged[&3].avg_3s.rx(), 40);
    }
}
