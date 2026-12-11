//! NetQoS `ActiveStore` actuator via native WMI COM (`MSFT_NetQosPolicySettingData`).
//! Applies immediately without `gpupdate` even on Windows 11 Home (verified in M0).

use windows::core::{w, BSTR, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{VARIANT, VT_BSTR};
use windows::Win32::System::Wmi::{
    IWbemContext, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_CREATE_OR_UPDATE,
    WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE,
};

struct ComGuard;
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

/// Creates or updates a NetQoS throttle policy in `ActiveStore` (`kbps * 1000` bits/sec).
pub fn apply_throttle(policy_name: &str, app_exe: &str, kbps: u32) -> Result<(), String> {
    apply_policy(policy_name, app_exe, Some(kbps), None, false)
}

/// Adaptive policy: optional upload throttle and/or DSCP marking. The policy
/// name is always `RadialGuard-adaptive-*` and is journaled before this call.
/// `tcp_only` adds `IPProtocolMatchCondition=TCP` so a launcher's game UDP is
/// never throttled.
pub fn apply_adaptive_policy(
    policy_name: &str,
    app_exe: &str,
    kbps: Option<u32>,
    dscp: Option<u8>,
    tcp_only: bool,
) -> Result<(), String> {
    apply_policy(policy_name, app_exe, kbps, dscp, tcp_only)
}

fn apply_policy(
    policy_name: &str,
    app_exe: &str,
    kbps: Option<u32>,
    dscp: Option<u8>,
    tcp_only: bool,
) -> Result<(), String> {
    let (_com, svc, ctx) = connect_standard_cimv2()?;
    let class_name = BSTR::from("MSFT_NetQosPolicySettingData");
    let mut class_obj = None;
    unsafe {
        svc.GetObject(
            &class_name,
            Default::default(),
            &ctx,
            Some(&mut class_obj),
            None,
        )
    }
    .map_err(|e| format!("WMI GetObject failed: {e}"))?;
    let class_obj = class_obj.ok_or_else(|| String::from("MSFT_NetQosPolicySettingData null"))?;

    let instance = unsafe { class_obj.SpawnInstance(0) }
        .map_err(|e| format!("WMI SpawnInstance failed: {e}"))?;

    let v_name = VARIANT::from(BSTR::from(policy_name));
    let v_app = VARIANT::from(BSTR::from(app_exe));

    unsafe {
        instance
            .Put(w!("Name"), 0, &v_name, 0)
            .map_err(|e| format!("WMI Put(Name) failed: {e}"))?;
        instance
            .Put(w!("AppPathNameMatchCondition"), 0, &v_app, 0)
            .map_err(|e| format!("WMI Put(AppPath) failed: {e}"))?;
        if tcp_only {
            // IP protocol 1 = TCP in MSFT_NetQosPolicySettingData.
            let v_protocol = VARIANT::from(BSTR::from("1"));
            instance
                .Put(w!("IPProtocolMatchCondition"), 0, &v_protocol, 0)
                .map_err(|e| format!("WMI Put(IPProtocolMatchCondition) failed: {e}"))?;
        }
        if let Some(kbps) = kbps {
            // WMI CIM_UINT64 properties are supplied as BSTR decimal strings.
            let bits_per_sec = u64::from(kbps).saturating_mul(1000).to_string();
            let v_bps = VARIANT::from(BSTR::from(bits_per_sec));
            instance
                .Put(w!("ThrottleRateAction"), 0, &v_bps, 0)
                .map_err(|e| format!("WMI Put(ThrottleRateAction) failed: {e}"))?;
        }
        if let Some(dscp) = dscp {
            let v_dscp = VARIANT::from(BSTR::from(dscp.to_string()));
            instance
                .Put(w!("DSCPAction"), 0, &v_dscp, 0)
                .map_err(|e| format!("WMI Put(DSCPAction) failed: {e}"))?;
        }
        svc.PutInstance(
            &instance,
            WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_CREATE_OR_UPDATE.0),
            &ctx,
            None,
        )
        .map_err(|e| format!("WMI PutInstance({policy_name}) failed: {e}"))?;
    }
    Ok(())
}

