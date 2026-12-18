// Regression tests for the Cards View keyboard handler (cards.js).
// Run: node --test tools/test-cards-keyboard.mjs
//
// These exercise the ACTUAL capture-phase keydown handler that
// initCards() registers on document, using a minimal DOM stub —
// no copied routing logic. The stub records whether the handler
// called preventDefault()/stopPropagation(), which is exactly
// what decides whether app.js's window-level shortcuts (W ->
// openWrapped, Tab/Q/E -> cycleCollection, ...) can still fire.
import { test, before } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const elementsById = new Map();
const createdEls = [];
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
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
    addEventListener(type, fn) { (this.listeners[type] ||= []).push(fn); },
    setAttribute() {},
    getAttribute: () => null,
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
  };
}
const keydownListeners = [];
globalThis.document = {
  addEventListener(type, fn, opts) {
    if (type === "keydown") keydownListeners.push({ fn, capture: opts === true });
  },
  querySelectorAll: () => [],
  querySelector: () => null,
  getElementById(id) {
    if (!elementsById.has(id)) elementsById.set(id, makeEl(id));
    return elementsById.get(id);
  },
  createElement: () => { const el = makeEl(); createdEls.push(el); return el; },
  createElementNS: () => makeEl(),
  createTextNode: (t) => ({ nodeType: 3, textContent: String(t) }),
  activeElement: null,
  body: makeEl("body"),
};
globalThis.window = globalThis;
globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.CSS = { escape: (s) => s };
globalThis.IntersectionObserver = class { observe() {} unobserve() {} disconnect() {} };
globalThis.setInterval = () => 0; // don't keep the test process alive

let cards, state, captureHandler, renderDetailsCalls = 0;

before(async () => {
  const stateMod = await import("../crates/launcher-ui/ui/modules/state.js");
  state = stateMod.state;
  state.games = [
    { UniqueId: "a", Name: "Alpha" },
    { UniqueId: "b", Name: "Beta" },
    { UniqueId: "g", Name: "Gamma" },
  ];
  state.visibleGames = [...state.games];
  state.page = 0;
  state.selected = 0;
  cards = await import("../crates/launcher-ui/ui/modules/cards.js");
  cards.initCards({
    setPage() {},
    renderWheel() {},
    renderDetails() { renderDetailsCalls += 1; },
    launchGame() {},
    launchSelected() {},
    showItemMenu() {},
  });
  document.getElementById("modalOverlay").style.display = "none";
  cards.setDisplayMode("cards", { save: false });
  const captures = keydownListeners.filter((l) => l.capture);
  assert.equal(captures.length, 1, "cards.js registers exactly one capture keydown handler");
  captureHandler = captures[0].fn;
});

function keyEvent(key, { formField = false, button = false } = {}) {
  return {
    key,
    defaultPrevented: false,
    propagationStopped: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this.propagationStopped = true; },
    target: {
      matches: (sel) => formField && sel.includes("input"),
      closest: (sel) => (button && sel === "button" ? {} : null),
    },
  };
}
const dispatch = (key, opts) => {
  const e = keyEvent(key, opts);
  captureHandler(e);
  return e;
};

test("W is NOT swallowed in Cards View (reaches app.js openWrapped)", () => {
  for (const key of ["w", "W"]) {
    const e = dispatch(key);
    assert.equal(e.defaultPrevented, false, `${key} must not be preventDefaulted`);
    assert.equal(e.propagationStopped, false, `${key} must not stop propagation`);
  }
});

test("app.js remains the single owner of the W -> openWrapped mapping", () => {
  const app = readFileSync(new URL("../crates/launcher-ui/ui/app.js", import.meta.url), "utf8");
  assert.match(app, /event\.key\.toLowerCase\(\) === "w"\)\s*openWrapped\(\)/);
  const cardsSrc = readFileSync(new URL("../crates/launcher-ui/ui/modules/cards.js", import.meta.url), "utf8");
  assert.doesNotMatch(cardsSrc, /openWrapped\s*\(\s*\)/, "cards.js must not call openWrapped itself");
});

test("typing W in the search input is untouched (not swallowed, no shortcut)", () => {
  const e = dispatch("w", { formField: true });
  assert.equal(e.defaultPrevented, false);
  assert.equal(e.propagationStopped, false);
});

test("Space and S do not trigger the hidden wheel spin in Cards View", () => {
  for (const key of [" ", "s", "S"]) {
    const e = dispatch(key);
    assert.equal(e.defaultPrevented, true, `${JSON.stringify(key)} swallowed`);
    assert.equal(e.propagationStopped, true);
  }
});

test("number keys do not launch through hidden-wheel shortcuts in Cards View", () => {
  for (const key of ["1", "5", "9"]) {
    const e = dispatch(key);
    assert.equal(e.defaultPrevented, true, `${key} swallowed`);
    assert.equal(e.propagationStopped, true);
  }
});

test("G/C/T remain intercepted (they drive the hidden wheel stage)", () => {
  for (const key of ["g", "c", "t"]) {
    const e = dispatch(key);
    assert.equal(e.defaultPrevented, true, `${key} swallowed`);
    assert.equal(e.propagationStopped, true);
  }
});

test("Arrow keys navigate/select games in Cards View", () => {
  state.selected = 0;
  state.page = 0;
  const before2 = renderDetailsCalls;
  const e = dispatch("ArrowRight");
  assert.equal(e.propagationStopped, true);
  assert.equal(state.selected, 1, "selection advanced to second card");
  assert.ok(renderDetailsCalls > before2, "right panel re-render requested");
  dispatch("ArrowLeft");
  assert.equal(state.selected, 0, "selection moved back");
});

