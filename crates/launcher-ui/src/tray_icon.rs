//! Loads the application icon embedded in `launcher-ui.exe` (resource id
//! 32512). Kept separate from the tray/message-loop code for the 300-line
//! source-file budget.

use windows::core::PCWSTR;
use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, LoadIconW, LoadImageW, HICON, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR,
    LR_SHARED, SM_CXSMICON, SM_CYSMICON,
};

const APP_ICON_RESOURCE_ID: usize = 32512;

/// Falls back to the stock application icon only if the embedded resource
/// is unavailable, so the tray never shows an empty bitmap.
pub fn app_icon() -> HICON {
    unsafe {
        let Ok(hmodule) = GetModuleHandleW(None) else {
            return LoadIconW(None, IDI_APPLICATION).unwrap_or_default();
        };
        let hinst: HINSTANCE = hmodule.into();
        let resource = PCWSTR(APP_ICON_RESOURCE_ID as *const u16);
        let cx = GetSystemMetrics(SM_CXSMICON).max(16);
        let cy = GetSystemMetrics(SM_CYSMICON).max(16);
        LoadImageW(
            Some(hinst),
            resource,
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR | LR_SHARED,
        )
        .map(|handle| HICON(handle.0))
        .or_else(|_| LoadIconW(Some(hinst), resource))
        .unwrap_or_else(|_| LoadIconW(None, IDI_APPLICATION).unwrap_or_default())
    }
}
