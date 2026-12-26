// Regression: Cards View must never own the wheel's shared list state.
// Before the fix, once Cards View had been opened, the 600 ms sync tick
// kept calling applyFiltered() in wheel mode: background media
// resolutions reshuffled state.visibleGames/page/selected, and switching
// back to the wheel kept the cards sort (pinned games lost their lead).
// Run: node --test tools/test-cards-mode-isolation.mjs
import { test, before } from "node:test";
import assert from "node:assert/strict";

const elementsById = new Map();
function makeEl(id = "") {
  return {
    id,
    style: {},
    dataset: {},
    listeners: {},
    children: [],
    textContent: "",
    value: "",
    hidden: false,
    scrollTop: 0,
    tabIndex: 0,
    isConnected: false,
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
    addEventListener(type, fn) { (this.listeners[type] ||= []).push(fn); },
    setAttribute() {},
    getAttribute: () => null,
    removeAttribute() {},
    append() {},
    appendChild() {},
    replaceChildren() {},
    focus() {},
    closest: () => null,
    matches: () => false,
    querySelector: () => null,
    querySelectorAll: () => [],
    getBoundingClientRect: () => ({ left: 0, bottom: 0, width: 0, height: 0 }),
    scrollIntoView() {},
    dispatchEvent() {},
  };
}

let intervalTick = null;
globalThis.document = {
  // Keep dropdowns.js from registering its own setInterval; only the
  // cards sync tick should be captured below.
  readyState: "loading",
  addEventListener() {},
  removeEventListener() {},
  querySelectorAll: () => [],
  querySelector: () => null,
  getElementById(id) {
    if (!elementsById.has(id)) elementsById.set(id, makeEl(id));
    return elementsById.get(id);
  },
  createElement: () => makeEl(),
  createElementNS: () => makeEl(),
  createTextNode: (t) => ({ nodeType: 3, textContent: String(t) }),
  activeElement: null,
  body: makeEl("body"),
};
globalThis.window = globalThis;
globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.CSS = { escape: (s) => s };
globalThis.IntersectionObserver = class { observe() {} unobserve() {} disconnect() {} };
globalThis.requestAnimationFrame = () => 0;
globalThis.cancelAnimationFrame = () => {};
globalThis.matchMedia = () => ({ matches: false });
globalThis.setInterval = (fn) => { intervalTick = fn; return 0; };

let cards, state, sortedGames;
const names = () => state.visibleGames.map((game) => game.Name);

before(async () => {
  state = (await import("../crates/launcher-ui/ui/modules/state.js")).state;
  ({ sortedGames } = await import("../crates/launcher-ui/ui/modules/collections.js"));
  const games = [
    { UniqueId: "steam_a", Name: "Alpha" },
    { UniqueId: "steam_b", Name: "Beta" },
    { UniqueId: "steam_c", Name: "Gamma" },
  ];
  state.games.length = 0;
  state.games.push(...games);
  state.wheelItems = state.games;
  state.pinnedIds = ["steam_b"]; // Beta must lead the wheel, not the cards grid.
  state.playHistory = {};
  state.importedPlaytime = {};
  state.mediaCache = {};
  state.firstSeen = {};
  state.prefs = {};
  state.visibleGames = sortedGames();
  state.page = 0;
  state.selected = 0;
  cards = await import("../crates/launcher-ui/ui/modules/cards.js");
  cards.initCards({
    setPage() {},
    renderWheel() {},
    renderDetails() {},
    launchGame() {},
    launchSelected() {},
    showItemMenu() {},
  });
});

test("leaving Cards View restores wheel ordering and selects the same game", () => {
  assert.deepEqual(names(), ["Beta", "Alpha", "Gamma"], "pinned game leads the wheel");
  cards.setDisplayMode("cards", { save: false });
  assert.deepEqual(names(), ["Alpha", "Beta", "Gamma"], "cards are name-sorted");
  state.page = 0;
  state.selected = 1; // Beta is displayed in the details panel.
  cards.setDisplayMode("wheel", { save: false });
  assert.deepEqual(names(), ["Beta", "Alpha", "Gamma"], "wheel ordering restored (pinned first)");
  assert.equal(state.selected, 0, "Beta stays selected on the wheel");
});

test("background media resolution cannot reshuffle the wheel", () => {
  const beforeTick = { names: names(), page: state.page, selected: state.selected };
  state.mediaCache["steam_a"] = { Genre: "Action" }; // changes the cards signature
  assert.equal(typeof intervalTick, "function", "cards sync tick registered");
  intervalTick();
  assert.deepEqual(names(), beforeTick.names, "wheel list untouched in wheel mode");
  assert.equal(state.page, beforeTick.page);
  assert.equal(state.selected, beforeTick.selected);
});

test("card filtering still applies while Cards View is active", () => {
  cards.setDisplayMode("cards", { save: false });
  state.mediaCache["steam_c"] = { Genre: "Action" };
  intervalTick();
  assert.deepEqual(names(), ["Alpha", "Beta", "Gamma"], "cards keep their own sort");
  assert.equal(state.page, 0);
});

test("synthetic wheel order is restored, not re-sorted", () => {
  const saved = state.activeWheel;
  state.activeWheel = { name: "Wrapped", synthetic: true, items: state.games };
  state.wheelItems = [state.games[2], state.games[0], state.games[1]]; // Gamma, Alpha, Beta
  state.visibleGames = [...state.wheelItems];
  state.page = 0;
  state.selected = 0;
  cards.setDisplayMode("cards", { save: false });
  assert.deepEqual(names(), ["Alpha", "Beta", "Gamma"], "cards sort independently");
  state.page = 0;
  state.selected = 2; // Gamma
  cards.setDisplayMode("wheel", { save: false });
  assert.deepEqual(names(), ["Gamma", "Alpha", "Beta"], "synthetic order preserved");
  assert.equal(state.selected, 0, "Gamma stays selected");
  state.activeWheel = saved;
  state.wheelItems = state.games;
  state.visibleGames = sortedGames();
  state.page = 0;
  state.selected = 0;
});

test("background collection refresh cannot leave cards in wheel order", () => {
  state.playHistory = { steam_c: { lastLaunchedUtc: "2026-12-20T00:00:00.000Z" } };
  cards.setDisplayMode("cards", { save: false });
  assert.deepEqual(names(), ["Gamma", "Alpha", "Beta"], "cards sort by recent play");
  state.visibleGames = sortedGames(); // background refreshAutoCollections overwrite
  intervalTick();
  assert.deepEqual(names(), ["Gamma", "Alpha", "Beta"], "cards sync restores card ordering");
});
