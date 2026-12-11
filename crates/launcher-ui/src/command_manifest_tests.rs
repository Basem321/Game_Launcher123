//! BUG-104 regression tests: the Tauri backend ACL — not the
//! JavaScript allowlist — decides which commands the main window may
//! invoke. These tests resolve the real capability against the real
//! generated ACL manifests using Tauri's own `Resolved::resolve`
//! (the same code `RuntimeAuthority` uses at runtime), and simulate
//! the webview dispatcher's local-origin resolve for the `main`
//! window: with an app ACL manifest present, a command with no
//! resolved access is rejected before its handler runs.

use super::command_manifest::{allow_permission, APP_COMMANDS};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use tauri::utils::acl::capability::Capability;
use tauri::utils::acl::manifest::Manifest;
use tauri::utils::acl::resolved::{Resolved, ResolvedCommand};
use tauri::utils::platform::Target;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn capability_json() -> serde_json::Value {
    let raw = std::fs::read_to_string(manifest_dir().join("capabilities/default.json"))
        .expect("capabilities/default.json must exist");
    serde_json::from_str(&raw).expect("capability file must be valid JSON")
}

/// Resolve the shipped capability against the ACL manifests that
/// tauri-build generated from `APP_COMMANDS` during this build.
fn resolved_acl() -> Resolved {
    let acl_raw = std::fs::read_to_string(manifest_dir().join("gen/schemas/acl-manifests.json"))
        .expect("generated acl-manifests.json must exist (tauri-build writes it)");
    let acl: BTreeMap<String, Manifest> =
        serde_json::from_str(&acl_raw).expect("ACL manifests must deserialize");
    assert!(
        acl.contains_key(tauri::utils::acl::APP_ACL_KEY),
        "generated manifests must contain the app ACL (AppManifest::commands)"
    );
    let raw = std::fs::read_to_string(manifest_dir().join("capabilities/default.json"))
        .expect("capabilities/default.json must exist");
    let capability: Capability = serde_json::from_str(&raw).expect("capability must deserialize");
    let capabilities = BTreeMap::from([(capability.identifier.clone(), capability)]);
    Resolved::resolve(&acl, capabilities, Target::Windows)
        .expect("capability must resolve against the generated manifests")
}

/// Mirror of the runtime dispatcher's access check for a local-origin
/// invoke from the named window.
fn allowed_on_window(resolved: &Resolved, command: &str, window: &str) -> bool {
    resolved
        .allowed_commands
        .get(command)
        .is_some_and(|entries| {
            entries
                .iter()
                .any(|entry: &ResolvedCommand| entry.windows.iter().any(|w| w.matches(window)))
        })
}

#[test]
fn capability_grants_exactly_the_app_commands_and_no_core_permissions() {
    let value = capability_json();
    assert_eq!(
        value["windows"],
        serde_json::json!(["main"]),
        "capability must stay scoped to the main window"
    );
    let permissions: BTreeSet<String> = value["permissions"]
        .as_array()
        .expect("permissions must be an array")
        .iter()
        .map(|p| {
            p.as_str()
                .expect("permissions must be plain identifiers (no scoped entries)")
                .to_owned()
        })
        .collect();
    let expected: BTreeSet<String> = APP_COMMANDS
        .iter()
        .map(|cmd| allow_permission(cmd))
        .collect();
    assert_eq!(
        permissions, expected,
        "capability drifted from command_manifest::APP_COMMANDS"
    );
    assert!(
        permissions.iter().all(|p| !p.starts_with("core:")),
        "core:* permissions must not be granted to the main window"
    );
}

#[test]
fn resolved_acl_exposes_exactly_the_registered_app_commands() {
    let resolved = resolved_acl();
    assert!(
        resolved.has_app_acl,
        "an app ACL manifest must be present so the runtime enforces it"
    );
    let allowed: BTreeSet<&str> = resolved
        .allowed_commands
        .keys()
        .map(String::as_str)
        .collect();
    let expected: BTreeSet<&str> = APP_COMMANDS.iter().copied().collect();
    assert_eq!(
        allowed, expected,
        "resolved ACL must expose exactly APP_COMMANDS (no core/plugin commands)"
    );
    assert!(
        allowed.iter().all(|c| !c.contains(':')),
        "no plugin-namespaced command may be resolved for the main window"
    );
    for command in APP_COMMANDS {
        assert!(
            allowed_on_window(&resolved, command, "main"),
            "{command} must be invocable from the main window"
        );
        assert!(
            !allowed_on_window(&resolved, command, "other-window"),
            "{command} must not be invocable from any other window"
        );
    }
}

