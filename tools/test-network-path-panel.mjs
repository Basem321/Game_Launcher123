// Network Path panel contract: explicit opt-in controls behind the
// collapsed Advanced sheet, honest simulation-only/live-unavailable
// labeling, and ungated recovery. The main Launcher never exposes these
// technical controls directly; recovery commands stay ungated.
// Run: node --test tools/test-network-path-panel.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const readUi = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${relative}`, import.meta.url), "utf8");
const readSrc = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/src/${relative}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");

const html = readUi("index.html");
const panel = readUi("modules/network-path-panel.js");
const guardPanel = readUi("modules/guard-panel.js");
const modals = readUi("modules/modals.js");
const advanced = readUi("modules/advanced.js");
const guardRoutes = readSrc("network_path_commands/routes.rs");
const guardSimulation = readSrc("network_path_commands/simulation.rs");

const NETWORK_PATH_COMMANDS = [
  "network_path_status", "network_path_capabilities", "network_path_validate_profile",
  "network_path_save_profile", "network_path_set_secret", "network_path_list_adapters",
  "network_path_test_peer", "network_path_route_preview", "network_path_route_apply",
  "network_path_route_restore", "network_path_simulator_start",
  "network_path_simulator_stop", "network_path_diagnostics",
];

function slice(source, startMarker, endMarker) {
  const start = source.indexOf(startMarker);
  assert.ok(start >= 0, `missing ${startMarker}`);
  const end = source.indexOf(endMarker, start);
  return source.slice(start, end >= 0 ? end : undefined);
}

test("Network nav exposes an explicit user-mode panel inside Advanced", () => {
  assert.ok(html.includes('id="tabbtn-netpath"'), "Network nav tab must exist");
  assert.ok(html.includes('data-tab="netpath"'), "Network tab routes through nav tabs");
  assert.ok(html.includes('id="tab-netpath"'), "Network panel container must exist");
  const advancedAt = html.indexOf('id="advancedOverlay"');
  assert.ok(advancedAt > 0, "Advanced overlay must exist");
  assert.ok(advancedAt < html.indexOf('id="tabbtn-netpath"'), "Network nav stays inside Advanced");
  assert.ok(advancedAt < html.indexOf('id="tab-netpath"'), "Network panel stays inside Advanced");
  assert.ok(html.includes("no packet interception"), "boundary note must reject interception");
  assert.ok(html.includes("simulation is deterministic and loopback-only"), "must label simulation");
  assert.ok(html.includes("unavailable"), "must state live unavailability");
  assert.ok(panel.includes("Read-only adapters"), "adapter discovery must be labeled read-only");
  assert.ok(panel.includes("Loopback simulator"), "simulator must be clearly labeled");
  assert.ok(panel.includes("Test loopback peer"), "peer test must be labeled loopback");
  assert.ok(panel.includes("Restore all owned routes"), "owned-route restore must be visible");
  assert.ok(panel.includes('id="netpathSimStop"'), "Stop simulation must exist");
  assert.ok(panel.includes('id="netpathRestoreBtn"'), "Restore all owned routes must exist");
  assert.match(panel, /id="netpathApplyBtn"[^>]*disabled/, "route apply starts disabled until preview token");
  assert.ok(!/winDivert|wintun|npcap|WinDivert|Wintun|Npcap/i.test(panel), "panel never uses interception APIs");
});

test("Network feature flag is opt-in in Advanced and gates mutations in UI", () => {
  assert.ok(!modals.includes('featureCheck("network_path_engine"'), "normal Settings must hide the technical flag");
  assert.ok(!modals.includes('id="optGuard"'), "normal Settings must hide the technical Guard toggle");
  assert.ok(html.includes('id="advancedNetworkPathEngine"'), "Advanced must expose network_path_engine");
  assert.ok(html.includes('id="advancedGuardNotifications"'), "Advanced must expose Guard notifications");
  assert.ok(advanced.includes('"set_features"') && advanced.includes("network_path_engine"), "Advanced saves the opt-in");
  assert.ok(panel.includes("network_path_engine is disabled in Advanced"), "disabled state must be explicit");
  assert.ok(panel.includes("network_path_simulator_start"), "simulator start command must be wired");
  assert.ok(panel.includes("network_path_route_apply"), "route apply command must be wired");
  assert.ok(panel.includes("network_path_route_restore"), "route restore command must be wired");
  assert.ok(panel.includes("confirmation_token"), "route apply must require a preview token");
  assert.ok(!panel.includes("winDivert") && !panel.includes("WinDivert"), "no interception layer in UI");
});

