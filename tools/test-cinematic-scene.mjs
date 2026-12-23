// Radial Cinematic Experience — scene, parallax, card tilt, and transition tests.
// Run: node --test tools/test-cinematic-scene.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const readUi = (rel) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${rel}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");

const html = readUi("index.html");
const css = readUi("styles.css");
const heroJs = readUi("modules/hero-media.js");
const sceneJs = readUi("modules/cinematic-scene.js");
const modalsJs = readUi("modules/modals.js");
const appJs = readUi("app.js");

const {
  CARD_TILT_LIMIT_DEG,
  MAX_PARTICLES,
  PARALLAX_LIMITS,
  canUsePointerEffects,
  computeCardTilt,
  computeParallaxOffsets,
  createCinematicController,
} = await import("../crates/launcher-ui/ui/modules/cinematic-scene.js");
const { setFxMode, setPauseReason } = await import("../crates/launcher-ui/ui/modules/fx-controller.js");

function makeStyle() {
  const map = new Map();
  return {
    setProperty(k, v) { map.set(k, String(v)); },
    getPropertyValue(k) { return map.get(k) || ""; },
    _map: map,
  };
}

function makeClassList() {
  const set = new Set();
  return {
    add: (...c) => c.forEach((x) => set.add(x)),
    remove: (...c) => c.forEach((x) => set.delete(x)),
    toggle: (c, force) => {
      if (force === undefined) { if (set.has(c)) set.delete(c); else set.add(c); }
      else if (force) set.add(c);
      else set.delete(c);
    },
    contains: (c) => set.has(c),
  };
}

function createHarness({ finePointer = true, reducedMotion = false, hidden = false, width = 1596, height = 942, enabled = true } = {}) {
  const docListeners = new Map();
  const rootListeners = new Map();
  const winListeners = new Map();
  const add = (map) => (type, fn) => { (map.get(type) || map.set(type, []).get(type)).push(fn); };
  const rem = (map) => (type, fn) => { const arr = map.get(type); if (arr) map.set(type, arr.filter((f) => f !== fn)); };
  const emit = (map, type, ev = {}) => { for (const fn of map.get(type) || []) fn(ev); };

  const htmlEl = { style: makeStyle(), addEventListener: add(rootListeners), removeEventListener: rem(rootListeners) };
  const bodyEl = { classList: makeClassList(), style: makeStyle() };
  const gridEl = {
    children: [],
    contains(node) { return this.children.includes(node); },
  };
  const doc = {
    hidden,
    documentElement: htmlEl,
    body: bodyEl,
    addEventListener: add(docListeners),
    removeEventListener: rem(docListeners),
    getElementById(id) { return id === "cardsGrid" ? gridEl : null; },
    querySelector() { return null; },
  };

  let rafSeq = 1;
  const rafs = new Map();
  const win = {
    innerWidth: width,
    innerHeight: height,
    addEventListener: add(winListeners),
    removeEventListener: rem(winListeners),
    requestAnimationFrame(fn) { const id = rafSeq++; rafs.set(id, fn); return id; },
    cancelAnimationFrame(id) { rafs.delete(id); },
  };

  const origMatchMedia = globalThis.matchMedia;
  const origPerf = globalThis.performance;
  let fakeNow = 1000;
  globalThis.performance = { now: () => fakeNow };
  globalThis.matchMedia = (q) => ({
    matches: q.includes("reduced-motion") ? reducedMotion : q.includes("hover") || q.includes("pointer: fine") ? finePointer : false,
    addEventListener() {},
    removeEventListener() {},
  });

  const state = { prefs: { cinematicEffects: enabled } };
  const ctrl = createCinematicController({ state, doc, win });

  return {
    ctrl, state, doc, win, htmlEl, bodyEl, gridEl, rafs,
    setNow(ms) { fakeNow = ms; },
    advance(ms) { fakeNow += ms; },
    flushRaf() {
      const fns = [...rafs.values()];
      rafs.clear();
      fns.forEach((fn) => fn());
    },
    pointerMove(ev) { emit(docListeners, "pointermove", ev); },
    pointerLeave() { emit(rootListeners, "pointerleave", {}); },
    setHidden(v) { doc.hidden = v; emit(docListeners, "visibilitychange", {}); },
    emitPrefs() { emit(docListeners, "radial-prefs-loaded", {}); },
    resize(w, h) { win.innerWidth = w; win.innerHeight = h; emit(winListeners, "resize", {}); },
    listenerCount() {
      let count = 0;
      for (const m of [docListeners, rootListeners, winListeners]) for (const arr of m.values()) count += arr.length;
      return count;
    },
    cleanup() {
      ctrl.destroy();
      globalThis.matchMedia = origMatchMedia;
      globalThis.performance = origPerf;
    },
  };
}

