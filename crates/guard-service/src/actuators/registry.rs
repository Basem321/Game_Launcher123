//! HKLM Delivery Optimization registry policy actuator with exact rollback.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyExW, RegDeleteValueW, RegOpenKeyExW,
    RegQueryInfoKeyW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE,
    KEY_SET_VALUE, KEY_WOW64_64KEY, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_VALUE_TYPE,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Reads `HKLM\<subkey>\<value_name>` and reports whether `<subkey>` exists.
pub fn read_hklm_dword_with_key_state(
    subkey: &str,
    value_name: &str,
) -> Result<(Option<u32>, bool), String> {
    read_dword_with_key_state(HKEY_LOCAL_MACHINE, subkey, value_name)
}

/// Reads the current `REG_DWORD` value of `HKLM\<subkey>\<value_name>`, returning `None` if absent.
#[allow(dead_code)]
pub fn read_hklm_dword(subkey: &str, value_name: &str) -> Result<Option<u32>, String> {
    read_hklm_dword_with_key_state(subkey, value_name).map(|(val, _)| val)
}

fn read_dword_with_key_state(
    root: HKEY,
    subkey: &str,
    value_name: &str,
) -> Result<(Option<u32>, bool), String> {
    let key_w = to_wide(subkey);
    let val_w = to_wide(value_name);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            root,
            PCWSTR(key_w.as_ptr()),
            Some(0),
            KEY_QUERY_VALUE | KEY_WOW64_64KEY,
            &mut hkey,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok((None, false));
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
    unsafe {
        let _ = RegCloseKey(hkey);
    }

    if q_status == ERROR_FILE_NOT_FOUND {
        Ok((None, true))
    } else if q_status.is_err() {
        Err(format!(
            "RegQueryValueExW({value_name}) failed: {:?}",
            q_status
        ))
    } else {
        validate_dword_query(kind, size, data)
            .map(|v| (Some(v), true))
            .map_err(|reason| format!("registry {subkey}\\{value_name}: {reason}"))
    }
}

fn validate_dword_query(kind: REG_VALUE_TYPE, size: u32, data: u32) -> Result<u32, String> {
    if kind != REG_DWORD {
        return Err(format!(
            "expected REG_DWORD, found registry type {}",
            kind.0
        ));
    }
    if size != std::mem::size_of::<u32>() as u32 {
        return Err(format!("expected 4-byte DWORD, found {size} bytes"));
    }
    Ok(data)
}

/// Sets or restores a `REG_DWORD` value in `HKLM\<subkey>`.
/// Creates the key (64-bit view, default ACL) when `value` is `Some` and the key is absent.
/// Deletes the value when `value` is `None`, and deletes `<subkey>` if `delete_key_if_empty`
/// is true and the key has no remaining subkeys or values.
pub fn set_or_restore_hklm_dword(
    subkey: &str,
    value_name: &str,
    value: Option<u32>,
    delete_key_if_empty: bool,
) -> Result<(), String> {
    set_or_restore_dword(
        HKEY_LOCAL_MACHINE,
        subkey,
        value_name,
        value,
        delete_key_if_empty,
    )
}

