//! IGDB/SteamGridDB resolution through the media Worker (public URL + install id only).

#[path = "worker_resolve.rs"]
mod worker_resolve;

pub(crate) use worker_resolve::{resolve_worker_igdb, resolve_worker_sgdb};

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
