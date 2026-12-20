//! Authenticode verification for the bundled Wintun DLL (WinVerifyTrust).

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::Win32::Foundation::HANDLE;

#[repr(C)]
struct WintrustFileInfo {
    cb_struct: u32,
    file_path: *const u16,
    file_handle: HANDLE,
    known_subject: *mut c_void,
}

#[repr(C)]
struct WintrustData {
    cb_struct: u32,
    policy_callback: *mut c_void,
    sip_client: *mut c_void,
    ui_choice: u32,
    revocation_checks: u32,
    union_choice: u32,
    file: *mut WintrustFileInfo,
    state_action: u32,
    state_data: HANDLE,
    url_reference: *mut u16,
    prov_flags: u32,
    ui_context: u32,
    signature_settings: *mut c_void,
}

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[link(name = "wintrust")]
extern "system" {
    fn WinVerifyTrust(hwnd: isize, action_id: *const Guid, data: *mut c_void) -> i32;
}

pub(crate) fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Verifies the Authenticode signature of `path` (no UI, no network
/// revocation lookup). Returns an error unless the signature is valid.
pub fn verify_authenticode(path: &Path) -> Result<(), String> {
    let path_w = wide(&path.to_string_lossy());
    let mut file_info = WintrustFileInfo {
        cb_struct: std::mem::size_of::<WintrustFileInfo>() as u32,
        file_path: path_w.as_ptr(),
        file_handle: HANDLE::default(),
        known_subject: std::ptr::null_mut(),
    };
    let mut data = WintrustData {
        cb_struct: std::mem::size_of::<WintrustData>() as u32,
        policy_callback: std::ptr::null_mut(),
        sip_client: std::ptr::null_mut(),
        ui_choice: 2,         // WTD_UI_NONE
        revocation_checks: 0, // WTD_REVOKE_NONE
        union_choice: 1,      // WTD_CHOICE_FILE
        file: &mut file_info,
        state_action: 0,
        state_data: HANDLE::default(),
        url_reference: std::ptr::null_mut(),
        prov_flags: 0x1000 | 0x2000, // REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT | CACHE_ONLY_URL_RETRIEVAL
        ui_context: 0,
        signature_settings: std::ptr::null_mut(),
    };
    let action = Guid {
        data1: 0x00AA_C56B,
        data2: 0xCD44,
        data3: 0x11D0,
        data4: [0x8C, 0xC2, 0x00, 0xC0, 0x4F, 0xC2, 0x95, 0xEE],
    };
    let result = unsafe {
        WinVerifyTrust(
            -1isize,
            &action,
            &mut data as *mut WintrustData as *mut c_void,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(format!(
            "wintun.dll Authenticode verification failed (0x{result:08x})"
        ))
    }
}
