//! Path-only probes, EWMA statistics, scoring, and switch hysteresis.

mod hysteresis;
mod probe;
mod scoring;
mod statistics;

pub use hysteresis::should_switch;
pub use probe::ProbeBook;
pub use scoring::{record_probe, score_path, PathScore};
pub use statistics::Ewma;
