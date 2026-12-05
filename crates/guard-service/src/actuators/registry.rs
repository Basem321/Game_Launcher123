//! HKLM Delivery Optimization registry policy actuator with exact rollback.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, REG_VALUE_TYPE,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Reads the current `REG_DWORD` value of `HKLM\<subkey>\<value_name>`, returning `None` if absent.
pub fn read_hklm_dword(subkey: &str, value_name: &str) -> Result<Option<u32>, String> {
    let key_w = to_wide(subkey);
    let val_w = to_wide(value_name);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key_w.as_ptr()),
            Some(0),
            KEY_QUERY_VALUE,
            &mut hkey,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status.is_err() {
        return Err(format!("RegOpenKeyExW({subkey}) failed: {:?}", status));
    }

    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let mut kind = REG_VALUE_TYPE::default();
    let q_status = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut kind),
            Some(&mut data as *mut u32 as *mut u8),
            Some(&mut size),
        )
    };
    unsafe { let _ = RegCloseKey(hkey); }

    if q_status == ERROR_FILE_NOT_FOUND {
        Ok(None)
    } else if q_status.is_err() {
        Err(format!("RegQueryValueExW({value_name}) failed: {:?}", q_status))
    } else {
        validate_dword_query(kind, size, data)
            .map(Some)
            .map_err(|reason| format!("registry {subkey}\\{value_name}: {reason}"))
    }
}

fn validate_dword_query(kind: REG_VALUE_TYPE, size: u32, data: u32) -> Result<u32, String> {
    if kind != REG_DWORD {
        return Err(format!("expected REG_DWORD, found registry type {}", kind.0));
    }
    if size != std::mem::size_of::<u32>() as u32 {
        return Err(format!("expected 4-byte DWORD, found {size} bytes"));
    }
    Ok(data)
}

/// Sets or restores a `REG_DWORD` value in `HKLM\<subkey>`. Deletes the value when `value` is `None`.
pub fn set_or_restore_hklm_dword(
    subkey: &str,
    value_name: &str,
    value: Option<u32>,
) -> Result<(), String> {
    let key_w = to_wide(subkey);
    let val_w = to_wide(value_name);
    let mut hkey = HKEY::default();

    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key_w.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if status == ERROR_FILE_NOT_FOUND && value.is_none() {
        return Ok(());
    }
    if status.is_err() {
        return Err(format!("RegOpenKeyExW({subkey}) for write failed: {:?}", status));
    }

    let op_res = unsafe {
        match value {
            Some(v) => {
                let bytes = v.to_le_bytes();
                RegSetValueExW(hkey, PCWSTR(val_w.as_ptr()), Some(0), REG_DWORD, Some(&bytes))
            }
            None => {
                let del = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
                if del == ERROR_FILE_NOT_FOUND {
                    windows::Win32::Foundation::ERROR_SUCCESS
                } else {
                    del
                }
            }
        }
    };
    unsafe { let _ = RegCloseKey(hkey); }

    if op_res.is_err() {
        Err(format!("registry write/delete({value_name}) failed: {:?}", op_res))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::validate_dword_query;
    use windows::Win32::System::Registry::{REG_DWORD, REG_SZ};

    #[test]
    fn registry_reads_require_an_exact_dword_type_and_size() {
        assert_eq!(validate_dword_query(REG_DWORD, 4, 123), Ok(123));
        assert!(validate_dword_query(REG_SZ, 4, 123).is_err());
        assert!(validate_dword_query(REG_DWORD, 8, 123).is_err());
    }
}
