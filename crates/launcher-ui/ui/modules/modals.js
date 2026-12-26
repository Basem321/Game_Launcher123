import { displayedDetailsGame, dom, invoke, sfx, state } from "./state.js";
import { applyWheelStyle, escapeHtml } from "./theme.js";
import { refreshAutoCollections, sortedGames } from "./collections.js";
import { requestMedia } from "./hero-media.js";
import { cancelSpinForContextChange, spinContextLocked } from "./spin-context.js";
import { createIcon, iconSvg, setIcon } from "./icons.js";
import { openLowerPingGameDialog } from "./lower-ping-game-consent.js";
import { setFxMode } from "./fx-controller.js";
import { companionMenuAction } from "./companions.js";

/// BUG-107: preference values interpolated into HTML must be numeric
/// (coerced + clamped) and escaped — never raw backend strings.
function clamp01(value, fallback) { const n = Number(value); return Number.isFinite(n) ? Math.min(1, Math.max(0, n)) : fallback; }
let modalReturnFocus = null;
function focusModalFirst() {
  modalReturnFocus = document.activeElement;
  dom.modalOverlay().querySelector("button, input, select, [tabindex]")?.focus();
}
document.addEventListener("keydown", (event) => {
  if (event.key !== "Tab") return;
  const overlay = dom.modalOverlay();
  if (!overlay || overlay.style.display === "none") return;
  const focusables = [...overlay.querySelectorAll("button, input, select, [tabindex]")].filter(
    (el) => !el.disabled && el.offsetParent !== null,
  );
  if (!focusables.length) return;
  const first = focusables[0];
  const last = focusables[focusables.length - 1];
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first.focus();
  }
});

function featureCheck(key, label) {
  return `<label class="settings-row">${label}<input type="checkbox" data-feature="${key}" ${state.features[key] ? "checked" : ""}></label>`;
}

function mediaServiceStatusText() {
  const status = state.mediaServiceStatus || {};
  if (!status.workerConfigured) {
    return "Online media service: not configured in this build; keyless sources are used.";
  }
  const host = escapeHtml(status.workerHost || "configured endpoint");
  const stateLabel = status.onlineEnabled ? "on" : "off";
  const paused = status.circuitOpen ? " · temporarily paused after repeated failures" : "";
  return `Online media service: ${host} (${stateLabel})${paused}.`;
}

