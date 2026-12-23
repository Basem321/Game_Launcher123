import { PAGE_SIZE, currentPageGames, displayedDetailsGame, dom, invoke, sfx, state } from "./state.js";
import { applyWheelStyle } from "./theme.js";
import { applyAutoCollection, refreshAutoCollections, sortedGames } from "./collections.js";
import { renderDetails, renderWheel } from "./wheel-render.js";
import { spinToRandom } from "./spin.js";
import { showItemMenu } from "./modals.js";
import { openGamble as openGambleImpl, openTimeline as openTimelineImpl, openWrapped as openWrappedImpl } from "./synthetic-wheels.js";
import { cancelSpinForContextChange, spinContextLocked } from "./spin-context.js";
import { setButtonContent } from "./icons.js";
import { bumpOrbitArrow } from "./orbit-arrow.js";
import { isWrappedWheel, syncPrimaryNav } from "./primary-navigation.js";
import { getLaunchCloseDelay, resetLaunchIgnition, triggerLaunchIgnition } from "./launch-fx.js";
function wheelHandlers() {
  return {
    setPage, launchSelected, launchGame, showItemMenu: (g, x, y) => showItemMenu(g, x, y, wheelHandlers()),
    renderWheel: () => renderWheel(wheelHandlers()), renderDetails: () => renderDetails(setPage),
  };
}

/// Replace library contents after a live scan (startup background
/// refresh), preserving the displayed game's selection by identity.
export function applyScannedGames(foundGames, handlers, keepId) {
  const libraryHub = state.activeWheel.isLibraryHub;
  state.games.length = 0;
  for (const game of foundGames || []) state.games.push(game);
  state.libraryUpdatedAt = Date.now();
  if (!libraryHub) return;
  cancelSpinForContextChange("library-scan");
  state.collectionBase = { ...state.collectionBase, items: state.games, isLibraryHub: true };
  state.activeWheel = state.collectionBase;
  state.wheelItems = state.games;
  const reset = refreshAutoCollections(true, handlers.setPage);
  if (!keepId) {
    if (!reset) { handlers.renderWheel(); handlers.renderDetails(); }
    return;
  }
  const idx = state.visibleGames.findIndex((g) => g.UniqueId === keepId);
  if (idx < 0) {
    if (!reset) { handlers.renderWheel(); handlers.renderDetails(); }
    return;
  }
  state.page = Math.floor(idx / PAGE_SIZE);
  state.selected = idx % PAGE_SIZE;
  handlers.renderWheel();
  handlers.renderDetails();
}

export function setPage(next) {
  if (spinContextLocked()) return;
  const pages = Math.max(1, Math.ceil(state.visibleGames.length / PAGE_SIZE));
  state.page = (next + pages) % pages;
  state.selected = 0;
  state.hoveredIndex = null;
  state.hoveredFranchise = null;
  state.lastHovered = -1;
  bumpOrbitArrow();
  renderWheel(wheelHandlers());
  renderDetails(setPage);
}

const gameKey = (game) => String(game?.UniqueId || game?.Name || "");

/// Restore the wheel's own ordering after Cards View mutated the shared
/// `visibleGames`/page/selection (Cards filters and sort must never leak
/// into wheel mode). The game currently shown in the details panel stays
/// selected by identity; otherwise indices are clamped into range.
export function restoreWheelSelection(handlers) {
  if (!handlers || spinContextLocked()) return;
  const keep = state.visibleGames[state.page * PAGE_SIZE + (state.hoveredIndex ?? state.selected)];
  const keepId = keep ? gameKey(keep) : "";
  // Synthetic wheels (Timeline/Random/Wrapped) preserve their intentional
  // item order; regular collections use the wheel's pinned-first sort.
  state.visibleGames = state.activeWheel?.synthetic ? [...state.wheelItems] : sortedGames();
  const idx = keepId ? state.visibleGames.findIndex((game) => gameKey(game) === keepId) : -1;
  if (idx >= 0) {
    state.page = Math.floor(idx / PAGE_SIZE);
    state.selected = idx % PAGE_SIZE;
  } else {
    const pages = Math.max(1, Math.ceil(state.visibleGames.length / PAGE_SIZE));
    state.page = Math.min(state.page, pages - 1);
    const pageLength = Math.max(0, Math.min(PAGE_SIZE, state.visibleGames.length - state.page * PAGE_SIZE));
    state.selected = pageLength ? Math.min(state.selected, pageLength - 1) : 0;
  }
  state.hoveredIndex = null;
  state.hoveredFranchise = null;
  state.lastHovered = state.selected;
  handlers.renderWheel();
  handlers.renderDetails();
}

