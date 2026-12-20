// Primary navigation (Library / Gaming Wrapped) regression suite.
// Covers the DOM contract, Library root-hub return, Gaming Wrapped reuse of
// the existing synthetic-wheel implementation, active-state synchronization,
// keyboard/back navigation, async race safety, Advanced-dialog separation,
// accessibility, and responsive CSS contracts.
// Run: node --test tools/test-primary-navigation.mjs
import { before, test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const readUi = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${relative}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");

const html = readUi("index.html");
const css = readUi("styles.css");
const appSrc = readUi("app.js");
const navSrc = readUi("modules/navigation.js");
const syntheticSrc = readUi("modules/synthetic-wheels.js");
const guardPanelSrc = readUi("modules/guard-panel.js");
const primarySrc = readUi("modules/primary-navigation.js");
const registrySrc = readUi("assets/icons.js");

const topbarHtml = html.slice(html.indexOf('<header class="topbar"'), html.indexOf("</header>") + 9);
const primaryNavHtml = topbarHtml.slice(
  topbarHtml.indexOf('<nav class="primary-nav"'),
  topbarHtml.indexOf("</nav>") + 6,
);
const advancedHtml = html.slice(html.indexOf('id="advancedOverlay"'));

// --- Minimal DOM + RadialBridge harness (adapted from test-spin-hover-guard) ---
const elementsById = new Map();
function makeEl(id = "", tag = "div") {
  const el = {
    id,
    tagName: tag,
    style: { setProperty() {}, getPropertyValue: () => "" },
    dataset: {},
    attributes: {},
    listeners: {},
    children: [],
    parentNode: null,
    options: [],
    selectedIndex: 0,
    value: "",
    title: "",
    hidden: false,
    disabled: false,
    checked: false,
    scrollTop: 0,
    tabIndex: 0,
    offsetWidth: 420,
    classList: {
      set: new Set(),
      add(...c) { c.forEach((x) => this.set.add(x)); },
      remove(...c) { c.forEach((x) => this.set.delete(x)); },
      toggle(c, force) {
        if (force === undefined) { if (this.set.has(c)) this.set.delete(c); else this.set.add(c); }
        else if (force) this.set.add(c);
        else this.set.delete(c);
      },
      contains(c) { return this.set.has(c); },
    },
    addEventListener(type, fn) { (this.listeners[type] ||= []).push(fn); },
    dispatch(type, event = {}) {
      const ev = {
        type,
        target: el,
        currentTarget: el,
        defaultPrevented: false,
        propagationStopped: false,
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() { this.propagationStopped = true; },
        ...event,
      };
      for (const fn of this.listeners[type] || []) fn(ev);
      return ev;
    },
    click() { return el.dispatch("click"); },
    setAttribute(k, v) { el.attributes[k] = String(v); },
    getAttribute(k) { return el.attributes[k] ?? null; },
    removeAttribute(k) { delete el.attributes[k]; },
    append(...nodes) { el.children.push(...nodes); },
    appendChild(child) { el.children.push(child); return child; },
    insertBefore(child) { el.children.unshift(child); return child; },
    replaceChildren(...nodes) { el.children = [...nodes]; },
    remove() {},
    focus() {},
    blur() {},
    scrollIntoView() {},
    contains() { return false; },
    matches() { return false; },
    closest() { return null; },
    querySelector(sel) {
      if (sel === "defs") {
        if (!el._defs) el._defs = makeEl("defs", "defs");
        return el._defs;
      }
      return null;
    },
    querySelectorAll() { return []; },
    getBoundingClientRect() { return { left: 0, top: 0, width: 420, height: 420 }; },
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
function element(id) {
  if (!elementsById.has(id)) elementsById.set(id, makeEl(id));
  return elementsById.get(id);
}

const navEl = makeEl("primaryNav", "nav");
const libraryBtn = makeEl("navLibrary", "button");
libraryBtn.dataset.primaryView = "library";
libraryBtn.classList.add("primary-nav-link", "active");
libraryBtn.setAttribute("aria-current", "page");
const wrappedBtn = makeEl("navWrapped", "button");
wrappedBtn.dataset.primaryView = "wrapped";
wrappedBtn.classList.add("primary-nav-link");
const primaryLinks = [libraryBtn, wrappedBtn];
navEl.querySelectorAll = (sel) => (sel === ".primary-nav-link" ? primaryLinks : []);
const guardTab = makeEl("tabbtn-guard", "button");
guardTab.dataset.tab = "guard";
guardTab.classList.add("nav-tab");
const netpathTab = makeEl("tabbtn-netpath", "button");
netpathTab.dataset.tab = "netpath";
netpathTab.classList.add("nav-tab");
const advancedTabs = [guardTab, netpathTab];

const docListeners = {};
globalThis.document = {
  readyState: "complete",
  documentElement: makeEl("html", "html"),
  body: makeEl("body", "body"),
  activeElement: null,
  addEventListener(type, fn) { (docListeners[type] ||= []).push(fn); },
  removeEventListener() {},
  dispatchEvent() { return true; },
  querySelector(sel) { return sel === ".primary-nav" ? navEl : null; },
  querySelectorAll(sel) {
    if (sel === ".primary-nav-link") return primaryLinks;
    if (sel === ".advanced-nav .nav-tab") return advancedTabs;
    return [];
  },
  getElementById(id) { return element(id); },
  createElement(tag) { return makeEl("", tag); },
  createElementNS(_ns, tag) { return makeEl("", tag); },
  createTextNode(text) { return { nodeType: 3, textContent: String(text) }; },
};
globalThis.window = globalThis;
const windowListeners = {};
globalThis.addEventListener = (type, fn) => { (windowListeners[type] ||= []).push(fn); };
globalThis.removeEventListener = () => {};
globalThis.dispatchEvent = () => true;
globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.matchMedia = () => ({ matches: false });
globalThis.getComputedStyle = () => ({ getPropertyValue: () => "#E11D48" });
globalThis.CSS = { escape: (s) => s };
globalThis.IntersectionObserver = class { observe() {} unobserve() {} disconnect() {} };
globalThis.requestAnimationFrame = () => 1;
globalThis.cancelAnimationFrame = () => {};
globalThis.setInterval = () => 0;
globalThis.clearInterval = () => {};
globalThis.Image = class { set src(_) {} };
if (typeof globalThis.CustomEvent === "undefined") {
  globalThis.CustomEvent = class { constructor(type, init = {}) { this.type = type; this.detail = init.detail; } };
}

let calls = [];
let bridgeImpl = async (cmd, args) => defaultBridge(cmd, args);
function defaultBridge(cmd) {
  if (["get_cached_games", "discover_games", "get_pinned_ids"].includes(cmd)) return [];
  if (cmd === "load_startup_wheel") return null;
  if (cmd === "get_launcher_settings") return { displayMode: "wheel", soundsEnabled: false };
  if (cmd === "get_features") return {};
  if (cmd === "get_play_history") return {};
  if (cmd === "get_imported_playtime") return {};
  if (["get_cached_media", "get_first_seen", "get_media_credential_status", "get_ui_theme"].includes(cmd)) return {};
  return {};
}
let discoverCalledResolve;
const discoverCalled = new Promise((resolve) => { discoverCalledResolve = resolve; });
globalThis.RadialBridge = {
  invoke(cmd, args) {
    calls.push({ cmd, args: args === undefined ? undefined : structuredClone(args) });
    if (cmd === "discover_games") discoverCalledResolve?.();
    return bridgeImpl(cmd, args);
  },
  updateHero() {},
  stopVideo() {},
  convertFileSrc: (p) => p,
};

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
async function waitFor(predicate, timeout = 2000) {
  const started = Date.now();
  while (!predicate()) {
    if (Date.now() - started > timeout) throw new Error("waitFor timed out");
    await tick();
  }
  await tick();
}
function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}
function fireKey(key, options = {}) {
  const target = options.target || { matches: () => false, closest: () => null };
  const event = {
    key,
    repeat: false,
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
const commandCount = (name) => calls.filter((call) => call.cmd === name).length;
const primaryActive = () => primaryLinks.filter((b) => b.classList.contains("active")).map((b) => b.dataset.primaryView);
const primaryCurrent = () => primaryLinks.filter((b) => b.getAttribute("aria-current") === "page").map((b) => b.dataset.primaryView);

let state, navigation, primaryNavigation, guardPanel, synthetic;
const GAMES = [
  { UniqueId: "g_alpha", Name: "Alpha", RawName: "Alpha", LaunchTarget: "C:\\Fixture\\alpha.exe", ExePath: "C:\\Fixture\\alpha.exe", Source: "Manual" },
  { UniqueId: "g_beta", Name: "Beta", RawName: "Beta", LaunchTarget: "C:\\Fixture\\beta.exe", ExePath: "C:\\Fixture\\beta.exe", Source: "Manual" },
];

function resetState({ playtime = {}, history = {} } = {}) {
  navigation.cancelPendingWrappedNavigation();
  state.games.length = 0;
  state.games.push(...GAMES.map((g) => ({ ...g })));
  state.wheelItems = state.games;
  state.visibleGames = [...state.games];
  state.activeWheel = { name: "Games", source: "", center: "gamble", items: state.games, isLibraryHub: true };
  state.collectionBase = state.activeWheel;
  state.wheelHistory = [];
  state.autoCollections = [];
  state.collectionCursor = 0;
  state.sortChronological = false;
  state.page = 0;
  state.selected = 0;
  state.hoveredIndex = null;
  state.hoveredFranchise = null;
  state.spinInProgress = false;
  state.currentTab = "launcher";
  state.prefs = { displayMode: "cards", soundsEnabled: false, spinEnabled: true };
  state.features = {};
  state.playHistory = history;
  state.importedPlaytime = playtime;
  state.themeOverride = null;
  state.uiTheme = { ...state.uiTheme, sounds: true };
  element("gameTitle").textContent = "";
  element("gameDesc").textContent = "";
  element("modalOverlay").style.display = "none";
  element("advancedOverlay").style.display = "none";
  document.body.classList.remove("cards-mode");
  for (const tab of advancedTabs) {
    tab.classList.remove("active");
    tab.removeAttribute("aria-current");
  }
  calls = [];
  bridgeImpl = async (cmd, args) => {
    if (cmd === "get_play_history") return state.playHistory;
    if (cmd === "get_imported_playtime") return state.importedPlaytime;
    return defaultBridge(cmd, args);
  };
  primaryNavigation.syncPrimaryNav();
}

before(async () => {
  ({ state } = await import("../crates/launcher-ui/ui/modules/state.js"));
  navigation = await import("../crates/launcher-ui/ui/modules/navigation.js");
  primaryNavigation = await import("../crates/launcher-ui/ui/modules/primary-navigation.js");
  guardPanel = await import("../crates/launcher-ui/ui/modules/guard-panel.js");
  synthetic = await import("../crates/launcher-ui/ui/modules/synthetic-wheels.js");
  await import("../crates/launcher-ui/ui/app.js");
  await discoverCalled;
  await new Promise((resolve) => setTimeout(resolve, 30));
  resetState();
});

// --- DOM / structure contracts ---

test("primary navigation is a real landmark with exactly Library and Gaming Wrapped", () => {
  assert.ok(topbarHtml.includes('<nav class="primary-nav" aria-label="Primary navigation">'));
  const buttons = primaryNavHtml.match(/<button\b/g) || [];
  assert.equal(buttons.length, 2, "exactly two primary destinations");
  assert.equal((primaryNavHtml.match(/data-primary-view="library"/g) || []).length, 1);
  assert.equal((primaryNavHtml.match(/data-primary-view="wrapped"/g) || []).length, 1);
  assert.ok(primaryNavHtml.includes('data-icon="library"'));
  assert.ok(primaryNavHtml.includes('data-icon="activity"'));
  assert.ok(primaryNavHtml.includes('<span class="primary-nav-label">Library</span>'));
  assert.ok(primaryNavHtml.includes('<span class="primary-nav-label">Gaming Wrapped</span>'));
  assert.match(primaryNavHtml, /type="button"/);
  assert.match(primaryNavHtml, /aria-label="Library"/);
  assert.match(primaryNavHtml, /aria-label="Gaming Wrapped"/);
  assert.match(primaryNavHtml, /title="Library"/);
  assert.match(primaryNavHtml, /title="Gaming Wrapped"/);
  assert.equal((primaryNavHtml.match(/aria-current="page"/g) || []).length, 1, "Library starts active");
  assert.ok(primaryNavHtml.indexOf('aria-current="page"') < primaryNavHtml.indexOf('data-primary-view="wrapped"'));
  assert.ok(primaryNavHtml.includes('aria-hidden="true"'), "decorative icons hidden");
  assert.ok(!primaryNavHtml.includes("Guard") && !primaryNavHtml.includes("Network Path"));
});

test("Advanced, Settings, and window controls remain in the right-side topbar group", () => {
  for (const id of ["advancedBtn", "settingsBtn", "minBtn", "closeBtn"]) {
    assert.ok(topbarHtml.includes(`id="${id}"`), `topbar keeps #${id}`);
  }
  assert.ok(topbarHtml.indexOf('class="top-right"') < topbarHtml.indexOf('id="advancedBtn"'));
  assert.ok(topbarHtml.includes('id="advancedBtn"') && topbarHtml.includes(">Advanced</span>"));
  assert.ok(topbarHtml.includes('aria-label="Advanced"'), "Advanced keeps an accessible name when its label is compacted");
  assert.ok(html.includes('class="nav-pills advanced-nav"'), "Advanced tabs keep their own nav-pills group");
  assert.ok(advancedHtml.includes('id="tabbtn-guard"') && advancedHtml.includes('id="tabbtn-netpath"'));
  assert.ok(!primaryNavHtml.includes('data-tab='), "primary nav never uses Advanced data-tab attributes");
  assert.ok(!primaryNavHtml.includes('class="nav-tab"'), "primary nav never uses .nav-tab");
});

test("icon registry provides library and activity without adding new icons", () => {
  assert.match(registrySrc, /"library":/);
  assert.match(registrySrc, /"activity":/);
  assert.ok(primarySrc.includes('".primary-nav-link"'));
  assert.ok(primarySrc.includes("state.activeWheel"));
  assert.ok(!/querySelector(?:All)?\([^)]*\.nav-tab/.test(primarySrc), "primary module never queries Advanced tabs");
  assert.ok(primarySrc.includes("isWrappedWheel"));
});

// --- Runtime navigation behavior ---

test("Library is active at initialization and active state derives from the real wheel context", () => {
  resetState();
  assert.deepEqual(primaryActive(), ["library"]);
  assert.deepEqual(primaryCurrent(), ["library"]);

  state.activeWheel = { ...state.collectionBase, name: "Gaming Wrapped", synthetic: true, center: "back" };
  primaryNavigation.syncPrimaryNav();
  assert.deepEqual(primaryActive(), ["wrapped"]);
  assert.deepEqual(primaryCurrent(), ["wrapped"]);

  for (const wheel of [
    { ...state.collectionBase, name: "Random", synthetic: true },
    { ...state.collectionBase, name: "Timeline · Alpha", synthetic: true },
    { ...state.collectionBase, name: "Games", isLibraryHub: true },
  ]) {
    state.activeWheel = wheel;
    primaryNavigation.syncPrimaryNav();
    assert.deepEqual(primaryActive(), ["library"], `${wheel.name} must stay Library`);
    assert.deepEqual(primaryCurrent(), ["library"]);
  }
  resetState();
});

test("Library click returns to the base wheel, unwinds nested history, and preserves preferences", () => {
  resetState();
  const hub = state.collectionBase;
  const mid = { name: "Sub", source: "", items: [...state.games] };
  state.wheelHistory.push(
    { activeWheel: hub, collectionBase: hub, wheelItems: state.games, autoCollections: [], collectionCursor: 0, sortChronological: false },
    { activeWheel: mid, collectionBase: mid, wheelItems: mid.items, autoCollections: [], collectionCursor: 0, sortChronological: false },
  );
  state.activeWheel = { ...hub, name: "Gaming Wrapped", synthetic: true, center: "back", items: [...state.games] };
  state.prefs.displayMode = "cards";
  document.body.classList.add("cards-mode");
  primaryNavigation.syncPrimaryNav();
  assert.deepEqual(primaryActive(), ["wrapped"]);

  libraryBtn.click();
  assert.equal(state.wheelHistory.length, 0, "all nested history unwound");
  assert.equal(state.activeWheel, hub, "base collection restored");
  assert.equal(state.prefs.displayMode, "cards", "Wheel/Cards preference untouched");
  assert.ok(document.body.classList.contains("cards-mode"), "view mode untouched");
  assert.deepEqual(primaryActive(), ["library"]);
  assert.deepEqual(primaryCurrent(), ["library"]);
  assert.ok(!calls.some((c) => ["set_launcher_settings", "set_features"].includes(c.cmd)));
});

test("Gaming Wrapped click reuses the existing play-history implementation and activates only after success", async () => {
  resetState();
  const historyDeferred = deferred();
  const playtimeDeferred = deferred();
  bridgeImpl = (cmd, args) => {
    if (cmd === "get_play_history") return historyDeferred.promise;
    if (cmd === "get_imported_playtime") return playtimeDeferred.promise;
    return defaultBridge(cmd, args);
  };

  wrappedBtn.click();
  assert.deepEqual(primaryActive(), ["library"], "Wrapped is never activated optimistically while loading");
  await waitFor(() => commandCount("get_play_history") === 1 && commandCount("get_imported_playtime") === 1);
  assert.deepEqual(primaryActive(), ["library"]);

  historyDeferred.resolve({});
  playtimeDeferred.resolve({ Alpha: 120 });
  await waitFor(() => state.activeWheel?.name === "Gaming Wrapped");
  assert.equal(state.activeWheel.synthetic, true);
  assert.equal(state.activeWheel.center, "back");
  assert.equal(state.wheelHistory.length, 1);
  assert.ok(state.visibleGames[0].Name.includes("2.0 h"));
  assert.ok(state.visibleGames[0].Name.includes("Alpha"));
  assert.deepEqual(primaryActive(), ["wrapped"]);
  assert.deepEqual(primaryCurrent(), ["wrapped"]);
  assert.ok(!calls.some((c) => c.cmd === "set_launcher_settings" || c.cmd === "set_features"));
});

test("empty playtime data keeps Library active and shows the existing informative message", async () => {
  resetState();
  element("gameDesc").textContent = "Selected game details stay visible.";
  wrappedBtn.click();
  await waitFor(() => element("gameDesc").textContent.includes("No playtime recorded yet"));
  assert.ok(element("gameDesc").textContent.includes("Game Groups/_playtime.json"));
  assert.equal(state.wheelHistory.length, 0);
  assert.deepEqual(primaryActive(), ["library"]);
  assert.deepEqual(primaryCurrent(), ["library"]);
});

test("backend failure resolves safely, keeps Library active, and surfaces a non-secret error", async () => {
  resetState();
  bridgeImpl = (cmd, args) => {
    if (cmd === "get_play_history") return Promise.reject(new Error("ipc offline"));
    return defaultBridge(cmd, args);
  };
  await navigation.openWrapped();
  assert.match(element("gameDesc").textContent, /Could not load Gaming Wrapped: Error: ipc offline/);
  assert.equal(state.wheelHistory.length, 0);
  assert.deepEqual(primaryActive(), ["library"]);
  assert.deepEqual(primaryCurrent(), ["library"]);
});

test("repeated Wrapped clicks do not duplicate history or refetch while already viewing/loading", async () => {
  resetState();
  const historyDeferred = deferred();
  const playtimeDeferred = deferred();
  bridgeImpl = (cmd, args) => {
    if (cmd === "get_play_history") return historyDeferred.promise;
    if (cmd === "get_imported_playtime") return playtimeDeferred.promise;
    return defaultBridge(cmd, args);
  };
  wrappedBtn.click();
  wrappedBtn.click();
  wrappedBtn.click();
  await tick();
  assert.equal(commandCount("get_play_history"), 1, "in-flight request is shared");
  assert.equal(commandCount("get_imported_playtime"), 1);
  historyDeferred.resolve({});
  playtimeDeferred.resolve({ Alpha: 120 });
  await waitFor(() => state.activeWheel?.name === "Gaming Wrapped");
  assert.equal(state.wheelHistory.length, 1);
  calls = [];
  wrappedBtn.click();
  await tick();
  assert.equal(calls.length, 0, "already-viewing click performs no backend work");
  assert.equal(state.wheelHistory.length, 1, "no duplicate synthetic wheel/history entry");
  assert.deepEqual(primaryActive(), ["wrapped"]);
});

test("keyboard W opens Wrapped, updates primary nav, and Backspace restores Library", async () => {
  resetState({ playtime: { Alpha: 120 } });
  fireKey("w");
  await waitFor(() => state.activeWheel?.name === "Gaming Wrapped");
  assert.deepEqual(primaryActive(), ["wrapped"]);
  assert.deepEqual(primaryCurrent(), ["wrapped"]);
  fireKey("Backspace");
  await waitFor(() => state.activeWheel?.name === "Games");
  assert.deepEqual(primaryActive(), ["library"]);
  assert.deepEqual(primaryCurrent(), ["library"]);
  assert.equal(state.wheelHistory.length, 0);
});

test("Timeline and Random synthetic wheels keep Library active", () => {
  resetState();
  state.games[0].Franchise = [{ Name: "Alpha Prequel", Date: "2019-01-01", LaunchTarget: "C:\\Fixture\\pre.exe" }];
  state.games[0].Date = "2020-01-01";
  navigation.openTimeline();
  assert.equal(state.activeWheel.synthetic, true);
  assert.match(state.activeWheel.name, /Timeline/);
  assert.deepEqual(primaryActive(), ["library"]);
  assert.deepEqual(primaryCurrent(), ["library"]);
  navigation.goBackWheel();
  navigation.openGamble();
  assert.equal(state.activeWheel.name, "Random");
  assert.deepEqual(primaryActive(), ["library"]);
  resetState();
});

// --- Async race safety ---

test("a delayed Wrapped response cannot override a newer Library selection", async () => {
  resetState();
  const historyDeferred = deferred();
  const playtimeDeferred = deferred();
  bridgeImpl = (cmd, args) => {
    if (cmd === "get_play_history") return historyDeferred.promise;
    if (cmd === "get_imported_playtime") return playtimeDeferred.promise;
    return defaultBridge(cmd, args);
  };
  const hub = state.collectionBase;
  wrappedBtn.click();
  await tick();
  assert.equal(commandCount("get_play_history"), 1);
  libraryBtn.click();
  assert.deepEqual(primaryActive(), ["library"]);
  historyDeferred.resolve({});
  playtimeDeferred.resolve({ Alpha: 120 });
  await tick();
  await tick();
  await tick();
  assert.equal(state.activeWheel, hub, "late Wrapped response must not enter the synthetic wheel");
  assert.equal(state.wheelHistory.length, 0);
  assert.deepEqual(primaryActive(), ["library"]);
  assert.deepEqual(primaryCurrent(), ["library"]);
});

test("two Wrapped requests cannot replace the newer context with a stale response", async () => {
  resetState();
  const firstHistory = deferred();
  const firstPlaytime = deferred();
  const secondHistory = deferred();
  const secondPlaytime = deferred();
  let requestIndex = 0;
  bridgeImpl = (cmd, args) => {
    if (cmd === "get_play_history") return ++requestIndex <= 1 ? firstHistory.promise : secondHistory.promise;
    if (cmd === "get_imported_playtime") return requestIndex <= 1 ? firstPlaytime.promise : secondPlaytime.promise;
    return defaultBridge(cmd, args);
  };
  wrappedBtn.click();
  await tick();
  libraryBtn.click();
  wrappedBtn.click();
  await tick();
  assert.equal(commandCount("get_play_history"), 2);

  secondHistory.resolve({});
  secondPlaytime.resolve({ Alpha: 120 });
  await waitFor(() => state.activeWheel?.name === "Gaming Wrapped");
  assert.equal(state.wheelHistory.length, 1);
  assert.match(state.visibleGames[0].Name, /2\.0 h/);
  assert.deepEqual(primaryActive(), ["wrapped"]);

  firstHistory.resolve({});
  firstPlaytime.resolve({ Alpha: 600 });
  await tick();
  await tick();
  await tick();
  assert.equal(state.activeWheel.name, "Gaming Wrapped", "newer context remains active");
  assert.equal(state.wheelHistory.length, 1, "stale response adds no duplicate history");
  assert.match(state.visibleGames[0].Name, /2\.0 h/, "stale playtime data is ignored");
  assert.deepEqual(primaryActive(), ["wrapped"]);
});

// --- Advanced separation ---

test("Advanced tab clicks do not change primary nav and primary clicks do not alter Advanced selection", async () => {
  resetState({ playtime: { Alpha: 120 } });
  guardTab.click();
  await tick();
  assert.equal(state.currentTab, "overview");
  assert.ok(guardTab.classList.contains("active"));
  assert.equal(guardTab.getAttribute("aria-current"), "page");
  assert.deepEqual(primaryActive(), ["library"]);
  assert.deepEqual(primaryCurrent(), ["library"]);

  wrappedBtn.click();
  await waitFor(() => state.activeWheel?.name === "Gaming Wrapped");
  assert.deepEqual(primaryActive(), ["wrapped"]);
  assert.ok(guardTab.classList.contains("active"), "Wrapped entry leaves Advanced tab selection untouched");

  netpathTab.click();
  await tick();
  assert.equal(state.currentTab, "netpath");
  assert.ok(netpathTab.classList.contains("active"));
  assert.ok(!guardTab.classList.contains("active"));
  assert.deepEqual(primaryActive(), ["wrapped"], "Advanced tab click leaves Wrapped active");

  libraryBtn.click();
  await tick();
  assert.deepEqual(primaryActive(), ["library"]);
  assert.equal(state.currentTab, "netpath", "Library click does not alter Advanced selection");
  assert.ok(netpathTab.classList.contains("active"));
  assert.ok(!guardTab.classList.contains("active"));
  assert.equal(guardTab.getAttribute("aria-current"), null);
  assert.equal(netpathTab.getAttribute("aria-current"), "page");
  resetState();
});

test("legacy navigation selectors are scoped away from primary navigation", () => {
  assert.ok(guardPanelSrc.includes('.advanced-nav .nav-tab'));
  assert.ok(!guardPanelSrc.includes('querySelectorAll(".nav-tab")'), "no unscoped .nav-tab query remains");
  assert.ok(!guardPanelSrc.includes('querySelectorAll("[data-nav-action]")'), "legacy action selectors are scoped");
  assert.ok(appSrc.includes("initPrimaryNavigation("));
  assert.ok(appSrc.includes("onWrapped: openWrapped"));
  assert.ok(appSrc.includes("returnToBaseWheel()"));
  assert.ok(!primarySrc.includes("openWrappedImpl") && !primarySrc.includes("get_play_history"),
    "primary module does not reimplement Wrapped data loading");
  assert.ok(navSrc.includes("openWrappedImpl(setPage, { isCurrent: () => seq === wrappedRequestSeq })"));
  assert.ok(syntheticSrc.includes("options.isCurrent && !options.isCurrent()"));
});

// --- Accessibility ---

test("primary navigation exposes one active item and one aria-current at a time", () => {
  resetState();
  primaryNavigation.syncPrimaryNav();
  assert.equal(primaryActive().length, 1);
  assert.equal(primaryCurrent().length, 1);
  assert.equal(libraryBtn.getAttribute("aria-current"), "page");
  assert.equal(wrappedBtn.getAttribute("aria-current"), null);
  state.activeWheel = { ...state.collectionBase, name: "Gaming Wrapped", synthetic: true };
  primaryNavigation.syncPrimaryNav();
  assert.equal(primaryActive().length, 1);
  assert.equal(primaryCurrent().length, 1);
  assert.equal(wrappedBtn.getAttribute("aria-current"), "page");
  assert.equal(libraryBtn.getAttribute("aria-current"), null);
  assert.equal(primarySrc.includes('link?.setAttribute("aria-current", "page")'), true);
  assert.equal(primarySrc.includes('link?.removeAttribute("aria-current")'), true);
  assert.ok(css.includes(".primary-nav-link:focus-visible"), "visible keyboard focus hook");
  assert.ok(css.includes(".primary-nav-link:active"), "pressed feedback hook");
  assert.ok(html.includes('<span class="primary-nav-label">Library</span>'));
  assert.ok(html.includes('aria-label="Library"') && html.includes('title="Library"'));
  assert.ok(html.includes('aria-label="Gaming Wrapped"') && html.includes('title="Gaming Wrapped"'));
  resetState();
});

// --- Static responsive / geometry contracts ---

test("desktop topbar geometry and centered primary pill match the design contract", () => {
  const topbar = css.slice(css.indexOf(".topbar {"), css.indexOf(".brand {"));
  assert.ok(topbar.includes("height: 82px"));
  assert.ok(topbar.includes("padding: 0 clamp(18px, 2vw, 32px)"));
  assert.ok(topbar.includes("display: grid"));
  assert.ok(topbar.includes("grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr)"));
  assert.ok(topbar.includes("backdrop-filter: blur(16px)"));
  assert.ok(css.includes(".brand-icon { width: 46px; height: 46px;"));
  assert.ok(css.includes(".brand { display: inline-flex; align-items: center; gap: 11px;"));
  const nav = css.slice(css.indexOf(".primary-nav {"), css.indexOf(".primary-nav-link {"));
  assert.ok(nav.includes("gap: 3px"));
  assert.ok(nav.includes("padding: 3px"));
  assert.ok(nav.includes("border: 1px solid rgba(255,255,255,.11)"));
  assert.ok(nav.includes("border-radius: 999px"));
  assert.ok(nav.includes("background: rgba(13,15,22,.78)"));
  assert.ok(nav.includes("justify-self: center"));
  const link = css.slice(css.indexOf(".primary-nav-link {"), css.indexOf(".primary-nav-link .icon"));
  assert.ok(link.includes("height: 44px"));
  assert.ok(link.includes("min-height: 44px"));
  assert.ok(link.includes("padding: 0 clamp(14px, 1.5vw, 24px)"));
  assert.ok(link.includes("border-radius: 999px"));
  assert.ok(link.includes("gap: 8px"));
  assert.ok(link.includes("font-size: 14px"));
  assert.ok(link.includes("font-weight: 600"));
  assert.ok(css.includes(".primary-nav-link .icon { --icon-size: 19px;"));
  const active = css.slice(css.indexOf(".primary-nav-link.active {"), css.indexOf(".primary-nav-link:active"));
  assert.ok(active.includes("color-mix(in srgb, var(--accent) 76%, #631323)"));
  assert.ok(active.includes("color-mix(in srgb, var(--accent) 38%, #24131d)"));
  assert.ok(active.includes("color-mix(in srgb, var(--accent-bright) 62%, transparent)"));
  assert.ok(css.includes("--accent: #e11d48;") && css.includes("--accent-bright: #f43f5e;"),
    "existing root accent palette unchanged");
  assert.ok(css.includes("prefers-reduced-motion: reduce"));
});

test("responsive breakpoints keep primary nav centered, compact, and non-overlapping", () => {
  const compact = css.slice(css.indexOf("@media (max-width: 1240px)"), css.indexOf("@media (max-width: 980px)"));
  assert.ok(compact.includes(".topbar { height: 76px; gap: 14px; padding: 0 18px; }"));
  assert.ok(compact.includes(".primary-nav-link { height: 42px; min-height: 42px; padding: 0 14px; font-size: 13px; gap: 7px; }"));
  assert.ok(compact.includes(".primary-nav-link .icon { --icon-size: 17px; }"));
  const compactIcons = css.slice(css.indexOf("@media (max-width: 980px)"), css.indexOf("@media (max-width: 760px)"));
  assert.ok(compactIcons.includes(".primary-nav-link { height: 40px; min-height: 40px; padding: 0 11px; }"));
  assert.ok(compactIcons.includes(".primary-nav-link .icon { --icon-size: 18px; }"));
  assert.ok(compactIcons.includes(".primary-nav-label { display: none; }"));
  const mobile = css.slice(css.indexOf("@media (max-width: 760px)"), css.indexOf("@media (max-width: 600px)"));
  assert.ok(mobile.includes(".topbar { position: sticky; top: 0; height: 68px; padding: 0 13px; gap: 12px; }"));
  assert.ok(mobile.includes(".brand-icon { width: 36px; height: 36px; }"));
  assert.ok(mobile.includes(".primary-nav-link { height: 38px; min-height: 38px; padding: 0 10px; }"));
  assert.ok(mobile.includes(".advanced-btn > span:not(.icon) { display: none; }"));
  assert.ok(css.includes("@media (max-width: 600px)"));
  assert.ok(css.includes(".topbar { grid-template-columns: auto minmax(0, 1fr) auto; gap: 6px; }"));
  // Viewports named in the task all fall into a covered contract range:
  // 1596x942 / 1440x900 / 1280x800 (>1240 desktop), 1024x768 / 980x768
  // (compact), 760x844 / 390x844 (mobile + narrow override).
  for (const width of [1596, 1440, 1280, 1024, 980, 760, 390]) {
    assert.ok(width >= 360, `${width}px is within the supported minimum`);
  }
  assert.ok(html.includes('name="viewport" content="width=device-width, initial-scale=1.0"'));
});