export function openSettingsModal() {
  sfx("popup_open");
  state.modalMode = "settings";
  setIcon(document.getElementById("modalIcon"), "settings");
  document.getElementById("modalTitle").textContent = "Launcher Settings";
  // Legacy profiles saved only `cinematicEffects`; reflect them in the select.
  const currentVisualEffects = state.prefs.visualEffects || (state.prefs.cinematicEffects === false ? "off" : "full");
  document.getElementById("modalBody").innerHTML = `
    <div class="settings-section">Audio</div>
    <label class="settings-row">Sound effects <input type="checkbox" id="optSound" ${state.prefs.soundsEnabled ? "checked" : ""}></label>
    <label class="settings-row">Mute all sounds <input type="checkbox" id="optMute" ${state.prefs.muted ? "checked" : ""}></label>
    <label class="settings-row">Master volume <input type="range" id="optVolume" min="0" max="1" step="0.05" value="${escapeHtml(clamp01(state.prefs.soundVolume, 0.7))}"></label>
    <label class="settings-row">Interface volume <input type="range" id="optUiVolume" min="0" max="1" step="0.05" value="${escapeHtml(clamp01(state.prefs.uiVolume, 1))}"></label>
    <label class="settings-row">Wheel volume <input type="range" id="optWheelVolume" min="0" max="1" step="0.05" value="${escapeHtml(clamp01(state.prefs.wheelVolume, 1))}"></label>
    <label class="settings-row">Game volume <input type="range" id="optGameVolume" min="0" max="1" step="0.05" value="${escapeHtml(clamp01(state.prefs.gameVolume, 1))}"></label>
    <label class="settings-row">Notification volume <input type="range" id="optNotificationVolume" min="0" max="1" step="0.05" value="${escapeHtml(clamp01(state.prefs.notificationVolume, 1))}"></label>
    <label class="settings-row">Startup sound <input type="checkbox" id="optStartup" ${state.prefs.startupSoundEnabled !== false ? "checked" : ""}></label>
    <label class="settings-row">Game hover sound <select id="optHover" style="background:#191d26;color:#fff;padding:5px;border-radius:6px;">
      <option value="game_hover" ${state.hoverSound === "game_hover" ? "selected" : ""}>Game sector</option>
      <option value="ui_hover" ${state.hoverSound === "ui_hover" ? "selected" : ""}>General interface</option>
      <option value="button_hover" ${state.hoverSound === "button_hover" ? "selected" : ""}>Buttons</option>
      <option value="menu_item_hover" ${state.hoverSound === "menu_item_hover" ? "selected" : ""}>Menu items</option>
    </select></label>
    <button class="sec-btn" type="button" data-test-sound>Test hover sound</button>
    <div class="settings-section">Launcher</div>
    <label class="settings-row">Spin animation <input type="checkbox" id="optSpin" ${state.prefs.spinEnabled ? "checked" : ""}></label>
    <label class="settings-row">Dynamic accent colors <input type="checkbox" id="optAccent" ${state.prefs.accentColors !== false ? "checked" : ""}></label>
    <label class="settings-row">Artwork on wheel slices <input type="checkbox" id="optArtwork" ${state.prefs.slideArtwork !== false ? "checked" : ""}></label>
    <label class="settings-row">Visual effects <select id="optVisualEffects" style="background:#191d26;color:#fff;padding:5px;border-radius:6px;">
      <option value="full" ${currentVisualEffects === "full" ? "selected" : ""}>Full (3D &amp; Pulse)</option>
      <option value="subtle" ${currentVisualEffects === "subtle" ? "selected" : ""}>Subtle</option>
      <option value="off" ${currentVisualEffects === "off" ? "selected" : ""}>Off (Static)</option>
    </select></label>
    <p class="settings-note">Subtle background depth, ambient motion, and card hover effects. Automatically respects Reduced Motion.</p>
    <div class="settings-section">Artwork &amp; Metadata</div>
    <p class="settings-note">No API keys are needed. Game titles (and Steam App IDs when known) are sent to the public media service to fetch artwork and info; when the service is off or unavailable, keyless sources are used: Steam store data and artwork, Wikipedia, local icons, cached images, and built-in placeholders.</p>
    <label class="settings-row">Use online media service <input type="checkbox" id="optOnlineMedia" ${state.prefs.onlineMediaEnabled !== false ? "checked" : ""}></label>
    <p class="settings-note" id="onlineMediaDisclosure">When on, game titles are sent to the media service to fetch artwork and info. Off means keyless sources only.</p>
    <p class="settings-note" id="mediaServiceStatus">${mediaServiceStatusText()}</p>
    <div class="settings-row"><button class="sec-btn" type="button" data-reset-install-id>Reset install ID</button><span class="settings-note" id="installIdStatus" aria-live="polite"></span></div>
    <div class="settings-section">About &amp; Attribution</div>
    <p class="settings-note">Game metadata and artwork come from <a href="https://www.igdb.com" target="_blank" rel="noopener noreferrer">IGDB</a> through the online media service. Additional artwork comes from <a href="https://www.steamgriddb.com" target="_blank" rel="noopener noreferrer">SteamGridDB</a> where used. Steam and Wikipedia are keyless fallbacks. IGDB data is provided by IGDB.com; SteamGridDB artwork is provided by SteamGridDB.com.</p>
    <div class="settings-section">Optional Rust Features</div>
    ${featureCheck("images_per_slice", "Artwork on wheel slices")}
    ${featureCheck("themes_json", "Load themes.json overrides")}
    ${featureCheck("cinematic_mode", "Dim launcher chrome")}
    ${featureCheck("settings_export_import", "Settings export and import")}
    ${state.features.settings_export_import ? `<div class="settings-row"><button class="sec-btn" data-settings-action="export">Export settings</button><button class="sec-btn" data-settings-action="import">Import settings</button></div>` : ""}`;
  dom.modalOverlay().style.display = "grid";
  focusModalFirst();
}

export function openFixMatchModal(game) {
  if (!game) return;
  sfx("popup_open");
  state.modalMode = "fix";
  setIcon(document.getElementById("modalIcon"), "edit");
  document.getElementById("modalTitle").textContent = `Fix Match — ${game.Name}`;
  document.getElementById("modalBody").innerHTML = `
    <div class="settings-row">
      <select id="fixProvider" aria-label="Media provider">
        <option value="steam">Steam</option><option value="igdb">IGDB</option><option value="steamgriddb">SteamGridDB</option>
      </select>
      <input id="fixSearch" type="text" value="${escapeHtml(game.Name)}" aria-label="Search game match">
      <button class="sec-btn" type="button" data-fix-search><span class="icon">${iconSvg("search")}</span> Search</button>
    </div>
    <div id="fixResults" style="display:flex;flex-direction:column;gap:5px;max-height:180px;overflow:auto;"></div>
    <label>Display name<input id="fixTitle" type="text" value="${escapeHtml(game.Name)}"></label>
    <label>Selected match ID<input id="fixMatchId" type="text" inputmode="numeric" value="${escapeHtml(game.SteamAppId || "")}" placeholder="Choose a search result or enter an ID"></label>
    <p style="color:var(--text-muted)">Steam App ID 480 is blocked. IGDB and SteamGridDB searches use the online media service. Matches are saved in the shared override file.</p>`;
  dom.modalOverlay().style.display = "grid";
  focusModalFirst();
  // Match the established dialog behavior: run the initial Steam search as soon as it opens.
  requestAnimationFrame(() => document.querySelector("[data-fix-search]")?.click());
}

