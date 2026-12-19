use super::{ensure_network_path_engine, BOUNDARY_NOTE};

#[test]
fn mutations_require_the_opt_in_feature_flag() {
    assert!(ensure_network_path_engine(false).is_err());
    assert!(ensure_network_path_engine(true).is_ok());
    assert!(BOUNDARY_NOTE.contains("no packet interception"));
    assert!(BOUNDARY_NOTE.contains("simulation is deterministic and loopback-only"));
}
