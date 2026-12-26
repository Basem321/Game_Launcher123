//! Shared helper/stub/self-exclusion filters for discovery providers.

use std::path::Path;

/// Explicit, narrow list of publisher/game prelaunch stubs that are never
/// the actual game. Does NOT match generic "*launcher*" names so TLauncher
/// and Minecraft Launcher remain discoverable.
/// Narrow token match on an already alphanumeric-normalized stem.
fn is_stub_token(stem_key: &str) -> bool {
    matches!(
        stem_key,
        "redprelauncher"
            | "redlauncher"
            | "larianlauncher"
            | "paradoxlauncher"
            | "2klauncher"
            | "bethesdanetlauncher"
            | "launcherpatcher"
            | "ubisoftconnectlauncher"
    )
}

/// Publisher-stub check on a display name, `.lnk` stem, or exe filename.
/// Keeps ASCII alphanumerics only (lowercased) so `"RED prelauncher"`,
/// `"RED_prelauncher"` and `"REDprelauncher.exe"` all match, while generic
/// `*launcher*` names (TLauncher, Minecraft Launcher) never match.
pub fn is_publisher_stub_name(raw: &str) -> bool {
    let trimmed = raw.trim();
    let stem = if trimmed.to_ascii_lowercase().ends_with(".exe") {
        Path::new(trimmed)
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or(trimmed)
    } else {
        trimmed
    };
    let key: String = stem
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    is_stub_token(&key)
}

/// Registry uninstall entry stub gate: checks `DisplayName` as well as the
/// resolved exe so `.ico` DisplayIcons cannot hide a publisher stub.
pub fn registry_entry_is_stub(display_name: &str, resolved_exe: &str) -> bool {
    is_publisher_stub_name(display_name) || is_publisher_stub_exe(Path::new(resolved_exe))
}

/// True when the shortcut's own stem or its target exe is a publisher stub.
pub fn is_publisher_stub_shortcut(lnk_stem: &str, target: &Path) -> bool {
    is_publisher_stub_name(lnk_stem) || is_publisher_stub_exe(target)
}

pub fn is_publisher_stub_exe(path: &Path) -> bool {
    path.file_stem()
        .and_then(|value| value.to_str())
        .is_some_and(is_publisher_stub_name)
}

/// Self-exclusion across every discovery provider: checks Radial Launcher's
/// known names/binaries/install dirs plus the running process executable.
pub fn is_own_launcher_path(
    name: &str,
    install_dir: &str,
    exe_path: &str,
    launch_target: &str,
) -> bool {
    if radial_core::naming::is_own_launcher_entry(name, install_dir, exe_path, launch_target) {
        return true;
    }
    if let Ok(self_exe) = std::env::current_exe() {
        let self_str = self_exe
            .to_string_lossy()
            .replace('/', "\\")
            .to_ascii_lowercase();
        let self_dir = self_exe
            .parent()
            .map(|p| p.to_string_lossy().replace('/', "\\").to_ascii_lowercase())
            .unwrap_or_default();
        for raw in [exe_path, launch_target, install_dir] {
            let norm = raw.trim().replace('/', "\\").to_ascii_lowercase();
            if !norm.is_empty() && (norm == self_str || (!self_dir.is_empty() && norm == self_dir))
            {
                return true;
            }
        }
    }
    false
}

pub fn is_helper_exe(path: &Path) -> bool {
    if is_publisher_stub_exe(path) {
        return true;
    }
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    stem.starts_with("unins")
        || stem.starts_with("uninstall")
        || stem.contains("crashhandler")
        || stem.starts_with("crashreport")
        || stem.starts_with("bugreport")
        || stem.starts_with("crashpad")
        || stem.starts_with("vcredist")
        || stem.starts_with("easyanticheat")
        || stem.starts_with("battleye")
        || stem.starts_with("beservice")
        || stem.starts_with("belauncher")
        || stem.contains("prereq")
        // BUG-073: token-based helper matching — "ShipRepair" is a game,
        // while UEPrereqSetup_x64 (setup token) is a prerequisite.
        || stem.split(['_', '-']).any(|token| {
            matches!(
                token,
                "dxsetup"
                    | "dxwebsetup"
                    | "setup"
                    | "install"
                    | "touchup"
                    | "cleanup"
                    | "quicksfv"
                    | "repair"
                    | "updater"
                    | "patcher"
                    | "helper"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn spaced_and_underscored_stubs_match_narrow_list_only() {
        for stub in [
            r"C:\Games\Cyberpunk\RED prelauncher.exe",
            r"C:\Games\Cyberpunk\REDprelauncher.exe",
            r"C:\Games\Cyberpunk\RED_prelauncher.exe",
            r"C:\Games\Cyberpunk\RED Launcher.exe",
            r"C:\Games\X\red-launcher.exe",
        ] {
            assert!(is_publisher_stub_exe(Path::new(stub)), "{stub}");
        }
        assert!(is_publisher_stub_name("RED prelauncher"));
        assert!(is_publisher_stub_name("RED Launcher"));
        assert!(!is_publisher_stub_name("RED"));
        for allowed in [
            r"C:\Games\TLauncher\TLauncher.exe",
            r"C:\Games\Minecraft\MinecraftLauncher.exe",
            r"C:\Games\Steam\Steam.exe",
            r"C:\Games\Epic\EpicGamesLauncher.exe",
        ] {
            assert!(!is_publisher_stub_exe(Path::new(allowed)), "{allowed}");
        }
        assert!(is_publisher_stub_shortcut(
            "RED prelauncher",
            Path::new(r"C:\Games\Game\wrapper.exe")
        ));
        assert!(!is_publisher_stub_shortcut(
            "Cyberpunk 2077",
            Path::new(r"C:\Games\Game\game.exe")
        ));
    }
}
