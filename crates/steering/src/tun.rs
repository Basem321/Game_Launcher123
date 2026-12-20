//! Device abstraction over the TUN adapter so the engine is testable
//! without administrator rights or a real network adapter.

use std::collections::VecDeque;

pub trait TunDevice: Send {
    /// Returns the next outbound IP packet written by the OS, if any.
    fn read_packet(&mut self) -> Result<Option<Vec<u8>>, String>;
    /// Writes an inbound IP packet back to the OS stack.
    fn write_packet(&mut self, packet: &[u8]) -> Result<(), String>;
    fn name(&self) -> &str;
}

/// In-memory TUN device used by automated tests.
#[derive(Debug, Default)]
pub struct MemoryTun {
    pub name: String,
    inbound: VecDeque<Vec<u8>>,
    outbound: Vec<Vec<u8>>,
    closed: bool,
}

impl MemoryTun {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            ..Default::default()
        }
    }

    /// Simulates the OS stack handing a packet to the adapter.
    pub fn inject_from_os(&mut self, packet: Vec<u8>) {
        if !self.closed {
            self.inbound.push_back(packet);
        }
    }

    /// Packets the engine wrote back to the OS stack.
    pub fn written(&self) -> &[Vec<u8>] {
        &self.outbound
    }

    pub fn take_written(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.outbound)
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn close(&mut self) {
        self.closed = true;
        self.inbound.clear();
    }
}

impl TunDevice for MemoryTun {
    fn read_packet(&mut self) -> Result<Option<Vec<u8>>, String> {
        Ok(self.inbound.pop_front())
    }

    fn write_packet(&mut self, packet: &[u8]) -> Result<(), String> {
        if self.closed {
            return Err("tun device closed".into());
        }
        self.outbound.push(packet.to_vec());
        Ok(())
    }

    fn name(&self) -> &str {
        &self.name
    }
}
