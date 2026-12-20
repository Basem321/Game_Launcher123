//! Small bounded token buckets for relay handshakes and session traffic.

#[derive(Debug, Clone)]
pub struct TokenBucket {
    rate: f64,
    tokens: f64,
    last_ms: u64,
}

impl TokenBucket {
    pub fn new(per_second: u32, now_ms: u64) -> Self {
        let rate = per_second.clamp(1, 100_000) as f64;
        Self {
            rate,
            tokens: rate,
            last_ms: now_ms,
        }
    }

    pub fn allow(&mut self, now_ms: u64) -> bool {
        let elapsed = now_ms.saturating_sub(self.last_ms).min(1000) as f64;
        self.tokens = (self.tokens + elapsed * self.rate / 1000.0).min(self.rate);
        self.last_ms = now_ms;
        if self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_refills_with_bounded_burst() {
        let mut bucket = TokenBucket::new(2, 0);
        assert!(bucket.allow(0));
        assert!(bucket.allow(0));
        assert!(!bucket.allow(0));
        assert!(bucket.allow(500));
        assert!(!bucket.allow(500));
        assert!(bucket.allow(1000));
    }
}
