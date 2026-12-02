use radial_core::models::DetectedGame;
use radial_core::naming::NameNormalizer;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub fn game(name: &str, source: &str, target: &str, install: &str, exe: &str, app_id: &str, uid: &str) -> DetectedGame {
    DetectedGame {
        name: NameNormalizer::clean_display(name),
        source: source.into(),
        launch_target: target.into(),
        launch_args: String::new(),
        install_dir: install.into(),
        exe_path: exe.into(),
        steam_app_id: app_id.into(),
        unique_id: uid.into(),
        raw_name: None,
    }
}

pub fn env_path(key: &str) -> Option<PathBuf> { std::env::var_os(key).map(PathBuf::from) }

pub fn program_files() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .into_iter().filter_map(env_path).collect()
}

pub fn fixed_drive_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for letter in b'A'..=b'Z' {
        let root = format!("{}:\\", char::from(letter));
        let wide: Vec<u16> = OsStr::new(&root).encode_wide().chain(Some(0)).collect();
        if unsafe { GetDriveTypeW(wide.as_ptr()) } == 3 { roots.push(PathBuf::from(root)); }
    }
    roots
}

pub fn find_named_dirs(name: &str) -> Vec<PathBuf> {
    fixed_drive_roots().into_iter().map(|root| root.join(name)).filter(|path| path.is_dir()).collect()
}

pub fn child_dirs(path: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(path) else { return Vec::new() };
    entries.filter_map(Result::ok).map(|entry| entry.path()).filter(|entry| entry.is_dir()).collect()
}

pub fn top_level_exe(path: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(path).ok()?;
    entries.filter_map(Result::ok).map(|entry| entry.path()).find(|entry| {
        entry.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) && !is_helper_exe(entry)
    })
}

pub fn first_exe(path: &Path, one_level: bool) -> Option<PathBuf> {
    top_level_exe(path).or_else(|| one_level.then(|| child_dirs(path).into_iter().find_map(|child| top_level_exe(&child))).flatten())
}

pub fn is_helper_exe(path: &Path) -> bool {
    let stem = path.file_stem().and_then(|value| value.to_str()).unwrap_or("").to_ascii_lowercase();
    ["unins", "uninstall", "crashreport", "crash_report", "crashhandler", "dxsetup", "vcredist", "easyanticheat", "installer"]
        .iter().any(|part| stem.contains(part))
}

pub fn path_string(path: &Path) -> String { path.to_string_lossy().into_owned() }

#[link(name = "kernel32")]
extern "system" { fn GetDriveTypeW(root: *const u16) -> u32; }
