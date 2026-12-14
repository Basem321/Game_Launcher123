// Surprise Me must pick from EVERY page of the current wheel, not
// only the visible page (owner direction 2026-12-14): the pick comes
// from state.visibleGames (all pages), the wheel jumps to the winner's
// page first, and spinToRandom accepts a forced in-page target.
// Run: node --test tools/test-surprise-all-pages.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/modules/${relative}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const nav = read("navigation.js");
const spin = read("spin.js");

test("surpriseMe picks across all pages of visibleGames", () => {
  const body = nav.slice(nav.indexOf("export async function surpriseMe"));
  const fn = body.slice(0, body.indexOf("\n}\n") + 3);
  assert.ok(fn.includes("state.visibleGames"), "must pick from all visible games, not the current page");
  assert.ok(fn.includes("targetPage"), "must compute the winner's page");
  assert.ok(fn.includes("spinToRandom(currentPageGames(), wheelHandlers(), targetIndex)"),
    "must spin on the winner's page with the forced in-page target");
});

test("spinToRandom honors a forced target index", () => {
  assert.ok(spin.includes("forcedTarget"), "spinToRandom must accept a forced target");
  assert.ok(spin.includes("forcedTarget < list.length"), "forced target must be range-checked");
});