function makeTile(rect = { left: 100, top: 100, width: 200, height: 300 }) {
  const tile = {
    style: makeStyle(),
    dataset: {},
    isConnected: true,
    getBoundingClientRect: () => rect,
    closest(sel) { return sel === ".game-tile" ? tile : null; },
  };
  return tile;
}

test("existing gameBackdropA/B are reused with no duplicate backdrop pipeline", () => {
  assert.equal((html.match(/class="game-backdrop"/g) || []).length, 2, "exactly two backdrop layers");
  assert.ok(html.includes('id="gameBackdropA"') && html.includes('id="gameBackdropB"'));
  assert.ok(html.includes('id="cinematicVignette"'));
  assert.ok(html.includes('id="cinematicParticles"'));
  assert.ok(!sceneJs.includes("new Image"), "cinematic controller must not preload/fetch images");
  assert.ok(!sceneJs.includes("backgroundImage"), "cinematic controller must not own backdrop images");
  assert.ok(heroJs.includes("library_hero.jpg") && heroJs.includes("request !== state.backdropRequest"));
  assert.ok(heroJs.includes("showDesignedBackdrop"), "designed fallback preserved");
});

test("parallax offsets are strictly clamped within bounds", () => {
  const topLeft = computeParallaxOffsets(-500, -500, 1596, 942);
  const bottomRight = computeParallaxOffsets(9999, 9999, 1596, 942);
  const center = computeParallaxOffsets(798, 471, 1596, 942);

  assert.equal(center.bgX, 0);
  assert.equal(center.bgY, 0);
  assert.ok(Math.abs(topLeft.bgX) <= PARALLAX_LIMITS.bg && Math.abs(topLeft.bgY) <= PARALLAX_LIMITS.bg);
  assert.ok(Math.abs(bottomRight.glowX) <= PARALLAX_LIMITS.glow && Math.abs(bottomRight.glowY) <= PARALLAX_LIMITS.glow);
  assert.ok(Math.abs(bottomRight.fgX) <= PARALLAX_LIMITS.fg && Math.abs(bottomRight.fgY) <= PARALLAX_LIMITS.fg);
  assert.equal(PARALLAX_LIMITS.bg, 4);
  assert.equal(PARALLAX_LIMITS.glow, 5);
  assert.equal(PARALLAX_LIMITS.fg, 2);
});

test("card tilt is clamped to ±6 deg and handles invalid rects", () => {
  const rect = { left: 100, top: 100, width: 200, height: 300 };
  const cornerA = computeCardTilt(100, 100, rect);
  const cornerB = computeCardTilt(300, 400, rect);
  const outside = computeCardTilt(-999, 9999, rect);
  const mid = computeCardTilt(200, 250, rect);

  assert.equal(mid.rx, 0);
  assert.equal(mid.ry, 0);
  assert.equal(CARD_TILT_LIMIT_DEG, 6);
  for (const r of [cornerA, cornerB, outside]) {
    assert.ok(Math.abs(r.rx) <= 6 && Math.abs(r.ry) <= 6);
    assert.ok(r.gx >= 0 && r.gx <= 100 && r.gy >= 0 && r.gy <= 100);
  }
  assert.deepEqual(computeCardTilt(50, 50, { width: 0, height: 0 }), { rx: 0, ry: 0, gx: 50, gy: 50 });
});

test("pointer updates coalesce into at most one pending RAF and reset on pointerleave", () => {
  const h = createHarness();
  try {
    h.pointerMove({ pointerType: "mouse", clientX: 100, clientY: 100, target: null });
    h.pointerMove({ pointerType: "mouse", clientX: 1500, clientY: 900, target: null });
    h.pointerMove({ pointerType: "mouse", clientX: 1596, clientY: 942, target: null });
    assert.equal(h.rafs.size, 1, "multiple rapid moves coalesce to one RAF");
    assert.equal(h.ctrl.hasPendingFrame(), true);

    h.flushRaf();
    assert.equal(h.rafs.size, 0, "no RAF remains after flush");
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-bg-x"), "-4px");
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-glow-x"), "5px");
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-fg-x"), "2px");

    h.pointerLeave();
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-bg-x"), "0px");
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-glow-x"), "0px");
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-fg-x"), "0px");
    assert.equal(h.ctrl.hasPendingFrame(), false);
  } finally { h.cleanup(); }
});

