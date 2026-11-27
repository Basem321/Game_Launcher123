//! Spike 07: Named Pipe with SDDL DACL + GetNamedPipeClientProcessId.
//! Test A: Explicit SDDL allowing only SYSTEM + current user SID -> connects & verifies PID.
//! Test B: Explicit SDDL allowing only SYSTEM (different principal) -> Access Denied.
//! Test C: Explicit empty DACL ("D:") -> Access Denied (note: NULL DACL allows all!).

use std::ffi::c_void;
use std::thread;
use std::time::Duration;
use windows::core::{Error, HRESULT, PCWSTR, PWSTR, Result};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_NONE,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId,
    PIPE_READMODE_MESSAGE, PIPE_TYPE_MESSAGE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcessToken,
};

const PIPE_USER: &str = r"\\.\pipe\RadialGuardSpikeUser";
const PIPE_OTHER: &str = r"\\.\pipe\RadialGuardSpikeOther";
const PIPE_EMPTY: &str = r"\\.\pipe\RadialGuardSpikeEmpty";

fn main() {
    println!("=== Spike 07: Named Pipe SDDL DACL + Client PID ===\n");

    let sid = match current_user_sid_string() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to query current user SID: {e}");
            std::process::exit(1);
        }
    };
    println!("Current user SID retrieved (length {} chars)\n", sid.len());

    let user_sddl = format!("D:(A;;GA;;;SY)(A;;GA;;;{sid})");
    test_allowed(PIPE_USER, &user_sddl);
    println!();
    test_denied("[Test B] Pipe allowing only SYSTEM (S-1-5-18)", PIPE_OTHER, "D:(A;;GA;;;SY)");
    println!();
    test_denied("[Test C] Pipe with empty DACL (D:)", PIPE_EMPTY, "D:");
    println!("\nSpike 07 completed.");
}

fn test_allowed(pipe_name: &str, sddl: &str) {
    println!("[Test A] Pipe with SDDL allowing SYSTEM + current user SID");
    let sddl_owned = sddl.to_string();
    let name_owned = pipe_name.to_string();

    let server = thread::spawn(move || -> Result<u32> {
        let pipe = create_pipe_with_sddl(&name_owned, &sddl_owned)?;
        println!("  Server: pipe created with explicit SID DACL");
        unsafe { ConnectNamedPipe(pipe, None)? };
        let mut client_pid: u32 = 0;
        unsafe { GetNamedPipeClientProcessId(pipe, &mut client_pid)? };
        println!("  Server: GetNamedPipeClientProcessId = {client_pid}");
        unsafe { CloseHandle(pipe)? };
        Ok(client_pid)
    });

    thread::sleep(Duration::from_millis(250));
    let my_pid = unsafe { GetCurrentProcessId() };
    println!("  Client: my PID = {my_pid}");

    match connect_client(pipe_name) {
        Ok(h) => {
            println!("  Client: connected (OK)");
            unsafe { let _ = CloseHandle(h); }
        }
        Err(e) => println!("  Client: connect FAILED: {e} (FAIL)"),
    }

    match server.join().unwrap() {
        Ok(pid) if pid == my_pid => println!("  PID match: {pid} == {my_pid} (OK)"),
        Ok(pid) => println!("  PID mismatch: {pid} != {my_pid} (FAIL)"),
        Err(e) => println!("  Server error: {e} (FAIL)"),
    }
}

fn test_denied(label: &str, pipe_name: &str, sddl: &str) {
    println!("{label}");
    let sddl_owned = sddl.to_string();
    let name_owned = pipe_name.to_string();

    let server = thread::spawn(move || -> Result<()> {
        let pipe = create_pipe_with_sddl(&name_owned, &sddl_owned)?;
        println!("  Server: pipe created");
        thread::sleep(Duration::from_secs(1));
        unsafe { CloseHandle(pipe)? };
        Ok(())
    });

    thread::sleep(Duration::from_millis(250));
    match connect_client(pipe_name) {
        Ok(h) => {
            println!("  Client: connected unexpectedly (FAIL)");
            unsafe { let _ = CloseHandle(h); }
        }
        Err(e) => println!("  Client: rejected as expected -> {e} (OK)"),
    }

    if let Err(e) = server.join().unwrap() {
        println!("  Server error: {e} (FAIL)");
    }
}

fn create_pipe_with_sddl(name: &str, sddl: &str) -> Result<HANDLE> {
    let sddl_w: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
    let mut psd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl_w.as_ptr()),
            SDDL_REVISION_1,
            &mut psd,
            None,
        )?;
    }

    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: psd.0,
        bInheritHandle: false.into(),
    };

    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(wide.as_ptr()),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT,
            1,
            1024,
            1024,
            0,
            Some(&sa as *const _),
        )
    };
    unsafe { let _ = LocalFree(Some(HLOCAL(psd.0))); }

    if handle == INVALID_HANDLE_VALUE {
        Err(Error::from_hresult(HRESULT::from_thread()))
    } else {
        Ok(handle)
    }
}

fn connect_client(name: &str) -> Result<HANDLE> {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }
}

fn current_user_sid_string() -> Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let mut needed: u32 = 0;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
        let mut buf = vec![0u8; needed as usize];
        let res = GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut c_void),
            needed,
            &mut needed,
        );
        let _ = CloseHandle(token);
        res?;

        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut str_ptr = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut str_ptr)?;
        let s = str_ptr.to_string().map_err(|_| Error::from_hresult(HRESULT(-1)))?;
        let _ = LocalFree(Some(HLOCAL(str_ptr.0 as *mut c_void)));
        Ok(s)
    }
}
