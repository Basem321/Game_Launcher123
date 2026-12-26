//! Pure, Windows-free self-exclusion check so Radial Launcher never
//! discovers or displays its own binaries, install directory, or name as a game.

use super::NameNormalizer;

pub const OWN_EXE_NAMES: &[&str] = &[
    "launcher-ui.exe",
    "guard-service.exe",
    "guard-agent.exe",
    "guard-cli.exe",
    "radiallauncher.exe",
];

fn path_basename_lower(raw: &str) -> String {
    raw.trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// True when any path component names Radial Launcher's own install directory.
/// Exact component match prevents unrelated folders such as a repo checkout
/// (`RadialLauncher-fixed2`) or `RadialLauncher Mods` from being excluded.
pub fn is_own_install_dir(raw: &str) -> bool {
    raw.trim().split(['\\', '/']).any(|segment| {
        let lower = segment.trim().to_ascii_lowercase();
        matches!(
            lower.as_str(),
            "radialguard" | "radial launcher" | "radiallauncher"
        )
    })
}

/// True when the executable filename belongs to Radial Launcher.
pub fn is_own_exe_name(raw: &str) -> bool {
    let base = path_basename_lower(raw);
    !base.is_empty() && OWN_EXE_NAMES.contains(&base.as_str())
}

/// True when a display/folder name identifies Radial Launcher itself.
pub fn is_own_app_name(name: &str) -> bool {
    matches!(
        NameNormalizer::normalize(name).as_str(),
        "radiallauncher" | "radial launcher"
    )
}

/// Combined self-exclusion gate used across discovery providers, dedup,
/// and saved-library filtering.
pub fn is_own_launcher_entry(
    name: &str,
    install_dir: &str,
    exe_path: &str,
    launch_target: &str,
) -> bool {
    let paths = [install_dir, exe_path, launch_target];
    is_own_app_name(name)
        || paths.iter().any(|p| is_own_exe_name(p))
        || paths.iter().any(|p| is_own_install_dir(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_own_exes_dirs_and_spaced_names() {
        assert!(is_own_launcher_entry(
            "Radial Launcher",
            r"C:\Games\Radial Launcher",
            r"C:\Games\Radial Launcher\launcher-ui.exe",
            r"C:\Desktop\Radial Launcher.lnk",
        ));
        assert!(is_own_launcher_entry(
            "Some Shortcut",
            r"C:\Custom\Dir",
            r"C:\Custom\Dir\launcher-ui.exe",
            "",
        ));
        assert!(is_own_launcher_entry(
            "RadialGuard Agent",
            r"C:\Program Files\RadialGuard",
            "",
            "",
        ));
        assert!(is_own_launcher_entry("RadialLauncher", "", "", ""));
        assert!(!is_own_app_name("Radial"));
        assert!(!is_own_launcher_entry(
            "Radial",
            r"C:\Games\Radial",
            r"C:\Games\Radial\Radial.exe",
            "",
        ));
        assert!(is_own_launcher_entry(
            "Radial Launcher",
            r"D:\CustomInstall\Launcher",
            r"D:\CustomInstall\Launcher\launcher-ui.exe",
            r"C:\Users\Public\Desktop\Radial Launcher.lnk",
        ));
        assert!(is_own_launcher_entry(
            "Game",
            r"D:/Apps/RadialGuard/sub",
            "",
            ""
        ));
        assert!(!is_own_launcher_entry(
            "TLauncher",
            r"C:\Games\TLauncher",
            r"C:\Games\TLauncher\TLauncher.exe",
            r"C:\Games\TLauncher\TLauncher.exe",
        ));
    }
}
