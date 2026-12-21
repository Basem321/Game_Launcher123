// Lower the Ping! contract — honest Local Anti-Spike Mode. The main-view
// switch is a local switch only: no driver, relay, VPS, route, traffic
// simulation, or base ISP/server ping claim. ON/OFF go through the single
// `set_lower_ping_enabled` transaction; ON reads `lower_ping_local_status`
// for Off / Needs Guard / Active / Degraded / Blocked. Guard lifecycle
// stays owned solely by `game_guard_enabled`.
// Run: node --test tools/test-lower-ping.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";

const readUi = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${relative}`, import.meta.url), "utf8");
const readSrc = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/src/${relative}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");

const html = readUi("index.html").replace(/\r\n/g, "\n");
const app = readUi("app.js").replace(/\r\n/g, "\n");
const lowerPingSrc = readUi("modules/lower-ping.js").replace(/\r\n/g, "\n");
const advancedSrc = readUi("modules/advanced.js").replace(/\r\n/g, "\n");
const modalsSrc = readUi("modules/modals.js").replace(/\r\n/g, "\n");
const guardPanelSrc = readUi("modules/guard-panel.js").replace(/\r\n/g, "\n");
const consentSrc = readUi("modules/lower-ping-game-consent.js").replace(/\r\n/g, "\n");
const manifest = readSrc("command_manifest.rs");
const mainRs = readSrc("main.rs");
const lowerPingCommands = readSrc("lower_ping_commands.rs");
const consentCommands = readSrc("lower_ping_consent_commands.rs");
const launchHelpers = readSrc("launch_helpers.rs");
const libraryLaunch = readSrc("library_launch.rs");
const guardProbe = readSrc("guard_probe.rs");
const count = (haystack, needle) => haystack.split(needle).length - 1;

const OFF_TEXT = "Off — turn on for Local Anti-Spike Mode: a local switch only. No driver, relay, route, or traffic-steering changes; it does not reduce base ISP or server ping.";
const NEEDS_GUARD_TEXT = "On — needs Guard: the RadialGuard service is not running, so Local Anti-Spike Mode is not active yet. Nothing is rerouted or intercepted.";
const ACTIVE_TEXT = "On — Active (Local Anti-Spike): Guard is running and may reduce local spikes from background processes on this PC. No base ISP or server ping improvement is claimed.";
const DEGRADED_TEXT = "On — but Local Anti-Spike status cannot be verified (network_path_engine is Off or status is unreadable). Turn Lower the Ping! off and on again, or enable Network Path diagnostics in Advanced.";
const BLOCKED_TEXT = "Blocked by anti-cheat policy for this game — enable Lower the Ping! for it only from the warning dialog in the game menu.";

// --- Minimal DOM + RadialBridge harness for executing lower-ping.js ---
const elements = new Map();
const docListeners = new Map();
function makeEl(id) {
  const listeners = {};
  const attrs = {};
  const el = {
    id, dataset: {}, disabled: false, checked: false, hidden: false, textContent: "", innerHTML: "",
    setAttribute(key, value) { attrs[key] = String(value); },
    getAttribute(key) { return attrs[key] ?? null; },
    removeAttribute(key) { delete attrs[key]; },
    addEventListener(type, fn) { (listeners[type] ||= []).push(fn); },
    dispatch(type, init = {}) {
      const event = { type, target: el, preventDefault() {}, stopPropagation() {}, ...init };
      for (const fn of listeners[type] || []) fn(event);
      return event;
    },
    click() { return el.dispatch("click"); },
    reset() { el.disabled = false; el.checked = false; el.hidden = false; el.textContent = ""; el.dataset = {}; for (const k of Object.keys(attrs)) delete attrs[k]; },
  };
  return el;
}
function element(id) {
  if (!elements.has(id)) elements.set(id, makeEl(id));
  return elements.get(id);
}
for (const id of ["lowerPingRow", "lowerPingToggle", "lowerPingToggleText", "lowerPingStatus",
  "lowerPingNotice", "advancedNetworkPathEngine", "advancedGuardNotifications"]) element(id);
globalThis.document = {
  addEventListener(type, fn) { (docListeners.get(type) || docListeners.set(type, []).get(type)).push(fn); },
  dispatchEvent() {},
  getElementById(id) { return element(id); },
  querySelectorAll() { return []; },
  querySelector() { return null; },
};
globalThis.window = globalThis;
globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };

let calls = [];
let authoritative = { prefs: {}, features: {}, localStatus: { guardRunning: false, blockedByAntiCheat: false } };
let bridgeImpl = async () => ({});
function defaultBridge(name, args) {
  if (name === "set_lower_ping_enabled") {
    const enabled = args?.enabled === true;
    const prefs = { ...authoritative.prefs, lowerPingEnabled: enabled };
    const features = enabled ? { ...authoritative.features, network_path_engine: true } : { ...authoritative.features };
    authoritative = { ...authoritative, prefs, features };
    return Promise.resolve({
      lowerPingEnabled: enabled, networkPathEngine: features.network_path_engine === true,
      settings: structuredClone(prefs), features: structuredClone(features),
    });
  }
  if (name === "get_launcher_settings") return Promise.resolve(structuredClone(authoritative.prefs));
  if (name === "get_features") return Promise.resolve(structuredClone(authoritative.features));
  if (name === "lower_ping_local_status") {
    const prefs = authoritative.prefs, features = authoritative.features, status = authoritative.localStatus || {};
    return Promise.resolve({
      lowerPingEnabled: prefs.lowerPingEnabled === true,
      networkPathEngine: features.network_path_engine === true,
      guardRunning: status.guardRunning === true,
      degraded: prefs.lowerPingEnabled === true && features.network_path_engine !== true,
      blockedByAntiCheat: status.blockedByAntiCheat === true,
      gameConsent: null, mode: "local_anti_spike", note: "test",
    });
  }
  return Promise.resolve({});
}
globalThis.RadialBridge = {
  invoke(name, args) {
    calls.push({ name, args: args === undefined ? undefined : structuredClone(args) });
    return bridgeImpl(name, args);
  },
};

const { state } = await import("../crates/launcher-ui/ui/modules/state.js");
const lowerPing = await import("../crates/launcher-ui/ui/modules/lower-ping.js");
const toggle = element("lowerPingToggle"), notice = element("lowerPingNotice");
const statusEl = element("lowerPingStatus"), toggleText = element("lowerPingToggleText");
const row = element("lowerPingRow"), engineBox = element("advancedNetworkPathEngine");
const guardBox = element("advancedGuardNotifications");

const BASE_PREFS = { soundsEnabled: true, gameGuardEnabled: false, lowerPingEnabled: false, displayMode: "wheel" };
const BASE_FEATURES = { network_path_engine: false, cinematic_mode: false, guard_controls: true };

function reset({ prefs = {}, features = {}, localStatus = {} } = {}) {
  state.prefs = { ...BASE_PREFS, ...prefs };
  state.features = { ...BASE_FEATURES, ...features };
  state.uiTheme = { ...state.uiTheme, sounds: true };
  calls = [];
  authoritative = {
    prefs: structuredClone(state.prefs), features: structuredClone(state.features),
    localStatus: { guardRunning: false, blockedByAntiCheat: false, ...localStatus },
  };
  bridgeImpl = defaultBridge;
  for (const el of elements.values()) el.reset();
  lowerPing.renderLowerPing();
}
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
async function waitFor(predicate, timeout = 1500) {
  const started = Date.now();
  while (!predicate()) {
    if (Date.now() - started > timeout) throw new Error("waitFor timed out");
    await tick();
  }
  await tick();
}
async function clickToggle() {
  calls = [];
  toggle.click();
  await waitFor(() => calls.length > 0 && !toggle.disabled);
  await tick();
}
const nonSound = () => calls.map((c) => c.name).filter((n) => n !== "play_sound");
const sounds = () => calls.filter((c) => c.name === "play_sound").map((c) => c.args.event);
const only = (name) => calls.find((c) => c.name === name);

lowerPing.initLowerPing();

test("status exports and main-view HTML are honest Local Anti-Spike copy", () => {
  assert.equal(lowerPing.LOWER_PING_STATUS_OFF, OFF_TEXT);
  assert.equal(lowerPing.LOWER_PING_STATUS_NEEDS_GUARD, NEEDS_GUARD_TEXT);
  assert.equal(lowerPing.LOWER_PING_STATUS_ACTIVE, ACTIVE_TEXT);
  assert.equal(lowerPing.LOWER_PING_STATUS_DEGRADED, DEGRADED_TEXT);
  assert.equal(lowerPing.LOWER_PING_STATUS_BLOCKED, BLOCKED_TEXT);
  assert.ok(lowerPing.LOWER_PING_NOTE.includes("Local Anti-Spike Mode"));
  assert.ok(lowerPing.LOWER_PING_NOTE.includes("no base ISP or server ping improvement is claimed"));
  for (const id of ["lowerPingRow", "lowerPingToggle", "lowerPingToggleText", "lowerPingStatus", "lowerPingLabel", "lowerPingNote", "lowerPingNotice"]) {
    assert.equal(count(html, `id="${id}"`), 1, `${id} must exist exactly once`);
  }
  assert.ok(html.includes(OFF_TEXT), "initial HTML status matches the exported OFF copy");
  assert.ok(html.includes(lowerPing.LOWER_PING_NOTE), "initial HTML note matches the exported note");
  assert.ok(html.includes('id="lowerPingToggle" role="switch" aria-checked="false"'), "accessible switch markup");
  for (const stale of ["tabbtn-lowerping", "tab-lowerping", "lowerPingRelayPanel", "Relay Setup",
    "relay probing", "IPv4 UDP steering", "Wintun", "WinDivert", "Npcap", "lower_ping_results.json",
    "Stop simulation", "Restore all owned routes", "deterministic and loopback-only", "Live multipath"]) {
    assert.ok(!new RegExp(stale.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "i").test(html), `stale HTML copy: ${stale}`);
  }
  assert.ok(html.includes("no packet interception") && html.includes("no base ISP or server ping improvement is claimed"));
  assert.ok(html.includes("Read-only diagnostics"), "Network Path boundary is read-only diagnostics");
});

test("OFF renders honest copy with no backend calls", async () => {
  reset();
  assert.equal(row.dataset.state, "off");
  assert.equal(toggle.getAttribute("aria-checked"), "false");
  assert.equal(toggleText.textContent, "Off");
  assert.equal(statusEl.textContent, OFF_TEXT);
  assert.equal(engineBox.checked, false);
  assert.equal(guardBox.checked, false);
  calls = [];
  for (const fn of docListeners.get("radial-prefs-loaded") || []) fn();
  await tick();
  assert.deepEqual(calls, [], "OFF never queries status");
});

test("ON uses one transaction then reads local status and reaches Active", async () => {
  reset({ localStatus: { guardRunning: true } });
  await clickToggle();
  assert.deepEqual(nonSound(), ["set_lower_ping_enabled", "lower_ping_local_status"]);
  assert.deepEqual(only("set_lower_ping_enabled").args, { enabled: true });
  assert.deepEqual(only("lower_ping_local_status").args, {});
  assert.deepEqual(sounds(), ["toggle_on"]);
  assert.equal(state.prefs.lowerPingEnabled, true);
  assert.equal(state.prefs.gameGuardEnabled, false);
  assert.equal(state.features.network_path_engine, true);
  assert.equal(toggle.getAttribute("aria-checked"), "true");
  assert.equal(toggleText.textContent, "On");
  assert.equal(row.dataset.state, "active");
  assert.equal(statusEl.textContent, ACTIVE_TEXT);
  assert.equal(engineBox.checked, true);
  assert.equal(guardBox.checked, false);
});

test("ON maps Needs Guard / Blocked / Degraded / unreadable status honestly", async () => {
  reset({ localStatus: { guardRunning: false } });
  await clickToggle();
  assert.equal(row.dataset.state, "needs-guard");
  assert.equal(statusEl.textContent, NEEDS_GUARD_TEXT);
  assert.equal(toggle.getAttribute("aria-checked"), "true");

  authoritative.localStatus = { guardRunning: true, blockedByAntiCheat: true };
  await lowerPing.refreshLowerPingLocalStatus();
  assert.equal(row.dataset.state, "blocked");
  assert.equal(statusEl.textContent, BLOCKED_TEXT);

  state.features.network_path_engine = false;
  await lowerPing.refreshLowerPingLocalStatus();
  assert.equal(row.dataset.state, "degraded");
  assert.equal(statusEl.textContent, DEGRADED_TEXT);
  state.features.network_path_engine = true;

  bridgeImpl = async (name) => {
    if (name === "lower_ping_local_status") return { guardRunning: true, blockedByAntiCheat: false, degraded: true };
    return defaultBridge(name);
  };
  await lowerPing.refreshLowerPingLocalStatus();
  assert.equal(row.dataset.state, "degraded", "backend degraded flag wins");

  bridgeImpl = async (name) => {
    if (name === "lower_ping_local_status") throw new Error("status offline");
    return defaultBridge(name);
  };
  await lowerPing.refreshLowerPingLocalStatus();
  assert.equal(row.dataset.state, "degraded");
  assert.match(notice.textContent, /^Could not read Local Anti-Spike status: Error: status offline/);
  assert.equal(notice.hidden, false);
});

test("OFF persists only the switch and never changes features or Guard", async () => {
  reset({ prefs: { lowerPingEnabled: true }, features: { network_path_engine: true }, localStatus: { guardRunning: true } });
  authoritative.prefs.lowerPingEnabled = true;
  authoritative.features.network_path_engine = true;
  await clickToggle();
  assert.deepEqual(nonSound(), ["set_lower_ping_enabled"]);
  assert.deepEqual(only("set_lower_ping_enabled").args, { enabled: false });
  assert.deepEqual(sounds(), ["toggle_off"]);
  assert.equal(state.prefs.lowerPingEnabled, false);
  assert.equal(state.features.network_path_engine, true, "OFF leaves network_path_engine untouched");
  assert.equal(engineBox.checked, true);
  assert.equal(row.dataset.state, "off");
  assert.equal(toggle.getAttribute("aria-checked"), "false");
  assert.equal(toggleText.textContent, "Off");
  assert.equal(statusEl.textContent, OFF_TEXT);
  assert.equal(notice.hidden, true);
});

test("failed ON reconciles from authoritative settings and reports the real state", async () => {
  reset();
  bridgeImpl = async (name, args) => {
    if (name === "set_lower_ping_enabled") throw new Error("disk full");
    return defaultBridge(name, args);
  };
  await clickToggle();
  assert.deepEqual(nonSound(), ["set_lower_ping_enabled", "get_launcher_settings", "get_features"]);
  assert.deepEqual(sounds(), ["notification_error"]);
  assert.equal(state.prefs.lowerPingEnabled, false);
  assert.equal(state.features.network_path_engine, false);
  assert.match(notice.textContent, /^Could not change Lower the Ping!: Error: disk full\. The saved state remains Off\./);
  assert.equal(row.dataset.state, "off");
  assert.equal(toggle.getAttribute("aria-checked"), "false");
});

test("failed ON detects an inconsistent persisted state as Degraded", async () => {
  reset({ prefs: { lowerPingEnabled: true }, features: { network_path_engine: false }, localStatus: { guardRunning: true } });
  bridgeImpl = async (name, args) => {
    if (name === "set_lower_ping_enabled") throw new Error("write denied");
    return defaultBridge(name, args);
  };
  await clickToggle();
  await waitFor(() => calls.some((c) => c.name === "lower_ping_local_status"));
  assert.equal(state.prefs.lowerPingEnabled, true);
  assert.equal(state.features.network_path_engine, false);
  assert.equal(row.dataset.state, "degraded");
  assert.equal(engineBox.checked, false);
  assert.match(notice.textContent, /inconsistent state: LowerPingEnabled is On but network_path_engine is Off/);
  assert.equal(notice.hidden, false);
});

test("unconfirmed or unverifiable results never guess the saved state", async () => {
  reset();
  bridgeImpl = async (name, args) => {
    if (name === "set_lower_ping_enabled") return { lowerPingEnabled: true, networkPathEngine: false };
    return defaultBridge(name, args);
  };
  await clickToggle();
  assert.deepEqual(nonSound(), ["set_lower_ping_enabled", "get_launcher_settings", "get_features"]);
  assert.match(notice.textContent, /^Could not change Lower the Ping!: Error: backend returned an unconfirmed state/);
  assert.equal(state.prefs.lowerPingEnabled, false);

  reset();
  bridgeImpl = async (name) => {
    if (name === "set_lower_ping_enabled") throw new Error("ipc down");
    if (name === "get_launcher_settings") throw new Error("settings unreadable");
    return {};
  };
  await clickToggle();
  assert.match(notice.textContent, /The saved state could not be verified; reload the app or check Advanced/);
  assert.equal(state.prefs.lowerPingEnabled, false);
  assert.equal(row.dataset.state, "off");
});

test("re-entrant clicks are ignored while a toggle is in flight", async () => {
  reset();
  let release;
  const pending = new Promise((resolve) => { release = resolve; });
  bridgeImpl = async (name, args) => {
    if (name === "set_lower_ping_enabled") {
      await pending;
    }
    return defaultBridge(name, args);
  };
  toggle.click();
  toggle.click();
  assert.equal(toggle.disabled, true);
  await waitFor(() => calls.filter((c) => c.name === "set_lower_ping_enabled").length === 1 && calls.length > 0);
  assert.equal(calls.filter((c) => c.name === "set_lower_ping_enabled").length, 1);
  release();
  await waitFor(() => !toggle.disabled);
  assert.equal(state.prefs.lowerPingEnabled, true);
});

test("switch invokes only its own commands and never touches Guard, routes, or drivers", () => {
  const invoked = [...new Set([...lowerPingSrc.matchAll(/invoke\(\s*"([^"]+)"/g)].map((m) => m[1]))].sort();
  assert.deepEqual(invoked, ["get_features", "get_launcher_settings", "lower_ping_local_status", "set_lower_ping_enabled"]);
  for (const forbidden of ["guard_start", "guard_stop", "guard_restore", "guard_protect", "set_guard_profile",
    "lower_ping_remote", "lower_ping_steering", "ShellExecute", "runas", "wintun", "WinDivert", "Npcap",
    "network_path_route", "network_path_simulator", "network_path_store", "network_path_status",
    "CreateIpForward", "powershell", "elevation"]) {
    assert.ok(!new RegExp(forbidden, "i").test(lowerPingSrc), `lower-ping.js must not reference ${forbidden}`);
  }
  for (const name of ["lower_ping_remote", "lower_ping_steering", "lower_ping_relay", "network_path_simulator",
    "network_path_route", "network_path_save_profile", "network_path_test_peer"]) {
    assert.ok(!manifest.includes(`"${name}`), `removed command still in manifest: ${name}`);
    assert.ok(!mainRs.includes(`::${name}`), `removed handler still registered: ${name}`);
  }
  assert.ok(existsSync(new URL("../crates/launcher-ui/src/lower_ping_consent_commands.rs", import.meta.url)));
  assert.ok(!existsSync(new URL("../crates/launcher-ui/ui/modules/lower-ping-relay-panel.js", import.meta.url)));
  assert.ok(!existsSync(new URL("../crates/launcher-ui/ui/modules/lower-ping-remote.js", import.meta.url)));
});

