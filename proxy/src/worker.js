import { configFromEnv } from "./config.js";
import { validateInstallId } from "./validate.js";
import { errorResponse } from "./http.js";
import {
  routeGame,
  routeHealth,
  routeMatch,
  routeSgdbArt,
  routeSgdbMatch,
} from "./handlers.js";
import { IgdbGate, SgdbGate } from "./gate.js";

export { IgdbGate, SgdbGate };

const rateBuckets = new Map();

export function resetRateLimitsForTest() {
  rateBuckets.clear();
}

function checkRateLimit(key, limit, nowMs) {
  if (!key || !Number.isFinite(limit) || limit <= 0) return { ok: true };
  const windowMs = 60_000;
  const windowStart = Math.floor(nowMs / windowMs) * windowMs;
  let bucket = rateBuckets.get(key);
  if (!bucket || bucket.windowStart !== windowStart) {
    bucket = { windowStart, count: 0 };
    rateBuckets.set(key, bucket);
    if (rateBuckets.size > 5000) {
      for (const [k, v] of rateBuckets) {
        if (v.windowStart !== windowStart) rateBuckets.delete(k);
      }
    }
  }
  bucket.count += 1;
  if (bucket.count > limit) {
    return { ok: false, retryAfterSec: Math.max(1, Math.ceil((windowStart + windowMs - nowMs) / 1000)) };
  }
  return { ok: true };
}

function depsFor(env) {
  const fetchImpl =
    env && typeof env.__fetch === "function" ? env.__fetch : globalThis.fetch.bind(globalThis);
  const nowMs = env && typeof env.__nowMs === "function" ? env.__nowMs : Date.now;
  return { fetchImpl, nowMs };
}

export default {
  async fetch(request, env, ctx) {
    const config = configFromEnv(env);
    if (config.maintenance) return errorResponse(503, "maintenance", 300);
    if (request.method !== "GET") return errorResponse(404, "not_found");
    const url = new URL(request.url);
    if (url.pathname === "/v1/health") return routeHealth(env);

    const deps = depsFor(env);
    const now = deps.nowMs();
    const ip = (request.headers.get("CF-Connecting-IP") || "unknown").trim();
    const installId = validateInstallId(request.headers.get("X-Radial-Install-Id"));
    const ipLimit = checkRateLimit(`ip:${ip}`, config.limits.perIpPerMin, now);
    if (!ipLimit.ok) return errorResponse(429, "rate_limited", ipLimit.retryAfterSec);
    if (installId) {
      const installLimit = checkRateLimit(
        `install:${installId}`,
        config.limits.perInstallPerMin,
        now,
      );
      if (!installLimit.ok) return errorResponse(429, "rate_limited", installLimit.retryAfterSec);
    }

    if (url.pathname === "/v1/match") return routeMatch(env, ctx, deps, url);
    if (url.pathname === "/v1/sgdb/match") return routeSgdbMatch(env, ctx, deps, url);
    const gameMatch = /^\/v1\/game\/([^/]+)$/.exec(url.pathname);
    if (gameMatch) return routeGame(env, ctx, deps, decodeURIComponent(gameMatch[1]));
    const artMatch = /^\/v1\/sgdb\/art\/([^/]+)$/.exec(url.pathname);
    if (artMatch) return routeSgdbArt(env, ctx, deps, decodeURIComponent(artMatch[1]));
    return errorResponse(404, "not_found");
  },
};
