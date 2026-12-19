//! File-backed route journal for Windows host-route ownership operations.

use radial_network_path::routes::{JournalStore, RouteJournal, RouteService, WindowsRouteBackend};
use radial_network_path::{EngineError, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const ROUTE_JOURNAL_FILE: &str = "network_path_routes.json";
const MAX_JOURNAL_FILE_BYTES: usize = 1024 * 1024;

pub struct FileJournalStore {
    path: PathBuf,
}

impl FileJournalStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl JournalStore for FileJournalStore {
    fn load_journal(&self) -> Result<RouteJournal> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(RouteJournal::default())
            }
            Err(error) => {
                return Err(EngineError::new(
                    "JournalReadFailed",
                    format!("route journal could not be read: {error}"),
                ))
            }
        };
        if bytes.len() > MAX_JOURNAL_FILE_BYTES {
            return Err(EngineError::new(
                "InvalidRouteJournal",
                "route journal exceeds the bounded file size",
            ));
        }
        let journal: RouteJournal = serde_json::from_slice(&bytes).map_err(|_| {
            EngineError::new(
                "InvalidRouteJournal",
                "route journal is corrupt; original file preserved and not overwritten",
            )
        })?;
        journal.validate()?;
        Ok(journal)
    }

    fn save_journal(&self, journal: &RouteJournal) -> Result<()> {
        journal.validate()?;
        crate::json_store::store_json_value(&self.path, journal)
            .map_err(|error| EngineError::new("JournalWriteFailed", error))
    }
}

pub fn make_route_service(journal_path: PathBuf) -> RouteService {
    RouteService::new(
        Box::new(WindowsRouteBackend),
        Box::new(FileJournalStore::new(journal_path)),
    )
}

pub fn journal_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ROUTE_JOURNAL_FILE)
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(1)
        .max(1)
}

#[cfg(test)]
#[path = "network_path_routes_tests.rs"]
mod tests;
