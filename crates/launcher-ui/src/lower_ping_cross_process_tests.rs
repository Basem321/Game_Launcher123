//! Genuine separate-OS-process tests for the settings/features
//! transaction lock and persistence.
//!
//! Each child is the current test binary spawned with `--exact
//! ...::cross_process_child_worker` plus role/data-dir environment
//! variables (see `lower_ping_cross_process_child.rs`). Children run the
//! real production lock and file persistence against isolated temp data
//! directories; parent/child handshakes use stdout lines and stdin
//! commands, and every wait is bounded. Only one cross-process test runs
//! at a time (the static serial mutex) to bound memory use on low-RAM
//! hosts.

#[path = "lower_ping_cross_process_fixtures.rs"]
mod fixtures;

#[path = "lower_ping_cross_process_harness.rs"]
mod harness;

#[path = "lower_ping_cross_process_child.rs"]
mod child;

#[path = "lower_ping_cross_process_race_tests.rs"]
mod race_tests;

#[path = "lower_ping_cross_process_rollback_tests.rs"]
mod rollback_tests;

#[path = "lower_ping_cross_process_lock_tests.rs"]
mod lock_tests;

#[path = "lower_ping_cross_process_termination_tests.rs"]
mod termination_tests;

use fixtures::*;
use harness::*;
