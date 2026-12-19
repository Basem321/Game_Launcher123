//! Constant-memory serial replay window and bounded authenticated session table.

use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acceptance {
    First,
    Newest,
    OutOfOrder,
    Duplicate,
    Stale,
}

#[derive(Debug, Clone)]
pub struct ReplayWindow {
    width: usize,
    highest: u64,
    initialized: bool,
    bits: Vec<u64>,
}

impl ReplayWindow {
    pub fn new(width: usize) -> Self {
        let width = width.clamp(64, 4096);
        Self {
            width,
            highest: 0,
            initialized: false,
            bits: vec![0; width.div_ceil(64)],
        }
    }

    pub fn accept(&mut self, sequence: u64) -> Acceptance {
        if !self.initialized {
            self.initialized = true;
            self.highest = sequence;
            self.bits[0] = 1;
            return Acceptance::First;
        }
        let forward = sequence.wrapping_sub(self.highest);
        if forward > 0 && forward < (1u64 << 63) {
            if forward as usize >= self.width {
                self.bits.fill(0);
            } else {
                self.shift_left(forward as usize);
            }
            self.highest = sequence;
            self.bits[0] |= 1;
            return Acceptance::Newest;
        }
        let distance = self.highest.wrapping_sub(sequence);
        if distance == 0 {
            return Acceptance::Duplicate;
        }
        if distance >= self.width as u64 || distance >= (1u64 << 63) {
            return Acceptance::Stale;
        }
        let index = distance as usize;
        let mask = 1u64 << (index % 64);
        let slot = &mut self.bits[index / 64];
        if *slot & mask != 0 {
            Acceptance::Duplicate
        } else {
            *slot |= mask;
            Acceptance::OutOfOrder
        }
    }

    fn shift_left(&mut self, amount: usize) {
        let words = amount / 64;
        let bits = amount % 64;
        for index in (0..self.bits.len()).rev() {
            let source = index.checked_sub(words + 1);
            let same = index.checked_sub(words);
            self.bits[index] = (same.map(|i| self.bits[i] << bits).unwrap_or(0))
                | (source
                    .filter(|_| bits > 0)
                    .map(|i| self.bits[i] >> (64 - bits))
                    .unwrap_or(0));
        }
    }
}

#[derive(Debug)]
struct SessionReplay {
    window: ReplayWindow,
    last_used: Instant,
}

#[derive(Debug)]
pub struct ReplaySessions {
    sessions: HashMap<u64, SessionReplay>,
    capacity: usize,
    width: usize,
}

impl ReplaySessions {
    pub fn new(capacity: usize, width: usize) -> Self {
        Self {
            sessions: HashMap::new(),
            capacity: capacity.clamp(1, 128),
            width,
        }
    }

    pub fn create(&mut self, session_id: u64, now: Instant) -> bool {
        if self.sessions.contains_key(&session_id) {
            return false;
        }
        if self.sessions.len() == self.capacity {
            return false;
        }
        self.sessions.insert(
            session_id,
            SessionReplay {
                window: ReplayWindow::new(self.width),
                last_used: now,
            },
        );
        true
    }

    pub fn accept(&mut self, session_id: u64, sequence: u64, now: Instant) -> Option<Acceptance> {
        let session = self.sessions.get_mut(&session_id)?;
        session.last_used = now;
        Some(session.window.accept(sequence))
    }

    pub fn remove(&mut self, session_id: u64) -> bool {
        self.sessions.remove(&session_id).is_some()
    }

    pub fn expire(&mut self, now: Instant, idle: Duration) -> usize {
        let before = self.sessions.len();
        self.sessions
            .retain(|_, session| now.saturating_duration_since(session.last_used) < idle);
        before - self.sessions.len()
    }

    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_duplicate_out_of_order_old_and_boundaries() {
        let mut window = ReplayWindow::new(64);
        assert_eq!(window.accept(10), Acceptance::First);
        assert_eq!(window.accept(10), Acceptance::Duplicate);
        assert_eq!(window.accept(12), Acceptance::Newest);
        assert_eq!(window.accept(11), Acceptance::OutOfOrder);
        assert_eq!(window.accept(11), Acceptance::Duplicate);
        assert_eq!(window.accept(100), Acceptance::Newest);
        assert_eq!(window.accept(10), Acceptance::Stale);
    }

    #[test]
    fn u64_serial_wrap_is_accepted_without_large_allocation() {
        let mut window = ReplayWindow::new(128);
        window.accept(u64::MAX - 1);
        assert_eq!(window.accept(u64::MAX), Acceptance::Newest);
        assert_eq!(window.accept(0), Acceptance::Newest);
        assert_eq!(window.accept(1), Acceptance::Newest);
        assert_eq!(window.accept(u64::MAX - 2), Acceptance::OutOfOrder);
        assert_eq!(window.accept(u64::MAX - 2), Acceptance::Duplicate);
    }

    #[test]
    fn independent_sessions_expire_and_capacity_is_bounded() {
        let start = Instant::now();
        let mut sessions = ReplaySessions::new(2, 64);
        assert!(sessions.create(1, start));
        assert!(sessions.create(2, start));
        assert!(!sessions.create(3, start));
        assert_eq!(sessions.accept(1, 9, start), Some(Acceptance::First));
        assert_eq!(sessions.accept(2, 9, start), Some(Acceptance::First));
        assert_eq!(
            sessions.expire(start + Duration::from_secs(10), Duration::from_secs(5)),
            2
        );
    }
}
