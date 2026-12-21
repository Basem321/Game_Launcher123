use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use std::ffi::c_void;

/// Stored-secret prefix written by the former launcher
/// (`AppSettings.ProtectString`). Rust must emit and accept the same format
/// so `settings.json` credentials survive migration from the former launcher intact.
const DPAPI_PREFIX: &str = "dpapi:v1:";

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[link(name = "Crypt32")]
extern "system" {
    fn CryptUnprotectData(
        input: *const DataBlob,
        description: *mut *mut u16,
        entropy: *const DataBlob,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        output: *mut DataBlob,
    ) -> i32;
}

#[cfg(test)]
#[link(name = "Crypt32")]
extern "system" {
    fn CryptProtectData(
        input: *const DataBlob,
        description: *const u16,
        entropy: *const DataBlob,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        output: *mut DataBlob,
    ) -> i32;
}

#[link(name = "Kernel32")]
extern "system" {
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
}

#[cfg(test)]
pub(crate) fn protect_dpapi(plain: &str) -> Option<String> {
    let bytes = plain.as_bytes();
    let input = DataBlob {
        cb_data: u32::try_from(bytes.len()).ok()?,
        pb_data: bytes.as_ptr() as *mut u8,
    };
    let description: Vec<u16> = "IGDB_SECRET\0".encode_utf16().collect();
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            description.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            1,
            &mut output,
        )
    };
    if ok == 0 || output.pb_data.is_null() {
        return None;
    }
    let encrypted =
        unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() };
    unsafe {
        LocalFree(output.pb_data.cast());
    }
    Some(format!("{DPAPI_PREFIX}{}", BASE64.encode(&encrypted)))
}

pub(crate) fn unprotect_dpapi(encoded: &str) -> Option<String> {
    // Accept the `dpapi:v1:`-prefixed form and the legacy bare-base64 form
    // (mirrors `AppSettings.UnprotectString`).
    let encoded = encoded
        .trim()
        .strip_prefix(DPAPI_PREFIX)
        .unwrap_or(encoded.trim());
    let mut bytes = BASE64.decode(encoded).ok()?;
    let input = DataBlob {
        cb_data: u32::try_from(bytes.len()).ok()?,
        pb_data: bytes.as_mut_ptr(),
    };
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            1,
            &mut output,
        )
    };
    bytes.fill(0);
    if ok == 0 || output.pb_data.is_null() {
        return None;
    }
    let plain =
        unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() };
    unsafe {
        LocalFree(output.pb_data.cast());
    }
    let text = String::from_utf8(plain).ok();
    text.filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{protect_dpapi, unprotect_dpapi, DPAPI_PREFIX};

    #[test]
    fn dpapi_round_trip_matches_stored_format() {
        let encrypted = protect_dpapi("placeholder-secret").expect("DPAPI protect");
        assert!(
            encrypted.starts_with(DPAPI_PREFIX),
            "stored form must use the dpapi:v1: prefix"
        );
        assert_eq!(
            unprotect_dpapi(&encrypted).as_deref(),
            Some("placeholder-secret")
        );

        // Legacy bare-base64 values (written by older Rust builds) still decode.
        let bare = encrypted.strip_prefix(DPAPI_PREFIX).unwrap();
        assert_eq!(unprotect_dpapi(bare).as_deref(), Some("placeholder-secret"));
    }
}
