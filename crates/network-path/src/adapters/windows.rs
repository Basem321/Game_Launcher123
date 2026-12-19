//! Windows IP Helper read-only adapter enumeration (`GetAdaptersAddresses`).

use super::{
    is_tunnel_like, sanitize_text, AdapterAddress, AdapterInfo, MAX_ADAPTERS,
    MAX_ADDRESSES_PER_ADAPTER, MAX_GATEWAYS_PER_ADAPTER,
};
use crate::error::{EngineError, Result};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS};
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
    GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
};

const MAX_BUFFER_BYTES: usize = 4 * 1024 * 1024;
const MAX_TEXT_CHARS: usize = 120;

pub(super) fn enumerate() -> Result<Vec<AdapterInfo>> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 16 * 1024;
    for _ in 0..4 {
        let requested = size as usize;
        if requested == 0 || requested > MAX_BUFFER_BYTES {
            return Err(EngineError::new(
                "AdapterEnumerationFailed",
                "adapter table size exceeds the bounded limit",
            ));
        }
        let words = requested.div_ceil(8);
        let mut buffer = vec![0u64; words];
        let mut used = (words * 8) as u32;
        let code = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                flags,
                None,
                Some(buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                &mut used,
            )
        };
        if code == ERROR_SUCCESS.0 {
            return Ok(unsafe { convert(buffer.as_ptr(), used as usize) });
        }
        if code == ERROR_BUFFER_OVERFLOW.0 {
            size = used.max(1024);
            continue;
        }
        return Err(EngineError::new(
            "AdapterEnumerationFailed",
            format!("GetAdaptersAddresses failed with error {code}"),
        ));
    }
    Err(EngineError::new(
        "AdapterEnumerationFailed",
        "GetAdaptersAddresses did not converge within the bounded retry count",
    ))
}

unsafe fn convert(buffer: *const u64, _used: usize) -> Vec<AdapterInfo> {
    let mut adapters = Vec::new();
    let mut node = buffer.cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !node.is_null() && adapters.len() < MAX_ADAPTERS {
        let current = &*node;
        let name = sanitize_text(
            &read_wide(current.FriendlyName.0, MAX_TEXT_CHARS),
            MAX_TEXT_CHARS,
        );
        let description = sanitize_text(
            &read_wide(current.Description.0, MAX_TEXT_CHARS),
            MAX_TEXT_CHARS,
        );
        let if_type = current.IfType;
        let oper_status = current.OperStatus.0 as u32;
        let mut addresses = Vec::new();
        let mut unicast = current.FirstUnicastAddress;
        while !unicast.is_null() && addresses.len() < MAX_ADDRESSES_PER_ADAPTER {
            let entry = &*unicast;
            if let Some(ip) = sockaddr_ip(entry.Address.lpSockaddr) {
                addresses.push(AdapterAddress {
                    ip,
                    prefix_len: entry.OnLinkPrefixLength,
                });
            }
            unicast = entry.Next;
        }
        let mut gateways = Vec::new();
        let mut gateway = current.FirstGatewayAddress;
        while !gateway.is_null() && gateways.len() < MAX_GATEWAYS_PER_ADAPTER {
            let entry = &*gateway;
            if let Some(ip) = sockaddr_ip(entry.Address.lpSockaddr) {
                if !gateways.contains(&ip) {
                    gateways.push(ip);
                }
            }
            gateway = entry.Next;
        }
        let tunnel_like = is_tunnel_like(if_type, &name, &description);
        adapters.push(AdapterInfo {
            index: current.Anonymous1.Anonymous.IfIndex,
            ipv6_index: current.Ipv6IfIndex,
            name,
            description,
            if_type,
            oper_status,
            oper_up: current.OperStatus == IfOperStatusUp,
            mtu: current.Mtu,
            tunnel_like,
            ipv4_metric: current.Ipv4Metric,
            ipv6_metric: current.Ipv6Metric,
            addresses,
            gateways,
        });
        node = current.Next;
    }
    adapters
}

unsafe fn read_wide(ptr: *mut u16, limit: usize) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut units = Vec::with_capacity(limit.min(256));
    for offset in 0..limit.min(256) {
        let unit = *ptr.add(offset);
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    String::from_utf16_lossy(&units)
}

unsafe fn sockaddr_ip(ptr: *mut SOCKADDR) -> Option<IpAddr> {
    if ptr.is_null() {
        return None;
    }
    let family = (*ptr).sa_family;
    if family == AF_INET {
        let address = &*(ptr as *const SOCKADDR_IN);
        let octets = address.sin_addr.S_un.S_addr.to_ne_bytes();
        return Some(IpAddr::V4(Ipv4Addr::from(octets)));
    }
    if family == AF_INET6 {
        let address = &*(ptr as *const SOCKADDR_IN6);
        return Some(IpAddr::V6(Ipv6Addr::from(address.sin6_addr.u.Byte)));
    }
    None
}
