// Launch resolution from a trusted record (BUG-087): the ONLY path
// to ShellExecute. Frontend path/args/working-dir strings never
// reach this module; see trusted_records.rs for the trust stores.
use super::library_launch::find_executable;
use super::trusted_records::{trusted_records, TrustedRecord};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Fully validated launch derived from a [`TrustedRecord`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ResolvedLaunch {
    pub target: String,
    pub args: String,
    pub working_dir: Option<PathBuf>,
    pub name: String,
    pub unique_id: String,
    pub guard_exe: String,
}

pub(super) fn find_record(
    records: &[TrustedRecord],
    unique_id: &str,
    steam_app_id: &str,
) -> Option<TrustedRecord> {
    let uid = unique_id.trim();
    if !uid.is_empty() {
        if let Some(record) = records
            .iter()
            .find(|r| r.unique_id.eq_ignore_ascii_case(uid))
        {
            return Some(record.clone());
        }
    }
    let sid = steam_app_id.trim();
    if !sid.is_empty() && sid.parse::<u64>().is_ok_and(|id| id > 0) && sid != "480" {
        if let Some(record) = records.iter().find(|r| r.steam_app_id.trim() == sid) {
            return Some(record.clone());
        }
    }
    None
}

/// Lookup by exact recorded path (legacy open-location callers that
/// have no id): equality against stored fields only, never a
/// free-form containment allowance.
pub(super) fn find_record_by_path(records: &[TrustedRecord], path: &str) -> Option<TrustedRecord> {
    let wanted = path.trim();
    if wanted.is_empty() {
        return None;
    }
    records
        .iter()
        .find(|r| {
            r.exe_path.trim().eq_ignore_ascii_case(wanted)
                || r.launch_target.trim().eq_ignore_ascii_case(wanted)
        })
        .cloned()
}

fn canonical(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok()
}

fn within(path: &Path, root: &Path) -> bool {
    match (canonical(path), canonical(root)) {
        (Some(child), Some(base)) => child.starts_with(&base),
        _ => false,
    }
}

/// Roots a resolved file target must live in: the recorded install
/// dir, the recorded exe's folder, or a recorded folder target.
/// With no roots at all (e.g. a bare shortcut record) only the
/// exact recorded exe/shortcut path itself is allowed.
fn record_roots(record: &TrustedRecord) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if !record.install_dir.trim().is_empty() {
        roots.push(PathBuf::from(record.install_dir.trim()));
    }
    if !record.exe_path.trim().is_empty() {
        if let Some(parent) = Path::new(record.exe_path.trim()).parent() {
            roots.push(parent.to_path_buf());
        }
    }
    let launch = Path::new(record.launch_target.trim());
    if launch.is_dir() {
        roots.push(launch.to_path_buf());
    }
    roots
}

/// Canonical-aware path equality (case-insensitive on Windows via
/// canonicalization when both sides exist).
pub(super) fn same_path(a: &Path, b: &Path) -> bool {
    match (canonical(a), canonical(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy()),
    }
}

pub(crate) fn path_within_roots(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| within(path, root))
}

fn validate_launch_args(args: &str) -> Result<(), String> {
    if args.len() > 8192 {
        return Err("launch arguments are too long".to_owned());
    }
    if args.chars().any(|c| c.is_control()) {
        return Err("launch arguments contain invalid characters".to_owned());
    }
    Ok(())
}

fn resolve_working_dir(record: &TrustedRecord, target_file: Option<&Path>) -> Option<PathBuf> {
    let roots = record_roots(record);
    let mut candidates: Vec<PathBuf> = Vec::new();
    for raw in [&record.working_dir, &record.install_dir] {
        if !raw.trim().is_empty() {
            candidates.push(PathBuf::from(raw.trim()));
        }
    }
    if let Some(parent) = target_file.and_then(Path::parent) {
        candidates.push(parent.to_path_buf());
    }
    if !record.exe_path.trim().is_empty() {
        if let Some(parent) = Path::new(record.exe_path.trim()).parent() {
            candidates.push(parent.to_path_buf());
        }
    }
    candidates.into_iter().find(|candidate| {
        candidate.is_dir() && (roots.is_empty() || path_within_roots(candidate, &roots))
    })
}

