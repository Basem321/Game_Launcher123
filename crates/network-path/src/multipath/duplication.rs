//! Bandwidth cap shared by tunnel senders before duplicating logical datagrams.

#[derive(Debug, Clone)]
pub struct DuplicationBudget {
    max_paths: usize,
    max_bytes_per_datagram: usize,
}

impl DuplicationBudget {
    pub fn new(max_paths: usize, max_datagram_bytes: usize) -> Self {
        Self {
            max_paths: max_paths.clamp(1, 2),
            max_bytes_per_datagram: max_datagram_bytes.saturating_mul(max_paths.clamp(1, 2)),
        }
    }

    pub fn permits(&self, selected_paths: usize, datagram_bytes: usize) -> bool {
        selected_paths > 0
            && selected_paths <= self.max_paths
            && datagram_bytes.saturating_mul(selected_paths) <= self.max_bytes_per_datagram
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplication_is_never_unlimited() {
        let budget = DuplicationBudget::new(4, 100);
        assert!(budget.permits(2, 100));
        assert!(!budget.permits(3, 50));
        assert!(!budget.permits(2, 101));
    }
}
