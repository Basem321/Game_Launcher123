use super::{journal_path, FileJournalStore};
use radial_network_path::routes::{
    JournalStore, RouteBackend, RouteEntry, RouteJournal, RouteService, RouteSpec,
};
use radial_network_path::Result;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

fn test_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-ui/network-path-routes")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Clone, Default)]
struct MockBackend {
    elevated: Arc<AtomicBool>,
    routes: Arc<Mutex<Vec<RouteEntry>>>,
}

impl RouteBackend for MockBackend {
    fn list_routes(&self) -> Result<Vec<RouteEntry>> {
        Ok(self.routes.lock().unwrap().clone())
    }

    fn create_host_route(&self, spec: &RouteSpec) -> Result<()> {
        self.routes.lock().unwrap().push(RouteEntry {
            destination: spec.destination,
            prefix_len: spec.prefix_len,
            interface_index: spec.interface_index,
            next_hop: spec.next_hop,
            metric: spec.metric,
        });
        Ok(())
    }

    fn delete_host_route(&self, spec: &RouteSpec) -> Result<()> {
        let mut routes = self.routes.lock().unwrap();
        let before = routes.len();
        routes.retain(|entry| !spec.same_fields(entry));
        if routes.len() == before {
            return Err(radial_network_path::EngineError::new(
                "RouteNotFound",
                "mock route absent",
            ));
        }
        Ok(())
    }

    fn is_elevated(&self) -> bool {
        self.elevated.load(Ordering::SeqCst)
    }
}

fn spec() -> RouteSpec {
    RouteSpec {
        destination: "203.0.113.9".parse().unwrap(),
        prefix_len: 32,
        interface_index: 7,
        next_hop: Some("192.0.2.1".parse().unwrap()),
        metric: 25,
    }
}

#[test]
fn file_journal_round_trips_and_refuses_corrupt_files() {
    let dir = test_dir("journal");
    let path = journal_path(&dir);
    let store = FileJournalStore::new(path.clone());
    assert_eq!(store.load_journal().unwrap().records.len(), 0);

    let mut journal = RouteJournal::default();
    journal
        .records
        .push(radial_network_path::routes::RouteRecord {
            marker: radial_network_path::routes::OWNER_MARKER.into(),
            state: radial_network_path::routes::RouteRecordState::Applied,
            spec: spec(),
            created_ms: 10,
            applied_ms: Some(11),
        });
    store.save_journal(&journal).unwrap();
    assert_eq!(store.load_journal().unwrap().records.len(), 1);

    std::fs::write(&path, b"{not json").unwrap();
    let error = store.load_journal().unwrap_err();
    assert_eq!(error.code, "InvalidRouteJournal");
    assert_eq!(std::fs::read(&path).unwrap(), b"{not json");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn route_service_apply_and_restore_use_persistent_journal() {
    let dir = test_dir("flow");
    let path = journal_path(&dir);
    let backend = MockBackend::default();
    let mut service = RouteService::new(
        Box::new(backend.clone()),
        Box::new(FileJournalStore::new(path.clone())),
    );
    let preview = service.preview(spec(), 1_000).unwrap();
    assert!(preview.can_apply);
    assert!(!preview.confirmation_token.is_empty());
    let error = service
        .apply(&preview.confirmation_token, 1_010)
        .unwrap_err();
    assert_eq!(error.code, "ElevationRequired");
    assert_eq!(
        std::fs::read_to_string(&path).ok(),
        None,
        "no journal write before elevation check"
    );

    backend.elevated.store(true, Ordering::SeqCst);
    let preview = service.preview(spec(), 2_000).unwrap();
    let applied = service.apply(&preview.confirmation_token, 2_010).unwrap();
    assert_eq!(applied.journal_records, 1);
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .contains("RadialLauncher.NetworkPath"));
    assert_eq!(service.owned_routes().unwrap().len(), 1);

    let restored = service.restore(2_020).unwrap();
    assert_eq!(restored.restored.len(), 1);
    assert!(restored.failed.is_empty());
    assert_eq!(service.owned_routes().unwrap().len(), 0);
    let stored: RouteJournal =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(stored.records.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
