// Prominent "Lower the Ping!" master switch for the main Launcher view.
// Honest Local Anti-Spike Mode: a local switch only. No kernel driver,
// packet interception, remote relay, VPS, route change, or traffic
// steering exists, and no base ISP or server ping improvement is claimed.
// Guard (when running) may reduce local spikes caused by background
// processes on the same PC; Guard lifecycle stays owned solely by
// `game_guard_enabled`. ON and OFF go through one backend transaction
// (`set_lower_ping_enabled`): ON persists LowerPingEnabled then
// network_path_engine with verify/rollback, OFF persists only
// LowerPingEnabled=false. Status is read from `lower_ping_local_status`.
import { invoke, sfx, state } from "./state.js";

export const LOWER_PING_STATUS_OFF =
  "Off — turn on for Local Anti-Spike Mode: a local switch only. No driver, relay, route, or traffic-steering changes; it does not reduce base ISP or server ping.";
export const LOWER_PING_STATUS_NEEDS_GUARD =
  "On — needs Guard: the RadialGuard service is not running, so Local Anti-Spike Mode is not active yet. Nothing is rerouted or intercepted.";
export const LOWER_PING_STATUS_ACTIVE =
  "On — Active (Local Anti-Spike): Guard is running and may reduce local spikes from background processes on this PC. No base ISP or server ping improvement is claimed.";
export const LOWER_PING_STATUS_DEGRADED =
  "On — but Local Anti-Spike status cannot be verified (network_path_engine is Off or status is unreadable). Turn Lower the Ping! off and on again, or enable Network Path diagnostics in Advanced.";
export const LOWER_PING_STATUS_BLOCKED =
  "Blocked by anti-cheat policy for this game — enable Lower the Ping! for it only from the warning dialog in the game menu.";
export const LOWER_PING_NOTE =
  "Local Anti-Spike Mode: a local switch only. No kernel driver, packet interception, remote relay, VPS, route change, or traffic simulation is used, and no base ISP or server ping improvement is claimed. Guard (when running) may reduce local spikes caused by background processes on the same PC.";

let busy = false;
let lastLocalStatus = null;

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

function localState(on) {
  if (!on) return { state: "off", text: LOWER_PING_STATUS_OFF };
  const engineOff = state.features?.network_path_engine !== true;
  if (engineOff || lastLocalStatus?.degraded === true || !lastLocalStatus) {
    return { state: "degraded", text: LOWER_PING_STATUS_DEGRADED };
  }
  if (lastLocalStatus.blockedByAntiCheat === true) {
    return { state: "blocked", text: LOWER_PING_STATUS_BLOCKED };
  }
  if (lastLocalStatus.guardRunning !== true) {
    return { state: "needs-guard", text: LOWER_PING_STATUS_NEEDS_GUARD };
  }
  return { state: "active", text: LOWER_PING_STATUS_ACTIVE };
}

export function renderLowerPing() {
  const on = state.prefs?.lowerPingEnabled === true;
  const resolved = localState(on);
  const row = document.getElementById("lowerPingRow");
  const toggle = document.getElementById("lowerPingToggle");
  const toggleText = document.getElementById("lowerPingToggleText");
  const status = document.getElementById("lowerPingStatus");
  if (row) row.dataset.state = resolved.state;
  if (toggle) toggle.setAttribute("aria-checked", String(on));
  if (toggleText) toggleText.textContent = on ? "On" : "Off";
  if (status) status.textContent = resolved.text;
  const diag = document.getElementById("lowerPingDiag");
  if (diag) {
    const warnings = Array.isArray(lastLocalStatus?.localDiagnostics?.warnings)
      ? lastLocalStatus.localDiagnostics.warnings
      : [];
    const probe = lastLocalStatus?.localDiagnostics?.probeStatus?.status;
    const parts = [];
    if (on && probe) parts.push(`Local RTT/jitter/loss probe: ${probe}.`);
    if (on) parts.push(...warnings);
    diag.textContent = parts.join(" ");
    diag.hidden = parts.length === 0;
  }
}

export async function refreshLowerPingLocalStatus() {
  const on = state.prefs?.lowerPingEnabled === true;
  if (!on) {
    lastLocalStatus = null;
    renderLowerPing();
    return;
  }
  try {
    const status = await invoke("lower_ping_local_status", {});
    lastLocalStatus = status && typeof status === "object" ? status : null;
  } catch (error) {
    lastLocalStatus = null;
    renderLowerPing();
    showNotice(`Could not read Local Anti-Spike status: ${String(error)}`);
    return;
  }
  renderLowerPing();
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
      `Lower the Ping! is in an inconsistent state: LowerPingEnabled is On but network_path_engine is Off. ${text} Turn Lower the Ping! off and on again, or enable Network Path diagnostics in Advanced.`,
    );
  } else if (on === previousOn) {
    showNotice(`Could not change Lower the Ping!: ${text}. The saved state remains ${on ? "On" : "Off"}.`);
  } else {
    showNotice(`Could not change Lower the Ping!: ${text}. The saved state is now ${on ? "On" : "Off"}.`);
  }
  if (on) await refreshLowerPingLocalStatus();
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
  sfx(enabled ? "toggle_on" : "toggle_off");
  if (enabled) {
    showNotice("");
    await refreshLowerPingLocalStatus();
  } else {
    lastLocalStatus = null;
    renderLowerPing();
    showNotice("");
  }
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
    refreshLowerPingLocalStatus().catch(() => {});
  });
  renderLowerPing();
  syncAdvancedToggles();
}
