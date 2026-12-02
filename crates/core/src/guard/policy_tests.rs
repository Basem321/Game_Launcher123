use super::*;
use crate::guard::profile::ThrottleSpec;

#[test]
fn deny_list_always_beats_catalog_and_profile() {
    let mut catalog = Catalog::default_builtin();
    // Inject forbidden targets directly into catalog to verify Deny List still wins.
    catalog.entries.push(crate::guard::CatalogEntry {
        id: "bad:vgc".into(),
        kind: CatalogEntryKind::Service,
        target: "vgc".into(),
        registry_key: None,
        registry_value: None,
        desired_dword: None,
        default_kbps: None,
    });
    catalog.entries.push(crate::guard::CatalogEntry {
        id: "bad:discord".into(),
        kind: CatalogEntryKind::SuspendApp,
        target: "Discord.exe".into(),
        registry_key: None,
        registry_value: None,
        desired_dword: None,
        default_kbps: None,
    });

    let mut profiles = GuardProfiles::default();
    let bal = profiles.profiles.get_mut("balanced").unwrap();
    bal.services.push("vgc".into());
    bal.suspend_apps.push("Discord.exe".into());

    let plan = PolicyEngine::plan(&catalog, &profiles, "balanced", &RuntimeContext::default())
        .unwrap();
    assert!(!plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::DisableService { name } if name.eq_ignore_ascii_case("vgc")
    )));
    assert!(!plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::SuspendApp { exe } if exe.eq_ignore_ascii_case("Discord.exe")
    )));
    assert!(plan.skipped.iter().any(|s| s.target == "vgc"));
    assert!(plan.skipped.iter().any(|s| s.target == "Discord.exe"));
}

#[test]
fn non_catalog_names_are_ignored_with_warning() {
    let catalog = Catalog::default_builtin();
    let mut profiles = GuardProfiles::default();
    let bal = profiles.profiles.get_mut("balanced").unwrap();
    bal.services.push("RandomUnknownSvc".into());
    bal.suspend_apps.push("SomeRandomApp.exe".into());

    let plan = PolicyEngine::plan(&catalog, &profiles, "balanced", &RuntimeContext::default())
        .unwrap();
    assert!(plan
        .warnings
        .iter()
        .any(|w| w.contains("RandomUnknownSvc")));
    assert!(plan
        .warnings
        .iter()
        .any(|w| w.contains("SomeRandomApp.exe")));
}

#[test]
fn service_with_active_dependents_is_removed_from_plan() {
    let catalog = Catalog::default_builtin();
    let profiles = GuardProfiles::default();
    let mut ctx = RuntimeContext::default();
    ctx.service_dependents
        .insert("bits".into(), vec!["WaaSMedicSvc".into()]);

    let plan = PolicyEngine::plan(&catalog, &profiles, "balanced", &ctx).unwrap();
    assert!(!plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::DisableService { name } if name.eq_ignore_ascii_case("BITS")
    )));
    assert!(plan
        .skipped
        .iter()
        .any(|s| s.target == "BITS" && s.reason.contains("WaaSMedicSvc")));
}

#[test]
fn user_protected_blocks_user_throttle_and_launchers_cannot_suspend() {
    let catalog = Catalog::default_builtin();
    let mut profiles = GuardProfiles::default();
    profiles.user_protected.push("obs64.exe".into());
    profiles.user_throttles.push(ThrottleSpec {
        exe: "obs64.exe".into(),
        kbps: 100,
    });
    profiles
        .profiles
        .get_mut("balanced")
        .unwrap()
        .suspend_apps
        .push("steam.exe".into());

    let plan = PolicyEngine::plan(&catalog, &profiles, "balanced", &RuntimeContext::default())
        .unwrap();
    assert!(!plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::ThrottleApp { exe, .. } if exe == "obs64.exe"
    )));
    assert!(!plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::SuspendApp { exe } if exe == "steam.exe"
    )));
    assert!(plan
        .warnings
        .iter()
        .any(|w| w.contains("steam.exe") && w.contains("throttled")));
}
