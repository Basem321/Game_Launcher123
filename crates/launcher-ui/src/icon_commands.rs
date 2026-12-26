use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

static ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

#[tauri::command]
pub async fn get_game_icon(path: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || get_game_icon_sync(&path))
        .await
        .map_err(|err| err.to_string())
}

fn get_game_icon_sync(path: &str) -> Option<String> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    // BUG-087-class confinement: an icon path may only read inside
    // backend-trusted roots (record install/exe folders, the app
    // data dir, Documents\Game Groups). Compromised frontend JS
    // cannot exfiltrate arbitrary image files or probe arbitrary
    // executables' icons.
    let allowed = Path::new(path).canonicalize().is_ok_and(|canonical| {
        crate::library_commands::trusted_launch::path_within_roots(
            &canonical,
            &crate::library_commands::trusted_launch::trusted_roots_cached(),
        )
    });
    if !allowed {
        return None;
    }
    let key = path.to_lowercase();
    let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(icons) = cache.lock() {
        if let Some(icon) = icons.get(&key) {
            return icon.clone();
        }
    }

    let icon =
        load_icon(path).map(|(mime, bytes)| format!("data:{mime};base64,{}", BASE64.encode(bytes)));
    if let Ok(mut icons) = cache.lock() {
        // BUG-100: bound the forever-cache (arbitrary eviction keeps
        // memory flat on huge libraries; entries are re-derivable).
        while icons.len() >= 256 {
            let oldest = icons.keys().next().cloned();
            match oldest {
                Some(oldest) => {
                    icons.remove(&oldest);
                }
                None => break,
            }
        }
        icons.insert(key, icon.clone());
    }
    icon
}

/// Backend-only helper for tier 6 posters: exe icon as valid PNG bytes.
pub(crate) fn icon_png_bytes_for_path(path: &str) -> Option<Vec<u8>> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    if let Some((_, bytes)) = load_icon(path) {
        if let Some(png) = reencode_png(&bytes) {
            return Some(png);
        }
    }
    extract_shell_icon(path)
}

fn reencode_png(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(bytes.to_vec());
    }
    let img = image::load_from_memory(bytes).ok()?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

fn load_icon(path: &str) -> Option<(&'static str, Vec<u8>)> {
    let extension = Path::new(path)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mime = raster_icon_mime(&extension);
    if let Some(mime) = mime {
        // BUG-100: refuse oversized image files before allocating.
        const MAX_ICON_BYTES: u64 = 10 * 1024 * 1024;
        if std::fs::metadata(path).is_ok_and(|m| m.len() <= MAX_ICON_BYTES) {
            if let Ok(bytes) = std::fs::read(path) {
                return Some((mime, bytes));
            }
        }
    }
    extract_shell_icon(path).map(|bytes| ("image/png", bytes))
}

fn raster_icon_mime(extension: &str) -> Option<&'static str> {
    match extension {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        _ => None,
    }
}

#[cfg(windows)]
fn extract_shell_icon(path: &str) -> Option<Vec<u8>> {
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO,
    };

    fn encode_icon(hicon: HICON) -> Option<Vec<u8>> {
        let mut icon_info = ICONINFO::default();
        unsafe { GetIconInfo(hicon, &mut icon_info).ok()? };
        struct OwnedIconBitmaps(ICONINFO);
        impl Drop for OwnedIconBitmaps {
            fn drop(&mut self) {
                unsafe {
                    if !self.0.hbmColor.is_invalid() {
                        let _ = DeleteObject(self.0.hbmColor.into());
                    }
                    if !self.0.hbmMask.is_invalid() {
                        let _ = DeleteObject(self.0.hbmMask.into());
                    }
                }
            }
        }
        let _owned_bitmaps = OwnedIconBitmaps(icon_info);
        if icon_info.hbmColor.is_invalid() {
            return None;
        }

        let mut bitmap = BITMAP::default();
        let copied = unsafe {
            GetObjectW(
                HGDIOBJ::from(icon_info.hbmColor),
                size_of::<BITMAP>() as i32,
                Some((&mut bitmap as *mut BITMAP).cast()),
            )
        };
        let width = bitmap.bmWidth;
        let height = bitmap.bmHeight.abs();
        if copied <= 0 || width <= 0 || height <= 0 || width > 512 || height > 512 {
            return None;
        }

        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; width as usize * height as usize * 4];
        let dc = unsafe { GetDC(None) };
        if dc.is_invalid() {
            return None;
        }
        let rows = unsafe {
            GetDIBits(
                dc,
                icon_info.hbmColor,
                0,
                height as u32,
                Some(bgra.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            )
        };
        unsafe { ReleaseDC(None, dc) };
        if rows <= 0 {
            return None;
        }

        let mut rgba = Vec::with_capacity(bgra.len());
        let pixels = bgra.as_chunks::<4>().0;
        let has_alpha = pixels.iter().any(|pixel| pixel[3] != 0);
        for pixel in pixels {
            rgba.push(pixel[2]);
            rgba.push(pixel[1]);
            rgba.push(pixel[0]);
            rgba.push(if has_alpha { pixel[3] } else { 255 });
        }
        let mut png = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png, width as u32, height as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().ok()?;
            writer.write_image_data(&rgba).ok()?;
        }
        Some(png)
    }

    let wide = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let is_shortcut = Path::new(path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("lnk"));

    // Preserve the high-resolution executable icon, matching the established shell helper behavior.
    if !is_shortcut && wide.len() <= 260 {
        let mut fixed_path = [0u16; 260];
        fixed_path[..wide.len()].copy_from_slice(&wide);
        let mut icons = [HICON::default()];
        let count =
            unsafe { PrivateExtractIconsW(&fixed_path, 0, 256, 256, Some(&mut icons), None, 0) };
        if count > 0 && !icons[0].is_invalid() {
            let result = encode_icon(icons[0]);
            unsafe {
                let _ = DestroyIcon(icons[0]);
            }
            if result.is_some() {
                return result;
            }
        }
    }

    // Shell lookup covers shortcuts, folders, URLs, and unusual file types.
    let mut file_info = SHFILEINFOW::default();
    let found = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            Default::default(),
            Some(&mut file_info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if found == 0 || file_info.hIcon.is_invalid() {
        return None;
    }
    let result = encode_icon(file_info.hIcon);
    unsafe {
        let _ = DestroyIcon(file_info.hIcon);
    }
    result
}

#[cfg(not(windows))]
fn extract_shell_icon(_path: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_raster_icon_extension_is_preserved() {
        assert_eq!(raster_icon_mime("png"), Some("image/png"));
        assert_eq!(raster_icon_mime("jpg"), Some("image/jpeg"));
        assert_eq!(raster_icon_mime("jpeg"), Some("image/jpeg"));
        assert_eq!(raster_icon_mime("gif"), Some("image/gif"));
        assert_eq!(raster_icon_mime("bmp"), Some("image/bmp"));
        assert_eq!(raster_icon_mime("ico"), Some("image/x-icon"));
        assert_eq!(raster_icon_mime("exe"), None);
    }
}
