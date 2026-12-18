// Regression & API consumer tests for hero-media.js and hero.html:
// delayed/out-of-order responses, game switching mid-load, AppID isolation,
// invalid/unsupported video URLs, video error fallback, and stopVideo cleanup.
// Run: node --test tools/test-hero-media-consumer.mjs
import { before, test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const elementsById = new Map();
const imageProbes = [];

function makeEl(id = "") {
  return {
    id,
    style: { opacity: "0", display: "", backgroundImage: "", setProperty() {} },
    dataset: {},
    listeners: {},
    textContent: "",
    innerHTML: "",
    hidden: false,
    classList: {
      set: new Set(),
      add(...c) { c.forEach((x) => this.set.add(x)); },
      remove(...c) { c.forEach((x) => this.set.delete(x)); },
      toggle(c, f) { if (f) this.set.add(c); else this.set.delete(c); },
      contains(c) { return this.set.has(c); },
    },
    addEventListener(type, fn) { (this.listeners[type] ||= []).push(fn); },
    setAttribute() {},
    getAttribute() { return null; },
    removeAttribute() {},
    querySelectorAll: () => [],
  };
}

globalThis.document = {
  readyState: "complete",
  documentElement: makeEl("html"),
  body: makeEl("body"),
  addEventListener() {},
  getElementById(id) {
    if (!elementsById.has(id)) elementsById.set(id, makeEl(id));
    return elementsById.get(id);
  },
};
globalThis.window = globalThis;
globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.getComputedStyle = () => ({ getPropertyValue: () => "#E11D48" });
globalThis.Image = class {
  constructor() {
    this.naturalWidth = 0;
    this.naturalHeight = 0;
    this._src = "";
    imageProbes.push(this);
  }
  set src(v) { this._src = v; }
  get src() { return this._src; }
};

let bridgeInvoke = async () => ({});
const heroUpdates = [];
let stopVideoCalls = 0;

globalThis.RadialBridge = {
  invoke: (cmd, args) => bridgeInvoke(cmd, args),
  updateHero: (payload) => heroUpdates.push(payload),
  stopVideo: () => { stopVideoCalls += 1; },
  convertFileSrc: (p) => p,
};

let state, mediaFor, requestMedia, safeVideoUrl, setBackdrop, updateHero;

before(async () => {
  ({ state } = await import("../crates/launcher-ui/ui/modules/state.js"));
  ({ mediaFor, requestMedia, safeVideoUrl, setBackdrop, updateHero } =
    await import("../crates/launcher-ui/ui/modules/hero-media.js"));
});

test("safeVideoUrl allows http(s) and youtube ids while blocking unsafe schemes", () => {
  assert.equal(safeVideoUrl("https://cdn.example.com/v.mp4", "mp4"), "https://cdn.example.com/v.mp4");
  assert.equal(safeVideoUrl("http://127.0.0.1:8791/v.mp4", "mp4"), "http://127.0.0.1:8791/v.mp4");
  assert.equal(safeVideoUrl("dQw4w9WgXcQ", "youtube"), "dQw4w9WgXcQ");
  assert.equal(safeVideoUrl("javascript:alert(1)", "mp4"), "");
  assert.equal(safeVideoUrl("file:///C:/Windows/win.ini", "mp4"), "");
  assert.equal(safeVideoUrl("blob:https://example.com/123", ""), "");
});

test("out-of-order and rejected responses never clobber the newly selected game", async () => {
  const gameA = { UniqueId: "steam_10", Name: "Game A", SteamAppId: "10" };
  const gameB = { UniqueId: "steam_20", Name: "Game B", SteamAppId: "20" };
  state.games.splice(0, state.games.length, gameA, gameB);
  state.wheelItems = state.games;
  state.visibleGames = [...state.games];
  state.page = 0;
  state.selected = 0;
  state.hoveredIndex = null;
  state.hoveredFranchise = null;
  state.autoCollections = [];
  state.mediaCache = {};
  state.pendingMedia.clear();
  document.getElementById("gameDesc").textContent = "Loading B";

  const deferred = {};
  bridgeInvoke = (cmd, args) => {
    if (cmd === "resolve_game_media") {
      return new Promise((resolve, reject) => {
        deferred[args.uniqueId] = { resolve, reject };
      });
    }
    return Promise.resolve({});
  };

  let renders = 0;
  const callbacks = {
    setPage() {},
    renderWheel() { renders += 1; },
    renderDetails() { renders += 1; },
  };

  requestMedia(gameA, false, callbacks);
  // User immediately switches to Game B before Game A returns.
  state.selected = 1;
  requestMedia(gameB, false, callbacks);

  // Game B resolves first, then Game A resolves late.
  deferred.steam_20.resolve({ Title: "Game B", AppId: "20", HeroUrl: "https://cdn.example.com/b.jpg" });
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(renders, 2, "Game B rendered");
  const rendersAfterB = renders;

  deferred.steam_10.resolve({ Title: "Game A", AppId: "10", HeroUrl: "https://cdn.example.com/a.jpg" });
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(renders, rendersAfterB, "late Game A response did not re-render over Game B");

  // Also check late rejection from a third game while Game B stays displayed.
  const gameC = { UniqueId: "steam_30", Name: "Game C", SteamAppId: "30" };
  state.visibleGames.push(gameC);
  state.selected = 2;
  requestMedia(gameC, false, callbacks);
  state.selected = 1; // switch back to Game B
  document.getElementById("gameDesc").textContent = "Game B description";
  deferred.steam_30.reject(new Error("network down"));
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(document.getElementById("gameDesc").textContent, "Game B description");

  // Identity guard refuses mismatched AppId cache entry.
  state.mediaCache.steam_20 = { AppId: "999", HeroUrl: "https://evil.example/wrong.jpg" };
  assert.deepEqual(mediaFor(gameB), {});
});

test("setBackdrop ignores stale image completions after switching games", () => {
  imageProbes.length = 0;
  state.currentBackdropUrl = "";
  state.backdropRequest = 0;
  const layerA = document.getElementById("gameBackdropA");
  const layerB = document.getElementById("gameBackdropB");
  layerA.style.backgroundImage = "";
  layerB.style.backgroundImage = "";

  setBackdrop("https://cdn.example.com/a.jpg");
  const probeA = imageProbes.at(-1);
  setBackdrop("https://cdn.example.com/b.jpg");
  const probeB = imageProbes.at(-1);

  probeB.naturalWidth = 1920;
  probeB.naturalHeight = 1080;
  probeB.onload();
  const bgAfterB = layerB.style.backgroundImage || layerA.style.backgroundImage;
  assert.ok(bgAfterB.includes("b.jpg"));

  // Late Game A onload must be ignored.
  probeA.naturalWidth = 1920;
  probeA.naturalHeight = 1080;
  probeA.onload();
  assert.ok(!(layerA.style.backgroundImage + layerB.style.backgroundImage).includes("a.jpg"));
});

test("hero.html suppresses unsupported video URLs, handles video error fallback, and cancels on stopVideo", async () => {
  const html = readFileSync(new URL("../crates/launcher-ui/ui/hero.html", import.meta.url), "utf8");
  const scripts = [...html.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/gi)].map((m) => m[1]);
  const inlineScript = scripts.at(-1);
  assert.ok(inlineScript && inlineScript.includes("window.updateHero"));

  const heroEls = new Map();
  function mk(id = "") {
    return {
      id,
      style: { cssText: "", display: "", width: "", left: "", setProperty() {} },
      attrs: {},
      listeners: {},
      textContent: "",
      paused: true,
      muted: true,
      volume: 0.7,
      duration: 0,
      currentTime: 0,
      src: "",
      parentElement: { insertBefore() {} },
      classList: {
        set: new Set(),
        add(c) { this.set.add(c); },
        remove(c) { this.set.delete(c); },
        toggle(c, f) { if (f) this.set.add(c); else this.set.delete(c); },
        contains(c) { return this.set.has(c); },
      },
      addEventListener(t, fn) { (this.listeners[t] ||= []).push(fn); },
      emit(t, ev = {}) { (this.listeners[t] || []).forEach((fn) => fn(ev)); },
      setAttribute(k, v) { this.attrs[k] = String(v); },
      getAttribute(k) { return this.attrs[k] ?? (this.src && k === "src" ? this.src : null); },
      removeAttribute(k) { delete this.attrs[k]; if (k === "src") this.src = ""; },
      remove() {},
      pause() { this.paused = true; },
      load() {},
      closest: () => null,
      appendChild() {},
    };
  }

  const sandbox = {
    window: null,
    parent: null,
    addEventListener() {},
    document: {
      documentElement: mk("html"),
      fullscreenElement: null,
      getElementById(id) {
        if (!heroEls.has(id)) heroEls.set(id, mk(id));
        return heroEls.get(id);
      },
      createElement: () => mk("created"),
      createTextNode: (t) => ({ nodeType: 3, textContent: String(t) }),
      addEventListener() {},
      exitFullscreen: () => Promise.resolve(),
    },
    location: { origin: "http://tauri.localhost" },
    localStorage: { getItem: () => null, setItem() {} },
    Hls: { isSupported: () => false, Events: { MANIFEST_PARSED: "mp", ERROR: "err" } },
    setTimeout,
    clearTimeout,
    setInterval,
    clearInterval,
    performance: { now: () => Date.now() },
    URL,
  };
  sandbox.window = sandbox;
  vm.runInNewContext(inlineScript, sandbox);

  // 1. Unsafe scheme videoUrl is dropped, falling back to poster only.
  sandbox.window.updateHero({
    title: "Unsafe Video Game",
    posterUrl: "https://cdn.example.com/poster.jpg",
    videoUrl: "file:///C:/secret.mp4",
    videoType: "mp4",
  });
  await new Promise((r) => setTimeout(r, 70));
  assert.equal(heroEls.get("videoPlayer").src, "");
  assert.equal(heroEls.get("controlsBar").style.display, "none");

  // 2. Supported videoUrl that errors at playback falls back to poster-only UI.
  sandbox.window.updateHero({
    title: "Broken Trailer",
    posterUrl: "https://cdn.example.com/poster.jpg",
    videoUrl: "https://cdn.example.com/expired.mp4",
    videoType: "mp4",
  });
  await new Promise((r) => setTimeout(r, 70));
  assert.equal(heroEls.get("videoPlayer").src, "https://cdn.example.com/expired.mp4");
  assert.equal(heroEls.get("controlsBar").style.display, "flex");
  heroEls.get("videoPlayer").emit("error");
  assert.equal(heroEls.get("controlsBar").style.display, "none");
  assert.equal(heroEls.get("playOverlayBtn").style.display, "none");
  assert.equal(heroEls.get("posterImg").style.display, "block");

  // 3. stopVideo cancels pending debounced updateHero.
  sandbox.window.updateHero({ title: "Should Not Land", posterUrl: "https://cdn.example.com/x.jpg" });
  sandbox.window.stopVideo();
  await new Promise((r) => setTimeout(r, 70));
  assert.equal(heroEls.get("posterImg").style.display, "none");
  assert.equal(heroEls.get("posterImg").src, "");
});
