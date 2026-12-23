// Cards View frame/description/toolbar regression contract tests.
// Run: node --test tools/test-cards-toolbar.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const readUi = (rel) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${rel}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const html = readUi("index.html");
const fx = readUi("fx-polish.css");
const styles = readUi("styles.css");
const cardsJs = readUi("modules/cards.js");

const block = (css, selector) => {
  const start = css.indexOf(selector);
  if (start < 0) return "";
  const open = css.indexOf("{", start);
  const close = css.indexOf("}", open);
  return close > open ? css.slice(open, close + 1) : "";
};

test("card artwork frame uses a 2:3 aspect ratio", () => {
  const clip = block(fx, ".tile-media-clip {");
  assert.ok(clip.includes("aspect-ratio: 2 / 3"), "tile-media-clip is 2:3");
  assert.ok(!/aspect-ratio:\s*3\s*\/\s*4/.test(clip), "old 3:4 frame is gone");
  assert.ok(cardsJs.includes("tile-art tile-media-clip"), "tiles render the clipped artwork frame");
  assert.ok(fx.includes("@container (min-width: 780px) { .cards-grid { grid-template-columns: repeat(4, minmax(0, 1fr)); } }"), "wide windows use 4 columns so a full row still fits");
});

test("locked description stays 2 lines by default and expands to 4 at >=720px tall", () => {
  const base = block(fx, ".game-card.details-locked .game-desc {");
  assert.ok(base.includes("line-height: 1.42"));
  assert.ok(base.includes("max-height: 3.1em"));
  assert.ok(base.includes("-webkit-line-clamp: 2"));
  const mediaStart = fx.indexOf("@media (min-height: 720px)");
  assert.ok(mediaStart >= 0, "min-height 720 media query exists");
  const media = fx.slice(mediaStart, fx.indexOf("}", mediaStart) + 1);
  assert.ok(media.includes(".game-card.details-locked .game-desc"));
  assert.ok(media.includes("max-height: 5.68em"));
  assert.ok(media.includes("-webkit-line-clamp: 4"));
  assert.ok(html.includes('class="lower-ping-row" id="lowerPingRow"'), "Lower the Ping row remains in the details card");
  assert.ok(html.indexOf('id="gameDesc"') < html.indexOf('id="lowerPingRow"'), "Lower the Ping follows the description");
});

test("Clear and count live inline in the search/filter row with short copy", () => {
  const controlsStart = html.indexOf('<div class="cards-controls"');
  const controlsEnd = html.indexOf('<div class="cards-view"', controlsStart);
  const controls = html.slice(controlsStart, controlsEnd);
  assert.ok(controlsStart >= 0 && controlsEnd > controlsStart);
  for (const id of ["cardSearch", "cardSort", "cardTime", "cardsCount", "cardClearFilters"]) {
    assert.ok(controls.includes(`id="${id}"`), `${id} is inside cards-controls`);
  }
  assert.ok(!html.includes("cards-meta-row"), "old separate meta row removed");
  assert.match(controls, /id="cardClearFilters"[^>]*hidden/, "Clear starts hidden");
  assert.ok(/id="cardClearFilters"[\s\S]*?<\/button>/.test(controls));
  const clearLabel = controls.slice(controls.indexOf('id="cardClearFilters"'), controls.indexOf("</button>", controls.indexOf('id="cardClearFilters"')));
  assert.ok(/\bClear\b/.test(clearLabel) && !clearLabel.includes("Clear Filters"), "button uses short Clear label");
  for (const needles of ["isCardFilterActive(filters)", "formatCardsCount(state.visibleGames.length, baseCount)", 'el("cardClearFilters").hidden']) {
    assert.ok(cardsJs.includes(needles), `cards.js uses ${needles}`);
  }
  for (const needle of ["white-space: nowrap", "flex: none"]) {
    assert.ok(block(fx, ".cards-clear-btn {").includes(needle), `clear button has ${needle}`);
  }
  assert.ok(block(fx, ".cards-count {").includes("white-space: nowrap"));
  assert.ok(block(fx, ".cards-controls {").includes("flex-wrap: wrap"));
  assert.ok(styles.includes(".cards-clear-btn { min-height: 38px; white-space: nowrap; }"));
});
