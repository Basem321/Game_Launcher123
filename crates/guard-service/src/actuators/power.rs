//! AC power state and the optional, measurement-gated core-parking candidate.
//! Uses PowrProf directly (no `powercfg` shell-out) so parsing is locale-free
//! and every failure leaves the setting untouched.

use windows::core::GUID;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, PowerGetActiveScheme, PowerReadACValueIndex, PowerSetActiveScheme,
    PowerWriteACValueIndex, SYSTEM_POWER_STATUS,
};

/// `SUB_PROCESSOR` subgroup.
const SUB_PROCESSOR: GUID = GUID::from_u128(0x54533251_82be_4824_96c1_47b60b740d00);
/// `CPMINCORES`: minimum unparked cores (percentage).
const CPMINCORES: GUID = GUID::from_u128(0x0cc5b647_c1df_4637_891a_dec35c318583);

/// Reads the current AC line status. Unknown is treated as "not on AC".
pub fn on_ac_power() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.ACLineStatus == 1
}

struct SchemeGuard(*mut GUID);
impl Drop for SchemeGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0 as *mut std::ffi::c_void)));
            }
        }
    }
}

fn active_scheme() -> Result<SchemeGuard, String> {
    let mut scheme: *mut GUID = std::ptr::null_mut();
    let status = unsafe { PowerGetActiveScheme(None, &mut scheme) };
    if status.is_err() || scheme.is_null() {
        return Err(format!("PowerGetActiveScheme failed: {status:?}"));
    }
    Ok(SchemeGuard(scheme))
}

/// Reads the AC `CPMINCORES` index. `None` means the value is not exposed.
pub fn read_core_parking_ac() -> Result<Option<u32>, String> {
    let scheme = active_scheme()?;
    let mut value = 0u32;
    let status = unsafe {
        PowerReadACValueIndex(
            None,
            Some(scheme.0 as *const GUID),
            Some(&SUB_PROCESSOR),
            Some(&CPMINCORES),
            &mut value,
        )
    };
    if status.is_err() {
        return Err(format!(
            "PowerReadACValueIndex(CPMINCORES) failed: {status:?}"
        ));
    }
    Ok(Some(value))
}

/// Writes the AC `CPMINCORES` index and activates the current scheme. Returns
/// the previous value so the caller can journal it before the mutation.
pub fn write_core_parking_ac(value: u32) -> Result<Option<u32>, String> {
    let original = read_core_parking_ac()?;
    let scheme = active_scheme()?;
    let status = unsafe {
        PowerWriteACValueIndex(
            None,
            scheme.0 as *const GUID,
            Some(&SUB_PROCESSOR),
            Some(&CPMINCORES),
            value,
        )
    };
    if status.is_err() {
        return Err(format!(
            "PowerWriteACValueIndex(CPMINCORES) failed: {status:?}"
        ));
    }
    let status = unsafe { PowerSetActiveScheme(None, Some(scheme.0 as *const GUID)) };
    if status.is_err() {
        return Err(format!("PowerSetActiveScheme failed: {status:?}"));
    }
    Ok(original)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_guids_match_documented_values() {
        assert_eq!(
            format!("{:?}", SUB_PROCESSOR),
            "54533251-82BE-4824-96C1-47B60B740D00"
        );
        assert_eq!(
            format!("{:?}", CPMINCORES),
            "0CC5B647-C1DF-4637-891A-DEC35C318583"
        );
    }
}
