//! Pure Guard policy resolver: combines catalog, profile, runtime context, and Deny List.

use super::catalog::{Catalog, CatalogEntryKind};
use super::profile::GuardProfiles;
use super::protected::{ProtectedContext, ProtectedList};
use std::collections::BTreeMap;

/// Runtime snapshot supplied by the service before deciding concrete actions.
#[derive(Debug, Clone, Default)]
pub struct RuntimeContext {
    pub protected: ProtectedContext,
    /// Map of lowercased service name -> list of active dependent service names.
    pub service_dependents: BTreeMap<String, Vec<String>>,
}

/// Concrete reversible action approved by the policy engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedAction {
    DisableService {
        name: String,
    },
    SetRegistryDword {
        key: String,
        value: String,
        desired: u32,
    },
    SuspendApp {
        exe: String,
    },
    ThrottleApp {
        exe: String,
        policy_name: String,
        kbps: u32,
    },
}

/// Target excluded from the plan along with the safety/policy reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedTarget {
    pub target: String,
    pub reason: String,
}

/// Deterministic output of `PolicyEngine::plan`.
#[derive(Debug, Clone, Default)]
pub struct PlanResult {
    pub actions: Vec<PlannedAction>,
    pub warnings: Vec<String>,
    pub skipped: Vec<SkippedTarget>,
}

/// Errors produced before planning can proceed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyError {
    UnknownProfile(String),
}

impl std::fmt::Display for PolicyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownProfile(name) => write!(f, "unknown guard profile: {name}"),
        }
    }
}

impl std::error::Error for PolicyError {}

/// Pure planner enforcing allowlist-only targets and immutable Deny List precedence.
pub struct PolicyEngine;

impl PolicyEngine {
    /// Plans safe Guard actions for `profile_name` using `catalog` and `ctx`.
    pub fn plan(
        catalog: &Catalog,
        profiles: &GuardProfiles,
        profile_name: &str,
        ctx: &RuntimeContext,
    ) -> Result<PlanResult, PolicyError> {
        let profile = profiles
            .resolve(profile_name)
            .ok_or_else(|| PolicyError::UnknownProfile(profile_name.into()))?;

        let mut merged_ctx = ctx.protected.clone();
        merged_ctx
            .user_protected
            .extend(profiles.user_protected.iter().cloned());

        let mut out = PlanResult::default();
        Self::plan_services(catalog, &profile.services, ctx, &mut out);
        Self::plan_registry(catalog, &mut out);
        Self::plan_suspends(catalog, &profile.suspend_apps, &merged_ctx, &mut out);
        Self::plan_throttles(
            catalog,
            &profile.throttle_apps,
            &profiles.user_throttles,
            &merged_ctx,
            &mut out,
        );
        Ok(out)
    }

    fn plan_services(
        catalog: &Catalog,
        services: &[String],
        ctx: &RuntimeContext,
        out: &mut PlanResult,
    ) {
        for svc in services {
            let Some(entry) = catalog.find(CatalogEntryKind::Service, svc) else {
                out.warnings
                    .push(format!("service '{svc}' ignored: not in catalog"));
                continue;
            };
            let key = ProtectedList::normalize_name(&entry.target);
            let deps = ctx
                .service_dependents
                .get(&key)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            if ProtectedList::is_protected_service(&entry.target, deps) {
                let reason = if deps.is_empty() {
                    "protected service deny list".into()
                } else {
                    format!("has active dependents: {}", deps.join(", "))
                };
                out.skipped.push(SkippedTarget {
                    target: entry.target.clone(),
                    reason,
                });
                continue;
            }
            out.actions.push(PlannedAction::DisableService {
                name: entry.target.clone(),
            });
        }
    }

    fn plan_registry(catalog: &Catalog, out: &mut PlanResult) {
        for entry in catalog.registry_policies() {
            if let (Some(key), Some(value), Some(desired)) = (
                entry.registry_key.as_ref(),
                entry.registry_value.as_ref(),
                entry.desired_dword,
            ) {
                out.actions.push(PlannedAction::SetRegistryDword {
                    key: key.clone(),
                    value: value.clone(),
                    desired,
                });
            }
        }
    }

    fn plan_suspends(
        catalog: &Catalog,
        apps: &[String],
        pctx: &ProtectedContext,
        out: &mut PlanResult,
    ) {
        for app in apps {
            if catalog.find(CatalogEntryKind::ThrottleApp, app).is_some()
                && catalog.find(CatalogEntryKind::SuspendApp, app).is_none()
            {
                out.warnings.push(format!(
                    "app '{app}' ignored from suspend: launchers may only be throttled"
                ));
                continue;
            }
            let Some(entry) = catalog.find(CatalogEntryKind::SuspendApp, app) else {
                out.warnings
                    .push(format!("suspend app '{app}' ignored: not in catalog"));
                continue;
            };
            if ProtectedList::is_protected_exe(&entry.target, None, None, pctx) {
                out.skipped.push(SkippedTarget {
                    target: entry.target.clone(),
                    reason: "protected exe deny list".into(),
                });
                continue;
            }
            out.actions.push(PlannedAction::SuspendApp {
                exe: entry.target.clone(),
            });
        }
    }

    fn plan_throttles(
        catalog: &Catalog,
        profile_throttles: &[super::profile::ThrottleSpec],
        user_throttles: &[super::profile::ThrottleSpec],
        pctx: &ProtectedContext,
        out: &mut PlanResult,
    ) {
        let mut combined: BTreeMap<String, (String, u32, bool)> = BTreeMap::new();
        for t in profile_throttles {
            let k = ProtectedList::normalize_name(&t.exe);
            combined.insert(k, (t.exe.clone(), t.kbps.max(16), false));
        }
        for t in user_throttles {
            let k = ProtectedList::normalize_name(&t.exe);
            combined.insert(k, (t.exe.clone(), t.kbps.max(16), true));
        }
        for (stem, (exe, kbps, is_user)) in combined {
            if !is_user && catalog.find(CatalogEntryKind::ThrottleApp, &exe).is_none() {
                out.warnings
                    .push(format!("throttle app '{exe}' ignored: not in catalog"));
                continue;
            }
            if ProtectedList::is_protected_exe(&exe, None, None, pctx) {
                out.skipped.push(SkippedTarget {
                    target: exe,
                    reason: "protected exe deny list".into(),
                });
                continue;
            }
            out.actions.push(PlannedAction::ThrottleApp {
                exe,
                policy_name: format!("RG_Throttle_{stem}"),
                kbps,
            });
        }
    }
}

#[cfg(test)]
mod tests {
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
}
