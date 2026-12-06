//! Lightweight read-only Win32 Registry helpers for game providers.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, WIN32_ERROR};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
};

const MAX_EXPANDED_STRING_UNITS: u32 = 32_768;
const MAX_SUBKEY_NAME_UNITS: usize = 32_768;

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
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
    if unsafe { RegOpenKeyExW(root, PCWSTR(sk_w.as_ptr()), Some(0), KEY_READ, &mut hkey) }.is_err()
    {
        return None;
    }
    struct KeyGuard(HKEY);
    impl Drop for KeyGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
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
    if unsafe { RegOpenKeyExW(root, PCWSTR(sk_w.as_ptr()), Some(0), KEY_READ, &mut hkey) }.is_err()
    {
        return None;
    }
    struct KeyGuard(HKEY);
    impl Drop for KeyGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
    let _g = KeyGuard(hkey);

    let vn_w = to_wide(value_name);
    let mut reg_type = REG_VALUE_TYPE(0);
    let mut bytes = 0u32;
    let query_status = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(vn_w.as_ptr()),
            None,
            Some(&mut reg_type),
            None,
            Some(&mut bytes),
        )
    };
    if query_status.0 != 0
        || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ)
        || bytes < 2
        || !bytes.is_multiple_of(2)
    {
        return None;
    }
    let capacity_bytes = bytes;
    let mut buf = vec![0u16; (capacity_bytes as usize) / 2];
    let query_status = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(vn_w.as_ptr()),
            None,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if query_status.0 != 0
        || bytes < 2
        || bytes > capacity_bytes
        || !bytes.is_multiple_of(2)
        || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ)
    {
        return None;
    }
    let units = &buf[..(bytes as usize) / 2];
    let len = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    let value = String::from_utf16_lossy(&units[..len]).trim().to_string();
    if value.is_empty() {
        return None;
    }
    if reg_type == REG_EXPAND_SZ {
        expand_environment_strings(&value)
    } else {
        Some(value)
    }
}

fn expand_environment_strings(value: &str) -> Option<String> {
    let source = to_wide(value);
    let required = unsafe { ExpandEnvironmentStringsW(PCWSTR(source.as_ptr()), None) };
    if required == 0 || required > MAX_EXPANDED_STRING_UNITS {
        return None;
    }

    let mut expanded = vec![0u16; required as usize];
    let written =
        unsafe { ExpandEnvironmentStringsW(PCWSTR(source.as_ptr()), Some(&mut expanded)) };
    if written == 0 || written > expanded.len() as u32 {
        return None;
    }
    expanded.truncate((written - 1) as usize);
    let expanded = String::from_utf16_lossy(&expanded).trim().to_string();
    (!expanded.is_empty()).then_some(expanded)
}

pub fn enum_subkeys(root: HKEY, subkey: &str) -> Vec<String> {
    let mut out = Vec::new();
    let sk_w = to_wide(subkey);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(root, PCWSTR(sk_w.as_ptr()), Some(0), KEY_READ, &mut hkey) }.is_err()
    {
        return out;
    }
    struct KeyGuard(HKEY);
    impl Drop for KeyGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
    let _g = KeyGuard(hkey);

    let mut idx = 0u32;
    let mut capacity = 256usize;
    loop {
        let mut name_buf = vec![0u16; capacity];
        let mut name_len = capacity as u32;
        let status = unsafe {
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
        };
        match registry_enum_step(status) {
            RegistryEnumStep::Entry => {
                out.push(String::from_utf16_lossy(&name_buf[..name_len as usize]));
                idx += 1;
            }
            RegistryEnumStep::GrowBuffer if capacity < MAX_SUBKEY_NAME_UNITS => {
                capacity = (capacity.saturating_mul(2)).min(MAX_SUBKEY_NAME_UNITS);
            }
            RegistryEnumStep::GrowBuffer | RegistryEnumStep::Done | RegistryEnumStep::Error => {
                break
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegistryEnumStep {
    Entry,
    GrowBuffer,
    Done,
    Error,
}

fn registry_enum_step(status: WIN32_ERROR) -> RegistryEnumStep {
    if status.0 == 0 {
        RegistryEnumStep::Entry
    } else if status == ERROR_MORE_DATA {
        RegistryEnumStep::GrowBuffer
    } else if status == ERROR_NO_MORE_ITEMS {
        RegistryEnumStep::Done
    } else {
        RegistryEnumStep::Error
    }
}

#[cfg(test)]
mod tests {
    use super::{registry_enum_step, RegistryEnumStep};
    use windows::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, WIN32_ERROR,
    };

    #[test]
    fn registry_enumeration_retries_larger_buffers_and_stops_only_at_end_or_error() {
        assert_eq!(registry_enum_step(WIN32_ERROR(0)), RegistryEnumStep::Entry);
        assert_eq!(
            registry_enum_step(ERROR_MORE_DATA),
            RegistryEnumStep::GrowBuffer
        );
        assert_eq!(
            registry_enum_step(ERROR_NO_MORE_ITEMS),
            RegistryEnumStep::Done
        );
        assert_eq!(
            registry_enum_step(ERROR_ACCESS_DENIED),
            RegistryEnumStep::Error
        );
    }
}
