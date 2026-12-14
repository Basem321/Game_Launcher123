use super::formatting::{summarize_action, summarize_change};
use super::*;

/// Builds a non-blocking status snapshot from the atomically persisted journal.
/// This lets IPC Status requests remain responsive while an actuator holds the
/// engine mutex.
pub(crate) fn status_response_from_disk(paths: &GuardPaths, base_warnings: &[String]) -> Response {
    let mut warnings = base_warnings.to_vec();
    let raw = match fs::read_to_string(&paths.journal_file) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return inactive_status(false, warnings);
        }
        Err(error) => {
            warnings.push(format!("journal status unavailable: {error}"));
            return inactive_status(true, warnings);
        }
    };

    let journal = match serde_json::from_str::<Journal>(&raw) {
        Ok(journal) => journal,
        Err(error) => {
            warnings.push(format!(
                "journal status unavailable: invalid journal: {error}"
            ));
            return inactive_status(true, warnings);
        }
    };
    match journal.state {
        JournalState::Open => Response::Status {
            active: true,
            profile: Some(journal.profile),
            game_pid: journal.game.pid,
            game_exe: Some(journal.game.exe),
            changes: journal.changes.iter().map(summarize_change).collect(),
            rollback_pending: false,
            warnings,
            adaptive: None,
        },
        JournalState::RolledBack => inactive_status(false, warnings),
    }
}

fn inactive_status(rollback_pending: bool, warnings: Vec<String>) -> Response {
    Response::Status {
        active: false,
        profile: None,
        game_pid: None,
        game_exe: None,
        changes: Vec::new(),
        rollback_pending,
        warnings,
        adaptive: None,
    }
}

impl GuardEngine {
    pub(super) fn status_response(&self) -> Response {
        match &self.active_journal {
            Some(j) => Response::Status {
                active: true,
                profile: Some(j.profile.clone()),
                game_pid: j.game.pid,
                game_exe: Some(j.game.exe.clone()),
                changes: j.changes.iter().map(summarize_change).collect(),
                rollback_pending: false,
                warnings: self.profile_warnings(),
                adaptive: self
                    .adaptive
                    .as_ref()
                    .map(|controller| Box::new(controller.report())),
            },
            None => Response::Status {
                active: false,
                profile: None,
                game_pid: None,
                game_exe: None,
                changes: Vec::new(),
                rollback_pending: self.paths.journal_file.exists(),
                warnings: self.profile_warnings(),
                adaptive: self
                    .adaptive
                    .as_ref()
                    .map(|controller| Box::new(controller.report())),
            },
        }
    }

    pub(super) fn dry_run(&self, profile: &str) -> Response {
        let procs = process::snapshot_processes().unwrap_or_default();
        let runtime_ctx = self.build_runtime_ctx(None, &procs);
        match PolicyEngine::plan(&self.catalog, &self.profiles, profile, &runtime_ctx) {
            Ok(plan) => Response::DryRunReport {
                would_touch: plan.actions.iter().map(summarize_action).collect(),
                skipped: plan
                    .skipped
                    .into_iter()
                    .map(|s| format!("{}: {}", s.target, s.reason))
                    .collect(),
                warnings: plan.warnings,
            },
            Err(e) => Response::Error {
                code: "INVALID_PROFILE".into(),
                msg: e.to_string(),
            },
        }
    }

    pub(super) fn add_user_protected(&mut self, exe: String) -> Response {
        if self.profiles_unreadable {
            return Response::Error {
                code: "PROFILES_UNREADABLE".into(),
                msg: "cannot modify profiles while profiles.json is unreadable".into(),
            };
        }
        if !self
            .profiles
            .user_protected
            .iter()
            .any(|x| x.eq_ignore_ascii_case(&exe))
        {
            self.profiles.user_protected.push(exe.clone());
            if let Err(e) = save_profiles(&self.paths, &self.profiles) {
                // BUG-004: revert the in-memory mutation so memory and
                // disk stay consistent after a failed save.
                self.profiles.user_protected.pop();
                return Response::Error {
                    code: "SAVE_FAILED".into(),
                    msg: format!("failed to persist profiles: {e}"),
                };
            }
        }
        Response::Ack {
            message: format!("added '{exe}' to user protected list"),
        }
    }

