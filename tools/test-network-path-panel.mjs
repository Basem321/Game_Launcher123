// Network Path panel contract: explicit opt-in controls, honest
// simulation-only/live-unavailable labeling, and ungated recovery.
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
const guardRoutes = readSrc("network_path_commands/routes.rs");
const guardSimulation = readSrc("network_path_commands/simulation.rs");

test("Network nav exposes an explicit user-mode panel", () => {
  assert.ok(html.includes('id="tabbtn-netpath"'), "Network nav tab must exist");
  assert.ok(html.includes('data-tab="netpath"'), "Network tab routes through nav tabs");
  assert.ok(html.includes('id="tab-netpath"'), "Network panel container must exist");
  assert.ok(html.includes("no packet interception"), "boundary note must reject interception");
  assert.ok(html.includes("simulation is deterministic and loopback-only"), "must label simulation");
  assert.ok(html.includes("unavailable"), "must state live unavailability");
  assert.ok(panel.includes("Read-only adapters"), "adapter discovery must be labeled read-only");
  assert.ok(panel.includes("Loopback simulator"), "simulator must be clearly labeled");
  assert.ok(panel.includes("Test loopback peer"), "peer test must be labeled loopback");
  assert.ok(panel.includes("Restore all owned routes"), "owned-route restore must be visible");
});

test("Network feature flag is opt-in and gates mutations in UI", () => {
  assert.ok(modals.includes('featureCheck("network_path_engine"'), "Settings must expose opt-in flag");
  assert.ok(panel.includes("network_path_engine is disabled in Settings"), "disabled state must be explicit");
  assert.ok(panel.includes("network_path_simulator_start"), "simulator start command must be wired");
  assert.ok(panel.includes("network_path_route_apply"), "route apply command must be wired");
  assert.ok(panel.includes("network_path_route_restore"), "route restore command must be wired");
  assert.ok(panel.includes("confirmation_token"), "route apply must require a preview token");
  assert.ok(!panel.includes("winDivert") && !panel.includes("WinDivert"), "no interception layer in UI");
});

test("backend gates mutations but never stop or restore", () => {
  const restoreStart = guardRoutes.indexOf("pub async fn network_path_route_restore");
  const restoreBody = guardRoutes.slice(restoreStart);
  assert.ok(restoreStart >= 0, "restore handler must exist");
  assert.ok(
    !restoreBody.slice(0, restoreBody.indexOf("\n}\n") + 3).includes("ensure_network_path_engine"),
    "route restore must stay ungated (rollback-safe)",
  );
  const stopStart = guardSimulation.indexOf("pub async fn network_path_simulator_stop");
  const stopBody = guardSimulation.slice(stopStart);
  assert.ok(stopStart >= 0, "simulator stop handler must exist");
  assert.ok(
    !stopBody.slice(0, stopBody.indexOf("\n}\n") + 3).includes("ensure_network_path_engine"),
    "simulator stop must stay ungated",
  );
  const restoreUi = panel.slice(panel.indexOf("async function restoreRoutes"));
  assert.ok(
    !restoreUi.slice(0, restoreUi.indexOf("\n}\n") + 3).includes("featureOn"),
    "UI restore action must not be gated",
  );
});

test("Guard panel routes the Network tab without breaking Guard tabs", () => {
  assert.ok(guardPanel.includes("refreshNetworkPathPanel"), "Guard nav delegates Network tab");
  assert.ok(guardPanel.includes('tab === "netpath"'), "Network tab path must be explicit");
  assert.ok(guardPanel.includes("tab === \"guard\"") && guardPanel.includes("overview"), "Guard tabs stay intact");
});
