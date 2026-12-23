// Launch ripple close timing + failure cleanup regression tests.
// Run: node --test tools/test-launch-fx.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const readUi = (rel) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${rel}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const { computeLaunchCloseDelay, getLaunchCloseDelay, triggerLaunchIgnition, resetLaunchIgnition } =
  await import("../crates/launcher-ui/ui/modules/launch-fx.js");
const ctrl = await import("../crates/launcher-ui/ui/modules/fx-controller.js");

function makeClassList() {
  const set = new Set();
  return {
    add: (...c) => c.forEach((x) => set.add(x)),
    remove: (...c) => c.forEach((x) => set.delete(x)),
    toggle(c, force) { if (force === undefined) { if (set.has(c)) set.delete(c); else set.add(c); } else if (force) set.add(c); else set.delete(c); },
    contains: (c) => set.has(c),
  };
}

function installEnv() {
  const origDoc = globalThis.document;
  const origSetTimeout = globalThis.setTimeout;
  const origClearTimeout = globalThis.clearTimeout;
  const origPerf = globalThis.performance;
  let timerSeq = 1;
  const timers = new Map();
  globalThis.setTimeout = (fn, ms) => { const id = timerSeq++; timers.set(id, { fn, ms }); return id; };
  globalThis.clearTimeout = (id) => { timers.delete(id); };
  const artBox = { classList: makeClassList() };
  const body = {
    children: [],
    appendChild(node) { this.children.push(node); node.parent = this; return node; },
  };
  const doc = {
    documentElement: { dataset: {} },
    body,
    getElementById(id) { return id === "artworkBox" ? artBox : null; },
    createElement() {
      return {
        className: "", style: {}, removed: false,
        remove() { this.removed = true; body.children = body.children.filter((n) => n !== this); },
      };
    },
  };
  globalThis.document = doc;
  let now = 0;
  globalThis.performance = { now: () => now };
  return {
    artBox, body, timers, doc,
    setNow(v) { now = v; },
    restore() {
      globalThis.document = origDoc;
      globalThis.setTimeout = origSetTimeout;
      globalThis.clearTimeout = origClearTimeout;
      globalThis.performance = origPerf;
    },
  };
}

test("close delay is max(130, 450 - elapsed) and 130ms when FX is Off", () => {
  assert.equal(computeLaunchCloseDelay(0, "full"), 450);
  assert.equal(computeLaunchCloseDelay(100, "full"), 350);
  assert.equal(computeLaunchCloseDelay(320, "subtle"), 130);
  assert.equal(computeLaunchCloseDelay(2000, "full"), 130);
  assert.equal(computeLaunchCloseDelay(0, "off"), 130);
  assert.equal(computeLaunchCloseDelay(50, "off"), 130);
});

test("getLaunchCloseDelay measures elapsed since click and forces 130ms in Off mode", () => {
  const env = installEnv();
  try {
    ctrl.setFxMode("full");
    env.setNow(1200);
    assert.equal(getLaunchCloseDelay(1000), 250);
    assert.equal(getLaunchCloseDelay(0), 130);
    ctrl.setFxMode("off");
    assert.equal(getLaunchCloseDelay(1180), 130);
  } finally {
    ctrl.setFxMode("full");
    env.restore();
  }
});

test("launch ripple is created with FX on, removed immediately on failure, and skipped Off", () => {
  const env = installEnv();
  const button = { getBoundingClientRect: () => ({ left: 10, top: 20, width: 100, height: 40 }) };
  try {
    ctrl.setFxMode("full");
    const clearZoom = triggerLaunchIgnition(button);
    assert.equal(env.body.children.length, 1, "ripple appended");
    const rip = env.body.children[0];
    assert.equal(rip.className, "launch-ripple");
    assert.equal(rip.style.left, "60px");
    assert.equal(rip.style.top, "40px");
    assert.ok(env.artBox.classList.contains("is-launching"));
    assert.ok([...env.timers.values()].some((t) => t.ms === 480), "ripple lifetime timer scheduled");
    assert.ok([...env.timers.values()].some((t) => t.ms === 8000), "game-launch pause timer scheduled");

    resetLaunchIgnition(clearZoom);
    assert.equal(env.body.children.length, 0, "failure removes ripple immediately");
    assert.equal(rip.removed, true);
    assert.ok(!env.artBox.classList.contains("is-launching"));
    assert.equal(env.timers.size, 0, "timers cleared on failure");

    const clear2 = triggerLaunchIgnition(button);
    const rippleTimer = [...env.timers.entries()].find(([, t]) => t.ms === 480);
    assert.ok(rippleTimer, "ripple timer exists");
    env.timers.delete(rippleTimer[0]);
    rippleTimer[1].fn();
    assert.equal(env.body.children.length, 0, "ripple self-removes after its lifetime");
    resetLaunchIgnition(clear2);

    ctrl.setFxMode("off");
    const clear3 = triggerLaunchIgnition(button);
    assert.equal(env.body.children.length, 0, "no ripple created when FX Off");
    assert.ok(!env.artBox.classList.contains("is-launching"));
    resetLaunchIgnition(clear3);
    assert.equal(env.timers.size, 0);
  } finally {
    ctrl.setFxMode("full");
    env.restore();
  }
});

test("navigation launches immediately and delays only the post-success close", () => {
  const nav = readUi("modules/navigation.js");
  const clickIdx = nav.indexOf("const clickedAt");
  const triggerIdx = nav.indexOf("triggerLaunchIgnition(button)");
  const invokeIdx = nav.indexOf('await invoke("launch_game"');
  assert.ok(clickIdx >= 0 && clickIdx < triggerIdx && triggerIdx < invokeIdx, "launch_game fires immediately after click/ignition");
  assert.ok(nav.includes('setTimeout(() => { clearZoom(); invoke("window_control", { action: "close" }).catch(() => {}); }, getLaunchCloseDelay(clickedAt));'));
  assert.ok(!nav.includes("}, 220)"), "old 220ms close timer removed");
  assert.ok(nav.includes("resetLaunchIgnition(clearZoom)"), "failure path cleans up ripple/zoom");
});