    pub(super) fn add_user_throttle(&mut self, exe: String, kbps: u32) -> Response {
        if self.profiles_unreadable {
            return Response::Error {
                code: "PROFILES_UNREADABLE".into(),
                msg: "cannot modify profiles while profiles.json is unreadable".into(),
            };
        }
        let pctx = ProtectedContext {
            user_protected: self.profiles.user_protected.clone(),
            ..Default::default()
        };
        if ProtectedList::is_protected_exe(&exe, None, None, &pctx) {
            return Response::Error {
                code: "PROTECTED_TARGET".into(),
                msg: format!("'{exe}' is on the Deny List or UserProtected list"),
            };
        }
        let kbps = kbps.max(16);
        let previous_kbps = self
            .profiles
            .user_throttles
            .iter()
            .find(|t| t.exe.eq_ignore_ascii_case(&exe))
            .map(|t| t.kbps);
        if let Some(existing) = self
            .profiles
            .user_throttles
            .iter_mut()
            .find(|t| t.exe.eq_ignore_ascii_case(&exe))
        {
            existing.kbps = kbps;
        } else {
            self.profiles.user_throttles.push(ThrottleSpec {
                exe: exe.clone(),
                kbps,
            });
        }
        if let Err(e) = save_profiles(&self.paths, &self.profiles) {
            // BUG-004: revert the in-memory mutation on save failure.
            match previous_kbps {
                Some(old) => {
                    if let Some(existing) = self
                        .profiles
                        .user_throttles
                        .iter_mut()
                        .find(|t| t.exe.eq_ignore_ascii_case(&exe))
                    {
                        existing.kbps = old;
                    }
                }
                None => {
                    self.profiles.user_throttles.pop();
                }
            }
            return Response::Error {
                code: "SAVE_FAILED".into(),
                msg: format!("failed to persist profiles: {e}"),
            };
        }
        Response::Ack {
            message: format!("added '{exe}' throttle ({kbps} kbps)"),
        }
    }

    pub(super) fn build_runtime_ctx(
        &self,
        game: Option<(Option<u32>, &str)>,
        procs: &[process::ProcEntry],
    ) -> RuntimeContext {
        let mut svc_names = Vec::new();
        for e in &self.catalog.entries {
            if e.kind == CatalogEntryKind::Service {
                svc_names.push(e.target.clone());
            }
        }
        let (service_dependents, service_dependent_errors) =
            services::query_active_dependents(&svc_names);
        let (game_pid, game_exe, game_tree_pids) = match game {
            Some((pid, exe)) => (
                pid,
                Some(exe.to_string()),
                pid.map_or_else(Vec::new, |pid| process::collect_process_tree(pid, procs)),
            ),
            None => (None, None, Vec::new()),
        };
        let protected_folders = game_pid
            .and_then(process::process_image_path)
            .and_then(|path| {
                let normalized = ProtectedList::normalize_path(&path);
                let (folder, _) = normalized.rsplit_once('/')?;
                (!folder.is_empty()).then(|| folder.to_owned())
            })
            .into_iter()
            .collect();
        RuntimeContext {
            protected: ProtectedContext {
                game_pid,
                game_exe,
                game_tree_pids,
                protected_folders,
                user_protected: self.profiles.user_protected.clone(),
            },
            service_dependents,
            service_dependent_errors,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::status_response_from_disk;
    use crate::paths::{new_session_id, GuardPaths};
    use radial_core::guard::{GameRef, Journal};
    use radial_ipc::Response;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn disk_status_reads_open_journal_and_marks_corrupt_journal_pending() {
        let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!("status-{}", new_session_id(900)));
        let paths = GuardPaths::from_data_dir(data_dir.clone());
        fs::create_dir_all(&data_dir).unwrap();
        let journal = Journal::new(
            "status-session".into(),
            "2026-12-05T00:00:00Z".into(),
            "balanced".into(),
            GameRef {
                pid: Some(42),
                exe: "game.exe".into(),
            },
        );
        fs::write(&paths.journal_file, serde_json::to_vec(&journal).unwrap()).unwrap();

        assert!(matches!(
            status_response_from_disk(&paths, &[]),
            Response::Status {
                active: true,
                profile: Some(profile),
                game_pid: Some(42),
                game_exe: Some(exe),
                ..
            } if profile == "balanced" && exe == "game.exe"
        ));

        fs::write(&paths.journal_file, b"not-json").unwrap();
        assert!(matches!(
            status_response_from_disk(&paths, &[]),
            Response::Status { active: false, rollback_pending: true, warnings, .. }
                if warnings.iter().any(|warning| warning.contains("invalid journal"))
        ));

        fs::remove_dir_all(data_dir).unwrap();
    }
}