test("touch, reduced-motion, narrow viewport, and hidden window disable pointer effects", () => {
  assert.equal(canUsePointerEffects({ enabled: true, hidden: false, reducedMotion: false, finePointer: false, width: 1596 }), false);
  assert.equal(canUsePointerEffects({ enabled: true, hidden: false, reducedMotion: true, finePointer: true, width: 1596 }), false);
  assert.equal(canUsePointerEffects({ enabled: true, hidden: true, reducedMotion: false, finePointer: true, width: 1596 }), false);
  assert.equal(canUsePointerEffects({ enabled: true, hidden: false, reducedMotion: false, finePointer: true, width: 390 }), false);
  assert.equal(canUsePointerEffects({ enabled: false, hidden: false, reducedMotion: false, finePointer: true, width: 1596 }), false);

  const touchH = createHarness({ finePointer: false });
  try {
    touchH.pointerMove({ pointerType: "mouse", clientX: 100, clientY: 100, target: null });
    assert.equal(touchH.rafs.size, 0);
  } finally { touchH.cleanup(); }

  const h = createHarness();
  try {
    h.pointerMove({ pointerType: "touch", clientX: 200, clientY: 200, target: null });
    assert.equal(h.rafs.size, 0, "touch pointerType ignored");

    h.pointerMove({ pointerType: "mouse", clientX: 1596, clientY: 942, target: null });
    h.flushRaf();
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-bg-x"), "-4px");

    h.setHidden(true);
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-bg-x"), "0px", "hidden window resets parallax");
    assert.ok(!h.bodyEl.classList.contains("cinematic-paused"), "scene controller never owns FX body classes");

    h.setHidden(false);
    assert.ok(!h.bodyEl.classList.contains("cinematic-paused"));
  } finally { h.cleanup(); }
});

test("only one hovered card tilts at a time and resets on leave or opt-out", () => {
  const h = createHarness();
  const tileA = makeTile();
  const tileB = makeTile();
  h.gridEl.children.push(tileA, tileB);
  try {
    h.pointerMove({ pointerType: "mouse", clientX: 110, clientY: 110, target: tileA });
    h.flushRaf();
    assert.equal(tileA.dataset.tilting, "1");
    assert.equal(tileB.dataset.tilting, undefined);

    h.advance(60);
    h.pointerMove({ pointerType: "mouse", clientX: 290, clientY: 390, target: tileB });
    h.flushRaf();
    assert.equal(tileA.dataset.tilting, undefined, "previous card reset immediately");
    assert.equal(tileA.style.getPropertyValue("--tile-rx"), "0deg");
    assert.equal(tileA.style.getPropertyValue("--tile-ry"), "0deg");
    assert.equal(tileB.dataset.tilting, "1");

    // Local opt-out resets active card and parallax immediately without owning FX classes.
    h.ctrl.setEnabled(false);
    assert.ok(!h.bodyEl.classList.contains("cinematic-effects-off"));
    assert.equal(tileB.dataset.tilting, undefined);
    assert.equal(tileB.style.getPropertyValue("--tile-glare-opacity"), "0");
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-bg-x"), "0px");
  } finally { h.cleanup(); }
});

test("FX Off and auto-pause from fx-controller disable parallax, tilt, and glare", () => {
  const h = createHarness();
  const tile = makeTile();
  h.gridEl.children.push(tile);
  try {
    h.pointerMove({ pointerType: "mouse", clientX: 120, clientY: 120, target: tile });
    h.flushRaf();
    assert.equal(tile.dataset.tilting, "1");
    assert.notEqual(h.htmlEl.style.getPropertyValue("--parallax-bg-x"), "0px");

    setFxMode("off");
    assert.equal(tile.dataset.tilting, undefined, "Off clears active tilt");
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-bg-x"), "0px", "Off clears parallax");
    h.pointerMove({ pointerType: "mouse", clientX: 180, clientY: 180, target: tile });
    assert.equal(h.rafs.size, 0, "no pointer RAF in Off");
    assert.equal(h.ctrl.isEnabled(), false);

    setFxMode("full");
    setPauseReason("test-pause", true);
    h.pointerMove({ pointerType: "mouse", clientX: 180, clientY: 180, target: tile });
    assert.equal(h.rafs.size, 0, "no pointer RAF while paused");
    setPauseReason("test-pause", false);
    h.advance(60);
    h.pointerMove({ pointerType: "mouse", clientX: 180, clientY: 180, target: tile });
    h.flushRaf();
    assert.equal(tile.dataset.tilting, "1", "tilt resumes after resume");
  } finally {
    setPauseReason("test-pause", false);
    setFxMode("full");
    h.cleanup();
  }
});

