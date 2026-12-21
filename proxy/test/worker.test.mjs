import { test } from "node:test";
import assert from "node:assert/strict";
import worker, { resetRateLimitsForTest } from "../src/worker.js";
import { fakeFetch, get, makeCtx, makeEnv } from "./helpers.mjs";
import { igdbHandler } from "./igdb-fixture.mjs";

test("health, routing, method checks and maintenance", async () => {
  resetRateLimitsForTest();
  const env = makeEnv();
  const health = await worker.fetch(get("/v1/health"), env, makeCtx());
  assert.equal(health.status, 200);
  const body = await health.json();
  assert.equal(body.schema, 1);
  assert.equal(body.status, "ok");
  assert.equal(body.configured.igdb, true);
  assert.equal(body.configured.steamgriddb, true);
  assert.ok(!JSON.stringify(body).includes("fake-client-secret-value"));

  assert.equal((await worker.fetch(get("/v1/nope"), env, makeCtx())).status, 404);
  assert.equal((await worker.fetch(new Request("https://media.example/v1/health", { method: "POST" }), env, makeCtx())).status, 404);

  const maint = makeEnv({ MAINTENANCE: "1" });
  assert.equal((await worker.fetch(get("/v1/health"), maint, makeCtx())).status, 503);
  assert.equal((await worker.fetch(get("/v1/match?title=Mock+Quest"), maint, makeCtx())).status, 503);
});

test("validation rejects bad titles, ids and injection attempts without upstream calls", async () => {
  resetRateLimitsForTest();
  const { fetchImpl, calls } = igdbHandler();
  const env = makeEnv({ __fetch: fetchImpl });
  for (const path of [
    "/v1/match",
    "/v1/match?title=",
    `/v1/match?title=${"a".repeat(121)}`,
    "/v1/match?title=Bad%22%3B+limit+500",
    "/v1/match?title=Bad%5Cquote",
    "/v1/match?title=Bad%00char",
    "/v1/match?title=Mock+Quest&year=99",
    "/v1/match?title=Mock+Quest&steam=480",
    "/v1/match?title=Mock+Quest&steam=abc",
    "/v1/game/abc",
    "/v1/game/0",
    "/v1/sgdb/art/notanid",
  ]) {
    const response = await worker.fetch(get(path), env, makeCtx());
    assert.equal(response.status, 400, path);
  }
  assert.equal(calls.length, 0);
});

test("IGDB match and game normalize responses, prefer steam and refresh token on 401", async () => {
  resetRateLimitsForTest();
  const handler = igdbHandler({ authFailures: 1 });
  const env = makeEnv({ __fetch: handler.fetchImpl, __nowMs: () => 1_800_000_000_000 });
  const match = await worker.fetch(get("/v1/match?title=Mock+Quest&year=2021&platform=PC"), env, makeCtx());
  assert.equal(match.status, 200);
  const matched = await match.json();
  assert.equal(matched.schema, 1);
  assert.ok(matched.candidates.length <= 5);
  assert.equal(matched.candidates[0].name, "Mock Quest");
  assert.equal(matched.candidates[0].releaseYear, 2021);
  assert.ok(matched.candidates[0].score > 0);
  assert.equal(handler.counts().tokenCalls, 2, "401 refreshed the Twitch token once");

  const steam = await worker.fetch(get("/v1/match?title=Mock+Quest&steam=12345"), env, makeCtx());
  const steamBody = await steam.json();
  assert.equal(steamBody.candidates[0].id, "42");
  assert.equal(steamBody.candidates[0].score, 1);

  const game = await worker.fetch(get("/v1/game/42"), env, makeCtx());
  assert.equal(game.status, 200);
  const g = await game.json();
  assert.equal(g.id, "42");
  assert.equal(g.name, "Mock Game");
  assert.deepEqual(g.genres, ["Action", "RPG"]);
  assert.deepEqual(g.developers, ["Dev One"]);
  assert.deepEqual(g.publishers, ["Pub One"]);
  assert.equal(g.cover.imageId, "cover_1");
  assert.equal(g.artworks.length, 1);
  assert.equal(g.artworks[0].imageId, "art_1");
  assert.equal(g.screenshots[0].width, 1920);
  assert.equal(g.url, "https://www.igdb.com/games/mock-game");
  assert.ok(!JSON.stringify(g).includes("tok-secret-123"));
  assert.ok(!JSON.stringify(g).includes("fake-client-secret-value"));
});

