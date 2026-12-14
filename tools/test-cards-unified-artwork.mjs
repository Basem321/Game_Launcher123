// Unified-pipeline regression: Cards View must never render an
// original image directly — every tile image must come from the
// backend `get_card_artwork` command (which resolves manual >
// resolver > cache > Steam > SGDB server-side and returns the
// normalized derivative).
// Run: node --test tools/test-cards-unified-artwork.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const cards = readFileSync(
  new URL("../crates/launcher-ui/ui/modules/cards.js", import.meta.url),
  "utf8",
);

test("no direct media URL bypass remains in cards.js", () => {
  assert.ok(!cards.includes("mediaArtUrl"), "mediaArtUrl direct path must be gone");
  assert.ok(!/img\.src\s*=\s*direct/.test(cards), "img.src = direct pattern must be gone");
  assert.ok(!cards.includes("m.CoverUrl"), "frontend must not select CoverUrl itself");
});

test("tiles resolve artwork only via the unified backend command", () => {
  assert.ok(
    cards.includes('invoke("get_card_artwork"'),
    "ensureArtwork must invoke the unified backend command",
  );
  assert.ok(
    cards.includes("artCache[key]"),
    "resolved derivatives are cached by game key",
  );
});

test("tile images use the contain presentation contract", () => {
  const css = readFileSync(
    new URL("../crates/launcher-ui/ui/styles.css", import.meta.url),
    "utf8",
  );
  assert.ok(css.includes("object-fit: contain"), "tile art must contain-fit, never cover/stretch");
  assert.ok(css.includes("grid-auto-rows: 1fr"), "rows must be equal-height tracks");
  assert.ok(css.includes("align-items: stretch"), "grid must stretch cards to row height");
});
