use super::*;
use radial_network_path::adapters::{AdapterInfo, AdapterSnapshot};
use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;

fn source() -> &'static str {
    include_str!("network_path_commands.rs")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-ui")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn adapter(index: u32, tunnel_like: bool) -> AdapterInfo {
    AdapterInfo {
        index,
        ipv6_index: index + 10,
        name: "Ethernet".into(),
        description: "Test adapter".into(),
        if_type: if tunnel_like { 131 } else { 6 },
        oper_status: 1,
        oper_up: true,
        mtu: 1500,
        tunnel_like,
        ipv4_metric: 25,
        ipv6_metric: 25,
        addresses: vec![radial_network_path::adapters::AdapterAddress {
            ip: IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
            prefix_len: 8,
        }],
        gateways: vec![],
    }
}

#[test]
fn boundary_is_honest_and_read_only() {
    assert!(BOUNDARY_NOTE.contains("Read-only diagnostics only"));
    assert!(BOUNDARY_NOTE.contains("no packet interception"));
    assert!(BOUNDARY_NOTE.contains("remote relay"));
    assert!(BOUNDARY_NOTE.contains("No traffic is steered"));
    assert!(BOUNDARY_NOTE.contains("no ping improvement is claimed"));
    for forbidden in ["simulation", "loopback", "multipath", "owned routes"] {
        assert!(
            !BOUNDARY_NOTE.to_ascii_lowercase().contains(forbidden),
            "boundary must not mention {forbidden}"
        );
    }
}

#[test]
fn status_reports_read_only_mode_and_legacy_files_without_parsing() {
    let dir = temp_dir("network-path-status");
    let missing = status_payload(&dir, false);
    assert_eq!(missing["feature_enabled"], false);
    assert_eq!(missing["query_mode"], "read_only");
    assert_eq!(missing["legacy_files"]["network_path_json"], false);
    assert_eq!(missing["legacy_files"]["network_path_secrets_json"], false);
    assert_eq!(missing["legacy_files"]["network_path_routes_json"], false);

    // Presence only: corrupt legacy files are reported as present and never parsed.
    for name in [
        "network_path.json",
        "network_path_secrets.json",
        "network_path_routes.json",
    ] {
        fs::write(dir.join(name), b"{not json").unwrap();
    }
    let present = status_payload(&dir, true);
    assert_eq!(present["feature_enabled"], true);
    assert_eq!(present["legacy_files"]["network_path_json"], true);
    assert_eq!(present["legacy_files"]["network_path_secrets_json"], true);
    assert_eq!(present["legacy_files"]["network_path_routes_json"], true);
    assert_eq!(present["query_mode"], "read_only");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn diagnostics_summarizes_adapter_snapshot_read_only() {
    let snapshot = AdapterSnapshot::from_adapters(vec![adapter(1, false), adapter(2, true)]);
    let payload = diagnostics_payload(true, snapshot);
    assert_eq!(payload["feature_enabled"], true);
    assert_eq!(payload["read_only"], true);
    assert_eq!(payload["boundary"], BOUNDARY_NOTE);
    assert_eq!(payload["summary"]["adapter_count"], 2);
    assert_eq!(payload["summary"]["oper_up_count"], 2);
    assert_eq!(payload["summary"]["tunnel_like_count"], 1);
    assert_eq!(payload["summary"]["address_count"], 2);
    let warnings = payload["warnings"].as_array().unwrap();
    assert!(warnings
        .iter()
        .any(|w| w.as_str().unwrap().contains("Background")));
    assert_eq!(payload["probe_status"]["status"], "not_run");
    assert_eq!(payload["probe_status"]["available"], false);
}

#[test]
fn only_read_only_diagnostics_remain_no_mutation_commands() {
    let src = source();
    for removed in [
        "network_path_capabilities",
        "network_path_validate_profile",
        "network_path_save_profile",
        "network_path_set_secret",
        "network_path_test_peer",
        "network_path_route_preview",
        "network_path_route_apply",
        "network_path_route_restore",
        "network_path_simulator_start",
        "network_path_simulator_stop",
        "network_path_routes::",
        "mod network_path_routes",
        "network_path_store",
        "start_reference",
        "RouteService",
    ] {
        assert!(
            !src.contains(removed),
            "removed surface still present: {removed}"
        );
    }
    assert!(src.contains("pub async fn network_path_status"));
    assert!(src.contains("pub async fn network_path_list_adapters"));
    assert!(src.contains("pub async fn network_path_diagnostics"));
}
