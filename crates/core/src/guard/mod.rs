//! Game Guard pure domain layer: catalog, deny list, profiles, policy planning, and journal types.

pub mod catalog;
pub mod journal;
pub mod policy;
pub mod profile;
pub mod protected;

pub use catalog::{Catalog, CatalogEntry, CatalogEntryKind};
pub use journal::{GameRef, Journal, JournalChange, JournalState, ServiceStartKind};
pub use policy::{PlannedAction, PlanResult, PolicyEngine, PolicyError, RuntimeContext, SkippedTarget};
pub use profile::{GuardProfiles, ProfileConfig, ResolvedProfile, ThrottleSpec};
pub use protected::{ProtectedContext, ProtectedList};
