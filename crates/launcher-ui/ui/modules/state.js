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
  localArtCache: {},
  iconCache: {},
  pendingIcons: new Set(),
  pendingLocalArt: new Set(),
  pendingMedia: new Set(),
  pendingMascotSteps: new Map(),
  visibleGames: [],
  playHistory: {},
  importedPlaytime: {},
  mediaCredentialStatus: { igdbCredentialsConfigured: false, steamGridDbKeyConfigured: false },
  pinnedIds: [],
  features: {},
  prefs: {},
  page: 0,
  selected: 0,
  hoveredFranchise: null,
  lastHovered: -1,
  lastHoverSoundAt: 0,
  hoverSound: "hover",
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
  mascotReady: false,
  mascotIntroStarted: false,
  mascotRequestId: 0,
  mascotBounds: null,
  spinImpactHandler: null,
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
  mascotFrame: () => document.getElementById("mascotFrame"),
  modalOverlay: () => document.getElementById("modalOverlay"),
  menuEl: () => document.getElementById("itemMenu"),
};

export function invoke(name, args) {
  return window.RadialBridge.invoke(name, args || {});
}

export function sfx(event) {
  if (state.prefs.soundsEnabled === false || state.uiTheme.sounds === false) return;
  invoke("play_sound", { event }).catch(() => {});
}

export function currentPageGames() {
  if (!state.visibleGames.length) return [];
  const start = state.page * PAGE_SIZE;
  return state.visibleGames.slice(start, start + PAGE_SIZE);
}

export function selectedDetailsGame() {
  const parent = currentPageGames()[state.selected];
  return state.hoveredFranchise?.parent === parent ? state.hoveredFranchise.child : parent;
}
