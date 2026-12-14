// Themed dropdown contract: the library toolbar selects (sort, time,
// collection) must render through the custom dropdowns module, not the
// OS-native select popup (unstylable grey menu). Choosing an item must
// dispatch the same bubbling "change" the native control fired, the
// cards capture-phase keyboard handler must ignore dropdown keys, and
// the list/button styling must use the shared accent/surface tokens.
// Run: node --test tools/test-dropdowns.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${relative}`, import.meta.url), "utf8");
const js = read("modules/dropdowns.js");
const cards = read("modules/cards.js");
const css = read("styles.css");

test("all three toolbar selects are enhanced", () => {
  for (const id of ["cardSort", "cardTime", "collectionSelect"]) {
    assert.ok(js.includes(`"${id}"`), `${id} must be enhanced`);
  }
  assert.ok(cards.includes('from "./dropdowns.js"') || cards.includes('import "./dropdowns.js"'),
    "cards.js must load the dropdowns module");
});

test("choosing an item dispatches a bubbling change on the native select", () => {
  assert.ok(js.includes('dispatchEvent(new Event("change", { bubbles: true }))'),
    "must dispatch bubbling change like the native control");
  assert.ok(js.includes("select.value = value"), "must write through to the native select");
});

test("keyboard handling is contained inside the dropdown", () => {
  assert.ok(js.includes('setAttribute("aria-expanded"'), "button must expose expanded state");
  assert.ok(cards.includes('closest?.(".dd-wrap")'),
    "cards capture-phase key handler must ignore dropdown keys");
});

test("dropdown styling uses the shared theme tokens", () => {
  for (const token of [".dd-list", ".dd-item.selected", "--accent-bright", "--border-subtle"]) {
    assert.ok(css.includes(token), `styles.css must define/use ${token}`);
  }
  assert.ok(css.includes(".dd-wrap .dd-native"), "native select must be visually hidden inside the wrap");
});
