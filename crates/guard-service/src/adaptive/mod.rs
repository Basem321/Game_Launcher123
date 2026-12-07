//! Adaptive Bandwidth Guard: measurement-driven, fully reversible network contention control.
//!
//! The controller only runs while a game session is active. It never kills a
//! process, never opens a handle on the game or anti-cheat processes, and never
//! changes game priority/affinity. Every mutation is journaled before it is
//! applied so session-end (or crash) rollback restores the machine.

pub mod baseline;
pub mod candidates;
pub mod constants;
pub mod controller;
pub mod exclusions;
pub mod experiment;
pub mod flows;
pub mod ladder;
pub mod memory;
pub mod report;
pub mod signals;
pub mod tuning;

#[cfg(test)]
mod integration_tests;

pub use controller::{AdaptiveCommand, AdaptiveController};
