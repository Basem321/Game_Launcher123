//! Optional Win32 tray icon and global hotkey for Tauri launcher UI (N-04).
//! Gated behind `features.tray_single_instance` / `features.hotkey_search`.

use crate::agent_bridge::send_to_agent;
use crate::features::FeaturesConfig;
use crate::tray_icon::app_icon;
use radial_ipc::{Request, Response};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;
use tauri::Manager;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, PostQuitMessage, PostThreadMessageW, RegisterClassW,
    SetForegroundWindow, TrackPopupMenu, TranslateMessage, CW_USEDEFAULT, MF_SEPARATOR, MF_STRING,
    MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_LBUTTONUP,
    WM_QUIT, WM_RBUTTONUP, WNDCLASSW,
};

const WM_TRAY: u32 = WM_APP + 1;
const ID_OPEN: usize = 1001;
const ID_GUARD_OFF: usize = 1002;
const ID_EXIT: usize = 1003;
const HOTKEY_ID: i32 = 1;

static APP_HANDLE: OnceLock<tauri::AppHandle> = OnceLock::new();
static TRAY_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static EXITING: AtomicBool = AtomicBool::new(false);

pub fn init(app: &tauri::AppHandle, features: &FeaturesConfig) {
    if !features.tray_single_instance && !features.hotkey_search {
        return;
    }
    let _ = APP_HANDLE.set(app.clone());
    let enable_tray = features.tray_single_instance;
    let hotkey = features
        .hotkey_search
        .then(|| parse_hotkey(features.global_hotkey.as_deref().unwrap_or("Ctrl+Alt+R")))
        .flatten();

    std::thread::spawn(move || unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class_name = w!("RadialLauncherUiTrayClass");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        // BUG-098: only tolerate the already-registered class error.
        if RegisterClassW(&wc) == 0 && windows::Win32::Foundation::GetLastError().0 != 1410
        // ERROR_CLASS_ALREADY_EXISTS
        {
            return;
        }
        let Ok(hwnd) = CreateWindowExW(
            Default::default(),
            class_name,
            w!("RadialLauncherTray"),
            Default::default(),
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            None,
        ) else {
            return;
        };

        TRAY_THREAD_ID.store(GetCurrentThreadId(), Ordering::Relaxed);
        if enable_tray {
            add_tray_icon(hwnd);
        }
        if let Some((mods, vk)) = hotkey {
            // BUG-097: MOD_NOREPEAT (no key-repeat spam) and surface
            // registration failure instead of discarding it silently.
            if let Err(error) = RegisterHotKey(Some(hwnd), HOTKEY_ID, mods | MOD_NOREPEAT, vk) {
                eprintln!("Radial Launcher: global hotkey registration failed: {error}");
            }
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if hotkey.is_some() {
            let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
        }
        if enable_tray {
            remove_tray_icon(hwnd);
        }
        // BUG-098: the tray thread only ends via its own Exit command
        // (PostQuitMessage) — exit the app AFTER tray cleanup ran,
        // instead of app.exit() racing it from inside the handler.
        if let Some(app) = APP_HANDLE.get() {
            app.exit(0);
        }
    });
}

pub fn parse_hotkey(spec: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = HOT_KEY_MODIFIERS(0);
    let mut key: Option<u32> = None;
    for part in spec.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "space" => key = Some(0x20),
            single if single.len() == 1 => {
                let ch = single.chars().next()?.to_ascii_uppercase();
                if ch.is_ascii_alphanumeric() {
                    key = Some(ch as u32);
                }
            }
            _ => return None,
        }
    }
    // BUG-097: bare keys (no modifiers) are refused — a configured
    // "R" or "Space" must never hijack that key system-wide.
    if mods.0 == 0 {
        return None;
    }
    key.map(|vk| (mods, vk))
}

fn show_main_window() {
    if let Some(app) = APP_HANDLE.get() {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
        }
    }
}

fn exit_with_clean_guard() {
    // Best-effort shutdown sound; process exit may truncate it.
    // NOTE: no app.exit() here (BUG-098) — the tray thread exits the
    // app after its cleanup once PostQuitMessage ends the loop.
    let _ = crate::audio::play_event("application_shutdown");
    if let Ok(Response::Status { active: true, .. }) = send_to_agent(Request::Status) {
        let _ = send_to_agent(Request::Off);
    }
}

/// Pipe calls can retry for up to 30s while an agent boots; never run them
/// inside the tray WndProc or the message loop (and menu) freezes.
fn spawn_guard_request(request: Request) {
    std::thread::spawn(move || {
        let _ = send_to_agent(request);
    });
}

fn spawn_exit_with_clean_guard() {
    if EXITING.swap(true, Ordering::SeqCst) {
        return;
    }
    let thread_id = TRAY_THREAD_ID.load(Ordering::Relaxed);
    std::thread::spawn(move || {
        exit_with_clean_guard();
        unsafe {
            let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    });
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HOTKEY if wparam.0 as i32 == HOTKEY_ID => {
            show_main_window();
            LRESULT(0)
        }
        WM_TRAY => {
            let event = (lparam.0 & 0xffff) as u32;
            if event == WM_LBUTTONUP {
                show_main_window();
            } else if event == WM_RBUTTONUP {
                show_context_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xffff {
                ID_OPEN => show_main_window(),
                ID_GUARD_OFF => spawn_guard_request(Request::Off),
                ID_EXIT => spawn_exit_with_clean_guard(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_context_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let _ = AppendMenuW(menu, MF_STRING, ID_OPEN, w!("Open Radial Launcher"));
    let _ = AppendMenuW(menu, MF_STRING, ID_GUARD_OFF, w!("Stop Game Guard"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, w!("Exit"));
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        None,
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);
}

unsafe fn add_tray_icon(hwnd: HWND) {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: app_icon(),
        ..Default::default()
    };
    let tip: Vec<u16> = "Radial Launcher".encode_utf16().collect();
    let len = tip.len().min(data.szTip.len() - 1);
    data.szTip[..len].copy_from_slice(&tip[..len]);
    let _ = Shell_NotifyIconW(NIM_ADD, &data);
}

unsafe fn remove_tray_icon(hwnd: HWND) {
    let data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_DELETE, &data);
}

#[cfg(test)]
mod tests {
    use super::parse_hotkey;
    use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL};

    #[test]
    fn parses_configurable_global_hotkey_strings() {
        assert_eq!(
            parse_hotkey("Ctrl+Alt+R"),
            Some((MOD_CONTROL | MOD_ALT, b'R' as u32))
        );
        assert_eq!(parse_hotkey("Alt+Space"), Some((MOD_ALT, 0x20)));
        assert_eq!(parse_hotkey("Invalid+KeyName"), None);
        // BUG-097: bare keys without modifiers are refused.
        assert_eq!(parse_hotkey("R"), None);
        assert_eq!(parse_hotkey("Space"), None);
    }
}
