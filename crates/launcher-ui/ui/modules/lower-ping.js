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
  "Off — turn on to run a safe local network simulation and diagnostics when you launch a game";
export const LOWER_PING_STATUS_ON =
  "On — runs a safe local network simulation and diagnostics when you launch a game from Radial Launcher; it does not route game traffic or guarantee lower ping";
export const LOWER_PING_STATUS_DEGRADED =
  "On — but network_path_engine is Off, so the local simulation cannot start. Turn Lower the Ping! off and on again, or enable Network Path controls in Advanced.";

let busy = false;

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

export function renderLowerPing() {
  const on = state.prefs?.lowerPingEnabled === true;
  const degraded = on && state.features?.network_path_engine !== true;
  const row = document.getElementById("lowerPingRow");
  const toggle = document.getElementById("lowerPingToggle");
  const toggleText = document.getElementById("lowerPingToggleText");
  const status = document.getElementById("lowerPingStatus");
  if (row) row.dataset.state = degraded ? "degraded" : on ? "on" : "off";
  if (toggle) toggle.setAttribute("aria-checked", String(on));
  if (toggleText) toggleText.textContent = on ? "On" : "Off";
  if (status) {
    status.textContent = degraded
      ? LOWER_PING_STATUS_DEGRADED
      : on
        ? LOWER_PING_STATUS_ON
        : LOWER_PING_STATUS_OFF;
  }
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
  });
  renderLowerPing();
  syncAdvancedToggles();
}
