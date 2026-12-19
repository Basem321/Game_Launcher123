//! Windows IP Helper route backend: read-only table plus owned host-route mutation.

use super::{RouteBackend, RouteEntry, RouteSpec, MAX_ROUTES_SCANNED};
use crate::error::{EngineError, Result};
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_OBJECT_ALREADY_EXISTS,
    ERROR_SUCCESS, HANDLE, WIN32_ERROR,
};
use windows::Win32::NetworkManagement::IpHelper::{
    ConvertInterfaceIndexToLuid, CreateIpForwardEntry2, DeleteIpForwardEntry2, FreeMibTable,
    GetIpForwardTable2, MIB_IPFORWARD_ROW2, MIB_IPFORWARD_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::NET_LUID_LH;
use windows::Win32::Networking::WinSock::{
    NlroManual, AF_INET, AF_INET6, AF_UNSPEC, IN6_ADDR, IN6_ADDR_0, IN_ADDR, IN_ADDR_0,
    MIB_IPPROTO_NETMGMT, SOCKADDR_IN, SOCKADDR_IN6, SOCKADDR_IN6_0, SOCKADDR_INET,
};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsRouteBackend;

impl RouteBackend for WindowsRouteBackend {
    fn list_routes(&self) -> Result<Vec<RouteEntry>> {
        list_routes()
    }

    fn create_host_route(&self, spec: &RouteSpec) -> Result<()> {
        create_host_route(spec)
    }

    fn delete_host_route(&self, spec: &RouteSpec) -> Result<()> {
        delete_host_route(spec)
    }

    fn is_elevated(&self) -> bool {
        is_elevated()
    }
}

pub fn list_routes() -> Result<Vec<RouteEntry>> {
    let mut routes = Vec::new();
    for family in [AF_INET, AF_INET6] {
        let mut table: *mut MIB_IPFORWARD_TABLE2 = std::ptr::null_mut();
        let code = unsafe { GetIpForwardTable2(family, &mut table) };
        if code != ERROR_SUCCESS {
            return Err(route_error("enumerate routes", code));
        }
        if table.is_null() {
            continue;
        }
        collect_routes(table, &mut routes);
        unsafe { FreeMibTable(table.cast::<c_void>()) };
        if routes.len() >= MAX_ROUTES_SCANNED {
            routes.truncate(MAX_ROUTES_SCANNED);
            break;
        }
    }
    Ok(routes)
}

fn collect_routes(table: *const MIB_IPFORWARD_TABLE2, routes: &mut Vec<RouteEntry>) {
    let count = unsafe { (*table).NumEntries as usize }.min(MAX_ROUTES_SCANNED);
    let first = unsafe { std::ptr::addr_of!((*table).Table) as *const MIB_IPFORWARD_ROW2 };
    for index in 0..count {
        if routes.len() >= MAX_ROUTES_SCANNED {
            break;
        }
        let row = unsafe { &*first.add(index) };
        if let Some(entry) = route_entry(row) {
            routes.push(entry);
        }
    }
}

fn route_entry(row: &MIB_IPFORWARD_ROW2) -> Option<RouteEntry> {
    let destination = sockaddr_ip(&row.DestinationPrefix.Prefix)?;
    let prefix_len = row.DestinationPrefix.PrefixLength;
    let max = if destination.is_ipv4() { 32 } else { 128 };
    if prefix_len > max {
        return None;
    }
    let next_hop = match sockaddr_ip(&row.NextHop) {
        Some(ip) if !ip.is_unspecified() => Some(ip),
        _ => None,
    };
    Some(RouteEntry {
        destination,
        prefix_len,
        interface_index: row.InterfaceIndex,
        next_hop,
        metric: row.Metric,
    })
}

fn create_host_route(spec: &RouteSpec) -> Result<()> {
    let row = row_for_spec(spec)?;
    let code = unsafe { CreateIpForwardEntry2(&row) };
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(route_error("create host route", code))
    }
}

fn delete_host_route(spec: &RouteSpec) -> Result<()> {
    let row = find_owned_row(spec)?.ok_or_else(|| {
        EngineError::new(
            "RouteNotFound",
            "no matching owned host route exists in the current routing table",
        )
    })?;
    let code = unsafe { DeleteIpForwardEntry2(&row) };
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(route_error("delete owned host route", code))
    }
}

fn find_owned_row(spec: &RouteSpec) -> Result<Option<MIB_IPFORWARD_ROW2>> {
    for family in [AF_INET, AF_INET6] {
        let mut table: *mut MIB_IPFORWARD_TABLE2 = std::ptr::null_mut();
        let code = unsafe { GetIpForwardTable2(family, &mut table) };
        if code != ERROR_SUCCESS {
            return Err(route_error("enumerate routes for restore", code));
        }
        if table.is_null() {
            continue;
        }
        let found = scan_owned(table, spec);
        unsafe { FreeMibTable(table.cast::<c_void>()) };
        if let Some(row) = found {
            return Ok(Some(row));
        }
    }
    Ok(None)
}

