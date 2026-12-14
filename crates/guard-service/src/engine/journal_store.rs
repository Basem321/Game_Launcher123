use super::*;

impl GuardEngine {
    /// Corrupt primary journal (BUG-003): try the validated `.bak` snapshot
    /// first. `persist_journal` keeps `.bak` one snapshot behind, so a
    /// recovered backup may miss the very last journaled change â€” that gap
    /// is logged explicitly rather than hidden behind "backup exists".
    /// With no usable backup, preserve the corrupt bytes atomically over
    /// the (invalid/missing) `.bak` and leave the primary untouched so the
    /// pending state stays visible to Status and an administrator.
    pub(super) fn recover_corrupt_journal(&mut self, corrupt_bytes: &[u8]) {
        let backup = self.paths.journal_file.with_extension("json.bak");
        let backup_journal = fs::read(&backup)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Journal>(&bytes).ok());
        match backup_journal {
            Some(journal) if journal.state == JournalState::Open => {
                log_msg(
                    &self.paths.log_file,
                    &format!(
                        "CORRUPT journal.json on startup; recovered {} changes from journal.json.bak (may lag the newest change)",
                        journal.changes.len()
                    ),
                );
                self.active_journal = Some(journal);
                let errs = self.rollback_active();
                *self
                    .active_game_exe
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                if !errs.is_empty() {
                    log_msg(
                        &self.paths.log_file,
                        &format!("Recovery warnings: {}", errs.join("; ")),
                    );
                }
                return;
            }
            Some(journal) if journal.state == JournalState::RolledBack => {
                log_msg(
                    &self.paths.log_file,
                    &format!(
                        "CORRUPT journal.json on startup; backup shows session {} already rolled back; removing corrupt primary",
                        journal.session_id
                    ),
                );
                let _ = fs::remove_file(&self.paths.journal_file);
                self.remove_journal_backup();
                return;
            }
            _ => {}
        }
        // No usable backup: archive the corrupt bytes atomically. The .bak
        // slot is invalid or missing here, so replacing it cannot destroy a
        // valid snapshot (the old code suppressed this whenever any .bak
        // file merely existed, valid or not).
        match write_atomic_fsync(&backup, corrupt_bytes) {
            Ok(()) => log_msg(
                &self.paths.log_file,
                &format!(
                    "CORRUPT journal.json found on startup; leaving intact and preserving corrupt bytes in {}",
                    backup.display()
                ),
            ),
            Err(e) => log_msg(
                &self.paths.log_file,
                &format!("CORRUPT journal.json found on startup; leaving intact (archive failed: {e})"),
            ),
        }
    }

    /// Removes `journal.json.bak` after a confirmed completed rollback.
    /// Best-effort but logged: a leftover backup must never outlive the
    /// recovery it backed up (it would otherwise be mistaken for state).
    pub(crate) fn remove_journal_backup(&self) {
        let backup = self.paths.journal_file.with_extension("json.bak");
        match fs::remove_file(&backup) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => log_msg(
                &self.paths.log_file,
                &format!("failed to remove journal backup {}: {e}", backup.display()),
            ),
        }
    }

    pub(super) fn persist_journal(&self, journal: &Journal) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(journal)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let backup = self.paths.journal_file.with_extension("json.bak");
        // Snapshot the previous journal into .bak only when it is itself a
        // valid journal â€” a corrupt primary must never overwrite the last
        // known-good backup. Backup failures are logged but non-fatal: the
        // primary write below is the durability-critical operation, and
        // reporting failure after it succeeded made callers roll back
        // in-memory state that was in fact durably persisted (BUG-004).
        let mut previous_valid = false;
        if self.paths.journal_file.exists() {
            if let Ok(prev) = fs::read(&self.paths.journal_file) {
                if serde_json::from_slice::<Journal>(&prev).is_ok() {
                    previous_valid = true;
                    if let Err(e) = write_atomic_fsync(&backup, &prev) {
                        log_msg(
                            &self.paths.log_file,
                            &format!("journal backup write failed (continuing): {e}"),
                        );
                    }
                }
            }
        }
        write_atomic_fsync(&self.paths.journal_file, &bytes)?;
        if !previous_valid {
            if let Err(e) = write_atomic_fsync(&backup, &bytes) {
                log_msg(
                    &self.paths.log_file,
                    &format!("journal backup write failed (continuing): {e}"),
                );
            }
        }
        Ok(())
    }
}
