// Demo/Playtest/Beta media inheritance contract:
// a Demo, Playtest or Beta inherits its base game's trailer and description
// from cached media after a strict full-title match (the same rule the poster
// pipeline uses for base art), while unrelated foreign-AppId media stays
// rejected and companion inheritance keeps working.
// Run: node --test tools/test-demo-media-inheritance.mjs
import { before, test } from "node:test";
import assert from "node:assert/strict";

globalThis.window = globalThis;
globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.getComputedStyle = () => ({ getPropertyValue: () => "#E11D48" });
globalThis.Image = class { constructor() { this.naturalWidth = 0; this.naturalHeight = 0; } };
globalThis.CustomEvent = class { constructor(type, init) { this.type = type; this.detail = init?.detail; } };
globalThis.document = {
  readyState: "complete",
  documentElement: {},
  body: { classList: { add() {}, remove() {}, toggle() {}, contains: () => false } },
  addEventListener() {},
  dispatchEvent() { return true; },
  getElementById: () => null,
  querySelectorAll: () => [],
  querySelector: () => null,
  createElement: () => ({ style: {}, dataset: {}, classList: { add() {}, remove() {}, toggle() {} }, append() {}, appendChild() {}, addEventListener() {} }),
};

let state, mediaFor;

before(async () => {
  state = (await import("../crates/launcher-ui/ui/modules/state.js")).state;
  ({ mediaFor } = await import("../crates/launcher-ui/ui/modules/hero-media.js"));
});

const entry = (over = {}) => ({
  Title: "Mayday Airways",
  AppId: "5460910",
  VideoUrl: "https://video.example/hls.m3u8",
  VideoType: "hls",
  VideoIds: [],
  Description: "A 1-4 player co-op airline comedy.",
  Genre: "Simulator, Adventure",
  ...over,
});

test("demo inherits its base game's trailer and description after a strict full-title match", () => {
  state.companions = {};
  state.mediaCache = { Steam_5480890: entry() };
  const demo = { UniqueId: "Steam_5480890", Name: "Mayday Airways Demo", SteamAppId: "5480890" };
  const media = mediaFor(demo);
  assert.equal(media.VideoUrl, "https://video.example/hls.m3u8", "base trailer reaches the hero");
  assert.equal(media.VideoType, "hls");
  assert.equal(media.Description, "A 1-4 player co-op airline comedy.", "base description reaches details");
  assert.equal(media.Genre, "Simulator, Adventure");
});

test("playtest and beta variants inherit only on strict full-title match", () => {
  state.companions = {};
  state.mediaCache = {
    Steam_700: entry({ Title: "Fart Together", AppId: "5117550", VideoUrl: "https://video.example/fart.m3u8" }),
    Steam_701: entry({ Title: "Foo", AppId: "7011", VideoUrl: "https://video.example/foo.m3u8" }),
    Steam_702: entry({ Title: "Bar", AppId: "7021", VideoUrl: "https://video.example/bar.m3u8" }),
  };
  const playtest = { UniqueId: "Steam_700", Name: "Fart Together Playtest", SteamAppId: "700" };
  assert.equal(mediaFor(playtest).VideoUrl, "https://video.example/fart.m3u8");
  const paren = { UniqueId: "Steam_701", Name: "Foo (Beta)", SteamAppId: "701" };
  assert.equal(mediaFor(paren).VideoUrl, "https://video.example/foo.m3u8");
  const dashed = { UniqueId: "Steam_702", Name: "Bar - Demo", SteamAppId: "702" };
  assert.equal(mediaFor(dashed).VideoUrl, "https://video.example/bar.m3u8");
});

test("unrelated foreign media is still rejected", () => {
  state.companions = {};
  state.mediaCache = {
    Steam_20: entry({ Title: "Wrong", AppId: "999" }),
    Steam_703: entry({ Title: "Unrelated Game", AppId: "999" }),
    Steam_704: entry({ Title: "Foo Deluxe", AppId: "999" }),
    Steam_705: entry({ Title: "", AppId: "999" }),
    Steam_706: entry({ Title: "Foo", AppId: "480" }),
    Steam_707: entry({ Title: "Foo", AppId: "not-a-number" }),
  };
  const plain = { UniqueId: "Steam_20", Name: "Game B", SteamAppId: "20" };
  assert.deepEqual(mediaFor(plain), {}, "non-demo game with foreign AppId stays rejected");
  const wrongTitle = { UniqueId: "Steam_703", Name: "Foo Demo", SteamAppId: "703" };
  assert.deepEqual(mediaFor(wrongTitle), {}, "demo whose base title differs from the cached entry is rejected");
  const prefixOnly = { UniqueId: "Steam_704", Name: "Foo Demo", SteamAppId: "704" };
  assert.deepEqual(mediaFor(prefixOnly), {}, "partial/fuzzy base title is never accepted");
  const noTitle = { UniqueId: "Steam_705", Name: "Foo Demo", SteamAppId: "705" };
  assert.deepEqual(mediaFor(noTitle), {}, "cached entry without a title cannot prove base identity");
  const placeholder = { UniqueId: "Steam_706", Name: "Foo Demo", SteamAppId: "706" };
  assert.deepEqual(mediaFor(placeholder), {}, "Steam placeholder AppId 480 is never a base identity");
  const malformed = { UniqueId: "Steam_707", Name: "Foo Demo", SteamAppId: "707" };
  assert.deepEqual(mediaFor(malformed), {}, "non-numeric AppId is never a base identity");
});

test("own-AppId media and companion inheritance are unaffected", () => {
  state.companions = { Reg_yharnam: { baseUniqueId: "FS_bloodborne", baseName: "Bloodborne", label: "Launcher" } };
  state.mediaCache = {
    Steam_710: entry({ Title: "Anything", AppId: "710" }),
    Reg_yharnam: entry({ Title: "Bloodborne", AppId: "123", Description: "Base description" }),
  };
  const own = { UniqueId: "Steam_710", Name: "Some Game", SteamAppId: "710" };
  assert.equal(mediaFor(own).VideoUrl, "https://video.example/hls.m3u8", "matching own AppId works as before");
  const comp = { UniqueId: "Reg_yharnam", Name: "Yharnam Together", SteamAppId: "" };
  assert.equal(mediaFor(comp).Description, "Base description");
  state.companions = {};
});

test("strict demo base title helpers mirror the poster pipeline rules", async () => {
  const mod = await import("../crates/launcher-ui/ui/modules/demo-base.js");
  assert.equal(mod.demoBaseCandidateTitle("Fart Together Demo"), "Fart Together");
  assert.equal(mod.demoBaseCandidateTitle("Foo: Playtest"), "Foo");
  assert.equal(mod.demoBaseCandidateTitle("Foo (Beta)"), "Foo");
  assert.equal(mod.demoBaseCandidateTitle("Demo"), null);
  assert.equal(mod.demoBaseCandidateTitle("Demolition"), null);
  assert.equal(mod.demoBaseCandidateTitle("Game B"), null);
  assert.equal(mod.strictTitleEqual("Fart Together", "fart  together"), true);
  assert.equal(mod.strictTitleEqual("Fart", "Fart Together"), false);
  assert.equal(mod.strictTitleEqual("Fart Together", "Fart Together 2"), false);
  assert.equal(mod.strictTitleEqual("Portal Stories: Mel", "Portal"), false);
});
