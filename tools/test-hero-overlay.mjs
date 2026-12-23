// Hero attribution overlay + poster FX gate regression tests.
// Run: node --test tools/test-hero-overlay.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const hero = readFileSync(new URL("../crates/launcher-ui/ui/hero.html", import.meta.url), "utf8").replace(/\r\n/g, "\n");
const heroCssStart = hero.indexOf(".hero-attribution {");
const heroCss = hero.slice(heroCssStart, hero.indexOf("</style>", heroCssStart));

test("hero attribution overlays the image bottom with a dark scrim and safe insets", () => {
  const playerStart = hero.indexOf('<div class="player-container" id="playerContainer">');
  const attribution = hero.indexOf('id="heroAttribution"');
  const controls = hero.indexOf('<div class="controls-bar" id="controlsBar">');
  const playerEnd = hero.indexOf('<div class="hero-desc" id="heroDesc">');
  assert.ok(playerStart >= 0 && attribution > controls && attribution < playerEnd, "attribution sits inside the player after controls");
  assert.ok(heroCss.includes("position: absolute"));
  assert.ok(heroCss.includes("bottom: 0"));
  assert.ok(heroCss.includes("z-index: 7"));
  assert.ok(heroCss.includes("left: 26px") && heroCss.includes("right: 26px"), "inset clears bottom HUD reticles");
  assert.ok(/background:\s*linear-gradient\(to top, rgba\(4, 6, 11, 0\.82\)/.test(heroCss), "dark scrim behind credit");
  assert.ok(heroCss.includes("pointer-events: auto"), "credit links stay clickable");
  assert.ok(heroCss.includes(".hero-attribution a") && heroCss.includes("pointer-events: auto"));
});

test("hero attribution lifts above visible video controls", () => {
  assert.ok(heroCss.includes(".player-container.controls-visible:not(.hide-ui):hover .hero-attribution"));
  assert.ok(heroCss.includes(".player-container.controls-visible:not(.hide-ui).paused .hero-attribution"));
  const lift = heroCss.slice(heroCss.indexOf(".player-container.controls-visible:not(.hide-ui):hover .hero-attribution"));
  assert.ok(lift.includes("transform: translateY(-44px)"), "moves above the 44px controls bar via transform");
  assert.ok(heroCss.includes("transition: transform 0.2s ease"), "only transform/opacity is animated");
  assert.ok(!heroCss.includes("transition: bottom"), "bottom is not animated");
  assert.ok(hero.includes("function setControlsVisible(visible)"));
  assert.ok(hero.includes("playerContainer.classList.toggle('controls-visible', visible)"));
  assert.ok(hero.includes("setControlsVisible(false)") && hero.includes("setControlsVisible(true)"));
  assert.equal((hero.match(/controlsBar\.style\.display =/g) || []).length, 1, "all control visibility changes go through the helper");
  assert.ok(hero.includes(".controls-bar {") && hero.includes("height: 44px;"));
});

test("attribution still renders IGDB / SteamGridDB links and remains populated", () => {
  assert.ok(hero.includes("Metadata &amp; art from"));
  assert.ok(hero.includes("https://www.igdb.com"));
  assert.ok(hero.includes("https://www.steamgriddb.com"));
  assert.ok(hero.includes("Artwork from"));
  assert.ok(hero.includes("attribution.innerHTML = parts.join"));
  assert.ok(hero.includes("attribution.style.display = 'block'"));
  assert.ok(hero.includes("if (e.target.closest('.hero-attribution')) return;"), "clicking credit links does not toggle playback");
  assert.ok(hero.includes("e.target.closest('.play-overlay-btn') || e.target.closest('.hero-attribution')"), "double-clicking credit does not toggle fullscreen");
});

test("hero poster parallax is disabled by FX Off, pause, and reduced motion", () => {
  const scriptStart = hero.indexOf("Subtle pointer parallax on preview poster only");
  assert.ok(scriptStart > 0);
  const script = hero.slice(scriptStart, hero.indexOf("</script>", scriptStart));
  assert.ok(script.includes("prefers-reduced-motion: reduce"));
  assert.ok(script.includes("dataset?.fx === 'off'"), "reads parent FX mode");
  assert.ok(script.includes("classList?.contains('fx-paused')"), "reads parent pause state");
  assert.ok(script.includes("const fxOff = () => reduced() || parentFxOff()"));
  assert.ok(script.includes("if (fxOff() || e.target.closest('.controls-bar') || e.target.closest('.hero-attribution')) return;"));
  assert.ok(script.includes("resetOffsets"));
  assert.ok(script.includes("MutationObserver"), "resets immediately when parent FX state changes");
});
