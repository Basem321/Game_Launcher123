// Unified-pipeline regression: Cards View must never render an
// original image directly — every tile image must come from the
// backend `get_card_artwork` command (which resolves manual >
// resolver > cache > Steam > SGDB server-side and returns the
// normalized derivative). Recovery must be bounded (one backend
// regeneration attempt, then icon fallback — never a broken image
// or an infinite retry loop).
// Run: node --test tools/test-cards-unified-artwork.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  MAX_ARTWORK_RETRIES,
  recoveryAction,
  shouldResetArtworkRetries,
  shouldRetryArtwork,
} from "../crates/launcher-ui/ui/modules/card-artwork.js";

const read = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/modules/${relative}`, import.meta.url), "utf8");
const cards = read("cards.js");
const artwork = read("card-artwork.js");
const pipeline = `${cards}\n${artwork}`;

test("no direct media URL bypass remains in the cards frontend", () => {
  assert.ok(!pipeline.includes("mediaArtUrl"), "mediaArtUrl direct path must be gone");
  assert.ok(!/img\.src\s*=\s*direct/.test(pipeline), "img.src = direct pattern must be gone");
  assert.ok(!pipeline.includes("m.CoverUrl"), "frontend must not select CoverUrl itself");
});

test("tiles resolve artwork only via the unified backend command", () => {
  assert.ok(
    artwork.includes('invoke("get_card_artwork"'),
    "card-artwork.js must invoke the unified backend command",
  );
  assert.ok(
    artwork.includes("artCache.set(key, path)") && artwork.includes("artCache.get"),
    "resolved derivatives are cached by game key",
  );
});

test("broken tiles retry exactly once, then fall back to the game icon", () => {
  assert.equal(MAX_ARTWORK_RETRIES, 1, "retry budget is hard-capped at one");
  assert.equal(shouldRetryArtwork(0, true), true, "first failure earns one regeneration");
  assert.equal(shouldRetryArtwork(1, true), false, "second failure must stop");
  assert.equal(shouldRetryArtwork(4, true), false, "no unbounded retries");
  assert.equal(shouldRetryArtwork(0, false), false, "disconnected tiles never retry");
  assert.equal(recoveryAction(0, true, false), "retry");
  assert.equal(recoveryAction(1, true, false), "icon");
  assert.equal(recoveryAction(1, true, true), "placeholder", "failed icon ends the loop");
  assert.equal(recoveryAction(0, true, true), "placeholder", "placeholder wins over retry");
  // A loaded fallback icon must never reset the retry budget; only a
  // real artwork load may. Otherwise a repeatedly broken backend path
  // would loop retry -> error -> retry forever.
  assert.equal(shouldResetArtworkRetries({ dataset: {} }), true);
  assert.equal(shouldResetArtworkRetries({ dataset: { fallback: "1" } }), false);
  assert.equal(shouldResetArtworkRetries(null), false);
  const successBranch = artwork.slice(
    artwork.indexOf("artCache.set(key, path)"),
    artwork.indexOf(".catch("),
  );
  assert.ok(
    !successBranch.includes("artRetries.delete"),
    "retry budget is reset by the img load handler, not by an unverified path",
  );
  assert.ok(
    artwork.includes('addEventListener("load"') || cards.includes('addEventListener("load"'),
    "a load handler resets the budget only after the image really renders",
  );
  assert.ok(
    artwork.includes("artworkImageFailed") && artwork.includes("showIconFallback"),
    "the img error path must hide the broken image and use the icon fallback",
  );
  assert.ok(
    artwork.includes("{ retry: true }") && artwork.includes("artRetries.set"),
    "the single retry requests backend validation/regeneration",
  );
  assert.ok(
    artwork.includes('img.removeAttribute("src")'),
    "the broken image src is cleared, never left visible",
  );
  assert.ok(
    !/addEventListener\("error"[^;]*once:\s*true/s.test(cards),
    "the error listener must stay installed so the retry can recover",
  );
});

test("tile images fill the full card frame without blur padding", () => {
  const css = readFileSync(
    new URL("../crates/launcher-ui/ui/styles.css", import.meta.url),
    "utf8",
  );
  assert.ok(css.includes("object-fit: cover"), "tile art must fill the full card frame");
  assert.ok(!css.includes(".tile-art::before"), "blurred backdrop pseudo-element must be gone");
  assert.ok(css.includes("grid-auto-rows: 1fr"), "rows must be equal-height tracks");
  assert.ok(css.includes("align-items: stretch"), "grid must stretch cards to row height");
});
