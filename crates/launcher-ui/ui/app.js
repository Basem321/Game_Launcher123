import { PAGE_SIZE, currentPageGames, displayedDetailsGame, dom, invoke, sfx, state } from "./modules/state.js";
import { pollGamepad } from "./modules/gamepad.js";
import { applyUiTheme, applyWheelStyle } from "./modules/theme.js";
import { applyAutoCollection, buildAutoCollections, sortedGames } from "./modules/collections.js";
import { openTab, refreshGuardPanel, returnToBaseWheel, syncNavAfterBack } from "./modules/guard-panel.js";
import { renderDetails, renderWheel } from "./modules/wheel-render.js";
import { closeModal, openFixMatchModal, openSettingsModal, saveModal, showItemMenu } from "./modules/modals.js";
import {
  applyScannedGames, cancelPendingWrappedNavigation, cycleCollection, goBackWheel, launchGame, launchSelected, nextPage,
  openGamble, openTimeline, openWrapped, rescanLibrary, setPage, stepSelection, surpriseMe, toggleSort,
} from "./modules/navigation.js";
import { initCards } from "./modules/cards.js";
import { initLowerPing } from "./modules/lower-ping.js";
import { initAdvanced } from "./modules/advanced.js";
import { initPrimaryNavigation } from "./modules/primary-navigation.js";
import { initCinematicScene } from "./modules/cinematic-scene.js";
import { initFxController } from "./modules/fx-controller.js";
import { initLowerPingPulse } from "./modules/lower-ping-pulse.js";
import { loadCompanions } from "./modules/companions.js";
const wheelHandlers = {
  setPage,
  launchSelected,
  launchGame,
  showItemMenu: (g, x, y) => showItemMenu(g, x, y, wheelHandlers),
  renderWheel: () => renderWheel(wheelHandlers),
  renderDetails: () => renderDetails(setPage),
};
window.addEventListener("click", (event) => {
  if (!event.target.closest("#itemMenu")) dom.menuEl().style.display = "none";
});
document.getElementById("modalCloseBtn").addEventListener("click", () => closeModal());
document.getElementById("modalSaveBtn").addEventListener("click", () => saveModal(wheelHandlers));
dom.modalOverlay().addEventListener("click", (event) => {
  if (event.target === dom.modalOverlay()) closeModal();
});
document.getElementById("modalBody").addEventListener("click", async (event) => {
  if (event.target.closest("[data-test-sound]")) {
    const selectedHover = document.getElementById("optHover")?.value || state.hoverSound;
    invoke("play_sound", { event: selectedHover }).catch(() => {});
    return;
  }
  if (event.target.closest("[data-reset-install-id]")) {
    const statusEl = document.getElementById("installIdStatus");
    try {
      state.mediaServiceStatus = await invoke("reset_media_install_id", {});
      if (statusEl) statusEl.textContent = `Install ID reset (now ends …${state.mediaServiceStatus.installIdTail || "----"}).`;
      sfx("notification_success");
    } catch (error) {
      sfx("notification_error");
      if (statusEl) statusEl.textContent = `Could not reset install ID: ${String(error)}`;
    }
    return;
  }
  if (event.target.closest("[data-fix-search]")) {
    const query = document.getElementById("fixSearch").value.trim();
    const provider = document.getElementById("fixProvider").value;
    const label = provider === "steam" ? "Steam" : provider === "igdb" ? "IGDB" : "SteamGridDB";
    const resultsEl = document.getElementById("fixResults");
    resultsEl.textContent = `Searching ${label}…`;
    try {
      const results = await invoke("search_media_matches", { query, provider });
      resultsEl.replaceChildren();
      for (const result of results || []) {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "sec-btn";
        button.textContent = `${result.name} · ${result.id}`;
        button.addEventListener("click", () => {
          document.getElementById("fixTitle").value = result.name;
          document.getElementById("fixMatchId").value = result.id;
        });
        resultsEl.appendChild(button);
      }
      if (!results?.length) resultsEl.textContent = `No ${label} matches found.`;
    } catch (error) {
      resultsEl.textContent = `${label} search failed: ${String(error)}`;
    }
    return;
  }
  const action = event.target.closest("[data-settings-action]")?.dataset.settingsAction;
  if (!action) return;
  const path = prompt(action === "export" ? "Export features to JSON file path" : "Import features from JSON file path");
  if (!path) return;
  try {
    if (action === "export") {
      await invoke("export_settings", { destPath: path });
    } else {
      const imported = await invoke("import_settings", { srcPath: path });
      const saved = await invoke("set_features", { features: imported });
      state.features = saved && typeof saved === "object" ? saved : imported;
      document.body.classList.toggle("cinematic-mode", !!state.features.cinematic_mode);
      renderWheel(wheelHandlers);
      openSettingsModal();
    }
  } catch (error) {
    document.getElementById("modalTitle").textContent = `Settings transfer failed: ${String(error)}`;
  }
});

