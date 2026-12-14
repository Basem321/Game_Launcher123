// Wheel actions visibility regression: Surprise Me / Rescan / Page sit
// at the bottom of the wheel column and were half-hidden under the
// fixed statusbar on shorter windows. The wheel budgets shrink (vh),
// the shell bottom padding clears the 44px statusbar, and the action
// row itself is compact — together the whole row stays visible.
// Run: node --test tools/test-wheel-actions.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const css = readFileSync(
  new URL("../crates/launcher-ui/ui/styles.css", import.meta.url),
  "utf8",
);

test("shell bottom padding clears the fixed statusbar", () => {
  assert.ok(css.includes("padding: 96px clamp(24px, 2.5vw, 45px) 60px"),
    "base shell bottom padding must exceed the 44px statusbar");
});

test("wheel stage budget leaves room for the actions row", () => {
  assert.ok(css.includes("width: min(100%, 46vh, 520px)"), "stage must shrink with viewport height");
  assert.ok(css.includes("width: min(94%, 440px, 42vh)"), "wheel wrap must shrink with viewport height");
});

test("action buttons are compact", () => {
  const surprise = css.slice(css.indexOf(".surprise-btn {"), css.indexOf(".surprise-btn:hover"));
  assert.ok(surprise.includes("min-height: 48px"), "Surprise Me height compacted");
  assert.ok(surprise.includes("min-width: 170px"), "Surprise Me width compacted");
  assert.ok(css.includes(".wheel-actions .sec-btn { min-height: 38px"),
    "Rescan/Page must use the compact row height");
});