export async function launchSelected() {
  // Launches the currently displayed game (hover preview or keyboard
  // selection); slice clicks commit selection first, so behavior for
  // keyboard/center-hub activation is unchanged.
  if (spinContextLocked()) return;
  const game = displayedDetailsGame();
  if (!game) return;
  if (game.Wheel) {
    try { await openSubWheel(game.Wheel); }
    catch (error) { dom.descEl().textContent = `Could not open ${game.Wheel}: ${String(error)}`; }
    return;
  }
  await launchGame(game);
}

let launchInProgress = false;
export async function launchGame(game) {
  if (!game) return;
  // BUG-115: single-flight — rapid double-click/Enter/gamepad edges
  // must not fire duplicate backend launches.
  if (launchInProgress) return;
  launchInProgress = true;
  const button = document.getElementById("playBtn");
  button.disabled = true;
  const clickedAt = typeof performance !== "undefined" && typeof performance.now === "function" ? performance.now() : Date.now();
  const clearZoom = triggerLaunchIgnition(button);
  try {
  sfx("game_launch");
  window.RadialBridge.stopVideo();
  setButtonContent(button, { icon: "loader", label: "Launching…", busy: true });
    await invoke("launch_game", {
      launchTarget: game.LaunchTarget || "",
      launchArgs: game.LaunchArgs || "",
      exePath: game.ExePath || "",
      workingDir: game.InstallDir || "",
      name: game.Name || "Game",
      uniqueId: game.UniqueId || "",
      steamAppId: game.SteamAppId || "",
    });
    sfx("game_launch_success");
    setTimeout(() => { clearZoom(); invoke("window_control", { action: "close" }).catch(() => {}); }, getLaunchCloseDelay(clickedAt));
  } catch (error) {
    resetLaunchIgnition(clearZoom);
    sfx("game_launch_failed");
    dom.descEl().textContent = `Could not launch ${game.Name}: ${String(error)}`;
    setButtonContent(button, { icon: "play", label: "Play Game" });
  } finally {
    launchInProgress = false;
    button.disabled = false;
  }
}

export function nextPage(direction = 1) {
  if (spinContextLocked()) return;
  sfx("button_click");
  setPage(state.page + direction);
}

export function stepSelection(delta) {
  const length = currentPageGames().length;
  if (!length) return;
  state.selected = (state.selected + delta + length) % length;
  state.selectionRevision = (state.selectionRevision || 0) + 1;
  state.hoveredIndex = null;
  state.hoveredFranchise = null;
  state.lastHovered = state.selected;
  bumpOrbitArrow();
  sfx("game_select");
  renderWheel(wheelHandlers());
  renderDetails(setPage);
}

export async function surpriseMe() {
  if (!state.prefs.spinEnabled || state.spinInProgress) return;
  // Random pick spans EVERY page of the current wheel/collection
  // (owner direction 2026-12-14), not just the visible page. Jump to
  // the winner's page first so the spin visibly lands on it.
  const all = state.visibleGames;
  if (all.length <= 1) return;
  const targetGlobal = Math.floor(Math.random() * all.length);
  const targetPage = Math.floor(targetGlobal / PAGE_SIZE);
  const targetIndex = targetGlobal % PAGE_SIZE;
  if (targetPage !== state.page) {
    state.page = targetPage;
    state.selected = 0;
    state.hoveredIndex = null;
    state.lastHovered = -1;
    bumpOrbitArrow();
    renderWheel(wheelHandlers());
    renderDetails(setPage);
  }
  await spinToRandom(currentPageGames(), wheelHandlers(), targetIndex);
}

export function openGamble() { if (!spinContextLocked()) openGambleImpl(setPage); }
export function openTimeline() { if (!spinContextLocked()) openTimelineImpl(setPage); }
let wrappedRequestSeq = 0;
let wrappedInFlight = null;
export function cancelPendingWrappedNavigation() { wrappedRequestSeq += 1; wrappedInFlight = null; }
export function openWrapped() {
  if (spinContextLocked() || isWrappedWheel()) return Promise.resolve();
  if (wrappedInFlight) return wrappedInFlight;
  const seq = ++wrappedRequestSeq;
  const request = openWrappedImpl(setPage, { isCurrent: () => seq === wrappedRequestSeq })
    .catch((error) => {
      if (seq !== wrappedRequestSeq) return;
      sfx("notification_error");
      dom.descEl().textContent = `Could not load Gaming Wrapped: ${String(error)}`;
    })
    .finally(() => { if (wrappedInFlight === request) wrappedInFlight = null; syncPrimaryNav(); });
  wrappedInFlight = request;
  return request;
}

