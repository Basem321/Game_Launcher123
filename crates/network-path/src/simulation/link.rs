//! Deterministic bounded virtual links: loss, latency, jitter, duplication, reorder.

use crate::error::{EngineError, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub const MAX_SIM_QUEUE: usize = 256;
pub const MAX_SIM_LATENCY_MS: u32 = 1_000;
pub const MAX_SIM_PATHS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkProfile {
    pub latency_ms: u32,
    pub jitter_ms: u32,
    pub loss_per_mille: u16,
    pub duplicate_per_mille: u16,
}

impl Default for LinkProfile {
    fn default() -> Self {
        Self {
            latency_ms: 20,
            jitter_ms: 0,
            loss_per_mille: 0,
            duplicate_per_mille: 0,
        }
    }
}

impl LinkProfile {
    pub fn validate(&self) -> Result<()> {
        if self.latency_ms > MAX_SIM_LATENCY_MS
            || self.jitter_ms > MAX_SIM_LATENCY_MS
            || self.jitter_ms > self.latency_ms
            || self.loss_per_mille > 1000
            || self.duplicate_per_mille > 1000
        {
            return Err(EngineError::invalid(
                "link profile latency, jitter, loss, or duplication is outside bounds",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimDirection {
    Uplink,
    Downlink,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimDatagram {
    pub path_id: u16,
    pub payload: Vec<u8>,
    pub deliver_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkStats {
    pub dropped: u64,
    pub duplicated: u64,
    pub queue_dropped: u64,
    pub delivered: u64,
    pub scheduled: u64,
}

#[derive(Debug, Clone)]
pub struct DeterministicNetwork {
    rng: u64,
    profiles: HashMap<u16, LinkProfile>,
    uplink: BTreeMap<(u64, u64), SimDatagram>,
    downlink: BTreeMap<(u64, u64), SimDatagram>,
    order: u64,
    stats: NetworkStats,
}

impl DeterministicNetwork {
    pub fn new(seed: u64, profiles: &[(u16, LinkProfile)]) -> Result<Self> {
        if profiles.is_empty() || profiles.len() > MAX_SIM_PATHS {
            return Err(EngineError::invalid(
                "simulator requires 1-4 configured links",
            ));
        }
        let mut map = HashMap::with_capacity(profiles.len());
        for (path_id, profile) in profiles {
            if *path_id == 0 || map.insert(*path_id, *profile).is_some() {
                return Err(EngineError::invalid(
                    "simulator path IDs must be nonzero and unique",
                ));
            }
            profile.validate()?;
        }
        Ok(Self {
            rng: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
            profiles: map,
            uplink: BTreeMap::new(),
            downlink: BTreeMap::new(),
            order: 0,
            stats: NetworkStats::default(),
        })
    }

    pub fn send(
        &mut self,
        direction: SimDirection,
        path_id: u16,
        payload: Vec<u8>,
        now_ms: u64,
    ) -> Result<usize> {
        let profile = *self
            .profiles
            .get(&path_id)
            .ok_or_else(|| EngineError::new("UnknownPath", "simulator path is not configured"))?;
        if payload.len() > crate::protocol::MAX_WIRE_LEN {
            return Err(EngineError::new(
                "InvalidLength",
                "simulated datagram exceeds wire bound",
            ));
        }
        let loss_roll = self.next_rand() % 1000;
        if loss_roll < u64::from(profile.loss_per_mille) {
            self.stats.dropped = self.stats.dropped.saturating_add(1);
            return Ok(0);
        }
        let copies = if self.next_rand() % 1000 < u64::from(profile.duplicate_per_mille) {
            2
        } else {
            1
        };
        let mut scheduled = 0;
        for copy in 0..copies {
            let jitter = if profile.jitter_ms == 0 {
                0
            } else {
                (self.next_rand() % u64::from(profile.jitter_ms + 1)) as u32
            };
            let delay = u64::from(profile.latency_ms.saturating_add(jitter));
            if self.queue_len(direction) >= MAX_SIM_QUEUE {
                self.stats.queue_dropped = self.stats.queue_dropped.saturating_add(1);
                break;
            }
            self.order = self.order.saturating_add(1);
            let datagram = SimDatagram {
                path_id,
                payload: payload.clone(),
                deliver_ms: now_ms.saturating_add(delay),
            };
            let key = (datagram.deliver_ms, self.order);
            match direction {
                SimDirection::Uplink => self.uplink.insert(key, datagram),
                SimDirection::Downlink => self.downlink.insert(key, datagram),
            };
            scheduled += 1;
            if copy == 0 {
                self.stats.scheduled = self.stats.scheduled.saturating_add(1);
            } else {
                self.stats.duplicated = self.stats.duplicated.saturating_add(1);
            }
        }
        Ok(scheduled)
    }

    pub fn inject(&mut self, direction: SimDirection, datagram: SimDatagram) -> Result<()> {
        if self.queue_len(direction) >= MAX_SIM_QUEUE {
            self.stats.queue_dropped = self.stats.queue_dropped.saturating_add(1);
            return Err(EngineError::new(
                "SimulatorQueueFull",
                "simulator queue is full",
            ));
        }
        self.order = self.order.saturating_add(1);
        let key = (datagram.deliver_ms, self.order);
        match direction {
            SimDirection::Uplink => self.uplink.insert(key, datagram),
            SimDirection::Downlink => self.downlink.insert(key, datagram),
        };
        Ok(())
    }

    pub fn drain_ready(&mut self, direction: SimDirection, now_ms: u64) -> Vec<SimDatagram> {
        let cutoff = (now_ms.saturating_add(1), 0);
        match direction {
            SimDirection::Uplink => {
                let rest = self.uplink.split_off(&cutoff);
                let ready = std::mem::replace(&mut self.uplink, rest);
                self.stats.delivered = self.stats.delivered.saturating_add(ready.len() as u64);
                ready.into_values().collect()
            }
            SimDirection::Downlink => {
                let rest = self.downlink.split_off(&cutoff);
                let ready = std::mem::replace(&mut self.downlink, rest);
                self.stats.delivered = self.stats.delivered.saturating_add(ready.len() as u64);
                ready.into_values().collect()
            }
        }
    }

    pub fn pending(&self, direction: SimDirection) -> usize {
        match direction {
            SimDirection::Uplink => self.uplink.len(),
            SimDirection::Downlink => self.downlink.len(),
        }
    }

    pub fn stats(&self) -> &NetworkStats {
        &self.stats
    }

    #[cfg(test)]
    pub(super) fn set_profile(&mut self, path_id: u16, profile: LinkProfile) -> Result<()> {
        if !self.profiles.contains_key(&path_id) {
            return Err(EngineError::new(
                "UnknownPath",
                "simulator path is not configured",
            ));
        }
        profile.validate()?;
        self.profiles.insert(path_id, profile);
        Ok(())
    }

    fn queue_len(&self, direction: SimDirection) -> usize {
        self.pending(direction)
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}
