//! Early-exit CLI flags mirroring the established CLI surface:
//! `--install`/`--uninstall` (HKCU Explorer keys), `--help`, `--version`,
//! `--generate`, `--self-test`, `--media-health`, and `--lower-ping-ab`.
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_WRITE, REG_CREATE_KEY_DISPOSITION, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
const MENU_TEXT: &str = "Open Radial Menu";
const USAGE: &str = "Radial Launcher\n\n\
Usage: RadialLauncher [--open <folder-or-file> | <folder-or-file>] [--rescan] [--install] [--uninstall] [--generate] [--media-health] [--self-test] [--help] [--version]\n\n\
--open <target>   Open the radial wheel for a folder, file, shortcut, or radial.json group\n\
--rescan          Rescan installed games (the Rust build rescans on every start)\n\
--install         Add \"Open Radial Menu\" to the Explorer right-click menu (current user)\n\
--uninstall       Remove the Explorer right-click menu entries\n\
--generate        Rescan games, rewrite library.json, and exit\n\
--media-health    Print a read-only JSON media/artwork/retry health summary\n\
--help / --version  Show this help or the version";

/// Explorer shell keys and their `--open` command templates, matching the
/// established shell integration byte-for-byte at the value level.
fn shell_entries(exe: &Path) -> Vec<(&'static str, String)> {
    let exe = exe.to_string_lossy();
    vec![
        (
            r"Software\Classes\Directory\shell\RadialLauncher",
            format!("\"{exe}\" \"--open\" \"%1\""),
        ),
        (
            r"Software\Classes\Directory\Background\shell\RadialLauncher",
            format!("\"{exe}\" \"--open\" \"%V\""),
        ),
        (
            r"Software\Classes\lnkfile\shell\RadialLauncher",
            format!("\"{exe}\" \"--open\" \"%1\""),
        ),
    ]
}

/// Returns `Some(exit_code)` when an early-exit flag was handled.
pub fn handle_early_flags(args: &[String]) -> Option<i32> {
    let has = |flag: &str| args.iter().any(|a| a.eq_ignore_ascii_case(flag));

    if has("--self-test") {
        let json = serde_json::to_string_pretty(&crate::self_test::self_test_json())
            .unwrap_or_else(|_| "{\"ok\":false}".into());
        println!("{json}");
        return Some(0);
    }
    if has("--install") {
        match std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|exe| install_shell_keys(&exe))
        {
            Ok(()) => message_box(
                "Radial menu installed!\n\nRight-click any folder (or empty space inside one, or the desktop) and choose \"Open Radial Menu\".\nShortcuts get the entry too.\n\nTip: drop a radial.json file into a folder to control exactly which items appear.",
                "Radial Launcher",
                false,
            ),
            Err(error) => message_box(&format!("Install failed:\n{error}"), "Radial Launcher", true),
        }
        return Some(0);
    }
    if has("--uninstall") {
        match uninstall_shell_keys() {
            Ok(()) => message_box(
                "Radial menu removed from the right-click menu.",
                "Radial Launcher",
                false,
            ),
            Err(error) => message_box(
                &format!("Uninstall failed:\n{error}"),
                "Radial Launcher",
                true,
            ),
        }
        return Some(0);
    }
    if has("-h") || has("--help") || has("/?") {
        message_box(USAGE, "Radial Launcher", false);
        return Some(0);
    }
    if has("--version") || has("-v") {
        message_box(
            &format!("Radial Launcher v{}", env!("CARGO_PKG_VERSION")),
            "Radial Launcher",
            false,
        );
        return Some(0);
    }
    if has("--generate") {
        let games = radial_discovery::discover_and_deduplicate();
        let path = crate::launcher_settings::data_dir().join("library.json");
        return match radial_discovery::scan_service::save_library_cache_atomic(&path, &games) {
            Ok(()) => {
                message_box(
                    &format!("Library cache generated ({} games).", games.len()),
                    "Radial Launcher",
                    false,
                );
                Some(0)
            }
            Err(error) => {
                message_box(
                    &format!("Generate failed:\n{error}"),
                    "Radial Launcher",
                    true,
                );
                Some(1)
            }
        };
    }
    if let Some(index) = args
        .iter()
        .position(|a| a.eq_ignore_ascii_case("--lower-ping-ab"))
    {
        let Some(target) = args.get(index + 1) else {
            println!("{{\"ok\":false,\"error\":\"missing target host:port\"}}");
            return Some(2);
        };
        let (host, port) = match target.rsplit_once(':') {
            Some((host, port)) => match port.parse::<u16>() {
                Ok(port) if !host.trim().is_empty() && port != 0 => (host.trim().to_owned(), port),
                _ => {
                    println!(
                        "{{\"ok\":false,\"error\":\"target must be host:port with port 1-65535\"}}"
                    );
                    return Some(2);
                }
            },
            None => {
                println!("{{\"ok\":false,\"error\":\"target must be host:port\"}}");
                return Some(2);
            }
        };
        let samples = args
            .iter()
            .position(|a| a.eq_ignore_ascii_case("--samples"))
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse::<usize>().ok());
        return match crate::lower_ping_remote_commands::measure_sync(host, port, samples) {
            Ok(value) => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".into())
                );
                Some(0)
            }
            Err(error) => {
                println!("{}", serde_json::json!({"ok": false, "error": error}));
                Some(1)
            }
        };
    }
    if has("--media-health") {
        println!(
            "{}",
            serde_json::to_string_pretty(&crate::media_health::health_json())
                .unwrap_or_else(|_| "{\"ok\":false}".into())
        );
        return Some(0);
    }
    if has("--media-report") {
        message_box("The --media-report diagnostic command is not available in the Rust build.\nPer-game media diagnostics are written to logs\\media_lookup.log in the launcher data folder. Use --media-health for a JSON artwork/retry summary.", "Radial Launcher", false);
        return Some(0);
    }
    None
}

