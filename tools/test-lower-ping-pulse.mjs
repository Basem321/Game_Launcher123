// Lower the Ping! pulse honesty/static-line tests.
// Run: node --test tools/test-lower-ping-pulse.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const readUi = (rel) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${rel}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const pulseSrc = readUi("modules/lower-ping-pulse.js");
const fx = readUi("fx-polish.css");
const html = readUi("index.html");

function makeCtx() {
  const calls = [];
  return {
    calls,
    clearRect: (...a) => calls.push(["clearRect", ...a]),
    beginPath: () => calls.push(["beginPath"]),
    moveTo: (...a) => calls.push(["moveTo", ...a]),
    lineTo: (...a) => calls.push(["lineTo", ...a]),
    stroke: () => calls.push(["stroke"]),
    setTransform: () => {},
    createLinearGradient: () => ({ addColorStop() {} }),
    _style: {},
  };
}

function installEnv() {
  const origDoc = globalThis.document;
  const origWin = globalThis.window;
  const origRaf = globalThis.requestAnimationFrame;
  const origCancel = globalThis.cancelAnimationFrame;
  const origGetComputedStyle = globalThis.getComputedStyle;
  const origMatchMedia = globalThis.matchMedia;
  const ctx = makeCtx();
  const canvas = {
    width: 0, height: 0,
    getBoundingClientRect: () => ({ width: 160, height: 28 }),
    getContext: () => ctx,
  };
  globalThis.document = {
    documentElement: { dataset: {} },
    body: { classList: { contains: () => false, toggle() {} } },
    getElementById(id) { return id === "lowerPingPulse" ? canvas : null; },
  };
  globalThis.window = { devicePixelRatio: 1 };
  globalThis.getComputedStyle = () => ({ getPropertyValue: (name) => (name === "--accent-rgb" ? "225, 29, 72" : "") });
  globalThis.matchMedia = () => ({ matches: false, addEventListener() {}, removeEventListener() {} });
  let rafSeq = 1;
  const rafs = new Map();
  let scheduled = 0;
  globalThis.requestAnimationFrame = (fn) => { scheduled += 1; const id = rafSeq++; rafs.set(id, fn); return id; };
  globalThis.cancelAnimationFrame = (id) => { rafs.delete(id); };
  return {
    ctx, canvas, rafs,
    get scheduled() { return scheduled; },
    flush(now) {
      const entries = [...rafs.entries()];
      rafs.clear();
      for (const [, fn] of entries) fn(now);
    },
    restore() {
      globalThis.document = origDoc;
      globalThis.window = origWin;
      globalThis.requestAnimationFrame = origRaf;
      globalThis.cancelAnimationFrame = origCancel;
      globalThis.getComputedStyle = origGetComputedStyle;
      globalThis.matchMedia = origMatchMedia;
    },
  };
}

const pulse = await import("../crates/launcher-ui/ui/modules/lower-ping-pulse.js");
const ctrl = await import("../crates/launcher-ui/ui/modules/fx-controller.js");

test("static line at idle and active until pushLowerPingEvent receives a real event", () => {
  const env = installEnv();
  try {
    ctrl.setFxMode("full");
    pulse.initLowerPingPulse();
    assert.equal(env.scheduled, 0, "init schedules no rAF");
    pulse.setLowerPingPulseActive(false);
    assert.equal(env.rafs.size, 0);
    pulse.setLowerPingPulseActive(true);
    assert.equal(env.rafs.size, 0, "active state alone is still the static line");
    assert.equal(env.scheduled, 0, "no rAF without a real Guard event");
    const lastStatic = env.ctx.calls.filter((c) => c[0] === "lineTo");
    assert.ok(lastStatic.length >= 1, "static baseline drawn");
    assert.equal(env.rafs.size, 0);

    pulse.pushLowerPingEvent(0.8);
    assert.equal(env.rafs.size, 1, "real event starts a bounded trace animation");
    assert.ok(env.scheduled >= 1);

    let now = 1000;
    for (let i = 0; i < 40 && env.rafs.size > 0; i += 1) {
      now += 80;
      pulse.pushLowerPingEvent(0); // zero magnitude must not fabricate/restart anything
      env.flush(now);
    }
    assert.equal(env.rafs.size, 0, "event trace decays and returns to no rAF loop");
    const traceFrame = env.ctx.calls.filter((c) => c[0] === "lineTo").length;
    assert.ok(traceFrame > lastStatic.length, "real event produced a multi-point trace");
    const callsAfter = env.scheduled;
    env.flush(now + 500);
    assert.equal(env.scheduled, callsAfter, "no further rAF scheduling after decay");
  } finally {
    ctrl.setFxMode("full");
    env.restore();
  }
});

test("events are ignored when not active, paused, or FX Off", () => {
  const env = installEnv();
  try {
    ctrl.setFxMode("full");
    pulse.setLowerPingPulseActive(false);
    pulse.initLowerPingPulse();
    pulse.pushLowerPingEvent(1);
    assert.equal(env.scheduled, 0, "inactive ignores events");

    pulse.setLowerPingPulseActive(true);
    ctrl.setFxMode("off");
    pulse.pushLowerPingEvent(1);
    assert.equal(env.rafs.size, 0, "FX Off ignores events");

    ctrl.setFxMode("full");
    ctrl.setPauseReason("test-pause", true);
    pulse.pushLowerPingEvent(1);
    assert.equal(env.rafs.size, 0, "paused ignores events");
    ctrl.setPauseReason("test-pause", false);
    pulse.setLowerPingPulseActive(false);
  } finally {
    ctrl.setPauseReason("test-pause", false);
    ctrl.setFxMode("full");
    env.restore();
  }
});

test("pulse source has no synthetic heartbeat and radar only spins when active", () => {
  assert.ok(!pulseSrc.includes("nextSample"), "synthetic heartbeat removed");
  assert.ok(!pulseSrc.includes("Math.sin"), "no fabricated heartbeat waveform");
  assert.ok(pulseSrc.includes("if (clamped <= 0 || !guardActive || isFxPaused() || getFxMode() === \"off\") return;"));
  assert.ok(pulseSrc.includes("else drawStaticBaseline();") || pulseSrc.includes("drawStaticBaseline();"));
  const activeRule = fx.slice(fx.indexOf('.lower-ping-row[data-state="active"] .lower-ping-radar {'));
  assert.ok(activeRule.slice(0, activeRule.indexOf("}")).includes("animation: radarSpin"));
  assert.ok(!/\[data-state="needs-guard"\][^{]*\.lower-ping-radar/.test(fx), "needs-guard radar never spins");
  assert.ok(!/needs-guard[\s\S]{0,80}radarSpin/.test(fx));
  assert.ok(!/\b\d+\s*ms\b/.test(html.slice(html.indexOf('id="lowerPingRow"'), html.indexOf('id="lowerPingRow"') + 2000)), "no fabricated ping ms number in Lower the Ping copy");
  assert.ok(html.includes("no base ISP or server ping improvement is claimed"));
});
