mod config;
mod mutation;
mod query;

use radial_core::guard::ServiceStartKind;
use windows::Win32::System::Services::SC_HANDLE;

pub struct ServiceSnapshot {
    pub original_start: ServiceStartKind,
    pub was_running: bool,
    pub active_dependents: Vec<String>,
}

pub(super) struct ScmGuard(pub(super) SC_HANDLE);

pub use mutation::{disable_and_stop, restore_service};
pub use query::{inspect_service, query_active_dependents};