export function closeModal(silent = false) {
  if (!silent) sfx("popup_close");
  dom.modalOverlay().style.display = "none";
  state.modalMode = null;
  if (modalReturnFocus && typeof modalReturnFocus.focus === "function") {
    modalReturnFocus.focus();
  }
  modalReturnFocus = null;
}

export async function saveModal(callbacks) {
  try {
    if (state.modalMode === "settings") {
      const visualEffects = document.getElementById("optVisualEffects")?.value || "full";
      const nextPrefs = {
        soundsEnabled: document.getElementById("optSound").checked,
        soundVolume: Number(document.getElementById("optVolume").value),
        muted: document.getElementById("optMute").checked,
        uiVolume: Number(document.getElementById("optUiVolume").value),
        wheelVolume: Number(document.getElementById("optWheelVolume").value),
        gameVolume: Number(document.getElementById("optGameVolume").value),
        notificationVolume: Number(document.getElementById("optNotificationVolume").value),
        startupSoundEnabled: document.getElementById("optStartup").checked,
        spinEnabled: document.getElementById("optSpin").checked,
        accentColors: document.getElementById("optAccent").checked,
        slideArtwork: document.getElementById("optArtwork").checked,
        gameGuardEnabled: !!state.prefs.gameGuardEnabled,
        lowerPingEnabled: !!state.prefs.lowerPingEnabled,
        displayMode: state.prefs.displayMode || localStorage.getItem("radial-display-mode") || "wheel",
        onlineMediaEnabled: document.getElementById("optOnlineMedia").checked,
        cinematicEffects: visualEffects !== "off",
        visualEffects,
      };
      const nextFeatures = { ...state.features };
      document.querySelectorAll("[data-feature]").forEach((input) => {
        nextFeatures[input.dataset.feature] = input.checked;
      });
      const changedPrefs = Object.keys(nextPrefs).filter((key) => nextPrefs[key] !== state.prefs?.[key]);
      const changedFeatures = Object.keys(nextFeatures).filter((key) => nextFeatures[key] !== state.features?.[key]);
      const savedPrefs = await invoke("set_launcher_settings", { settings: nextPrefs, changed: changedPrefs });
      const savedFeatures = await invoke("set_features", { features: nextFeatures, changed: changedFeatures });
      const mergedPrefs = { ...state.prefs };
      for (const key of changedPrefs) {
        if (savedPrefs && typeof savedPrefs === "object" && key in savedPrefs) mergedPrefs[key] = savedPrefs[key];
      }
      const mergedFeatures = { ...state.features };
      for (const key of changedFeatures) {
        if (savedFeatures && typeof savedFeatures === "object" && key in savedFeatures) mergedFeatures[key] = savedFeatures[key];
      }
      state.prefs = mergedPrefs;
      state.features = mergedFeatures;
      if (changedPrefs.includes("visualEffects") || changedPrefs.includes("cinematicEffects")) setFxMode(state.prefs.visualEffects);
      if (changedPrefs.includes("onlineMediaEnabled")) {
        state.mediaServiceStatus = await invoke("get_media_service_status", {}).catch(() => state.mediaServiceStatus);
      }
      // BUG-114: stop the 120ms gamepad wakeups entirely when disabled
      // instead of polling-and-early-returning forever.
      if (!state.features.xinput && state.gamepadTimer) {
        clearInterval(state.gamepadTimer);
        state.gamepadTimer = null;
      }
      state.themeOverride = state.features.themes_json
        ? await invoke("get_theme_override", {}).catch(() => null)
        : null;
      if (state.themeOverride?.font_family) document.body.style.fontFamily = state.themeOverride.font_family;
      else document.body.style.fontFamily = `${state.uiTheme.fontFamily || "Segoe UI"}, system-ui, sans-serif`;
      state.hoverSound = document.getElementById("optHover").value;
      localStorage.setItem("radial-hover-sound", state.hoverSound);
      document.body.classList.toggle("cinematic-mode", state.features.cinematic_mode);
      cancelSpinForContextChange("settings-save");
      applyWheelStyle(state.activeWheel);
      callbacks.renderWheel();
      callbacks.renderDetails();
    } else if (state.modalMode === "fix") {
      const game = displayedDetailsGame();
      const title = document.getElementById("fixTitle").value.trim();
      const provider = document.getElementById("fixProvider").value;
      const matchId = document.getElementById("fixMatchId").value.trim();
      if (game && title) {
        await invoke("save_game_override", { uniqueId: game.UniqueId, title, provider, matchId });
        cancelSpinForContextChange("fix-match");
        game.Name = title;
        if (provider === "steam") game.SteamAppId = matchId;
        delete state.mediaCache[game.UniqueId];
        // Drop the in-session derivative path so the next render
        // asks the backend for the NEW match instead of replaying
        // the previous game's artwork.
        document.dispatchEvent(new CustomEvent("radial-artwork-invalidate", { detail: { key: game.UniqueId, recheck: true } }));
        callbacks.renderWheel();
        callbacks.renderDetails();
      }
    }
    if (state.modalMode === "settings") {
      sfx("settings_saved");
      closeModal(true);
    } else {
      closeModal();
    }
  } catch (error) {
    sfx("notification_error");
    document.getElementById("modalTitle").textContent = `Could not save: ${String(error)}`;
  }
}

