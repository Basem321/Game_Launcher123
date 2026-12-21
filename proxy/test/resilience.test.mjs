import { test } from "node:test";
import assert from "node:assert/strict";
import worker, { resetRateLimitsForTest } from "../src/worker.js";
import { cacheKey } from "../src/cache.js";
import { fakeFetch, fakeGate, get, makeCtx, makeEnv } from "./helpers.mjs";
import { igdbHandler } from "./igdb-fixture.mjs";

test("stale-while-revalidate serves stale game and refreshes in background", async () => {
  resetRateLimitsForTest();
  const now = 1_800_000_000_000;
  const handler = igdbHandler();
  const env = makeEnv({ __fetch: handler.fetchImpl, __nowMs: () => now });
  const key = cacheKey("game", { id: "77" });
  env.DB.rows.set(key, {
    key,
    kind: "game",
    body: JSON.stringify({ schema: 1, id: "77", name: "Stale Game" }),
    fetched_at: now - 15 * 86400 * 1000,
    expires_at: now - 3600 * 1000,
  });
  const ctx = makeCtx();
  const stale = await worker.fetch(get("/v1/game/77"), env, ctx);
  assert.equal(stale.status, 200);
  assert.equal(stale.headers.get("X-Cache"), "STALE");
  assert.equal((await stale.json()).name, "Stale Game");
  assert.equal(ctx.pending.length, 1);
  await Promise.all(ctx.pending);
  assert.equal(env.DB.rows.get(key).body.includes("Fresh Game"), true);
});

test("rate limits per IP/install, budget gate and maintenance", async () => {
  resetRateLimitsForTest();
  const handler = igdbHandler();
  const env = makeEnv({
    __fetch: handler.fetchImpl,
    __nowMs: () => 1_800_000_000_000,
    RATE_LIMIT_PER_IP: "1",
    RATE_LIMIT_PER_INSTALL: "1",
  });
  const ok = await worker.fetch(get("/v1/match?title=Limit+One"), env, makeCtx());
  assert.equal(ok.status, 200);
  const blocked = await worker.fetch(get("/v1/match?title=Limit+Two"), env, makeCtx());
  assert.equal(blocked.status, 429);
  assert.ok(Number(blocked.headers.get("Retry-After")) >= 1);
  resetRateLimitsForTest();
  const install = "install-abcdef12";
  const firstInstall = await worker.fetch(
    get("/v1/match?title=Install+One", { "CF-Connecting-IP": "203.0.113.20", "X-Radial-Install-Id": install }),
    env,
    makeCtx(),
  );
  assert.equal(firstInstall.status, 200);
  const secondInstall = await worker.fetch(
    get("/v1/match?title=Install+Two", { "CF-Connecting-IP": "203.0.113.21", "X-Radial-Install-Id": install }),
    env,
    makeCtx(),
  );
  assert.equal(secondInstall.status, 429);

  resetRateLimitsForTest();
  const budgetEnv = makeEnv({
    __fetch: handler.fetchImpl,
    IGDB_GATE: fakeGate({ fail: { reason: "budget_exhausted", retryAfter: 3600 } }),
  });
  const budget = await worker.fetch(get("/v1/match?title=Budget+Miss"), budgetEnv, makeCtx());
  assert.equal(budget.status, 503);
  assert.equal((await budget.json()).error, "budget_exhausted");
  assert.equal(budget.headers.get("Retry-After"), "3600");
});

test("SGDB match and art normalize, filter hosts/adult content and stay small", async () => {
  resetRateLimitsForTest();
  const { fetchImpl, calls } = fakeFetch(async (entry) => {
    if (entry.url.includes("/games/steam/123")) {
      return { body: { success: true, data: { id: 55, name: "Mock Game" } } };
    }
    if (entry.url.includes("/games/steam/404")) {
      return { status: 404, body: {} };
    }
    if (entry.url.includes("/search/autocomplete/")) {
      if (entry.url.includes("Ambiguous")) {
        return { body: { data: [{ id: 1, name: "Ambiguous" }, { id: 2, name: "Ambiguous" }] } };
      }
      return { body: { data: [{ id: 55, name: "Mock Game" }] } };
    }
    if (entry.url.includes("/heroes/game/55")) {
      return {
        body: {
          data: [
            { url: "https://cdn2.steamgriddb.com/hero/nsfw.png", width: 1920, height: 1080, score: 10, nsfw: true, style: "no_logo" },
            { url: "https://evil.example/hero.png", width: 1920, height: 1080, score: 9, style: "no_logo" },
            { url: "https://cdn2.steamgriddb.com/hero/ok.png", width: 1920, height: 1080, score: 8, style: "no_logo", nsfw: false },
            { url: "https://cdn.steamgriddb.com/hero/small.png", width: 640, height: 360, score: 9, style: "no_logo" },
          ],
        },
      };
    }
    if (entry.url.includes("/grids/game/55")) {
      return {
        body: {
          data: [
            { url: "https://cdn2.steamgriddb.com/grid/ok.png", width: 600, height: 900, score: 7, style: "alternate" },
            { url: "https://cdn2.steamgriddb.com/grid/wide.png", width: 900, height: 600, score: 9, style: "alternate" },
          ],
        },
      };
    }
    if (entry.url.includes("/logos/game/55")) {
      return { body: { data: [{ url: "https://cdn2.steamgriddb.com/logo/ok.png", width: 500, height: 200, score: 6, style: "official" }] } };
    }
    if (entry.url.includes("/game/999")) return { body: { data: [] } };
    throw new Error(`unexpected SGDB fetch ${entry.url}`);
  });
  const env = makeEnv({ __fetch: fetchImpl });
  const match = await worker.fetch(get("/v1/sgdb/match?title=Mock+Game&steam=123"), env, makeCtx());
  assert.equal(match.status, 200);
  assert.equal((await match.json()).gameId, "55");
  assert.ok(calls.some((c) => c.url.includes("/games/steam/123")));

  resetRateLimitsForTest();
  const art = await worker.fetch(get("/v1/sgdb/art/55"), env, makeCtx());
  assert.equal(art.status, 200);
  const body = await art.json();
  assert.equal(body.schema, 1);
  assert.equal(body.gameId, "55");
  assert.deepEqual(body.heroes.map((h) => h.url), ["https://cdn2.steamgriddb.com/hero/ok.png"]);
  assert.deepEqual(body.grids.map((g) => g.url), ["https://cdn2.steamgriddb.com/grid/ok.png"]);
  assert.equal(body.logos[0].url, "https://cdn2.steamgriddb.com/logo/ok.png");
  assert.ok(!JSON.stringify(body).includes("nsfw.png"));
  assert.ok(!JSON.stringify(body).includes("evil.example"));

  const ambiguous = await worker.fetch(get("/v1/sgdb/match?title=Ambiguous"), env, makeCtx());
  assert.equal(ambiguous.status, 404);

  resetRateLimitsForTest();
  const emptyArt = await worker.fetch(get("/v1/sgdb/art/999"), env, makeCtx());
  assert.equal(emptyArt.status, 404);
  const emptyAgain = await worker.fetch(get("/v1/sgdb/art/999"), env, makeCtx());
  assert.equal(emptyAgain.status, 404);
  assert.equal(emptyAgain.headers.get("X-Cache"), "HIT");
});
