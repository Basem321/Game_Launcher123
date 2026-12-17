// Regression: wheel and franchise pointer interactions are suppressed while a
// spin runs, and spin state always recovers on settlement or failure.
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
  };
  return el;
}

let reducedMotion = false;
let bridgeInvoke = async () => ({});
const heroUpdates = [];

globalThis.document = {
  readyState: "complete",
  documentElement: makeEl("html", "html"),
  body: makeEl("body", "body"),
  addEventListener() {},
  getElementById(id) {
    if (!elementsById.has(id)) elementsById.set(id, makeEl(id));
    return elementsById.get(id);
  },
  createElementNS(_ns, tag) { return makeEl("", tag); },
  createElement(tag) { return makeEl("", tag); },
};
globalThis.window = globalThis;
globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.getComputedStyle = () => ({ getPropertyValue: () => "#E11D48" });
globalThis.matchMedia = () => ({ matches: reducedMotion });
globalThis.requestAnimationFrame = () => 1;
globalThis.cancelAnimationFrame = () => {};
globalThis.Image = class { set src(_) {} };
globalThis.RadialBridge = {
  invoke: (cmd, args) => bridgeInvoke(cmd, args),
  updateHero: (payload) => heroUpdates.push(payload),
  stopVideo: () => {},
  convertFileSrc: (p) => p,
};

let state, wheelInteractionEnabled, renderWheel, renderDetails, spinToRandom, surpriseMe, setPage;

const read = (name) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/modules/${name}`, import.meta.url), "utf8")
    .replace(/\r\n/g, "\n");

function seedGames() {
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
  state.activeWheel = { name: "Games", source: "", center: "gamble", items: state.games };
  state.prefs = { spinEnabled: true, soundsEnabled: false, slideArtwork: false };
  state.features = {};
  state.mediaCache = { g0: {}, g1: {}, g2: {}, g3: {} };
  state.localArtCache = { g0: "", g1: "", g2: "", g3: "" };
  state.iconCache = {
    "c:\\games\\alpha.exe": "data:image/png;base64,AA==",
    "c:\\games\\alpha_dlc.exe": "data:image/png;base64,AA==",
    "c:\\games\\beta.exe": "data:image/png;base64,AA==",
    "c:\\games\\gamma.exe": "data:image/png;base64,AA==",
    "c:\\games\\delta.exe": "data:image/png;base64,AA==",
  };
  state.page = 0;
  state.selected = 0;
  state.hoveredIndex = null;
  state.hoveredFranchise = null;
  state.spinInProgress = false;
  return games;
}

before(async () => {
  ({ state, wheelInteractionEnabled } = await import("../crates/launcher-ui/ui/modules/state.js"));
  ({ renderWheel, renderDetails } = await import("../crates/launcher-ui/ui/modules/wheel-render.js"));
  ({ spinToRandom } = await import("../crates/launcher-ui/ui/modules/spin.js"));
  ({ surpriseMe, setPage } = await import("../crates/launcher-ui/ui/modules/navigation.js"));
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

  // Keyboard activation on franchise/slice remains separate and functional.
  franchiseGroups()[0].dispatch("keydown", { key: "Enter" });
  assert.deepEqual(launches, ["g0_dlc"], "keyboard Enter on franchise still works");
  launches.length = 0;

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

  // 3. Unexpected renderWheel exception during cleanup still clears state.spinInProgress.
  reducedMotion = true;
  bridgeInvoke = () => Promise.resolve({ targetSlice: 0, totalDurationSeconds: 0.5 });
  const throwingHandlers = {
    ...handlers,
    setPage: () => { throw new Error("boom"); },
  };
  await spinToRandom(games, throwingHandlers, 0).catch(() => {});
  assert.equal(state.spinInProgress, false, "spin flag never permanently locked on render error");
  assert.equal(wheelInteractionEnabled(), true);
});
