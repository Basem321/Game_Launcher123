// Regression: wheel pointer commits are suppressed while a spin runs.
// The wheel is rotated with CSS, but hover/leave/click hit-testing uses
// unrotated slice angles. A mid-spin mouseleave used to commit the wrong
// slice, defeating the spin landing check; clicks could also launch the
// visually-wrong slice.
// Run: node --test tools/test-spin-hover-guard.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { state, wheelInteractionEnabled } from "../crates/launcher-ui/ui/modules/state.js";

const read = (name) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/modules/${name}`, import.meta.url), "utf8")
    .replace(/\r\n/g, "\n");

test("shared gate follows the spin flag", () => {
  state.spinInProgress = false;
  assert.equal(wheelInteractionEnabled(), true);
  state.spinInProgress = true;
  assert.equal(wheelInteractionEnabled(), false);
  state.spinInProgress = false;
});

test("spin.js owns the shared flag for the whole spin", () => {
  const src = read("spin.js");
  const withoutShared = src.replace(/state\.spinInProgress/g, "");
  assert.ok(!/(^|[^.\w])spinInProgress\b/.test(withoutShared), "no module-local spin flag remains");
  assert.ok(src.includes("state.spinInProgress = true;"), "spin start sets the shared flag");
  assert.ok(src.includes("state.spinInProgress = false;"), "spin settle clears the shared flag");
});

test("wheel pointer handlers are gated on the shared flag", () => {
  const src = read("wheel-render.js");
  const markers = [
    "const applyHover = (i) => {",
    'group.addEventListener("mouseleave"',
    'group.addEventListener("click"',
    'wheelSvg.addEventListener("pointermove"',
  ];
  for (const marker of markers) {
    const at = src.indexOf(marker);
    assert.ok(at >= 0, `${marker} exists`);
    assert.ok(src.slice(at, at + 500).includes("wheelInteractionEnabled()"), `${marker} is gated`);
  }
  const franchise = read("wheel-franchise.js");
  const at = franchise.indexOf('group.addEventListener("mouseenter"');
  assert.ok(at >= 0, "franchise hover handler exists");
  assert.ok(franchise.slice(at, at + 300).includes("wheelInteractionEnabled()"), "franchise hover is gated");
});
