use radial_core::models::DetectedGame;
use radial_core::naming::NameNormalizer;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub fn game(
    name: &str,
    source: &str,
    target: &str,
    install: &str,
    exe: &str,
    app_id: &str,
    uid: &str,
) -> DetectedGame {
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

pub fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).map(PathBuf::from)
}

pub fn program_files() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .into_iter()
        .filter_map(env_path)
        .collect()
}

pub fn fixed_drive_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for letter in b'A'..=b'Z' {
        let root = format!("{}:\\", char::from(letter));
        let wide: Vec<u16> = OsStr::new(&root).encode_wide().chain(Some(0)).collect();
        if unsafe { GetDriveTypeW(wide.as_ptr()) } == 3 {
            roots.push(PathBuf::from(root));
        }
    }
    roots
}

pub fn find_named_dirs(name: &str) -> Vec<PathBuf> {
    fixed_drive_roots()
        .into_iter()
        .map(|root| root.join(name))
        .filter(|path| path.is_dir())
        .collect()
}

pub fn child_dirs(path: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|entry| entry.is_dir())
        .collect()
}

pub fn top_level_exe(path: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(path).ok()?;
    select_primary_exe(
        entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect(),
        None,
    )
}

pub fn first_exe(path: &Path, one_level: bool) -> Option<PathBuf> {
    let mut candidates = exe_files(path);
    if one_level {
        for child in child_dirs(path) {
            candidates.extend(exe_files(&child));
        }
    }
    select_primary_exe(candidates, Some(path.file_name()?.to_str()?))
}

pub fn primary_game_exe(path: &Path, game_name: &str) -> Option<PathBuf> {
    let mut candidates = exe_files(path);
    let mut binary_dirs = vec![path.join("Binaries").join("Win64")];
    binary_dirs.extend(
        child_dirs(path)
            .into_iter()
            .map(|child| child.join("Binaries").join("Win64")),
    );
    for binary_dir in binary_dirs {
        if let Ok(entries) = std::fs::read_dir(binary_dir) {
            candidates.extend(
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|exe| {
                        exe.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| {
                                name.to_ascii_lowercase().ends_with("-shipping.exe")
                            })
                    }),
            );
        }
    }
    select_primary_exe(candidates, Some(game_name))
}

fn exe_files(path: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        // BUG-073: a DIRECTORY named *.exe is not an executable candidate.
        .filter(|entry| {
            entry.is_file()
                && entry
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        })
        .collect()
}

pub fn select_primary_exe(
    mut candidates: Vec<PathBuf>,
    preferred_name: Option<&str>,
) -> Option<PathBuf> {
    let preferred = normalize_name(preferred_name.unwrap_or_default());
    candidates.retain(|path| {
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            && !is_helper_exe(path)
    });
    // BUG-081: stat each candidate once up front instead of per comparison.
    let mut scored: Vec<(PathBuf, (bool, bool, bool, u64))> = candidates
        .into_iter()
        .map(|path| {
            let stem = path
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or_default();
            let normalized_stem = normalize_name(stem);
            let shipping = is_shipping_binary(&path);
            let name_match = !preferred.is_empty() && normalized_stem.starts_with(&preferred);
            let non_launcher = !stem.to_ascii_lowercase().contains("launcher");
            let size = path.metadata().map(|m| m.len()).unwrap_or_default();
            (path, (shipping, name_match, non_launcher, size))
        })
        .collect();
    scored.sort_by(|(left, left_score), (right, right_score)| {
        right_score.cmp(left_score).then_with(|| {
            left.to_string_lossy()
                .to_lowercase()
                .cmp(&right.to_string_lossy().to_lowercase())
        })
    });
    scored.into_iter().map(|(path, _)| path).next()
}

fn normalize_name(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_shipping_binary(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let shipping_name = stem.ends_with("-win64-shipping") || stem.ends_with("-shipping");
    shipping_name
        && path
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase()
            .contains("/binaries/win64/")
}

pub fn is_helper_exe(path: &Path) -> bool {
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
        || stem
            .split(['_', '-'])
            .any(|token| {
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

pub fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Joins `relative` onto `base` only when the lexical result stays
/// inside `base` (BUG-066): absolute relatives and `..` escapes from
/// manifest-controlled values (Steam installdir, Epic launch exe,
/// Xbox executable names) are refused.
pub fn contained_join(base: &Path, relative: &str) -> Option<PathBuf> {
    let rel = Path::new(relative);
    if rel.is_absolute() {
        return None;
    }
    fn components(path: &Path) -> Vec<std::path::Component<'_>> {
        path.components().collect()
    }
    let mut resolved: Vec<std::path::Component<'_>> = components(base);
    for component in rel.components() {
        match component {
            std::path::Component::Normal(_) => resolved.push(component),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => match resolved.last() {
                Some(std::path::Component::Normal(_)) => {
                    resolved.pop();
                }
                _ => return None,
            },
            std::path::Component::RootDir | std::path::Component::Prefix(_) => return None,
        }
    }
    let base_components = components(base);
    if resolved.len() < base_components.len()
        || resolved[..base_components.len()] != base_components[..]
    {
        return None;
    }
    // Rebuild ensuring we never popped into/below the base root frame:
    // a `..` that popped a base component is caught by len check above
    // only when the result would be shorter than base; exact-base
    // results (dir itself) are allowed.
    let mut out = PathBuf::new();
    for c in &resolved {
        out.push(c.as_os_str());
    }
    Some(out)
}

/// Percent-encodes a URI path/query segment (BUG-067).
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[link(name = "kernel32")]
extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
}