test("UI wiring removes the relay panel and keeps only honest boundaries", () => {
  assert.ok(!app.includes("lower-ping-relay-panel") && !app.includes("initLowerPingRelayPanel"));
  assert.ok(app.includes("initLowerPing(); initAdvanced();"), "main switch and Advanced still initialize");
  assert.ok(!guardPanelSrc.includes("lower-ping-relay-panel") && !guardPanelSrc.includes("refreshLowerPingRelayPanel"));
  assert.ok(!guardPanelSrc.includes("tab-lowerping") && !guardPanelSrc.includes('"lowerping"'));
  assert.ok(guardPanelSrc.includes("refreshNetworkPathPanel") && guardPanelSrc.includes('tab === "netpath"'));
  assert.ok(!advancedSrc.includes("Simulation start") && !advancedSrc.includes("route apply"));
  assert.ok(advancedSrc.includes("read-only diagnostics"));
  assert.ok(!modalsSrc.includes("optProxy") && !modalsSrc.includes("mediaProxyUrl"));
  assert.ok(modalsSrc.includes("gameGuardEnabled: !!state.prefs.gameGuardEnabled"));
  assert.ok(modalsSrc.includes("lowerPingEnabled: !!state.prefs.lowerPingEnabled"));
  assert.ok(!/relay|steering|UDP/i.test(consentSrc), "consent dialog has no relay/steering claim");
  assert.ok(consentSrc.includes("Local Anti-Spike") || consentSrc.includes("local switch"));
});