test("backend gates apply and start but never stop or restore", () => {
  const restoreStart = guardRoutes.indexOf("pub async fn network_path_route_restore");
  const restoreBody = guardRoutes.slice(restoreStart);
  assert.ok(restoreStart >= 0, "restore handler must exist");
  assert.ok(
    !restoreBody.slice(0, restoreBody.indexOf("\n}\n") + 3).includes("ensure_network_path_engine"),
    "route restore must stay ungated (rollback-safe)",
  );
  const applyStart = guardRoutes.indexOf("pub async fn network_path_route_apply");
  const applyBody = guardRoutes.slice(applyStart);
  assert.ok(applyStart >= 0, "apply handler must exist");
  const applyHead = applyBody.slice(0, applyBody.indexOf("\n}\n") + 3);
  assert.ok(applyHead.includes("ensure_network_path_engine"), "route apply must be gated");
  assert.ok(applyBody.includes("confirmation_token"), "route apply must require a confirmation token");
  const stopStart = guardSimulation.indexOf("pub async fn network_path_simulator_stop");
  const stopBody = guardSimulation.slice(stopStart);
  assert.ok(stopStart >= 0, "simulator stop handler must exist");
  assert.ok(
    !stopBody.slice(0, stopBody.indexOf("\n}\n") + 3).includes("ensure_network_path_engine"),
    "simulator stop must stay ungated",
  );
  const simStart = guardSimulation.indexOf("pub async fn network_path_simulator_start");
  const simBody = guardSimulation.slice(simStart);
  assert.ok(simStart >= 0, "simulator start handler must exist");
  assert.ok(
    simBody.slice(0, simBody.indexOf("\n}\n") + 3).includes("ensure_network_path_engine"),
    "simulator start must be gated",
  );
  const startHelper = slice(guardSimulation, "pub(crate) fn start_reference_simulation_sync", "#[tauri::command]\npub async fn network_path_simulator_stop");
  assert.ok(startHelper.includes("ensure_network_path_engine"), "shared auto-start path must keep the gate");
  const restoreUi = panel.slice(panel.indexOf("async function restoreRoutes"));
  assert.ok(
    !restoreUi.slice(0, restoreUi.indexOf("\n}\n") + 3).includes("featureOn"),
    "UI restore action must not be gated",
  );
  assert.ok(!slice(panel, "async function restoreRoutes", "async function onAction").includes("featureOn"),
    "restore handler must never check the feature flag");
  const stopUi = slice(panel, 'else if (id === "netpathSimStop")', 'else if (id === "netpathTestPeer")');
  assert.ok(stopUi.includes('invoke("network_path_simulator_stop", {})'), "UI stop must call the ungated command");
  assert.ok(!stopUi.includes("featureOn()"), "UI stop must not be feature-gated");
  const updateUi = slice(panel, "function updateButtons", "function ensureControls");
  assert.ok(updateUi.includes("netpathSimStart") && updateUi.includes("netpathApplyBtn"),
    "only simulation start and route apply are feature/token gated in the UI");
  assert.ok(updateUi.includes("confirmation_token"), "apply button requires a preview token");
  assert.ok(!updateUi.includes("netpathSimStop") && !updateUi.includes("netpathRestoreBtn"),
    "stop and restore buttons are never disabled by feature gating");
  assert.ok(panel.includes("network_path_engine is disabled in Advanced"), "disabled state is explicit");
});

test("Guard panel routes the Network tab without breaking Guard tabs", () => {
  assert.ok(guardPanel.includes("refreshNetworkPathPanel"), "Guard nav delegates Network tab");
  assert.ok(guardPanel.includes('tab === "netpath"'), "Network tab path must be explicit");
  assert.ok(guardPanel.includes("tab === \"guard\"") && guardPanel.includes("overview"), "Guard tabs stay intact");
});

test("13 Network Path commands stay in exact ACL sync", () => {
  assert.equal(NETWORK_PATH_COMMANDS.length, 13);
  const read = (relative) => readSrc(relative).replace(/\r\n/g, "\n");
  const manifest = read("command_manifest.rs");
  const main = read("main.rs");
  const capabilities = readFileSync(
    new URL("../crates/launcher-ui/capabilities/default.json", import.meta.url), "utf8",
  );
  const adapter = readUi("hero_adapter.js");
  const expectedName = (cmd) => cmd;
  const expectedPermission = (cmd) => `allow-${cmd.replace(/_/g, "-")}`;
  for (const cmd of NETWORK_PATH_COMMANDS) {
    assert.ok(manifest.includes(`"${expectedName(cmd)}"`), `command_manifest missing ${cmd}`);
    assert.ok(new RegExp(`\\b${cmd}\\b`).test(main), `main.rs handler missing ${cmd}`);
    assert.ok(capabilities.includes(`"${expectedPermission(cmd)}"`), `capability missing ${cmd}`);
    assert.ok(adapter.includes(`"${cmd}"`), `hero_adapter mirror missing ${cmd}`);
  }
  const manifestNetwork = [...manifest.matchAll(/"(network_path_[a-z_]+)"/g)].map((m) => m[1]);
  assert.deepEqual(manifestNetwork, NETWORK_PATH_COMMANDS, "manifest must list exactly the 13 commands");
  const mainHandlerBlock = main.slice(main.indexOf("generate_handler!["), main.indexOf("])", main.indexOf("generate_handler![")));
  const mainNetwork = [...mainHandlerBlock.matchAll(/network_path_commands::(?:routes::|simulation::)?(network_path_[a-z_]+)/g)]
    .map((m) => m[1]);
  assert.deepEqual(mainNetwork, NETWORK_PATH_COMMANDS, "main.rs register_handler must list exactly the 13 commands in order");
  const adapterNetwork = [...adapter.matchAll(/"(network_path_[a-z_]+)"/g)].map((m) => m[1]);
  assert.deepEqual(adapterNetwork, NETWORK_PATH_COMMANDS, "adapter mirror must list exactly the 13 commands");
  const capabilityNetwork = [...capabilities.matchAll(/"allow-network-path-[a-z-]+"/g)].map((m) => m[0].slice(1, -1));
  assert.deepEqual(capabilityNetwork, NETWORK_PATH_COMMANDS.map(expectedPermission),
    "capabilities must grant exactly the 13 commands");
});
