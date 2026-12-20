use super::*;

#[test]
fn expired_preview_and_stale_record_restore_rules() {
    let shared = shared(true);
    let mut service = service(&shared);
    let route = spec([203, 0, 113, 4]);
    let preview = service.preview(route, 1_000).unwrap();
    assert!(service
        .apply(&preview.confirmation_token, 1_000 + PREVIEW_TTL_MS + 1)
        .is_err());
    assert!(service.owned_routes().unwrap().is_empty());

    let older = spec([203, 0, 113, 5]);
    let newer = spec([203, 0, 113, 6]);
    let foreign = spec([203, 0, 113, 8]);
    {
        let mut guard = shared.lock().unwrap();
        guard.records_apply(&older);
        guard.records_apply(&newer);
        guard.routes.push(entry(&newer));
        guard.routes.push(entry(&foreign));
        guard.journal.records.insert(
            0,
            RouteRecord {
                marker: "ForeignOwner".into(),
                state: RouteRecordState::Applied,
                spec: foreign.clone(),
                created_ms: 1,
                applied_ms: Some(1),
            },
        );
    }
    let report = service.restore(2_000).unwrap();
    assert_eq!(report.restored, vec![newer.clone()]);
    assert_eq!(report.cleared_absent, vec![older.clone()]);
    assert_eq!(report.ignored_foreign_records, 1);
    assert_eq!(report.remaining_owned, 0);
    let guard = shared.lock().unwrap();
    let deletes: Vec<usize> = guard
        .log
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with("delete:"))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(deletes.len(), 2);
    assert!(guard.journal.records.iter().all(|record| !record.owned()));
    assert_eq!(guard.routes.len(), 1, "foreign route never deleted");
}

#[test]
fn restore_failure_retains_record_and_journal_validation_is_fail_closed() {
    let shared = shared(true);
    let mut service = service(&shared);
    let route = spec([203, 0, 113, 7]);
    {
        let mut guard = shared.lock().unwrap();
        guard.records_apply(&route);
        guard.routes.push(entry(&route));
        guard.fail_delete_code = Some("RouteNotOwned".into());
        guard.journal.records.push(RouteRecord {
            marker: OWNER_MARKER.into(),
            state: RouteRecordState::Applied,
            spec: spec([203, 0, 113, 8]),
            created_ms: 1,
            applied_ms: Some(1),
        });
    }
    let report = service.restore(2_000).unwrap();
    assert_eq!(report.restored.len(), 0);
    assert_eq!(report.cleared_absent.len(), 1);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].code, "RouteNotOwned");
    assert_eq!(report.remaining_owned, 1);

    let journal = RouteJournal {
        schema_version: 9,
        ..Default::default()
    };
    assert!(journal.validate().is_err());
    let mut bad = RouteJournal::default();
    bad.records.push(RouteRecord {
        marker: OWNER_MARKER.into(),
        state: RouteRecordState::Applied,
        spec: RouteSpec {
            prefix_len: 0,
            ..spec([203, 0, 113, 9])
        },
        created_ms: 1,
        applied_ms: Some(1),
    });
    assert!(bad.validate().is_err());
}

#[test]
fn save_failure_prevents_any_os_mutation() {
    let shared = shared(true);
    shared.lock().unwrap().fail_save = true;
    let mut service = service(&shared);
    let route = spec([203, 0, 113, 10]);
    let preview = service.preview(route, 100).unwrap();
    assert!(service.apply(&preview.confirmation_token, 101).is_err());
    let guard = shared.lock().unwrap();
    assert!(guard.routes.is_empty());
    assert!(guard.log.iter().all(|line| !line.starts_with("create:")));
}

impl Shared {
    fn records_apply(&mut self, spec: &RouteSpec) {
        self.journal.records.push(RouteRecord {
            marker: OWNER_MARKER.into(),
            state: RouteRecordState::Applied,
            spec: spec.clone(),
            created_ms: 1,
            applied_ms: Some(1),
        });
    }
}

#[cfg(windows)]
#[test]
fn windows_read_only_route_and_adapter_smoke() {
    let routes = WindowsRouteBackend
        .list_routes()
        .expect("route enumeration");
    assert!(routes.len() <= MAX_ROUTES_SCANNED);
    let _elevated = WindowsRouteBackend.is_elevated();
    let snapshot = crate::adapters::enumerate_adapters().unwrap();
    assert!(snapshot.read_only);
}
