//! Lightweight read-only Win32 Registry helpers for game providers.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD, REG_SZ,
};

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn read_hklm_string(subkey: &str, value_name: &str) -> Option<String> {
    read_reg_string(HKEY_LOCAL_MACHINE, subkey, value_name)
}

pub fn read_hkcu_string(subkey: &str, value_name: &str) -> Option<String> {
    read_reg_string(HKEY_CURRENT_USER, subkey, value_name)
}

pub fn read_reg_dword(root: HKEY, subkey: &str, value_name: &str) -> Option<u32> {
    let sk_w = to_wide(subkey);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(root, PCWSTR(sk_w.as_ptr()), Some(0), KEY_READ, &mut hkey) }.is_err() {
        return None;
    }
    struct KeyGuard(HKEY);
    impl Drop for KeyGuard {
        fn drop(&mut self) {
            unsafe { let _ = RegCloseKey(self.0); }
        }
    }
    let _g = KeyGuard(hkey);

    let vn_w = to_wide(value_name);
    let mut reg_type = REG_DWORD;
    let mut bytes = std::mem::size_of::<u32>() as u32;
    let mut value = 0u32;
    if unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(vn_w.as_ptr()),
            None,
            Some(&mut reg_type),
            Some((&mut value as *mut u32).cast()),
            Some(&mut bytes),
        )
    }
    .is_err()
        || reg_type != REG_DWORD
        || bytes != std::mem::size_of::<u32>() as u32
    {
        return None;
    }
    Some(value)
}

pub fn read_reg_string(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
    let sk_w = to_wide(subkey);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(root, PCWSTR(sk_w.as_ptr()), Some(0), KEY_READ, &mut hkey) }.is_err() {
        return None;
    }
    struct KeyGuard(HKEY);
    impl Drop for KeyGuard {
        fn drop(&mut self) {
            unsafe { let _ = RegCloseKey(self.0); }
        }
    }
    let _g = KeyGuard(hkey);

    let vn_w = to_wide(value_name);
    let mut reg_type = REG_SZ;
    let mut bytes = 0u32;
    if unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(vn_w.as_ptr()),
            None,
            Some(&mut reg_type),
            None,
            Some(&mut bytes),
        )
    }
    .is_err()
        || bytes < 2
    {
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize) / 2 + 1];
    if unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(vn_w.as_ptr()),
            None,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut bytes),
        )
    }
    .is_err()
    {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    (!s.is_empty()).then_some(s)
}

pub fn enum_subkeys(root: HKEY, subkey: &str) -> Vec<String> {
    let mut out = Vec::new();
    let sk_w = to_wide(subkey);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(root, PCWSTR(sk_w.as_ptr()), Some(0), KEY_READ, &mut hkey) }.is_err() {
        return out;
    }
    struct KeyGuard(HKEY);
    impl Drop for KeyGuard {
        fn drop(&mut self) {
            unsafe { let _ = RegCloseKey(self.0); }
        }
    }
    let _g = KeyGuard(hkey);

    let mut idx = 0u32;
    loop {
        let mut name_buf = [0u16; 256];
        let mut name_len = name_buf.len() as u32;
        if unsafe {
            RegEnumKeyExW(
                hkey,
                idx,
                Some(windows::core::PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            )
        }
        .is_err()
        {
            break;
        }
        out.push(String::from_utf16_lossy(&name_buf[..name_len as usize]));
        idx += 1;
    }
    out
}
