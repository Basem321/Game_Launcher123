//! Per-session u64 logical sequence allocation with explicit nonce exhaustion.

use crate::error::{EngineError, Result};

#[derive(Debug, Clone)]
pub struct SequenceManager {
    next: u64,
}

impl Default for SequenceManager {
    fn default() -> Self {
        Self { next: 1 }
    }
}

impl SequenceManager {
    pub fn with_next(next: u64) -> Result<Self> {
        if next == 0 {
            Err(EngineError::new(
                "SequenceExhausted",
                "a new authenticated session is required",
            ))
        } else {
            Ok(Self { next })
        }
    }

    pub fn next_sequence(&mut self) -> Result<u64> {
        if self.next == 0 {
            return Err(EngineError::new(
                "SequenceExhausted",
                "sequence exhausted; rekey instead of reusing a nonce",
            ));
        }
        let value = self.next;
        self.next = self.next.wrapping_add(1);
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sequence_starts_at_one_and_closes_instead_of_nonce_wrap() {
        let mut sequence = SequenceManager::default();
        assert_eq!(sequence.next_sequence().unwrap(), 1);
        let mut ending = SequenceManager::with_next(u64::MAX).unwrap();
        assert_eq!(ending.next_sequence().unwrap(), u64::MAX);
        assert_eq!(
            ending.next_sequence().unwrap_err().code,
            "SequenceExhausted"
        );
    }
}
