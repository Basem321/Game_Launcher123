//! Explicitly authorized host-route preview and ownership boundary.

mod service;
#[cfg(windows)]
mod windows;

pub use service::{RouteApplyReport, RouteRestoreFailure, RouteRestoreReport, RouteService};
#[cfg(windows)]
pub use windows::WindowsRouteBackend;

use crate::error::{EngineError, Result};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr};

pub const OWNER_MARKER: &str = "RadialLauncher.NetworkPath";
pub const JOURNAL_SCHEMA_VERSION: u32 = 1;
pub const PREVIEW_TTL_MS: u64 = 120_000;
pub const MAX_JOURNAL_RECORDS: usize = 64;
pub const MAX_ROUTES_SCANNED: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteSpec {
    pub destination: IpAddr,
    pub prefix_len: u8,
    pub interface_index: u32,
    pub next_hop: Option<IpAddr>,
    pub metric: u32,
}

impl RouteSpec {
    /// Validate a single host route (`/32` or `/128`) only.
    pub fn validate_host_route(&self) -> Result<()> {
        let expected_prefix = if self.destination.is_ipv4() { 32 } else { 128 };
        if self.prefix_len != expected_prefix {
            return Err(EngineError::invalid(
                "only individual host routes (/32 or /128) are supported",
            ));
        }
        if self.interface_index == 0 || self.metric > 65_535 {
            return Err(EngineError::invalid(
                "route interface index or metric is outside accepted bounds",
            ));
        }
        if !usable_unicast(self.destination) {
            return Err(EngineError::invalid(
                "route destination must be a specified unicast, non-loopback host address",
            ));
        }
        if let Some(next_hop) = self.next_hop {
            if next_hop.is_ipv4() != self.destination.is_ipv4()
                || !usable_gateway(next_hop)
                || next_hop == self.destination
            {
                return Err(EngineError::invalid(
                    "route next hop must be a matching-family specified unicast gateway",
                ));
            }
        }
        Ok(())
    }

    pub fn same_fields(&self, entry: &RouteEntry) -> bool {
        self.destination == entry.destination
            && self.prefix_len == entry.prefix_len
            && self.interface_index == entry.interface_index
            && self.next_hop == entry.next_hop
            && self.metric == entry.metric
    }

    pub fn same_prefix(&self, entry: &RouteEntry) -> bool {
        self.destination == entry.destination && self.prefix_len == entry.prefix_len
    }
}

fn usable_unicast(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => usable_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => usable_v4(v4),
            None => !v6.is_unspecified() && !v6.is_loopback() && !v6.is_multicast(),
        },
    }
}

fn usable_v4(v4: Ipv4Addr) -> bool {
    !v4.is_unspecified() && !v4.is_loopback() && !v4.is_multicast() && !v4.is_broadcast()
}

fn usable_gateway(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => usable_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => usable_v4(v4),
            None => !v6.is_unspecified() && !v6.is_loopback() && !v6.is_multicast(),
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteEntry {
    pub destination: IpAddr,
    pub prefix_len: u8,
    pub interface_index: u32,
    pub next_hop: Option<IpAddr>,
    pub metric: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutePreview {
    pub spec: RouteSpec,
    pub conflicts: Vec<RouteEntry>,
    pub can_apply: bool,
    pub blocking_reason: Option<String>,
    pub requires_elevation: bool,
    pub confirmation_token: String,
    pub expires_ms: u64,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteRecordState {
    Pending,
    Applied,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteRecord {
    #[serde(default)]
    pub marker: String,
    pub state: RouteRecordState,
    pub spec: RouteSpec,
    pub created_ms: u64,
    pub applied_ms: Option<u64>,
}

impl RouteRecord {
    pub fn owned(&self) -> bool {
        self.marker == OWNER_MARKER
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteJournal {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub records: Vec<RouteRecord>,
}

fn default_schema() -> u32 {
    JOURNAL_SCHEMA_VERSION
}

impl Default for RouteJournal {
    fn default() -> Self {
        Self {
            schema_version: JOURNAL_SCHEMA_VERSION,
            records: Vec::new(),
        }
    }
}

impl RouteJournal {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != JOURNAL_SCHEMA_VERSION || self.records.len() > MAX_JOURNAL_RECORDS
        {
            return Err(EngineError::new(
                "InvalidRouteJournal",
                "route journal schema or record count is invalid",
            ));
        }
        for record in &self.records {
            if record.owned() {
                record.spec.validate_host_route()?;
            }
        }
        Ok(())
    }

    pub fn active_owned(&self) -> impl Iterator<Item = &RouteRecord> {
        self.records
            .iter()
            .filter(|record| record.owned() && record.marker == OWNER_MARKER)
    }
}

pub trait RouteBackend: Send {
    fn list_routes(&self) -> Result<Vec<RouteEntry>>;
    fn create_host_route(&self, spec: &RouteSpec) -> Result<()>;
    fn delete_host_route(&self, spec: &RouteSpec) -> Result<()>;
    fn is_elevated(&self) -> bool;
}

pub trait JournalStore: Send {
    fn load_journal(&self) -> Result<RouteJournal>;
    fn save_journal(&self, journal: &RouteJournal) -> Result<()>;
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
