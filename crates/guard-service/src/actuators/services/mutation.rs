use super::config::{query_start_kind, query_status, start_configuration};
use super::query::to_wide;
use super::{ScmGuard, ServiceSnapshot};
use radial_core::guard::{JournalChange, ServiceStartKind};
use std::ffi::c_void;
use std::thread;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST,
    ERROR_SERVICE_NOT_ACTIVE,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE,
};
use windows::Win32::System::Services::{
    ChangeServiceConfig2W, ChangeServiceConfigW, ControlService, OpenSCManagerW, OpenServiceW,
    StartServiceW, SC_HANDLE, SC_MANAGER_CONNECT, SERVICE_CHANGE_CONFIG,
    SERVICE_CONFIG_DELAYED_AUTO_START_INFO, SERVICE_CONTROL_STOP, SERVICE_DELAYED_AUTO_START_INFO,
    SERVICE_DISABLED, SERVICE_ERROR, SERVICE_NO_CHANGE, SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_START, SERVICE_STATUS, SERVICE_STATUS_CURRENT_STATE, SERVICE_STOP,
    SERVICE_STOPPED,
};
/// Waits until `svc` reports `STOPPED`, returning `false` if the deadline passes first.
fn wait_for_stopped(svc: SC_HANDLE, deadline: Instant) -> Result<bool, String> {
    loop {
        match query_status(svc) {
            Ok(current) => {
                if current.dwCurrentState == SERVICE_STOPPED {
                    return Ok(true);
                }
                if Instant::now() >= deadline {
                    return Ok(false);
                }
            }
            Err(error) => {
                if Instant::now() >= deadline {
                    return Err(format!(
                        "service status unavailable while waiting for stop: {error}"
                    ));
                }
            }
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// Disables and stops `name` after checking dependents, returning the journal record.
pub fn disable_and_stop(name: &str, snap: &ServiceSnapshot) -> Result<JournalChange, String> {
    if is_policy_only(name) {
        return Err(format!(
            "service {name} is policy-only; SCM access is forbidden"
        ));
    }
    if is_windows_update_service(name) && windows_update_in_progress()? {
        return Err(format!(
            "Windows servicing is active or a reboot is pending; leaving {name} unchanged"
        ));
    }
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
        match unsafe { ControlService(svc, SERVICE_CONTROL_STOP, &mut st) } {
            Ok(()) => {
                if !wait_for_stopped(svc, Instant::now() + Duration::from_secs(6))? {
                    return Err(format!(
                        "ControlService({name}, STOP) did not reach STOPPED within 6s"
                    ));
                }
            }
            Err(e) if e.code() == ERROR_SERVICE_NOT_ACTIVE.into() => {}
            Err(e) if e.code() == ERROR_SERVICE_DOES_NOT_EXIST.into() => {}
            Err(e) => return Err(format!("ControlService({name}, STOP) failed: {e}")),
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
    // Prior versions could only journal DoSvc after a successful actuation. M0/M3.5
    // confirmed SCM denies that operation, so an old failed-attempt journal is a no-op.
    if is_policy_only(name) {
        return Ok(());
    }
    if original_start == ServiceStartKind::Disabled && !was_running {
        return Ok(());
    }
    let scm = unsafe { OpenSCManagerW(None, None, SC_MANAGER_CONNECT) }
        .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
    let _scm = ScmGuard(scm);
    let name_w = to_wide(name);
    let svc = match unsafe {
        OpenServiceW(
            scm,
            PCWSTR(name_w.as_ptr()),
            SERVICE_QUERY_CONFIG | SERVICE_CHANGE_CONFIG | SERVICE_START | SERVICE_QUERY_STATUS,
        )
    } {
        Ok(svc) => svc,
        // The service was removed (or is already gone); there is nothing left to restore.
        Err(e) if e.code() == ERROR_SERVICE_DOES_NOT_EXIST.into() => return Ok(()),
        Err(e) => return Err(format!("OpenServiceW({name}) failed: {e}")),
    };
    let _svc = ScmGuard(svc);

    let needs_config = query_start_kind(svc)
        .map(|cur| cur != original_start)
        .unwrap_or(true);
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
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut start_requested = false;
        loop {
            match query_status(svc) {
                Ok(cur) => match restore_step(
                    cur.dwCurrentState,
                    start_requested,
                    Instant::now() >= deadline,
                ) {
                    RestoreStep::Done => break,
                    RestoreStep::Start => match unsafe { StartServiceW(svc, None) } {
                        Ok(()) => start_requested = true,
                        Err(e) if e.code() == ERROR_SERVICE_ALREADY_RUNNING.into() => {
                            start_requested = true;
                        }
                        Err(e) if e.code() == ERROR_SERVICE_DOES_NOT_EXIST.into() => return Ok(()),
                        Err(e) => return Err(format!("StartServiceW({name}) failed: {e}")),
                    },
                    RestoreStep::Wait => thread::sleep(Duration::from_millis(200)),
                    RestoreStep::Failed(state) => {
                        return Err(format!(
                            "service {name} did not return to RUNNING within 6s (state {})",
                            state.0
                        ));
                    }
                },
                Err(e) => return Err(format!("restore service status({name}) failed: {e}")),
            }
        }
    }
    Ok(())
}

pub(super) fn is_policy_only(name: &str) -> bool {
    name.eq_ignore_ascii_case("DoSvc")
}

fn is_windows_update_service(name: &str) -> bool {
    name.eq_ignore_ascii_case("wuauserv") || name.eq_ignore_ascii_case("UsoSvc")
}

fn windows_update_in_progress() -> Result<bool, String> {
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

#[derive(Debug, PartialEq, Eq)]
enum RestoreStep {
    Done,
    Start,
    Wait,
    Failed(SERVICE_STATUS_CURRENT_STATE),
}

fn restore_step(
    state: SERVICE_STATUS_CURRENT_STATE,
    start_requested: bool,
    timed_out: bool,
) -> RestoreStep {
    if state == SERVICE_RUNNING {
        RestoreStep::Done
    } else if state == SERVICE_STOPPED && !start_requested {
        RestoreStep::Start
    } else if timed_out {
        RestoreStep::Failed(state)
    } else {
        RestoreStep::Wait
    }
}

#[cfg(test)]
mod tests;
