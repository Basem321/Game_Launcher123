// Hot cache (Cache API) + durable cache (D1) + per-isolate coalescing.
// D1 is used instead of KV because the free plan allows only 1,000 KV writes/day.

const inflight = new Map();

export function cacheKey(kind, params) {
  const normalized = {};
  for (const key of Object.keys(params).sort()) {
    const value = params[key];
    if (value !== null && value !== undefined && value !== "") normalized[key] = String(value);
  }
  return `${kind}:${JSON.stringify(normalized)}`;
}

function hotUrl(key) {
  return `https://radial-media-cache.invalid/${encodeURIComponent(key)}`;
}

function hotCache(env) {
  if (env && env.__cache) return env.__cache;
  try {
    return globalThis.caches && globalThis.caches.default ? globalThis.caches.default : null;
  } catch {
    return null;
  }
}

export async function getHot(env, key) {
  const cache = hotCache(env);
  if (!cache) return null;
  try {
    const response = await cache.match(new Request(hotUrl(key), { method: "GET" }));
    if (!response) return null;
    return await response.json();
  } catch {
    return null;
  }
}

export async function putHot(env, key, body, ttlSec) {
  const cache = hotCache(env);
  if (!cache) return;
  try {
    const response = new Response(JSON.stringify(body), {
      status: 200,
      headers: {
        "Content-Type": "application/json; charset=utf-8",
        "Cache-Control": `max-age=${Math.max(1, ttlSec)}`,
      },
    });
    await cache.put(new Request(hotUrl(key), { method: "GET" }), response);
  } catch {
    // Cache API failures are best-effort; D1 remains the durable layer.
  }
}

export async function getD1(env, key) {
  if (!env || !env.DB) return null;
  try {
    const row = await env.DB.prepare(
      "SELECT kind, body, fetched_at, expires_at FROM cache WHERE key = ?",
    )
      .bind(key)
      .first();
    if (!row) return null;
    return {
      kind: row.kind,
      body: JSON.parse(row.body),
      fetchedAt: Number(row.fetched_at),
      expiresAt: Number(row.expires_at),
    };
  } catch {
    return null;
  }
}

export async function putD1(env, key, kind, body, fetchedAt, expiresAt) {
  if (!env || !env.DB) return;
  try {
    await env.DB.prepare(
      "INSERT INTO cache (key, kind, body, fetched_at, expires_at) VALUES (?, ?, ?, ?, ?) " +
        "ON CONFLICT(key) DO UPDATE SET kind = excluded.kind, body = excluded.body, " +
        "fetched_at = excluded.fetched_at, expires_at = excluded.expires_at",
    )
      .bind(key, kind, JSON.stringify(body), fetchedAt, expiresAt)
      .run();
  } catch {
    // Durable cache is an optimization; never fail the request on a D1 error.
  }
}

export async function writeCache(env, key, kind, body, ttlSec, nowMs) {
  const fetchedAt = nowMs;
  const expiresAt = nowMs + Math.max(1, ttlSec) * 1000;
  await putD1(env, key, kind, body, fetchedAt, expiresAt);
  if (kind !== "not_found" && kind !== "error") await putHot(env, key, body, ttlSec);
  return { kind, body, fetchedAt, expiresAt };
}

export async function readCache(env, key, kind, nowMs, staleSec = 0) {
  const hot = await getHot(env, key);
  if (hot) {
    return { state: "fresh", body: hot, source: "hot" };
  }
  const row = await getD1(env, key);
  if (!row || row.kind !== kind) return null;
  if (row.expiresAt > nowMs) {
    if (kind !== "not_found" && kind !== "error") {
      await putHot(env, key, row.body, Math.max(1, Math.floor((row.expiresAt - nowMs) / 1000)));
    }
    return { state: "fresh", body: row.body, source: "d1" };
  }
  if (staleSec > 0 && nowMs - row.expiresAt <= staleSec * 1000) {
    return { state: "stale", body: row.body, source: "d1" };
  }
  return null;
}

export async function coalesce(key, work) {
  const existing = inflight.get(key);
  if (existing) return existing;
  const promise = (async () => work())().finally(() => {
    if (inflight.get(key) === promise) inflight.delete(key);
  });
  inflight.set(key, promise);
  return promise;
}
