//! Bounded outstanding authenticated probe bookkeeping and conservative rate cap.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy)]
pub struct OutstandingProbe {
    pub path_id: u16,
    pub sent_ms: u64,
}

#[derive(Debug)]
pub struct ProbeBook {
    outstanding: HashMap<u64, OutstandingProbe>,
    capacity: usize,
    max_per_second: u32,
    window_start_ms: u64,
    sent_in_window: u32,
}

impl ProbeBook {
    pub fn new(capacity: usize, max_per_second: u32) -> Self {
        Self {
            outstanding: HashMap::new(),
            capacity: capacity.clamp(1, 16),
            max_per_second: max_per_second.clamp(1, 4),
            window_start_ms: 0,
            sent_in_window: 0,
        }
    }

    pub fn begin(&mut self, sequence: u64, path_id: u16, now_ms: u64) -> bool {
        if now_ms.saturating_sub(self.window_start_ms) >= 1000 {
            self.window_start_ms = now_ms;
            self.sent_in_window = 0;
        }
        if self.sent_in_window >= self.max_per_second
            || self.outstanding.len() >= self.capacity
            || self.outstanding.contains_key(&sequence)
        {
            return false;
        }
        self.sent_in_window += 1;
        self.outstanding.insert(
            sequence,
            OutstandingProbe {
                path_id,
                sent_ms: now_ms,
            },
        );
        true
    }

    pub fn complete(
        &mut self,
        sequence: u64,
        now_ms: u64,
        timeout_ms: u64,
    ) -> Option<(u16, Option<f64>)> {
        let probe = self.outstanding.remove(&sequence)?;
        let elapsed = now_ms.saturating_sub(probe.sent_ms);
        Some((
            probe.path_id,
            (elapsed <= timeout_ms).then_some(elapsed as f64),
        ))
    }

    pub fn expire(&mut self, now_ms: u64, timeout_ms: u64) -> Vec<u16> {
        let expired: Vec<u64> = self
            .outstanding
            .iter()
            .filter(|(_, probe)| now_ms.saturating_sub(probe.sent_ms) > timeout_ms)
            .map(|(sequence, _)| *sequence)
            .collect();
        expired
            .iter()
            .filter_map(|sequence| self.outstanding.remove(sequence))
            .map(|probe| probe.path_id)
            .collect()
    }

    pub fn len(&self) -> usize {
        self.outstanding.len()
    }

    pub fn is_empty(&self) -> bool {
        self.outstanding.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probes_are_rate_limited_and_time_out() {
        let mut book = ProbeBook::new(1, 1);
        assert!(book.begin(1, 2, 0));
        assert!(!book.begin(2, 3, 0));
        assert_eq!(book.expire(900, 800), vec![2]);
        assert_eq!(book.complete(1, 901, 800), None);
    }
}