export function showItemMenu(game, x, y, callbacks) {
  if (spinContextLocked()) return;
  sfx("popup_open");
  const menuEl = dom.menuEl();
  const pinned = state.pinnedIds.some((id) => id.toLowerCase() === game.UniqueId.toLowerCase());
  menuEl.replaceChildren();
  const actions = [
    [pinned ? "pin-off" : "pin", pinned ? "Unpin from Top" : "Pin to Top", async () => {
      const pinnedState = await invoke("toggle_pin", { uniqueId: game.UniqueId });
      const pinnedIds = await invoke("get_pinned_ids", {});
      cancelSpinForContextChange("pin");
      state.pinnedIds = pinnedIds;
      game._pinned = pinnedState;
      if (state.autoCollections.length) {
        if (!refreshAutoCollections(true, callbacks.setPage)) { callbacks.renderWheel(); callbacks.renderDetails(); }
      } else {
        state.visibleGames = sortedGames();
        callbacks.setPage(state.page);
      }
    }],
    ["refresh", "Rescan Media", async () => {
      delete state.mediaCache[game.UniqueId];
      document.dispatchEvent(new CustomEvent("radial-artwork-invalidate", { detail: { key: game.UniqueId } }));
      dom.descEl().textContent = "Refreshing artwork and details…";
      requestMedia(game, true, callbacks);
    }],
    ["edit", "Fix Match…", () => openFixMatchModal(game)],
    ...(companionMenuAction(game, callbacks) ? [companionMenuAction(game, callbacks)] : []),
    ["folder", "Open File Location", () => invoke("open_game_location", {
      launchTarget: game.LaunchTarget || "", exePath: game.ExePath || "",
      uniqueId: game.UniqueId || "",
    })],
    ["eye-off", "Hide Game", async () => {
      await invoke("hide_game", { uniqueId: game.UniqueId });
      cancelSpinForContextChange("hide-game");
      const index = state.games.findIndex((entry) => entry.UniqueId === game.UniqueId);
      if (index >= 0) state.games.splice(index, 1);
      if (state.activeWheel.isLibraryHub) {
        state.collectionBase.items = state.games;
        if (!refreshAutoCollections(true, callbacks.setPage)) { callbacks.renderWheel(); callbacks.renderDetails(); }
      } else {
        state.wheelItems = state.wheelItems.filter((entry) => entry.UniqueId !== game.UniqueId);
        state.visibleGames = sortedGames();
        callbacks.setPage(0);
      }
    }],
    ["link", "Lower the Ping! for this game…", () => openLowerPingGameDialog(game)],
    ["settings", "Settings…", openSettingsModal],
  ];
  for (const [icon, label, action] of actions) {
    const button = document.createElement("button");
    button.type = "button";
    button.setAttribute("role", "menuitem"); // BUG-124 semantics
    button.appendChild(createIcon(icon, { className: "menu-icon" }));
    button.appendChild(document.createTextNode(label));
    button.addEventListener("click", async () => {
      menuEl.style.display = "none";
      try { await action(); } catch (error) { dom.descEl().textContent = String(error); }
    });
    menuEl.appendChild(button);
  }
  menuEl.style.display = "block";
  const rect = menuEl.getBoundingClientRect();
  menuEl.style.left = `${Math.min(x, innerWidth - rect.width - 8)}px`;
  menuEl.style.top = `${Math.min(y, innerHeight - rect.height - 8)}px`;
}
