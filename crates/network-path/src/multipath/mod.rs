//! Logical sequencing, bounded replay state, paths, scheduling, and disabled FEC.

mod dedup;
mod duplication;
mod fec;
mod path;
mod path_manager;
mod scheduler;
mod sequencing;

pub use dedup::{Acceptance, ReplaySessions, ReplayWindow};
pub use duplication::DuplicationBudget;
pub use fec::{DisabledFec, FecStrategy};
pub use path::{PathHealth, PathMetrics, RelayPath};
pub use path_manager::PathManager;
pub use sequencing::SequenceManager;
