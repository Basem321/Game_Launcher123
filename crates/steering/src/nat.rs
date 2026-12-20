//! Stateful NAT/flow table for relayed IPv4 UDP traffic.
//!
//! Each outbound game flow is keyed by (client source, remote destination).
//! Responses from the relay carry the remote endpoint (the transport keeps
//! one authenticated session per destination) and are mapped back to the
//! most recent client flow for that endpoint.

use std::net::SocketAddrV4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NatEntry {
    pub client: SocketAddrV4,
    pub remote: SocketAddrV4,
    pub last_seen_ms: u64,
}

#[derive(Debug, Clone)]
pub struct NatTable {
    entries: Vec<NatEntry>,
    max_entries: usize,
    ttl_ms: u64,
}

impl NatTable {
    pub fn new(max_entries: usize, ttl_ms: u64) -> Self {
        Self {
            entries: Vec::new(),
            max_entries: max_entries.max(1),
            ttl_ms: ttl_ms.max(1),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    fn expire(&mut self, now_ms: u64) {
        let ttl = self.ttl_ms;
        self.entries
            .retain(|entry| now_ms.saturating_sub(entry.last_seen_ms) <= ttl);
    }

    /// Records an outbound datagram and returns the flow entry. Oldest
    /// entries are evicted when the bounded table is full.
    pub fn observe_outbound(
        &mut self,
        client: SocketAddrV4,
        remote: SocketAddrV4,
        now_ms: u64,
    ) -> NatEntry {
        self.expire(now_ms);
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.client == client && entry.remote == remote)
        {
            let entry = &mut self.entries[index];
            entry.last_seen_ms = now_ms;
            return entry.clone();
        }
        while self.entries.len() >= self.max_entries {
            self.entries.remove(0);
        }
        let entry = NatEntry {
            client,
            remote,
            last_seen_ms: now_ms,
        };
        self.entries.push(entry.clone());
        entry
    }

    /// Maps an inbound payload from `remote` back to the client endpoint.
    /// Prefers the most recently active flow for that remote endpoint.
    pub fn translate_inbound(&mut self, remote: SocketAddrV4, now_ms: u64) -> Option<NatEntry> {
        self.expire(now_ms);
        let entry = self
            .entries
            .iter()
            .filter(|entry| entry.remote == remote)
            .max_by_key(|entry| entry.last_seen_ms)?
            .clone();
        if let Some(found) = self
            .entries
            .iter_mut()
            .find(|item| item.client == entry.client && item.remote == entry.remote)
        {
            found.last_seen_ms = now_ms;
        }
        Some(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn reverse_mapping_uses_latest_flow_and_expires() {
        let client = SocketAddrV4::new(Ipv4Addr::new(10, 66, 0, 2), 50000);
        let remote = SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 9), 27015);
        let mut nat = NatTable::new(8, 1000);
        nat.observe_outbound(client, remote, 100);
        let inbound = nat.translate_inbound(remote, 200).unwrap();
        assert_eq!(inbound.client, client);
        assert_eq!(inbound.remote, remote);
        assert!(nat.translate_inbound(remote, 5000).is_none());
    }

    #[test]
    fn bounded_table_evicts_oldest_and_handles_multiple_clients() {
        let remote = SocketAddrV4::new(Ipv4Addr::new(198, 51, 100, 7), 9000);
        let mut nat = NatTable::new(2, 10_000);
        let a = SocketAddrV4::new(Ipv4Addr::new(10, 66, 0, 2), 1000);
        let b = SocketAddrV4::new(Ipv4Addr::new(10, 66, 0, 2), 1001);
        let c = SocketAddrV4::new(Ipv4Addr::new(10, 66, 0, 2), 1002);
        nat.observe_outbound(a, remote, 1);
        nat.observe_outbound(b, remote, 2);
        assert_eq!(nat.len(), 2);
        nat.observe_outbound(c, remote, 3);
        assert_eq!(nat.len(), 2);
        assert_eq!(nat.translate_inbound(remote, 4).unwrap().client, c);
        nat.clear();
        assert!(nat.is_empty());
    }
}
