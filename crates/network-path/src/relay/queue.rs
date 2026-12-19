//! Fixed-count/byte queue used only when a nonblocking socket applies backpressure.

use std::collections::VecDeque;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct QueueUsage {
    pub datagrams: usize,
    pub bytes: usize,
}

impl QueueUsage {
    pub fn add(&mut self, bytes: usize) {
        self.datagrams = self.datagrams.saturating_add(1);
        self.bytes = self.bytes.saturating_add(bytes);
    }

    pub fn remove(&mut self, bytes: usize) {
        self.datagrams = self.datagrams.saturating_sub(1);
        self.bytes = self.bytes.saturating_sub(bytes);
    }
}

#[derive(Debug)]
pub struct PacketQueue {
    packets: VecDeque<Vec<u8>>,
    bytes: usize,
}

impl PacketQueue {
    pub fn new() -> Self {
        Self {
            packets: VecDeque::new(),
            bytes: 0,
        }
    }

    pub fn push(&mut self, packet: Vec<u8>, count_left: usize, bytes_left: usize) -> bool {
        if self.packets.len() >= count_left || self.bytes.saturating_add(packet.len()) > bytes_left
        {
            return false;
        }
        self.bytes += packet.len();
        self.packets.push_back(packet);
        true
    }

    pub fn pop(&mut self) -> Option<Vec<u8>> {
        let packet = self.packets.pop_front()?;
        self.bytes = self.bytes.saturating_sub(packet.len());
        Some(packet)
    }

    pub fn len(&self) -> usize {
        self.packets.len()
    }

    pub fn usage(&self) -> QueueUsage {
        QueueUsage {
            datagrams: self.len(),
            bytes: self.bytes,
        }
    }
}

impl Default for PacketQueue {
    fn default() -> Self {
        Self::new()
    }
}
