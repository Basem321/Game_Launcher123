use super::OWNED_LAUNCHER_UI;
use crate::library::{is_tauri_launcher_enabled, load_user_prefs, user_prefs_path};
use std::process::Command;
use std::time::{Duration, Instant};

pub(crate) fn close_owned_launcher_ui() {
    let Some(cell) = OWNED_LAUNCHER_UI.get() else {
        return;
    };
    let mut guard = cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(mut child) = guard.take() else {
        return;
    };
    std::thread::spawn(move || {
        // BUG-042: never taskkill a PID whose owned child already exited
        // (the PID may have been recycled by an unrelated process).
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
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
                        // BUG-042: close a previously owned UI instead of
                        // dropping its Child handle (orphaning it).
                        let previous = cell
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .replace(child);
                        if let Some(mut old) = previous {
                            let _ = old.kill();
                            let _ = old.wait();
                        }
                        return;
                    }
                }
            }
        }
    }
    if let Some(path) = user_prefs_path() {
        let prefs = load_user_prefs(&path);
        if let Some(exe) = prefs.launcher_exe {
            // BUG-043: a user-configured launcher path is only executed
            // when it is the known UI binary inside a trusted directory
            // (the install dir or beside this agent), never an arbitrary
            // existing path that a tampered guard.json could plant.
            if prefs_launcher_allowed(
                std::path::Path::new(&exe),
                install_dir().as_deref(),
                current_exe_dir().as_deref(),
            ) {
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

fn install_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("ProgramFiles").map(|pf| std::path::PathBuf::from(pf).join("RadialGuard"))
}

fn current_exe_dir() -> Option<std::path::PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
}

/// BUG-043 allowlist for a user-configured launcher path: must be named
/// `launcher-ui.exe` and live directly in the install dir or beside the
/// agent binary. Existence alone is not authorization to execute.
fn prefs_launcher_allowed(
    path: &std::path::Path,
    install_dir: Option<&std::path::Path>,
    exe_dir: Option<&std::path::Path>,
) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !name.eq_ignore_ascii_case("launcher-ui.exe") {
        return false;
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    [install_dir, exe_dir]
        .into_iter()
        .flatten()
        .any(|dir| parent == dir)
}

#[cfg(test)]
mod tests {
    use super::prefs_launcher_allowed;
    use std::path::{Path, PathBuf};

    #[test]
    fn prefs_launcher_requires_known_name_in_trusted_dir() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-agent/launcher-allow");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("launcher-ui.exe");
        std::fs::write(&good, b"").unwrap();
        let wrong_name = dir.join("evil.exe");
        std::fs::write(&wrong_name, b"").unwrap();
        let install = Path::new(r"C:\Program Files\RadialGuard");
        assert!(prefs_launcher_allowed(&good, Some(&dir), Some(install)));
        assert!(!prefs_launcher_allowed(
            &wrong_name,
            Some(&dir),
            Some(install)
        ));
        assert!(!prefs_launcher_allowed(&good, Some(install), None));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
