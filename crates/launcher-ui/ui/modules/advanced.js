// Collapsed-by-default Advanced sheet: technical opt-ins and Guard /
// Network Path tools live here so the main Launcher stays simple.
// Recovery controls inside the panels remain ungated; opt-ins such as
// network_path_engine stay explicit and read-only diagnostics need no admin.
import { invoke, sfx, state } from "./state.js";
import { openTab } from "./guard-panel.js";
import { refreshNetworkPathPanel } from "./network-path-panel.js";

let returnFocus = null;

const overlay = () => document.getElementById("advancedOverlay");
const isOpen = () => overlay()?.style.display === "grid";

function setStatus(message, isError = false) {
  const el = document.getElementById("advancedTechnicalStatus");
  if (!el) return;
  el.textContent = message || "";
  el.hidden = !message;
  if (message) el.dataset.tone = isError ? "error" : "ok";
  else delete el.dataset.tone;
}

function syncControls() {
  const engine = document.getElementById("advancedNetworkPathEngine");
  if (engine) engine.checked = state.features?.network_path_engine === true;
  const guard = document.getElementById("advancedGuardNotifications");
  if (guard) guard.checked = state.prefs?.gameGuardEnabled === true;
}

async function saveNetworkPathEngine(box) {
  const wanted = box.checked;
  box.disabled = true;
  const nextFeatures = { ...state.features, network_path_engine: wanted };
  try {
    const saved = await invoke("set_features", { features: nextFeatures, changed: ["network_path_engine"] });
    state.features = saved && typeof saved === "object"
      ? { ...state.features, network_path_engine: saved.network_path_engine === true }
      : nextFeatures;
    syncControls();
    document.dispatchEvent(new CustomEvent("radial-prefs-loaded"));
    sfx(wanted ? "toggle_on" : "toggle_off");
    setStatus(
      wanted
        ? "network_path_engine is on. Read-only local adapter diagnostics are available; no routes, relays, or traffic changes exist."
        : "network_path_engine is off. Read-only local adapter diagnostics remain available when you opt in.",
    );
    if (state.currentTab === "netpath") await refreshNetworkPathPanel();
  } catch (error) {
    box.checked = !wanted;
    syncControls();
    sfx("notification_error");
    setStatus(`Could not save network_path_engine: ${String(error)}`, true);
  } finally {
    box.disabled = false;
  }
}

async function saveGuardNotifications(box) {
  const wanted = box.checked;
  box.disabled = true;
  const nextPrefs = { ...state.prefs, gameGuardEnabled: wanted };
  try {
    const saved = await invoke("set_launcher_settings", { settings: nextPrefs, changed: ["gameGuardEnabled"] });
    state.prefs = saved && typeof saved === "object"
      ? { ...state.prefs, gameGuardEnabled: saved.gameGuardEnabled === true }
      : nextPrefs;
    syncControls();
    document.dispatchEvent(new CustomEvent("radial-prefs-loaded"));
    sfx(wanted ? "toggle_on" : "toggle_off");
    setStatus(
      wanted
        ? "Game Guard notifications are on. Guard state is not changed by this toggle."
        : "Game Guard notifications are off. Guard state is not changed by this toggle.",
    );
  } catch (error) {
    box.checked = !wanted;
    syncControls();
    sfx("notification_error");
    setStatus(`Could not save Game Guard notifications: ${String(error)}`, true);
  } finally {
    box.disabled = false;
  }
}

function trapFocus(event) {
  const el = overlay();
  if (!el) return;
  const focusables = [...el.querySelectorAll("button, input, select, [tabindex]")]
    .filter((node) => !node.disabled && !node.hidden && node.offsetParent !== null);
  if (!focusables.length) return;
  const first = focusables[0];
  const last = focusables[focusables.length - 1];
  const active = document.activeElement;
  if (event.shiftKey && (active === first || !el.contains(active))) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && (active === last || !el.contains(active))) {
    event.preventDefault();
    first.focus();
  }
}

export function openAdvanced(tab = "overview") {
  const el = overlay();
  if (!el) return;
  if (isOpen()) {
    syncControls();
    return;
  }
  if (state.spinInProgress) return;
  returnFocus = document.activeElement;
  syncControls();
  setStatus("");
  el.style.display = "grid";
  el.setAttribute("aria-hidden", "false");
  document.getElementById("advancedCloseBtn")?.focus();
  openTab(tab).catch((error) => setStatus(`Advanced tools failed to load: ${String(error)}`, true));
}

export function closeAdvanced() {
  const el = overlay();
  if (!el || el.style.display !== "grid") return;
  el.style.display = "none";
  el.setAttribute("aria-hidden", "true");
  openTab("launcher").catch(() => {});
  const target = returnFocus;
  returnFocus = null;
  if (target && typeof target.focus === "function") target.focus();
}

export function initAdvanced() {
  document.getElementById("advancedBtn")?.addEventListener("click", () => openAdvanced("overview"));
  document.getElementById("advancedCloseBtn")?.addEventListener("click", () => closeAdvanced());
  overlay()?.addEventListener("click", (event) => {
    if (event.target === overlay()) closeAdvanced();
  });
  const engineBox = document.getElementById("advancedNetworkPathEngine");
  engineBox?.addEventListener("change", () => {
    saveNetworkPathEngine(engineBox).catch((error) => setStatus(`Could not save network_path_engine: ${String(error)}`, true));
  });
  const guardBox = document.getElementById("advancedGuardNotifications");
  guardBox?.addEventListener("change", () => {
    saveGuardNotifications(guardBox).catch((error) => setStatus(`Could not save Game Guard notifications: ${String(error)}`, true));
  });
  // Registered after app.js's shortcut listener: the app ignores keys while
  // the sheet is open, and this handler closes it on Escape / traps Tab.
  window.addEventListener("keydown", (event) => {
    if (!isOpen()) return;
    if (event.key === "Escape") {
      event.preventDefault();
      closeAdvanced();
      return;
    }
    if (event.key === "Tab") trapFocus(event);
  });
  syncControls();
}