/// Deletes any `ActiveStore` NetQoS policy whose `Name` matches `policy_name`.
pub fn remove_throttle(policy_name: &str) -> Result<(), String> {
    let (_com, svc, ctx) = connect_standard_cimv2()?;
    let escaped = policy_name.replace('\'', "''");
    let query = BSTR::from(format!(
        "SELECT __RELPATH FROM MSFT_NetQosPolicySettingData WHERE Name = '{escaped}'"
    ));
    let enumerator = unsafe {
        svc.ExecQuery(
            &BSTR::from("WQL"),
            &query,
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            &ctx,
        )
    }
    .map_err(|e| format!("WMI ExecQuery failed: {e}"))?;

    let mut objs = [const { None }; 8];
    let mut returned = 0u32;
    // BUG-007: bounded waits instead of WBEM_INFINITE — a stalled WMI
    // provider must surface as a retryable error, not hang rollback
    // (and the whole engine) forever. WBEM_S_TIMEDOUT is 0x0004_0004.
    const WBEM_S_TIMEDOUT: i32 = 0x0004_0004;
    let mut waited_ms = 0u32;
    loop {
        unsafe {
            let hr = enumerator.Next(5_000, &mut objs, &mut returned);
            if hr.is_err() {
                if hr.0 == WBEM_S_TIMEDOUT && waited_ms < 30_000 {
                    waited_ms += 5_000;
                    continue;
                }
                return Err(format!("WMI enumerator Next failed: {hr:?}"));
            }
            if returned == 0 {
                break;
            }
        }
        for slot in objs.iter_mut().take(returned as usize) {
            if let Some(obj) = slot.take() {
                let mut rel = VARIANT::default();
                unsafe { obj.Get(w!("__RELPATH"), 0, &mut rel, None, None) }
                    .map_err(|e| format!("WMI get policy __RELPATH failed: {e}"))?;
                if unsafe { rel.Anonymous.Anonymous.vt != VT_BSTR } {
                    return Err(String::from("WMI policy __RELPATH was not a string"));
                }
                let path: &BSTR = unsafe { &rel.Anonymous.Anonymous.Anonymous.bstrVal };
                unsafe { svc.DeleteInstance(path, WBEM_GENERIC_FLAG_TYPE(0), &ctx, None) }
                    .map_err(|e| format!("WMI DeleteInstance({path}) failed: {e}"))?;
            }
        }
        if returned < 8 {
            break;
        }
    }
    Ok(())
}

fn connect_standard_cimv2() -> Result<(ComGuard, IWbemServices, IWbemContext), String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr.is_err() {
            return Err(format!("CoInitializeEx failed: {hr:?}"));
        }
        let guard = ComGuard;

        // CLSID_WbemContext = {674B6698-EE92-11D0-AD71-00C04FD8FDFF}
        let clsid_ctx = windows::core::GUID::from_u128(0x674b6698_ee92_11d0_ad71_00c04fd8fdff);
        let ctx: IWbemContext = CoCreateInstance(&clsid_ctx, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("CoCreateInstance(IWbemContext) failed: {e}"))?;
        let v_store = VARIANT::from(BSTR::from("ActiveStore"));
        ctx.SetValue(w!("PolicyStore"), 0, &v_store)
            .map_err(|e| format!("IWbemContext::SetValue(PolicyStore) failed: {e}"))?;

        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("CoCreateInstance(WbemLocator) failed: {e}"))?;
        let svc = locator
            .ConnectServer(
                &BSTR::from(r"ROOT\StandardCimv2"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
            .map_err(|e| format!("WMI ConnectServer(StandardCimv2) failed: {e}"))?;

        CoSetProxyBlanket(
            &svc,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .map_err(|e| format!("CoSetProxyBlanket failed: {e}"))?;

        Ok((guard, svc, ctx))
    }
}
