//! Read-only Windows adapter discovery and change signatures.

#[cfg(windows)]
mod windows;

use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

pub const MAX_ADAPTERS: usize = 256;
pub const MAX_ADDRESSES_PER_ADAPTER: usize = 64;
pub const MAX_GATEWAYS_PER_ADAPTER: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterAddress {
    pub ip: IpAddr,
    pub prefix_len: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterInfo {
    pub index: u32,
    pub ipv6_index: u32,
    pub name: String,
    pub description: String,
    pub if_type: u32,
    pub oper_status: u32,
    pub oper_up: bool,
    pub mtu: u32,
    pub tunnel_like: bool,
    pub ipv4_metric: u32,
    pub ipv6_metric: u32,
    pub addresses: Vec<AdapterAddress>,
    pub gateways: Vec<IpAddr>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterSnapshot {
    pub adapters: Vec<AdapterInfo>,
    pub signature: String,
    pub read_only: bool,
}

impl AdapterSnapshot {
    pub fn from_adapters(mut adapters: Vec<AdapterInfo>) -> Self {
        adapters.truncate(MAX_ADAPTERS);
        let signature = change_signature(&adapters);
        Self {
            adapters,
            signature,
            read_only: true,
        }
    }
}

/// Enumerate adapters only; no mutation, reset, DNS, or route changes.
#[cfg(windows)]
pub fn enumerate_adapters() -> Result<AdapterSnapshot> {
    windows::enumerate().map(AdapterSnapshot::from_adapters)
}

#[cfg(not(windows))]
pub fn enumerate_adapters() -> Result<AdapterSnapshot> {
    Err(crate::error::EngineError::new(
        "UnsupportedPlatform",
        "adapter enumeration is only available on Windows",
    ))
}

/// Stable bounded signature used by refreshes to detect adapter changes.
pub fn change_signature(adapters: &[AdapterInfo]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let mut ordered: Vec<&AdapterInfo> = adapters.iter().collect();
    ordered.sort_by_key(|adapter| (adapter.index, adapter.name.clone()));
    for adapter in ordered {
        feed(&adapter.index.to_be_bytes());
        feed(&adapter.if_type.to_be_bytes());
        feed(&adapter.oper_status.to_be_bytes());
        feed(adapter.name.as_bytes());
        feed(&(adapter.addresses.len() as u32).to_be_bytes());
        for address in &adapter.addresses {
            feed(address.ip.to_string().as_bytes());
            feed(&[address.prefix_len]);
        }
        for gateway in &adapter.gateways {
            feed(gateway.to_string().as_bytes());
        }
    }
    format!("{hash:016x}")
}

pub fn is_tunnel_like(if_type: u32, name: &str, description: &str) -> bool {
    if if_type == 131 {
        return true;
    }
    let haystack = format!("{name} {description}").to_ascii_lowercase();
    [
        "vpn",
        "tunnel",
        "wireguard",
        "tailscale",
        "zerotier",
        "tap-windows",
        "openvpn",
        "warp",
        "mullvad",
        "protonvpn",
    ]
    .iter()
    .any(|needle| haystack.contains(needle))
}

pub fn sanitize_text(value: &str, max_chars: usize) -> String {
    value
        .chars()
        .filter(|ch| !ch.is_control())
        .take(max_chars)
        .collect()
}

/// Pure read-only spike warnings derived from an adapter snapshot.
/// No probes are sent and no adapter state is changed.
pub fn local_warnings(adapters: &[AdapterInfo]) -> Vec<String> {
    let mut warnings = Vec::new();
    let up: Vec<&AdapterInfo> = adapters.iter().filter(|a| a.oper_up).collect();
    if up.is_empty() {
        warnings.push("No operational network adapter was found.".to_owned());
    }
    if up.iter().any(|a| a.if_type == 71) {
        warnings.push(
            "Wi-Fi is active: wireless links often add jitter and ping spikes; wired Ethernet is recommended."
                .to_owned(),
        );
    }
    if up.iter().any(|a| a.tunnel_like) {
        warnings.push(
            "A VPN or tunnel adapter is active: tunnel overhead can add latency and jitter."
                .to_owned(),
        );
    }
    if up.len() > 1 {
        warnings.push(
            "Multiple adapters are active: background traffic on another adapter can still cause local spikes."
                .to_owned(),
        );
    }
    warnings.push(
        "Background downloads, updates, or streaming on this PC can cause local ping spikes; RadialGuard can reduce them while it is running."
            .to_owned(),
    );
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};

    fn adapter(index: u32, address: &str) -> AdapterInfo {
        AdapterInfo {
            index,
            ipv6_index: index + 10,
            name: "Ethernet".into(),
            description: "Test adapter".into(),
            if_type: 6,
            oper_status: 1,
            oper_up: true,
            mtu: 1500,
            tunnel_like: false,
            ipv4_metric: 25,
            ipv6_metric: 25,
            addresses: vec![AdapterAddress {
                ip: IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
                prefix_len: 8,
            }],
            gateways: vec![address.parse().unwrap()],
        }
    }

    #[test]
    fn signature_is_stable_and_detects_changes() {
        let first = vec![adapter(7, "192.0.2.1")];
        let second = vec![adapter(7, "192.0.2.2")];
        assert_eq!(change_signature(&first), change_signature(&first));
        assert_ne!(change_signature(&first), change_signature(&second));
        let snapshot = AdapterSnapshot::from_adapters(first);
        assert!(snapshot.read_only);
    }

    #[test]
    fn tunnel_and_text_detection_are_bounded_and_control_free() {
        assert!(is_tunnel_like(131, "x", "y"));
        assert!(is_tunnel_like(6, "WireGuard Tunnel", ""));
        assert!(!is_tunnel_like(6, "Ethernet", "Intel"));
        let dirty = format!("bad\u{0007}name{}", "x".repeat(400));
        let clean = sanitize_text(&dirty, 32);
        assert!(!clean.chars().any(char::is_control));
        assert!(clean.chars().count() <= 32);
    }

    #[test]
    fn local_warnings_flag_wifi_tunnel_and_background_traffic() {
        let mut wifi = adapter(1, "192.0.2.1");
        wifi.if_type = 71;
        let mut vpn = adapter(2, "192.0.2.2");
        vpn.tunnel_like = true;
        let warnings = local_warnings(&[wifi, vpn]);
        assert!(warnings.iter().any(|w| w.contains("Wi-Fi")));
        assert!(warnings.iter().any(|w| w.contains("VPN")));
        assert!(warnings.iter().any(|w| w.contains("Background")));
        assert!(warnings.iter().any(|w| w.contains("Multiple adapters")));
    }

    #[cfg(windows)]
    #[test]
    fn read_only_smoke_lists_windows_adapters() {
        let snapshot = enumerate_adapters().expect("adapter enumeration should succeed");
        assert!(snapshot.read_only);
        assert_eq!(
            snapshot.adapters.len(),
            snapshot.adapters.len().min(MAX_ADAPTERS)
        );
        assert_eq!(snapshot.signature.len(), 16);
    }
}
