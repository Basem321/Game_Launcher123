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
/// Returns `(dependents, enumeration_errors)` — per-service failures are
/// reported so the planner can fail closed (BUG-009) instead of treating
/// "unknown" as "none".
pub fn query_active_dependents(names: &[String]) -> (BTreeMap<String, Vec<String>>, Vec<String>) {
    let mut out = BTreeMap::new();
    let mut errors = Vec::new();
    let names: Vec<&String> = names.iter().filter(|name| !is_policy_only(name)).collect();
    let Ok(scm) = (unsafe {
        OpenSCManagerW(
            None,
            None,
            SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE,
        )
    }) else {
        // Whole-manager failure: every candidate is unknown.
        errors.extend(names.iter().map(|n| (*n).clone()));
        return (out, errors);
    };
    let _scm = ScmGuard(scm);
    for name in names {
        let name_w = to_wide(name);
        let Ok(svc) =
            (unsafe { OpenServiceW(scm, PCWSTR(name_w.as_ptr()), SERVICE_ENUMERATE_DEPENDENTS) })
        else {
            errors.push(name.clone());
            continue;
        };
        let _svc = ScmGuard(svc);
        match enum_active_dependents_handle(svc) {
            Ok(deps) => {
                if !deps.is_empty() {
                    out.insert(
                        radial_core::guard::ProtectedList::normalize_name(name),
                        deps,
                    );
                }
            }
            Err(_) => errors.push(name.clone()),
        }
    }
    (out, errors)
}

fn enum_active_dependents_handle(svc: SC_HANDLE) -> Result<Vec<String>, String> {
    // Sizing call: with a zero buffer this normally fails with
    // ERROR_MORE_DATA and reports the needed size; success with
    // needed==0/count==0 simply means no dependents.
    let mut needed: u32 = 0;
    let mut count: u32 = 0;
    let sizing =
        unsafe { EnumDependentServicesW(svc, SERVICE_ACTIVE, None, 0, &mut needed, &mut count) };
    if sizing.is_ok() && needed == 0 {
        return Ok(Vec::new());
    }
    if needed == 0 {
        return Err("EnumDependentServicesW sizing failed".into());
    }
    // Fetch, retrying once if the dependent set grew between calls
    // (the buffer-size race that previously masqueraded as "none").
    for _attempt in 0..2 {
        let words = (needed as usize)
            .div_ceil(std::mem::size_of::<u64>())
            .max(1);
        let mut buf = vec![0u64; words];
        let byte_len = buf.len() * std::mem::size_of::<u64>();
        let mut fetch_needed = byte_len as u32;
        let mut fetch_count = 0u32;
        let ok = unsafe {
            EnumDependentServicesW(
                svc,
                SERVICE_ACTIVE,
                Some(buf.as_mut_ptr() as *mut ENUM_SERVICE_STATUSW),
                byte_len as u32,
                &mut fetch_needed,
                &mut fetch_count,
            )
        };
        match ok {
            Ok(()) => {
                if fetch_count == 0 {
                    return Ok(Vec::new());
                }
                let max_entries = byte_len / std::mem::size_of::<ENUM_SERVICE_STATUSW>();
                let count = (fetch_count as usize).min(max_entries);
                let slice = unsafe {
                    std::slice::from_raw_parts(buf.as_ptr() as *const ENUM_SERVICE_STATUSW, count)
                };
                return Ok(slice
                    .iter()
                    .filter_map(|e| wide_ptr_to_string(e.lpServiceName))
                    .collect());
            }
            Err(error) => {
                if fetch_needed > needed {
                    needed = fetch_needed;
                    continue;
                }
                return Err(format!("EnumDependentServicesW failed: {error}"));
            }
        }
    }
    Err("EnumDependentServicesW dependent set kept growing".into())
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

    // BUG-009: enumeration failure is an inspection error, never "none".
    let active_dependents = enum_active_dependents_handle(svc)?;
    let original_start = query_start_kind(svc)?;
    let status = query_status(svc)?;
    Ok(ServiceSnapshot {
        original_start,
        was_running: status.dwCurrentState == SERVICE_RUNNING,
        active_dependents,
    })
}
