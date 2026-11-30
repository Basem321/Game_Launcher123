use super::*;
use super::formatting::{summarize_action, summarize_change};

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
            },
            None => Response::Status {
                active: false,
                profile: None,
                game_pid: None,
                game_exe: None,
                changes: Vec::new(),
                rollback_pending: self.paths.journal_file.exists(),
                warnings: self.profile_warnings(),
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
        if !self.profiles.user_protected.iter().any(|x| x.eq_ignore_ascii_case(&exe)) {
            self.profiles.user_protected.push(exe.clone());
            if let Err(e) = save_profiles(&self.paths, &self.profiles) {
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
            return Response::Error {
                code: "SAVE_FAILED".into(),
                msg: format!("failed to persist profiles: {e}"),
            };
        }
        Response::Ack {
            message: format!("added '{exe}' throttle ({kbps} kbps)"),
        }
    }

    pub(super) fn build_runtime_ctx(&self, game: Option<(Option<u32>, &str)>, procs: &[process::ProcEntry]) -> RuntimeContext {
        let mut svc_names = Vec::new();
        for e in &self.catalog.entries {
            if e.kind == CatalogEntryKind::Service {
                svc_names.push(e.target.clone());
            }
        }
        let service_dependents = services::query_active_dependents(&svc_names);
        let (game_pid, game_exe, game_tree_pids) = match game {
            Some((pid, exe)) => (
                pid,
                Some(exe.to_string()),
                pid.map_or_else(Vec::new, |pid| process::collect_process_tree(pid, procs)),
            ),
            None => (None, None, Vec::new()),
        };
        RuntimeContext {
            protected: ProtectedContext {
                game_pid,
                game_exe,
                game_tree_pids,
                protected_folders: Vec::new(),
                user_protected: self.profiles.user_protected.clone(),
            },
            service_dependents,
        }
    }


}

