use super::common::{
    child_dirs, find_named_dirs, first_exe, game, path_string, percent_encode, program_files,
};
use super::GameProvider;
use crate::registry::{enum_subkeys, read_reg_string};
use radial_core::models::DetectedGame;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

const REGISTRY_PATHS: &[&str] = &[
    r"SOFTWARE\WOW6432Node\Electronic Arts\EA Desktop\InstallSuccessful",
    r"SOFTWARE\Electronic Arts\EA Desktop\InstallSuccessful",
    r"SOFTWARE\WOW6432Node\EA Games",
];

pub struct EaProvider;

impl GameProvider for EaProvider {
    fn name(&self) -> &'static str {
        "EA"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        self.discover_cancellable(&AtomicBool::new(false))
    }
    fn discover_cancellable(&self, cancel: &AtomicBool) -> Vec<DetectedGame> {
        let mut games = Vec::new();
        let mut seen = Vec::new();
        for root in REGISTRY_PATHS {
            if cancel.load(Ordering::Relaxed) {
                return games;
            }
            for id in enum_subkeys(HKEY_LOCAL_MACHINE, root) {
                if cancel.load(Ordering::Relaxed) {
                    return games;
                }
                let key = format!("{root}\\{id}");
                let Some(install) = read_reg_string(HKEY_LOCAL_MACHINE, &key, "Install Dir")
                    .or_else(|| read_reg_string(HKEY_LOCAL_MACHINE, &key, "Install Directory"))
                else {
                    continue;
                };
                if !std::path::Path::new(&install).is_dir() {
                    continue;
                }
                let name = std::path::Path::new(&install)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                let exe = first_exe(std::path::Path::new(&install), true)
                    .map(|p| path_string(&p))
                    .unwrap_or_default();
                seen.push(install.clone());
                games.push(game(
                    &name,
                    "EA",
                    &format!("origin://launchgame/{}", percent_encode(&id)),
                    &install,
                    &exe,
                    "",
                    &format!("EA_{id}"),
                ));
            }
        }
        let mut roots = program_files()
            .into_iter()
            .flat_map(|base| [base.join("Origin Games"), base.join("EA Games")])
            .collect::<Vec<_>>();
        roots.extend(find_named_dirs("Origin Games"));
        roots.extend(find_named_dirs("EA Games"));
        for root in roots {
            if cancel.load(Ordering::Relaxed) {
                return games;
            }
            for dir in child_dirs(&root) {
                if cancel.load(Ordering::Relaxed) {
                    return games;
                }
                let path = path_string(&dir);
                if seen
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(&path))
                {
                    continue;
                }
                let Some(exe) = first_exe(&dir, true) else {
                    continue;
                };
                let name = dir.file_name().unwrap_or_default().to_string_lossy();
                games.push(game(
                    &name,
                    "EA",
                    &path_string(&exe),
                    &path,
                    &path_string(&exe),
                    "",
                    &format!(
                        "EA_{}",
                        radial_core::naming::NameNormalizer::normalize(&name)
                    ),
                ));
            }
        }
        games
    }
}