/// Derive a validated launch from one trusted record. This is the
/// ONLY path to ShellExecute: frontend path/args/working-dir
/// strings never reach it.
pub(super) fn resolve_from_record(record: &TrustedRecord) -> Result<ResolvedLaunch, String> {
    validate_launch_args(&record.launch_args)?;
    let requested = if !record.launch_target.trim().is_empty() {
        record.launch_target.trim().to_owned()
    } else {
        record.exe_path.trim().to_owned()
    };
    let roots = record_roots(record);
    let allow_exact_recorded = |path: &Path| {
        (!record.exe_path.trim().is_empty() && same_path(path, Path::new(record.exe_path.trim())))
            || (!record.launch_target.trim().is_empty()
                && same_path(path, Path::new(record.launch_target.trim())))
    };

    let mut file_target: Option<String> = None;
    let mut shell_target: Option<String> = None;
    if !requested.is_empty() {
        let requested_path = PathBuf::from(&requested);
        let resolved = if requested_path.is_dir() {
            find_executable(&requested_path)
                .ok_or_else(|| "no executable found in the registered game folder".to_owned())?
        } else {
            requested.clone()
        };
        let resolved_path = PathBuf::from(&resolved);
        if resolved_path.exists() {
            crate::launch_target::validate_file_target(&resolved_path)?;
            let allowed = path_within_roots(&resolved_path, &roots)
                || (roots.is_empty() && allow_exact_recorded(&resolved_path));
            if !allowed {
                return Err("launch target is outside the registered game folder".to_owned());
            }
            file_target = Some(resolved);
        } else if crate::launch_target::is_shell_target(&requested) {
            crate::launch_target::validate_shell_target(&requested)?;
            shell_target = Some(requested.clone());
        }
    }
    if file_target.is_none() && shell_target.is_none() {
        let sid = record.steam_app_id.trim();
        let steam_ok = sid.parse::<u64>().is_ok_and(|id| id > 0) && sid != "480";
        if steam_ok {
            let target = format!("steam://rungameid/{sid}");
            crate::launch_target::validate_shell_target(&target)?;
            shell_target = Some(target);
        }
    }
    let target = match (file_target, shell_target) {
        (Some(file), _) => file,
        (None, Some(shell)) => shell,
        (None, None) => {
            return Err(format!(
                "registered game '{}' has no valid launch target",
                record.name
            ))
        }
    };
    let target_path = PathBuf::from(&target);
    let working_dir = resolve_working_dir(
        record,
        target_path.is_file().then_some(target_path.as_path()),
    );
    let guard_exe = if !record.exe_path.trim().is_empty() {
        record.exe_path.trim().to_owned()
    } else if target.to_ascii_lowercase().ends_with(".exe") {
        target.clone()
    } else {
        String::new()
    };
    Ok(ResolvedLaunch {
        target,
        args: record.launch_args.clone(),
        working_dir,
        name: if record.name.trim().is_empty() {
            "Game".to_owned()
        } else {
            record.name.clone()
        },
        unique_id: record.unique_id.clone(),
        guard_exe,
    })
}

static ROOTS_CACHE: OnceLock<Mutex<(Instant, Vec<PathBuf>)>> = OnceLock::new();

/// Cached record roots for path-confinement checks elsewhere
/// (60 s TTL; the underlying stores are re-read on refresh).
pub(crate) fn trusted_roots_cached() -> Vec<PathBuf> {
    let cache = ROOTS_CACHE
        .get_or_init(|| Mutex::new((Instant::now() - Duration::from_secs(61), Vec::new())));
    let mut guard = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.0.elapsed() >= Duration::from_secs(60) {
        let mut roots = vec![super::data_dir()];
        if let Some(documents) = dirs::document_dir() {
            roots.push(documents.join("Game Groups"));
        }
        for record in trusted_records() {
            roots.extend(record_roots(&record));
            for raw in [&record.exe_path, &record.launch_target] {
                if let Some(parent) = Path::new(raw.trim()).parent() {
                    if !parent.as_os_str().is_empty() {
                        roots.push(parent.to_path_buf());
                    }
                }
            }
        }
        guard.0 = Instant::now();
        guard.1 = roots;
    }
    guard.1.clone()
}
