//! Current-user SID lookup for pipe SDDL construction.

use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub fn current_user_sid() -> Result<String, String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|e| format!("cannot open current user token: {e}"))?;
    let result = (|| {
        let mut bytes = 0u32;
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut bytes) };
        if bytes == 0 {
            return Err("cannot size current user token information".to_string());
        }
        let words = bytes.div_ceil(std::mem::size_of::<usize>() as u32) as usize;
        let mut buffer = vec![0usize; words];
        unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                Some(buffer.as_mut_ptr().cast()),
                bytes,
                &mut bytes,
            )
        }
        .map_err(|e| format!("cannot read current user token information: {e}"))?;
        let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
        let mut sid_text = PWSTR::null();
        unsafe { ConvertSidToStringSidW(user.User.Sid, &mut sid_text) }
            .map_err(|e| format!("cannot format current user SID: {e}"))?;
        let sid_result = unsafe {
            let mut length = 0usize;
            while *sid_text.0.add(length) != 0 {
                length += 1;
            }
            String::from_utf16(std::slice::from_raw_parts(sid_text.0, length))
                .map_err(|e| format!("invalid current user SID text: {e}"))
        };
        unsafe {
            let _ = LocalFree(Some(HLOCAL(sid_text.0 as _)));
        }
        sid_result
    })();
    unsafe {
        let _ = CloseHandle(token);
    }
    result
}
