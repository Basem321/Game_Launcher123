// Regression: wheel slices must show a compact playtime label.
// formatPlaytime() emits "12.5h played" / "45m played" (no space before
// the unit), so the old `.replace(" h played", "h")` never matched and
// every slice showed the full " played" wording.
// Run: node --test tools/test-playtime-compact-label.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { state } from "../crates/launcher-ui/ui/modules/state.js";
import { formatPlaytime, formatPlaytimeCompact } from "../crates/launcher-ui/ui/modules/collections.js";

const game = (id) => ({ UniqueId: id, Name: id });

test("hours render as a compact wheel label", () => {
  state.playHistory = { Steam_1: { minutes: 750 } };
  state.importedPlaytime = {};
  assert.equal(formatPlaytime(game("Steam_1")), "12.5h played");
  assert.equal(formatPlaytimeCompact(game("Steam_1")), "12.5h");
});

test("minutes render as a compact wheel label", () => {
  state.playHistory = { Steam_2: { minutes: 45 } };
  assert.equal(formatPlaytime(game("Steam_2")), "45m played");
  assert.equal(formatPlaytimeCompact(game("Steam_2")), "45m");
});

test("no playtime yields an empty compact label", () => {
  state.playHistory = {};
  assert.equal(formatPlaytimeCompact(game("Steam_3")), "");
});

test("wheel-render uses the compact helper, not the dead replacement", () => {
  const src = readFileSync(
    new URL("../crates/launcher-ui/ui/modules/wheel-render.js", import.meta.url),
    "utf8",
  );
  assert.ok(src.includes("formatPlaytimeCompact(game)"), "wheel slices call the compact helper");
  assert.ok(src.includes("time.textContent = played;"), "slice label receives the compact text");
  assert.ok(!src.includes('played.replace(" h played", "h")'), "dead replacement removed");
});
