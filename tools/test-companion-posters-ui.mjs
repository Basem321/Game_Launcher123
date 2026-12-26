// Companion launcher + 2:3 poster UI contract tests:
// "Launcher" label, "Not a launcher" menu action, HTML/CSS poster title for
// tiers 5/6 (max 3 lines, RTL-safe Arabic titles), built-poster upgrade
// rechecks, and companion media inheritance past the AppId identity guard.
// Run: node --test tools/test-companion-posters-ui.mjs
import { before, test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${relative}`, import.meta.url), "utf8");
const styles = read("styles.css");
const cardsSrc = read("modules/cards.js");
const overlaysSrc = read("modules/card-overlays.js");
const companionsSrc = read("modules/companions.js");
const artworkSrc = read("modules/card-artwork.js");
const modalsSrc = read("modules/modals.js");
const wheelSrc = read("modules/wheel-render.js");

const listeners = {};
const dispatched = [];
globalThis.window = globalThis;
globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.getComputedStyle = () => ({ getPropertyValue: () => "#E11D48" });
globalThis.Image = class { constructor() { this.naturalWidth = 0; this.naturalHeight = 0; } };
globalThis.CustomEvent = class { constructor(type, init) { this.type = type; this.detail = init?.detail; } };
globalThis.document = {
  readyState: "complete",
  documentElement: {},
  body: { classList: { add() {}, remove() {}, toggle() {}, contains: () => false } },
  addEventListener(type, fn) { (listeners[type] ||= []).push(fn); },
  dispatchEvent(event) { dispatched.push(event); return true; },
  getElementById: () => null,
  querySelectorAll: () => [],
  querySelector: () => null,
  createElement: () => ({ style: {}, dataset: {}, classList: { add() {}, remove() {}, toggle() {} }, append() {}, appendChild() {}, addEventListener() {} }),
};

let state, companions, mediaFor, applyPosterTitle;

before(async () => {
  state = (await import("../crates/launcher-ui/ui/modules/state.js")).state;
  companions = await import("../crates/launcher-ui/ui/modules/companions.js");
  ({ mediaFor } = await import("../crates/launcher-ui/ui/modules/hero-media.js"));
  ({ applyPosterTitle } = await import("../crates/launcher-ui/ui/modules/card-artwork.js"));
});

test("companion lookup exposes the Launcher label and resolves by unique id or name", () => {
  companions.applyCompanions({
    Reg_yharnam: { baseUniqueId: "FS_bloodborne", baseName: "Bloodborne", label: "Launcher", inLibrary: true },
  });
  const comp = { UniqueId: "Reg_yharnam", Name: "Yharnam Together: Bloodborne Seamless Co-op" };
  assert.equal(companions.isCompanion(comp), true);
  assert.equal(companions.companionLabel(comp), "Launcher");
  assert.equal(companions.companionFor(comp).baseName, "Bloodborne");
  assert.equal(companions.isCompanion({ UniqueId: "Steam_620", Name: "Portal 2" }), false);
  assert.equal(companions.companionLabel({ UniqueId: "Steam_620", Name: "Portal 2" }), "");
  companions.applyCompanions(null);
  assert.deepEqual(state.companions, {});
});

test("Not a launcher unlinks through the backend, clears caches and notifies views", async () => {
  const calls = [];
  globalThis.RadialBridge = {
    invoke: async (cmd, args) => {
      calls.push([cmd, args]);
      if (cmd === "unlink_companion") return {};
      return {};
    },
  };
  state.companions = { Reg_yharnam: { baseUniqueId: "FS_bloodborne", label: "Launcher" } };
  state.mediaCache = { Reg_yharnam: { Title: "Bloodborne", AppId: "123" } };
  const game = { UniqueId: "Reg_yharnam", Name: "Yharnam Together: Bloodborne Seamless Co-op" };
  await companions.unlinkCompanion(game);
  assert.deepEqual(calls[0], ["unlink_companion", { uniqueId: "Reg_yharnam" }]);
  assert.equal(companions.isCompanion(game), false, "link removed from state");
  assert.equal(state.mediaCache.Reg_yharnam, undefined, "inherited media cache cleared");
  assert.ok(dispatched.some((e) => e.type === "radial-artwork-invalidate" && e.detail.key === "Reg_yharnam"));
  assert.ok(dispatched.some((e) => e.type === "radial-companions-changed" && e.detail.key === "Reg_yharnam"));
});

test("companions inherit base media past the AppId identity guard, others do not", () => {
  state.companions = { Reg_yharnam: { baseUniqueId: "FS_bloodborne", label: "Launcher" } };
  state.mediaCache = {
    Reg_yharnam: { Title: "Bloodborne", AppId: "123", Description: "Base description" },
    Steam_20: { Title: "Wrong", AppId: "999" },
  };
  const comp = { UniqueId: "Reg_yharnam", Name: "Yharnam Together", SteamAppId: "" };
  assert.equal(mediaFor(comp).Description, "Base description", "companion receives the base game's media");
  const normal = { UniqueId: "Steam_20", Name: "Game B", SteamAppId: "20" };
  assert.deepEqual(mediaFor(normal), {}, "non-companion mismatch is still rejected");
  state.companions = {};
});

test("tiers 5/6 draw the title with HTML/CSS, max 3 lines, RTL-safe for Arabic", () => {
  const titleEl = { hidden: true, textContent: "", dir: "" };
  const classes = new Set();
  const tile = {
    querySelector: (sel) => (sel === ".tile-poster-title" ? titleEl : null),
    classList: { toggle: (name, on) => (on ? classes.add(name) : classes.delete(name)) },
  };
  const longArabic = "لعبة المغامرات الطويلة جداً مع رفاق القتال في عالم مفتوح لا نهاية له";
  applyPosterTitle(tile, true, { Name: longArabic });
  assert.equal(titleEl.hidden, false);
  assert.equal(titleEl.textContent, longArabic, "full title is handed to CSS, never truncated in JS");
  assert.equal(titleEl.dir, "auto", "Arabic titles render right-to-left");
  assert.equal(classes.has("poster-title-on"), true);
  applyPosterTitle(tile, false, { Name: longArabic });
  assert.equal(titleEl.hidden, true, "real portraits show no overlay title");
  assert.equal(classes.has("poster-title-on"), false);

  const rule = styles.slice(styles.indexOf(".tile-poster-title {"));
  assert.ok(rule.includes("-webkit-line-clamp: 3"), "long titles wrap to at most 3 lines");
  assert.ok(rule.includes("overflow-wrap: anywhere"), "long unbroken words never overflow the card");
  assert.ok(styles.includes(".tile-launcher"), "Launcher badge style exists");
  assert.ok(styles.includes(".game-stat-launcher"), "details-panel Launcher stat style exists");
});

test("cards and details show the Launcher label; item menu offers Not a launcher", () => {
  assert.ok(cardsSrc.includes("buildLauncherBadge(companion)"), "card appends the Launcher badge");
  assert.ok(cardsSrc.includes("buildPosterTitle()"), "poster title element is part of every tile");
  assert.ok(cardsSrc.includes("radial-companions-changed"), "cards re-render after unlink");
  assert.ok(overlaysSrc.includes('badge.className = "tile-launcher"'), "badge uses the tile-launcher class");
  assert.ok(overlaysSrc.includes('companion.label || "Launcher"'), "badge text defaults to Launcher");
  assert.ok(overlaysSrc.includes('el.className = "tile-poster-title"'), "poster title class");
  assert.ok(wheelSrc.includes('companion.label || "Launcher"'), "details panel shows the Launcher label");
  assert.ok(companionsSrc.includes('"Not a launcher"'), "item-menu action label");
  assert.ok(companionsSrc.includes("unlinkCompanion(game)"), "menu action calls the unlink command");
  assert.ok(modalsSrc.includes("companionMenuAction(game, callbacks)"), "item menu includes the companion action");
});

test("built posters are kept on failure and upgrade-rechecked with upgrade:true", () => {
  assert.ok(artworkSrc.includes("upgrade: Boolean(upgrade)"), "backend receives the upgrade flag");
  assert.ok(artworkSrc.includes("const builtPoster = tier >= 4 && !manual;"), "tier 4-6 are upgradable posters");
  assert.ok(artworkSrc.includes("upgrade: true"), "bounded background recheck requests an upgrade");
  assert.ok(artworkSrc.includes("if (showTitle) posterTitleKeys.add(key)"), "showTitle is remembered for cached replays");
  assert.ok(artworkSrc.includes("const fallbackAppId = isCompanion(game) ? \"\" : (mediaFor(game).AppId || \"\");"),
    "companions resolve art from their own identity so tier 3 inheritance applies");
});
