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
function makeEl(id = "") {
  return {
    id,
    style: {},
    dataset: {},
    children: [],
    textContent: "",
    value: "",
    hidden: false,
    scrollTop: 0,
    tabIndex: 0,
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
    addEventListener() {},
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
  createElement: () => makeEl(),
  createElementNS: () => makeEl(),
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

test("Tab and Q/E are left for app.js collection cycling", () => {
  for (const key of ["Tab", "q", "E"]) {
    const e = dispatch(key);
    assert.equal(e.defaultPrevented, false, `${key} not swallowed by cards handler`);
    assert.equal(e.propagationStopped, false);
  }
});

test("wheel-only keys on a focused button keep native button behavior", () => {
  const e = dispatch(" ", { button: true });
  assert.equal(e.defaultPrevented, false, "buttons are excluded from interception");
  assert.equal(e.propagationStopped, false);
});
