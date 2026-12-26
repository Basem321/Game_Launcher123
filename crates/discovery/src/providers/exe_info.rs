//! Read-only Windows PE `ProductName` lookup and short-name title derivation.

use radial_core::naming::derive_title_from_folder;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

#[link(name = "version")]
extern "system" {
    fn GetFileVersionInfoSizeW(file_name: *const u16, handle: *mut u32) -> u32;
    fn GetFileVersionInfoW(file_name: *const u16, handle: u32, len: u32, data: *mut u8) -> i32;
    fn VerQueryValueW(
        block: *const u8,
        sub_block: *const u16,
        buffer: *mut *const u8,
        len: *mut u32,
    ) -> i32;
}

fn wide_z(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn read_product_name_value(buf: &[u8], sub_block: &str) -> Option<String> {
    let sub = wide_z(sub_block);
    let mut ptr: *const u8 = std::ptr::null();
    let mut len: u32 = 0;
    let ok = unsafe { VerQueryValueW(buf.as_ptr(), sub.as_ptr(), &mut ptr, &mut len) };
    if ok == 0 || ptr.is_null() || len == 0 {
        return None;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr as *const u16, len as usize) };
    let end = slice.iter().position(|c| *c == 0).unwrap_or(slice.len());
    let text = String::from_utf16_lossy(&slice[..end]).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Read the `ProductName` string from an executable's version resource.
pub(super) fn exe_product_name(exe_path: &Path) -> Option<String> {
    if !exe_path.is_file() {
        return None;
    }
    let path_w: Vec<u16> = exe_path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut handle = 0u32;
    let size = unsafe { GetFileVersionInfoSizeW(path_w.as_ptr(), &mut handle) };
    if size == 0 || size > 4 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    if unsafe { GetFileVersionInfoW(path_w.as_ptr(), 0, size, buf.as_mut_ptr()) } == 0 {
        return None;
    }
    // Check translation table first, then common US English / neutral codepages.
    let mut trans_ptr: *const u8 = std::ptr::null();
    let mut trans_len: u32 = 0;
    let trans_key = wide_z(r"\VarFileInfo\Translation");
    if unsafe {
        VerQueryValueW(
            buf.as_ptr(),
            trans_key.as_ptr(),
            &mut trans_ptr,
            &mut trans_len,
        )
    } != 0
        && !trans_ptr.is_null()
        && trans_len >= 4
    {
        let words = unsafe { std::slice::from_raw_parts(trans_ptr as *const u16, 2) };
        let key = format!(
            r"\StringFileInfo\{:04x}{:04x}\ProductName",
            words[0], words[1]
        );
        if let Some(name) = read_product_name_value(&buf, &key) {
            return Some(name);
        }
    }
    for sub in [
        r"\StringFileInfo\040904B0\ProductName",
        r"\StringFileInfo\040904E4\ProductName",
        r"\StringFileInfo\000004B0\ProductName",
    ] {
        if let Some(name) = read_product_name_value(&buf, sub) {
            return Some(name);
        }
    }
    None
}

/// Prefer a cleaned install-folder / exe `ProductName` title when `name` is
/// a short executable or shortcut abbreviation.
pub(super) fn refine_short_name(name: &str, install_dir: &str, exe_path: &str) -> String {
    let prod = (!exe_path.starts_with("\\\\"))
        .then(|| exe_product_name(Path::new(exe_path)))
        .flatten();
    derive_title_from_folder(name, install_dir, exe_path, prod.as_deref())
        .unwrap_or_else(|| name.to_owned())
}
