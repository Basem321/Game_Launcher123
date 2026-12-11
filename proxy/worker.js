// Radial Launcher media proxy — Cloudflare Worker (optional companion, stage 5).
//
// Deploys as a standalone worker so end users can resolve game media WITHOUT any API keys.
// The launcher only reads the Base URL from Settings ("Media Proxy URL").
//
// Setup:
//   1. wrangler deploy  (see docs/PROXY.md)
//   2. wrangler secret put IGDB_CLIENT_ID
//   3. wrangler secret put IGDB_CLIENT_SECRET
//   4. wrangler secret put STEAMGRIDDB_API_KEY
//
// Behavior per plan:
//   - Keys live only in Cloudflare Secrets, never in the client and never in code that ships.
//   - 24h cache for resolved games (Cache API, keyed per query).
//   - Fixed-window rate limit per IP (default 60 requests / 10 minutes).
//   - Same GameMediaInfo JSON shape the launcher's ProxyMediaService maps:
//     { found, title, genre, description, logoUrl, coverUrl, posterUrl,
//       video: { url, type, alternatives: [] },
//       backgroundCandidates: [ { url, source, width, height, panoramic } ] }

const IGDB_IMAGE = "https://images.igdb.com/igdb/image/upload";
const CACHE_TTL_SECONDS = 24 * 60 * 60;
const RATE_WINDOW_MS = 10 * 60 * 1000;
const RATE_LIMIT = 60;

const IGDB_FIELDS =
  "fields name,summary,genres.name,cover.image_id,artworks.image_id,screenshots.image_id,videos.video_id;";

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);

    if (request.method === "GET" && url.pathname === "/health") {
      return json({ ok: true });
    }
    if (request.method !== "GET" || url.pathname !== "/resolve") {
      return json({ error: "not found" }, 404);
    }

    // ---- Optional deployment token (BUG-131) ---------------------------
    // Set RADIAL_PROXY_TOKEN as a worker secret to require
    // `X-Radial-Token` (sent by the launcher when configured). Without
    // it the worker relies on the per-IP rate limit below.
    if (env.RADIAL_PROXY_TOKEN) {
      const presented = request.headers.get("X-Radial-Token") || "";
      if (!tokenMatches(presented, env.RADIAL_PROXY_TOKEN)) {
        return json({ error: "unauthorized" }, 401);
      }
    }

    // ---- Per-IP fixed-window rate limit --------------------------------
    const ip = request.headers.get("CF-Connecting-IP") || "unknown";
    const limited = await rateLimited(ip, ctx);
    if (limited) return json({ error: "rate limited" }, 429);

    // ---- Cache ----------------------------------------------------------
    const rawName = url.searchParams.get("name") || "";
    const candidates = parseCandidates(url.searchParams.get("candidates"));
    // BUG-133: the candidate set is part of the identity — a bare name
    // key let the first caller poison the 24h entry for everyone else.
    const candidateHash = simpleHash(candidates.map(normalize).join("|"));
    const cacheKey = new Request(
      url.origin + "/resolve?name=" + encodeURIComponent(normalize(rawName)) +
      "&c=" + candidateHash + "&v=3", { method: "GET" });

    let cache = caches.default;
    let cached = await cache.match(cacheKey);
    if (cached) {
      const response = new Response(cached.body, cached);
      response.headers.set("X-Cache", "HIT");
      return response;
    }

    // ---- Resolve (IGDB -> SteamGridDB) -----------------------------------
    const result = await resolveGame(rawName, candidates, env, ctx);
    const response = json(result, result.found ? 200 : 200);

    if (result.found) {
      response.headers.set("Cache-Control", "public, max-age=" + CACHE_TTL_SECONDS);
      ctx.waitUntil(cache.put(cacheKey, response.clone()));
    }
    return response;
  },
};

// ---------------------------------------------------------------------------
// Resolver
// ---------------------------------------------------------------------------
async function resolveGame(rawName, candidates, env, ctx) {
  const names = [];
  if (rawName && normalize(rawName).length >= 2) names.push(rawName.trim());
  for (const candidate of candidates) {
    if (names.length >= 6) break;
    if (candidate && normalize(candidate).length >= 2 && !names.includes(candidate)) names.push(candidate);
  }
  if (names.length === 0) return { found: false };

  const igdbToken = await getIgdbToken(env, ctx);
  if (igdbToken) {
    for (const name of names) {
      const games = await igdbSearch(env, igdbToken, name, ctx);
      const match = pickBestIgdbMatch(name, games, rawName);
      if (match) return mapIgdbGame(match, name);
    }
  }

  if (env.STEAMGRIDDB_API_KEY) {
    for (const name of names) {
      const sgdbId = await sgdbSearch(env.STEAMGRIDDB_API_KEY, name);
      if (!sgdbId) continue;
      const result = await mapSteamGridDb(env.STEAMGRIDDB_API_KEY, sgdbId, name);
      if (result) return result;
    }
  }

  return { found: false };
}

