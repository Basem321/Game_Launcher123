use super::*;
use crate::guard::profile::ThrottleSpec;

#[test]
fn unknown_profile_formats_clear_error_message() {
    let catalog = Catalog::default_builtin();
    let profiles = GuardProfiles::default();
    let err = PolicyEngine::plan(
        &catalog,
        &profiles,
        "nonexistent",
        &RuntimeContext::default(),
    )
    .unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("unknown guard profile"));
    assert!(msg.contains("nonexistent"));
}

#[test]
fn service_dependent_enumeration_failure_skips_only_failed_services() {
    let catalog = Catalog::default_builtin();
    let profiles = GuardProfiles::default();
    let mut ctx = RuntimeContext::default();
    ctx.service_dependent_errors.push("BITS".into());

    let plan = PolicyEngine::plan(&catalog, &profiles, "balanced", &ctx).unwrap();
    assert!(plan
        .skipped
        .iter()
        .any(|s| s.target == "BITS" && s.reason.contains("dependent enumeration failed")));
    assert!(!plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::DisableService { name } if name.eq_ignore_ascii_case("BITS")
    )));
    assert!(plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::DisableService { name } if name.eq_ignore_ascii_case("UsoSvc")
    )));
}

#[test]
fn registry_policies_from_catalog_are_planned() {
    let catalog = Catalog::default_builtin();
    let profiles = GuardProfiles::default();
    let plan =
        PolicyEngine::plan(&catalog, &profiles, "balanced", &RuntimeContext::default()).unwrap();
    assert!(plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::SetRegistryDword { value, desired: 0, .. } if value == "DODownloadMode"
    )));
}

#[test]
fn unknown_suspend_app_warns_not_in_catalog_while_valid_suspend_is_planned() {
    let catalog = Catalog::default_builtin();
    let mut profiles = GuardProfiles::default();
    profiles
        .profiles
        .get_mut("balanced")
        .unwrap()
        .suspend_apps
        .push("SomeRandomApp.exe".into());

    let plan =
        PolicyEngine::plan(&catalog, &profiles, "balanced", &RuntimeContext::default()).unwrap();
    assert!(plan
        .warnings
        .iter()
        .any(|w| w.contains("SomeRandomApp.exe") && w.contains("not in catalog")));
    assert!(!plan
        .warnings
        .iter()
        .any(|w| w.contains("SomeRandomApp.exe") && w.contains("throttled")));
    assert!(plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::SuspendApp { exe } if exe.eq_ignore_ascii_case("OneDrive.exe")
    )));
}

#[test]
fn throttle_planning_enforces_catalog_basename_floor_and_suspend_precedence() {
    let catalog = Catalog::default_builtin();
    let mut profiles = GuardProfiles::default();
    let bal = profiles.profiles.get_mut("balanced").unwrap();
    bal.throttle_apps = vec![
        ThrottleSpec {
            exe: r"C:\Program Files\Steam\steam.exe\".into(),
            kbps: 15,
        },
        ThrottleSpec {
            exe: "EpicGamesLauncher.exe".into(),
            kbps: 16,
        },
        ThrottleSpec {
            exe: "EADesktop.exe".into(),
            kbps: 64,
        },
        ThrottleSpec {
            exe: "NotInCatalog.exe".into(),
            kbps: 128,
        },
    ];
    profiles.user_throttles = vec![
        ThrottleSpec {
            exe: r"D:\Tools\CustomLow.exe".into(),
            kbps: 15,
        },
        ThrottleSpec {
            exe: "CustomExact.exe".into(),
            kbps: 16,
        },
        ThrottleSpec {
            exe: "CustomHigh.exe".into(),
            kbps: 64,
        },
        ThrottleSpec {
            exe: "OneDrive.exe".into(),
            kbps: 100,
        },
    ];

    let plan =
        PolicyEngine::plan(&catalog, &profiles, "balanced", &RuntimeContext::default()).unwrap();

    // Basename stripped + floor raised for < 16 kbps
    assert!(plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::ThrottleApp { exe, policy_name, kbps: 16 }
            if exe == "steam.exe" && policy_name == "RG_Throttle_steam"
    )));
    assert!(plan
        .warnings
        .iter()
        .any(|w| w.contains("steam.exe") && w.contains("raised from 15 to 16")));

    // Exact 16 and > 16 kbps do not warn about floor
    assert!(plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::ThrottleApp { exe, kbps: 16, .. } if exe == "EpicGamesLauncher.exe"
    )));
    assert!(!plan
        .warnings
        .iter()
        .any(|w| w.contains("EpicGamesLauncher.exe") && w.contains("floor")));
    assert!(plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::ThrottleApp { exe, kbps: 64, .. } if exe == "EADesktop.exe"
    )));
    assert!(!plan
        .warnings
        .iter()
        .any(|w| w.contains("EADesktop.exe") && w.contains("floor")));

    // Non-catalog profile throttle is ignored
    assert!(!plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::ThrottleApp { exe, .. } if exe == "NotInCatalog.exe"
    )));
    assert!(plan
        .warnings
        .iter()
        .any(|w| w.contains("NotInCatalog.exe") && w.contains("not in catalog")));

    // User throttles bypass catalog (unless denied) and honor the 16 kbps floor
    assert!(plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::ThrottleApp { exe, policy_name, kbps: 16 }
            if exe == "CustomLow.exe" && policy_name == "RG_Throttle_customlow"
    )));
    assert!(plan
        .warnings
        .iter()
        .any(|w| w.contains("CustomLow.exe") && w.contains("raised from 15 to 16")));
    assert!(plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::ThrottleApp { exe, kbps: 16, .. } if exe == "CustomExact.exe"
    )));
    assert!(!plan
        .warnings
        .iter()
        .any(|w| w.contains("CustomExact.exe") && w.contains("floor")));
    assert!(plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::ThrottleApp { exe, kbps: 64, .. } if exe == "CustomHigh.exe"
    )));
    assert!(!plan
        .warnings
        .iter()
        .any(|w| w.contains("CustomHigh.exe") && w.contains("floor")));

    // SuspendApp takes precedence over throttling the same exe
    assert!(!plan.actions.iter().any(|a| matches!(
        a,
        PlannedAction::ThrottleApp { exe, .. } if exe.eq_ignore_ascii_case("OneDrive.exe")
    )));
    assert!(plan
        .warnings
        .iter()
        .any(|w| w.contains("OneDrive.exe") && w.contains("already planned for suspension")));
}