document.getElementById("playBtn").addEventListener("click", launchSelected);
const centerHub = document.getElementById("centerHub");
centerHub.addEventListener("click", () => {
  if (state.spinInProgress) return;
  const mode = String(state.activeWheel.center || "close").toLowerCase();
  if (mode === "back") {
    if (!goBackWheel()) invoke("window_control", { action: "close" }).catch(() => {}); else syncNavAfterBack();
  } else if (currentPageGames()[state.selected]) {
    launchSelected();
  } else {
    sfx("application_shutdown");
    window.RadialBridge.stopVideo();
    invoke("window_control", { action: "close" }).catch(() => {});
  }
});
centerHub.addEventListener("keydown", (event) => {
  if (event.key === "Enter" || event.key === " ") {
    event.preventDefault();
    event.stopPropagation();
    centerHub.click();
  }
});
document.getElementById("spinBtn").addEventListener("click", surpriseMe);
document.getElementById("rescanBtn").addEventListener("click", rescanLibrary);
dom.pageBtn().addEventListener("click", () => nextPage());
document.getElementById("settingsBtn").addEventListener("click", openSettingsModal);
document.getElementById("guardPill").addEventListener("click", () => openTab("guard"));
document.getElementById("panelRefreshBtn").addEventListener("click", () => refreshGuardPanel());
document.getElementById("dryRunProfile").addEventListener("change", async (e) => {
  if (state.features.guard_controls && (state.currentTab === "overview" || state.currentTab === "preview")) {
    try { await invoke("set_guard_profile", { profile: e.target.value }); } catch {}
  }
  refreshGuardPanel();
});
document.getElementById("fixBtn").addEventListener("click", () => openFixMatchModal(displayedDetailsGame()));
document.getElementById("infoBtn").addEventListener("click", () => {
  const game = displayedDetailsGame();
  sfx("notification_info");
  if (game) dom.descEl().textContent = `Target: ${game.LaunchTarget || game.ExePath} | ID: ${game.UniqueId}`;
});
document.getElementById("minBtn").addEventListener("click", () => invoke("window_control", { action: "minimize" }).catch(() => {}));
document.getElementById("closeBtn").addEventListener("click", () => {
  sfx("application_shutdown");
  window.RadialBridge.stopVideo();
  invoke("window_control", { action: "close" }).catch(() => {});
});
dom.wheelSvg().addEventListener("wheel", (event) => {
  event.preventDefault();
  if ((event.shiftKey || state.visibleGames.length <= PAGE_SIZE) && state.autoCollections.length > 1) {
    cycleCollection(event.deltaY > 0 ? -1 : 1);
    return;
  }
  nextPage(event.deltaY > 0 ? -1 : 1);
}, { passive: false });
window.addEventListener("keydown", async (event) => {
  if (dom.modalOverlay().style.display !== "none") {
    if (event.key === "Escape") closeModal();
    return;
  }
  if (document.getElementById("advancedOverlay")?.style.display === "grid") return;
  if (event.target.matches("input,textarea,select")) return;
  // BUG-118: Enter/Space on a focused button must activate ONLY the
  // button (native click), not also launch/spin from this handler.
  if (event.target.matches?.("button") && (event.key === "Enter" || event.key === " ")) return;
  if (event.key === "Escape") {
    if (state.spinInProgress) return;
    if (state.currentTab !== "launcher") { openTab("launcher"); returnToBaseWheel(); }
    else if (goBackWheel()) syncNavAfterBack();
    else { sfx("application_shutdown"); window.RadialBridge.stopVideo(); invoke("window_control", { action: "close" }).catch(() => {}); }
  } else if (event.key === "Backspace" && goBackWheel()) { event.preventDefault(); syncNavAfterBack(); } else if (event.key.toLowerCase() === "q") cycleCollection(-1).catch(() => {});
  else if (event.key.toLowerCase() === "e") cycleCollection(1).catch(() => {});
  else if (event.key.toLowerCase() === "v" && !event.repeat && !state.spinInProgress) {
    const phrases = [...state.games, ...state.wheelItems].flatMap((game) => [
      game.Name,
      ...(Array.isArray(game.Franchise) ? game.Franchise.map((child) => child.Name || child.Label) : []),
    ]).filter(Boolean);
    invoke("start_voice_recognition", { phrases: [...new Set(phrases)] })
      .catch((error) => { dom.descEl().textContent = `Voice recognition unavailable: ${String(error)}`; });
  } else if (["ArrowRight", "ArrowDown"].includes(event.key)) stepSelection(1);
  else if (["ArrowLeft", "ArrowUp"].includes(event.key)) stepSelection(-1);
  else if (event.key === "PageDown") { event.preventDefault(); nextPage(1); }
  else if (event.key === "PageUp") { event.preventDefault(); nextPage(-1); }
  else if (event.key === "Tab") { event.preventDefault(); cycleCollection(event.shiftKey ? -1 : 1).catch(() => {}); }
  else if (event.key === "Enter") launchSelected();
  else if (event.key.toLowerCase() === "g" && String(state.activeWheel.center || "close").toLowerCase() === "gamble") openGamble();
  else if (event.key === " " || event.key.toLowerCase() === "s") surpriseMe();
  else if (event.key.toLowerCase() === "c") toggleSort();
  else if (event.key.toLowerCase() === "t") openTimeline();
  else if (event.key.toLowerCase() === "w") openWrapped();
  else if (event.key === "/" && state.features.hotkey_search && !state.spinInProgress) {
    event.preventDefault();
    const query = prompt("Search installed games");
    if (query !== null) {
      // BUG-118: sequence searches and never hijack later navigation
      // with a stale response; surface failures instead of rejecting.
      const seq = (state.searchSeq = (state.searchSeq || 0) + 1);
      try {
        const results = query.trim() ? await invoke("search_games", { query }) : sortedGames();
        if (seq !== state.searchSeq || state.spinInProgress) return;
        state.visibleGames = results;
        setPage(0);
      } catch (error) {
        if (seq === state.searchSeq) {
          dom.descEl().textContent = `Search failed: ${String(error)}`;
        }
      }
    }
  }
  const keyNum = Number(event.key);
  if (keyNum >= 1 && keyNum <= 9 && !state.spinInProgress && keyNum - 1 < currentPageGames().length) {
    state.selected = keyNum - 1; state.hoveredIndex = null;
    renderWheel(wheelHandlers);
    launchSelected();
  }
});

