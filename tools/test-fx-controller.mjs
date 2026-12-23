// FX controller ownership / startup-off / minimize-restore regression tests.
// Run: node --test tools/test-fx-controller.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const readUi = (rel) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${rel}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const fx = readUi("modules/fx-controller.js");
const scene = readUi("modules/cinematic-scene.js");
const fxCss = readUi("fx-polish.css");

function makeClassList() {
  const set = new Set();
  return {
    add: (...c) => c.forEach((x) => set.add(x)),
    remove: (...c) => c.forEach((x) => set.delete(x)),
    toggle(c, force) {
      if (force === undefined) { if (set.has(c)) set.delete(c); else set.add(c); }
      else if (force) set.add(c); else set.delete(c);
    },
    contains: (c) => set.has(c),
    _set: set,
  };
}

function installDom({ reducedMotion = false, hidden = false } = {}) {
  const docListeners = new Map();
  const winListeners = new Map();
  const add = (map) => (type, fn) => { (map.get(type) || map.set(type, []).get(type)).push(fn); };
  const emit = (map, type, ev = {}) => { for (const fn of map.get(type) || []) fn(ev); };
  const documentElement = { dataset: {} };
  const body = { classList: makeClassList() };
  const doc = {
    hidden, visibilityState: hidden ? "hidden" : "visible",
    documentElement, body,
    addEventListener: add(docListeners), removeEventListener() {},
  };
  const intervals = new Map();
  let intervalSeq = 1;
  const win = {
    addEventListener: add(winListeners), removeEventListener() {},
    setInterval(fn) { const id = intervalSeq++; intervals.set(id, fn); return id; },
    clearInterval(id) { intervals.delete(id); },
    setTimeout,
    clearTimeout,
  };
  const origDoc = globalThis.document;
  const origWin = globalThis.window;
  const origMatchMedia = globalThis.matchMedia;
  globalThis.document = doc;
  globalThis.window = win;
  globalThis.matchMedia = (q) => ({
    matches: q.includes("reduced-motion") ? reducedMotion : false,
    addEventListener() {}, removeEventListener() {},
  });
  return {
    doc, body, documentElement,
    setHidden(v) { doc.hidden = v; doc.visibilityState = v ? "hidden" : "visible"; emit(docListeners, "visibilitychange", {}); },
    setReduced(v) { globalThis.matchMedia = (q) => ({ matches: q.includes("reduced-motion") ? v : false, addEventListener() {}, removeEventListener() {} }); },
    restore() {
      globalThis.document = origDoc;
      globalThis.window = origWin;
      globalThis.matchMedia = origMatchMedia;
    },
  };
}

const ctrl = await import("../crates/launcher-ui/ui/modules/fx-controller.js");

test("fx-controller is the sole writer of cinematic FX body classes", () => {
  assert.ok(fx.includes('body.classList.toggle("cinematic-paused"'));
  assert.ok(fx.includes('body.classList.toggle("cinematic-effects-off"'));
  assert.ok(!scene.includes('classList.toggle("cinematic-paused"'));
  assert.ok(!scene.includes('classList.toggle("cinematic-effects-off"'));
  assert.ok(!scene.includes("setCinematicEffectsEnabled"));
});

test("startup with saved Off stays Off across minimize and restore", () => {
  ctrl.destroyFxController();
  const env = installDom();
  try {
    ctrl.initFxController({ state: { prefs: { visualEffects: "off", cinematicEffects: false } }, invoke: async () => ({}) });
    assert.equal(ctrl.getFxMode(), "off");
    assert.equal(ctrl.isFxPaused(), true);
    assert.equal(env.documentElement.dataset.fx, "off");
    assert.ok(env.body.classList.contains("cinematic-effects-off"));
    assert.ok(env.body.classList.contains("fx-paused"));
    assert.ok(env.body.classList.contains("cinematic-paused"));

    env.setHidden(true);
    assert.equal(ctrl.getFxMode(), "off");
    env.setHidden(false);
    assert.equal(ctrl.getFxMode(), "off");
    assert.equal(env.documentElement.dataset.fx, "off");
    assert.ok(env.body.classList.contains("cinematic-effects-off"), "restore never flips Off back to Full");
    assert.ok(env.body.classList.contains("cinematic-paused"));
  } finally {
    ctrl.destroyFxController();
    env.restore();
  }
});

test("Full mode pauses on minimize and resumes on restore without turning effects off", () => {
  ctrl.destroyFxController();
  const env = installDom();
  try {
    ctrl.initFxController({ state: { prefs: { visualEffects: "full", cinematicEffects: true } }, invoke: async () => ({}) });
    assert.equal(ctrl.getFxMode(), "full");
    assert.ok(!env.body.classList.contains("fx-paused"));
    assert.ok(!env.body.classList.contains("cinematic-effects-off"));

    env.setHidden(true);
    assert.ok(env.body.classList.contains("cinematic-paused"));
    assert.ok(env.body.classList.contains("fx-paused"));
    assert.ok(!env.body.classList.contains("cinematic-effects-off"));

    env.setHidden(false);
    assert.ok(!env.body.classList.contains("cinematic-paused"));
    assert.ok(!env.body.classList.contains("fx-paused"));
    assert.equal(env.documentElement.dataset.fx, "full");
  } finally {
    ctrl.destroyFxController();
    env.restore();
  }
});

test("reduced motion forces Off mode and Off CSS kills all listed motion", () => {
  ctrl.destroyFxController();
  const env = installDom({ reducedMotion: true });
  try {
    ctrl.initFxController({ state: { prefs: { visualEffects: "full" } }, invoke: async () => ({}) });
    assert.equal(ctrl.getFxMode(), "off");
    assert.equal(env.documentElement.dataset.fx, "off");
    assert.ok(env.body.classList.contains("cinematic-effects-off"));
  } finally {
    ctrl.destroyFxController();
    env.restore();
  }
  assert.ok(fxCss.includes('html[data-fx="off"] .tile-glare'));
  assert.ok(fxCss.includes('html[data-fx="off"] .launch-ripple { display: none !important; }'));
  assert.ok(fxCss.includes(".game-tile .tile-art::after { opacity: 0 !important; }"));
  assert.ok(fxCss.includes('html[data-fx="off"] .center-hub,'));
  assert.ok(fxCss.includes('html[data-fx="off"] .orbit-spark::before,'));
  assert.ok(fxCss.includes('body.fx-paused .center-hub,'));
  assert.ok(fxCss.includes('body.fx-paused .orbit-spark::before,'));
  const reduced = fxCss.slice(fxCss.indexOf("@media (prefers-reduced-motion: reduce)"));
  assert.ok(reduced.includes(".center-hub") && reduced.includes(".orbit-spark::before"));
  assert.ok(reduced.includes("display: none !important") && reduced.includes(".tile-glare"));
});
