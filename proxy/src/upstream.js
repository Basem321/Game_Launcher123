import {
  IGDB_BASE,
  MAX_UPSTREAM_BODY_BYTES,
  SGDB_BASE,
  TWITCH_TOKEN_URL,
} from "./config.js";

export class UpstreamError extends Error {
  constructor(status, retryAfterSec = 30, reason = "upstream_unavailable") {
    super(reason);
    this.name = "UpstreamError";
    this.status = status;
    this.retryAfterSec = Math.max(1, Math.min(3600, Number(retryAfterSec) || 30));
    this.reason = reason;
  }
}

function parseRetryAfter(response, fallback = 30) {
  const raw = response.headers && response.headers.get ? response.headers.get("Retry-After") : null;
  const value = Number.parseInt(String(raw ?? ""), 10);
  if (!Number.isFinite(value) || value <= 0) return fallback;
  return Math.max(1, Math.min(3600, value));
}

async function fetchWithTimeout(fetchImpl, url, init, timeoutMs = 8000) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    return await fetchImpl(url, { ...init, signal: controller.signal });
  } catch {
    throw new UpstreamError(503, 5, "network");
  } finally {
    clearTimeout(timer);
  }
}

async function readJson(response) {
  let text = "";
  try {
    text = await response.text();
  } catch {
    throw new UpstreamError(503, 5, "network");
  }
  if (text.length > MAX_UPSTREAM_BODY_BYTES) throw new UpstreamError(503, 30, "upstream_too_large");
  try {
    return JSON.parse(text);
  } catch {
    throw new UpstreamError(503, 30, "upstream_bad_json");
  }
}

function kv(env) {
  const binding = env && env.TOKEN_KV;
  if (!binding || typeof binding.get !== "function" || typeof binding.put !== "function") return null;
  return binding;
}

export async function readKvJson(env, key) {
  const store = kv(env);
  if (!store) return null;
  try {
    const raw = await store.get(key);
    if (!raw) return null;
    return typeof raw === "string" ? JSON.parse(raw) : raw;
  } catch {
    return null;
  }
}

export async function writeKvJson(env, key, value, ttlSec) {
  const store = kv(env);
  if (!store) return;
  try {
    await store.put(key, JSON.stringify(value), { expirationTtl: Math.max(60, ttlSec) });
  } catch {
    // Token cache is best-effort; a miss only costs an extra token request.
  }
}

async function deleteKv(env, key) {
  const store = kv(env);
  if (!store || typeof store.delete !== "function") return;
  try {
    await store.delete(key);
  } catch {
    // Ignore cache deletion failures.
  }
}

const TOKEN_KEY = "twitch_app_token_v1";

export async function getTwitchToken(env, deps, force = false) {
  const clientId = String((env && env.TWITCH_CLIENT_ID) || "").trim();
  const clientSecret = String((env && env.TWITCH_CLIENT_SECRET) || "").trim();
  if (!clientId || !clientSecret) throw new UpstreamError(503, 60, "igdb_unconfigured");
  const now = deps.nowMs();
  if (!force) {
    const cached = await readKvJson(env, TOKEN_KEY);
    if (cached && typeof cached.token === "string" && cached.token && Number(cached.expiresAt) - 60_000 > now) {
      return cached.token;
    }
  }
  const url =
    `${TWITCH_TOKEN_URL}?client_id=${encodeURIComponent(clientId)}` +
    `&client_secret=${encodeURIComponent(clientSecret)}&grant_type=client_credentials`;
  const response = await fetchWithTimeout(
    deps.fetchImpl,
    url,
    { method: "POST", headers: { Accept: "application/json" } },
    8000,
  );
  if (response.status === 429 || response.status >= 500) {
    throw new UpstreamError(503, parseRetryAfter(response, 30), "token_upstream");
  }
  if (response.status >= 400) throw new UpstreamError(503, 60, "token_rejected");
  const json = await readJson(response);
  const token = json && typeof json.access_token === "string" ? json.access_token : "";
  if (!token) throw new UpstreamError(503, 60, "token_invalid");
  const expiresIn = Number(json.expires_in);
  const lifetime = Number.isFinite(expiresIn) && expiresIn > 0 ? expiresIn : 3600;
  const margin = 300;
  await writeKvJson(
    env,
    TOKEN_KEY,
    { token, expiresAt: now + Math.max(60, lifetime - margin) * 1000 },
    Math.max(60, lifetime - margin),
  );
  return token;
}

export async function igdbPost(env, endpoint, query, deps) {
  const clientId = String((env && env.TWITCH_CLIENT_ID) || "").trim();
  let token = await getTwitchToken(env, deps, false);
  for (let attempt = 0; attempt < 2; attempt += 1) {
    const response = await fetchWithTimeout(
      deps.fetchImpl,
      `${IGDB_BASE}/${endpoint}`,
      {
        method: "POST",
        headers: {
          "Client-ID": clientId,
          Authorization: `Bearer ${token}`,
          "Content-Type": "text/plain",
          Accept: "application/json",
        },
        body: query,
      },
      8000,
    );
    if (response.status === 401 && attempt === 0) {
      await deleteKv(env, TOKEN_KEY);
      token = await getTwitchToken(env, deps, true);
      continue;
    }
    if (response.status === 429 || response.status >= 500) {
      throw new UpstreamError(503, parseRetryAfter(response, 30), "igdb_upstream");
    }
    if (response.status >= 400) throw new UpstreamError(503, 30, "igdb_rejected");
    const json = await readJson(response);
    return Array.isArray(json) ? json : [];
  }
  throw new UpstreamError(503, 30, "igdb_auth");
}

export async function sgdbGet(env, path, deps) {
  const key = String((env && env.STEAMGRIDDB_API_KEY) || "").trim();
  if (!key) throw new UpstreamError(503, 60, "sgdb_unconfigured");
  const response = await fetchWithTimeout(
    deps.fetchImpl,
    `${SGDB_BASE}${path}`,
    {
      method: "GET",
      headers: { Authorization: `Bearer ${key}`, Accept: "application/json" },
    },
    8000,
  );
  if (response.status === 404) return null;
  if (response.status === 429 || response.status >= 500) {
    throw new UpstreamError(503, parseRetryAfter(response, 30), "sgdb_upstream");
  }
  if (response.status >= 400) throw new UpstreamError(503, 30, "sgdb_rejected");
  return readJson(response);
}