window.addEventListener("keyup", (event) => {
  if (event.key.toLowerCase() !== "v") return;
  // BUG-118: same context guard as keydown — releasing V while typing
  // in a modal/input must not stop recognition or navigate the wheel.
  if (dom.modalOverlay().style.display !== "none") return;
  if (document.getElementById("advancedOverlay")?.style.display === "grid") return;
  if (event.target.matches?.("input,textarea,select")) return;
  invoke("stop_voice_recognition", {}).then((phrase) => {
    if (!phrase || state.spinInProgress) return;
    const norm = String(phrase).trim().toLowerCase();
    const found = state.visibleGames.findIndex((game) => String(game.Name || "").toLowerCase() === norm);
    if (found >= 0) {
      state.page = Math.floor(found / PAGE_SIZE);
      state.selected = found % PAGE_SIZE;
      renderWheel(wheelHandlers);
      renderDetails(setPage);
      return;
    }
    dom.descEl().textContent = `No game matched “${phrase}”.`;
  }).catch(() => {});
});

function refreshCompanions() {
  loadCompanions().then(() => { renderWheel(wheelHandlers); renderDetails(setPage); }).catch(() => {});
}

async function initialize() {
  try {
    [state.prefs, state.features, state.pinnedIds, state.playHistory, state.importedPlaytime, state.mediaServiceStatus, state.uiTheme] = await Promise.all([
      invoke("get_launcher_settings", {}), invoke("get_features", {}), invoke("get_pinned_ids", {}), invoke("get_play_history", {}),
      invoke("get_imported_playtime", {}), invoke("get_media_service_status", {}), invoke("get_ui_theme", {}),
    ]);
    state.prefs ||= {}; state.features ||= {}; state.pinnedIds ||= []; state.playHistory ||= {};
    state.importedPlaytime ||= {}; state.mediaServiceStatus ||= { onlineEnabled: true, workerConfigured: false, workerHost: "", installIdTail: "", circuitOpen: false }; applyUiTheme(state.uiTheme);
    document.dispatchEvent(new CustomEvent("radial-prefs-loaded"));
    const savedHover = localStorage.getItem("radial-hover-sound"); state.hoverSound = ["game_hover", "ui_hover", "button_hover", "menu_item_hover"].includes(savedHover) ? savedHover : "game_hover";
    document.body.classList.toggle("cinematic-mode", !!state.features.cinematic_mode); if (state.prefs.startupSoundEnabled !== false) sfx("application_startup"); sfx("loading_start");
    // First paint from local caches, then refresh with the live scan in the background.
    const [cached, startupWheel, cachedGames] = await Promise.all([
      invoke("get_cached_media", {}), invoke("load_startup_wheel", {}).catch(() => null), invoke("get_cached_games", {}).catch(() => []),
    ]);
    Object.assign(state.mediaCache, cached || {});
    for (const game of cachedGames || []) state.games.push(game);
    if (state.games.length) state.libraryUpdatedAt = Date.now();
    state.activeWheel = !startupWheel?.items?.length
      ? { name: "Games", source: "", center: "gamble", items: state.games, isLibraryHub: true }
      : startupWheel;
    state.collectionBase = state.activeWheel;
    state.wheelItems = state.activeWheel.items || state.games;
    state.autoCollections = buildAutoCollections(state.collectionBase.items || []);
    if (state.autoCollections.length) applyAutoCollection(0, setPage);
    else {
      state.visibleGames = sortedGames();
      applyWheelStyle(state.activeWheel);
      renderWheel(wheelHandlers);
      renderDetails(setPage);
    }
    sfx("loading_complete");
    refreshCompanions(); // Launcher label + inherited base media, after first paint
    if (state.features.themes_json) {
      state.themeOverride = await invoke("get_theme_override", {}).catch(() => null);
      if (state.themeOverride?.font_family) document.body.style.fontFamily = state.themeOverride.font_family;
      applyWheelStyle(state.activeWheel);
    }
    if (state.features.welcome_first_run && !localStorage.getItem("radial-welcome-seen")) {
      localStorage.setItem("radial-welcome-seen", "1");
      dom.descEl().textContent = "Welcome to Radial Launcher. Hover a game, right-click for actions, or press S to spin.";
    }
    state.gamepadTimer = setInterval(pollGamepad, 120);
    try { applyScannedGames(await invoke("discover_games", {}), wheelHandlers, displayedDetailsGame()?.UniqueId || ""); refreshCompanions(); }
    catch (error) { dom.descEl().textContent = `Library scan failed: ${String(error)}`; }
  } catch (error) {
    sfx("notification_error");
    dom.titleEl().textContent = "Launcher failed to initialize";
    dom.descEl().textContent = String(error);
  }
}

initCards(wheelHandlers); initLowerPing(); initAdvanced(); initLowerPingPulse(); initFxController({ state, invoke }); initCinematicScene({ state });
initPrimaryNavigation({
  onLibrary: () => { cancelPendingWrappedNavigation(); returnToBaseWheel(); },
  onWrapped: openWrapped,
});
initialize();
