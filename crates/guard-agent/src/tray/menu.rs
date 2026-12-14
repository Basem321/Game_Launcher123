use super::*;

pub(super) unsafe fn show_context_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    rollback::refresh_status_from_service();
    let (active, game_exe, rollback_pending) = with_tray_state(|(st, _)| {
        let g = st.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        (g.active, g.game_exe.clone(), g.rollback_pending)
    })
    .unwrap_or((false, None, false));
    rollback::update_tray_icon(hwnd, rollback_pending);

    let label = if rollback_pending {
        String::from("Radial Guard: ROLLBACK PENDING â€” recovery required")
    } else if active {
        format!(
            "Radial Guard: ACTIVE ({})",
            game_exe.unwrap_or_else(|| "manual".into())
        )
    } else {
        String::from("Radial Guard: Idle")
    };
    let label_w = to_wide(&label);
    let _ = AppendMenuW(
        menu,
        MF_STRING | MF_GRAYED,
        CMD_STATUS,
        PCWSTR(label_w.as_ptr()),
    );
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
    let _ = AppendMenuW(
        menu,
        MF_STRING,
        CMD_OPEN_LAUNCHER,
        w!("Open Radial Launcher (Ctrl+Alt+R)"),
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, w!("Exit Agent"));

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
