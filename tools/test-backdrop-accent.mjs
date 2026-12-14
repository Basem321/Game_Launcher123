// Flicker/backdrop regressions (owner direction 2026-12-14):
// 1) Per-game accent recolor removed: renderDetails must not call the
//    async get_accent_for_game after applying the base accent — the
//    double-apply flashed every accent-gradient element on selection.
// 2) Backdrop upgrades Steam header.jpg to library_hero.jpg (with the
//    original URL as fallback candidate), lightens the overlay, and
//    the CSS layer uses contain so the whole hero stays visible.
// Run: node --test tools/test-backdrop-accent.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${relative}`, import.meta.url), "utf8");
const wheel = read("modules/wheel-render.js");
const hero = read("modules/hero-media.js");
const css = read("styles.css");

test("no async per-game accent recolor remains", () => {
  assert.ok(!wheel.includes("get_accent_for_game"),
    "per-game accent fetch must be gone (color flicker on selection)");
  assert.ok(wheel.includes("applyAccent(state.themeOverride?.accent"),
    "theme accent is still applied once, synchronously");
});

test("backdrop prefers the large Steam hero with fallback", () => {
  assert.ok(hero.includes("library_hero.jpg"), "Steam hero upgrade must exist");
  assert.ok(hero.includes("tryCandidate"), "fallback candidate chain must exist");
  assert.ok(hero.includes("backgroundImage"), "hero background is still applied to a layer");
});

test("backdrop layer shows the whole image with a lighter overlay", () => {
  const block = css.slice(css.indexOf(".game-backdrop {"), css.indexOf(".ambient-glow {"));
  assert.ok(block.includes("background-size: contain"), "backdrop must contain, not cover-crop");
  assert.ok(block.includes("background-repeat: no-repeat"), "contained backdrop must not tile");
  assert.ok(!block.includes("rgba(8,9,15,.82)"), "old heavy bottom dim must be gone");
});
