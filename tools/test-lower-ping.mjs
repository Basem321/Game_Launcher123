// Lower the Ping! main-view switch contract: one prominent accessible
// switch, honest copy that states it is a safe local simulation and
// diagnostics (not game-traffic routing or guaranteed ping reduction),
// transaction-safe persistence through the single backend command
// `set_lower_ping_enabled`, authoritative-state reconciliation after
// failures (including degraded/inconsistent state), ungated OFF stop in
// the backend, no route/profile/secret/Guard mutation from the switch,
// collapsed Advanced placement of all technical controls, and
// independent post-launch Guard vs Network Path helper wiring.
// Run: node --test tools/test-lower-ping.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const readUi = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${relative}`, import.meta.url), "utf8");
const readSrc = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/src/${relative}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");

const html = readUi("index.html").replace(/\r\n/g, "\n");
const css = readUi("styles.css").replace(/\r\n/g, "\n");
const app = readUi("app.js").replace(/\r\n/g, "\n");
const lowerPingSrc = readUi("modules/lower-ping.js").replace(/\r\n/g, "\n");
const advancedSrc = readUi("modules/advanced.js").replace(/\r\n/g, "\n");
const modalsSrc = readUi("modules/modals.js").replace(/\r\n/g, "\n");
const guardPanelSrc = readUi("modules/guard-panel.js").replace(/\r\n/g, "\n");
const networkPanelSrc = readUi("modules/network-path-panel.js").replace(/\r\n/g, "\n");
const audioAssets = readSrc("audio_assets.rs");
const launcherSettings = readSrc("launcher_settings.rs");
const launcherSettingsTests = readSrc("launcher_settings_tests.rs");
const launchHelpers = readSrc("launch_helpers.rs");
const launchHelpersTests = readSrc("launch_helpers_tests.rs");
const libraryLaunch = readSrc("library_launch.rs");
const simulation = readSrc("network_path_commands/simulation.rs");
const mainRs = readSrc("main.rs");
const manifest = readSrc("command_manifest.rs");
const lowerPingCommands = readSrc("lower_ping_commands.rs");
const lowerPingCommandsTests = readSrc("lower_ping_commands_tests.rs");
const lowerPingCommandsFileTests = readSrc("lower_ping_commands_file_tests.rs");
const capabilities = readFileSync(
  new URL("../crates/launcher-ui/capabilities/default.json", import.meta.url), "utf8",
);
const adapter = readUi("hero_adapter.js");

const OFF_TEXT = "Off — turn on to enable experimental network diagnostics, authenticated relay probing, and optional IPv4 UDP steering when you launch a game";
const ON_TEXT = "On — runs safe local diagnostics and authenticated relay probing when you launch a game; it does not route game traffic or claim lower ping without owner-run measurements";
const DEGRADED_TEXT = "On — but network_path_engine is Off, so diagnostics and probing cannot start. Turn Lower the Ping! off and on again, or enable Network Path controls in Advanced.";
const NOTE_TEXT = "Experimental network feature. Runs diagnostics and optional authenticated relay probing/measurement; traffic steering is a separate opt-in IPv4 UDP helper that fails open to direct routing. No ping improvement is claimed without owner-run results in lower_ping_results.json. No kernel driver or packet interception; Advanced shows detailed boundaries.";
const NEEDS_RELAY_TEXT = "On — needs relay setup: open Advanced → Lower Ping! to import a radial-relay:// link and confirm its fingerprint";
const READY_TEXT = "On — relay peer confirmed and ready; run Test connection or Measure in Advanced → Lower Ping! (no game traffic is steered until steering is explicitly enabled)";