test("detached card tiles are never written to after grid rebuild", () => {
  const h = createHarness();
  const tile = makeTile();
  h.gridEl.children.push(tile);
  try {
    h.pointerMove({ pointerType: "mouse", clientX: 120, clientY: 120, target: tile });
    h.flushRaf();
    tile.isConnected = false;
    h.advance(60);
    h.pointerMove({ pointerType: "mouse", clientX: 180, clientY: 180, target: null });
    h.flushRaf();
    assert.equal(h.ctrl.hasPendingFrame(), false);
  } finally { h.cleanup(); }
});

test("Settings modal has one Visual effects control and fx-controller owns FX classes", () => {
  const fxControllerJs = readUi("modules/fx-controller.js");
  assert.ok(!modalsJs.includes('id="optCinematicEffects"'), "separate Cinematic effects checkbox removed");
  assert.ok(modalsJs.includes('id="optVisualEffects"'), "Visual effects select stays");
  assert.ok(modalsJs.includes('cinematicEffects: visualEffects !== "off"'), "legacy pref derives from visualEffects");
  assert.ok(!modalsJs.includes("setCinematicEffectsEnabled"));
  assert.ok(modalsJs.includes("setFxMode(state.prefs.visualEffects)"));
  assert.ok(modalsJs.includes('featureCheck("cinematic_mode", "Dim launcher chrome")'), "cinematic_mode semantics untouched");
  assert.ok(appJs.includes("initCinematicScene({ state })"));
  assert.ok(fxControllerJs.includes('classList.toggle("cinematic-paused"'));
  assert.ok(fxControllerJs.includes('classList.toggle("cinematic-effects-off"'));
  assert.ok(!sceneJs.includes('classList.toggle("cinematic-paused"'));
  assert.ok(!sceneJs.includes('classList.toggle("cinematic-effects-off"'));
  assert.ok(css.includes("body.cinematic-effects-off .cinematic-particles"));
  assert.ok(css.includes("body.cinematic-effects-off .game-tile .tile-art::after { opacity: 0; }"));
  assert.ok(css.includes(".cinematic-vignette { transform: none; }"));
  assert.ok(MAX_PARTICLES <= 8);
});

test("resizing below 760px resets parallax offsets and active card tilt", () => {
  const h = createHarness({ width: 1596, height: 942 });
  const tile = makeTile();
  h.gridEl.children.push(tile);
  try {
    h.pointerMove({ pointerType: "mouse", clientX: 120, clientY: 120, target: tile });
    h.flushRaf();
    assert.equal(tile.dataset.tilting, "1");
    assert.notEqual(h.htmlEl.style.getPropertyValue("--parallax-bg-x"), "0px");

    h.resize(390, 844);
    assert.equal(tile.dataset.tilting, undefined, "tilt cleared on narrow resize");
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-bg-x"), "0px");
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-glow-x"), "0px");
    assert.equal(h.htmlEl.style.getPropertyValue("--parallax-fg-x"), "0px");
    assert.equal(h.ctrl.hasPendingFrame(), false);
  } finally { h.cleanup(); }
});

test("repeated OFF/ON toggles do not accumulate listeners or pending frames", () => {
  const h = createHarness();
  try {
    const initialListeners = h.listenerCount();
    for (let i = 0; i < 10; i += 1) {
      h.pointerMove({ pointerType: "mouse", clientX: 200 + i * 20, clientY: 200, target: null });
      h.ctrl.setEnabled(false);
      assert.equal(h.ctrl.hasPendingFrame(), false);
      assert.equal(h.htmlEl.style.getPropertyValue("--parallax-bg-x"), "0px");
      h.ctrl.setEnabled(true);
    }
    assert.equal(h.listenerCount(), initialListeners, "listener count remains constant across toggles");
  } finally { h.cleanup(); }
});
