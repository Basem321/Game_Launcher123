// Network Path contract: read-only diagnostics only. No route, adapter,
// DNS, firewall, simulator, relay, secret, profile, or steering commands
// exist in the UI or backend; only three read-only commands ship.
// Run: node --test tools/test-network-path-panel.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";

const readUi = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${relative}`, import.meta.url), "utf8");
const readSrc = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/src/${relative}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");

const html = readUi("index.html").replace(/\r\n/g, "\n");
const panel = readUi("modules/network-path-panel.js").replace(/\r\n/g, "\n");
const guardPanel = readUi("modules/guard-panel.js");
const modals = readUi("modules/modals.js");
const advanced = readUi("modules/advanced.js");
const commands = readSrc("network_path_commands.rs");
const adapter = readUi("hero_adapter.js");
const manifest = readSrc("command_manifest.rs");
const main = readSrc("main.rs");
const capabilities = readFileSync(
  new URL("../crates/launcher-ui/capabilities/default.json", import.meta.url),
  "utf8",
);

const NETWORK_PATH_COMMANDS = [
  "network_path_status",
  "network_path_list_adapters",
  "network_path_diagnostics",
];

test("Network Path panel is read-only diagnostics inside Advanced", () => {
  const invoked = [
    ...new Set([...panel.matchAll(/invoke\(\s*"([^"]+)"/g)].map((match) => match[1])),
  ].sort();
  assert.deepEqual(invoked, [...NETWORK_PATH_COMMANDS].sort());
  assert.ok(panel.includes("Read-only diagnostics"), "panel must label diagnostics read-only");
  assert.ok(panel.includes("network_path_engine is on in Advanced"), "feature state must be explicit");
  for (const forbidden of ["WinDivert", "Wintun", "Npcap", "winDivert", "wintun", "npcap"]) {
    assert.ok(!panel.includes(forbidden), `panel must not mention ${forbidden}`);
  }
  const advancedAt = html.indexOf('id="advancedOverlay"');
  assert.ok(advancedAt > 0, "Advanced overlay must exist");
  assert.ok(advancedAt < html.indexOf('id="tabbtn-netpath"'), "Network Path nav stays inside Advanced");
  assert.ok(advancedAt < html.indexOf('id="tab-netpath"'), "Network Path panel stays inside Advanced");
  assert.ok(html.includes('id="advancedNetworkPathEngine"'), "Advanced exposes network_path_engine");
  assert.ok(html.includes("no packet interception"), "boundary note must reject interception");
  assert.ok(html.includes("Read-only diagnostics only"), "boundary must state read-only diagnostics");
  assert.ok(html.includes("no ping improvement is claimed"), "boundary must make no ping claim");
  assert.ok(!html.includes("tabbtn-lowerping") && !html.includes("tab-lowerping"),
    "removed Lower Ping relay tab must be gone");
  for (const oldPitch of [
    "Relay Setup", "relay probing", "loopback-only", "Live multipath",
    "deterministic", "Restore all owned routes", "Stop simulation",
  ]) {
    assert.ok(!html.includes(oldPitch), `stale Network Path copy must be gone: ${oldPitch}`);
  }
  assert.ok(!/winDivert|wintun|npcap|WinDivert|Wintun|Npcap/i.test(html), "no interception APIs in HTML");
});

test("Advanced flag stays opt-in and read-only, and Settings hides it", () => {
  assert.ok(!modals.includes('featureCheck("network_path_engine"'), "Settings hides the technical flag");
  assert.ok(!modals.includes('id="optGuard"'), "Settings hides the technical Guard toggle");
  assert.ok(!modals.includes("optProxy") && !modals.includes("mediaProxyUrl"), "media proxy setting removed");
  assert.ok(html.includes('id="advancedGuardNotifications"'), "Advanced exposes Guard notifications");
  assert.ok(advanced.includes('invoke("set_features", { features: nextFeatures, changed: ["network_path_engine"] })'));
  assert.ok(advanced.includes("read-only diagnostics"), "Advanced copy must stay read-only");
  for (const forbidden of ["network_path_simulator_start", "network_path_route_apply", "confirmation_token"]) {
    assert.ok(!advanced.includes(forbidden), `Advanced must not reference ${forbidden}`);
    assert.ok(!panel.includes(forbidden), `panel must not reference ${forbidden}`);
  }
});

test("backend keeps only three read-only handlers and no route/simulator store", () => {
  const exported = [...commands.matchAll(/pub async fn (network_path_[a-z_]+)/g)].map((match) => match[1]);
  assert.deepEqual(exported, NETWORK_PATH_COMMANDS, "exactly three handlers");
  for (const forbidden of [
    "network_path_capabilities", "network_path_validate_profile", "network_path_save_profile",
    "network_path_set_secret", "network_path_test_peer", "network_path_route_preview",
    "network_path_route_apply", "network_path_route_restore", "network_path_simulator_start",
    "network_path_simulator_stop", "network_path_routes::", "mod network_path_routes",
    "network_path_store", "start_reference", "RouteService",
    "CreateIpForwardEntry", "DeleteIpForwardEntry",
  ]) {
    assert.ok(!commands.includes(forbidden), `removed surface still present: ${forbidden}`);
  }
  assert.ok(commands.includes("legacy_files") && commands.includes("is_file()"));
  assert.ok(commands.includes('"query_mode": "read_only"'));
  assert.ok(!commands.includes("serde_json::from_str") && !commands.includes("read_to_string"),
    "legacy files are checked for presence only, never parsed");
  assert.ok(!commands.includes("fs::write") && !commands.includes("fs::remove_file"));
  for (const removed of [
    "src/network_path_commands/routes.rs",
    "src/network_path_commands/simulation.rs",
    "src/network_path_routes.rs",
    "src/network_path_store.rs",
  ]) {
    assert.ok(!existsSync(new URL(`../crates/launcher-ui/${removed}`, import.meta.url)), `${removed} must be deleted`);
  }
});

test("Guard panel routes the Network tab without breaking Guard tabs", () => {
  assert.ok(guardPanel.includes("refreshNetworkPathPanel"), "Guard nav delegates Network tab");
  assert.ok(guardPanel.includes('tab === "netpath"'), "Network tab path must be explicit");
  assert.ok(guardPanel.includes("tab === \"guard\"") && guardPanel.includes("overview"), "Guard tabs stay intact");
  assert.ok(!guardPanel.includes("lower-ping-relay-panel") && !guardPanel.includes("refreshLowerPingPanel"),
    "removed relay panel must be unimported");
});

test("three Network Path commands stay in exact ACL sync", () => {
  const permission = (cmd) => `allow-${cmd.replace(/_/g, "-")}`;
  for (const cmd of NETWORK_PATH_COMMANDS) {
    assert.ok(manifest.includes(`"${cmd}"`), `command_manifest missing ${cmd}`);
    assert.ok(new RegExp(`\\b${cmd}\\b`).test(main), `main.rs handler missing ${cmd}`);
    assert.ok(capabilities.includes(`"${permission(cmd)}"`), `capability missing ${cmd}`);
    assert.ok(adapter.includes(`"${cmd}"`), `hero_adapter mirror missing ${cmd}`);
  }
  const manifestNetwork = [...manifest.matchAll(/"(network_path_[a-z_]+)"/g)].map((match) => match[1]);
  assert.deepEqual(manifestNetwork, NETWORK_PATH_COMMANDS, "manifest lists exactly three commands in order");
  const handlerBlock = main.slice(main.indexOf("generate_handler!["), main.indexOf("])", main.indexOf("generate_handler![")));
  const mainNetwork = [...handlerBlock.matchAll(/network_path_commands(?:::routes|::simulation)?::(network_path_[a-z_]+)/g)]
    .map((match) => match[1]);
  assert.deepEqual(mainNetwork, NETWORK_PATH_COMMANDS, "main.rs registers exactly three commands in order");
  const adapterNetwork = [...adapter.matchAll(/"(network_path_[a-z_]+)"/g)].map((match) => match[1]);
  assert.deepEqual(adapterNetwork, NETWORK_PATH_COMMANDS, "adapter mirror lists exactly three commands in order");
  const capabilityNetwork = [...capabilities.matchAll(/"allow-network-path-[a-z-]+"/g)].map((match) => match[0].slice(1, -1));
  assert.deepEqual(capabilityNetwork, NETWORK_PATH_COMMANDS.map(permission), "capabilities grant exactly three commands");
});
