//! Read-only Windows ShellLink target lookup through `IShellLinkW::GetPath`.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows::core::{Interface, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH};

pub(super) fn target(shortcut: &Path) -> Option<PathBuf> {
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if initialized.is_err() {
        return None;
    }
    let result = unsafe { read_target(shortcut) };
    unsafe {
        CoUninitialize();
    }
    result
}

unsafe fn read_target(shortcut: &Path) -> Option<PathBuf> {
    let wide: Vec<u16> = OsStr::new(shortcut).encode_wide().chain(Some(0)).collect();
    let link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()? };
    let persist: IPersistFile = link.cast().ok()?;
    unsafe { persist.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()? };

    let mut buffer = [0u16; 32_768];
    unsafe {
        link.GetPath(&mut buffer, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?
    };
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    let value = String::from_utf16_lossy(&buffer[..end]);
    (!value.trim().is_empty()).then(|| PathBuf::from(value))
}
