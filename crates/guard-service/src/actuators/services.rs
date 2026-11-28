//! Native Win32 SCM actuator: captures exact start type + running state and restores cleanly.

use radial_core::guard::{JournalChange, ServiceStartKind};
use std::collections::BTreeMap;
use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA, ERROR_SERVICE_NOT_ACTIVE};
use windows::Win32::System::Services::{
    ChangeServiceConfig2W, ChangeServiceConfigW, CloseServiceHandle, ControlService,
    EnumDependentServicesW, OpenSCManagerW, OpenServiceW, QueryServiceConfig2W,
    QueryServiceConfigW, QueryServiceStatusEx, StartServiceW, ENUM_SERVICE_STATUSW,
    QUERY_SERVICE_CONFIGW, SC_HANDLE, SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE,
    SC_STATUS_PROCESS_INFO, SERVICE_ACTIVE, SERVICE_AUTO_START, SERVICE_BOOT_START,
    SERVICE_CHANGE_CONFIG, SERVICE_CONFIG_DELAYED_AUTO_START_INFO, SERVICE_CONTROL_STOP,
    SERVICE_DELAYED_AUTO_START_INFO, SERVICE_DEMAND_START, SERVICE_DISABLED,
    SERVICE_ENUMERATE_DEPENDENTS, SERVICE_ERROR, SERVICE_NO_CHANGE, SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_START, SERVICE_START_TYPE, SERVICE_STATUS, SERVICE_STATUS_PROCESS,
    SERVICE_STOP, SERVICE_STOPPED, SERVICE_SYSTEM_START,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

struct ScmGuard(SC_HANDLE);
impl Drop for ScmGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe { let _ = CloseServiceHandle(self.0); }
        }
    }
}

/// Queries active dependent service names for each candidate service in `names`.
pub fn query_active_dependents(names: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    let Ok(scm) = (unsafe { OpenSCManagerW(None, None, SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE) }) else {
        return out;
    };
    let _scm = ScmGuard(scm);
    for name in names {
        let name_w = to_wide(name);
        let Ok(svc) = (unsafe { OpenServiceW(scm, PCWSTR(name_w.as_ptr()), SERVICE_ENUMERATE_DEPENDENTS) }) else {
            continue;
        };
        let _svc = ScmGuard(svc);
        let deps = enum_active_dependents_handle(svc);
        if !deps.is_empty() {
            out.insert(
                radial_core::guard::ProtectedList::normalize_name(name),
                deps,
            );
        }
    }
    out
}

fn enum_active_dependents_handle(svc: SC_HANDLE) -> Vec<String> {
    let mut needed: u32 = 0;
    let mut count: u32 = 0;
    let _ = unsafe { EnumDependentServicesW(svc, SERVICE_ACTIVE, None, 0, &mut needed, &mut count) };
    if needed == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; needed as usize];
    let ok = unsafe {
        EnumDependentServicesW(
            svc,
            SERVICE_ACTIVE,
            Some(buf.as_mut_ptr() as *mut ENUM_SERVICE_STATUSW),
            needed,
            &mut needed,
            &mut count,
        )
    };
    if ok.is_err() || count == 0 {
        return Vec::new();
    }
    let slice = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const ENUM_SERVICE_STATUSW, count as usize) };
    slice
        .iter()
        .filter_map(|e| wide_ptr_to_string(e.lpServiceName))
        .collect()
}

fn wide_ptr_to_string(ptr: PWSTR) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe { ptr.to_string().ok() }
}

/// Snapshot of a service's current configuration prior to Guard mutation.
#[derive(Debug, Clone)]
pub struct ServiceSnapshot {
    pub original_start: ServiceStartKind,
    pub was_running: bool,
    pub active_dependents: Vec<String>,
}