/// RAII registry-key handle (BUG-101): closed on every path,
/// including `?` early returns that previously leaked the HKEY.
struct RegKey(HKEY);
impl Drop for RegKey {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn install_shell_keys(exe: &Path) -> Result<(), String> {
    let exe_text = exe.to_string_lossy().into_owned();
    for (subkey, command) in shell_entries(exe) {
        let key = RegKey(create_key(subkey)?);
        set_value(key.0, None, MENU_TEXT)?;
        set_value(key.0, Some("Icon"), &exe_text)?;
        let command_key = RegKey(create_key(&format!("{subkey}\\command"))?);
        set_value(command_key.0, None, &command)?;
    }
    Ok(())
}

fn uninstall_shell_keys() -> Result<(), String> {
    for (subkey, _) in shell_entries(Path::new("RadialLauncher.exe")) {
        let wide = wide_null(subkey);
        let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(wide.as_ptr())) };
        if status.0 != 0 && status.0 != 2 {
            // 2 = ERROR_FILE_NOT_FOUND: already removed, not a failure.
            return Err(format!("could not remove {subkey} (error {})", status.0));
        }
    }
    Ok(())
}

fn create_key(subkey: &str) -> Result<HKEY, String> {
    let wide = wide_null(subkey);
    let mut key = HKEY::default();
    let mut disposition = REG_CREATE_KEY_DISPOSITION::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            Some(&mut disposition),
        )
    };
    if status.0 != 0 {
        return Err(format!("could not create {subkey} (error {})", status.0));
    }
    Ok(key)
}

fn set_value(key: HKEY, name: Option<&str>, data: &str) -> Result<(), String> {
    let name_wide = name.map(wide_null);
    let name_ptr = name_wide
        .as_ref()
        .map(|w| PCWSTR(w.as_ptr()))
        .unwrap_or_else(PCWSTR::null);
    let data_wide = wide_null(data);
    let data_bytes =
        unsafe { std::slice::from_raw_parts(data_wide.as_ptr().cast::<u8>(), data_wide.len() * 2) };
    let status = unsafe { RegSetValueExW(key, name_ptr, None, REG_SZ, Some(data_bytes)) };
    if status.0 != 0 {
        return Err(format!("could not set registry value (error {})", status.0));
    }
    Ok(())
}

fn message_box(text: &str, caption: &str, error: bool) {
    let text_wide = wide_null(text);
    let caption_wide = wide_null(caption);
    let style = if error { MB_OK | MB_ICONERROR } else { MB_OK };
    unsafe {
        let _ = MessageBoxW(
            Option::<HWND>::None,
            PCWSTR(text_wide.as_ptr()),
            PCWSTR(caption_wide.as_ptr()),
            style,
        );
    }
}

fn wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::shell_entries;
    use std::path::Path;

    #[test]
    fn shell_entries_match_keys_and_commands() {
        let entries = shell_entries(Path::new(r"C:\Apps\RadialLauncher.exe"));
        assert_eq!(entries.len(), 3);
        assert_eq!(
            entries[0].0,
            r"Software\Classes\Directory\shell\RadialLauncher"
        );
        assert_eq!(
            entries[0].1,
            r#""C:\Apps\RadialLauncher.exe" "--open" "%1""#
        );
        assert_eq!(
            entries[1].0,
            r"Software\Classes\Directory\Background\shell\RadialLauncher"
        );
        assert_eq!(
            entries[1].1,
            r#""C:\Apps\RadialLauncher.exe" "--open" "%V""#
        );
        assert_eq!(
            entries[2].0,
            r"Software\Classes\lnkfile\shell\RadialLauncher"
        );
        assert_eq!(
            entries[2].1,
            r#""C:\Apps\RadialLauncher.exe" "--open" "%1""#
        );
    }
}
