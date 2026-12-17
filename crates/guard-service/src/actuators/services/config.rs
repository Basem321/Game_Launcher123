//! Read-only SCM configuration queries and service start-type mapping.

use radial_core::guard::ServiceStartKind;
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA};
use windows::Win32::System::Services::{
    QueryServiceConfig2W, QueryServiceConfigW, QueryServiceStatusEx, QUERY_SERVICE_CONFIGW,
    SC_HANDLE, SC_STATUS_PROCESS_INFO, SERVICE_AUTO_START, SERVICE_BOOT_START,
    SERVICE_CONFIG_DELAYED_AUTO_START_INFO, SERVICE_DELAYED_AUTO_START_INFO, SERVICE_DEMAND_START,
    SERVICE_DISABLED, SERVICE_START_TYPE, SERVICE_STATUS_PROCESS, SERVICE_SYSTEM_START,
};

pub(super) fn start_configuration(start: ServiceStartKind) -> (SERVICE_START_TYPE, Option<bool>) {
    match start {
        ServiceStartKind::Boot => (SERVICE_BOOT_START, None),
        ServiceStartKind::System => (SERVICE_SYSTEM_START, None),
        ServiceStartKind::Auto => (SERVICE_AUTO_START, None),
        ServiceStartKind::DelayedAuto => (SERVICE_AUTO_START, Some(true)),
        ServiceStartKind::Demand => (SERVICE_DEMAND_START, None),
        ServiceStartKind::Disabled => (SERVICE_DISABLED, None),
    }
}

pub(super) fn query_start_kind(svc: SC_HANDLE) -> Result<ServiceStartKind, String> {
    let mut needed: u32 = 0;
    if let Err(error) = unsafe { QueryServiceConfigW(svc, None, 0, &mut needed) } {
        if error.code() != ERROR_INSUFFICIENT_BUFFER.into()
            && error.code() != ERROR_MORE_DATA.into()
        {
            return Err(format!("QueryServiceConfigW size failed: {error}"));
        }
    }
    let words = (needed.max(256) as usize)
        .div_ceil(std::mem::size_of::<u64>())
        .max(1);
    let mut buffer = vec![0u64; words];
    let byte_len = buffer.len() * std::mem::size_of::<u64>();
    if byte_len < std::mem::size_of::<QUERY_SERVICE_CONFIGW>() {
        return Err("QueryServiceConfigW buffer smaller than header".into());
    }
    unsafe {
        QueryServiceConfigW(
            svc,
            Some(buffer.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW),
            byte_len as u32,
            &mut needed,
        )
    }
    .map_err(|error| format!("QueryServiceConfigW failed: {error}"))?;

    let config = unsafe { &*(buffer.as_ptr() as *const QUERY_SERVICE_CONFIGW) };
    if config.dwStartType == SERVICE_AUTO_START {
        let mut delayed_info = SERVICE_DELAYED_AUTO_START_INFO::default();
        let mut delayed_needed = 0u32;
        let result = unsafe {
            let bytes = std::slice::from_raw_parts_mut(
                &mut delayed_info as *mut _ as *mut u8,
                std::mem::size_of::<SERVICE_DELAYED_AUTO_START_INFO>(),
            );
            QueryServiceConfig2W(
                svc,
                SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
                Some(bytes),
                &mut delayed_needed,
            )
        };
        if result.is_ok() && delayed_info.fDelayedAutostart.as_bool() {
            return Ok(ServiceStartKind::DelayedAuto);
        }
        return Ok(ServiceStartKind::Auto);
    }
    if config.dwStartType == SERVICE_DEMAND_START {
        Ok(ServiceStartKind::Demand)
    } else if config.dwStartType == SERVICE_DISABLED {
        Ok(ServiceStartKind::Disabled)
    } else if config.dwStartType == SERVICE_BOOT_START {
        Ok(ServiceStartKind::Boot)
    } else if config.dwStartType == SERVICE_SYSTEM_START {
        Ok(ServiceStartKind::System)
    } else {
        Ok(ServiceStartKind::Demand)
    }
}

pub(super) fn query_status(svc: SC_HANDLE) -> Result<SERVICE_STATUS_PROCESS, String> {
    let mut status = SERVICE_STATUS_PROCESS::default();
    let mut needed = 0u32;
    unsafe {
        let bytes = std::slice::from_raw_parts_mut(
            &mut status as *mut _ as *mut u8,
            std::mem::size_of::<SERVICE_STATUS_PROCESS>(),
        );
        QueryServiceStatusEx(svc, SC_STATUS_PROCESS_INFO, Some(bytes), &mut needed)
    }
    .map_err(|error| format!("QueryServiceStatusEx failed: {error}"))?;
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_restore_preserves_the_delayed_start_flag() {
        assert_eq!(start_configuration(ServiceStartKind::Auto).1, None);
        assert_eq!(
            start_configuration(ServiceStartKind::DelayedAuto).1,
            Some(true)
        );
    }
}
