import { PAGE_SIZE, currentPageGames, displayedDetailsGame, dom, invoke, sfx, state } from "./modules/state.js";
import { applyUiTheme, applyWheelStyle } from "./modules/theme.js";
import { applyAutoCollection, buildAutoCollections, sortedGames } from "./modules/collections.js";
import { openTab, refreshGuardPanel } from "./modules/guard-panel.js";
import { renderDetails, renderWheel } from "./modules/wheel-render.js";
import { closeModal, openFixMatchModal, openSettingsModal, saveModal, showItemMenu } from "./modules/modals.js";
import {
  cycleCollection, goBackWheel, launchGame, launchSelected, nextPage,
  openGamble, openTimeline, openWrapped, rescanLibrary, setPage, stepSelection, surpriseMe, toggleSort,
} from "./modules/navigation.js";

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

document.getElementById("modalCloseBtn").addEventListener("click", closeModal);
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
  if (event.target.closest("[data-test-connections]")) {
    const statusEl = document.getElementById("providerTestStatus");
    statusEl.textContent = "Testing media provider keys…";
    try {
      const result = await invoke("test_media_connections", {
        igdbClientId: document.getElementById("optIgdbId").value.trim(),
        igdbClientSecret: document.getElementById("optIgdbSecret").value.trim(),
        steamGridDbApiKey: document.getElementById("optSgdbKey").value.trim(),
      });
      statusEl.textContent = `IGDB: ${result.igdbMessage} | SteamGridDB: ${result.steamGridDbMessage}`;
    } catch (error) {
      statusEl.textContent = `Connection test failed: ${String(error)}`;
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
      state.features = await invoke("import_settings", { srcPath: path });
      await invoke("set_features", { features: state.features });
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
  const mode = String(state.activeWheel.center || "close").toLowerCase();
  if (mode === "back") {
    if (!goBackWheel()) invoke("window_control", { action: "close" }); else syncNavAfterBack();
  } else if (currentPageGames()[state.selected]) {
    launchSelected();
  } else {
    sfx("exit");
    window.RadialBridge.stopVideo();
    invoke("window_control", { action: "close" });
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
  if (state.features.guard_controls && state.currentTab === "guard") {
    try { await invoke("set_guard_profile", { profile: e.target.value }); } catch {}
  }
  refreshGuardPanel();
});
document.getElementById("guardStopBtn").addEventListener("click", async () => {
  try { await invoke("guard_stop", {}); } catch {}
  refreshGuardPanel();
});
document.getElementById("fixBtn").addEventListener("click", () => openFixMatchModal(displayedDetailsGame()));
document.getElementById("infoBtn").addEventListener("click", () => {
  const game = displayedDetailsGame();
  if (game) dom.descEl().textContent = `Target: ${game.LaunchTarget || game.ExePath} | ID: ${game.UniqueId}`;
});
document.getElementById("minBtn").addEventListener("click", () => invoke("window_control", { action: "minimize" }));
document.getElementById("closeBtn").addEventListener("click", () => {
  sfx("exit");
  window.RadialBridge.stopVideo();
  invoke("window_control", { action: "close" });
});
// Launcher pill always returns to the base hub wheel; action pills own .active while their wheel shows.
function markActiveNav(predicate) {
  document.querySelectorAll(".nav-tab").forEach((b) => { const on = predicate(b); b.classList.toggle("active", on); if (b.dataset.tab) b.setAttribute("aria-selected", on ? "true" : "false"); });
}
function returnToBaseWheel() {
  while (state.wheelHistory.length && goBackWheel()) { /* unwind to hub */ }
  if (state.autoCollections.length > 1 && state.collectionCursor !== 0) applyAutoCollection(0, setPage);
}
function syncNavAfterBack() { if (!state.wheelHistory.length) markActiveNav((b) => b.dataset.tab === "launcher"); }

document.querySelectorAll(".nav-tab").forEach((button) => button.addEventListener("click", () => {
  if (button.dataset.navAction) return;
  sfx("click");
  if (button.dataset.tab === "launcher") returnToBaseWheel();
  openTab(button.dataset.tab);
}));
document.querySelectorAll("[data-nav-action]").forEach((button) => button.addEventListener("click", () => {
  const action = button.dataset.navAction; markActiveNav((b) => b.dataset.navAction === action); sfx("click");
  if (action === "collections") cycleCollection(1).catch(() => {});
  else if (action === "wrapped" && !(state.activeWheel?.synthetic && state.activeWheel.name === "Gaming Wrapped")) openWrapped(); else if (action === "timeline") openTimeline();
}));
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
  if (event.target.matches("input,textarea,select")) return;
  if (event.key === "Escape") {
    if (state.currentTab !== "launcher") { openTab("launcher"); returnToBaseWheel(); }
    else if (goBackWheel()) syncNavAfterBack();
    else { sfx("exit"); window.RadialBridge.stopVideo(); invoke("window_control", { action: "close" }); }
  } else if (event.key === "Backspace" && goBackWheel()) { event.preventDefault(); syncNavAfterBack(); } else if (event.key.toLowerCase() === "q") cycleCollection(-1).catch(() => {});
  else if (event.key.toLowerCase() === "e") cycleCollection(1).catch(() => {});
  else if (event.key.toLowerCase() === "v" && !event.repeat) {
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
  else if (event.key === "Tab") { event.preventDefault(); cycleCollection(event.shiftKey ? -1 : 1); }
  else if (event.key === "Enter") launchSelected();
  else if (event.key.toLowerCase() === "g" && String(state.activeWheel.center || "close").toLowerCase() === "gamble") openGamble();
  else if (event.key === " " || event.key.toLowerCase() === "s") surpriseMe();
  else if (event.key.toLowerCase() === "c") toggleSort();
  else if (event.key.toLowerCase() === "t") openTimeline();
  else if (event.key.toLowerCase() === "w") openWrapped();
  else if (event.key === "/" && state.features.hotkey_search) {
    event.preventDefault();
    const query = prompt("Search installed games");
    if (query !== null) {
      state.visibleGames = query.trim() ? await invoke("search_games", { query }) : sortedGames();
      setPage(0);
    }
  }
  const keyNum = Number(event.key);
  if (keyNum >= 1 && keyNum <= 9 && keyNum - 1 < currentPageGames().length) {
    state.selected = keyNum - 1; state.hoveredIndex = null;
    renderWheel(wheelHandlers);
    launchSelected();
  }
});