test("cache hit, negative cache, error cache and coalescing", async () => {
  resetRateLimitsForTest();
  let now = 1_800_000_000_000;
  const handler = igdbHandler({ delayMs: 15 });
  const env = makeEnv({ __fetch: handler.fetchImpl, __nowMs: () => now });
  const ctx = makeCtx();

  const first = await worker.fetch(get("/v1/game/42"), env, ctx);
  assert.equal(first.status, 200);
  assert.equal(first.headers.get("X-Cache"), "MISS");
  const before = handler.counts().gamesCalls;
  const second = await worker.fetch(get("/v1/game/42"), env, ctx);
  assert.equal(second.status, 200);
  assert.equal(second.headers.get("X-Cache"), "HIT");
  assert.equal(handler.counts().gamesCalls, before);

  const missing = await worker.fetch(get("/v1/game/999"), env, ctx);
  assert.equal(missing.status, 404);
  const missingAgain = await worker.fetch(get("/v1/game/999"), env, ctx);
  assert.equal(missingAgain.status, 404);
  assert.equal(missingAgain.headers.get("X-Cache"), "HIT");
  assert.equal(handler.counts().gamesCalls, before + 1);

  const errorHandler = igdbHandler({ gamesError: 500 });
  const errorEnv = makeEnv({ __fetch: errorHandler.fetchImpl, __nowMs: () => now });
  const failed = await worker.fetch(get("/v1/match?title=Error+Game"), errorEnv, makeCtx());
  assert.equal(failed.status, 503);
  assert.ok(Number(failed.headers.get("Retry-After")) >= 1);
  const failedText = await failed.text();
  assert.ok(!failedText.includes("secret upstream body"));
  const failedCalls = errorHandler.counts().gamesCalls;
  const cachedFailure = await worker.fetch(get("/v1/match?title=Error+Game"), errorEnv, makeCtx());
  assert.equal(cachedFailure.status, 503);
  assert.equal(cachedFailure.headers.get("X-Cache"), "HIT");
  assert.equal(errorHandler.counts().gamesCalls, failedCalls);
  now += 61_000;
  await worker.fetch(get("/v1/match?title=Error+Game"), errorEnv, makeCtx());
  assert.equal(errorHandler.counts().gamesCalls, failedCalls + 1);

  resetRateLimitsForTest();
  const coalesceHandler = igdbHandler({ delayMs: 25 });
  const coalesceEnv = makeEnv({ __fetch: coalesceHandler.fetchImpl, __nowMs: () => now });
  const [a, b] = await Promise.all([
    worker.fetch(get("/v1/match?title=Coalesce+Me"), coalesceEnv, makeCtx()),
    worker.fetch(get("/v1/match?title=Coalesce+Me"), coalesceEnv, makeCtx()),
  ]);
  assert.equal(a.status, 200);
  assert.equal(b.status, 200);
  assert.equal(a.headers.get("X-Cache"), "MISS");
  assert.equal(b.headers.get("X-Cache"), "MISS");
  assert.deepEqual(await a.json(), await b.json());
  assert.equal(coalesceHandler.counts().gamesCalls, 1, "two concurrent identical matches share one IGDB search");
});

test("unconfigured upstream returns 503 without leaking env names or values", async () => {
  resetRateLimitsForTest();
  const env = makeEnv({ TWITCH_CLIENT_ID: "", TWITCH_CLIENT_SECRET: "" });
  const response = await worker.fetch(get("/v1/match?title=No+Keys"), env, makeCtx());
  assert.equal(response.status, 503);
  const text = await response.text();
  assert.ok(!text.includes("TWITCH_CLIENT"));
  assert.ok(!text.includes("fake-"));
  const health = await (await worker.fetch(get("/v1/health"), env, makeCtx())).json();
  assert.equal(health.configured.igdb, false);
});

test("SGDB requests never reach upstream when only IGDB is configured", async () => {
  resetRateLimitsForTest();
  const { fetchImpl, calls } = fakeFetch(async () => ({ body: {} }));
  const env = makeEnv({ __fetch: fetchImpl, STEAMGRIDDB_API_KEY: "" });
  const response = await worker.fetch(get("/v1/sgdb/match?title=No+Keys"), env, makeCtx());
  assert.equal(response.status, 503);
  assert.equal(calls.length, 0);
});