fn set_or_restore_dword(
    root: HKEY,
    subkey: &str,
    value_name: &str,
    value: Option<u32>,
    delete_key_if_empty: bool,
) -> Result<(), String> {
    let key_w = to_wide(subkey);
    let val_w = to_wide(value_name);
    let mut hkey = HKEY::default();

    match value {
        Some(v) => {
            let status = unsafe {
                RegCreateKeyExW(
                    root,
                    PCWSTR(key_w.as_ptr()),
                    Some(0),
                    None,
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE | KEY_WOW64_64KEY,
                    None,
                    &mut hkey,
                    None,
                )
            };
            if status.is_err() {
                return Err(format!(
                    "RegCreateKeyExW({subkey}) for write failed: {:?}",
                    status
                ));
            }
            let bytes = v.to_le_bytes();
            let op_res = unsafe {
                RegSetValueExW(
                    hkey,
                    PCWSTR(val_w.as_ptr()),
                    Some(0),
                    REG_DWORD,
                    Some(&bytes),
                )
            };
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            if op_res.is_err() {
                return Err(format!("registry write({value_name}) failed: {:?}", op_res));
            }
            Ok(())
        }
        None => {
            let status = unsafe {
                RegOpenKeyExW(
                    root,
                    PCWSTR(key_w.as_ptr()),
                    Some(0),
                    KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_WOW64_64KEY,
                    &mut hkey,
                )
            };
            if status == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            if status.is_err() {
                return Err(format!(
                    "RegOpenKeyExW({subkey}) for delete failed: {:?}",
                    status
                ));
            }
            let del = unsafe { RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr())) };
            let del_res = if del == ERROR_FILE_NOT_FOUND {
                ERROR_SUCCESS
            } else {
                del
            };

            let mut should_delete_key = false;
            if del_res.is_ok() && delete_key_if_empty {
                let mut subkeys = 0u32;
                let mut values = 0u32;
                let info_res = unsafe {
                    RegQueryInfoKeyW(
                        hkey,
                        None,
                        None,
                        None,
                        Some(&mut subkeys),
                        None,
                        None,
                        Some(&mut values),
                        None,
                        None,
                        None,
                        None,
                    )
                };
                if info_res.is_ok() && subkeys == 0 && values == 0 {
                    should_delete_key = true;
                }
            }
            unsafe {
                let _ = RegCloseKey(hkey);
            }

            if del_res.is_err() {
                return Err(format!(
                    "registry delete({value_name}) failed: {:?}",
                    del_res
                ));
            }
            if should_delete_key {
                let key_del = unsafe {
                    RegDeleteKeyExW(root, PCWSTR(key_w.as_ptr()), KEY_WOW64_64KEY.0, Some(0))
                };
                if key_del.is_err() && key_del != ERROR_FILE_NOT_FOUND {
                    return Err(format!("RegDeleteKeyExW({subkey}) failed: {:?}", key_del));
                }
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{read_dword_with_key_state, set_or_restore_dword, validate_dword_query};
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_SZ};

    #[test]
    fn registry_reads_require_an_exact_dword_type_and_size() {
        assert_eq!(validate_dword_query(REG_DWORD, 4, 123), Ok(123));
        assert!(validate_dword_query(REG_SZ, 4, 123).is_err());
        assert!(validate_dword_query(REG_DWORD, 8, 123).is_err());
    }

    #[test]
    fn missing_key_is_created_on_write_and_deleted_on_rollback_only_when_empty() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let subkey = format!(r"Software\RadialGuardUnitTest_{nonce}");

        assert_eq!(
            read_dword_with_key_state(HKEY_CURRENT_USER, &subkey, "DODownloadMode").unwrap(),
            (None, false)
        );
        set_or_restore_dword(HKEY_CURRENT_USER, &subkey, "DODownloadMode", Some(0), false).unwrap();
        assert_eq!(
            read_dword_with_key_state(HKEY_CURRENT_USER, &subkey, "DODownloadMode").unwrap(),
            (Some(0), true)
        );

        // Add another value so the key is not empty; rollback must keep the key.
        set_or_restore_dword(HKEY_CURRENT_USER, &subkey, "OtherValue", Some(7), false).unwrap();
        set_or_restore_dword(HKEY_CURRENT_USER, &subkey, "DODownloadMode", None, true).unwrap();
        assert_eq!(
            read_dword_with_key_state(HKEY_CURRENT_USER, &subkey, "DODownloadMode").unwrap(),
            (None, true)
        );

        // Removing the remaining value with delete_key_if_empty deletes the now-empty key.
        set_or_restore_dword(HKEY_CURRENT_USER, &subkey, "OtherValue", None, true).unwrap();
        assert_eq!(
            read_dword_with_key_state(HKEY_CURRENT_USER, &subkey, "OtherValue").unwrap(),
            (None, false)
        );
    }
}
