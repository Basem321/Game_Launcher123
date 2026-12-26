// No-network tests for media retryability and merge preservation.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { mediaNeedsRetry, mergePreservingMedia } from "../crates/launcher-ui/ui/modules/media-retry.js";

test("retryable and Local-without-artwork entries stay retryable", () => {
  assert.equal(mediaNeedsRetry(null), true);
  assert.equal(mediaNeedsRetry({ Retryable: true, CoverUrl: "https://x/cover.jpg" }), true);
  assert.equal(mediaNeedsRetry({ Source: "Local", Retryable: false }), true);
  assert.equal(mediaNeedsRetry({ Source: "IGDB", CoverUrl: "https://x/cover.jpg" }), false);
});

test("partial results never clobber valid art, description, or video", () => {
  const prev = {
    CoverUrl: "https://x/cover.jpg",
    HeroUrl: "https://x/hero.jpg",
    Description: "Saved description",
    VideoUrl: "https://x/trailer.m3u8",
    VideoType: "hls",
    VideoSource: "Steam",
    VideoIds: [],
  };
  const partial = { Source: "Wikipedia", PosterUrl: "https://x/wiki.jpg", Retryable: true };
  const merged = mergePreservingMedia(prev, partial);
  assert.equal(merged.CoverUrl, prev.CoverUrl);
  assert.equal(merged.HeroUrl, prev.HeroUrl);
  assert.equal(merged.Description, prev.Description);
  assert.equal(merged.VideoUrl, prev.VideoUrl);
  assert.equal(merged.VideoType, "hls");
  assert.equal(merged.VideoSource, "Steam");
  assert.equal(merged.Retryable, true);

  const yt = mergePreservingMedia(
    { Source: "IGDB", VideoIds: ["dQw4w9WgXcQ"], VideoType: "youtube", VideoSource: "IGDB" },
    { Source: "IGDB", CoverUrl: "https://x/cover.jpg" },
  );
  assert.deepEqual(yt.VideoIds, ["dQw4w9WgXcQ"]);
  assert.equal(yt.VideoType, "youtube");
  assert.equal(yt.VideoSource, "IGDB");
});

test("updateHero passes posterFallbacks and hero.html retries them on poster error", () => {
  const hm = readFileSync(new URL("../crates/launcher-ui/ui/modules/hero-media.js", import.meta.url), "utf8");
  const heroHtml = readFileSync(new URL("../crates/launcher-ui/ui/hero.html", import.meta.url), "utf8");
  assert.match(hm, /posterFallbacks:\s*\[\.\.\.new Set\(\[media\.PosterUrl, media\.CoverUrl, media\.LocalHeroPath/);
  assert.doesNotMatch(hm, /media\.LocalLogoPath,\s*localHeroPath\]/);
  assert.match(heroHtml, /posterFallbacks\[posterFallbackIdx\+\+\]/);
});