// --- Minimal DOM + RadialBridge harness for executing lower-ping.js ---
const elements = new Map();
const docListeners = new Map();
function makeEl(id, tag = "div") {
  const listeners = {};
  const classSet = new Set();
  const el = {
    id,
    tagName: tag.toUpperCase(),
    style: {},
    dataset: {},
    attrs: {},
    hidden: false,
    disabled: false,
    checked: false,
    value: "",
    textContent: "",
    innerHTML: "",
    listenerMap: listeners,
    classList: {
      set: classSet,
      add(...names) { names.forEach((name) => classSet.add(name)); },
      remove(...names) { names.forEach((name) => classSet.delete(name)); },
      contains(name) { return classSet.has(name); },
      toggle(name, force) {
        if (force === undefined) {
          if (classSet.has(name)) classSet.delete(name);
          else classSet.add(name);
        } else if (force) classSet.add(name);
        else classSet.delete(name);
      },
    },
    setAttribute(key, value) { el.attrs[key] = String(value); },
    getAttribute(key) { return el.attrs[key] ?? null; },
    removeAttribute(key) { delete el.attrs[key]; },
    addEventListener(type, fn) { (listeners[type] ||= []).push(fn); },
    dispatch(type, init = {}) {
      const event = {
        type,
        target: el,
        currentTarget: el,
        defaultPrevented: false,
        propagationStopped: false,
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() { this.propagationStopped = true; },
        ...init,
      };
      for (const fn of listeners[type] || []) fn(event);
      return event;
    },
    click() { return el.dispatch("click"); },
    querySelectorAll() { return []; },
    querySelector() { return null; },
    contains() { return false; },
    focus() {},
  };
  return el;
}
function element(id) {
  if (!elements.has(id)) elements.set(id, makeEl(id));
  return elements.get(id);
}
for (const id of [
  "lowerPingRow", "lowerPingToggle", "lowerPingToggleText", "lowerPingStatus",
  "lowerPingNotice", "advancedNetworkPathEngine", "advancedGuardNotifications",
]) element(id);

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
let ownedRoutes = [];
let authoritative = { prefs: {}, features: {} };
let bridgeImpl = async () => ({});
function defaultBridge(name, args) {
  if (name === "network_path_status") return Promise.resolve({ routes: { owned: ownedRoutes } });
  if (name === "set_lower_ping_enabled") {
    const enabled = args?.enabled === true;
    const prefs = { ...authoritative.prefs, lowerPingEnabled: enabled };
    const features = enabled
      ? { ...authoritative.features, network_path_engine: true }
      : { ...authoritative.features };
    authoritative = { prefs, features };
    return Promise.resolve({
      lowerPingEnabled: enabled,
      networkPathEngine: features.network_path_engine === true,
      settings: structuredClone(prefs),
      features: structuredClone(features),
    });
  }
  if (name === "get_launcher_settings") return Promise.resolve(structuredClone(authoritative.prefs));
  if (name === "get_features") return Promise.resolve(structuredClone(authoritative.features));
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
const toggle = element("lowerPingToggle");
const notice = element("lowerPingNotice");
const statusEl = element("lowerPingStatus");
const toggleText = element("lowerPingToggleText");
const row = element("lowerPingRow");
const engineBox = element("advancedNetworkPathEngine");
const guardBox = element("advancedGuardNotifications");

const BASE_PREFS = {
  soundsEnabled: true,
  soundVolume: 0.42,
  muted: false,
  uiVolume: 0.9,
  wheelVolume: 0.8,
  gameVolume: 0.7,
  notificationVolume: 0.6,
  startupSoundEnabled: false,
  spinEnabled: true,
  accentColors: true,
  slideArtwork: true,
  gameGuardEnabled: false,
  lowerPingEnabled: false,
  mediaProxyUrl: "https://proxy.invalid",
  displayMode: "wheel",
};
const BASE_FEATURES = {
  use_tauri_launcher: true,
  accent_per_game: true,
  playtime_lastplayed: true,
  pin_collections: true,
  hotkey_search: true,
  tray_single_instance: true,
  welcome_first_run: true,
  xinput: true,
  guard_controls: true,
  images_per_slice: false,
  themes_json: true,
  cinematic_mode: false,
  settings_export_import: true,
  network_path_engine: false,
};

function reset({ prefs = {}, features = {}, routes = [] } = {}) {
  state.prefs = { ...BASE_PREFS, ...prefs };
  state.features = { ...BASE_FEATURES, ...features };
  state.uiTheme = { ...state.uiTheme, sounds: true };
  calls = [];
  ownedRoutes = routes;
  authoritative = { prefs: structuredClone(state.prefs), features: structuredClone(state.features) };
  bridgeImpl = defaultBridge;
  for (const el of elements.values()) {
    el.disabled = false;
    el.checked = false;
    el.hidden = false;
    el.textContent = "";
    el.innerHTML = "";
    el.attrs = {};
    el.dataset = {};
  }
  notice.hidden = true;
  if (typeof lowerPing.renderLowerPing === "function") lowerPing.renderLowerPing();
  engineBox.checked = state.features.network_path_engine === true;
  guardBox.checked = state.prefs.gameGuardEnabled === true;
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
  toggle.dispatch("click");
  await waitFor(() => !toggle.disabled && calls.length > 0);
}
const commandNames = () => calls.map((call) => call.name);
const nonSound = () => commandNames().filter((name) => name !== "play_sound");
const sounds = () => calls.filter((call) => call.name === "play_sound").map((call) => call.args.event);
const only = (name) => calls.find((call) => call.name === name);

lowerPing.initLowerPing();

// --- Runtime behavior of the main switch ---

test("startup copy is honest, persisted state drives the switch, and degraded state is visible", () => {
  assert.equal(lowerPing.LOWER_PING_STATUS_OFF, OFF_TEXT);
  assert.equal(lowerPing.LOWER_PING_STATUS_ON, ON_TEXT);
  assert.equal(lowerPing.LOWER_PING_STATUS_DEGRADED, DEGRADED_TEXT);
  reset({ prefs: { lowerPingEnabled: false } });
  assert.equal(row.dataset.state, "off");
  assert.equal(toggle.getAttribute("aria-checked"), "false");
  assert.equal(toggleText.textContent, "Off");
  assert.equal(statusEl.textContent, OFF_TEXT);

  state.prefs = { ...state.prefs, lowerPingEnabled: true };
  state.features = { ...state.features, network_path_engine: true };
  for (const fn of docListeners.get("radial-prefs-loaded") || []) fn();
  assert.equal(row.dataset.state, "needs-relay");
  assert.equal(toggle.getAttribute("aria-checked"), "true");
  assert.equal(toggleText.textContent, "On");
  assert.equal(statusEl.textContent, NEEDS_RELAY_TEXT);

  // Contradictory persisted state (LowerPing On + engine Off) is shown as degraded.
  state.features = { ...state.features, network_path_engine: false };
  for (const fn of docListeners.get("radial-prefs-loaded") || []) fn();
  assert.equal(row.dataset.state, "degraded");
  assert.equal(toggle.getAttribute("aria-checked"), "true");
  assert.equal(statusEl.textContent, DEGRADED_TEXT);

  reset({ prefs: { lowerPingEnabled: true }, features: { network_path_engine: true } });
  assert.equal(toggle.getAttribute("aria-checked"), "true");
  assert.equal(statusEl.textContent, NEEDS_RELAY_TEXT);
});

test("ON runs one backend transaction, updates state only on confirmation, and leaves routes untouched", async () => {
  reset({
    prefs: { lowerPingEnabled: false, gameGuardEnabled: false },
    features: { network_path_engine: false },
    routes: [{ table: 1 }, { table: 2 }],
  });
  const expectedPrefs = { ...BASE_PREFS, lowerPingEnabled: true };
  const expectedFeatures = { ...BASE_FEATURES, network_path_engine: true };
  await clickToggle();

  assert.deepEqual(nonSound(), ["set_lower_ping_enabled", "network_path_status"]);
  assert.deepEqual(only("set_lower_ping_enabled").args, { enabled: true });
  assert.deepEqual(sounds(), ["toggle_on"]);
  assert.deepEqual(state.prefs, expectedPrefs);
  assert.deepEqual(state.features, expectedFeatures);
  assert.equal(toggle.getAttribute("aria-checked"), "true");
  assert.equal(toggleText.textContent, "On");
  assert.equal(statusEl.textContent, NEEDS_RELAY_TEXT);
  assert.equal(row.dataset.state, "needs-relay");
  assert.equal(engineBox.checked, true);
  assert.equal(guardBox.checked, false);
  assert.equal(notice.hidden, false);
  assert.match(notice.textContent, /2 owned host routes remain/);
  assert.match(notice.textContent, /Advanced → Network Path/);
  for (const forbidden of [
    "set_launcher_settings", "set_features", "network_path_simulator_stop",
    "network_path_route_apply", "network_path_route_restore", "network_path_route_preview",
    "network_path_save_profile", "network_path_set_secret", "network_path_validate_profile",
    "guard_start", "guard_stop", "set_guard_profile", "guard_restore_offender", "guard_protect_app",
  ]) {
    assert.ok(!commandNames().includes(forbidden), `main switch must never call ${forbidden}`);
  }
});

test("OFF runs one backend transaction (which stops the simulator ungated) and preserves features/Guard", async () => {
  reset({
    prefs: { lowerPingEnabled: true, gameGuardEnabled: true },
    features: { network_path_engine: false },
    routes: [{ table: 1 }, { table: 2 }, { table: 3 }],
  });
  const beforeFeatures = structuredClone(state.features);
  await clickToggle();

  assert.deepEqual(nonSound(), ["set_lower_ping_enabled", "network_path_status"]);
  assert.deepEqual(only("set_lower_ping_enabled").args, { enabled: false });
  assert.deepEqual(state.features, beforeFeatures, "OFF must not alter features including network_path_engine");
  assert.equal(state.prefs.lowerPingEnabled, false);
  assert.equal(state.prefs.gameGuardEnabled, true);
  assert.ok(!commandNames().includes("set_features"));
  assert.ok(!commandNames().includes("network_path_simulator_stop"), "stop happens inside the transaction");
  assert.deepEqual(sounds(), ["toggle_off"]);
  assert.equal(toggle.getAttribute("aria-checked"), "false");
  assert.equal(toggleText.textContent, "Off");
  assert.equal(statusEl.textContent, OFF_TEXT);
  assert.equal(row.dataset.state, "off");
  assert.equal(notice.hidden, false);
  assert.match(notice.textContent, /3 owned host routes remain/);
  assert.match(notice.textContent, /does not change routes/);
  assert.match(notice.textContent, /Advanced → Network Path/);

  // Engine ON before OFF also stays ON.
  reset({ prefs: { lowerPingEnabled: true }, features: { network_path_engine: true } });
  await clickToggle();
  assert.equal(state.features.network_path_engine, true);
  assert.deepEqual(nonSound(), ["set_lower_ping_enabled", "network_path_status"]);
});

test("failed ON with confirmed rollback restores previous Off state and shows the real error", async () => {
  reset({ prefs: { lowerPingEnabled: false }, features: { network_path_engine: false } });
  bridgeImpl = async (name, args) => {
    if (name === "set_lower_ping_enabled") {
      throw new Error("Could not save network_path_engine: features locked. Rolled back LowerPingEnabled to its previous saved value (Off); saved settings are restored.");
    }
    return defaultBridge(name, args);
  };
  await clickToggle();

  assert.deepEqual(nonSound(), ["set_lower_ping_enabled", "get_launcher_settings", "get_features"]);
  assert.deepEqual(sounds(), ["notification_error"]);
  assert.equal(state.prefs.lowerPingEnabled, false);
  assert.equal(state.features.network_path_engine, false);
  assert.equal(toggle.getAttribute("aria-checked"), "false");
  assert.equal(statusEl.textContent, OFF_TEXT);
  assert.equal(row.dataset.state, "off");
  assert.equal(notice.hidden, false);
  assert.match(notice.textContent, /Could not change Lower the Ping!/);
  assert.match(notice.textContent, /features locked/);
  assert.match(notice.textContent, /Rolled back LowerPingEnabled/);
  assert.match(notice.textContent, /saved state remains Off/);
});

test("failed ON where rollback also fails shows degraded state from authoritative backend", async () => {
  reset({ prefs: { lowerPingEnabled: false }, features: { network_path_engine: false } });
  bridgeImpl = async (name, args) => {
    if (name === "set_lower_ping_enabled") {
      authoritative.prefs = { ...authoritative.prefs, lowerPingEnabled: true };
      throw new Error("Could not save network_path_engine: features locked. Rollback of LowerPingEnabled also failed: disk full. Saved state may be inconsistent; reload required.");
    }
    return defaultBridge(name, args);
  };
  await clickToggle();

  assert.deepEqual(sounds(), ["notification_error"], "no success sound on degraded result");
  assert.equal(state.prefs.lowerPingEnabled, true);
  assert.equal(state.features.network_path_engine, false);
  assert.equal(toggle.getAttribute("aria-checked"), "true");
  assert.equal(row.dataset.state, "degraded");
  assert.equal(statusEl.textContent, DEGRADED_TEXT);
  assert.equal(notice.hidden, false);
  assert.match(notice.textContent, /inconsistent state/);
  assert.match(notice.textContent, /LowerPingEnabled is On but network_path_engine is Off/);
  assert.match(notice.textContent, /Rollback of LowerPingEnabled also failed/);
});

test("failed OFF keeps authoritative On state and reports the error", async () => {
  reset({ prefs: { lowerPingEnabled: true, gameGuardEnabled: true }, features: { network_path_engine: true } });
  bridgeImpl = async (name, args) => {
    if (name === "set_lower_ping_enabled") throw new Error("Could not save LowerPingEnabled: write denied. No feature changes were written.");
    return defaultBridge(name, args);
  };
  await clickToggle();

  assert.deepEqual(nonSound(), ["set_lower_ping_enabled", "get_launcher_settings", "get_features"]);
  assert.deepEqual(sounds(), ["notification_error"]);
  assert.equal(state.prefs.lowerPingEnabled, true);
  assert.equal(state.prefs.gameGuardEnabled, true);
  assert.equal(state.features.network_path_engine, true);
  assert.equal(toggle.getAttribute("aria-checked"), "true");
  assert.equal(statusEl.textContent, NEEDS_RELAY_TEXT);
  assert.match(notice.textContent, /write denied/);
  assert.match(notice.textContent, /saved state remains On/);
});

test("failed operation whose authoritative state cannot be read never claims success", async () => {
  reset({ prefs: { lowerPingEnabled: false }, features: { network_path_engine: false } });
  bridgeImpl = async (name, args) => {
    if (name === "set_lower_ping_enabled") throw new Error("Could not save LowerPingEnabled: disk failure");
    if (name === "get_launcher_settings") throw new Error("settings unreadable");
    return defaultBridge(name, args);
  };
  await clickToggle();

  assert.deepEqual(sounds(), ["notification_error"]);
  assert.equal(state.prefs.lowerPingEnabled, false);
  assert.equal(toggle.getAttribute("aria-checked"), "false");
  assert.equal(row.dataset.state, "off");
  assert.match(notice.textContent, /saved state could not be verified/);
  assert.ok(!sounds().includes("toggle_on"));
});

test("unconfirmed backend response triggers authoritative reconciliation instead of showing On", async () => {
  reset({ prefs: { lowerPingEnabled: false }, features: { network_path_engine: false } });
  bridgeImpl = async (name, args) => {
    if (name === "set_lower_ping_enabled") {
      return { lowerPingEnabled: true, networkPathEngine: false };
    }
    return defaultBridge(name, args);
  };
  await clickToggle();

  assert.deepEqual(sounds(), ["notification_error"]);
  assert.equal(state.prefs.lowerPingEnabled, false);
  assert.equal(state.features.network_path_engine, false);
  assert.equal(toggle.getAttribute("aria-checked"), "false");
  assert.equal(row.dataset.state, "off");
  assert.match(notice.textContent, /unconfirmed state/);
});

test("relay readiness states are driven by backend status and never invent a ping claim", async () => {
  reset({ prefs: { lowerPingEnabled: true }, features: { network_path_engine: true, lower_ping_remote: true } });
  const peer = { host: "relay.example.com", port: 41820, confirmed: true, fingerprint: "abc" };
  bridgeImpl = async (name, args) => {
    if (name === "lower_ping_remote_status") {
      return { remoteFeatureEnabled: true, peer: { ...peer, confirmed: false } };
    }
    return defaultBridge(name, args);
  };
  await lowerPing.refreshLowerPingRemoteStatus();
  assert.equal(row.dataset.state, "needs-relay");
  assert.equal(statusEl.textContent, lowerPing.LOWER_PING_STATUS_NEEDS_RELAY);

  bridgeImpl = async (name, args) => {
    if (name === "lower_ping_remote_status") return { remoteFeatureEnabled: true, peer, runtime: { active: false } };
    return defaultBridge(name, args);
  };
  await lowerPing.refreshLowerPingRemoteStatus();
  assert.equal(row.dataset.state, "ready");
  assert.equal(statusEl.textContent, lowerPing.LOWER_PING_STATUS_READY);

  bridgeImpl = async (name, args) => {
    if (name === "lower_ping_remote_status") {
      return { remoteFeatureEnabled: true, peer, runtime: { active: true, last_probe_rtt_ms: 12.34 } };
    }
    return defaultBridge(name, args);
  };
  await lowerPing.refreshLowerPingRemoteStatus();
  assert.equal(row.dataset.state, "active");
  assert.match(statusEl.textContent, /12\.3 ms/);
  assert.match(statusEl.textContent, /fails open to direct routing/i);
  assert.ok(!/reduced ping|guaranteed lower ping/i.test(statusEl.textContent));

  const relayPanel = readUi("modules/lower-ping-relay-panel.js");
  for (const needle of ["lower_ping_remote_import_link", "lower_ping_remote_confirm_peer", "lower_ping_remote_test_connection", "lower_ping_remote_measure", "lower_ping_remote_identity", "No ping improvement is claimed"]) {
    assert.ok(relayPanel.includes(needle), `relay panel must include ${needle}`);
  }
  const consent = readUi("modules/lower-ping-game-consent.js");
  assert.ok(consent.includes("lower_ping_anti_cheat_status") && consent.includes("lower_ping_set_game_consent"));
  assert.ok(consent.includes("lpAckWarning") && consent.includes("acknowledgedProviders"));
});

test("steering shows Needs Guard instead of Active when the RadialGuard service is not running", async () => {
  reset({
    prefs: { lowerPingEnabled: true },
    features: { network_path_engine: true, lower_ping_remote: true, lower_ping_steering: true },
  });
  const peer = { host: "relay.example.com", port: 41820, confirmed: true, fingerprint: "abc" };
  bridgeImpl = async (name, args) => {
    if (name === "lower_ping_remote_status") {
      return {
        remoteFeatureEnabled: true,
        peer,
        guardRunning: false,
        steering: {
          available: true,
          featureEnabled: true,
          guardRunning: false,
          needsGuard: true,
          reason: "Needs Guard: the RadialGuard service is not running, so steering has no game UDP endpoints to route. Direct routing stays in use.",
        },
        runtime: { active: true, last_probe_rtt_ms: 9.5 },
      };
    }
    return defaultBridge(name, args);
  };
  await lowerPing.refreshLowerPingRemoteStatus();
  assert.equal(row.dataset.state, "needs-guard");
  assert.equal(statusEl.textContent, lowerPing.LOWER_PING_STATUS_NEEDS_GUARD);
  assert.match(statusEl.textContent, /needs Guard/i);
  assert.ok(!/active/i.test(statusEl.textContent), "must never claim Active while Guard is not running");

  bridgeImpl = async (name, args) => {
    if (name === "lower_ping_remote_status") {
      return {
        remoteFeatureEnabled: true,
        peer,
        guardRunning: true,
        steering: { available: true, featureEnabled: true, guardRunning: true, needsGuard: false, reason: "ok" },
        runtime: { active: true, last_probe_rtt_ms: 9.5 },
      };
    }
    return defaultBridge(name, args);
  };
  await lowerPing.refreshLowerPingRemoteStatus();
  assert.equal(row.dataset.state, "active");
  assert.match(statusEl.textContent, /9\.5 ms/);

  const relayPanel = readUi("modules/lower-ping-relay-panel.js");
  for (const needle of ["Needs Guard", "guardRunning", "data-guard"]) {
    assert.ok(relayPanel.includes(needle), `relay panel must include ${needle}`);
  }
  assert.ok(lowerPingSrc.includes("LOWER_PING_STATUS_NEEDS_GUARD"));
  assert.ok(css.includes('.lower-ping-row[data-state="needs-guard"]'));
  const remoteCommands = readSrc("lower_ping_remote_commands.rs");
  assert.ok(remoteCommands.includes('"guardRunning": guard_running') && remoteCommands.includes("steering_reason("));
  const steeringSrc = readSrc("lower_ping_steering.rs");
  assert.ok(steeringSrc.includes("guard_service_running") && steeringSrc.includes("spawn_exit_watcher"));
  const guardProbe = readSrc("guard_probe.rs");
  assert.ok(guardProbe.includes("RadialGuard") && guardProbe.includes("steering_state"));
});

// --- Static UI / accessibility / placement contracts ---

test("exactly one prominent accessible Lower the Ping! switch lives in the main Launcher view", () => {
  assert.equal((html.match(/id="lowerPingToggle"/g) || []).length, 1);
  assert.equal((html.match(/role="switch"/g) || []).length, 1);
  assert.equal((html.match(/id="lowerPingRow"/g) || []).length, 1);
  assert.equal((html.match(/id="lowerPingStatus"/g) || []).length, 1);
  assert.equal((html.match(/id="lowerPingNote"/g) || []).length, 1);
  const switchTag = html.slice(html.indexOf('id="lowerPingToggle"') - 120, html.indexOf('id="lowerPingToggle"') + 420);
  assert.match(switchTag, /type="button"/);
  assert.match(switchTag, /role="switch"/);
  assert.match(switchTag, /aria-checked="false"/);
  assert.match(switchTag, /aria-labelledby="lowerPingLabel"/);
  assert.match(switchTag, /aria-describedby="lowerPingStatus lowerPingNote"/);
  assert.ok(html.includes('id="lowerPingLabel">Lower the Ping!</div>'));
  assert.ok(html.includes(`id="lowerPingStatus" aria-live="polite">${OFF_TEXT}</p>`));
  assert.ok(html.includes('id="lowerPingToggleText">Off</span>'));
  assert.ok(html.includes(NOTE_TEXT), "visible note must state simulation/diagnostics and no game traffic/guarantee");
  assert.ok(html.includes("No kernel driver or packet interception; Advanced shows detailed boundaries."));
  assert.ok(!html.includes("runs automatically when you launch a game</p>"), "status must not imply acceleration");

  const mainAt = html.indexOf('<main class="shell"');
  const launcherAt = html.indexOf('id="tab-launcher"');
  const switchAt = html.indexOf('id="lowerPingToggle"');
  const overlayAt = html.indexOf('id="advancedOverlay"');
  assert.ok(mainAt > 0 && launcherAt > mainAt && switchAt > launcherAt && switchAt < overlayAt,
    "switch is inside the main Launcher view before the hidden Advanced overlay");
  const mainSlice = html.slice(mainAt, html.indexOf("</main>", mainAt));
  assert.ok(mainSlice.includes('id="wheelSvg"'), "wheel remains in main view");
  assert.ok(mainSlice.includes('id="cardsView"'), "cards view remains in main view");
  assert.ok(mainSlice.includes('id="playBtn"'), "Play remains in main view");
  assert.ok(mainSlice.includes('id="fixBtn"') && !mainSlice.includes('id="tab-panel"')
    && !mainSlice.includes('id="tab-netpath"') && !mainSlice.includes('id="guardPill"'),
    "Guard/Network technical panels are not in the main view");
  assert.ok(mainSlice.includes(NOTE_TEXT));

  const lowerSrc = readUi("modules/lower-ping.js");
  assert.ok(lowerSrc.includes(OFF_TEXT) && lowerSrc.includes(ON_TEXT) && lowerSrc.includes(DEGRADED_TEXT));
  assert.ok(lowerSrc.includes("event.key === \"Enter\" || event.key === \" \""));
  assert.ok(lowerSrc.includes("event.stopPropagation()"));
  assert.ok(lowerSrc.includes('toggle?.addEventListener("click"'));
  assert.ok(lowerSrc.includes('setAttribute("aria-checked", String(on))'));
  assert.ok(app.includes('if (event.target.matches?.("button") && (event.key === "Enter" || event.key === " ")) return;'));
  assert.ok(app.includes("initLowerPing()"));
  assert.ok(app.includes("radial-prefs-loaded"));
  assert.ok(guardPanelSrc.includes(".lower-ping-toggle"), "hover sound covers the main switch");
  assert.ok(audioAssets.includes('"toggle_on"') && audioAssets.includes('"toggle_off"'));
  assert.ok(lowerSrc.includes('sfx(enabled ? "toggle_on" : "toggle_off")'));
  assert.ok(lowerSrc.includes('sfx("notification_error")'));
  assert.ok(css.includes(".lower-ping-toggle:focus-visible"), "visible keyboard focus");
  assert.ok(css.includes('.lower-ping-toggle[aria-checked="true"]'), "on-state accent styling");
  assert.ok(css.includes('.lower-ping-row[data-state="degraded"]'), "degraded styling");
  assert.ok(css.includes("var(--accent"), "uses existing accent styling");
});

test("technical Guard/Network controls are hidden in a collapsed-by-default Advanced sheet", () => {
  const overlayAt = html.indexOf('id="advancedOverlay"');
  assert.ok(overlayAt > 0);
  const overlayTag = html.slice(overlayAt, html.indexOf(">", overlayAt) + 1);
  assert.match(overlayTag, /style="display:\s*none;?"/);
  assert.match(overlayTag, /role="dialog"/);
  assert.match(overlayTag, /aria-modal="true"/);
  assert.match(overlayTag, /aria-hidden="true"/);
  assert.ok(html.includes('id="advancedBtn"') && html.includes("<span>Advanced</span>"));
  assert.ok(html.includes('aria-controls="advancedOverlay"'));
  assert.ok(html.indexOf('id="advancedBtn"') < overlayAt);

  const topbar = html.slice(html.indexOf('<header class="topbar"'), html.indexOf("</header>") + 9);
  for (const id of ["tabbtn-guard", "tabbtn-netpath", "guardPill", "tab-panel", "tab-netpath", "netpathPanel"]) {
    assert.ok(!topbar.includes(`id="${id}"`), `${id} must not be in the default topbar`);
  }
  for (const id of [
    "guardPill", "tabbtn-guard", "tabbtn-netpath", "tab-panel", "tab-netpath",
    "dryRunProfile", "guardStartBtn", "guardStopBtn", "advancedNetworkPathEngine",
    "advancedGuardNotifications", "advancedCloseBtn",
  ]) {
    assert.ok(html.includes(`id="${id}"`), `Advanced must retain #${id}`);
    assert.ok(html.indexOf(`id="${id}"`) > overlayAt, `#${id} must live inside the Advanced overlay`);
  }
  const overlaySlice = html.slice(overlayAt);
  assert.ok(overlaySlice.includes("network_path_engine"));
  assert.ok(overlaySlice.includes("Game Guard notifications"));
  assert.ok(overlaySlice.includes("Stop simulation") || networkPanelSrc.includes("Stop simulation"));
  assert.ok(overlaySlice.includes("Restore all owned routes") || networkPanelSrc.includes("Restore all owned routes"));
  for (const phrase of [
    "no kernel driver", "WinDivert", "Wintun", "Npcap", "WFP",
    "FEC is disabled",
    "no DNS, firewall, default-route, adapter reset, or system-proxy change",
    "token-gated", "requires elevation",
  ]) {
    assert.ok(html.includes(phrase) || networkPanelSrc.includes(phrase), `boundaries must state: ${phrase}`);
  }

  // Settings stays free of technical toggles and saves all fields/flags.
  assert.ok(!modalsSrc.includes('id="optGuard"'));
  assert.ok(!modalsSrc.includes('featureCheck("network_path_engine"'));
  assert.ok(modalsSrc.includes("gameGuardEnabled: !!state.prefs.gameGuardEnabled"));
  assert.ok(modalsSrc.includes("lowerPingEnabled: !!state.prefs.lowerPingEnabled"));
  assert.ok(modalsSrc.includes("const nextFeatures = { ...state.features };"));
  assert.ok(modalsSrc.includes('invoke("set_launcher_settings"') && modalsSrc.includes('invoke("set_features"'));

  // Advanced sheet behavior: collapsed open/close, focus trap, Escape, overlays.
  assert.ok(advancedSrc.includes("export function openAdvanced") && advancedSrc.includes("export function closeAdvanced"));
  assert.ok(advancedSrc.includes('document.getElementById("advancedBtn")?.addEventListener("click"'));
  assert.ok(advancedSrc.includes('document.getElementById("advancedCloseBtn")?.addEventListener("click"'));
  assert.ok(advancedSrc.includes('overlay()?.addEventListener("click"'));
  assert.ok(advancedSrc.includes('if (event.target === overlay()) closeAdvanced()'));
  assert.ok(advancedSrc.includes('el.style.display = "grid"') && advancedSrc.includes('el.style.display = "none"'));
  assert.ok(advancedSrc.includes('el.setAttribute("aria-hidden", "false")'));
  assert.ok(advancedSrc.includes('el.setAttribute("aria-hidden", "true")'));
  assert.ok(advancedSrc.includes('if (event.key === "Escape")') && advancedSrc.includes('if (event.key === "Tab") trapFocus(event)'));
  assert.ok(advancedSrc.includes("openTab(tab)") && advancedSrc.includes('openTab("launcher")'));
  assert.ok(advancedSrc.includes("if (state.spinInProgress) return;"));
  assert.ok(advancedSrc.includes('invoke("set_features", { features: nextFeatures, changed: ["network_path_engine"] })'));
  assert.ok(advancedSrc.includes("{ ...state.features, network_path_engine: wanted }"));
  assert.ok(advancedSrc.includes("{ ...state.prefs, gameGuardEnabled: wanted }"));
  assert.ok(advancedSrc.includes('document.dispatchEvent(new CustomEvent("radial-prefs-loaded"))'));
  assert.ok(app.includes("initAdvanced()"));
  assert.equal((app.match(/advancedOverlay/g) || []).length >= 2, true, "app shortcuts ignore keys while Advanced is open");

  // Main switch safety: only transaction/authoritative commands, never routes/profiles/secrets/Guard/elevation.
  const invoked = [...new Set(
    [...lowerPingSrc.matchAll(/invoke\(\s*"([^"]+)"/g)].map((match) => match[1]),
  )].sort();
  assert.deepEqual(invoked, [
    "get_features", "get_launcher_settings", "lower_ping_remote_status", "network_path_status",
    "set_lower_ping_enabled",
  ]);
  for (const forbidden of [
    "set_launcher_settings", "set_features", "network_path_simulator_stop",
    "network_path_route_apply", "network_path_route_restore", "network_path_route_preview",
    "network_path_save_profile", "network_path_set_secret", "network_path_validate_profile",
    "network_path_test_peer", "network_path_list_adapters", "guard_start", "guard_stop",
    "guard_dry_run", "guard_metrics", "guard_restore_offender", "guard_protect_app",
    "set_guard_profile", "get_guard_profile", "runas", "ShellExecute",
  ]) {
    assert.ok(!lowerPingSrc.includes(forbidden), `main switch source must not reference ${forbidden}`);
  }
  assert.ok(lowerPingSrc.includes('invoke("set_lower_ping_enabled", { enabled })'));
  assert.ok(!networkPanelSrc.includes("winDivert") && !networkPanelSrc.includes("WinDivert"));
});

// --- Backend persistence / post-launch / gating contracts ---

test("LauncherSettings persists LowerPingEnabled without changing GameGuardEnabled or other keys", () => {
  assert.ok(launcherSettings.includes("lower_ping_enabled: bool"));
  assert.ok(launcherSettings.includes("lower_ping_enabled: false"));
  assert.ok(launcherSettings.includes("game_guard_enabled: false"));
  assert.ok(launcherSettings.includes('read_bool(obj, "LowerPingEnabled", &mut settings.lower_ping_enabled)'));
  assert.ok(launcherSettings.includes('"LowerPingEnabled"'));
  assert.ok(launcherSettings.includes('"GameGuardEnabled"'));
  assert.ok(launcherSettings.includes('read_bool(obj, "GameGuardEnabled", &mut settings.game_guard_enabled)'));
  const fieldLine = launcherSettings.slice(launcherSettings.indexOf("lower_ping_enabled: bool") - 80,
    launcherSettings.indexOf("lower_ping_enabled: bool") + 40);
  assert.ok(!fieldLine.includes("serde(default"), "lower_ping_enabled has no per-field serde default");
  assert.ok(launcherSettings.includes('#[serde(rename_all = "camelCase")]'));
  assert.ok(launcherSettingsTests.includes("LowerPingEnabled"));
  assert.ok(launcherSettingsTests.includes("UnknownFutureKey"));
  assert.ok(launcherSettingsTests.includes("GameGuardEnabled"));
  assert.ok(launcherSettingsTests.includes("corrupt_settings_file_is_refused_and_not_overwritten"));
});

test("transaction-safe Lower the Ping! backend command is wired and synchronized across ACL layers", () => {
  assert.ok(mainRs.includes("mod lower_ping_commands;"));
  assert.ok(mainRs.includes("lower_ping_commands::set_lower_ping_enabled"));
  assert.ok(manifest.includes('"set_lower_ping_enabled"'));
  assert.ok(capabilities.includes('"allow-set-lower-ping-enabled"'));
  assert.ok(adapter.includes('"set_lower_ping_enabled"'));

  assert.ok(lowerPingCommands.includes("pub async fn set_lower_ping_enabled"));
  assert.ok(lowerPingCommands.includes("store.save_settings"));
  assert.ok(lowerPingCommands.includes("store.save_features"));
  assert.ok(lowerPingCommands.includes("rollback_settings"));
  assert.ok(lowerPingCommands.includes("Rollback of LowerPingEnabled also failed"));
  assert.ok(lowerPingCommands.includes("could not be verified"));
  assert.ok(lowerPingCommands.includes("stop_reference_simulation_sync"));
  assert.ok(lowerPingCommands.includes("lock_settings_transaction"));
  for (const forbidden of [
    "network_path_route_apply", "network_path_route_restore", "network_path_save_profile",
    "network_path_set_secret", "guard_start", "guard_stop", "set_guard_profile",
    "CreateIpForwardEntry", "DeleteIpForwardEntry",
  ]) {
    assert.ok(!lowerPingCommands.includes(forbidden), `transaction command must not reference ${forbidden}`);
  }
  assert.ok(lowerPingCommandsTests.includes("both_updates_succeed_and_return_authoritative_preserved_state"));
  assert.ok(lowerPingCommandsTests.includes("first_update_failure_writes_no_features_and_keeps_previous_state"));
  assert.ok(lowerPingCommandsTests.includes("second_update_failure_rolls_back_first_write_and_reports_it"));
  assert.ok(lowerPingCommandsTests.includes("second_update_failure_reports_both_errors_when_rollback_also_fails"));
  assert.ok(lowerPingCommandsTests.includes("repeated_on_off_requests_never_create_contradictory_state"));
  assert.ok(lowerPingCommandsFileTests.includes("file_store_restart_after_on_preserves_unknown_keys_and_guard_flag"));
  assert.ok(lowerPingCommandsFileTests.includes("file_store_restart_after_off_persists_false_and_leaves_features_untouched"));
  assert.ok(lowerPingCommandsFileTests.includes("legacy_missing_keys_load_false_and_defaults_stay_safe"));
  assert.ok(lowerPingCommandsFileTests.includes("corrupt_settings_is_refused_without_overwriting_and_features_stay_unchanged"));
  assert.ok(lowerPingCommandsFileTests.includes("corrupt_features_is_preserved_and_on_rolls_back_settings"));
  const settingsTx = readSrc("settings_tx.rs");
  assert.ok(settingsTx.includes("lock_settings_transaction"));
  assert.ok(settingsTx.includes("SETTINGS_TRANSACTION_LOCK"));
  assert.ok(settingsTx.includes("CreateMutexW"), "cross-process Windows named mutex");
  assert.ok(settingsTx.includes("WaitForSingleObject") && settingsTx.includes("WAIT_ABANDONED"));
  assert.ok(settingsTx.includes("settings_transaction_mutex_name"));
  assert.ok(lowerPingCommands.includes("set_lower_ping_enabled_sync"));
  const settingsCommands = readSrc("settings_commands.rs");
  assert.ok(settingsCommands.includes("set_features_sync") && settingsCommands.includes("set_launcher_settings_sync"));
  assert.ok(settingsCommands.includes("set_features") && settingsCommands.includes("changed: Option<Vec<String>>"));
  assert.ok(settingsCommands.includes("set_launcher_settings") && settingsCommands.includes("save_fields"));
});

test("post-launch hook runs only after success and keeps Guard and Network Path independent", () => {
  const spawnAt = libraryLaunch.indexOf("spawn_post_launch_helpers(resolved_exe)");
  const successCheckAt = libraryLaunch.indexOf("if shell_result <= 32");
  const shellAt = libraryLaunch.indexOf("ShellExecuteW(");
  assert.ok(shellAt > 0 && successCheckAt > shellAt, "ShellExecuteW result is checked before helpers");
  assert.ok(spawnAt > successCheckAt, "helpers only spawn after a successful launch");
  assert.ok(spawnAt < libraryLaunch.indexOf("Ok(())"), "helpers spawn before returning launch success");
  assert.ok(libraryLaunch.includes("_launch_target: String") && libraryLaunch.includes("BUG-087"));
  assert.ok(mainRs.includes("mod launch_helpers;"));

  assert.ok(launchHelpers.includes("use crate::launcher_settings::LauncherSettings;"));
  assert.ok(launchHelpers.includes("use crate::features::FeaturesConfig;"));
  assert.ok(launchHelpers.includes("settings.lower_ping_enabled"));
  assert.ok(launchHelpers.includes("settings.game_guard_enabled"));
  assert.ok(launchHelpers.includes("notify_guard: game_guard_enabled"),
    "Guard GameStarted is controlled only by Game Guard enablement");
  assert.ok(!launchHelpers.includes("lower_ping_enabled || game_guard_enabled"),
    "Lower the Ping! must never activate Guard");
  assert.ok(launchHelpers.includes("start_loopback_simulation: lower_ping_enabled"));
  assert.ok(launchHelpers.includes("AUTO_SIMULATION_SEED: u64 = 1"));
  assert.ok(launchHelpers.includes("AUTO_SIMULATION_POLICY: SchedulingPolicy = SchedulingPolicy::SingleBest"));
  assert.ok(launchHelpers.includes("Request::GameStarted"));
  assert.ok(launchHelpers.includes("load_guard_profile_sync()"));
  assert.ok(launchHelpers.includes("guard_exe_basename"));
  assert.ok(launchHelpers.includes("ensure_network_path_engine(features.network_path_engine)"));
  assert.ok(launchHelpers.includes("start_reference_simulation_sync"));
  assert.ok(launchHelpers.includes("std::thread::spawn"));
  assert.ok(launchHelpers.includes('eprintln!("{failure}")'));
  for (const forbidden of [
    "network_path_route_apply", "network_path_route_restore", "network_path_route_preview",
    "network_path_save_profile", "network_path_set_secret", "set_guard_profile",
    "CreateIpForwardEntry", "DeleteIpForwardEntry", "WinDivert", "Wintun", "Npcap",
  ]) {
    assert.ok(!launchHelpers.includes(forbidden), `launch helper must not reference ${forbidden}`);
  }
  for (const name of [
    "truth_table_guard_game_started_depends_only_on_game_guard_enabled",
    "lower_ping_on_with_guard_off_never_sends_game_started",
    "guard_on_with_lower_ping_off_notifies_once_without_simulation",
    "both_on_notify_guard_once_and_start_simulation_once",
    "feature_gate_skips_simulation_without_affecting_guard",
    "guard_error_does_not_prevent_independent_simulation",
    "simulation_error_does_not_prevent_independent_guard_notification",
    "missing_exe_hint_skips_guard_only_and_never_blocks_simulation",
  ]) {
    assert.ok(launchHelpersTests.includes(name), `missing truth-table/independence test ${name}`);
  }

  const simStart = simulation.slice(simulation.indexOf("pub async fn network_path_simulator_start"));
  assert.ok(simStart.slice(0, simStart.indexOf("\n}\n") + 3).includes("ensure_network_path_engine"));
  const simStop = simulation.slice(simulation.indexOf("pub async fn network_path_simulator_stop"));
  assert.ok(!simStop.slice(0, simStop.indexOf("\n}\n") + 3).includes("ensure_network_path_engine"));
  const sharedStart = simulation.slice(simulation.indexOf("pub(crate) fn start_reference_simulation_sync"),
    simulation.indexOf("#[tauri::command]\npub async fn network_path_simulator_stop"));
  assert.ok(sharedStart.includes("ensure_network_path_engine"), "shared auto-start entry stays gated");
});
