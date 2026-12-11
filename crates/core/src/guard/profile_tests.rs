use super::*;

#[test]
fn aggressive_inherits_balanced_apps_and_adds_install_service() {
    let profiles = GuardProfiles::default();
    let resolved = profiles.resolve("aggressive").expect("aggressive exists");
    assert!(resolved.services.iter().any(|s| s == "InstallService"));
    assert!(!resolved
        .services
        .iter()
        .any(|s| s.eq_ignore_ascii_case("DoSvc")));
    assert!(resolved.suspend_apps.iter().any(|a| a == "OneDrive.exe"));
    assert!(resolved
        .throttle_apps
        .iter()
        .any(|t| t.exe == "steamwebhelper.exe" && t.kbps == 256));
}

#[test]
fn child_profile_can_explicitly_override_default_valued_delays() {
    let mut profiles = GuardProfiles::default();
    profiles
        .profiles
        .get_mut("balanced")
        .unwrap()
        .restore_delay_s = Some(12);
    profiles
        .profiles
        .get_mut("balanced")
        .unwrap()
        .detect_delay_s = Some(3);
    profiles.profiles.insert(
        "explicit".into(),
        ProfileConfig {
            inherits: Some("balanced".into()),
            restore_delay_s: Some(30),
            detect_delay_s: Some(8),
            ..Default::default()
        },
    );
    let resolved = profiles.resolve("explicit").expect("explicit exists");
    assert_eq!(resolved.restore_delay_s, 30);
    assert_eq!(resolved.detect_delay_s, 8);

    profiles.profiles.insert(
        "inherited".into(),
        ProfileConfig {
            inherits: Some("balanced".into()),
            ..Default::default()
        },
    );
    let inherited = profiles.resolve("inherited").expect("inherited exists");
    assert_eq!(inherited.restore_delay_s, 12);
    assert_eq!(inherited.detect_delay_s, 3);
}

#[test]
fn transitive_inheritance_and_delay_clamp() {
    // BUG-032: A -> B -> C inherits through the whole chain, with
    // the closest descendant winning throttle overrides, and
    // absurd delays clamped to the 3600s ceiling.
    let mut profiles = GuardProfiles::default();
    profiles.profiles.insert(
        "grandparent".into(),
        ProfileConfig {
            services: vec!["SvcC".into()],
            suspend_apps: vec!["c.exe".into()],
            throttle_apps: vec![ThrottleSpec {
                exe: "shared.exe".into(),
                kbps: 100,
            }],
            restore_delay_s: Some(999_999),
            ..Default::default()
        },
    );
    profiles.profiles.insert(
        "parent".into(),
        ProfileConfig {
            inherits: Some("grandparent".into()),
            services: vec!["SvcB".into()],
            throttle_apps: vec![ThrottleSpec {
                exe: "shared.exe".into(),
                kbps: 200,
            }],
            ..Default::default()
        },
    );
    profiles.profiles.insert(
        "child".into(),
        ProfileConfig {
            inherits: Some("parent".into()),
            ..Default::default()
        },
    );
    let resolved = profiles.resolve("child").expect("child exists");
    assert!(resolved.services.iter().any(|s| s == "SvcC"));
    assert!(resolved.services.iter().any(|s| s == "SvcB"));
    assert!(resolved.suspend_apps.iter().any(|a| a == "c.exe"));
    assert_eq!(
        resolved
            .throttle_apps
            .iter()
            .find(|t| t.exe == "shared.exe")
            .unwrap()
            .kbps,
        200,
        "closer descendant throttle wins over grandparent"
    );
    assert_eq!(resolved.restore_delay_s, 3600, "delay clamped");
}

#[test]
fn catalog_validation_reports_non_catalog_targets() {
    let mut profiles = GuardProfiles::default();
    profiles
        .profiles
        .get_mut("balanced")
        .unwrap()
        .services
        .push("DoSvc".into());
    let warnings = profiles.validate_catalog(&Catalog::default_builtin());
    assert!(warnings
        .iter()
        .any(|warning| warning.contains("DoSvc") && warning.contains("not in catalog")));
}
