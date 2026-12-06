use super::OWNED_LAUNCHER_UI;
use crate::library::{is_tauri_launcher_enabled, load_user_prefs, user_prefs_path};
use std::process::Command;
use std::time::{Duration, Instant};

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

pub(super) fn open_launcher() {
    if is_tauri_launcher_enabled() {
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(dir) = exe_path.parent() {
                let ui_exe = dir.join("launcher-ui.exe");
                if ui_exe.exists() {
                    if let Ok(child) = Command::new(ui_exe).spawn() {
                        let cell = OWNED_LAUNCHER_UI.get_or_init(|| std::sync::Mutex::new(None));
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
