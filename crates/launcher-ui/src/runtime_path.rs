//! Canonical install-path diagnostics: catches a relocated or uninstalled
//! `launcher-ui.exe` that would leave shortcuts pointing at a missing binary.

use std::path::{Path, PathBuf};

pub fn canonical_launcher_exe() -> PathBuf {
    let pf = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    pf.join("RadialGuard").join("launcher-ui.exe")
}

pub fn is_expected_runtime_location(exe: &Path) -> bool {
    let name_ok = exe
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case("launcher-ui.exe"))
        .unwrap_or(false);
    if !name_ok {
        return false;
    }
    if exe == canonical_launcher_exe() {
        return true;
    }
    let normalized = exe
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    normalized.contains("/target/release/")
        || normalized.contains("/target/debug/")
        || normalized.contains("/dist/stage/")
}

pub fn path_status_json() -> serde_json::Value {
    let current = std::env::current_exe().unwrap_or_default();
    serde_json::json!({
        "currentExe": current.to_string_lossy(),
        "canonicalExe": canonical_launcher_exe().to_string_lossy(),
        "canonicalPathOk": is_expected_runtime_location(&current),
    })
}

/// Appends a diagnostic line (and emits to stderr) when the process runs from
/// a non-canonical location outside known dev/stage build folders.
pub fn log_startup_path_if_unexpected() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if is_expected_runtime_location(&exe) {
        return;
    }
    let line = format!(
        "{} WARN relocated launcher-ui.exe running outside canonical {} (build {})",
        chrono_like_now(),
        canonical_launcher_exe().display(),
        env!("RADIAL_BUILD_STAMP")
    );
    let dir = crate::launcher_settings::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("launcher-startup.log"))
    {
        let _ = writeln!(file, "{line}");
    }
    eprintln!("{line}");
}

fn chrono_like_now() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_and_dev_paths_accepted_but_relocated_rejected() {
        assert!(is_expected_runtime_location(&canonical_launcher_exe()));
        assert!(is_expected_runtime_location(Path::new(
            r"C:\repo\target\release\launcher-ui.exe"
        )));
        assert!(is_expected_runtime_location(Path::new(
            r"C:\repo\dist\stage\launcher-ui.exe"
        )));
        assert!(!is_expected_runtime_location(Path::new(
            r"C:\Users\friend\Downloads\launcher-ui.exe"
        )));
        assert!(!is_expected_runtime_location(Path::new(
            r"C:\Program Files\RadialGuard\other.exe"
        )));
    }
}
