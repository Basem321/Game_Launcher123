//! Tray presentation and retry action for a retained rollback journal.

use super::{show_msg, with_tray_state};
use crate::pipe_client::send_request;
use crate::tray::TrayCtx;
use radial_ipc::{Request, Response};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIM_MODIFY, NOTIFYICONDATAW};
use windows::Win32::UI::WindowsAndMessaging::{LoadIconW, IDI_SHIELD, IDI_WARNING};

pub(super) fn refresh_status_from_service() {
    if let Ok(Response::Status {
        active,
        profile,
        game_exe,
        rollback_pending,
        ..
    }) = send_request(Request::Status)
    {
        with_tray_state(|(st, _): &TrayCtx| {
            let mut state = st.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            state.active = active;
            state.rollback_pending = rollback_pending;
            state.game_exe = game_exe;
            if let Some(profile) = profile {
                state.profile = profile;
            }
            state.last_note =
                rollback_pending.then(|| "Rollback pending; run guard-cli recover".into());
        });
    }
}

pub(super) unsafe fn update_tray_icon(hwnd: HWND, rollback_pending: bool) {
    let data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON,
        hIcon: LoadIconW(
            None,
            if rollback_pending {
                IDI_WARNING
            } else {
                IDI_SHIELD
            },
        )
        .unwrap_or_default(),
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
}

pub(super) fn retry_recovery(hwnd: HWND) {
    match send_request(Request::Recover) {
        Ok(Response::Ack { message }) => {
            refresh_status_from_service();
            let pending = with_tray_state(|(st, _): &TrayCtx| {
                st.lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .rollback_pending
            })
            .unwrap_or(false);
            unsafe { update_tray_icon(hwnd, pending) };
            show_msg(hwnd, "Radial Guard recovery", &message);
        }
        Ok(Response::Error { msg, .. }) | Err(msg) => {
            refresh_status_from_service();
            let pending = with_tray_state(|(st, _): &TrayCtx| {
                st.lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .rollback_pending
            })
            .unwrap_or(true);
            unsafe { update_tray_icon(hwnd, pending) };
            show_msg(hwnd, "Radial Guard recovery", &msg);
        }
        _ => {}
    }
}
