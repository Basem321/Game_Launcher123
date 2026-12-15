fn main() {
    // Embed the shared Radial Launcher icon so Explorer and the tray can
    // load the real application icon instead of Windows' stock icons.
    let icon = "../launcher-ui/icons/icon.ico";
    println!("cargo:rerun-if-changed={icon}");
    let mut res = tauri_winres::WindowsResource::new();
    res.set_icon(icon)
        .set("FileDescription", "Radial Guard Agent");
    res.compile()
        .expect("failed to compile guard-agent Windows resources");
}
