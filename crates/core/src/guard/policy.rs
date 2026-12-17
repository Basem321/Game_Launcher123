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
    /// Services whose dependent enumeration failed (BUG-009). The planner
    /// treats these fail-closed: never disable a service whose dependents
    /// could not be determined. Keys are normalized service names.
    pub service_dependent_errors: Vec<String>,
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
        // BUG-030: normalize map keys here instead of trusting callers to
        // lowercase them; also normalize the error list for comparison.
        let dependents: BTreeMap<String, Vec<String>> = ctx
            .service_dependents
            .iter()
            .map(|(k, v)| (ProtectedList::normalize_name(k), v.clone()))
            .collect();
        let dependent_errors: Vec<String> = ctx
            .service_dependent_errors
            .iter()
            .map(|s| ProtectedList::normalize_name(s))
            .collect();
        for svc in services {
            let Some(entry) = catalog.find(CatalogEntryKind::Service, svc) else {
                out.warnings
                    .push(format!("service '{svc}' ignored: not in catalog"));
                continue;
            };
            let key = ProtectedList::normalize_name(&entry.target);
            if dependent_errors.iter().any(|e| e == &key) {
                out.skipped.push(SkippedTarget {
                    target: entry.target.clone(),
                    reason: "dependent enumeration failed; treated as unknown".into(),
                });
                continue;
            }
            let deps = dependents.get(&key).map(Vec::as_slice).unwrap_or(&[]);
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
        // BUG-031: actuators receive executable names only — strip any
        // directories a profile/user entry may carry, warn when the
        // 16 kbps floor raises a requested rate, and never plan a
        // throttle for an exe already planned for suspension.
        fn exe_basename(raw: &str) -> String {
            raw.rsplit(['\\', '/'])
                .find(|part| !part.is_empty())
                .unwrap_or(raw)
                .to_owned()
        }
        let suspended: std::collections::BTreeSet<String> = out
            .actions
            .iter()
            .filter_map(|action| match action {
                PlannedAction::SuspendApp { exe } => Some(ProtectedList::normalize_name(exe)),
                _ => None,
            })
            .collect();
        let mut combined: BTreeMap<String, (String, u32, bool)> = BTreeMap::new();
        for t in profile_throttles {
            let exe = exe_basename(&t.exe);
            let k = ProtectedList::normalize_name(&exe);
            if t.kbps < 16 {
                out.warnings.push(format!(
                    "throttle rate for '{exe}' raised from {} to 16 kbps (floor)",
                    t.kbps
                ));
            }
            combined.insert(k, (exe, t.kbps.max(16), false));
        }
        for t in user_throttles {
            let exe = exe_basename(&t.exe);
            let k = ProtectedList::normalize_name(&exe);
            if t.kbps < 16 {
                out.warnings.push(format!(
                    "throttle rate for '{exe}' raised from {} to 16 kbps (floor)",
                    t.kbps
                ));
            }
            combined.insert(k, (exe, t.kbps.max(16), true));
        }
        for (stem, (exe, kbps, is_user)) in combined {
            if suspended.contains(&stem) {
                out.warnings.push(format!(
                    "throttle for '{exe}' skipped: already planned for suspension"
                ));
                continue;
            }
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
#[path = "policy_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "policy_plan_tests.rs"]
mod plan_tests;
