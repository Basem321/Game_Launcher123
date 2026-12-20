// Prominent "Lower the Ping!" master switch for the main Launcher view.
// Current capability is an experimental safe local network simulation and
// diagnostics only: it does not route game traffic or guarantee lower ping.
// ON and OFF both go through one backend transaction
// (`set_lower_ping_enabled`), which persists settings.json, opts into
// network_path_engine on ON (preserving every other flag), stops the
// loopback simulator on OFF through the ungated stop helper, and rolls
// back a partial ON before reporting failure. Displayed state changes
// only after backend confirmation; after any failure the authoritative
// backend state is re-read so degraded/inconsistent state is shown
// honestly. This switch never applies or restores routes, writes
// profiles/secrets, changes Guard state, or requests elevation;
// everything technical lives behind Advanced.
import { invoke, sfx, state } from "./state.js";

export const LOWER_PING_STATUS_OFF =
  "Off — turn on to enable experimental network diagnostics, authenticated relay probing, and optional IPv4 UDP steering when you launch a game";
export const LOWER_PING_STATUS_ON =
  "On — runs safe local diagnostics and authenticated relay probing when you launch a game; it does not route game traffic or claim lower ping without owner-run measurements";
export const LOWER_PING_STATUS_DEGRADED =
  "On — but network_path_engine is Off, so diagnostics and probing cannot start. Turn Lower the Ping! off and on again, or enable Network Path controls in Advanced.";
export const LOWER_PING_STATUS_NEEDS_RELAY =
  "On — needs relay setup: open Advanced → Lower Ping! to import a radial-relay:// link and confirm its fingerprint";
export const LOWER_PING_STATUS_READY =
  "On — relay peer confirmed and ready; run Test connection or Measure in Advanced → Lower Ping! (no game traffic is steered until steering is explicitly enabled)";
export const LOWER_PING_STATUS_NEEDS_GUARD =
  "On — needs Guard: the RadialGuard service is not running, so steering has no game UDP endpoints to route. Direct routing stays in use";
export const LOWER_PING_STATUS_ACTIVE =
  "On — authenticated relay session active; game traffic is only steered while the separate IPv4 UDP helper is active, and it always fails open to direct routing";
export const LOWER_PING_STATUS_BLOCKED =
  "Blocked by anti-cheat policy for this game — enable Lower the Ping! for it only from the warning dialog in the game menu";

let busy = false;
let lastRemoteStatus = null;

function showNotice(message) {
  const el = document.getElementById("lowerPingNotice");
  if (!el) return;
  el.textContent = message || "";
  el.hidden = !message;
}

function syncAdvancedToggles() {
  const engine = document.getElementById("advancedNetworkPathEngine");
  if (engine) engine.checked = state.features?.network_path_engine === true;
  const guard = document.getElementById("advancedGuardNotifications");
  if (guard) guard.checked = state.prefs?.gameGuardEnabled === true;
}

function relayState(on, degraded) {
  if (!on) return { state: "off", text: LOWER_PING_STATUS_OFF };
  if (degraded) return { state: "degraded", text: LOWER_PING_STATUS_DEGRADED };
  if (!state.features?.lower_ping_remote) return { state: "needs-relay", text: LOWER_PING_STATUS_NEEDS_RELAY };
  const remote = lastRemoteStatus;
  if (!remote || remote.remoteFeatureEnabled !== true) {
    return { state: "needs-relay", text: LOWER_PING_STATUS_NEEDS_RELAY };
  }
  if (!remote.peer || !remote.peer.confirmed) {
    return { state: "needs-relay", text: LOWER_PING_STATUS_NEEDS_RELAY };
  }
  const steeringOn =
    remote.steering?.featureEnabled === true ||
    (remote.steering === undefined && state.features?.lower_ping_steering === true);
  if (steeringOn && remote.guardRunning !== true) {
    return { state: "needs-guard", text: LOWER_PING_STATUS_NEEDS_GUARD };
  }
  if (remote.runtime?.active) {
    const rtt = remote.runtime.last_probe_rtt_ms;
    const suffix = rtt != null ? ` (last probe ${Number(rtt).toFixed(1)} ms)` : "";
    return { state: "active", text: `${LOWER_PING_STATUS_ACTIVE}${suffix}` };
  }
  if (remote.runtime?.last_error) {
    return { state: "degraded", text: `Degraded: ${remote.runtime.last_error}. Direct routing stays in use.` };
  }
  return { state: "ready", text: LOWER_PING_STATUS_READY };
}

export function renderLowerPing() {
  const on = state.prefs?.lowerPingEnabled === true;
  const degraded = on && state.features?.network_path_engine !== true;
  const resolved = relayState(on, degraded);
  const row = document.getElementById("lowerPingRow");
  const toggle = document.getElementById("lowerPingToggle");
  const toggleText = document.getElementById("lowerPingToggleText");
  const status = document.getElementById("lowerPingStatus");
  if (row) row.dataset.state = resolved.state;
  if (toggle) toggle.setAttribute("aria-checked", String(on));
  if (toggleText) toggleText.textContent = on ? "On" : "Off";
  if (status) status.textContent = resolved.text;
}

