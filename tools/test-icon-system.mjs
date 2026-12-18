// Icon system contract: every functional UI icon is an individual 24x24
// currentColor SVG under ui/assets/icons/, rendered through one registry
// (assets/icons.js) that is generated from those files. No inline SVG icons,
// no unicode/emoji glyphs, no raster icons, no network fetches.
// Run: node --test tools/test-icon-system.mjs
import { test, before } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const uiRoot = path.join(repoRoot, "crates", "launcher-ui", "ui");
const iconDir = path.join(uiRoot, "assets", "icons");
const read = (relative) => readFileSync(path.join(uiRoot, relative), "utf8");

const indexHtml = read("index.html");
const heroHtml = read("hero.html");
const styles = read("styles.css");
const registrySource = read("assets/icons.js");
const facade = read("modules/icons.js");
const iconFiles = readdirSync(iconDir).filter((f) => f.endsWith(".svg")).sort();
const iconNames = iconFiles.map((f) => f.slice(0, -4));

const svgSources = iconFiles.map((file) => ({ file, source: readFileSync(path.join(iconDir, file), "utf8") }));

function walkJs(dir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walkJs(full, out);
    else if (entry.name.endsWith(".js")) out.push(full);
  }
  return out;
}

test("icon assets are individual, minimal, theme-aware 24x24 SVGs", () => {
  assert.ok(iconFiles.length >= 40, `expected the full icon set, found ${iconFiles.length}`);
  for (const { file, source } of svgSources) {
    assert.match(source, /^<svg\b[^>]*viewBox="0 0 24 24"[^>]*>[\s\S]*<\/svg>\s*$/,
      `${file} must have a 24x24 viewBox root`);
    assert.match(source, /stroke="currentColor"/, `${file} must stroke with currentColor`);
    assert.match(source, /fill="none"/, `${file} must not rely on a default fill`);
    assert.match(source, /stroke-width="[\d.]+"/, `${file} must declare a stroke width`);
    assert.match(source, /stroke-linecap="round"/, `${file} must use round caps`);
    assert.match(source, /stroke-linejoin="round"/, `${file} must use round joins`);
    // No hardcoded colours: only currentColor / none / transparent allowed.
    for (const m of source.matchAll(/(?:fill|stroke|stop-color|color)="([^"]+)"/g)) {
      assert.match(m[1], /^(currentColor|none|transparent)$/, `${file} hardcodes colour ${m[1]}`);
    }
    assert.doesNotMatch(source, /#[0-9a-fA-F]{3,8}\b|rgba?\(|hsla?\(/, `${file} must not embed hex/rgb colours`);
    // No raster, external references, scripts, or text glyphs.
    assert.doesNotMatch(source, /<image\b|<script\b|<text\b|<foreignObject\b|href=|xlink:|url\(|data:|https?:\/\/(?!www\.w3\.org\/2000\/svg)/,
      `${file} must be self-contained vector markup`);
    assert.doesNotMatch(source, /<style\b|class=/, `${file} must not carry its own styling`);
  }
});

test("registry matches the SVG sources (run: node tools/gen-icons.mjs)", () => {
  assert.ok(registrySource.includes("// <icons:registry>") && registrySource.includes("// </icons:registry>"));
  for (const { file, source } of svgSources) {
    const name = file.slice(0, -4);
    const body = source.trim().match(/^<svg\b[^>]*>([\s\S]*)<\/svg>$/)[1].replace(/\s*\n\s*/g, "").trim();
    assert.ok(registrySource.includes(`"${name}": '${body}'`), `registry out of sync for ${file}`);
  }
});

test("registry embeds no network access and is a classic self-contained script", () => {
  assert.doesNotMatch(registrySource, /\bfetch\s*\(|XMLHttpRequest|import\s*\(|WebSocket|sendBeacon/);
  assert.doesNotMatch(registrySource, /https?:\/\/(?!www\.w3\.org\/2000\/svg)/);
});

let api;
before(async () => {
  await import("../crates/launcher-ui/ui/assets/icons.js");
  api = globalThis.RadialIcons;
});

test("registry exposes the shared API and every asset name", () => {
  assert.ok(api, "globalThis.RadialIcons must be registered");
  for (const fn of ["svg", "has", "body", "names", "hydrate"]) assert.equal(typeof api[fn], "function");
  for (const name of iconNames) assert.ok(api.has(name), `${name} missing from registry`);
  assert.equal(api.has("does-not-exist"), false);
  assert.equal(api.svg("does-not-exist"), "", "unknown names must render nothing");
  assert.equal(api.svg("../evil"), "");
});

test("hydrate() fills slots once and leaves default sizing to CSS", () => {
  const makeNode = (attrs) => ({
    innerHTML: "",
    style: { setProperty(k, v) { this[k] = v; } },
    getAttribute: (k) => (k in attrs ? attrs[k] : null),
    setAttribute: (k, v) => { attrs[k] = v; },
  });
  const plain = makeNode({ "data-icon": "play" });
  const sized = makeNode({ "data-icon": "play", "data-icon-size": "20" });
  const missing = makeNode({ "data-icon": "nope" });
  globalThis.document = { readyState: "complete" };
  try {
    api.hydrate({ querySelectorAll: () => [plain, sized, missing] });
  } finally {
    delete globalThis.document;
  }
  assert.match(plain.innerHTML, /^<svg /, "slot must receive the registry SVG");
  assert.equal(plain.getAttribute("data-icon-ready"), "1");
  assert.equal(plain.style["--icon-size"], undefined, "missing data-icon-size must not force an inline size");
  assert.equal(sized.style["--icon-size"], "20px");
  assert.equal(missing.innerHTML, "", "unknown names must stay empty");
  assert.equal(missing.getAttribute("data-icon-ready"), "missing");
});

test("svg() output is accessible by default and theme-driven", () => {
  const markup = api.svg("play");
  assert.match(markup, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 24 24"/);
  assert.match(markup, /stroke="currentColor"/);
  assert.match(markup, /class="icon-svg icon-play"/);
  assert.match(markup, /aria-hidden="true"/, "decorative icons must be hidden from AT");
  assert.match(markup, /focusable="false"/);
  assert.doesNotMatch(markup, /role="img"/);

  const labelled = api.svg("play", { label: 'Play "Game"', size: 20, className: "x y" });
  assert.match(labelled, /role="img" aria-label="Play &quot;Game&quot;"/);
  assert.match(labelled, /style="--icon-size:20px"/);
  assert.match(labelled, /class="icon-svg icon-play x y"/);
  assert.doesNotMatch(labelled, /aria-hidden/);

  // Size is clamped to a sane range.
  assert.match(api.svg("play", { size: 999 }), /--icon-size:64px/);
  assert.match(api.svg("play", { size: 1 }), /--icon-size:8px/);
  assert.match(api.svg("play", { size: "abc" }), /^<svg (?![^>]*--icon-size)/);
});

test("static markup only references registered icon names", () => {
  for (const [label, html] of [["index.html", indexHtml], ["hero.html", heroHtml]]) {
    const used = [...html.matchAll(/data-icon="([^"]+)"/g)].map((m) => m[1]);
    assert.ok(used.length > 0, `${label} must use data-icon placeholders`);
    for (const name of used) assert.ok(api.has(name), `${label} references unknown icon "${name}"`);
    for (const m of html.matchAll(/data-dd-icon="([^"]+)"/g)) {
      assert.ok(api.has(m[1]), `${label} references unknown dropdown icon "${m[1]}"`);
    }
  }
});

test("JavaScript modules only request registered icon names", () => {
  const callRe = /(?:iconSvg|createIcon|setIcon)\(\s*"([a-z0-9-]+)"/g;
  const propRe = /\bicon:\s*"([a-z0-9-]+)"/g;
  const summaryRe = /setSummaryState\(\s*"([a-z0-9-]+)"/g;
  for (const file of walkJs(uiRoot)) {
    const source = readFileSync(file, "utf8");
    for (const re of [callRe, propRe, summaryRe]) {
      for (const m of source.matchAll(re)) {
        assert.ok(api.has(m[1]), `${path.relative(uiRoot, file)} uses unknown icon "${m[1]}"`);
      }
    }
  }
  // Context-menu tuples in modals.js: [icon, label, action]
  const modals = read("modules/modals.js");
  for (const m of modals.matchAll(/\[\s*"(pin-off|pin|refresh|edit|folder|eye-off|settings)",/g)) {
    assert.ok(api.has(m[1]), `modals.js context menu uses unknown icon "${m[1]}"`);
  }
});

test("every icon asset is actually referenced by the UI", () => {
  const haystack = [
    indexHtml, heroHtml, facade,
    ...walkJs(uiRoot).filter((f) => !f.includes(`${path.sep}assets${path.sep}`)).map((f) => readFileSync(f, "utf8")),
  ].join("\n");
  for (const name of iconNames) {
    const re = new RegExp(`["']${name}["']|data-icon="${name}"|data-dd-icon="${name}"`);
    assert.match(haystack, re, `assets/icons/${name}.svg is not referenced anywhere`);
  }
});

test("no legacy glyphs, emoji, or inline icon SVGs remain in the UI shell", () => {
  const legacy = ["◎", "▦", "✿", "ⓘ", "✎", "↻", "◉", "📌", "🕒", "⋯", "▶", "⏸", "🔇", "🔊", "⛶", "⚙", "✕", "✓", "🎮", "🔍"];
  for (const [label, html] of [["index.html", indexHtml], ["hero.html", heroHtml]]) {
    for (const glyph of legacy) assert.ok(!html.includes(glyph), `${label} still contains glyph ${glyph}`);
    // Only the game wheel (#wheelSvg) may be an inline <svg> in the shell.
    const svgs = [...html.matchAll(/<svg\b[^>]*>/g)];
    for (const m of svgs) assert.match(m[0], /id="wheelSvg"/, `${label} contains an inline <svg> icon`);
  }
  for (const name of ["info-symbol", "gift-icon"]) {
    assert.ok(!indexHtml.includes(name) && !styles.includes(name), `${name} legacy hook must be gone`);
  }
  assert.doesNotMatch(styles, /::after\s*\{\s*content:\s*"✓"/, "dropdown check must be an icon, not a glyph");
  assert.ok(!styles.includes(".nav-tab svg") && !styles.includes(".settings-btn svg"), "nav/window controls must style .icon, not raw svg");
});

test("both HTML entries load the registry locally before their scripts", () => {
  for (const [label, html] of [["index.html", indexHtml], ["hero.html", heroHtml]]) {
    const tag = html.indexOf('<script src="./assets/icons.js"></script>') >= 0
      ? '<script src="./assets/icons.js"></script>'
      : '<script src="assets/icons.js"></script>';
    const at = html.indexOf(tag);
    assert.ok(at > 0, `${label} must load assets/icons.js as a classic script`);
    const moduleAt = html.search(/<script (type="module" src="\.\/app\.js"|src="assets\/icons\.js")/);
    assert.ok(at <= moduleAt, `${label} must load icons.js before app/other scripts`);
    assert.doesNotMatch(html, /<link[^>]+icons?[^>]*\.(woff2?|ttf|otf)/i, `${label} must not use icon fonts`);
  }
  assert.match(heroHtml, /<script src="assets\/icons\.js"><\/script>[\s\S]*<script src="hls\.min\.js"><\/script>/);
});

test("shared CSS sizes icons through one variable and keeps them decorative", () => {
  assert.match(styles, /\.icon\s*\{[^}]*display:\s*inline-flex/);
  assert.match(styles, /\.icon-svg\s*\{[^}]*width:\s*var\(--icon-size/);
  assert.match(styles, /\.icon-svg\s*\{[^}]*height:\s*var\(--icon-size/);
  assert.match(styles, /\.icon[^{]*\{[^}]*pointer-events:\s*none/);
  assert.match(styles, /@keyframes iconSpin/);
  assert.match(styles, /\.is-busy \.icon-svg/);
  // Reduced motion neutralises the busy spinner too.
  assert.match(styles, /prefers-reduced-motion:\s*reduce/);
});

test("icon facade stays a thin wrapper over the registry", () => {
  for (const fn of ["iconSvg", "createIcon", "setIcon", "setButtonContent", "hydrateIcons"]) {
    assert.ok(facade.includes(`export function ${fn}`), `missing facade export ${fn}`);
  }
  assert.match(facade, /import "\.\.\/assets\/icons\.js"/);
  const code = facade.replace(/\/\/[^\n]*/g, "");
  assert.doesNotMatch(code, /<svg|<path|innerHTML\s*=\s*["'`]<svg/, "facade must not inline SVG markup");
});
