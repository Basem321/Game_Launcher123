//! Client identity verification for the service/events pipes (BUG-012).

use radial_core::guard::ProtectedList;
use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// Main service pipe clients: agent, CLI, and (if ever connected
/// directly) the launcher UI binary.
pub(crate) fn verify_client_exe(pid: u32, install_dir: &str) -> Result<(), String> {
    verify_client_exe_named(
        pid,
        install_dir,
        &["guard-agent.exe", "guard-cli.exe", "launcher-ui.exe"],
    )
}

/// The client's image must live under the install directory AND carry
/// an allowlisted name. An empty/root install_dir is rejected outright
/// — prefix-matching "/" would admit every process. The PID-to-handle
/// binding pins the process for the query; the residual PID-reuse
/// window before `OpenProcess` can only verify some other
/// already-installed allowlisted binary.
pub(crate) fn verify_client_exe_named(
    pid: u32,
    install_dir: &str,
    allowed_names: &[&str],
) -> Result<(), String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| format!("cannot inspect client PID {pid}: {e}"))?;
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    ok.map_err(|e| format!("QueryFullProcessImageNameW failed: {e}"))?;

    let client_path =
        ProtectedList::normalize_path(&String::from_utf16_lossy(&buf[..len as usize]));
    if !client_path_allowed(&client_path, install_dir, allowed_names) {
        return Err(
            "client executable is outside the installed RadialGuard directory or not an allowed client binary"
                .into(),
        );
    }
    Ok(())
}

/// Pure prefix + basename check behind `verify_client_exe_named`.
pub(crate) fn client_path_allowed(
    client_path: &str,
    install_dir: &str,
    allowed_names: &[&str],
) -> bool {
    let allowed_owned = ProtectedList::normalize_path(install_dir);
    let allowed_dir = allowed_owned.trim_end_matches('/');
    if allowed_dir.is_empty()
        || allowed_dir == "/"
        || allowed_dir.len() <= 2 && allowed_dir.ends_with(':')
    {
        return false;
    }
    if !client_path.starts_with(&format!("{allowed_dir}/")) {
        return false;
    }
    let file_name = client_path.rsplit('/').next().unwrap_or(client_path);
    allowed_names
        .iter()
        .any(|name| file_name.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::client_path_allowed;

    #[test]
    fn client_path_allowlist_rejects_root_empty_and_unknown_binaries() {
        let names = &["guard-agent.exe", "guard-cli.exe"];
        assert!(client_path_allowed(
            "c:/program files/radialguard/guard-agent.exe",
            r"C:\Program Files\RadialGuard",
            names
        ));
        assert!(!client_path_allowed(
            "c:/program files/radialguardeval/guard-agent.exe",
            r"C:\Program Files\RadialGuard",
            names
        ));
        assert!(!client_path_allowed(
            "c:/program files/radialguard/evil.exe",
            r"C:\Program Files\RadialGuard",
            names
        ));
        assert!(!client_path_allowed(
            "c:/windows/system32/evil.exe",
            "",
            names
        ));
        assert!(!client_path_allowed(
            "c:/windows/system32/guard-agent.exe",
            "C:\\",
            names
        ));
        assert!(!client_path_allowed(
            "c:/windows/system32/guard-agent.exe",
            "/",
            names
        ));
    }
}
