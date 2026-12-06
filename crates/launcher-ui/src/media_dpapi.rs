use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use std::ffi::c_void;

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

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

#[link(name = "Kernel32")]
extern "system" {
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
}

pub(super) fn protect_dpapi(plain: &str) -> Option<String> {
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
    Some(BASE64.encode(&encrypted))
}

pub(super) fn unprotect_dpapi(encoded: &str) -> Option<String> {
    let mut bytes = BASE64.decode(encoded.trim()).ok()?;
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