fn scan_owned(table: *const MIB_IPFORWARD_TABLE2, spec: &RouteSpec) -> Option<MIB_IPFORWARD_ROW2> {
    let count = unsafe { (*table).NumEntries as usize }.min(MAX_ROUTES_SCANNED);
    let first = unsafe { std::ptr::addr_of!((*table).Table) as *const MIB_IPFORWARD_ROW2 };
    for index in 0..count {
        let row = unsafe { &*first.add(index) };
        let matches = route_entry(row).is_some_and(|entry| spec.same_fields(&entry));
        if matches {
            let owned = row.Protocol == MIB_IPPROTO_NETMGMT && row.Origin == NlroManual;
            return owned.then_some(*row);
        }
    }
    None
}

fn row_for_spec(spec: &RouteSpec) -> Result<MIB_IPFORWARD_ROW2> {
    spec.validate_host_route()?;
    let mut luid = NET_LUID_LH::default();
    let code = unsafe { ConvertInterfaceIndexToLuid(spec.interface_index, &mut luid) };
    if code != ERROR_SUCCESS {
        return Err(EngineError::new(
            "InvalidInterface",
            format!(
                "interface index {} is not a valid interface",
                spec.interface_index
            ),
        ));
    }
    let next_hop = match spec.next_hop {
        Some(ip) => sockaddr_from_ip(ip),
        None => sockaddr_from_ip(match spec.destination {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        }),
    };
    Ok(MIB_IPFORWARD_ROW2 {
        InterfaceLuid: luid,
        InterfaceIndex: spec.interface_index,
        DestinationPrefix: windows::Win32::NetworkManagement::IpHelper::IP_ADDRESS_PREFIX {
            Prefix: sockaddr_from_ip(spec.destination),
            PrefixLength: spec.prefix_len,
        },
        NextHop: next_hop,
        SitePrefixLength: 0,
        ValidLifetime: u32::MAX,
        PreferredLifetime: u32::MAX,
        Metric: spec.metric,
        Protocol: MIB_IPPROTO_NETMGMT,
        Loopback: false,
        AutoconfigureAddress: false,
        Publish: false,
        Immortal: false,
        Age: 0,
        Origin: NlroManual,
    })
}

fn sockaddr_from_ip(ip: IpAddr) -> SOCKADDR_INET {
    match ip {
        IpAddr::V4(v4) => SOCKADDR_INET {
            Ipv4: SOCKADDR_IN {
                sin_family: AF_INET,
                sin_port: 0,
                sin_addr: IN_ADDR {
                    S_un: IN_ADDR_0 {
                        S_addr: u32::from_ne_bytes(v4.octets()),
                    },
                },
                sin_zero: [0; 8],
            },
        },
        IpAddr::V6(v6) => SOCKADDR_INET {
            Ipv6: SOCKADDR_IN6 {
                sin6_family: AF_INET6,
                sin6_port: 0,
                sin6_flowinfo: 0,
                sin6_addr: IN6_ADDR {
                    u: IN6_ADDR_0 { Byte: v6.octets() },
                },
                Anonymous: SOCKADDR_IN6_0 { sin6_scope_id: 0 },
            },
        },
    }
}

fn sockaddr_ip(address: &SOCKADDR_INET) -> Option<IpAddr> {
    let family = unsafe { address.si_family };
    if family == AF_INET {
        let raw = unsafe { address.Ipv4.sin_addr.S_un.S_addr };
        return Some(IpAddr::V4(Ipv4Addr::from(raw.to_ne_bytes())));
    }
    if family == AF_INET6 {
        let bytes = unsafe { address.Ipv6.sin6_addr.u.Byte };
        return Some(IpAddr::V6(Ipv6Addr::from(bytes)));
    }
    let _ = AF_UNSPEC;
    None
}

pub fn is_elevated() -> bool {
    let mut token = HANDLE::default();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let mut elevation: TOKEN_ELEVATION = unsafe { std::mem::zeroed() };
    let mut returned = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast::<c_void>()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    }
    .is_ok();
    let _ = unsafe { CloseHandle(token) };
    ok && elevation.TokenIsElevated != 0
}

fn route_error(context: &str, code: WIN32_ERROR) -> EngineError {
    let kind = if code == ERROR_ACCESS_DENIED {
        "ElevationRequired"
    } else if code == ERROR_OBJECT_ALREADY_EXISTS {
        "RouteConflict"
    } else if code == ERROR_FILE_NOT_FOUND {
        "RouteNotFound"
    } else {
        "RouteOperationFailed"
    };
    EngineError::new(
        kind,
        format!("{context} failed with Windows error {}", code.0),
    )
}
