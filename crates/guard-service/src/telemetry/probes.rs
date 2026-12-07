//! Windows network/audio probes used only while a game session is active:
//! gateway/interface state, ICMP RTT, foreground PID, and audio owners.
//! Diagnostics only: no DNS changes and no adapter resets.

use crate::actuators::power;
use std::ffi::c_void;
use windows::core::Interface;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Media::Audio::{
    eConsole, eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
    GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::Networking::WinSock::SOCKADDR_IN;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

const AF_INET_FAMILY: u16 = 2;
const IF_TYPE_TUNNEL: u32 = 131;
const ERROR_BUFFER_OVERFLOW: u32 = 111;
const TUNNEL_NAMES: &[&str] = &[
    "vpn",
    "tunnel",
    "wireguard",
    "tailscale",
    "zerotier",
    "wintun",
    "tap-windows",
    "openvpn",
    "warp",
];

/// Network state sampled once per second (diagnostics only).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkEnvironment {
    /// Gateway address in the same byte order `IcmpSendEcho` expects.
    pub gateway_ipv4: Option<[u8; 4]>,
    /// Adapter GUID string, e.g. `{...}`, used for `TcpAckFrequency`.
    pub active_interface: Option<String>,
    pub tunnel_detected: bool,
    pub dns_present: bool,
    /// Changes when the default gateway/interface/DNS state changes.
    pub signature: u64,
}

pub fn on_ac_power() -> bool {
    power::on_ac_power()
}

/// Enumerates IPv4 adapters and selects the first up, non-tunnel adapter with
/// a default gateway. A tunnel adapter anywhere in the list stands Guard down.
pub fn network_environment() -> NetworkEnvironment {
    let mut size = 16 * 1024u32;
    let mut buffer = aligned_buffer(size as usize);
    let mut result = 0u32;
    for _ in 0..2 {
        result = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_INET_FAMILY),
                GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST,
                None,
                Some(buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                &mut size,
            )
        };
        if result != ERROR_BUFFER_OVERFLOW {
            break;
        }
        buffer = aligned_buffer(size as usize);
    }
    if result != 0 {
        return NetworkEnvironment::default();
    }

    let mut env = NetworkEnvironment::default();
    let mut current = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    while !current.is_null() {
        let adapter = unsafe { &*current };
        let friendly = pwstr_to_string(adapter.FriendlyName);
        let name = pstr_to_string(adapter.AdapterName);
        let lower = friendly.to_ascii_lowercase();
        if adapter.IfType == IF_TYPE_TUNNEL
            || TUNNEL_NAMES.iter().any(|needle| lower.contains(needle))
        {
            env.tunnel_detected = true;
        }
        let up = adapter.OperStatus.0 == 1;
        if up && !adapter.FirstDnsServerAddress.is_null() {
            env.dns_present = true;
        }
        if up && env.gateway_ipv4.is_none() && !adapter.FirstGatewayAddress.is_null() {
            let gateway = unsafe { &*adapter.FirstGatewayAddress };
            if let Some(ipv4) = sockaddr_ipv4(gateway.Address.lpSockaddr) {
                env.gateway_ipv4 = Some(ipv4);
                env.active_interface = Some(name.clone());
            }
        }
        env.signature = hash_str(env.signature, &friendly);
        env.signature = hash_str(env.signature, &name);
        current = adapter.Next;
    }
    if let Some(gateway) = env.gateway_ipv4 {
        env.signature = hash_str(env.signature, &format!("{gateway:?}"));
    }
    env.signature = hash_str(env.signature, if env.dns_present { "dns" } else { "nodns" });
    env
}

/// Allocates a zeroed buffer aligned for `IP_ADAPTER_ADDRESSES_LH`.
fn aligned_buffer(bytes: usize) -> Vec<u64> {
    let words = bytes.div_ceil(std::mem::size_of::<u64>());
    vec![0u64; words.max(1)]
}

