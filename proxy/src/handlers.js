import { SCHEMA_VERSION, configFromEnv } from "./config.js";
import { cacheKey, coalesce, readCache, writeCache } from "./cache.js";
import {
  validateNumericId,
  validateOptionalText,
  validateSteamId,
  validateTitle,
  validateYear,
} from "./validate.js";
import { UpstreamError } from "./upstream.js";
import { gameIgdb, matchIgdb } from "./igdb.js";
import { artSgdb, matchSgdb } from "./sgdb.js";
import { errorResponse, jsonResponse } from "./http.js";

async function gateCall(env, bindingName, path) {
  const binding = env && env[bindingName];
  if (!binding || typeof binding.idFromName !== "function") return { ok: true };
  try {
    const stub = binding.get(binding.idFromName("global"));
    const response = await stub.fetch(`https://gate${path}`, { method: "POST" });
    if (response.ok) return { ok: true };
    let body = {};
    try {
      body = await response.json();
    } catch {
      body = {};
    }
    const retryAfter = Number(response.headers.get("Retry-After")) || 30;
    return { ok: false, retryAfterSec: retryAfter, reason: body.reason || "gate" };
  } catch {
    return { ok: false, retryAfterSec: 5, reason: "gate_unavailable" };
  }
}

async function gateAcquire(env, bindingName) {
  return gateCall(env, bindingName, "/acquire");
}

async function gateRelease(env, bindingName) {
  await gateCall(env, bindingName, "/release");
}

async function cachedCompute(env, ctx, deps, options) {
  const { kind, params, cacheKind, staleSec, errorTtlSec, gateName, compute } = options;
  const key = cacheKey(kind, params);
  const now = deps.nowMs();
  const cached = await readCache(env, key, cacheKind, now, staleSec);
  if (cached && cached.state === "fresh") {
    return { status: 200, body: cached.body, headers: { "X-Cache": "HIT" } };
  }
  const notFound = await readCache(env, key, "not_found", now, 0);
  if (notFound) return { status: 404, body: notFound.body, headers: { "X-Cache": "HIT" } };
  const cachedError = await readCache(env, key, "error", now, 0);
  if (cachedError) {
    const retry = Number(cachedError.body && cachedError.body.retryAfterSec) || 30;
    return {
      status: 503,
      body: cachedError.body,
      headers: { "X-Cache": "HIT", "Retry-After": String(retry) },
    };
  }
  if (cached && cached.state === "stale") {
    const refresh = coalesce(`refresh:${key}`, async () => {
      const gate = await gateAcquire(env, gateName);
      if (!gate.ok) return null;
      try {
        return await compute();
      } catch {
        return null;
      } finally {
        await gateRelease(env, gateName);
      }
    })
      .then((result) => {
        if (result && result.cache) {
          return writeCache(env, key, result.cache.kind, result.body, result.cache.ttlSec, deps.nowMs());
        }
        return null;
      })
      .catch(() => null);
    if (ctx && typeof ctx.waitUntil === "function") ctx.waitUntil(refresh);
    return { status: 200, body: cached.body, headers: { "X-Cache": "STALE" } };
  }
  const outcome = await coalesce(`${key}:${cacheKind}`, async () => {
    const gate = await gateAcquire(env, gateName);
    if (!gate.ok) {
      return {
        status: 503,
        body: { schema: SCHEMA_VERSION, error: gate.reason === "budget_exhausted" ? "budget_exhausted" : "busy" },
        retryAfterSec: gate.retryAfterSec,
        cache: null,
      };
    }
    try {
      const result = await compute();
      if (result.cache) {
        await writeCache(env, key, result.cache.kind, result.body, result.cache.ttlSec, deps.nowMs());
      }
      return result;
    } catch (error) {
      const upstream = error instanceof UpstreamError ? error : new UpstreamError(503, 30, "internal");
      const body = { schema: SCHEMA_VERSION, error: upstream.reason, retryAfterSec: upstream.retryAfterSec };
      const ttlSec = Math.min(60, Math.max(1, errorTtlSec || 60));
      await writeCache(env, key, "error", body, ttlSec, deps.nowMs());
      return {
        status: upstream.status,
        body,
        retryAfterSec: upstream.retryAfterSec,
        cache: null,
      };
    } finally {
      await gateRelease(env, gateName);
    }
  });
  const headers = { "X-Cache": "MISS" };
  if (outcome.retryAfterSec) headers["Retry-After"] = String(outcome.retryAfterSec);
  return { status: outcome.status, body: outcome.body, headers };
}

