//! Backend validation of frontend-supplied launch/open targets
//! (BUG-087/088). The frontend is treated as untrusted: a target is
//! executable only when it is (a) an existing `.exe`/`.lnk` file, or
//! (b) a launch URI in the explicit store-scheme allowlist matching
//! what the discovery providers themselves emit.

use std::path::{Path, PathBuf};

/// Store URL prefixes the providers emit (discovery providers:
/// steam, epic, uplay, origin, goggalaxy, battlenet, shell AppsFolder).
const STORE_PREFIXES: &[&str] = &[
    "steam:",
    "com.epicgames.launcher:",
    "uplay:",
    "origin:",
    "goggalaxy:",
    "battlenet:",
    "shell:appsfolder\\",
    "http://",
    "https://",
];

pub(super) fn is_shell_target(target: &str) -> bool {
    let value = target.to_ascii_lowercase();
    STORE_PREFIXES
        .iter()
        .any(|prefix| value.starts_with(prefix))
}

/// Validates a resolved (non-file) launch target URI. Returns Err with
/// a user-facing reason for anything outside the allowlist forms.
pub(super) fn validate_shell_target(target: &str) -> Result<(), String> {
    let value = target.trim();
    if value.is_empty()
        || value
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '<' | '>' | ' '))
    {
        return Err("launch target contains invalid characters".into());
    }
    let lower = value.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("steam://rungameid/") {
        let id_ok = rest
            .parse::<u64>()
            .map(|id| id > 0 && id != 480)
            .unwrap_or(false);
        if !id_ok || rest.chars().any(|c| !c.is_ascii_digit()) {
            return Err("invalid or blocked Steam launch target".into());
        }
        return Ok(());
    }
    if lower.starts_with("shell:appsfolder\\") {
        // Form: shell:AppsFolder\<PackageFamily>!<AppId>
        let rest = &value["shell:AppsFolder\\".len()..];
        if !rest.contains('!') || rest.contains("..") {
            return Err("invalid AppsFolder launch target".into());
        }
        return Ok(());
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let host = value
            .split("://")
            .nth(1)
            .unwrap_or("")
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("");
        return if host.is_empty() {
            Err("launch URL has no host".into())
        } else {
            Ok(())
        };
    }
    // Remaining store schemes: require the provider shape `scheme://â€¦`
    // with a non-empty authority/path and no traversal segments.
    const SCHEME_PREFIXES: &[&str] = &[
        "com.epicgames.launcher://",
        "uplay://",
        "origin://",
        "goggalaxy://",
        "battlenet://",
    ];
    if SCHEME_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        if value.contains("..") {
            return Err("launch target contains invalid segments".into());
        }
        return Ok(());
    }
    Err("launch target is not a supported store URI or game file".into())
}

/// File targets must be real executable/shortcut files. Script and
/// installer-adjacent extensions (.bat/.cmd/.msc/.ps1/â€¦) are refused:
/// folder wheels surface user-chosen shortcuts, but a script file is
/// never a legitimate game entry the providers produce.
pub(super) fn validate_file_target(path: &std::path::Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("launch target is not an existing file".into());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "exe" || ext == "lnk" {
        Ok(())
    } else {
        Err(format!("unsupported launch file type '.{ext}'"))
    }
}

/// "Open in Explorer" is allowed for game executable/shortcut files
/// anywhere (the user picked them from their library), or for any path
/// inside a discovered game's install directory â€” but never for an
/// arbitrary directory outside those roots (BUG-088).
pub(super) fn open_location_allowed(
    path: &std::path::Path,
    install_roots: &[std::path::PathBuf],
) -> bool {
    let Ok(canonical) = path.canonicalize() else {
        return false;
    };
    if canonical.is_file() {
        let ext = canonical
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "exe" || ext == "lnk" {
            return true;
        }
    }
    install_roots.iter().any(|root| {
        root.canonicalize()
            .map(|root| canonical.starts_with(&root))
            .unwrap_or(false)
    })
}

/// Install roots from the on-disk library cache (library.json v2),
/// used to confine "Open File Location" (BUG-088).
pub(super) fn library_install_roots() -> Vec<PathBuf> {
    let path = crate::launcher_settings::data_dir().join("library.json");
    let Some(raw) = std::fs::read_to_string(&path).ok() else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let games = value
        .get("games")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut roots = Vec::new();
    for game in &games {
        let get = |key: &str| {
            game.as_object()
                .and_then(|obj| obj.get(key))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        };
        if let Some(dir) = get("InstallDir").or_else(|| get("install_dir")) {
            if !dir.trim().is_empty() {
                roots.push(PathBuf::from(dir));
            }
        }
        if let Some(exe) = get("ExePath").or_else(|| get("exe_path")) {
            if let Some(parent) = Path::new(&exe).parent() {
                roots.push(parent.to_path_buf());
            }
        }
    }
    roots
}

/// Absolute Explorer path avoids PATH hijacking of a bare `explorer.exe`.
pub(super) fn explorer_exe_path() -> PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let candidate = PathBuf::from(root).join("explorer.exe");
        if candidate.exists() {
            return candidate;
        }
    }
    PathBuf::from(r"C:\Windows\explorer.exe")
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_targets_are_allowlisted_and_shaped() {
        assert!(validate_shell_target("steam://rungameid/440").is_ok());
        assert!(validate_shell_target("steam://rungameid/480").is_err());
        assert!(validate_shell_target("steam://rungameid/440;evil").is_err());
        assert!(validate_shell_target("steam://open/console").is_err());
        assert!(validate_shell_target("ms-settings:display").is_err());
        assert!(validate_shell_target("file:///C:/evil.exe").is_err());
        assert!(validate_shell_target(
            "com.epicgames.launcher://apps/fortnite?action=launch&silent=true"
        )
        .is_ok());
        assert!(validate_shell_target("battlenet://12345").is_ok());
        assert!(validate_shell_target(r"shell:AppsFolder\Microsoft.X!App").is_ok());
        assert!(validate_shell_target(r"shell:AppsFolder\..\evil!App").is_err());
        assert!(validate_shell_target("https://example.com/game").is_ok());
        assert!(validate_shell_target("https://").is_err());
        assert!(validate_shell_target("goggalaxy://openGameView/123").is_ok());
        assert!(validate_shell_target("uplay://launch/123/0").is_ok());
        assert!(validate_shell_target("origin://launchgame/123").is_ok());
        assert!(validate_shell_target("calculator://").is_err());
    }

    #[test]
    fn is_shell_target_has_no_catch_all_scheme() {
        assert!(is_shell_target("steam://rungameid/1"));
        assert!(!is_shell_target("mshta://evil"));
        assert!(!is_shell_target("C:\\games\\x.exe"));
    }
}