fn sockaddr_ipv4(addr: *const windows::Win32::Networking::WinSock::SOCKADDR) -> Option<[u8; 4]> {
    if addr.is_null() || unsafe { (*addr).sa_family.0 } != AF_INET_FAMILY {
        return None;
    }
    let sockaddr_in = unsafe { &*(addr as *const SOCKADDR_IN) };
    // S_addr is stored in network byte order; on little-endian Windows the
    // in-memory bytes are exactly the dotted IPv4 octets.
    Some(unsafe { sockaddr_in.sin_addr.S_un.S_addr }.to_le_bytes())
}

fn pstr_to_string(value: windows::core::PSTR) -> String {
    if value.is_null() {
        return String::new();
    }
    unsafe { std::ffi::CStr::from_ptr(value.0 as *const i8) }
        .to_string_lossy()
        .into_owned()
}

fn pwstr_to_string(value: windows::core::PWSTR) -> String {
    if value.is_null() {
        return String::new();
    }
    unsafe { value.to_string() }.unwrap_or_default()
}

fn hash_str(mut hash: u64, value: &str) -> u64 {
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// One ICMP echo with a 1 s timeout. Missing replies stay `None`.
pub fn icmp_ping_ms(ipv4: [u8; 4]) -> Option<f64> {
    use windows::Win32::NetworkManagement::IpHelper::{
        IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY,
    };
    let handle = unsafe { IcmpCreateFile() }.ok()?;
    struct IcmpGuard(HANDLE);
    impl Drop for IcmpGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = IcmpCloseHandle(self.0);
            }
        }
    }
    let _guard = IcmpGuard(handle);

    let send_data = [0x61u8; 32];
    let reply_size = std::mem::size_of::<ICMP_ECHO_REPLY>() + send_data.len() + 16;
    let mut reply_buf = vec![0u8; reply_size];
    let dest_addr = u32::from_le_bytes(ipv4);

    let count = unsafe {
        IcmpSendEcho(
            handle,
            dest_addr,
            send_data.as_ptr() as *const c_void,
            send_data.len() as u16,
            None,
            reply_buf.as_mut_ptr() as *mut c_void,
            reply_size as u32,
            1000,
        )
    };
    if count == 0 {
        return None;
    }
    let reply = unsafe { &*(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY) };
    (reply.Status == 0).then(|| f64::from(reply.RoundTripTime))
}

/// PID that owns the foreground window, if any.
pub fn foreground_pid() -> Option<u32> {
    let window = unsafe { GetForegroundWindow() };
    if window.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

/// PIDs with an active render audio session (system sounds PID 0 is ignored).
pub fn audio_pids() -> Vec<u32> {
    struct ComGuard;
    impl Drop for ComGuard {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return Vec::new();
        }
    }
    let _com = ComGuard;
    let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
        (unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) })
    else {
        return Vec::new();
    };
    let Ok(device) = (unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }) else {
        return Vec::new();
    };
    let Ok(manager): Result<IAudioSessionManager2, _> =
        (unsafe { device.Activate(CLSCTX_ALL, None) })
    else {
        return Vec::new();
    };
    let Ok(sessions) = (unsafe { manager.GetSessionEnumerator() }) else {
        return Vec::new();
    };
    let Ok(count) = (unsafe { sessions.GetCount() }) else {
        return Vec::new();
    };
    let mut pids = Vec::new();
    for index in 0..count {
        let Ok(control) = (unsafe { sessions.GetSession(index) }) else {
            continue;
        };
        let Ok(control) = control.cast::<IAudioSessionControl2>() else {
            continue;
        };
        let active =
            unsafe { control.GetState() }.is_ok_and(|state| state == AudioSessionStateActive);
        if active {
            if let Ok(pid) = unsafe { control.GetProcessId() } {
                if pid != 0 {
                    pids.push(pid);
                }
            }
        }
    }
    pids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tunnel_and_dns_hash_is_stable_and_order_sensitive() {
        let base = hash_str(0, "Ethernet");
        assert_eq!(base, hash_str(0, "Ethernet"));
        assert_ne!(base, hash_str(base, "dns"));
    }

    #[test]
    fn null_sockaddr_is_rejected_without_dereferencing() {
        assert_eq!(sockaddr_ipv4(std::ptr::null()), None);
    }
}
