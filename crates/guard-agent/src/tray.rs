//! Lightweight Win32 tray icon + global hotkey (`Ctrl+Alt+R`) for `guard-agent`.

mod actions;
mod rollback;

use crate::detector::AgentStatus;
use crate::library::{is_tauri_launcher_enabled, load_user_prefs, user_prefs_path};
use crate::pipe_client::send_request;
use radial_ipc::{Request, Response};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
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
    DispatchMessageW, GetCursorPos, GetMessageW, LoadIconW, MessageBoxW, PostQuitMessage,
    RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, CW_USEDEFAULT,
    IDI_SHIELD, IDI_WARNING, MB_ICONINFORMATION, MB_OK, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
    SetTimer, KillTimer, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WINDOW_EX_STYLE, WM_APP, WM_COMMAND,
    WM_DESTROY, WM_HOTKEY, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_OVERLAPPEDWINDOW,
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
        *cell.lock().unwrap() = Some((status, profile));
        rollback::refresh_status_from_service();
        let pending_at_start = with_tray_state(|(st, _)| st.lock().unwrap().rollback_pending)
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
                if pending_at_start { IDI_WARNING } else { IDI_SHIELD },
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
        let _ = RegisterHotKey(Some(hwnd), HOTKEY_OPEN_LAUNCHER, MOD_CONTROL | MOD_ALT, b'R' as u32);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_OPEN_LAUNCHER);
        let _ = KillTimer(Some(hwnd), TIMER_STATUS_ICON);
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        if let Some(cell) = TRAY_STATE.get() {
            *cell.lock().unwrap() = None;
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
                show_context_menu(hwnd);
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
                CMD_ENABLE => toggle_guard(hwnd, true),
                CMD_DISABLE => toggle_guard(hwnd, false),
                CMD_DRY_RUN => actions::show_dry_run(hwnd),
                CMD_TELEMETRY => actions::show_telemetry(hwnd),
                CMD_RECOVER => rollback::retry_recovery(hwnd),
                CMD_OPEN_LAUNCHER => open_launcher(),
                CMD_EXIT => {
                    let active = with_tray_state(|(st, _)| st.lock().unwrap().active)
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
            let pending = with_tray_state(|(st, _)| st.lock().unwrap().rollback_pending)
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

unsafe fn show_context_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    rollback::refresh_status_from_service();
    let (active, game_exe, rollback_pending) = with_tray_state(|(st, _)| {
        let g = st.lock().unwrap();
        (g.active, g.game_exe.clone(), g.rollback_pending)
    })
    .unwrap_or((false, None, false));
    rollback::update_tray_icon(hwnd, rollback_pending);

    let label = if rollback_pending {
        String::from("Radial Guard: ROLLBACK PENDING — recovery required")
    } else if active {
        format!("Radial Guard: ACTIVE ({})", game_exe.unwrap_or_else(|| "manual".into()))
    } else {
        String::from("Radial Guard: Idle")
    };
    let label_w = to_wide(&label);
    let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, CMD_STATUS, PCWSTR(label_w.as_ptr()));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    if rollback_pending {
        let _ = AppendMenuW(menu, MF_STRING, CMD_RECOVER, w!("Retry rollback"));
    } else if active {
        let _ = AppendMenuW(menu, MF_STRING, CMD_DISABLE, w!("Disable Guard"));
    } else {
        let _ = AppendMenuW(menu, MF_STRING, CMD_ENABLE, w!("Enable Guard (Balanced)"));
    }
    let _ = AppendMenuW(menu, MF_STRING, CMD_DRY_RUN, w!("Dry-Run Preview..."));
    let _ = AppendMenuW(menu, MF_STRING, CMD_TELEMETRY, w!("Network Telemetry..."));
    let _ = AppendMenuW(menu, MF_STRING, CMD_OPEN_LAUNCHER, w!("Open Radial Launcher (Ctrl+Alt+R)"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, w!("Exit Agent"));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, None, hwnd, None);
    let _ = DestroyMenu(menu);
}

fn toggle_guard(hwnd: HWND, enable: bool) {
    let profile = with_tray_state(|(_, p)| p.clone())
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
                let mut g = st.lock().unwrap();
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

pub(crate) fn close_owned_launcher_ui() {
    let Some(cell) = OWNED_LAUNCHER_UI.get() else {
        return;
    };
    let mut guard = cell.lock().unwrap();
    let Some(mut child) = guard.take() else {
        return;
    };
    std::thread::spawn(move || {
        let pid = child.id().to_string();
        let _ = Command::new("taskkill").args(["/PID", &pid]).output();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = child.kill();
        let _ = child.wait();
    });
}

fn open_launcher() {
    if is_tauri_launcher_enabled() {
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(dir) = exe_path.parent() {
                let ui_exe = dir.join("launcher-ui.exe");
                if ui_exe.exists() {
                    if let Ok(child) = Command::new(ui_exe).spawn() {
                        let cell = OWNED_LAUNCHER_UI.get_or_init(|| Mutex::new(None));
                        *cell.lock().unwrap() = Some(child);
                        return;
                    }
                }
            }
        }
    }
    if let Some(path) = user_prefs_path() {
        let prefs = load_user_prefs(&path);
        if let Some(exe) = prefs.launcher_exe {
            if std::path::Path::new(&exe).exists() {
                let _ = Command::new(exe).spawn();
                return;
            }
        }
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        let candidate = std::path::PathBuf::from(pf)
            .join("RadialLauncher")
            .join("RadialLauncher.exe");
        if candidate.exists() {
            let _ = Command::new(candidate).spawn();
        }
    }
}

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
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}