test("hovering a card (real mouse movement) selects it for the right panel", () => {
  const tiles = createdEls.filter((el) => el.className === "game-tile");
  assert.ok(tiles.length >= 3, "tiles were built by renderCards");
  const fire = (tile, type, ev) => (tile.listeners[type] || []).forEach((fn) => fn(ev));
  state.page = 0; state.selected = 0;
  const beforeHover = renderDetailsCalls;
  fire(tiles[2], "mouseenter", { movementX: 5, movementY: 0 });
  assert.equal(state.selected, 2, "hover committed the hovered card as selected");
  assert.ok(renderDetailsCalls > beforeHover, "right panel re-render requested on hover");
  // Scroll-induced mouseenter (stationary cursor): must not select.
  fire(tiles[0], "mouseenter", { movementX: 0, movementY: 0 });
  assert.equal(state.selected, 2, "stationary-cursor mouseenter is ignored");
  // Keyboard focus selects too (accessibility parity with wheel slices).
  fire(tiles[1], "focus", {});
  assert.equal(state.selected, 1, "focus selects the tile");
});

test("bundled fallback hue is deterministic, in range, and distinct per game", () => {
  const { fallbackHueFor } = cards;
  assert.equal(typeof fallbackHueFor, "function");
  assert.equal(fallbackHueFor("Steam_570"), fallbackHueFor("Steam_570"), "same identity, same hue");
  const hues = new Set(["Steam_570", "Reg_valorant", "FolderScan_x", "a", "b", "Bloodborne"].map(fallbackHueFor));
  assert.ok(hues.size >= 4, `expected variety across games, got ${[...hues]}`);
  for (const hue of hues) assert.ok(hue >= 0 && hue < 360);
  assert.equal(fallbackHueFor(""), 0);
  // Tiles built by renderCards carry the deterministic fallback
  // background on their placeholder (offline, no network needed).
  const placeholders = createdEls.filter((el) => el.className === "tile-placeholder");
  assert.ok(placeholders.length >= 3, "tile placeholders were built");
  assert.ok(placeholders.every((el) => String(el.style.background || "").includes("hsl(")),
    "every placeholder has a deterministic fallback background");
});

test("Tab and Q/E are left for app.js collection cycling", () => {
  for (const key of ["Tab", "q", "E"]) {
    const e = dispatch(key);
    assert.equal(e.defaultPrevented, false, `${key} not swallowed by cards handler`);
    assert.equal(e.propagationStopped, false);
  }
});

test("cold start with an empty library does not throw (displayedDetailsGame null-child regression)", async () => {
  // Regression: at cold start in persisted Cards mode, initCards
  // calls setDisplayMode -> applyFiltered -> displayedDetailsGame
  // while visibleGames is still empty. parent was undefined and
  // hoveredFranchise null, so `undefined === undefined` wrongly
  // took the franchise branch and reading `.child` of null threw,
  // killing the module before initialize()/poll ever ran.
  const saved = { games: state.games, visible: state.visibleGames, wheel: state.wheelItems, page: state.page, selected: state.selected };
  state.games = []; state.visibleGames = []; state.wheelItems = [];
  state.page = 0; state.selected = 0; state.hoveredIndex = null; state.hoveredFranchise = null;
  const stateMod = await import("../crates/launcher-ui/ui/modules/state.js");
  assert.equal(stateMod.displayedDetailsGame(), undefined);
  assert.equal(stateMod.selectedDetailsGame(), undefined);
  assert.doesNotThrow(() => cards.setDisplayMode("cards", { save: false }));
  // Restore for any later tests.
  state.games = saved.games; state.visibleGames = saved.visible; state.wheelItems = saved.wheel;
  state.page = saved.page; state.selected = saved.selected;
  cards.setDisplayMode("cards", { save: false });
});

test("wheel-only keys on a focused button keep native button behavior", () => {
  const e = dispatch(" ", { button: true });
  assert.equal(e.defaultPrevented, false, "buttons are excluded from interception");
  assert.equal(e.propagationStopped, false);
});

test("cards play hover and click sounds", () => {
  const sounds = [];
  const previousBridge = globalThis.RadialBridge;
  globalThis.RadialBridge = {
    invoke(name, args) {
      if (name === "play_sound") sounds.push(args.event);
      return Promise.resolve(undefined);
    },
  };
  try {
    cards.setDisplayMode("cards", { save: false });
    const tiles = createdEls.filter((el) => el.className === "game-tile");
    assert.ok(tiles.length >= 3, "tiles rendered for sound test");
    const tile = tiles[tiles.length - 1];
    (tile.listeners.mouseenter || []).forEach((fn) => fn({ movementX: 4, movementY: 3 }));
    assert.ok(sounds.includes("button_hover"), "hovering a card plays button_hover");
    (tile.listeners.click || []).forEach((fn) => fn({}));
    assert.ok(sounds.includes("button_click"), "clicking a card plays button_click");
    const src = readFileSync(
      new URL("../crates/launcher-ui/ui/modules/cards.js", import.meta.url),
      "utf8",
    );
    assert.ok(src.includes('sfx("button_hover")') && src.includes('sfx("button_click")'),
      "cards.js wires both hover and click sounds");
  } finally {
    if (previousBridge === undefined) delete globalThis.RadialBridge;
    else globalThis.RadialBridge = previousBridge;
  }
});
