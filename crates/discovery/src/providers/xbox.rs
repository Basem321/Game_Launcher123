use super::common::{child_dirs, contained_join, find_named_dirs, first_exe, game, path_string};
use super::GameProvider;
use radial_core::models::DetectedGame;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct XboxProvider;

impl GameProvider for XboxProvider {
    fn name(&self) -> &'static str {
        "Xbox"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        self.discover_cancellable(&AtomicBool::new(false))
    }
    fn discover_cancellable(&self, cancel: &AtomicBool) -> Vec<DetectedGame> {
        let mut roots = find_named_dirs("XboxGames");
        if let Some(program_files) = std::env::var_os("ProgramFiles").map(std::path::PathBuf::from)
        {
            roots.push(program_files.join("XboxGames"));
        }
        let mut games = Vec::new();
        for root in roots {
            if cancel.load(Ordering::Relaxed) {
                return games;
            }
            for dir in child_dirs(&root) {
                if cancel.load(Ordering::Relaxed) {
                    return games;
                }
                let Some(dir_name) = dir.file_name().map(|n| n.to_string_lossy().into_owned())
                else {
                    continue;
                };
                if [
                    "GamingServices",
                    "XboxGameOverlay",
                    "XboxIdentityProvider",
                    "Microsoft.GamingApp",
                    "Game Bar",
                    "XboxApp",
                ]
                .iter()
                .any(|value| value.eq_ignore_ascii_case(&dir_name))
                {
                    continue;
                }
                let config = [
                    dir.join("MicrosoftGame.config"),
                    dir.join("Content").join("MicrosoftGame.config"),
                ]
                .into_iter()
                .find(|path| path.is_file());
                let xml = config
                    .as_ref()
                    .and_then(|path| std::fs::read_to_string(path).ok())
                    .unwrap_or_default();
                let title = xml_tag(&xml, "ShellTitle")
                    .or_else(|| xml_tag(&xml, "Title"))
                    .unwrap_or(dir_name.clone());
                let exe_name = xml_attribute(&xml, "Executable", "Name");
                let app_id =
                    xml_attribute(&xml, "Executable", "Id").unwrap_or_else(|| "App".into());
                let pfn = xml_tag(&xml, "MainPackageFamilyName");
                let exe = config
                    .as_ref()
                    .and_then(|path| path.parent())
                    // BUG-066: manifest Executable Name must stay inside
                    // the config's directory.
                    .and_then(|base| exe_name.as_ref().and_then(|exe| contained_join(base, exe)))
                    .filter(|path| path.is_file())
                    .or_else(|| first_exe(&dir, false));
                // BUG-067: only well-formed PFN/AppId pairs (safe chars)
                // may form an AppsFolder target; otherwise fall back
                // to the verified exe path.
                let pfn_safe = pfn.as_deref().filter(|family| {
                    !family.is_empty()
                        && family
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
                        && app_id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
                });
                let Some(target) = pfn_safe
                    .map(|family| format!(r"shell:AppsFolder\{family}!{app_id}"))
                    .or_else(|| exe.as_ref().map(|path| path_string(path)))
                else {
                    continue;
                };
                let install = path_string(&dir);
                let exe = exe.map(|path| path_string(&path)).unwrap_or_default();
                let uid = format!(
                    "Xbox_{}",
                    radial_core::naming::NameNormalizer::normalize(&dir_name)
                );
                games.push(game(&title, "Xbox", &target, &install, &exe, "", &uid));
            }
        }
        games
    }
}

fn xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let body = &xml[start..];
    let content_start = body.find('>')? + 1;
    let close = format!("</{tag}>");
    Some(
        body[content_start..]
            .split(&close)
            .next()?
            .trim()
            .to_owned(),
    )
    .filter(|value| !value.is_empty())
}

fn xml_attribute(xml: &str, element: &str, attribute: &str) -> Option<String> {
    let start = xml.find(&format!("<{element}"))?;
    let body = &xml[start..];
    let end = body.find('>')?;
    let open = format!("{attribute}=\"");
    let at = body[..end].find(&open)? + open.len();
    Some(body[at..end].split('"').next()?.to_owned()).filter(|value| !value.is_empty())
}