function similarity(a, b) {
  a = normalize(a);
  b = normalize(b);
  if (!a || !b) return 0;
  if (a === b) return 1;
  const dist = levenshtein(a, b);
  return 1 - dist / Math.max(a.length, b.length);
}

function normalize(s) {
  return String(s || "")
    .replace(/[™®©]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
}

function levenshtein(a, b) {
  if (a === b) return 0;
  if (!a.length || !b.length) return Math.max(a.length, b.length);
  const prev = new Array(b.length + 1);
  const cur = new Array(b.length + 1);
  for (let j = 0; j <= b.length; j++) prev[j] = j;
  for (let i = 1; i <= a.length; i++) {
    cur[0] = i;
    for (let j = 1; j <= b.length; j++) {
      cur[j] = Math.min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
    }
    for (let j = 0; j <= b.length; j++) prev[j] = cur[j];
  }
  return prev[b.length];
}

function pickBestIgdbMatch(candidate, games, rawName) {
  if (!Array.isArray(games)) return null;
  let best = null;
  let bestScore = 0;
  for (const game of games) {
    if (!game || typeof game.name !== "string") continue;
    const score = similarity(candidate, game.name);
    if (score >= 0.80 && score > bestScore) {
      bestScore = score;
      best = game;
    }
  }
  return best;
}

function mapIgdbGame(game, matchedName) {
  const backgrounds = [];
  for (const field of ["artworks", "screenshots"]) {
    const images = Array.isArray(game[field]) ? game[field] : [];
    for (const image of images.slice(0, 6)) {
      if (!image || typeof image.image_id !== "string" || !image.image_id) continue;
      backgrounds.push({
        url: `${IGDB_IMAGE}/t_1080p/${image.image_id}.jpg`,
        source: "IGDB " + field,
        width: 1920,
        height: 1080,
        panoramic: false,
      });
    }
  }

  let video = null;
  const videos = Array.isArray(game.videos) ? game.videos : [];
  const ids = videos
    .map((v) => (v && typeof v.video_id === "string" ? v.video_id : ""))
    .filter(Boolean)
    .slice(0, 3);
  if (ids.length) {
    video = { url: ids[0], type: "youtube", alternatives: ids.slice(1) };
  }

  const cover = game.cover && game.cover.image_id
    ? `${IGDB_IMAGE}/t_cover_big/${game.cover.image_id}.jpg` : "";

  return {
    found: true,
    title: game.name || matchedName,
    genre: Array.isArray(game.genres) ? game.genres.map((g) => g && g.name).filter(Boolean).join(" / ") : "Game",
    description: typeof game.summary === "string" ? game.summary : "",
    logoUrl: "",
    coverUrl: cover,
    posterUrl: backgrounds[0] ? backgrounds[0].url : cover,
    video,
    backgroundCandidates: backgrounds,
  };
}

// ---------------------------------------------------------------------------
// Providers
// ---------------------------------------------------------------------------
async function igdbSearch(env, token, name, ctx) {
  const escaped = name.replace(/"/g, '\\"');
  const body = `search "${escaped}";\n${IGDB_FIELDS}\nwhere version_parent = null;\nlimit 5;`;
  const response = await fetch("https://api.igdb.com/v4/games", {
    method: "POST",
    headers: {
      "Client-ID": env.IGDB_CLIENT_ID,
      "Authorization": "Bearer " + token,
      "Accept": "application/json",
    },
    body,
  });
  if (!response.ok) return null;
  return response.json();
}

async function getIgdbToken(env, ctx) {
  if (!env.IGDB_CLIENT_ID || !env.IGDB_CLIENT_SECRET) return null;
  const tokenUrl = "https://id.twitch.tv/oauth2/token";
  const tokenCacheKey = new Request(tokenUrl + "?client=" + env.IGDB_CLIENT_ID, { method: "GET" });
  const cache = caches.default;
  const cached = await cache.match(tokenCacheKey);
  if (cached) {
    const data = await cached.json();
    if (data && data.access_token) return data.access_token;
  }
  const form = new URLSearchParams({
    client_id: env.IGDB_CLIENT_ID,
    client_secret: env.IGDB_CLIENT_SECRET,
    grant_type: "client_credentials",
  });
  const response = await fetch(tokenUrl, {
    method: "POST",
    headers: { "Content-Type": "application/x-www-form-urlencoded" },
    body: form.toString(),
  });
  if (!response.ok) return null;
  const data = await response.json();
  if (!data || !data.access_token) return null;
  const ttl = Math.max(300, (data.expires_in || 3600) - 300);
  // BUG-133: OAuth bearer tokens must never sit in a public cache.
  const tokenResponse = new Response(JSON.stringify(data), {
    headers: { "Cache-Control": "private, no-store, max-age=" + ttl },
  });
  ctx.waitUntil(cache.put(tokenCacheKey, tokenResponse.clone()));
  return data.access_token;
}

async function sgdbSearch(apiKey, name) {
  const response = await fetch(
    "https://www.steamgriddb.com/api/v2/search/autocomplete/" + encodeURIComponent(name),
    { headers: { "Authorization": "Bearer " + apiKey, "Accept": "application/json" } });
  if (!response.ok) return null;
  const data = await response.json();
  if (!data || !data.success || !Array.isArray(data.data) || data.data.length === 0) return null;
  let best = null;
  let bestScore = 0;
  for (const game of data.data) {
    if (!game || typeof game.id !== "number") continue;
    const score = similarity(name, game.name || "");
    if (score >= 0.80 && score > bestScore) {
      bestScore = score;
      best = game;
    }
  }
  return best ? best.id : null;
}

async function mapSteamGridDb(apiKey, gameId, matchedName) {
  const [heroesRes, logosRes] = await Promise.all([
    fetch(`https://www.steamgriddb.com/api/v2/heroes/game/${gameId}`,
      { headers: { "Authorization": "Bearer " + apiKey, "Accept": "application/json" } }),
    fetch(`https://www.steamgriddb.com/api/v2/logos/game/${gameId}`,
      { headers: { "Authorization": "Bearer " + apiKey, "Accept": "application/json" } }),
  ]);

  const backgrounds = [];
  if (heroesRes.ok) {
    const heroes = (await heroesRes.json())?.data || [];
    const usable = heroes
      .filter((h) => h && h.url && !h.nsfw && !h.humor)
      .sort((a, b) => (b.score || 0) - (a.score || 0))
      .slice(0, 6);
    for (const hero of usable) {
      backgrounds.push({
        url: hero.url,
        source: "SteamGridDB hero",
        width: hero.width || 0,
        height: hero.height || 0,
        panoramic: false,
      });
    }
  }

  let logoUrl = "";
  if (logosRes.ok) {
    const logos = (await logosRes.json())?.data || [];
    const usable = logos.filter((l) => l && l.url && !l.nsfw && !l.humor);
    if (usable.length) {
      usable.sort((a, b) => (b.score || 0) - (a.score || 0));
      logoUrl = usable[0].url;
    }
  }

  if (!backgrounds.length && !logoUrl) return null;

  return {
    found: true,
    title: matchedName,
    genre: "Game",
    description: "",
    logoUrl,
    coverUrl: "",
    posterUrl: backgrounds[0] ? backgrounds[0].url : logoUrl,
    video: null,
    backgroundCandidates: backgrounds,
  };
}

// ---------------------------------------------------------------------------
// Rate limiting (fixed window in the Cache API; approximate but dependency-free)
// KNOWN LIMIT (BUG-132): Cache API counters are per-PoP and the
// read-modify-write is not atomic, so parallel requests can slip past
// and rotating edge locations resets the bucket. For strict limits
// bind KV with expiry or a Durable Object counter instead. The
// optional RADIAL_PROXY_TOKEN gate above is the primary abuse control.
// ---------------------------------------------------------------------------
async function rateLimited(ip, ctx) {
  const bucket = Math.floor(Date.now() / RATE_WINDOW_MS);
  const key = new Request("https://ratelimit.internal/" + ip + "/" + bucket, { method: "GET" });
  const cache = caches.default;
  const hit = await cache.match(key);
  let count = 0;
  if (hit) {
    count = parseInt(await hit.text(), 10) || 0;
  }
  count++;
  const response = new Response(String(count), {
    headers: { "Cache-Control": "max-age=" + Math.ceil(RATE_WINDOW_MS / 1000) },
  });
  ctx.waitUntil(cache.put(key, response.clone()));
  return count > RATE_LIMIT;
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
function parseCandidates(raw) {
  if (!raw) return [];
  try {
    const parsed = JSON.parse(raw);
    if (Array.isArray(parsed)) {
      return parsed.map((c) => (typeof c === "string" ? c.trim() : "")).filter(Boolean);
    }
  } catch { }
  return [];
}

function json(payload, status) {
  return new Response(JSON.stringify(payload), {
    status: status || 200,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      // BUG-131: no wildcard CORS — the launcher is a native HTTP
      // client and needs no cross-origin reads; browsers must not be
      // able to spend this deployment's API quota from any website.
      "X-Cache": "MISS",
    },
  });
}

function simpleHash(text) {
  let h = 5381;
  for (let i = 0; i < text.length; i++) {
    h = ((h << 5) + h + text.charCodeAt(i)) >>> 0;
  }
  return h.toString(36);
}

function tokenMatches(presented, expected) {
  const a = String(presented || "");
  const b = String(expected || "");
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}