test("backend stays Local Anti-Spike with Guard-only post-launch helpers", () => {
  assert.ok(consentCommands.includes('"mode": "local_anti_spike"') && consentCommands.includes("LOCAL_STATUS_NOTE"));
  assert.ok(consentCommands.includes("guard_service_running()") && consentCommands.includes("blockedByAntiCheat"));
  assert.ok(consentCommands.includes("pub async fn lower_ping_local_status"));
  assert.ok(consentCommands.includes("pub async fn lower_ping_set_game_consent"));
  assert.ok(consentCommands.includes('"lowerPingEnabled": settings.lower_ping_enabled'));
  assert.ok(lowerPingCommands.includes("pub async fn set_lower_ping_enabled"));
  assert.ok(lowerPingCommands.includes("FeaturesConfig::save_network_path_engine"));
  for (const forbidden of ["stop_simulation", "simulator", "guard_start", "CreateIpForwardEntry", "route_restore"]) {
    assert.ok(!lowerPingCommands.includes(forbidden), `lower_ping_commands must not reference ${forbidden}`);
  }
  assert.ok(!/SendToAgent|GameStarted/.test(lowerPingCommands + consentCommands));
  assert.ok(launchHelpers.includes("game_guard_enabled") && launchHelpers.includes("notify_guard"));
  for (const forbidden of ["lower_ping_enabled", "network_path", "winDivert", "wintun", "CreateIpForward", "simulator"]) {
    assert.ok(!new RegExp(forbidden, "i").test(launchHelpers.replace(/\/\/![\s\S]*?\n\n/, "")), `launch_helpers must not reference ${forbidden}`);
  }
  assert.ok(libraryLaunch.includes("spawn_post_launch_helpers"));
  assert.ok(guardProbe.includes("guard_service_running") && guardProbe.includes("SERVICE_STATE_RUNNING"));
  assert.ok(!/steering_state|lower_ping|wintun/i.test(guardProbe));
});
