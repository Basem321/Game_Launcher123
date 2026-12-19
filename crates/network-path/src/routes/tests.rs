use super::*;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Shared {
    routes: Vec<RouteEntry>,
    journal: RouteJournal,
    log: Vec<String>,
    elevated: bool,
    fail_create: Option<(String, String)>,
    fail_save: bool,
    fail_delete_code: Option<String>,
}

#[derive(Clone)]
struct Backend(Arc<Mutex<Shared>>);

impl RouteBackend for Backend {
    fn list_routes(&self) -> Result<Vec<RouteEntry>> {
        Ok(self.0.lock().unwrap().routes.clone())
    }

    fn create_host_route(&self, spec: &RouteSpec) -> Result<()> {
        let mut shared = self.0.lock().unwrap();
        shared.log.push(format!("create:{}", spec.destination));
        if let Some((code, message)) = shared.fail_create.clone() {
            return Err(EngineError::new(code, message));
        }
        shared.routes.push(RouteEntry {
            destination: spec.destination,
            prefix_len: spec.prefix_len,
            interface_index: spec.interface_index,
            next_hop: spec.next_hop,
            metric: spec.metric,
        });
        Ok(())
    }

    fn delete_host_route(&self, spec: &RouteSpec) -> Result<()> {
        let mut shared = self.0.lock().unwrap();
        shared.log.push(format!("delete:{}", spec.destination));
        let position = shared
            .routes
            .iter()
            .position(|entry| spec.same_fields(entry))
            .ok_or_else(|| EngineError::new("RouteNotFound", "route is absent"))?;
        if let Some(code) = shared.fail_delete_code.clone() {
            return Err(EngineError::new(code, "simulated delete failure"));
        }
        shared.routes.remove(position);
        Ok(())
    }

    fn is_elevated(&self) -> bool {
        self.0.lock().unwrap().elevated
    }
}

#[derive(Clone)]
struct Store(Arc<Mutex<Shared>>);

impl JournalStore for Store {
    fn load_journal(&self) -> Result<RouteJournal> {
        Ok(self.0.lock().unwrap().journal.clone())
    }

    fn save_journal(&self, journal: &RouteJournal) -> Result<()> {
        let mut shared = self.0.lock().unwrap();
        shared.log.push("save".into());
        if shared.fail_save {
            return Err(EngineError::new(
                "JournalIoFailed",
                "simulated save failure",
            ));
        }
        shared.journal = journal.clone();
        Ok(())
    }
}

fn shared(elevated: bool) -> Arc<Mutex<Shared>> {
    Arc::new(Mutex::new(Shared {
        elevated,
        ..Default::default()
    }))
}

fn service(shared: &Arc<Mutex<Shared>>) -> RouteService {
    RouteService::new(
        Box::new(Backend(shared.clone())),
        Box::new(Store(shared.clone())),
    )
}

fn spec(host: [u8; 4]) -> RouteSpec {
    RouteSpec {
        destination: IpAddr::V4(Ipv4Addr::from(host)),
        prefix_len: 32,
        interface_index: 7,
        next_hop: Some(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1))),
        metric: 50,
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

