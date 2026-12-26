include!("src/command_manifest.rs");

fn main() {
    // BUG-104 (backend enforcement): declaring the app command
    // manifest makes tauri-build autogenerate per-command
    // `allow-<command>` permissions and embed an app ACL manifest.
    // With that manifest present the Tauri runtime rejects any
    // `__TAURI_INTERNALS__.invoke` whose command the calling
    // window's capability does not resolve — compromised frontend
    // JavaScript cannot bypass this by calling the internals
    // directly. The matching capability lives in
    // `capabilities/default.json` (main window only).
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(APP_COMMANDS)),
    )
    .expect("failed to run tauri-build");

    // Embed a build stamp supplied by build.ps1 so `--self-test` and
    // `--version` can distinguish fresh builds from stale Setup.exe copies.
    println!("cargo:rerun-if-env-changed=RADIAL_BUILD_STAMP");
    let stamp = std::env::var("RADIAL_BUILD_STAMP")
        .ok()
        .filter(|s| !s.trim().is_empty() && !s.contains('\n'))
        .unwrap_or_else(|| "dev-local".to_string());
    println!("cargo:rustc-env=RADIAL_BUILD_STAMP={stamp}");
}
