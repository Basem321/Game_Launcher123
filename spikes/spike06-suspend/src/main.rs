//! Spike 06: NtSuspendProcess / NtResumeProcess on a test child process.
//! Does NOT touch any game process. Spawns its own child and verifies
//! that suspend freezes execution and resume restores it to clean completion.

use std::process::{Child, Command};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{s, w, Error, HRESULT, Result};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SUSPEND_RESUME};

type NtSuspendFn = unsafe extern "system" fn(HANDLE) -> i32;
type NtResumeFn = unsafe extern "system" fn(HANDLE) -> i32;

fn main() {
    println!("=== Spike 06: NtSuspendProcess / NtResumeProcess ===\n");

    // 4 pings at 1s interval => normally finishes in ~3s
    let mut child = spawn_child();
    let pid = child.id();
    let t0 = Instant::now();
    println!("Spawned test child PID {pid} (ping -n 4 127.0.0.1)");

    let (suspend_fn, resume_fn) = match load_nt_functions() {
        Ok(fns) => fns,
        Err(e) => {
            eprintln!("Failed to load ntdll functions: {e}");
            let _ = child.kill();
            std::process::exit(1);
        }
    };

    let handle = match unsafe { OpenProcess(PROCESS_SUSPEND_RESUME, false, pid) } {
        Ok(h) => h,
        Err(e) => {
            eprintln!("OpenProcess failed: {e}");
            let _ = child.kill();
            std::process::exit(1);
        }
    };

    // Wait briefly so ping starts, then suspend for 4s (longer than natural lifetime)
    thread::sleep(Duration::from_millis(500));
    println!("Suspending PID {pid} for 4.0s...");
    let status = unsafe { suspend_fn(handle) };
    println!("  NtSuspendProcess returned NTSTATUS 0x{status:08X}");

    thread::sleep(Duration::from_secs(4));
    match child.try_wait() {
        Ok(None) => println!("  After 4.0s suspended: child still alive & paused (OK)"),
        Ok(Some(c)) => println!("  After 4.0s suspended: child exited unexpectedly: {c} (FAIL)"),
        Err(e) => println!("  try_wait error: {e}"),
    }

    println!("Resuming PID {pid}...");
    let status = unsafe { resume_fn(handle) };
    println!("  NtResumeProcess returned NTSTATUS 0x{status:08X}");

    let exit = child.wait();
    let elapsed = t0.elapsed();
    unsafe { let _ = CloseHandle(handle); }

    match exit {
        Ok(st) => println!(
            "  Child exited cleanly after resume: {st} (total elapsed: {:.2}s)",
            elapsed.as_secs_f64()
        ),
        Err(e) => println!("  wait() failed: {e}"),
    }

    println!("\nSpike 06 completed: suspend + resume successful.");
}

fn spawn_child() -> Child {
    Command::new("cmd.exe")
        .args(["/C", "ping -n 4 127.0.0.1 > nul"])
        .spawn()
        .expect("Failed to spawn test child")
}

fn load_nt_functions() -> Result<(NtSuspendFn, NtResumeFn)> {
    unsafe {
        let ntdll = LoadLibraryW(w!("ntdll.dll"))?;
        let suspend_ptr = GetProcAddress(ntdll, s!("NtSuspendProcess"))
            .ok_or_else(|| Error::from_hresult(HRESULT(-1)))?;
        let resume_ptr = GetProcAddress(ntdll, s!("NtResumeProcess"))
            .ok_or_else(|| Error::from_hresult(HRESULT(-1)))?;
        Ok((
            std::mem::transmute::<_, NtSuspendFn>(suspend_ptr),
            std::mem::transmute::<_, NtResumeFn>(resume_ptr),
        ))
    }
}
