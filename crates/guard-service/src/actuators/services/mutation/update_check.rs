//! Windows servicing check: never disable update services mid-servicing.

use super::super::query::to_wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE,
};

pub(super) fn is_windows_update_service(name: &str) -> bool {
    name.eq_ignore_ascii_case("wuauserv") || name.eq_ignore_ascii_case("UsoSvc")
}

pub(super) fn windows_update_in_progress() -> Result<bool, String> {
    let processes = crate::actuators::process::snapshot_processes()
        .map_err(|error| format!("cannot inspect Windows servicing processes: {error}"))?;
    if processes.iter().any(|process| {
        matches!(
            radial_core::guard::ProtectedList::normalize_name(&process.exe).as_str(),
            "tiworker" | "trustedinstaller" | "mousocoreworker"
        )
    }) {
        return Ok(true);
    }

    const PENDING_REBOOT_KEYS: &[&str] = &[
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired",
    ];
    for key in PENDING_REBOOT_KEYS {
        let key_w = to_wide(key);
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        let result = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(key_w.as_ptr()),
                Some(0),
                KEY_QUERY_VALUE,
                &mut hkey,
            )
        };
        if result.is_ok() {
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            return Ok(true);
        }
        if result != ERROR_FILE_NOT_FOUND {
            return Err(format!(
                "cannot inspect pending reboot key {key}: {result:?}"
            ));
        }
    }
    Ok(false)
}
