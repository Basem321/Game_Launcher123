//! Bounded route preview/apply/restore state machine over injectable backend.

use super::{
    JournalStore, RouteBackend, RouteEntry, RouteJournal, RoutePreview, RouteRecord,
    RouteRecordState, RouteSpec, MAX_JOURNAL_RECORDS, OWNER_MARKER, PREVIEW_TTL_MS,
};
use crate::error::{EngineError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
struct PendingPreview {
    token: String,
    spec: RouteSpec,
    expires_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteApplyReport {
    pub spec: RouteSpec,
    pub state: RouteRecordState,
    pub journal_records: usize,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteRestoreFailure {
    pub spec: RouteSpec,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteRestoreReport {
    pub restored: Vec<RouteSpec>,
    pub cleared_absent: Vec<RouteSpec>,
    pub failed: Vec<RouteRestoreFailure>,
    pub remaining_owned: usize,
    pub ignored_foreign_records: usize,
}

pub struct RouteService {
    backend: Box<dyn RouteBackend + Send>,
    store: Box<dyn JournalStore + Send>,
    previews: Vec<PendingPreview>,
}

impl RouteService {
    pub fn new(backend: Box<dyn RouteBackend + Send>, store: Box<dyn JournalStore + Send>) -> Self {
        Self {
            backend,
            store,
            previews: Vec::new(),
        }
    }

    pub fn preview(&mut self, spec: RouteSpec, now_ms: u64) -> Result<RoutePreview> {
        spec.validate_host_route()?;
        self.previews.retain(|preview| preview.expires_ms > now_ms);
        let journal = self.load_journal()?;
        let owned = journal
            .active_owned()
            .find(|record| record.spec.same_prefix(&entry(&spec)));
        let routes = self.backend.list_routes()?;
        let conflicts: Vec<RouteEntry> = routes
            .into_iter()
            .filter(|entry| spec.same_prefix(entry))
            .collect();
        let requires_elevation = !self.backend.is_elevated();
        let (can_apply, blocking_reason, token, expires_ms) = if owned.is_some() {
            (
                false,
                Some(
                    "an owned route journal record already exists for this host prefix; restore owned routes first"
                        .into(),
                ),
                String::new(),
                now_ms,
            )
        } else if !conflicts.is_empty() {
            (
                false,
                Some(
                    "an existing route for this host prefix is not owned by Network Path; refusing to modify it"
                        .into(),
                ),
                String::new(),
                now_ms,
            )
        } else {
            let token = random_token()?;
            let expires_ms = now_ms.saturating_add(PREVIEW_TTL_MS);
            if self.previews.len() >= 16 {
                self.previews.remove(0);
            }
            self.previews.push(PendingPreview {
                token: token.clone(),
                spec: spec.clone(),
                expires_ms,
            });
            (true, None, token, expires_ms)
        };
        let mut warnings = Vec::new();
        if requires_elevation {
            warnings.push("administrator elevation is required before applying".into());
        }
        warnings.push("only an individual host route is ever created or deleted".into());
        Ok(RoutePreview {
            spec,
            conflicts,
            can_apply,
            blocking_reason,
            requires_elevation,
            confirmation_token: token,
            expires_ms,
            warnings,
        })
    }

    pub fn apply(&mut self, confirmation_token: &str, now_ms: u64) -> Result<RouteApplyReport> {
        if confirmation_token.is_empty() {
            return Err(EngineError::invalid("confirmation token is required"));
        }
        let Some(index) = self
            .previews
            .iter()
            .position(|preview| preview.token == confirmation_token && preview.expires_ms > now_ms)
        else {
            return Err(EngineError::new(
                "InvalidConfirmationToken",
                "confirmation token is missing, expired, or does not match a preview",
            ));
        };
        let spec = self.previews[index].spec.clone();
        spec.validate_host_route()?;
        if !self.backend.is_elevated() {
            return Err(EngineError::new(
                "ElevationRequired",
                "creating a host route requires administrator elevation",
            ));
        }
        let mut journal = self.load_journal()?;
        if let Some(record) = journal
            .active_owned()
            .find(|record| record.spec.same_prefix(&entry(&spec)))
        {
            return Err(EngineError::new(
                "RouteAlreadyOwned",
                format!(
                    "journal already owns this prefix in state {:?}; restore first",
                    record.state
                ),
            ));
        }
        let conflicts: Vec<RouteEntry> = self
            .backend
            .list_routes()?
            .into_iter()
            .filter(|entry| spec.same_prefix(entry))
            .collect();
        if !conflicts.is_empty() {
            return Err(EngineError::new(
                "RouteConflict",
                "an existing route now conflicts with the previewed host route",
            ));
        }
        if journal.records.len() >= MAX_JOURNAL_RECORDS {
            return Err(EngineError::new(
                "RouteJournalFull",
                "route journal is full; restore owned routes before adding more",
            ));
        }
        self.previews.remove(index);
        journal.records.push(RouteRecord {
            marker: OWNER_MARKER.into(),
            state: RouteRecordState::Pending,
            spec: spec.clone(),
            created_ms: now_ms,
            applied_ms: None,
        });
        // Durable journal write must complete before any OS mutation.
        self.store.save_journal(&journal)?;
        if let Err(error) = self.backend.create_host_route(&spec) {
            return Err(EngineError::new(
                error.code,
                format!(
                    "route creation failed; pending journal record retained for explicit restore: {}",
                    error.message
                ),
            ));
        }
        let record = journal
            .records
            .last_mut()
            .expect("pending record was just appended");
        record.state = RouteRecordState::Applied;
        record.applied_ms = Some(now_ms);
        let journal_records = journal.records.len();
        self.store.save_journal(&journal)?;
        Ok(RouteApplyReport {
            spec,
            state: RouteRecordState::Applied,
            journal_records,
            message: "Owned host route created after journal persistence; restore is explicit"
                .into(),
        })
    }

    pub fn restore(&mut self, _now_ms: u64) -> Result<RouteRestoreReport> {
        let mut journal = self.load_journal()?;
        let ignored_foreign_records = journal
            .records
            .iter()
            .filter(|record| !record.owned())
            .count();
        let mut restored = Vec::new();
        let mut cleared_absent = Vec::new();
        let mut failed = Vec::new();
        for index in (0..journal.records.len()).rev() {
            if !journal.records[index].owned() {
                continue;
            }
            let spec = journal.records[index].spec.clone();
            match self.backend.delete_host_route(&spec) {
                Ok(()) => {
                    journal.records.remove(index);
                    restored.push(spec);
                    self.store.save_journal(&journal)?;
                }
                Err(error) if error.code == "RouteNotFound" => {
                    journal.records.remove(index);
                    cleared_absent.push(spec);
                    self.store.save_journal(&journal)?;
                }
                Err(error) => failed.push(RouteRestoreFailure {
                    spec,
                    code: error.code,
                    message: error.message,
                }),
            }
        }
        Ok(RouteRestoreReport {
            restored,
            cleared_absent,
            failed,
            remaining_owned: journal.active_owned().count(),
            ignored_foreign_records,
        })
    }

    pub fn owned_routes(&self) -> Result<Vec<RouteRecord>> {
        Ok(self.load_journal()?.active_owned().cloned().collect())
    }

    fn load_journal(&self) -> Result<RouteJournal> {
        let journal = self.store.load_journal()?;
        journal.validate()?;
        Ok(journal)
    }
}

fn entry(spec: &RouteSpec) -> RouteEntry {
    RouteEntry {
        destination: spec.destination,
        prefix_len: spec.prefix_len,
        interface_index: spec.interface_index,
        next_hop: spec.next_hop,
        metric: spec.metric,
    }
}

fn random_token() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|_| EngineError::new("RandomnessFailed", "OS randomness was unavailable"))?;
    let mut token = String::with_capacity(32);
    for byte in bytes {
        token.push_str(&format!("{byte:02x}"));
    }
    Ok(token)
}
