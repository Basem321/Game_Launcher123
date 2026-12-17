// Regression: wheel and franchise pointer interactions are suppressed while a
// spin runs, keyboard selection stays safe, context-changing navigation is
// blocked or cleanly cancels the spin, and spin state always recovers.
// Run: node --test tools/test-spin-hover-guard.mjs
import { before, test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const elementsById = new Map();
function makeEl(id = "", tag = "div") {
  const el = {
    id,
    tagName: tag,
    style: { setProperty() {}, getPropertyValue: () => "" },
    dataset: {},
    listeners: {},
    attributes: {},
    children: [],
    textContent: "",
    innerHTML: "",
    value: "",
    title: "",
    hidden: false,
    disabled: false,
    offsetWidth: 420,
    classList: {
      set: new Set(),
      add(...c) { c.forEach((x) => this.set.add(x)); },
      remove(...c) { c.forEach((x) => this.set.delete(x)); },
      toggle(c, force) {
        if (force === undefined) {
          if (this.set.has(c)) this.set.delete(c); else this.set.add(c);
        } else if (force) this.set.add(c);
        else this.set.delete(c);
      },
      contains(c) { return this.set.has(c); },
    },
    addEventListener(type, fn) { (this.listeners[type] ||= []).push(fn); },
    dispatch(type, event = {}) {
      const ev = {
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() {},
        defaultPrevented: false,
        clientX: 0,
        clientY: 0,
        ...event,
      };
      for (const fn of this.listeners[type] || []) fn(ev);
      return ev;
    },
    setAttribute(k, v) {
      this.attributes[k] = String(v);
      if (k === "class") {
        this.classList.set = new Set(String(v).split(/\s+/).filter(Boolean));
      }
    },
    getAttribute(k) { return this.attributes[k] ?? null; },
    appendChild(child) { this.children.push(child); return child; },
    insertBefore(child) { this.children.unshift(child); return child; },
    replaceChildren(...nodes) { this.children = [...nodes]; },
    remove() {},
    querySelector(sel) {
      if (sel === "defs") {
        if (!this._defs) this._defs = makeEl("defs", "defs");
        return this._defs;
      }
      return null;
    },
    querySelectorAll(sel) {
      if (sel === ".slice-group") {
        return this.children.filter((c) => c.classList.contains("slice-group"));
      }
      if (sel === "defs [data-slice-clip]") return [];
      return [];
    },
    getBoundingClientRect() { return { left: 0, top: 0, width: 420, height: 420 }; },
    matches() { return false; },
    closest() { return null; },
    focus() {},
    click() {},
    contains() { return false; },
    append(...nodes) { this.children.push(...nodes); },
  };
  let textVal = "";
  let htmlVal = "";
  Object.defineProperty(el, "textContent", {
    enumerable: true,
    get: () => textVal,
    set: (v) => { textVal = String(v ?? ""); htmlVal = ""; },
  });
  Object.defineProperty(el, "innerHTML", {
    enumerable: true,
    get: () => htmlVal,
    set: (v) => { htmlVal = String(v ?? ""); textVal = ""; },
  });
  return el;
}

let reducedMotion = false;
function defaultBridge(cmd) {
  if (["get_cached_games", "discover_games", "get_pinned_ids"].includes(cmd)) return [];
  if (cmd === "load_startup_wheel") return null;
  if (["get_play_history", "get_imported_playtime", "get_cached_media", "get_first_seen",
    "get_launcher_settings", "get_features", "get_media_credential_status", "get_ui_theme"].includes(cmd)) return {};
  if (cmd === "spin_wheel") return { targetSlice: 0, totalDurationSeconds: 0.5 };
  return {};
}
let bridgeInvoke = async (cmd, args) => defaultBridge(cmd, args);
const heroUpdates = [];
const windowListeners = {};
let discoverCalledResolve = null;
const discoverCalled = new Promise((resolve) => { discoverCalledResolve = resolve; });

globalThis.document = {
  readyState: "complete",
  documentElement: makeEl("html", "html"),
  body: makeEl("body", "body"),
  activeElement: null,
  addEventListener() {},
  removeEventListener() {},
  dispatchEvent() { return true; },
  querySelector() { return null; },
  querySelectorAll() { return []; },
  getElementById(id) {
    if (!elementsById.has(id)) elementsById.set(id, makeEl(id));
    return elementsById.get(id);
  },
  createElementNS(_ns, tag) { return makeEl("", tag); },
  createElement(tag) { return makeEl("", tag); },
};
globalThis.window = globalThis;
globalThis.addEventListener = (type, fn) => { (windowListeners[type] ||= []).push(fn); };
globalThis.removeEventListener = () => {};
globalThis.dispatchEvent = () => true;
globalThis.innerWidth = 1280;
globalThis.innerHeight = 760;
globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.getComputedStyle = () => ({ getPropertyValue: () => "#E11D48" });
globalThis.matchMedia = () => ({ matches: reducedMotion });
let rafNextId = 1;
const activeRafs = new Set();
globalThis.requestAnimationFrame = () => {
  const id = rafNextId++;
  activeRafs.add(id);
  return id;
};
globalThis.cancelAnimationFrame = (id) => { activeRafs.delete(id); };
globalThis.setInterval = () => 0;
globalThis.clearInterval = () => {};
globalThis.CSS = { escape: (s) => s };
globalThis.IntersectionObserver = class { observe() {} unobserve() {} disconnect() {} };
if (typeof globalThis.CustomEvent === "undefined") {
  globalThis.CustomEvent = class { constructor(type, init = {}) { this.type = type; this.detail = init.detail; } };
}
let promptResult = null;
let promptCalls = 0;
globalThis.prompt = () => { promptCalls += 1; return promptResult; };
globalThis.Image = class { set src(_) {} };
globalThis.RadialBridge = {
  invoke: (cmd, args) => {
    if (cmd === "discover_games") discoverCalledResolve?.();
    return bridgeInvoke(cmd, args);
  },
  updateHero: (payload) => heroUpdates.push(payload),
  stopVideo: () => {},
  convertFileSrc: (p) => p,
};

let state, currentPageGames, displayedDetailsGame, wheelInteractionEnabled;
let renderWheel, renderDetails, spinToRandom, surpriseMe, setPage;
let navigation, spinContext, pollGamepad;

const read = (name) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/modules/${name}`, import.meta.url), "utf8")
    .replace(/\r\n/g, "\n");

function seedGames() {
  activeRafs.clear();
  const games = [
    {
      UniqueId: "g0",
      Name: "Alpha",
      LaunchTarget: "C:\\Games\\alpha.exe",
      Franchise: [{ UniqueId: "g0_dlc", Name: "Alpha Expansion", LaunchTarget: "C:\\Games\\alpha_dlc.exe" }],
    },
    { UniqueId: "g1", Name: "Beta", LaunchTarget: "C:\\Games\\beta.exe" },
    { UniqueId: "g2", Name: "Gamma", LaunchTarget: "C:\\Games\\gamma.exe" },
    { UniqueId: "g3", Name: "Delta", LaunchTarget: "C:\\Games\\delta.exe" },
  ];
  state.games.length = 0;
  state.games.push(...games);
  state.wheelItems = state.games;
  state.visibleGames = [...state.games];
  state.activeWheel = { name: "Games", source: "", center: "gamble", items: state.games, isLibraryHub: true };
  state.collectionBase = state.activeWheel;
  state.wheelHistory = [];
  state.autoCollections = [];
  state.collectionCursor = 0;
  state.currentTab = "launcher";
  state.prefs = { spinEnabled: true, soundsEnabled: false, slideArtwork: false };
  state.features = {};
  state.pinnedIds = [];
  state.mediaCache = { g0: {}, g1: {}, g2: {}, g3: {} };
  state.localArtCache = { g0: "", g1: "", g2: "", g3: "" };
  state.iconCache = {
    "c:\\games\\alpha.exe": "data:image/png;base64,AA==",
    "c:\\games\\alpha_dlc.exe": "data:image/png;base64,AA==",
    "c:\\games\\beta.exe": "data:image/png;base64,AA==",
    "c:\\games\\gamma.exe": "data:image/png;base64,AA==",
    "c:\\games\\delta.exe": "data:image/png;base64,AA==",
  };
  state.uiTheme = { ...state.uiTheme, animSpeed: 1, sounds: true };
  state.page = 0;
  state.selected = 0;
  state.selectionRevision = 0;
  state.sortChronological = false;
  state.searchSeq = 0;
  state.lastGamepadButtons = 0;
  state.hoveredIndex = null;
  state.hoveredFranchise = null;
  state.lastHovered = -1;
  state.spinInProgress = false;
  document.getElementById("modalOverlay").style.display = "none";
  document.getElementById("itemMenu").style.display = "none";
  document.getElementById("gameTitle").textContent = "";
  document.getElementById("gameTitle").innerHTML = "";
  document.getElementById("gameDesc").textContent = "";
  document.getElementById("gameDesc").innerHTML = "";
  return games;
}

function seedTwelveGames() {
  const games = seedGames();
  const extraNames = ["Echo", "Foxtrot", "Golf", "Hotel", "India", "Juliet", "Kilo", "Lima"];
  extraNames.forEach((name, i) => {
    const id = `g${i + 4}`;
    games.push({ UniqueId: id, Name: name, LaunchTarget: `C:\\Games\\${id}.exe` });
    state.iconCache[`c:\\games\\${id}.exe`] = "data:image/png;base64,AA==";
    state.mediaCache[id] = {};
    state.localArtCache[id] = "";
  });
  state.games.length = 0;
  state.games.push(...games);
  state.wheelItems = state.games;
  state.visibleGames = [...state.games];
  state.activeWheel = { ...state.activeWheel, items: state.games };
  state.collectionBase = state.activeWheel;
  state.page = 0;
  state.selected = 0;
  return games;
}

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
async function waitUntil(predicate, timeout = 3000) {
  const start = Date.now();
  while (!predicate()) {
    if (Date.now() - start > timeout) throw new Error("waitUntil timed out");
    await delay(5);
  }
}

function makeHandlers(extra = {}) {
  const launches = [];
  const selectedLaunches = [];
  const handlers = {
    setPage,
    launchSelected: () => selectedLaunches.push(state.selected),
    launchGame: (game) => launches.push(game.UniqueId),
    showItemMenu: () => {},
    renderWheel: () => renderWheel(handlers),
    renderDetails: () => renderDetails(setPage),
    _launches: launches,
    _selectedLaunches: selectedLaunches,
    ...extra,
  };
  return handlers;
}

function fireKey(key, options = {}) {
  const target = options.target || { matches: () => false, closest: () => null };
  const event = {
    key,
    shiftKey: !!options.shiftKey,
    repeat: !!options.repeat,
    target,
    defaultPrevented: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() {},
  };
  for (const fn of windowListeners.keydown || []) {
    const result = fn(event);
    if (result && typeof result.catch === "function") result.catch(() => {});
  }
  return event;
}

function titleText() {
  const el = document.getElementById("gameTitle");
  return `${el.innerHTML || ""}${el.textContent || ""}`;
}

before(async () => {
  ({ state, currentPageGames, displayedDetailsGame, wheelInteractionEnabled } = await import("../crates/launcher-ui/ui/modules/state.js"));
  ({ renderWheel, renderDetails } = await import("../crates/launcher-ui/ui/modules/wheel-render.js"));
  ({ spinToRandom } = await import("../crates/launcher-ui/ui/modules/spin.js"));
  navigation = await import("../crates/launcher-ui/ui/modules/navigation.js");
  ({ surpriseMe, setPage } = navigation);
  spinContext = await import("../crates/launcher-ui/ui/modules/spin-context.js");
  ({ pollGamepad } = await import("../crates/launcher-ui/ui/modules/gamepad.js"));
  await import("../crates/launcher-ui/ui/app.js");
  await discoverCalled;
  await delay(30);
});

test("shared gate tracks spinInProgress and all pointer paths are guarded", () => {
  state.spinInProgress = false;
  assert.equal(wheelInteractionEnabled(), true);
  state.spinInProgress = true;
  assert.equal(wheelInteractionEnabled(), false);
  state.spinInProgress = false;

  const spinSrc = read("spin.js");
  const withoutShared = spinSrc.replace(/state\.spinInProgress/g, "");
  assert.ok(!/(^|[^.\w])spinInProgress\b/.test(withoutShared), "no module-local spin flag remains");
});

test("spin suppresses all pointer handlers from before backend resolves until settle, then resumes", async () => {
  const games = seedGames();
  reducedMotion = false;
  const launches = [];
  const selectedLaunches = [];
  const menus = [];
  const handlers = {
    setPage,
    launchSelected: () => selectedLaunches.push(state.selected),
    launchGame: (g) => launches.push(g.UniqueId),
    showItemMenu: (g, x, y) => menus.push({ id: g.UniqueId, x, y }),
    renderWheel: () => renderWheel(handlers),
    renderDetails: () => renderDetails(setPage),
  };

  renderWheel(handlers);
  const slicesEl = document.getElementById("wheelSlices");
  const wheelSvg = document.getElementById("wheelSvg");
  const sliceGroups = () => slicesEl.querySelectorAll(".slice-group");
  const franchiseGroups = () => slicesEl.children.filter((c) => c.classList.contains("franchise-popout"));

  // Pre-spin hover on slice 0 and its franchise child so mouseleave has state to potentially clobber.
  sliceGroups()[0].dispatch("mouseenter");
  assert.equal(state.hoveredIndex, 0);
  franchiseGroups()[0].dispatch("mouseenter");
  assert.equal(state.hoveredFranchise?.child?.UniqueId, "g0_dlc");

  let resolveSpin;
  const spinCalled = new Promise((r) => {
    bridgeInvoke = (cmd) => {
      if (cmd === "spin_wheel") {
        r();
        return new Promise((res) => { resolveSpin = res; });
      }
      return Promise.resolve({});
    };
  });

  const spinPromise = spinToRandom(games, handlers, 2);
  await spinCalled;

  // Spin begins BEFORE backend response arrives.
  assert.equal(state.spinInProgress, true);
  assert.equal(wheelInteractionEnabled(), false);

  // Calling surpriseMe mid-spin must not alter page/selection.
  const multiPage = [...games, ...games.map((g, i) => ({ ...g, UniqueId: `extra_${i}` }))];
  state.visibleGames = multiPage;
  await surpriseMe();
  assert.equal(state.page, 0);
  state.visibleGames = games;

  // All pointer handlers must be suppressed while spin_wheel is pending.
  wheelSvg.dispatch("pointermove", { clientX: 100, clientY: 300 }); // slice 2/3 region
  assert.equal(state.hoveredIndex, 0, "pointermove ignored during spin");
  sliceGroups()[3].dispatch("mouseenter");
  assert.equal(state.hoveredIndex, 0, "slice mouseenter ignored during spin");
  sliceGroups()[0].dispatch("mouseleave");
  assert.equal(state.selected, 0, "slice mouseleave must not commit during spin");
  assert.equal(state.hoveredIndex, 0, "slice mouseleave must not clear hoveredIndex during spin");
  wheelSvg.dispatch("mouseleave");
  assert.equal(state.selected, 0, "SVG mouseleave must not commit hoveredIndex during spin");
  assert.equal(state.hoveredIndex, 0);
  sliceGroups()[3].dispatch("click");
  assert.equal(selectedLaunches.length, 0, "slice click must not launch during spin");
  assert.equal(state.selected, 0);
  const ctxEv = sliceGroups()[3].dispatch("contextmenu", { clientX: 50, clientY: 60 });
  assert.equal(ctxEv.defaultPrevented, true, "contextmenu default prevented during spin");
  assert.equal(menus.length, 0, "contextmenu must not open item menu during spin");
  assert.equal(state.selected, 0, "contextmenu must not commit slice during spin");

  // Franchise pointer paths suppressed during spin.
  franchiseGroups()[0].dispatch("mouseleave");
  assert.equal(state.hoveredFranchise?.child?.UniqueId, "g0_dlc", "franchise mouseleave suppressed during spin");
  franchiseGroups()[0].dispatch("click");
  assert.equal(launches.length, 0, "franchise click must not launch during spin");

  // Keyboard activation on franchise/slice is gated too: launching during a
  // pending spin is not safe (the launch path closes the window).
  sliceGroups()[3].dispatch("keydown", { key: "Enter" });
  franchiseGroups()[0].dispatch("keydown", { key: "Enter" });
  assert.equal(selectedLaunches.length, 0, "slice keyboard activation blocked during spin");
  assert.deepEqual(launches, [], "franchise keyboard activation blocked during spin");

  // Resolve backend with short animation (min 0.5s when reducedMotion=false) and verify during + after settle.
  resolveSpin({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await Promise.resolve();
  assert.equal(state.spinInProgress, true, "still locked during CSS animation");
  sliceGroups()[1].dispatch("click");
  assert.equal(selectedLaunches.length, 0, "slice click still blocked mid-animation");

  await spinPromise;
  assert.equal(state.spinInProgress, false, "spin flag cleared after settle");
  assert.equal(wheelInteractionEnabled(), true, "interactions resume after settle");
  assert.equal(state.selected, 2, "spin landed on target slice 2 without mid-spin clobber");

  // Interactions resume normally after settle.
  sliceGroups()[1].dispatch("mouseenter");
  assert.equal(state.hoveredIndex, 1);
  sliceGroups()[1].dispatch("mouseleave");
  assert.equal(state.selected, 1);
  assert.equal(state.hoveredIndex, null);

  sliceGroups()[3].dispatch("mouseenter");
  assert.equal(state.hoveredIndex, 3);
  wheelSvg.dispatch("mouseleave");
  assert.equal(state.selected, 3, "SVG mouseleave commits after spin settles");
  assert.equal(state.hoveredIndex, null);

  sliceGroups()[0].dispatch("contextmenu", { clientX: 12, clientY: 34 });
  assert.equal(state.selected, 0);
  assert.equal(menus.length, 1);
  assert.equal(menus[0].id, "g0");

  franchiseGroups()[0].dispatch("mouseenter");
  assert.equal(state.hoveredFranchise?.child?.UniqueId, "g0_dlc");
  franchiseGroups()[0].dispatch("click");
  assert.deepEqual(launches, ["g0_dlc"]);
  launches.length = 0;
  selectedLaunches.length = 0;
  franchiseGroups()[0].dispatch("keydown", { key: "Enter" });
  assert.deepEqual(launches, ["g0_dlc"], "franchise keyboard activation resumes after settle");
  sliceGroups()[0].dispatch("keydown", { key: "Enter" });
  assert.deepEqual(selectedLaunches, [0], "slice keyboard activation resumes after settle");
  launches.length = 0;
  selectedLaunches.length = 0;
  franchiseGroups()[0].dispatch("mouseleave");
  assert.equal(state.hoveredFranchise, null);

  sliceGroups()[0].dispatch("click");
  assert.deepEqual(selectedLaunches, [0]);
});

test("rejected spin_wheel and failed audio fade still clear spin state", async () => {
  const games = seedGames();
  reducedMotion = true;
  const audioCalls = [];
  const handlers = {
    setPage,
    launchSelected: () => {},
    launchGame: () => {},
    showItemMenu: () => {},
    renderWheel: () => renderWheel(handlers),
    renderDetails: () => renderDetails(setPage),
  };
  renderWheel(handlers);

  // 1. spin_wheel rejects -> fallback animation finishes and clears state.spinInProgress.
  bridgeInvoke = (cmd) => {
    audioCalls.push(cmd);
    if (cmd === "spin_wheel") return Promise.reject(new Error("ipc down"));
    return Promise.resolve({});
  };
  await spinToRandom(games, handlers, 1);
  assert.equal(state.spinInProgress, false);
  assert.equal(wheelInteractionEnabled(), true);
  assert.equal(state.selected, 1);

  // 2. audio_loop_fade_stop rejects during non-reduced-motion spin -> falls back to immediate stop and clears flag.
  reducedMotion = false;
  audioCalls.length = 0;
  bridgeInvoke = (cmd, args) => {
    audioCalls.push({ cmd, args });
    if (cmd === "spin_wheel") return Promise.resolve({ targetSlice: 3, totalDurationSeconds: 0.5 });
    if (cmd === "audio_loop_fade_stop") return Promise.reject(new Error("fade ack timeout"));
    return Promise.resolve({});
  };
  const origWarn = console.warn;
  console.warn = () => {};
  try {
    await spinToRandom(games, handlers, 3);
  } finally {
    console.warn = origWarn;
  }
  assert.equal(state.spinInProgress, false);
  assert.equal(wheelInteractionEnabled(), true);
  assert.ok(audioCalls.some((c) => c.cmd === "audio_loop_stop" && c.args?.fade === false), "fallback immediate loop stop called");
  assert.equal(activeRafs.size, 0, "animation frame cancelled");
  assert.equal(document.getElementById("wheelSvg").style.transform, "rotate(0deg)");
  assert.equal(document.getElementById("wheelSvg").style.transition, "none");

  // 3. Unexpected renderWheel exception during cleanup still clears state.spinInProgress.
  reducedMotion = true;
  bridgeInvoke = () => Promise.resolve({ targetSlice: 0, totalDurationSeconds: 0.5 });
  const throwingHandlers = {
    ...handlers,
    renderWheel: () => { throw new Error("render boom"); },
  };
  const origWarn2 = console.warn;
  console.warn = () => {};
  try {
    await spinToRandom(games, throwingHandlers, 0).catch(() => {});
  } finally {
    console.warn = origWarn2;
  }
  assert.equal(state.spinInProgress, false, "spin flag never permanently locked on render error");
  assert.equal(wheelInteractionEnabled(), true);
  assert.equal(document.getElementById("wheelSvg").style.transform, "rotate(0deg)");
  assert.equal(activeRafs.size, 0);
});

function deferSpinBridge(extraHandler = null) {
  const spinDeferred = deferred();
  const calls = [];
  bridgeInvoke = (cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "spin_wheel") return spinDeferred.promise;
    if (extraHandler) {
      const handled = extraHandler(cmd, args);
      if (handled !== undefined) return handled;
    }
    return Promise.resolve(defaultBridge(cmd));
  };
  return { spinDeferred, calls };
}

test("ArrowRight during a delayed backend updates details and is not overwritten at settlement", async () => {
  const games = seedGames();
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  const { spinDeferred, calls } = deferSpinBridge();
  const spinPromise = spinToRandom(games, handlers, 2);
  await waitUntil(() => calls.some((c) => c.cmd === "spin_wheel"));
  assert.equal(state.spinInProgress, true);

  fireKey("ArrowRight");
  assert.equal(state.selected, 1, "safe arrow selection works while backend is pending");
  assert.equal(displayedDetailsGame()?.UniqueId, "g1");
  assert.match(titleText(), /Beta/);
  assert.equal(state.page, 0);
  assert.equal(state.visibleGames.length, 4);

  spinDeferred.resolve({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 1, "settlement must not overwrite user arrow selection");
  assert.equal(displayedDetailsGame()?.UniqueId, "g1");
  assert.match(titleText(), /Beta/);
  assert.equal(state.hoveredIndex, null);
  assert.equal(state.hoveredFranchise, null);
  assert.equal(document.getElementById("wheelSvg").style.transform, "rotate(0deg)");
  assert.equal(document.getElementById("wheelSvg").style.transition, "none");
  assert.equal(activeRafs.size, 0);
});

test("ArrowLeft during a delayed backend wraps selection and settlement preserves it", async () => {
  const games = seedGames();
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  const { spinDeferred } = deferSpinBridge();
  const spinPromise = spinToRandom(games, handlers, 2);
  await delay(0);
  assert.equal(state.spinInProgress, true);

  fireKey("ArrowLeft");
  assert.equal(state.selected, 3, "ArrowLeft wraps to the last game on the page");
  assert.equal(displayedDetailsGame()?.UniqueId, "g3");
  assert.match(titleText(), /Delta/);

  spinDeferred.resolve({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 3, "stale spin target 2 must not overwrite selection 3");
  assert.equal(displayedDetailsGame()?.UniqueId, "g3");
  assert.match(titleText(), /Delta/);
});

test("arrow selection during CSS animation is preserved and details stay synchronized", async () => {
  const games = seedGames();
  reducedMotion = false;
  const handlers = makeHandlers();
  renderWheel(handlers);
  const { spinDeferred, calls } = deferSpinBridge();
  const spinPromise = spinToRandom(games, handlers, 2);
  await delay(0);
  spinDeferred.resolve({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await waitUntil(() => activeRafs.size > 0);
  assert.equal(state.spinInProgress, true, "spin still animating");
  const wheelSvg = document.getElementById("wheelSvg");
  assert.match(wheelSvg.style.transform, /^rotate\(/);
  assert.match(wheelSvg.style.transition, /transform 0\.5s/);

  fireKey("ArrowRight");
  assert.equal(state.selected, 1);
  assert.equal(displayedDetailsGame()?.UniqueId, "g1");
  assert.match(titleText(), /Beta/);
  fireKey("ArrowLeft");
  assert.equal(state.selected, 0);
  assert.match(titleText(), /Alpha/);
  fireKey("ArrowRight");
  assert.equal(state.selected, 1);

  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 1, "animation settlement must preserve arrow-chosen game");
  assert.equal(displayedDetailsGame()?.UniqueId, "g1");
  assert.match(titleText(), /Beta/);
  assert.equal(wheelSvg.style.transform, "rotate(0deg)");
  assert.equal(wheelSvg.style.transition, "none");
  assert.equal(activeRafs.size, 0);
  assert.ok(calls.some((c) => c.cmd === "audio_loop_start" && c.args?.loopId === "wheel"));
  assert.ok(calls.some((c) => c.cmd === "audio_loop_fade_stop" && c.args?.loopId === "wheel"));
});

test("PageDown during pending and PageUp during animation are blocked without changing page or list", async () => {
  const games = seedTwelveGames();
  state.page = 1;
  state.selected = 0;
  reducedMotion = false;
  const handlers = makeHandlers();
  renderWheel(handlers);
  renderDetails(setPage);
  assert.match(document.getElementById("pageBtn").textContent, /Page 2\/2/);
  const pageKeys = currentPageGames().map((g) => g.UniqueId);
  assert.deepEqual(pageKeys, ["g8", "g9", "g10", "g11"]);
  const { spinDeferred } = deferSpinBridge();
  const spinPromise = spinToRandom(games.slice(8, 12), handlers, 2);
  await delay(0);
  assert.equal(state.spinInProgress, true);

  const pageDown = fireKey("PageDown");
  assert.equal(pageDown.defaultPrevented, true);
  assert.equal(state.page, 1, "PageDown blocked while backend pending");
  assert.equal(state.selected, 0);
  assert.deepEqual(currentPageGames().map((g) => g.UniqueId), pageKeys);

  spinDeferred.resolve({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await waitUntil(() => activeRafs.size > 0);
  assert.equal(state.spinInProgress, true);

  const pageUp = fireKey("PageUp");
  assert.equal(pageUp.defaultPrevented, true);
  assert.equal(state.page, 1, "PageUp blocked during CSS animation");
  assert.equal(state.selected, 0);
  assert.deepEqual(currentPageGames().map((g) => g.UniqueId), pageKeys);
  assert.match(document.getElementById("pageBtn").textContent, /Page 2\/2/);

  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.page, 1);
  assert.equal(state.selected, 2);
  assert.equal(displayedDetailsGame()?.UniqueId, "g10");
  assert.match(titleText(), /Kilo/);
});

test("Q/E and Tab collection cycling are blocked during spin without stale context changes", async () => {
  const games = seedGames();
  state.autoCollections = [
    { name: "All Games", items: games },
    { name: "Pinned", items: games.slice(0, 2) },
  ];
  state.collectionCursor = 0;
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  renderDetails(setPage);
  const keysBefore = state.visibleGames.map((g) => g.UniqueId);
  const { spinDeferred, calls } = deferSpinBridge();
  const spinPromise = spinToRandom(games, handlers, 2);
  await delay(0);
  assert.equal(state.spinInProgress, true);

  fireKey("q");
  fireKey("e");
  fireKey("Tab");
  fireKey("Tab", { shiftKey: true });
  assert.equal(state.collectionCursor, 0, "collection cursor unchanged");
  assert.equal(state.activeWheel.name, "Games", "active wheel unchanged");
  assert.equal(state.wheelItems.length, 4);
  assert.deepEqual(state.visibleGames.map((g) => g.UniqueId), keysBefore);
  assert.equal(state.page, 0);
  assert.equal(state.selected, 0);
  assert.equal(state.spinInProgress, true);
  assert.ok(!calls.some((c) => c.cmd === "load_sub_wheel"), "no sub-wheel backend call during spin");

  spinDeferred.resolve({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.collectionCursor, 0);
  assert.equal(state.selected, 2);
  assert.equal(displayedDetailsGame()?.UniqueId, "g2");
  assert.match(titleText(), /Gamma/);
});

test("C sorting, T timeline, W wrapped, and G gamble are blocked during spin", async () => {
  const games = seedGames();
  const reversed = [...games].reverse();
  state.visibleGames = reversed;
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  renderDetails(setPage);
  assert.match(titleText(), /Delta/);
  const { spinDeferred, calls } = deferSpinBridge();
  const spinPromise = spinToRandom(reversed, handlers, 1);
  await delay(0);
  assert.equal(state.spinInProgress, true);
  const descBefore = document.getElementById("gameDesc").textContent;

  fireKey("c");
  assert.equal(state.sortChronological, false, "sort toggle blocked");
  assert.equal(document.getElementById("gameDesc").textContent, descBefore);
  assert.ok(!document.getElementById("gameDesc").textContent.includes("Sorted by"));
  assert.deepEqual(state.visibleGames.map((g) => g.UniqueId), ["g3", "g2", "g1", "g0"]);

  fireKey("t");
  assert.equal(state.activeWheel.name, "Games");
  assert.equal(state.wheelHistory.length, 0);
  assert.equal(document.getElementById("centerHub").dataset.mode, "gamble");
  assert.doesNotMatch(titleText(), /Timeline/);

  fireKey("w");
  assert.equal(state.activeWheel.name, "Games");
  assert.equal(state.wheelHistory.length, 0);
  assert.ok(!calls.some((c) => c.cmd === "get_play_history"), "wrapped backend must not run during spin");
  assert.ok(!calls.some((c) => c.cmd === "get_imported_playtime"));

  fireKey("g");
  assert.equal(state.activeWheel.name, "Games");
  assert.equal(state.activeWheel.synthetic, undefined);
  assert.equal(state.wheelHistory.length, 0);
  assert.match(titleText(), /Delta/);
  assert.equal(state.page, 0);
  assert.equal(state.selected, 0);
  assert.equal(state.spinInProgress, true);

  spinDeferred.resolve({ targetSlice: 1, totalDurationSeconds: 0.5 });
  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 1);
  assert.equal(displayedDetailsGame()?.UniqueId, "g2");
  assert.match(titleText(), /Gamma/);
  assert.equal(state.sortChronological, false);
  assert.deepEqual(state.visibleGames.map((g) => g.UniqueId), ["g3", "g2", "g1", "g0"]);
});

test("wheel scroll and numeric selection are blocked during spin", async () => {
  const games = seedTwelveGames();
  state.autoCollections = [
    { name: "All Games", items: games },
    { name: "Pinned", items: games.slice(0, 3) },
  ];
  state.collectionCursor = 0;
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  renderDetails(setPage);
  const wheelSvg = document.getElementById("wheelSvg");
  const keysBefore = currentPageGames().map((g) => g.UniqueId);
  const allKeysBefore = state.visibleGames.map((g) => g.UniqueId);
  const { spinDeferred, calls } = deferSpinBridge();
  const spinPromise = spinToRandom(currentPageGames(), handlers, 2);
  await delay(0);
  assert.equal(state.spinInProgress, true);

  const wheelEv = wheelSvg.dispatch("wheel", { deltaY: 120, shiftKey: false });
  assert.equal(wheelEv.defaultPrevented, true);
  assert.equal(state.page, 0, "nextPage scroll blocked");
  assert.deepEqual(currentPageGames().map((g) => g.UniqueId), keysBefore);

  const shiftWheelEv = wheelSvg.dispatch("wheel", { deltaY: 120, shiftKey: true });
  assert.equal(shiftWheelEv.defaultPrevented, true);
  assert.equal(state.collectionCursor, 0, "shift-scroll collection cycle blocked");
  assert.equal(state.activeWheel.name, "Games");
  assert.deepEqual(state.visibleGames.map((g) => g.UniqueId), allKeysBefore);

  fireKey("1");
  fireKey("2");
  fireKey("9");
  assert.equal(state.selected, 0, "numeric selection blocked");
  assert.equal(state.page, 0);
  assert.deepEqual(state.visibleGames.map((g) => g.UniqueId), allKeysBefore);
  assert.ok(!calls.some((c) => c.cmd === "launch_game"), "numeric launch blocked");

  spinDeferred.resolve({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 2);
  assert.equal(displayedDetailsGame()?.UniqueId, "g2");
  assert.match(titleText(), /Gamma/);
});

test("search results completing during spin are dropped and slash is blocked while spinning", async () => {
  const games = seedGames();
  state.features = { hotkey_search: true };
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  const searchDeferred = deferred();
  const searchCalls = [];
  const { spinDeferred } = deferSpinBridge((cmd, args) => {
    if (cmd === "search_games") {
      searchCalls.push(args);
      return searchDeferred.promise;
    }
    return undefined;
  });
  promptResult = "Beta";
  const promptBefore = promptCalls;
  fireKey("/");
  assert.equal(promptCalls, promptBefore + 1);
  await waitUntil(() => searchCalls.length === 1);
  assert.equal(searchCalls[0].query, "Beta");

  const spinPromise = spinToRandom(games, handlers, 2);
  await delay(0);
  assert.equal(state.spinInProgress, true);
  const promptMid = promptCalls;
  fireKey("/");
  assert.equal(promptCalls, promptMid, "slash search is ignored while spinning");
  assert.equal(searchCalls.length, 1);

  searchDeferred.resolve([games[2], games[3]]);
  await delay(10);
  assert.deepEqual(state.visibleGames.map((g) => g.UniqueId), ["g0", "g1", "g2", "g3"],
    "stale search completion must not replace the wheel list during spin");
  assert.equal(state.page, 0);
  assert.equal(state.selected, 0);
  assert.equal(state.spinInProgress, true, "search completion must not clear the spin lock");

  spinDeferred.resolve({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 2);
  assert.equal(displayedDetailsGame()?.UniqueId, "g2");
  assert.match(titleText(), /Gamma/);
  assert.deepEqual(state.visibleGames.map((g) => g.UniqueId), ["g0", "g1", "g2", "g3"]);
});

test("out-of-range target after simulated context change is never committed", async () => {
  const games = seedGames();
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  renderDetails(setPage);
  const wheelSvg = document.getElementById("wheelSvg");
  const { spinDeferred, calls } = deferSpinBridge();
  const spinPromise = spinToRandom(games, handlers, 3);
  await delay(0);
  assert.equal(state.spinInProgress, true);

  state.visibleGames = [games[2], games[3]];
  spinDeferred.resolve({ targetSlice: 3, totalDurationSeconds: 0.5 });
  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.notEqual(state.selected, 3, "invalid target index must never be assigned");
  assert.ok(state.selected >= 0 && state.selected < 2, "selected stays in range for new list");
  assert.equal(state.page, 0);
  assert.equal(displayedDetailsGame()?.UniqueId, "g2");
  assert.match(titleText(), /Gamma/);
  assert.equal(wheelSvg.style.transform, "rotate(0deg)");
  assert.equal(wheelSvg.style.transition, "none");
  assert.equal(wheelSvg.querySelectorAll("defs [data-slice-clip]").length, 0);
  assert.equal(document.getElementById("wheelSlices").querySelectorAll(".slice-group").length, 2);
  assert.equal(activeRafs.size, 0);
  assert.ok(!calls.some((c) => c.cmd === "audio_loop_start"));

  // Same-size reorder: target identity moved to another index; stale target must not commit.
  const games2 = seedGames();
  const handlers2 = makeHandlers();
  renderWheel(handlers2);
  renderDetails(setPage);
  assert.match(titleText(), /Alpha/);
  const second = deferSpinBridge();
  const spin2 = spinToRandom(games2, handlers2, 1);
  await delay(0);
  assert.equal(state.spinInProgress, true);
  state.visibleGames = [games2[1], games2[2], games2[3], games2[0]];
  second.spinDeferred.resolve({ targetSlice: 1, totalDurationSeconds: 0.5 });
  await spin2;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 0, "spin must not commit stale index 1 from reordered list");
  assert.equal(displayedDetailsGame()?.UniqueId, "g1", "details follow the current list at the existing selection");
  assert.match(titleText(), /Beta/);
  assert.equal(document.getElementById("wheelSvg").style.transform, "rotate(0deg)");
  assert.equal(activeRafs.size, 0);
});

test("backend rejection recovers and a later spin succeeds cleanly", async () => {
  const games = seedGames();
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  let spinCalls = 0;
  bridgeInvoke = (cmd) => {
    if (cmd === "spin_wheel") {
      spinCalls += 1;
      if (spinCalls === 1) return Promise.reject(new Error("ipc down"));
      return Promise.resolve({ targetSlice: 3, totalDurationSeconds: 0.5 });
    }
    return Promise.resolve(defaultBridge(cmd));
  };
  await spinToRandom(games, handlers, 1);
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 1);
  assert.equal(document.getElementById("wheelSvg").style.transform, "rotate(0deg)");
  assert.equal(activeRafs.size, 0);

  await spinToRandom(games, handlers, 3);
  assert.equal(spinCalls, 2);
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 3);
  assert.equal(displayedDetailsGame()?.UniqueId, "g3");
  assert.match(titleText(), /Delta/);
  assert.equal(document.getElementById("wheelSvg").style.transform, "rotate(0deg)");
  assert.equal(activeRafs.size, 0);
});

test("rapid double spin requests are ignored while one is pending", async () => {
  const games = seedGames();
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  const { spinDeferred, calls } = deferSpinBridge();
  const first = spinToRandom(games, handlers, 2);
  const second = spinToRandom(games, handlers, 0);
  await second;
  await delay(0);
  assert.equal(calls.filter((c) => c.cmd === "spin_wheel").length, 1, "second spin request ignored");
  assert.equal(state.spinInProgress, true);

  fireKey("s");
  fireKey(" ");
  await delay(10);
  assert.equal(calls.filter((c) => c.cmd === "spin_wheel").length, 1);
  assert.equal(state.spinInProgress, true);

  spinDeferred.resolve({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await first;
  await second;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 2);
  assert.equal(displayedDetailsGame()?.UniqueId, "g2");
});

test("library rescan replacement during pending spin cancels cleanly and never commits old target", async () => {
  const games = seedGames();
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  const slicesEl = document.getElementById("wheelSlices");
  const sliceGroups = () => slicesEl.querySelectorAll(".slice-group");
  const franchiseGroups = () => slicesEl.children.filter((c) => c.classList.contains("franchise-popout"));
  sliceGroups()[0].dispatch("mouseenter");
  assert.equal(state.hoveredIndex, 0);
  franchiseGroups()[0].dispatch("mouseenter");
  assert.equal(state.hoveredFranchise?.child?.UniqueId, "g0_dlc");

  const { spinDeferred, calls } = deferSpinBridge();
  const spinPromise = spinToRandom(games, handlers, 3);
  await delay(0);
  assert.equal(state.spinInProgress, true);
  assert.equal(state.hoveredIndex, 0, "pre-spin hover is preserved while pending");
  assert.equal(state.hoveredFranchise?.child?.UniqueId, "g0_dlc");

  const newGames = [
    { UniqueId: "n0", Name: "Zeta", LaunchTarget: "C:\\Games\\zeta.exe" },
    { UniqueId: "n1", Name: "Omega", LaunchTarget: "C:\\Games\\omega.exe" },
  ];
  // Pre-seeded icons avoid the icon-loader's coalesced RAF render, keeping
  // activeRafs a strict spin-animation signal in this harness.
  state.iconCache["c:\\games\\zeta.exe"] = "data:image/png;base64,AA==";
  state.iconCache["c:\\games\\omega.exe"] = "data:image/png;base64,AA==";
  navigation.applyScannedGames(newGames, handlers, "");
  assert.equal(state.spinInProgress, false, "library replacement cancels spin synchronously");
  assert.equal(state.hoveredIndex, null);
  assert.equal(state.hoveredFranchise, null);
  assert.equal(document.getElementById("wheelSvg").style.transform, "rotate(0deg)");
  assert.deepEqual(state.visibleGames.map((g) => g.UniqueId).sort(), ["n0", "n1"]);
  assert.deepEqual(state.games.map((g) => g.UniqueId).sort(), ["n0", "n1"]);
  assert.equal(state.activeWheel.items, state.games);
  assert.ok(!calls.some((c) => c.cmd === "audio_loop_start"), "pending spin never started audio");

  spinDeferred.resolve({ targetSlice: 3, totalDurationSeconds: 0.5 });
  await spinPromise;
  await delay(10);
  assert.equal(state.spinInProgress, false);
  assert.deepEqual(state.visibleGames.map((g) => g.UniqueId).sort(), ["n0", "n1"],
    "old backend completion cannot restore old list or target");
  assert.ok(state.selected >= 0 && state.selected < state.visibleGames.length);
  assert.equal(activeRafs.size, 0);
  assert.equal(document.getElementById("wheelSvg").style.transform, "rotate(0deg)");
  assert.equal(spinContext.cancelSpinForContextChange("again"), false, "cancellation is idempotent");
});

test("async openWrapped resolving mid-animation cancels spin cleanly before entering Wrapped", async () => {
  const games = seedGames();
  reducedMotion = false;
  const handlers = makeHandlers();
  renderWheel(handlers);
  renderDetails(setPage);
  const historyDeferred = deferred();
  const playtimeDeferred = deferred();
  const spinDeferred = deferred();
  const calls = [];
  bridgeInvoke = (cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "get_play_history") return historyDeferred.promise;
    if (cmd === "get_imported_playtime") return playtimeDeferred.promise;
    if (cmd === "spin_wheel") return spinDeferred.promise;
    return Promise.resolve(defaultBridge(cmd));
  };

  const wheelSvg = document.getElementById("wheelSvg");
  const slicesEl = document.getElementById("wheelSlices");
  const sliceGroups = () => slicesEl.querySelectorAll(".slice-group");
  const franchiseGroups = () => slicesEl.children.filter((c) => c.classList.contains("franchise-popout"));
  sliceGroups()[0].dispatch("mouseenter");
  franchiseGroups()[0].dispatch("mouseenter");
  assert.equal(state.hoveredIndex, 0);
  assert.equal(state.hoveredFranchise?.child?.UniqueId, "g0_dlc");

  const wrappedPromise = navigation.openWrapped();
  await waitUntil(() => calls.filter((c) => c.cmd === "get_play_history").length === 1);
  const spinPromise = spinToRandom(games, handlers, 2);
  await waitUntil(() => calls.some((c) => c.cmd === "spin_wheel"));
  assert.equal(state.spinInProgress, true);
  assert.equal(state.hoveredIndex, 0, "pre-spin hover preserved while pending");
  assert.equal(state.hoveredFranchise?.child?.UniqueId, "g0_dlc");

  spinDeferred.resolve({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await waitUntil(() => activeRafs.size > 0);
  assert.equal(state.spinInProgress, true, "still animating before wrapped resolves");
  assert.ok(calls.some((c) => c.cmd === "audio_loop_start"));

  historyDeferred.resolve({});
  playtimeDeferred.resolve({ Alpha: 120 });
  await wrappedPromise;
  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.activeWheel.name, "Gaming Wrapped");
  assert.equal(state.activeWheel.synthetic, true);
  assert.equal(state.activeWheel.center, "back");
  assert.equal(state.wheelHistory.length, 1);
  assert.match(titleText(), /Gaming Wrapped/);
  assert.ok(state.visibleGames.length >= 1);
  assert.ok(state.selected >= 0 && state.selected < state.visibleGames.length);
  assert.equal(state.hoveredIndex, null);
  assert.equal(state.hoveredFranchise, null);
  assert.equal(wheelSvg.style.transform, "rotate(0deg)");
  assert.equal(wheelSvg.style.transition, "none");
  assert.equal(activeRafs.size, 0);
  const stops = calls.filter((c) => c.cmd === "audio_loop_stop" && c.args?.fade === false);
  assert.ok(stops.length >= 1, "mid-animation cancellation stops the spin loop immediately");
});

test("gamepad page and launch edges are blocked during spin", async () => {
  seedTwelveGames();
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  renderDetails(setPage);
  const { spinDeferred, calls } = deferSpinBridge((cmd) => {
    if (cmd === "poll_gamepad") return Promise.resolve(0x1000 | 0x2000);
    return undefined;
  });
  const spinPromise = spinToRandom(currentPageGames(), handlers, 2);
  await delay(0);
  assert.equal(state.spinInProgress, true);

  state.features.xinput = true;
  state.lastGamepadButtons = 0;
  await pollGamepad();
  assert.equal(state.page, 0, "gamepad Page edge blocked during spin");
  assert.equal(state.selected, 0);
  assert.equal(state.lastGamepadButtons, 0x3000);
  assert.ok(!calls.some((c) => c.cmd === "launch_game"), "gamepad launch blocked during spin");
  assert.equal(state.spinInProgress, true);

  spinDeferred.resolve({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 2);
  assert.equal(displayedDetailsGame()?.UniqueId, "g2");
});

test("Escape, Backspace, Enter, V, and wheel buttons are blocked during spin", async () => {
  const games = seedGames();
  reducedMotion = true;
  const handlers = makeHandlers();
  renderWheel(handlers);
  renderDetails(setPage);
  state.wheelHistory.push({
    activeWheel: { name: "Previous", source: "", center: "close", items: games },
    collectionBase: state.collectionBase,
    wheelItems: games,
    autoCollections: [],
    collectionCursor: 0,
    sortChronological: false,
  });
  const { spinDeferred, calls } = deferSpinBridge();
  const spinPromise = spinToRandom(games, handlers, 2);
  await delay(0);
  assert.equal(state.spinInProgress, true);

  fireKey("Escape");
  fireKey("Backspace");
  fireKey("Enter");
  fireKey("v");
  document.getElementById("centerHub").dispatch("click");
  document.getElementById("playBtn").dispatch("click");
  document.getElementById("rescanBtn").dispatch("click");
  document.getElementById("spinBtn").dispatch("click");
  await delay(10);

  assert.equal(state.wheelHistory.length, 1, "Escape/Backspace must not pop wheel history");
  assert.equal(state.activeWheel.name, "Games");
  assert.equal(state.currentTab, "launcher");
  assert.ok(!calls.some((c) => c.cmd === "window_control"), "no close/minimize during spin");
  assert.ok(!calls.some((c) => c.cmd === "launch_game"), "no launch during spin");
  assert.ok(!calls.some((c) => c.cmd === "discover_games"), "rescan blocked during spin");
  assert.ok(!calls.some((c) => c.cmd === "start_voice_recognition"), "voice shortcut blocked during spin");
  assert.equal(calls.filter((c) => c.cmd === "spin_wheel").length, 1, "spin button blocked during spin");
  assert.equal(state.spinInProgress, true);
  assert.equal(state.selected, 0);
  assert.equal(state.page, 0);

  spinDeferred.resolve({ targetSlice: 2, totalDurationSeconds: 0.5 });
  await spinPromise;
  assert.equal(state.spinInProgress, false);
  assert.equal(state.selected, 2);
  assert.equal(displayedDetailsGame()?.UniqueId, "g2");
});
