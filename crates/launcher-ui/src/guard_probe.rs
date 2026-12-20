//! Read-only probe of the optional RadialGuard Windows service. Lower the
//! Ping! steering needs the Guard service's Kernel-Network ETW feed to learn
//! game UDP endpoints, so the UI must say "Needs Guard" instead of "Active"
//! when the service is not running. This module never starts, stops, or
//! reconfigures the service and opens no process handles.

/// Windows `SERVICE_RUNNING` state code.
pub const SERVICE_STATE_RUNNING: u32 = 4;

/// Pure mapping used by tests: only `SERVICE_RUNNING` counts as running.
pub fn is_running_state(state: u32) -> bool {
    state == SERVICE_STATE_RUNNING
}

/// UI-facing steering state derived from the helper and Guard probe.
/// Steering is never reported as `active` unless Guard is running, because
/// Guard is the designed source of game UDP endpoints.
pub fn steering_state(active: bool, guard_running: bool, feature_enabled: bool) -> &'static str {
    if !feature_enabled {
        "off"
    } else if !guard_running {
        "needs-guard"
    } else if active {
        "active"
    } else {
        "ready"
    }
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

    #[test]
    fn steering_never_reports_active_without_guard() {
        assert_eq!(steering_state(true, false, true), "needs-guard");
        assert_eq!(steering_state(false, false, true), "needs-guard");
        assert_eq!(steering_state(true, true, true), "active");
        assert_eq!(steering_state(false, true, true), "ready");
        assert_eq!(steering_state(true, true, false), "off");
    }
}
