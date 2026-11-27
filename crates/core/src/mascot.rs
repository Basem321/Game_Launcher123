//! Framework-free mascot sequence contracts used by the Rust core.

mod cancellation;
mod spin_sequence;

pub use cancellation::CancellationToken;
pub use spin_sequence::{
    MascotStage, SpinSequence, SpinSequenceError, SpinSequenceState, SpinWheel,
    NORMAL_SEQUENCE_ORDER,
};