export async function refreshLowerPingRemoteStatus() {
  const on = state.prefs?.lowerPingEnabled === true;
  const degraded = on && state.features?.network_path_engine !== true;
  if (!on || degraded || !state.features?.lower_ping_remote) {
    lastRemoteStatus = null;
    renderLowerPing();
    return;
  }
  try {
    lastRemoteStatus = await invoke("lower_ping_remote_status", {});
  } catch {
    lastRemoteStatus = null;
  }
  renderLowerPing();
}

async function ownedRouteCount() {
  try {
    const status = await invoke("network_path_status", {});
    const owned = status?.routes?.owned;
    return Array.isArray(owned) ? owned.length : 0;
  } catch {
    return null;
  }
}

function routeRemainder(count) {
  return count === 1 ? "1 owned host route remains" : `${count} owned host routes remain`;
}

async function fetchAuthoritative() {
  try {
    const [prefs, features] = await Promise.all([
      invoke("get_launcher_settings", {}),
      invoke("get_features", {}),
    ]);
    if (!prefs || typeof prefs !== "object" || !features || typeof features !== "object") {
      return { ok: false };
    }
    return { ok: true, prefs, features };
  } catch {
    return { ok: false };
  }
}

async function reconcileFailure(error, previousOn) {
  const text = String(error);
  const auth = await fetchAuthoritative();
  if (!auth.ok) {
    syncAdvancedToggles();
    renderLowerPing();
    showNotice(
      `Could not change Lower the Ping!: ${text}. The saved state could not be verified; reload the app or check Advanced before assuming the switch state.`,
    );
    return;
  }
  state.prefs = auth.prefs;
  state.features = auth.features;
  syncAdvancedToggles();
  renderLowerPing();
  const on = auth.prefs.lowerPingEnabled === true;
  const degraded = on && auth.features.network_path_engine !== true;
  if (degraded) {
    showNotice(
      `Lower the Ping! is in an inconsistent state: LowerPingEnabled is On but network_path_engine is Off. ${text} Turn Lower the Ping! off and on again, or enable Network Path controls in Advanced.`,
    );
  } else if (on === previousOn) {
    showNotice(`Could not change Lower the Ping!: ${text}. The saved state remains ${on ? "On" : "Off"}.`);
  } else {
    showNotice(`Could not change Lower the Ping!: ${text}. The saved state is now ${on ? "On" : "Off"}.`);
  }
}

async function reportRoutes(enabled) {
  const owned = await ownedRouteCount();
  if (enabled) {
    if (owned && owned > 0) {
      showNotice(`${routeRemainder(owned)} unchanged. Restore them from Advanced → Network Path if needed.`);
    } else {
      showNotice("");
    }
  } else if (owned === null) {
    showNotice("Lower the Ping! is off. Owned-route status could not be read; review Advanced → Network Path before assuming no routes remain.");
  } else if (owned > 0) {
    showNotice(`${routeRemainder(owned)}. This switch does not change routes; restore owned routes from Advanced → Network Path.`);
  } else {
    showNotice("");
  }
}

function confirmed(result, enabled) {
  if (!result || typeof result !== "object") return false;
  if (result.lowerPingEnabled !== enabled) return false;
  if (result.settings && result.settings.lowerPingEnabled !== enabled) return false;
  if (enabled && result.networkPathEngine !== true) return false;
  if (enabled && result.features && result.features.network_path_engine !== true) return false;
  return true;
}

async function applyToggle(enabled) {
  const previousOn = state.prefs?.lowerPingEnabled === true;
  let result;
  try {
    result = await invoke("set_lower_ping_enabled", { enabled });
  } catch (error) {
    sfx("notification_error");
    await reconcileFailure(error, previousOn);
    return;
  }
  if (!confirmed(result, enabled)) {
    sfx("notification_error");
    await reconcileFailure(new Error("backend returned an unconfirmed state"), previousOn);
    return;
  }
  state.prefs = { ...state.prefs, lowerPingEnabled: enabled };
  if (result.features) {
    state.features = {
      ...state.features,
      network_path_engine: result.features.network_path_engine === true,
    };
  } else if (enabled) {
    state.features = { ...state.features, network_path_engine: true };
  }
  syncAdvancedToggles();
  renderLowerPing();
  sfx(enabled ? "toggle_on" : "toggle_off");
  await reportRoutes(enabled);
  await refreshLowerPingRemoteStatus();
}

export async function toggleLowerPing() {
  const toggle = document.getElementById("lowerPingToggle");
  if (busy) return;
  busy = true;
  if (toggle) toggle.disabled = true;
  try {
    await applyToggle(state.prefs?.lowerPingEnabled !== true);
  } finally {
    busy = false;
    if (toggle) toggle.disabled = false;
  }
}

export function initLowerPing() {
  // Native <button> semantics supply Enter/Space activation and focus.
  const toggle = document.getElementById("lowerPingToggle");
  toggle?.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") event.stopPropagation();
  });
  toggle?.addEventListener("click", () => {
    toggleLowerPing().catch((error) => {
      sfx("notification_error");
      showNotice(`Lower the Ping! failed: ${String(error)}`);
    });
  });
  document.addEventListener("radial-prefs-loaded", () => {
    renderLowerPing();
    syncAdvancedToggles();
    refreshLowerPingRemoteStatus().catch(() => {});
  });
  renderLowerPing();
  syncAdvancedToggles();
}
