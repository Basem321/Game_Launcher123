use super::config::{query_start_kind, query_status};
use super::mutation::is_policy_only;
use super::{ScmGuard, ServiceSnapshot};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Services::{
    CloseServiceHandle, EnumDependentServicesW, OpenSCManagerW, OpenServiceW, ENUM_SERVICE_STATUSW,
    SC_HANDLE, SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_ACTIVE,
    SERVICE_ENUMERATE_DEPENDENTS, SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS, SERVICE_RUNNING,
};
pub(super) fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

impl Drop for ScmGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseServiceHandle(self.0);
            }
        }
    }
}

/// Queries active dependent service names for each candidate service in `names`.
pub fn query_active_dependents(names: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    let names: Vec<&String> = names.iter().filter(|name| !is_policy_only(name)).collect();
    let Ok(scm) = (unsafe {
        OpenSCManagerW(
            None,
            None,
            SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE,
        )
    }) else {
        return out;
    };
    let _scm = ScmGuard(scm);
    for name in names {
        let name_w = to_wide(name);
        let Ok(svc) =
            (unsafe { OpenServiceW(scm, PCWSTR(name_w.as_ptr()), SERVICE_ENUMERATE_DEPENDENTS) })
        else {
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
    let _ =
        unsafe { EnumDependentServicesW(svc, SERVICE_ACTIVE, None, 0, &mut needed, &mut count) };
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
    let slice = unsafe {
        std::slice::from_raw_parts(buf.as_ptr() as *const ENUM_SERVICE_STATUSW, count as usize)
    };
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

/// Inspects a service without mutating it.
pub fn inspect_service(name: &str) -> Result<ServiceSnapshot, String> {
    if is_policy_only(name) {
        return Err(format!(
            "service {name} is policy-only; SCM access is forbidden"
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