export async function rescanLibrary() {
  if (spinContextLocked()) return;
  const button = document.getElementById("rescanBtn");
  button.disabled = true;
  setButtonContent(button, { icon: "refresh", label: "Scanning…", busy: true, ariaLabel: "Scanning installed games" });
  sfx("library_refresh");
  try {
    const found = await invoke("discover_games", {});
    cancelSpinForContextChange("rescan");
    state.games.splice(0, state.games.length, ...(found || []));
    state.libraryUpdatedAt = Date.now();
    state.hoveredIndex = null;
    sfx(found?.length ? "library_discovered" : "notification_info");
    if (state.collectionBase.isLibraryHub || state.activeWheel.isLibraryHub) {
      state.collectionBase = { ...state.collectionBase, items: state.games, isLibraryHub: true };
      state.activeWheel = state.collectionBase;
      state.wheelItems = state.games;
      if (!refreshAutoCollections(false, setPage)) { renderWheel(wheelHandlers()); renderDetails(setPage); }
    } else {
      state.visibleGames = sortedGames();
      state.page = 0;
      state.selected = 0;
      renderWheel(wheelHandlers());
      renderDetails(setPage);
    }
  } catch (error) {
    sfx("notification_error");
    dom.descEl().textContent = `Library scan failed: ${String(error)}`;
  } finally {
    button.disabled = false;
    setButtonContent(button, { icon: "refresh", label: "Rescan", ariaLabel: "Rescan installed games" });
  }
}

export function toggleSort() {
  if (spinContextLocked()) return;
  state.sortChronological = !state.sortChronological;
  state.visibleGames = sortedGames();
  setPage(0);
  dom.descEl().textContent = state.sortChronological ? "Sorted by release date." : "Sorted alphabetically.";
}

export async function openSubWheel(name) {
  if (spinContextLocked()) return;
  const next = await invoke("load_sub_wheel", { name, source: state.activeWheel.source || "" });
  if (!next?.items?.length) throw new Error("The wheel has no launchable items.");
  cancelSpinForContextChange("sub-wheel");
  state.wheelHistory.push({
    activeWheel: state.activeWheel, collectionBase: state.collectionBase, wheelItems: state.wheelItems,
    autoCollections: state.autoCollections, collectionCursor: state.collectionCursor, sortChronological: state.sortChronological,
  });
  state.sortChronological = false;
  state.activeWheel = next;
  state.collectionBase = next;
  state.autoCollections = [];
  state.collectionCursor = 0;
  state.wheelItems = next.items;
  state.visibleGames = sortedGames();
  applyWheelStyle(state.activeWheel);
  setPage(0);
  dom.titleEl().textContent = state.activeWheel.name || name;
  sfx("navigation_open");
  syncPrimaryNav();
}

export async function cycleCollection(delta) {
  if (spinContextLocked()) return;
  if (state.autoCollections.length > 1) {
    applyAutoCollection(state.collectionCursor + delta, setPage);
    sfx("navigation_switch");
    return;
  }
  const collections = state.wheelItems.filter((game) => game.Wheel);
  if (collections.length < 2) return;
  state.collectionCursor = (state.collectionCursor + delta + collections.length) % collections.length;
  await openSubWheel(collections[state.collectionCursor].Wheel);
}

export function goBackWheel() {
  if (spinContextLocked()) return false;
  if (!state.wheelHistory.length) return false;
  const previous = state.wheelHistory.pop();
  state.activeWheel = previous.activeWheel;
  state.collectionBase = previous.collectionBase;
  state.wheelItems = previous.wheelItems || state.activeWheel.items || state.games;
  state.autoCollections = previous.autoCollections || [];
  state.collectionCursor = previous.collectionCursor || 0;
  state.sortChronological = !!previous.sortChronological;
  state.visibleGames = sortedGames();
  applyWheelStyle(state.activeWheel);
  setPage(0);
  dom.titleEl().textContent = state.activeWheel.name || "Games";
  syncPrimaryNav();
  return true;
}