#[test]
fn validation_accepts_only_single_unicast_host_routes() {
    spec([203, 0, 113, 9]).validate_host_route().unwrap();
    let v6 = RouteSpec {
        destination: IpAddr::V6(Ipv4Addr::LOCALHOST.to_ipv6_mapped()),
        prefix_len: 128,
        interface_index: 2,
        next_hop: None,
        metric: 1,
    };
    assert!(
        v6.validate_host_route().is_err(),
        "mapped loopback rejected"
    );
    for mutate in [
        (|s: &mut RouteSpec| s.prefix_len = 0) as fn(&mut RouteSpec),
        |s| s.destination = IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        |s| s.destination = IpAddr::V4(Ipv4Addr::LOCALHOST),
        |s| s.destination = IpAddr::V4(Ipv4Addr::new(224, 0, 0, 1)),
        |s| s.destination = IpAddr::V4(Ipv4Addr::BROADCAST),
        |s| s.interface_index = 0,
        |s| s.metric = 65_536,
        |s| s.next_hop = Some(IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
        |s| s.next_hop = Some(IpAddr::V6(Ipv6Addr::LOCALHOST)),
    ] {
        let mut bad = spec([203, 0, 113, 10]);
        mutate(&mut bad);
        assert!(bad.validate_host_route().is_err());
    }
    let v6_host = RouteSpec {
        destination: IpAddr::V6("2001:db8::1".parse().unwrap()),
        prefix_len: 128,
        interface_index: 2,
        next_hop: Some(IpAddr::V6("2001:db8::2".parse().unwrap())),
        metric: 1,
    };
    v6_host.validate_host_route().unwrap();
}

#[test]
fn preview_rejects_conflicts_and_owned_journals() {
    let shared = shared(true);
    let mut service = service(&shared);
    let route = spec([203, 0, 113, 1]);
    shared.lock().unwrap().routes.push(entry(&route));
    let preview = service.preview(route.clone(), 1_000).unwrap();
    assert!(!preview.can_apply);
    assert_eq!(preview.conflicts.len(), 1);
    assert!(preview.confirmation_token.is_empty());
    assert!(service.apply("", 1_000).is_err());

    shared.lock().unwrap().routes.clear();
    shared.lock().unwrap().journal.records.push(RouteRecord {
        marker: OWNER_MARKER.into(),
        state: RouteRecordState::Pending,
        spec: route.clone(),
        created_ms: 1,
        applied_ms: None,
    });
    let preview = service.preview(route, 2_000).unwrap();
    assert!(!preview.can_apply);
    assert!(preview.blocking_reason.unwrap().contains("owned"));
}

#[test]
fn apply_is_journaled_before_creation_and_requires_token_and_elevation() {
    let shared = shared(false);
    let mut service = service(&shared);
    let route = spec([203, 0, 113, 2]);
    let preview = service.preview(route.clone(), 1_000).unwrap();
    assert!(preview.can_apply && preview.requires_elevation);
    assert_eq!(preview.confirmation_token.len(), 32);
    let error = service
        .apply(&preview.confirmation_token, 1_001)
        .unwrap_err();
    assert_eq!(error.code, "ElevationRequired");
    assert!(shared.lock().unwrap().log.is_empty());

    shared.lock().unwrap().elevated = true;
    shared.lock().unwrap().journal.records.push(RouteRecord {
        marker: "ForeignOwner".into(),
        state: RouteRecordState::Applied,
        spec: spec([203, 0, 113, 99]),
        created_ms: 1,
        applied_ms: Some(1),
    });
    let preview = service.preview(route.clone(), 1_100).unwrap();
    assert!(service.apply("wrong", 1_101).is_err());
    let report = service.apply(&preview.confirmation_token, 1_101).unwrap();
    assert_eq!(report.state, RouteRecordState::Applied);
    {
        let guard = shared.lock().unwrap();
        let save = guard.log.iter().position(|line| line == "save").unwrap();
        let create = guard
            .log
            .iter()
            .position(|line| line == "create:203.0.113.2")
            .unwrap();
        assert!(save < create, "journal is saved before create");
        assert_eq!(guard.journal.records.len(), 2);
        assert_eq!(guard.journal.records[1].state, RouteRecordState::Applied);
        assert_eq!(guard.routes.len(), 1);
    }
    assert!(service.apply(&preview.confirmation_token, 1_102).is_err());
    assert!(service
        .preview(route, 1_200)
        .unwrap()
        .blocking_reason
        .is_some());
}

#[test]
fn failed_creation_keeps_pending_record_and_token_cannot_be_reused() {
    let shared = shared(true);
    shared.lock().unwrap().fail_create = Some(("RouteOperationFailed".into(), "denied".into()));
    let mut service = service(&shared);
    let route = spec([203, 0, 113, 3]);
    let preview = service.preview(route.clone(), 100).unwrap();
    assert!(service.apply(&preview.confirmation_token, 101).is_err());
    let guard = shared.lock().unwrap();
    assert_eq!(guard.journal.records.len(), 1);
    assert_eq!(guard.journal.records[0].state, RouteRecordState::Pending);
    assert!(guard.journal.records[0].owned());
    drop(guard);
    assert!(service.apply(&preview.confirmation_token, 102).is_err());
}

#[path = "tests/restore.rs"]
mod restore;
