//! Real Wintun device behind `cfg(windows)`. The bundled `wintun.dll` must
//! pass Authenticode verification (WireGuard LLC) before it is loaded.

use crate::tun::TunDevice;
use crate::wintun_verify::{verify_authenticode, wide};
use std::ffi::c_void;
use std::net::Ipv4Addr;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{FreeLibrary, HANDLE, HMODULE};
use windows::Win32::NetworkManagement::IpHelper::{
    CreateUnicastIpAddressEntry, InitializeUnicastIpAddressEntry, MIB_UNICASTIPADDRESS_ROW,
};
use windows::Win32::NetworkManagement::Ndis::NET_LUID_LH;
use windows::Win32::Networking::WinSock::{
    AF_INET, IN_ADDR, IN_ADDR_0, SOCKADDR_IN, SOCKADDR_INET,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

const ERROR_NO_MORE_ITEMS: u32 = 259;
const ERROR_BUFFER_OVERFLOW: u32 = 111;
const WINTUN_RING_CAPACITY: u32 = 0x40_0000;
const ADAPTER_NAME: &str = "RadialLowerPing";
const ADAPTER_TYPE: &str = "RadialLauncher";

type WintunCreateAdapterFn = unsafe extern "system" fn(PCWSTR, PCWSTR, *const c_void) -> HANDLE;
type WintunCloseAdapterFn = unsafe extern "system" fn(HANDLE);
type WintunGetAdapterLuidFn = unsafe extern "system" fn(HANDLE, *mut NET_LUID_LH);
type WintunStartSessionFn = unsafe extern "system" fn(HANDLE, u32) -> HANDLE;
type WintunEndSessionFn = unsafe extern "system" fn(HANDLE);
type WintunGetReadWaitEventFn = unsafe extern "system" fn(HANDLE) -> HANDLE;
type WintunReceivePacketFn = unsafe extern "system" fn(HANDLE, *mut u32) -> *mut u8;
type WintunReleaseReceivePacketFn = unsafe extern "system" fn(HANDLE, *const u8);
type WintunAllocateSendPacketFn = unsafe extern "system" fn(HANDLE, u32) -> *mut u8;
type WintunSendPacketFn = unsafe extern "system" fn(HANDLE, *const u8);

pub struct WintunDevice {
    module: HMODULE,
    adapter: HANDLE,
    session: HANDLE,
    read_event: HANDLE,
    interface_index: u32,
    name: String,
    api: WintunApi,
}

#[derive(Clone, Copy)]
struct WintunApi {
    close_adapter: WintunCloseAdapterFn,
    end_session: WintunEndSessionFn,
    receive: WintunReceivePacketFn,
    release: WintunReleaseReceivePacketFn,
    allocate: WintunAllocateSendPacketFn,
    send: WintunSendPacketFn,
}

impl WintunDevice {
    /// Verifies, loads and opens the adapter with a private IPv4 address.
    pub fn open(dll_path: &Path, address: Ipv4Addr, prefix_len: u8) -> Result<Self, String> {
        verify_authenticode(dll_path)?;
        let module = load_library(dll_path)?;
        let api = load_api(module)?;
        let adapter = unsafe {
            let create: WintunCreateAdapterFn = symbol(module, "WintunCreateAdapter")?;
            create(
                PCWSTR(wide(ADAPTER_NAME).as_ptr()),
                PCWSTR(wide(ADAPTER_TYPE).as_ptr()),
                std::ptr::null(),
            )
        };
        if adapter.is_invalid() {
            unsafe {
                let _ = FreeLibrary(module);
            }
            return Err("WintunCreateAdapter failed (is the helper elevated?)".into());
        }
        let luid_fn: WintunGetAdapterLuidFn = match symbol(module, "WintunGetAdapterLuid") {
            Ok(f) => f,
            Err(e) => {
                unsafe { (api.close_adapter)(adapter) };
                return Err(e);
            }
        };
        let mut luid = NET_LUID_LH::default();
        unsafe { luid_fn(adapter, &mut luid) };
        let index = luid_to_index(luid)?;
        if let Err(error) = set_ipv4(index, luid, address, prefix_len) {
            unsafe { (api.close_adapter)(adapter) };
            return Err(error);
        }
        let start: WintunStartSessionFn = symbol(module, "WintunStartSession")?;
        let session = unsafe { start(adapter, WINTUN_RING_CAPACITY) };
        if session.is_invalid() {
            unsafe { (api.close_adapter)(adapter) };
            return Err("WintunStartSession failed".into());
        }
        let event_fn: WintunGetReadWaitEventFn = symbol(module, "WintunGetReadWaitEvent")?;
        let read_event = unsafe { event_fn(session) };
        Ok(Self {
            module,
            adapter,
            session,
            read_event,
            interface_index: index,
            name: ADAPTER_NAME.to_owned(),
            api,
        })
    }

    pub fn interface_index(&self) -> u32 {
        self.interface_index
    }

    pub fn read_event(&self) -> HANDLE {
        self.read_event
    }
}

// The adapter/session handles are owned by this struct and only used on the
// helper's pump thread; Wintun APIs are thread-safe for this usage.
unsafe impl Send for WintunDevice {}

impl TunDevice for WintunDevice {
    fn read_packet(&mut self) -> Result<Option<Vec<u8>>, String> {
        let mut size = 0u32;
        let packet = unsafe { (self.api.receive)(self.session, &mut size) };
        if !packet.is_null() {
            let bytes = unsafe { std::slice::from_raw_parts(packet, size as usize) }.to_vec();
            unsafe { (self.api.release)(self.session, packet) };
            return Ok(Some(bytes));
        }
        let error = unsafe { windows::Win32::Foundation::GetLastError().0 };
        if error == ERROR_NO_MORE_ITEMS || error == ERROR_BUFFER_OVERFLOW {
            Ok(None)
        } else {
            Err(format!("WintunReceivePacket failed ({error})"))
        }
    }

    fn write_packet(&mut self, packet: &[u8]) -> Result<(), String> {
        let size = u32::try_from(packet.len()).map_err(|_| "packet too large".to_owned())?;
        let buffer = unsafe { (self.api.allocate)(self.session, size) };
        if buffer.is_null() {
            return Err("WintunAllocateSendPacket failed".into());
        }
        unsafe {
            std::ptr::copy_nonoverlapping(packet.as_ptr(), buffer, packet.len());
            (self.api.send)(self.session, buffer);
        }
        Ok(())
    }

    fn name(&self) -> &str {
        &self.name
    }
}

impl Drop for WintunDevice {
    fn drop(&mut self) {
        unsafe {
            (self.api.end_session)(self.session);
            (self.api.close_adapter)(self.adapter);
            let _ = FreeLibrary(self.module);
        }
    }
}

fn load_library(path: &Path) -> Result<HMODULE, String> {
    let path_w = wide(&path.to_string_lossy());
    unsafe { LoadLibraryW(PCWSTR(path_w.as_ptr())) }
        .map_err(|error| format!("could not load wintun.dll: {error}"))
}

fn symbol<T: Copy>(module: HMODULE, name: &str) -> Result<T, String> {
    let name_w = wide(name);
    let address =
        unsafe { GetProcAddress(module, windows::core::PCSTR(name_w.as_ptr() as *const u8)) }
            .ok_or_else(|| format!("wintun.dll is missing {name}"))?;
    Ok(unsafe { std::mem::transmute_copy(&address) })
}

fn load_api(module: HMODULE) -> Result<WintunApi, String> {
    Ok(WintunApi {
        close_adapter: symbol(module, "WintunCloseAdapter")?,
        end_session: symbol(module, "WintunEndSession")?,
        receive: symbol(module, "WintunReceivePacket")?,
        release: symbol(module, "WintunReleaseReceivePacket")?,
        allocate: symbol(module, "WintunAllocateSendPacket")?,
        send: symbol(module, "WintunSendPacket")?,
    })
}

fn luid_to_index(luid: NET_LUID_LH) -> Result<u32, String> {
    let mut index = 0u32;
    let code = unsafe {
        windows::Win32::NetworkManagement::IpHelper::ConvertInterfaceLuidToIndex(&luid, &mut index)
    };
    if code.0 == 0 && index != 0 {
        Ok(index)
    } else {
        Err("could not resolve Wintun interface index".into())
    }
}

fn set_ipv4(
    index: u32,
    luid: NET_LUID_LH,
    address: Ipv4Addr,
    prefix_len: u8,
) -> Result<(), String> {
    let mut row = MIB_UNICASTIPADDRESS_ROW::default();
    unsafe { InitializeUnicastIpAddressEntry(&mut row) };
    row.InterfaceLuid = luid;
    row.InterfaceIndex = index;
    row.Address = SOCKADDR_INET {
        Ipv4: SOCKADDR_IN {
            sin_family: AF_INET,
            sin_port: 0,
            sin_addr: IN_ADDR {
                S_un: IN_ADDR_0 {
                    S_addr: u32::from_ne_bytes(address.octets()),
                },
            },
            sin_zero: [0; 8],
        },
    };
    row.OnLinkPrefixLength = prefix_len;
    let code = unsafe { CreateUnicastIpAddressEntry(&row) };
    if code.0 == 0 {
        Ok(())
    } else {
        Err(format!(
            "could not assign the Wintun adapter address ({})",
            code.0
        ))
    }
}
