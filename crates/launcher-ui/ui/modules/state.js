export const PAGE_SIZE = 8;

export const state = {
  games: [],
  wheelItems: [],
  activeWheel: { name: "Games", source: "", center: "gamble" },
  wheelHistory: [],
  collectionCursor: 0,
  collectionBase: null,
  autoCollections: [],
  mediaCache: {},
  companions: {},
  localArtCache: {},
  iconCache: {},
  pendingIcons: new Set(),
  pendingLocalArt: new Set(),
  pendingMedia: new Set(),
  visibleGames: [],
  playHistory: {},
  firstSeen: {},
  importedPlaytime: {},
  mediaServiceStatus: { onlineEnabled: true, workerConfigured: false, workerHost: "", installIdTail: "", circuitOpen: false },
  pinnedIds: [],
  features: {},
  prefs: {},
  page: 0,
  selected: 0,
  // Incremented on explicit selection changes so a spin can detect that the
  // user chose a different game while the backend or animation was pending.
  selectionRevision: 0,
  // Transient preview state: hovering a slice previews that game (details,
  // backdrop, hub) without committing it as `selected`. Null = no hover.
  hoveredIndex: null,
  hoveredFranchise: null,
  lastHovered: -1,
  // True from the moment a spin is requested until it settles. Wheel
  // pointer hover/click commits are suppressed meanwhile (the CSS
  // rotation is not reflected in hit-test geometry).
  spinInProgress: false,
  backdropRequest: 0,
  preloadedHeroes: new Set(),
  libraryUpdatedAt: null,
  lastHoverSoundAt: 0,
  hoverSound: "game_hover",
  uiTheme: {
    centerRadius: 82, innerGap: 10, slicePad: 1.6, tileSize: 50,
    animSpeed: 1, openEase: 3, fontScale: 1, dimAlpha: 0.48,
    fontFamily: "Segoe UI", accent: "", adaptive: true, sounds: true,
  },
  themeOverride: null,
  activeBackdrop: "A",
  currentBackdropUrl: "",
  modalMode: null,
  sortChronological: false,
  lastGamepadButtons: 0,
  currentTab: "launcher",
};

state.wheelItems = state.games;
state.visibleGames = state.games;
state.collectionBase = state.activeWheel;

export const dom = {
  slicesEl: () => document.getElementById("wheelSlices"),
  wheelSvg: () => document.getElementById("wheelSvg"),
  pageBtn: () => document.getElementById("pageBtn"),
  titleEl: () => document.getElementById("gameTitle"),
  metaEl: () => document.getElementById("gameMeta"),
  descEl: () => document.getElementById("gameDesc"),
  heroFallback: () => document.getElementById("heroFallback"),
  heroFrame: () => document.getElementById("heroFrame"),
  modalOverlay: () => document.getElementById("modalOverlay"),
  menuEl: () => document.getElementById("itemMenu"),
};

export function invoke(name, args) {
  // BUG-120: a missing bridge rejects asynchronously with a clear
  // error instead of throwing synchronously at arbitrary callsites.
  const bridge = window.RadialBridge;
  if (!bridge || typeof bridge.invoke !== "function") {
    return Promise.reject(new Error("RadialBridge is unavailable"));
  }
  return bridge.invoke(name, args || {});
}

/// BUG-121: FIFO caps for session caches — libraries can hold
/// thousands of games and the caches previously grew for the whole
/// process lifetime (entries are re-derivable on demand).
const CACHE_CAP = 300;
function trimObjectCache(cache) {
  const keys = Object.keys(cache);
  if (keys.length <= CACHE_CAP) return;
  for (const key of keys.slice(0, keys.length - CACHE_CAP)) {
    delete cache[key];
  }
}
export function trimSessionCaches() {
  trimObjectCache(state.mediaCache);
  trimObjectCache(state.iconCache);
  trimObjectCache(state.localArtCache);
  while (state.preloadedHeroes.size > CACHE_CAP) {
    state.preloadedHeroes.delete(state.preloadedHeroes.values().next().value);
  }
  while (state.wheelHistory.length > 50) {
    state.wheelHistory.shift();
  }
}

export function sfx(event) {
  if (state.prefs?.soundsEnabled === false || state.uiTheme?.sounds === false) return;
  invoke("play_sound", { event }).catch(() => {});
}

export function currentPageGames() {
  if (!state.visibleGames.length) return [];
  const start = state.page * PAGE_SIZE;
  return state.visibleGames.slice(start, start + PAGE_SIZE);
}

export function selectedDetailsGame() {
  const parent = currentPageGames()[state.selected];
  // Guard `parent` truthiness: with an empty page both sides are
  // undefined and the franchise branch would dereference null.
  return parent && state.hoveredFranchise?.parent === parent ? state.hoveredFranchise.child : parent;
}

/// Game whose details/backdrop are currently displayed: the hovered slice
/// (or franchise child) when one is being previewed, otherwise the
/// committed selection. Hover never mutates `state.selected`.
export function displayedDetailsGame() {
  const parent = currentPageGames()[state.hoveredIndex ?? state.selected];
  return parent && state.hoveredFranchise?.parent === parent ? state.hoveredFranchise.child : parent;
}

/// Pointer hover/leave/click commits are meaningless while the wheel
/// is rotating: hit-testing uses the unrotated slice angles, so a
/// mid-spin hover would preview (and a mouseleave would commit) the
/// wrong slice, defeating the spin's landing check.
export function wheelInteractionEnabled() {
  return !state.spinInProgress;
}
