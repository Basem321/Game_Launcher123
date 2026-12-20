// Contract tests for the keyless artwork ladder + designed backdrop:
// pure backdrop planner (image > blurred portrait > icon gradient > hue
// gradient), deterministic hues, no "no artwork" message while assets exist,
// and source contracts for the Rust ladder/pacing and UI wiring.
// Run: node --test tools/test-hero-backdrop.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (relative) => readFileSync(new URL(relative, import.meta.url), "utf8").replace(/\r\n/g, "\n");

const {
  backdropPlan,
  designedBackdropCss,
  deterministicHue,
  heroFallbackModel,
  initials,
} = await import("../crates/launcher-ui/ui/modules/hero-backdrop.js");

test("deterministic hue is stable, bounded, and identity-driven", () => {
  const a = deterministicHue("steam_900001");
  assert.equal(a, deterministicHue("steam_900001"));
  assert.ok(a >= 0 && a < 360);
  const seen = new Set(["steam_900001", "steam_900002", "epic_abc", "Folder:Games/One", "x"].map(deterministicHue));
  assert.ok(seen.size >= 3, "distinct identities should not all collide on one hue");
  assert.equal(initials("Fixture Adventure"), "FA");
  assert.equal(initials("Single"), "SI");
  assert.equal(initials(""), "?");
});

test("backdrop plan priority: wide image, blurred portrait, icon gradient, hue gradient", () => {
  const game = { UniqueId: "steam_900001", Name: "Fixture Game" };
  assert.deepEqual(
    backdropPlan(game, { HeroUrl: "https://cdn.example/hero.jpg" }, { accent: "#38BDF8" }).kind,
    "image"
  );
  const portrait = backdropPlan(game, { CoverUrl: "https://cdn.example/cover.jpg" }, { accent: "#38BDF8" });
  assert.equal(portrait.kind, "blurred-portrait");
  assert.equal(portrait.url, "https://cdn.example/cover.jpg");
  assert.equal(portrait.accent, "#38BDF8");
  const icon = backdropPlan(game, { LogoUrl: "https://cdn.example/logo.png" });
  assert.equal(icon.kind, "icon-gradient");
  const plain = backdropPlan(game, {});
  assert.equal(plain.kind, "hue-gradient");
  assert.equal(plain.initials, "FG");
});

test("designed CSS never renders empty and blurred portrait embeds the URL", () => {
  const portrait = designedBackdropCss({
    kind: "blurred-portrait",
    url: "https://cdn.example/cover.jpg",
    accent: "#E11D48",
    hue: 120,
  });
  assert.ok(portrait.includes('url("https://cdn.example/cover.jpg")'));
  assert.ok(portrait.includes("hsla(120"));
  const icon = designedBackdropCss({ kind: "icon-gradient", accent: "#E11D48", hue: 40 });
  assert.ok(icon.includes("radial-gradient"));
  assert.ok(icon.includes("#E11D48"));
  const hue = designedBackdropCss({ kind: "hue-gradient", accent: "#E11D48", hue: 300 });
  assert.ok(hue.includes("hsl(300"));
  assert.ok(hue.includes("linear-gradient"));
});

test("hero fallback model always yields icon or initials, never an empty state", () => {
  const game = { UniqueId: "steam_900001", Name: "Fixture Game" };
  const withIcon = heroFallbackModel(game, { LogoUrl: "https://cdn.example/logo.png" }, { icon: "data:image/png;base64,AAAA" });
  assert.equal(withIcon.kind, "icon");
  assert.ok(withIcon.background.includes("gradient"));
  const monogram = heroFallbackModel(game, {});
  assert.equal(monogram.kind, "monogram");
  assert.equal(monogram.initials, "FG");
  assert.ok(monogram.background.length > 20);
});

test("UI wiring uses designed backdrops and never shows a bare no-artwork message", () => {
  const heroMedia = read("../crates/launcher-ui/ui/modules/hero-media.js");
  const wheelRender = read("../crates/launcher-ui/ui/modules/wheel-render.js");
  const styles = read("../crates/launcher-ui/ui/styles.css");
  assert.ok(heroMedia.includes("applyHeroBackdrop"));
  assert.ok(heroMedia.includes("showDesignedBackdrop"));
  assert.ok(heroMedia.includes("get_hero_artwork"));
  assert.ok(heroMedia.includes("get_local_source_art"));
  assert.ok(!heroMedia.includes("No game artwork available"));
  assert.ok(wheelRender.includes("applyHeroBackdrop(game, media, localHeroPath)"));
  assert.ok(styles.includes(".game-backdrop.is-blurred"));
  assert.ok(styles.includes(".hero-fallback-monogram"));
});

test("Rust keyless ladder and retry policy contain the required assets and rules", () => {
  const ladder = read("../crates/launcher-ui/src/artwork_ladder.rs");
  for (const asset of [
    "library_hero.jpg",
    "path_full",
    "background_raw",
    "page_bg_generated_v6b.jpg",
    "header.jpg",
    "library_600x900.jpg",
    "capsule_616x353.jpg",
    "logo.png",
  ]) {
    assert.ok(ladder.includes(asset), `missing ladder asset: ${asset}`);
  }
  const queue = read("../crates/launcher-ui/src/artwork_queue.rs");
  assert.ok(queue.includes("[2, 5, 15]"));
  assert.ok(queue.includes("Retry-After") || queue.includes("retry_after"));
  assert.ok(queue.includes("long_cache_allowed"));
  const dims = read("../crates/launcher-ui/src/artwork_dims.rs");
  assert.ok(dims.includes("width >= 1280") || dims.includes("width >= 1280") || dims.includes(">= 1280"));
  const local = read("../crates/launcher-ui/src/artwork_local.rs");
  assert.ok(local.includes("MicrosoftGame.Config"));
  assert.ok(local.includes("IconFile"));
});
