//! Game Guard pure domain layer: catalog, deny list, profiles, policy planning, and journal types.

pub mod anti_cheat;
pub mod anti_cheat_consent;
pub mod catalog;
pub mod journal;
pub mod policy;
pub mod profile;
pub mod protected;
pub mod telemetry;

pub use anti_cheat::{
    exe_stem, is_protected_anti_cheat_process, AntiCheatProvider, AntiCheatRegistry,
};
pub use anti_cheat_consent::{
    consent_refusal_for_exe_in, consent_refusal_for_exe_opt, REMOTE_CONSENT_FILE,
};
pub use catalog::{Catalog, CatalogEntry, CatalogEntryKind};
pub use journal::{GameRef, Journal, JournalChange, JournalState, ServiceStartKind};
pub use policy::{
    PlanResult, PlannedAction, PolicyEngine, PolicyError, RuntimeContext, SkippedTarget,
};
pub use profile::{GuardProfiles, ProfileConfig, ResolvedProfile, ThrottleSpec};
pub use protected::{ProtectedContext, ProtectedList};
pub use telemetry::{analyze_bufferbloat, BufferbloatAnalysis, BufferbloatKind};