window.addEventListener("keyup", (event) => {
  if (event.key.toLowerCase() !== "v") return;
  invoke("stop_voice_recognition", {}).then((phrase) => {
    if (!phrase) return;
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

async function pollGamepad() {
  if (!state.features.xinput) return;
  try {
    const buttons = await invoke("poll_gamepad", {});
    if (buttons === null || buttons === state.lastGamepadButtons) return;
    const pressed = buttons & ~state.lastGamepadButtons;
    if (pressed & 0x1000) launchSelected();
    else if (pressed & 0x2000) nextPage();
    else if (pressed & 0x0100) stepSelection(-1);
    else if (pressed & 0x0200) stepSelection(1);
    state.lastGamepadButtons = buttons;
  } catch {}
}

async function initialize() {
  try {
    [state.prefs, state.features, state.pinnedIds, state.playHistory, state.importedPlaytime, state.mediaCredentialStatus, state.uiTheme] = await Promise.all([
      invoke("get_launcher_settings", {}), invoke("get_features", {}), invoke("get_pinned_ids", {}),
      invoke("get_play_history", {}), invoke("get_imported_playtime", {}), invoke("get_media_credential_status", {}), invoke("get_ui_theme", {}),
    ]);
    state.prefs ||= {}; state.features ||= {}; state.pinnedIds ||= []; state.playHistory ||= {};
    state.importedPlaytime ||= {}; state.mediaCredentialStatus ||= { igdbCredentialsConfigured: false, steamGridDbKeyConfigured: false };
    applyUiTheme(state.uiTheme);
    const savedHover = localStorage.getItem("radial-hover-sound");
    state.hoverSound = ["hover", "hover_1", "hover_2", "hover_3", "hover_4"].includes(savedHover) ? savedHover : "hover";
    document.body.classList.toggle("cinematic-mode", !!state.features.cinematic_mode);
    const [foundGames, cached, startupWheel] = await Promise.all([
      invoke("discover_games", {}), invoke("get_cached_media", {}), invoke("load_startup_wheel", {}).catch(() => null),
    ]);
    state.libraryUpdatedAt = Date.now(); for (const game of foundGames || []) state.games.push(game);
    Object.assign(state.mediaCache, cached || {});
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
    sfx("open");
    if (state.features.themes_json) {
      state.themeOverride = await invoke("get_theme_override", {}).catch(() => null);
      if (state.themeOverride?.font_family) document.body.style.fontFamily = state.themeOverride.font_family;
      applyWheelStyle(state.activeWheel);
    }
    if (state.features.welcome_first_run && !localStorage.getItem("radial-welcome-seen")) {
      localStorage.setItem("radial-welcome-seen", "1");
      dom.descEl().textContent = "Welcome to Radial Launcher. Hover a game, right-click for actions, or press S to spin.";
    }
    setInterval(pollGamepad, 120);
  } catch (error) {
    dom.titleEl().textContent = "Launcher failed to initialize";
    dom.descEl().textContent = String(error);
  }
}

initialize();