#[test]
fn internals_invoke_of_unapproved_commands_is_denied() {
    // What compromised frontend JavaScript reaches when it calls
    // `window.__TAURI_INTERNALS__.invoke` directly, bypassing the
    // hero_adapter.js allowlist entirely.
    let resolved = resolved_acl();
    for forbidden in [
        "evil_command",
        "open_game_location_sync", // #[tauri::command] helper, never registered
        "get_imported_playtime_sync",
        "save_game_override_sync",
        "plugin:core|window_close",
        "plugin:fs|read_text_file",
        "plugin:shell|open",
    ] {
        assert!(
            !allowed_on_window(&resolved, forbidden, "main"),
            "{forbidden} must be denied by the backend ACL"
        );
    }
}

#[test]
fn handler_manifest_and_js_allowlist_agree() {
    // main.rs generate_handler! must register exactly APP_COMMANDS.
    let main_rs =
        std::fs::read_to_string(manifest_dir().join("src/main.rs")).expect("main.rs must exist");
    let start = main_rs
        .find("generate_handler![")
        .expect("generate_handler! must exist in main.rs");
    let block = &main_rs[start..];
    let end = block.find(']').expect("handler block must close");
    let registered: BTreeSet<String> = block[..end]
        .lines()
        .filter_map(|line| line.trim().trim_end_matches(',').rsplit("::").next())
        .map(str::trim)
        .filter(|name| !name.is_empty() && *name != "generate_handler![")
        .map(str::to_owned)
        .collect();
    let expected: BTreeSet<String> = APP_COMMANDS.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        registered, expected,
        "generate_handler! drifted from APP_COMMANDS"
    );

    // The JS adapter list is only a mirror: it must never name a
    // command the backend would deny, and must cover every command
    // the frontend legitimately uses through RadialBridge.invoke.
    let adapter = std::fs::read_to_string(manifest_dir().join("ui/hero_adapter.js"))
        .expect("hero_adapter.js must exist");
    let list_start = adapter
        .find("ALLOWED_COMMANDS")
        .expect("adapter allowlist must exist");
    let list_end = adapter[list_start..]
        .find("]);")
        .expect("adapter allowlist must close");
    let list = &adapter[list_start..list_start + list_end];
    let js_commands: BTreeSet<String> = list
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    assert_eq!(
        js_commands, expected,
        "hero_adapter.js allowlist drifted from APP_COMMANDS"
    );
}

/// CSP regression (found live via WebView2 console): a `sha256-`
/// hash in `style-src` makes Chromium ignore `'unsafe-inline'`, so
/// every inline `style=` attribute is blocked — including
/// `display:none` on the settings modal overlay, which then renders
/// empty on top of the app at startup. The app legitimately relies
/// on inline style attributes (generated markup), so `style-src`
/// must carry `'unsafe-inline'` WITHOUT a hash. `script-src` keeps
/// its hero hash, and `connect-src` must allow Tauri's IPC origin
/// (`http://ipc.localhost`, the Windows custom-protocol endpoint)
/// or every invoke falls back with CSP violations.
#[test]
fn csp_allows_inline_styles_and_tauri_ipc_origin() {
    let conf: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(manifest_dir().join("tauri.conf.json")).unwrap(),
    )
    .expect("tauri.conf.json must parse");
    let csp = conf["app"]["security"]["csp"].as_str().expect("csp string");
    let directive = |name: &str| -> String {
        csp.split(';')
            .map(str::trim)
            .find(|d| d.split_whitespace().next() == Some(name))
            .unwrap_or_else(|| panic!("CSP must contain {name}"))
            .to_owned()
    };
    let style_src = directive("style-src");
    assert!(
        style_src.contains("'unsafe-inline'"),
        "style-src must allow inline styles the app generates: {style_src}"
    );
    assert!(
        !style_src.contains("sha256-"),
        "style-src hash makes Chromium ignore 'unsafe-inline' and blocks display:none overlays: {style_src}"
    );
    let connect_src = directive("connect-src");
    assert!(
        connect_src.contains("http://ipc.localhost"),
        "connect-src must allow the Tauri IPC origin: {connect_src}"
    );
    let script_src = directive("script-src");
    assert!(
        script_src.contains("'sha256-"),
        "script-src must keep the hero inline-script hash: {script_src}"
    );
}
