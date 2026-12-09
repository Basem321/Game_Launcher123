import { PAGE_SIZE, currentPageGames, displayedDetailsGame, dom, invoke, sfx, state } from "./state.js";
import { applyWheelStyle } from "./theme.js";
import { applyAutoCollection, refreshAutoCollections, sortedGames } from "./collections.js";
import { renderDetails, renderWheel } from "./wheel-render.js";
import { showItemMenu } from "./modals.js";
import { openGamble as openGambleImpl, openTimeline as openTimelineImpl, openWrapped as openWrappedImpl } from "./synthetic-wheels.js";

function wheelHandlers() {
  return { setPage, launchSelected, launchGame, showItemMenu: (g, x, y) => showItemMenu(g, x, y, wheelHandlers()) };
}

export function setPage(next) {
  const pages = Math.max(1, Math.ceil(state.visibleGames.length / PAGE_SIZE));
  state.page = (next + pages) % pages;
  state.selected = 0;
  state.hoveredIndex = null;
  state.hoveredFranchise = null;
  state.lastHovered = -1;
  renderWheel(wheelHandlers());
  renderDetails(setPage);
}

export async function launchSelected() {
  // Launches the currently displayed game (hover preview or keyboard
  // selection); slice clicks commit selection first, so behavior for
  // keyboard/center-hub activation is unchanged.
  const game = displayedDetailsGame();
  if (!game) return;
  if (game.Wheel) {
    try { await openSubWheel(game.Wheel); }
    catch (error) { dom.descEl().textContent = `Could not open ${game.Wheel}: ${String(error)}`; }
    return;
  }
  await launchGame(game);
}

export async function launchGame(game) {
  if (!game) return;
  sfx("launch");
  window.RadialBridge.stopVideo();
  const button = document.getElementById("playBtn");
  button.textContent = "Launching…";
  try {
    await invoke("launch_game", {
      launchTarget: game.LaunchTarget || "",
      launchArgs: game.LaunchArgs || "",
      exePath: game.ExePath || "",
      workingDir: game.InstallDir || "",
      name: game.Name || "Game",
      uniqueId: game.UniqueId || "",
      steamAppId: game.SteamAppId || "",
    });
    setTimeout(() => invoke("window_control", { action: "close" }).catch(() => {}), 130);
  } catch (error) {
    dom.descEl().textContent = `Could not launch ${game.Name}: ${String(error)}`;
    button.textContent = "▶ Play Game";
  }
}

export function nextPage(direction = 1) {
  sfx("click");
  setPage(state.page + direction);
}

export function stepSelection(delta) {
  const length = currentPageGames().length;
  if (!length) return;
  state.selected = (state.selected + delta + length) % length;
  state.hoveredIndex = null;
  state.lastHovered = state.selected;
  sfx(state.hoverSound);
  renderWheel(wheelHandlers());
  renderDetails(setPage);
}

function animateWheel(target, durationSeconds) {
  const list = currentPageGames();
  if (list.length <= 1) {
    state.selected = target;
    state.hoveredIndex = null;
    renderWheel(wheelHandlers());
    renderDetails(setPage);
    return Promise.resolve();
  }
  const step = 360 / list.length;
  const degrees = 360 * 4 - (target + 0.5) * step;
  const speed = Math.min(3, Math.max(0.4, Number(state.uiTheme.animSpeed) || 1));
  const duration = matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : Math.max(0.5, durationSeconds / speed);
  const wheelSvg = dom.wheelSvg();
  wheelSvg.style.transition = "none";
  wheelSvg.style.transform = "rotate(0deg)";
  void wheelSvg.offsetWidth;
  wheelSvg.style.transition = `transform ${duration}s cubic-bezier(.12,.72,.18,1)`;
  wheelSvg.style.transform = `rotate(${degrees}deg)`;
  const tick = setInterval(() => sfx("spin_tick"), 120);
  return new Promise((resolve) => setTimeout(() => {
    clearInterval(tick);
    wheelSvg.style.transition = "none";
    wheelSvg.style.transform = "rotate(0deg)";
    state.selected = target;
    state.hoveredIndex = null;
    state.lastHovered = target;
    renderWheel(wheelHandlers());
    renderDetails(setPage);
    resolve();
  }, duration * 1000 + 30));
}

export async function surpriseMe() {
  const list = currentPageGames();
  if (!state.prefs.spinEnabled || list.length <= 1) return;
  sfx("dice");
  const target = Math.floor(Math.random() * list.length);
  const plan = await invoke("spin_wheel", { sliceCount: list.length, targetSlice: target })
    .catch(() => ({ targetSlice: target, totalDurationSeconds: 3.2 }));
  await animateWheel(plan.targetSlice, plan.totalDurationSeconds || 3.2);
}

export function openGamble() { openGambleImpl(setPage); }
export function openTimeline() { openTimelineImpl(setPage); }
export function openWrapped() { return openWrappedImpl(setPage); }

export async function rescanLibrary() {
  const button = document.getElementById("rescanBtn");
  button.disabled = true;
  button.textContent = "Scanning…";
  try {
    const found = await invoke("discover_games", {});
    state.games.splice(0, state.games.length, ...(found || []));
    state.libraryUpdatedAt = Date.now();
    state.hoveredIndex = null;
    if (state.collectionBase.isLibraryHub || state.activeWheel.isLibraryHub) {
      state.collectionBase = { ...state.collectionBase, items: state.games, isLibraryHub: true };
      state.activeWheel = state.collectionBase;
      state.wheelItems = state.games;
      refreshAutoCollections(false, setPage);
    } else {
      state.visibleGames = sortedGames();
      state.page = 0;
      state.selected = 0;
      renderWheel(wheelHandlers());
      renderDetails(setPage);
    }
  } catch (error) {
    dom.descEl().textContent = `Library scan failed: ${String(error)}`;
  } finally {
    button.disabled = false;
    button.textContent = "↻ Rescan";
  }
}

export function toggleSort() {
  state.sortChronological = !state.sortChronological;
  state.visibleGames = sortedGames();
  setPage(0);
  dom.descEl().textContent = state.sortChronological ? "Sorted by release date." : "Sorted alphabetically.";
}

export async function openSubWheel(name) {
  const next = await invoke("load_sub_wheel", { name, source: state.activeWheel.source || "" });
  if (!next?.items?.length) throw new Error("The wheel has no launchable items.");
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
  sfx("open");
}

export async function cycleCollection(delta) {
  if (state.autoCollections.length > 1) {
    applyAutoCollection(state.collectionCursor + delta, setPage);
    sfx("click");
    return;
  }
  const collections = state.wheelItems.filter((game) => game.Wheel);
  if (collections.length < 2) return;
  state.collectionCursor = (state.collectionCursor + delta + collections.length) % collections.length;
  await openSubWheel(collections[state.collectionCursor].Wheel);
}

export function goBackWheel() {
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
  return true;
}
