// Radial Cinematic Experience — static performance & safety contract tests.
// Run: node --test tools/test-cinematic-performance.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";

const readUi = (rel) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${rel}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const readRoot = (rel) =>
  readFileSync(new URL(`../${rel}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");

const html = readUi("index.html");
const css = readUi("styles.css");
const sceneJs = readUi("modules/cinematic-scene.js");
const hasPkg = existsSync(new URL("../package.json", import.meta.url));
const pkg = hasPkg ? readRoot("package.json") : "";

test("no heavy rendering dependencies, Canvas, WebGL, WebGPU, or setInterval added", () => {
  for (const forbidden of ["three", "babylon", "playcanvas", "webgl", "webgpu", "lottie", "getContext("]) {
    assert.ok(!sceneJs.toLowerCase().includes(forbidden), `forbidden term in cinematic-scene.js: ${forbidden}`);
  }
  assert.ok(!sceneJs.includes("setInterval"), "no setInterval for parallax");
  assert.ok(!sceneJs.includes("fetch(") && !sceneJs.includes("XMLHttpRequest"), "no network calls in scene controller");
  const canvases = html.match(/<canvas\b[^>]*>/gi) || [];
  assert.ok(canvases.every((tag) => tag.includes('id="lowerPingPulse"')), "only the hairline Lower the Ping! pulse canvas is allowed");
  if (pkg) {
    for (const dep of ["three", "babylon", "playcanvas", "lottie", "gsap", "framer-motion"]) {
      assert.ok(!pkg.toLowerCase().includes(dep), `no animation dependency in package.json: ${dep}`);
    }
  }
});

test("particle count is strictly bounded and purely decorative", () => {
  const motes = html.match(/class="cinematic-mote"/g) || [];
  assert.ok(motes.length <= 8, `expected <= 8 particles, found ${motes.length}`);
  const particleBlock = css.slice(css.indexOf(".cinematic-particles {"), css.indexOf("@keyframes cinematicMoteDrift"));
  assert.ok(particleBlock.includes("pointer-events: none"));
  assert.ok(!particleBlock.includes("filter: blur"), "particles must not use blur filters");
  assert.ok(!particleBlock.includes("box-shadow"), "particles must not use large shadows");
  assert.ok(html.includes('id="cinematicParticles" aria-hidden="true"'));
  assert.ok(html.includes('id="cinematicVignette" aria-hidden="true"'));
});

test("Wheel SVG and Details Panel never receive parallax or tilt transforms", () => {
  const cinematicCss = css.slice(css.indexOf("/* --- Radial Cinematic Experience"));
  assert.ok(!cinematicCss.includes("#wheelSvg"));
  assert.ok(!cinematicCss.includes(".wheel-svg"));
  assert.ok(!cinematicCss.includes(".game-card:hover"));
  assert.ok(!cinematicCss.includes("rotateX") || !cinematicCss.match(/\.game-card[^{]*\{[^}]*rotateX/));
  assert.ok(!cinematicCss.match(/\.topbar[^{]*\{[^}]*--parallax/));
  assert.ok(!cinematicCss.match(/\.statusbar[^{]*\{[^}]*--parallax/));
  assert.ok(!sceneJs.includes("wheelSvg"), "scene controller never touches wheelSvg");
});

test("will-change is scoped only to the actively tilted card, never all cards", () => {
  const cinematicCss = css.slice(css.indexOf("/* --- Radial Cinematic Experience"));
  assert.ok(!/\.game-tile\s*\{[^}]*will-change/.test(cinematicCss), "will-change must not be permanent on all tiles");
  assert.ok(cinematicCss.includes('.game-tile[data-tilting="1"]'), "temporary will-change scoped to active tile");
});

test("animations avoid filter/blur/backdrop-filter/layout keyframes", () => {
  const cinematicCss = css.slice(css.indexOf("/* --- Radial Cinematic Experience"));
  const keyframes = cinematicCss.match(/@keyframes\s+[\w-]+\s*\{[\s\S]*?\n\}/g) || [];
  assert.ok(keyframes.length >= 4, "expected cinematic keyframes");
  for (const kf of keyframes) {
    assert.ok(!/filter\s*:/.test(kf), `keyframe must not animate filter: ${kf}`);
    assert.ok(!/backdrop-filter\s*:/.test(kf), `keyframe must not animate backdrop-filter: ${kf}`);
    assert.ok(!/box-shadow\s*:/.test(kf), `keyframe must not animate box-shadow: ${kf}`);
    assert.ok(!/background-position\s*:/.test(kf), `keyframe must not animate background-position: ${kf}`);
    assert.ok(!/\b(width|height|top|left)\s*:/.test(kf), `keyframe must not animate layout props: ${kf}`);
  }
});

test("stacking contexts keep overlays, modals, menus, and dropdowns above scene layers", () => {
  const vignetteBlock = css.slice(css.indexOf(".cinematic-vignette {"), css.indexOf(".cinematic-vignette::before"));
  const particleBlock = css.slice(css.indexOf(".cinematic-particles {"), css.indexOf(".cinematic-mote {"));
  assert.ok(vignetteBlock.includes("z-index: 0") && vignetteBlock.includes("pointer-events: none"));
  assert.ok(particleBlock.includes("z-index: 0") && particleBlock.includes("pointer-events: none"));
  assert.ok(css.includes(".shell {\n  position: relative;\n  z-index: 1;"));
  assert.ok(css.includes(".advanced-overlay { position: fixed; z-index: 35;"));
  assert.ok(css.includes(".modal-overlay { position: fixed; z-index: 40;"));
  assert.ok(css.includes(".item-menu { position: fixed; z-index: 50;"));
  assert.ok(css.includes("z-index: 80;"), "dropdown listbox stays on top");
});

test("color palette preserves live --accent tokens without purple or blue theme injection", () => {
  const cinematicCss = css.slice(css.indexOf("/* --- Radial Cinematic Experience"));
  assert.ok(cinematicCss.includes("var(--accent)"));
  assert.ok(cinematicCss.includes("var(--accent-bright)"));
  assert.ok(!/#(?:7c3aed|8b5cf6|a855f7|6366f1|3b82f6|0070f3)/i.test(cinematicCss), "no purple/blue accent hexes");
  assert.ok(css.includes("--bg-charcoal: #0d1016;") && css.includes("--bg-deep: #08090d;"));
  assert.ok(css.includes("--accent: #e11d48;") && css.includes("--accent-bright: #f43f5e;"));
});