function parseMatchQuery(url) {
  const title = validateTitle(url.searchParams.get("title"));
  if (!title.ok) return { ok: false, error: title.error };
  const year = validateYear(url.searchParams.get("year"));
  if (!year.ok) return { ok: false, error: year.error };
  const platform = validateOptionalText(url.searchParams.get("platform"), 40, "platform");
  if (!platform.ok) return { ok: false, error: platform.error };
  const steam = validateSteamId(url.searchParams.get("steam"));
  if (!steam.ok) return { ok: false, error: steam.error };
  return {
    ok: true,
    value: { title: title.value, year: year.value, platform: platform.value, steam: steam.value },
  };
}

export function routeHealth(env) {
  const config = configFromEnv(env);
  return jsonResponse({
    schema: SCHEMA_VERSION,
    status: "ok",
    service: "radial-media",
    configured: { igdb: config.igdbConfigured, steamgriddb: config.sgdbConfigured },
    endpoints: ["/v1/health", "/v1/match", "/v1/game/{id}", "/v1/sgdb/match", "/v1/sgdb/art/{id}"],
  });
}

export async function routeMatch(env, ctx, deps, url) {
  const config = configFromEnv(env);
  const parsed = parseMatchQuery(url);
  if (!parsed.ok) return errorResponse(400, "invalid_request");
  const params = parsed.value;
  const result = await cachedCompute(env, ctx, deps, {
    kind: "match",
    params,
    cacheKind: "match",
    staleSec: 0,
    errorTtlSec: config.ttl.errorSec,
    gateName: "IGDB_GATE",
    compute: async () => {
      const body = await matchIgdb(env, params, deps);
      const ttl = body.candidates.length > 0 ? config.ttl.matchHitSec : config.ttl.notFoundSec;
      return { status: 200, body, cache: { kind: "match", ttlSec: ttl } };
    },
  });
  return jsonResponse(result.body, result.status, result.headers);
}

export async function routeGame(env, ctx, deps, rawId) {
  const config = configFromEnv(env);
  const id = validateNumericId(rawId);
  if (!id.ok) return errorResponse(400, "invalid_request");
  const result = await cachedCompute(env, ctx, deps, {
    kind: "game",
    params: { id: id.value },
    cacheKind: "game",
    staleSec: config.ttl.gameStaleSec,
    errorTtlSec: config.ttl.errorSec,
    gateName: "IGDB_GATE",
    compute: async () => {
      const body = await gameIgdb(env, id.value, deps);
      if (!body) {
        return {
          status: 404,
          body: { schema: SCHEMA_VERSION, error: "not_found" },
          cache: { kind: "not_found", ttlSec: config.ttl.notFoundSec },
        };
      }
      return { status: 200, body, cache: { kind: "game", ttlSec: config.ttl.gameHitSec } };
    },
  });
  return jsonResponse(result.body, result.status, result.headers);
}

export async function routeSgdbMatch(env, ctx, deps, url) {
  const config = configFromEnv(env);
  const parsed = parseMatchQuery(url);
  if (!parsed.ok) return errorResponse(400, "invalid_request");
  const params = { title: parsed.value.title, steam: parsed.value.steam };
  const result = await cachedCompute(env, ctx, deps, {
    kind: "sgdb_match",
    params,
    cacheKind: "sgdb_match",
    staleSec: 0,
    errorTtlSec: config.ttl.errorSec,
    gateName: "SGDB_GATE",
    compute: async () => {
      const body = await matchSgdb(env, params, deps);
      if (!body) {
        return {
          status: 404,
          body: { schema: SCHEMA_VERSION, error: "not_found" },
          cache: { kind: "not_found", ttlSec: config.ttl.notFoundSec },
        };
      }
      return { status: 200, body, cache: { kind: "sgdb_match", ttlSec: config.ttl.sgdbMatchHitSec } };
    },
  });
  return jsonResponse(result.body, result.status, result.headers);
}

export async function routeSgdbArt(env, ctx, deps, rawId) {
  const config = configFromEnv(env);
  const id = validateNumericId(rawId);
  if (!id.ok) return errorResponse(400, "invalid_request");
  const result = await cachedCompute(env, ctx, deps, {
    kind: "sgdb_art",
    params: { id: id.value },
    cacheKind: "sgdb_art",
    staleSec: config.ttl.gameStaleSec,
    errorTtlSec: config.ttl.errorSec,
    gateName: "SGDB_GATE",
    compute: async () => {
      const body = await artSgdb(env, id.value, deps);
      if (!body) {
        return {
          status: 404,
          body: { schema: SCHEMA_VERSION, error: "not_found" },
          cache: { kind: "not_found", ttlSec: config.ttl.notFoundSec },
        };
      }
      return { status: 200, body, cache: { kind: "sgdb_art", ttlSec: config.ttl.sgdbArtHitSec } };
    },
  });
  return jsonResponse(result.body, result.status, result.headers);
}
