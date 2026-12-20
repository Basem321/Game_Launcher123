//! `--self-test`: prints a single JSON document to stdout and exits. It never
//! shows a message box, never rewrites library.json, and is safe on CI.

use crate::features::FeaturesConfig;
use crate::launcher_settings::LauncherSettings;
use serde_json::{json, Value};
use std::path::Path;

#[cfg(windows)]
fn webview2_present() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
    };
    let subkey = "SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    let wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let mut key = HKEY::default();
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(wide.as_ptr()),
            Some(0),
            KEY_READ,
            &mut key,
        )
    };
    if opened.is_ok() {
        unsafe {
            let _ = RegCloseKey(key);
        }
        true
    } else {
        Path::new(r"C:/Program Files (x86)/Microsoft/EdgeWebView/Application").is_dir()
    }
}

#[cfg(not(windows))]
fn webview2_present() -> bool {
    false
}

pub fn self_test_json() -> Value {
    let data_dir = crate::launcher_settings::data_dir();
    let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
    let settings = LauncherSettings::load(&data_dir);
    let library_exists = data_dir.join("library.json").is_file();
    let helper_present = crate::lower_ping_steering::helper_path().is_file();
    let wintun_present = crate::lower_ping_steering::wintun_dll_path().is_file();
    let registry_count = radial_core::guard::AntiCheatRegistry::shipped()
        .providers
        .len();
    json!({
        "ok": true,
        "command": "self-test",
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "dataDir": data_dir.to_string_lossy(),
        "libraryPresent": library_exists,
        "libraryRewritten": false,
        "settingsLoaded": true,
        "lowerPingEnabled": settings.lower_ping_enabled,
        "features": {
            "networkPathEngine": features.network_path_engine,
            "lowerPingRemote": features.lower_ping_remote,
            "lowerPingSteering": features.lower_ping_steering,
            "autoUpdateCheck": crate::auto_update::load_settings(&data_dir).auto_update_check,
        },
        "commands": crate::command_manifest::APP_COMMANDS.len(),
        "webview2Present": webview2_present(),
        "steeringHelperPresent": helper_present,
        "wintunDllPresent": wintun_present,
        "antiCheatProviders": registry_count,
        "note": "Read-only self-test; no message box, no library.json rewrite, no secrets.",
    })
}
