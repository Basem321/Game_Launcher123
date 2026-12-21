//! Read-only probe of the optional RadialGuard Windows service. Local
//! Anti-Spike Mode can only be Active while Guard is running, so the UI
//! honestly reports "Needs Guard" when the service is not running. This
//! module never starts, stops, or reconfigures the service, uses no ETW,
//! packet interception, or traffic steering, and opens no process handles.

/// Windows `SERVICE_RUNNING` state code.
pub const SERVICE_STATE_RUNNING: u32 = 4;

/// Pure mapping used by tests: only `SERVICE_RUNNING` counts as running.
pub fn is_running_state(state: u32) -> bool {
    state == SERVICE_STATE_RUNNING
}

#[cfg(windows)]
fn wide(value: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(windows)]
pub fn guard_service_running() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Services::{
        CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatusEx, SC_MANAGER_CONNECT,
        SC_STATUS_PROCESS_INFO, SERVICE_QUERY_STATUS, SERVICE_STATUS_PROCESS,
    };
    let name = wide("RadialGuard");
    unsafe {
        let Ok(scm) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else {
            return false;
        };
        let running = match OpenServiceW(scm, PCWSTR(name.as_ptr()), SERVICE_QUERY_STATUS) {
            Ok(service) => {
                let mut status = SERVICE_STATUS_PROCESS::default();
                let mut needed = 0u32;
                let bytes = std::slice::from_raw_parts_mut(
                    &mut status as *mut _ as *mut u8,
                    std::mem::size_of::<SERVICE_STATUS_PROCESS>(),
                );
                let queried =
                    QueryServiceStatusEx(service, SC_STATUS_PROCESS_INFO, Some(bytes), &mut needed)
                        .is_ok();
                let _ = CloseServiceHandle(service);
                queried && is_running_state(status.dwCurrentState.0)
            }
            Err(_) => false,
        };
        let _ = CloseServiceHandle(scm);
        running
    }
}

#[cfg(not(windows))]
pub fn guard_service_running() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_service_running_state_counts_as_guard_running() {
        assert!(is_running_state(4));
        for state in [0, 1, 2, 3, 5, 6, 7] {
            assert!(!is_running_state(state));
        }
    }
}
