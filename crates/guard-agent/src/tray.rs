//! Lightweight Win32 tray icon + global hotkey (`Ctrl+Alt+R`) for `guard-agent`.

mod actions;
mod launcher;
mod menu;
mod rollback;

pub(crate) use launcher::close_owned_launcher_ui;
use launcher::open_launcher;

use crate::detector::AgentStatus;
use crate::pipe_client::send_request;
use radial_ipc::{Request, Response};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::process::Child;
use std::sync::{Arc, Mutex, OnceLock};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, KillTimer, LoadIconW, MessageBoxW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer, TrackPopupMenu,
    TranslateMessage, CW_USEDEFAULT, IDI_SHIELD, IDI_WARNING, MB_ICONINFORMATION, MB_OK, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WINDOW_EX_STYLE, WM_APP,
    WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};

const WM_TRAY: u32 = WM_APP + 1;
const HOTKEY_OPEN_LAUNCHER: i32 = 1;
const CMD_STATUS: usize = 1001;
const CMD_ENABLE: usize = 1002;
const CMD_DISABLE: usize = 1003;
const CMD_DRY_RUN: usize = 1004;
const CMD_OPEN_LAUNCHER: usize = 1005;
const CMD_TELEMETRY: usize = 1007;
const CMD_EXIT: usize = 1006;
const CMD_RECOVER: usize = 1008;
const TIMER_STATUS_ICON: usize = 1;

type TrayCtx = (Arc<Mutex<AgentStatus>>, String);
static TRAY_STATE: OnceLock<Mutex<Option<TrayCtx>>> = OnceLock::new();

fn with_tray_state<R>(f: impl FnOnce(&TrayCtx) -> R) -> Option<R> {
    let cell = TRAY_STATE.get()?;
    let guard = cell.lock().ok()?;
    guard.as_ref().map(f)
}

pub fn run_tray(status: Arc<Mutex<AgentStatus>>, profile: String) -> Result<(), String> {
    unsafe {
        let cell = TRAY_STATE.get_or_init(|| Mutex::new(None));
        *cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((status, profile));
        rollback::refresh_status_from_service();
        let pending_at_start = with_tray_state(|(st, _)| {
            st.lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .rollback_pending
        })
        .unwrap_or(false);
        let hinst: HINSTANCE = GetModuleHandleW(None)
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?
            .into();
        let class_name = w!("RadialGuardAgentTrayWnd");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("RadialGuardAgent"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            0,
            0,
            None,
            None,
            Some(hinst),
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: LoadIconW(
                None,
                if pending_at_start {
                    IDI_WARNING
                } else {
                    IDI_SHIELD
                },
            )
            .unwrap_or_default(),
            ..Default::default()
        };
        let tip = to_wide("Radial Guard Agent (Ctrl+Alt+R)");
        let copy_len = tip.len().min(nid.szTip.len());
        nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        let _ = SetTimer(Some(hwnd), TIMER_STATUS_ICON, 1000, None);

        // Global hotkey: Ctrl+Alt+R to open Radial Launcher
        let _ = RegisterHotKey(
            Some(hwnd),
            HOTKEY_OPEN_LAUNCHER,
            MOD_CONTROL | MOD_ALT,
            b'R' as u32,
        );

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_OPEN_LAUNCHER);
        let _ = KillTimer(Some(hwnd), TIMER_STATUS_ICON);
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        if let Some(cell) = TRAY_STATE.get() {
            *cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        }
    }
    Ok(())
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY => {
            if lparam.0 as u32 == WM_RBUTTONUP {
                menu::show_context_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == HOTKEY_OPEN_LAUNCHER {
                open_launcher();
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xFFFF {
                // BUG-040: pipe round-trips run off the tray UI thread
                // so the message pump stays responsive; each action is
                // a bounded one-shot thread.
                CMD_ENABLE => {
                    let raw = hwnd.0 as usize;
                    std::thread::spawn(move || toggle_guard(HWND(raw as *mut _), true));
                }
                CMD_DISABLE => {
                    let raw = hwnd.0 as usize;
                    std::thread::spawn(move || toggle_guard(HWND(raw as *mut _), false));
                }
                CMD_DRY_RUN => {
                    let raw = hwnd.0 as usize;
                    std::thread::spawn(move || actions::show_dry_run(HWND(raw as *mut _)));
                }
                CMD_TELEMETRY => {
                    let raw = hwnd.0 as usize;
                    std::thread::spawn(move || actions::show_telemetry(HWND(raw as *mut _)));
                }
                CMD_RECOVER => {
                    let raw = hwnd.0 as usize;
                    std::thread::spawn(move || rollback::retry_recovery(HWND(raw as *mut _)));
                }
                CMD_OPEN_LAUNCHER => open_launcher(),
                CMD_EXIT => {
                    let active = with_tray_state(|(st, _)| {
                        st.lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .active
                    })
                    .unwrap_or(false);
                    if active {
                        let _ = send_request(Request::Off);
                    }
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_TIMER => {
            let pending = with_tray_state(|(st, _)| {
                st.lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .rollback_pending
            })
            .unwrap_or(false);
            rollback::update_tray_icon(hwnd, pending);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn toggle_guard(hwnd: HWND, enable: bool) {
    // BUG-041: live status profile wins over the startup capture.
    let profile = with_tray_state(|(st, fallback)| {
        let current = st
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .profile
            .clone();
        if current.trim().is_empty() {
            fallback.clone()
        } else {
            current
        }
    })
    .unwrap_or_else(|| String::from("balanced"));
    let req = if enable {
        Request::GameStarted {
            exe_hint: String::from("manual-tray.exe"),
            profile: profile.clone(),
        }
    } else {
        Request::Off
    };
    match send_request(req) {
        Ok(Response::Ack { message }) => {
            with_tray_state(|(st, _)| {
                let mut g = st.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                g.active = enable;
                g.game_exe = enable.then(|| String::from("manual-tray.exe"));
                g.last_note = Some(message);
            });
            rollback::refresh_status_from_service();
        }
        Ok(Response::Error { msg, .. }) | Err(msg) => {
            show_msg(hwnd, "Radial Guard", &msg);
        }
        _ => {}
    }
}

static OWNED_LAUNCHER_UI: OnceLock<Mutex<Option<Child>>> = OnceLock::new();

fn show_msg(hwnd: HWND, title: &str, body: &str) {
    let t = to_wide(title);
    let b = to_wide(body);
    unsafe {
        MessageBoxW(
            Some(hwnd),
            PCWSTR(b.as_ptr()),
            PCWSTR(t.as_ptr()),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
