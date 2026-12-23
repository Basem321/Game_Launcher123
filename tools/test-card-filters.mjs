// Deterministic regression tests for Cards View date filters.
// Run: node --test tools/test-card-filters.mjs
// All timestamps are built from local calendar components, so the
// suite is timezone-independent and never reads the wall clock
// inside the functions under test (now is always passed in).
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  normalizeTimestampMs,
  startOfLocalDayMs,
  inTimeWindow,
  isCardFilterActive,
  formatCardsCount,
} from "../crates/launcher-ui/ui/modules/card-filters.js";

const at = (y, mo, d, h = 0, mi = 0, s = 0, ms = 0) => new Date(y, mo, d, h, mi, s, ms).getTime();
const NOW = at(2026, 11, 12, 8, 30); // Dec 12, 2026 08:30 local

test("today: shortly after local midnight matches", () => {
  assert.equal(inTimeWindow(at(2026, 11, 12, 0, 5), "today", NOW), true);
});

test("today: yesterday 23:55 does not match (calendar day, not 24h)", () => {
  assert.equal(inTimeWindow(at(2026, 11, 11, 23, 55), "today", NOW), false);
  assert.equal(inTimeWindow(at(2026, 11, 11, 9, 0), "today", NOW), false);
});

test("today: exact local-midnight boundary is inclusive", () => {
  const start = at(2026, 11, 12, 0, 0, 0, 0);
  assert.equal(inTimeWindow(start, "today", NOW), true);
  assert.equal(startOfLocalDayMs(NOW), start);
});

test("today: 1ms before local midnight is excluded", () => {
  assert.equal(inTimeWindow(at(2026, 11, 11, 23, 59, 59, 999), "today", NOW), false);
});

test("7d/30d: rolling windows with exact boundaries", () => {
  const d7 = 7 * 86400e3, d30 = 30 * 86400e3;
  assert.equal(inTimeWindow(NOW - d7, "7d", NOW), true);
  assert.equal(inTimeWindow(NOW - d7 - 1, "7d", NOW), false);
  assert.equal(inTimeWindow(NOW - d30, "30d", NOW), true);
  assert.equal(inTimeWindow(NOW - d30 - 1, "30d", NOW), false);
  // 2 days ago: inside 7d/30d, outside today-with-24h-confusion guard
  assert.equal(inTimeWindow(NOW - 2 * 86400e3, "7d", NOW), true);
  assert.equal(inTimeWindow(NOW - 2 * 86400e3, "today", NOW), false);
});

test("missing/invalid timestamps never match a window, always match all", () => {
  for (const bad of [0, NaN, undefined, null, -1]) {
    assert.equal(inTimeWindow(bad, "today", NOW), false);
    assert.equal(inTimeWindow(bad, "7d", NOW), false);
    assert.equal(inTimeWindow(bad, "30d", NOW), false);
    assert.equal(inTimeWindow(bad, "all", NOW), true);
  }
});

test("future timestamps never match a window", () => {
  assert.equal(inTimeWindow(NOW + 1000, "today", NOW), false);
  assert.equal(inTimeWindow(NOW + 3600e3, "7d", NOW), false);
  assert.equal(inTimeWindow(NOW + 3600e3, "all", NOW), true);
});

test("normalizeTimestampMs: seconds, ms, numeric string, ISO, garbage", () => {
  const ms = at(2026, 11, 12, 1, 2, 3);
  const sec = Math.floor(ms / 1000);
  assert.equal(normalizeTimestampMs(ms), ms);
  assert.equal(normalizeTimestampMs(sec), sec * 1000);
  assert.equal(normalizeTimestampMs(String(sec)), sec * 1000);
  assert.equal(normalizeTimestampMs(new Date(ms).toISOString()), ms);
  assert.equal(normalizeTimestampMs("not-a-date"), 0);
  assert.equal(normalizeTimestampMs(""), 0);
  assert.equal(normalizeTimestampMs(null), 0);
  assert.equal(normalizeTimestampMs(undefined), 0);
  assert.equal(normalizeTimestampMs(-42), 0);
  assert.equal(normalizeTimestampMs(NaN), 0);
});

test("startOfLocalDayMs is local midnight across a DST transition if present", () => {
  // Invariants hold in every timezone, including on DST days
  // (23h/25h days): result is local 00:00:00.000 of the same date.
  for (const [y, mo, d] of [[2026, 2, 8], [2026, 2, 29], [2026, 10, 1], [2026, 10, 25]]) {
    const start = startOfLocalDayMs(at(y, mo, d, 12, 34));
    const dt = new Date(start);
    assert.equal(dt.getHours(), 0);
    assert.equal(dt.getMinutes(), 0);
    assert.equal(dt.getSeconds(), 0);
    assert.equal(dt.getMilliseconds(), 0);
    assert.equal(dt.getFullYear(), y);
    assert.equal(dt.getMonth(), mo);
    assert.equal(dt.getDate(), d);
    // The millisecond before start belongs to the previous day.
    assert.equal(inTimeWindow(start - 1, "today", at(y, mo, d, 23, 59)), false);
    assert.equal(inTimeWindow(start, "today", at(y, mo, d, 23, 59)), true);
  }
});

test("isCardFilterActive is true only for non-empty search, non-recent sort, or non-all time", () => {
  assert.equal(isCardFilterActive({ query: "", sort: "recent", time: "all" }), false);
  assert.equal(isCardFilterActive({ query: "   ", sort: "recent", time: "all" }), false);
  assert.equal(isCardFilterActive({}), false);
  assert.equal(isCardFilterActive({ query: "hades", sort: "recent", time: "all" }), true);
  assert.equal(isCardFilterActive({ query: "", sort: "most", time: "all" }), true);
  assert.equal(isCardFilterActive({ query: "", sort: "recent", time: "7d" }), true);
});

test("formatCardsCount uses short 10 games / 3 of 10 copy", () => {
  assert.equal(formatCardsCount(10, 10), "10 games");
  assert.equal(formatCardsCount(1, 1), "1 game");
  assert.equal(formatCardsCount(3, 10), "3 of 10");
  assert.equal(formatCardsCount(0, 10), "0 of 10");
  assert.equal(formatCardsCount(0, 0), "0 games");
});