/// Inspects a service without mutating it.
pub fn inspect_service(name: &str) -> Result<ServiceSnapshot, String> {
    let scm = unsafe { OpenSCManagerW(None, None, SC_MANAGER_CONNECT) }
        .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
    let _scm = ScmGuard(scm);
    let name_w = to_wide(name);
    let svc = unsafe {
        OpenServiceW(
            scm,
            PCWSTR(name_w.as_ptr()),
            SERVICE_QUERY_CONFIG | SERVICE_QUERY_STATUS | SERVICE_ENUMERATE_DEPENDENTS,
        )
    }
    .map_err(|e| format!("OpenServiceW({name}) failed: {e}"))?;
    let _svc = ScmGuard(svc);

    let active_dependents = enum_active_dependents_handle(svc);
    let original_start = query_start_kind(svc)?;
    let status = query_status(svc)?;
    Ok(ServiceSnapshot {
        original_start,
        was_running: status.dwCurrentState == SERVICE_RUNNING,
        active_dependents,
    })
}

/// Disables and stops `name` after checking dependents, returning the journal record.
pub fn disable_and_stop(name: &str, snap: &ServiceSnapshot) -> Result<JournalChange, String> {
    if !snap.active_dependents.is_empty() {
        return Err(format!(
            "service {name} has active dependents: {}",
            snap.active_dependents.join(", ")
        ));
    }

    let scm = unsafe { OpenSCManagerW(None, None, SC_MANAGER_CONNECT) }
        .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
    let _scm = ScmGuard(scm);
    let name_w = to_wide(name);
    let svc = unsafe {
        OpenServiceW(
            scm,
            PCWSTR(name_w.as_ptr()),
            SERVICE_CHANGE_CONFIG | SERVICE_STOP | SERVICE_QUERY_STATUS,
        )
    }
    .map_err(|e| format!("OpenServiceW({name}) failed: {e}"))?;
    let _svc = ScmGuard(svc);

    if snap.original_start != ServiceStartKind::Disabled {
        unsafe {
            ChangeServiceConfigW(
                svc,
                windows::Win32::System::Services::ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
                SERVICE_DISABLED,
                SERVICE_ERROR(SERVICE_NO_CHANGE),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            )
        }
        .map_err(|e| format!("ChangeServiceConfigW({name}, DISABLED) failed: {e}"))?;
    }

    if snap.was_running {
        let mut st = SERVICE_STATUS::default();
        if let Err(e) = unsafe { ControlService(svc, SERVICE_CONTROL_STOP, &mut st) } {
            if e.code() != ERROR_SERVICE_NOT_ACTIVE.into() {
                return Err(format!("ControlService({name}, STOP) failed: {e}"));
            }
        }
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline {
            if let Ok(cur) = query_status(svc) {
                if cur.dwCurrentState == SERVICE_STOPPED {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(200));
        }
    }

    Ok(JournalChange::Service {
        name: name.into(),
        original_start: snap.original_start,
        was_running: snap.was_running,
    })
}

/// Restores exact start type (including `DelayedAutostart`) and restarts if `was_running`.
pub fn restore_service(
    name: &str,
    original_start: ServiceStartKind,
    was_running: bool,
) -> Result<(), String> {
    if original_start == ServiceStartKind::Disabled && !was_running {
        return Ok(());
    }
    let scm = unsafe { OpenSCManagerW(None, None, SC_MANAGER_CONNECT) }
        .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
    let _scm = ScmGuard(scm);
    let name_w = to_wide(name);
    let svc = unsafe {
        OpenServiceW(
            scm,
            PCWSTR(name_w.as_ptr()),
            SERVICE_QUERY_CONFIG | SERVICE_CHANGE_CONFIG | SERVICE_START | SERVICE_QUERY_STATUS,
        )
    }
    .map_err(|e| format!("OpenServiceW({name}) failed: {e}"))?;
    let _svc = ScmGuard(svc);

    let needs_config = query_start_kind(svc).map(|cur| cur != original_start).unwrap_or(true);
    if needs_config {
        let (start_type, delayed) = start_configuration(original_start);

        unsafe {
            ChangeServiceConfigW(
                svc,
                windows::Win32::System::Services::ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
                start_type,
                SERVICE_ERROR(SERVICE_NO_CHANGE),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            )
        }
        .map_err(|e| format!("restore ChangeServiceConfigW({name}) failed: {e}"))?;

        if let Some(is_delayed) = delayed {
            let info = SERVICE_DELAYED_AUTO_START_INFO {
                fDelayedAutostart: is_delayed.into(),
            };
            unsafe {
                ChangeServiceConfig2W(
                    svc,
                    SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
                    Some(&info as *const _ as *const c_void),
                )
            }
            .map_err(|e| format!("restore DelayedAutostart({name}) failed: {e}"))?;
        }
    }

    if was_running {
        if let Ok(cur) = query_status(svc) {
            if cur.dwCurrentState == SERVICE_STOPPED {
                unsafe { StartServiceW(svc, None) }
                    .map_err(|e| format!("StartServiceW({name}) failed: {e}"))?;
            }
        }
    }
    Ok(())
}

fn start_configuration(start: ServiceStartKind) -> (SERVICE_START_TYPE, Option<bool>) {
    match start {
        ServiceStartKind::Boot => (SERVICE_BOOT_START, None),
        ServiceStartKind::System => (SERVICE_SYSTEM_START, None),
        // Restore the automatic start type without overwriting the saved delayed-start bit.
        ServiceStartKind::Auto => (SERVICE_AUTO_START, None),
        ServiceStartKind::DelayedAuto => (SERVICE_AUTO_START, Some(true)),
        ServiceStartKind::Demand => (SERVICE_DEMAND_START, None),
        ServiceStartKind::Disabled => (SERVICE_DISABLED, None),
    }
}

fn query_start_kind(svc: SC_HANDLE) -> Result<ServiceStartKind, String> {
    let mut needed: u32 = 0;
    if let Err(e) = unsafe { QueryServiceConfigW(svc, None, 0, &mut needed) } {
        if e.code() != ERROR_INSUFFICIENT_BUFFER.into() && e.code() != ERROR_MORE_DATA.into() {
            return Err(format!("QueryServiceConfigW size failed: {e}"));
        }
    }
    let mut buf = vec![0u8; needed.max(256) as usize];
    unsafe {
        QueryServiceConfigW(
            svc,
            Some(buf.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW),
            buf.len() as u32,
            &mut needed,
        )
    }
    .map_err(|e| format!("QueryServiceConfigW failed: {e}"))?;

    let cfg = unsafe { &*(buf.as_ptr() as *const QUERY_SERVICE_CONFIGW) };
    let st: SERVICE_START_TYPE = cfg.dwStartType;
    if st == SERVICE_AUTO_START {
        let mut d_info = SERVICE_DELAYED_AUTO_START_INFO::default();
        let mut d_needed: u32 = 0;
        let ok = unsafe {
            let slice = std::slice::from_raw_parts_mut(
                &mut d_info as *mut _ as *mut u8,
                std::mem::size_of::<SERVICE_DELAYED_AUTO_START_INFO>(),
            );
            QueryServiceConfig2W(
                svc,
                SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
                Some(slice),
                &mut d_needed,
            )
        };
        if ok.is_ok() && d_info.fDelayedAutostart.as_bool() {
            return Ok(ServiceStartKind::DelayedAuto);
        }
        return Ok(ServiceStartKind::Auto);
    }
    if st == SERVICE_DEMAND_START {
        Ok(ServiceStartKind::Demand)
    } else if st == SERVICE_DISABLED {
        Ok(ServiceStartKind::Disabled)
    } else if st == SERVICE_BOOT_START {
        Ok(ServiceStartKind::Boot)
    } else if st == SERVICE_SYSTEM_START {
        Ok(ServiceStartKind::System)
    } else {
        Ok(ServiceStartKind::Demand)
    }
}

fn query_status(svc: SC_HANDLE) -> Result<SERVICE_STATUS_PROCESS, String> {
    let mut ssp = SERVICE_STATUS_PROCESS::default();
    let mut needed: u32 = 0;
    unsafe {
        let slice = std::slice::from_raw_parts_mut(
            &mut ssp as *mut _ as *mut u8,
            std::mem::size_of::<SERVICE_STATUS_PROCESS>(),
        );
        QueryServiceStatusEx(svc, SC_STATUS_PROCESS_INFO, Some(slice), &mut needed)
    }
    .map_err(|e| format!("QueryServiceStatusEx failed: {e}"))?;
    Ok(ssp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_restore_does_not_clear_the_delayed_start_flag() {
        assert_eq!(start_configuration(ServiceStartKind::Auto).1, None);
        assert_eq!(start_configuration(ServiceStartKind::DelayedAuto).1, Some(true));
    }
}
