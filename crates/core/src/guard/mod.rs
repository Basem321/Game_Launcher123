//! Game Guard pure domain layer: catalog, deny list, profiles, policy planning, and journal types.

pub mod catalog;
pub mod journal;
pub mod policy;
pub mod profile;
pub mod protected;
pub mod telemetry;

pub use catalog::{Catalog, CatalogEntry, CatalogEntryKind};
pub use journal::{GameRef, Journal, JournalChange, JournalState, ServiceStartKind};
pub use policy::{
    PlanResult, PlannedAction, PolicyEngine, PolicyError, RuntimeContext, SkippedTarget,
};
pub use profile::{GuardProfiles, ProfileConfig, ResolvedProfile, ThrottleSpec};
pub use protected::{ProtectedContext, ProtectedList};
pub use telemetry::{analyze_bufferbloat, BufferbloatAnalysis, BufferbloatKind};
