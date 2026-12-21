#!/usr/bin/env node
// Live smoke test for the deployed Radial media Worker.
// Usage: node proxy/smoke.mjs <worker-url> [--out smoke.json] [--only title-substring]
// Calls only the public Worker (no keys). Prints one JSON document to stdout.
import { writeFileSync } from "node:fs";

// Neutral, well-known titles and public Steam AppIDs.
const GAMES = [
  { title: "Portal 2", year: 2011, platform: "PC", steam: "620" },
  { title: "Half-Life 2", year: 2004, platform: "PC", steam: "220" },
  { title: "Stardew Valley", year: 2016, platform: "PC", steam: "413150" },
  { title: "Hollow Knight", year: 2017, platform: "PC", steam: "367520" },
  { title: "Celeste", year: 2018, platform: "PC", steam: "504230" },
  { title: "Hades", year: 2020, platform: "PC", steam: "1145360" },
  { title: "Terraria", year: 2011, platform: "PC", steam: "105600" },
  { title: "Undertale", year: 2015, platform: "PC", steam: "391540" },
  { title: "Factorio", year: 2020, platform: "PC", steam: "427520" },
  { title: "Cuphead", year: 2017, platform: "PC", steam: "268910" },
  { title: "DOOM Eternal", year: 2020, platform: "PC", steam: "782330" },
  { title: "The Witcher 3: Wild Hunt", year: 2015, platform: "PC", steam: "292030" },
  { title: "Cyberpunk 2077", year: 2020, platform: "PC", steam: "1091500" },
  { title: "Elden Ring", year: 2022, platform: "PC", steam: "1245620" },
  { title: "Baldur's Gate 3", year: 2023, platform: "PC", steam: "1086940" },
  { title: "Red Dead Redemption 2", year: 2018, platform: "PC", steam: "1174180" },
  { title: "Grand Theft Auto V", year: 2013, platform: "PC", steam: "271590" },
  { title: "The Sims 4", year: 2014, platform: "PC", steam: "1222670" },
  { title: "Among Us", year: 2018, platform: "PC", steam: "945360" },
  { title: "Rocket League", year: 2015, platform: "PC", steam: "252950" },
  { title: "Valheim", year: 2021, platform: "PC", steam: "892970" },
  { title: "RimWorld", year: 2018, platform: "PC", steam: "294100" },
  { title: "Slay the Spire", year: 2019, platform: "PC", steam: "646570" },
  { title: "Dead Cells", year: 2018, platform: "PC", steam: "588650" },
  { title: "Ori and the Blind Forest", year: 2015, platform: "PC", steam: "387290" },
  { title: "Dishonored", year: 2012, platform: "PC", steam: "205100" },
  { title: "BioShock Infinite", year: 2013, platform: "PC", steam: "8870" },
  { title: "Portal", year: 2007, platform: "PC", steam: "400" },
  { title: "Left 4 Dead 2", year: 2009, platform: "PC", steam: "550" },
  { title: "Team Fortress 2", year: 2007, platform: "PC", steam: "440" },
  { title: "Apex Legends", year: 2019, platform: "PC", steam: "1172470" },
  { title: "Counter-Strike 2", year: 2023, platform: "PC", steam: "730" },
  { title: "Warframe", year: 2013, platform: "PC", steam: "230410" },
  { title: "Path of Exile", year: 2013, platform: "PC", steam: "238960" },
  { title: "Monster Hunter: World", year: 2018, platform: "PC", steam: "582010" },
  { title: "Dark Souls III", year: 2016, platform: "PC", steam: "374320" },
  { title: "Sekiro: Shadows Die Twice", year: 2019, platform: "PC", steam: "814380" },
  { title: "Resident Evil 4", year: 2023, platform: "PC", steam: "2050650" },
  { title: "God of War", year: 2018, platform: "PC", steam: "1593500" },
  { title: "Marvel's Spider-Man Remastered", year: 2022, platform: "PC", steam: "1817070" },
  { title: "Horizon Zero Dawn", year: 2017, platform: "PC", steam: "1151640" },
  { title: "Death Stranding", year: 2019, platform: "PC", steam: "1190460" },
  { title: "Control", year: 2019, platform: "PC", steam: "870780" },
  { title: "Disco Elysium", year: 2019, platform: "PC", steam: "632470" },
  { title: "Outer Wilds", year: 2019, platform: "PC", steam: "753640" },
  { title: "Subnautica", year: 2018, platform: "PC", steam: "264710" },
  { title: "No Man's Sky", year: 2016, platform: "PC", steam: "275850" },
  { title: "Cities: Skylines", year: 2015, platform: "PC", steam: "255710" },
  { title: "Sid Meier's Civilization VI", year: 2016, platform: "PC", steam: "289070" },
  { title: "XCOM 2", year: 2016, platform: "PC", steam: "268500" },
  { title: "Darkest Dungeon", year: 2016, platform: "PC", steam: "262060" },
  { title: "Enter the Gungeon", year: 2016, platform: "PC", steam: "311690" },
  { title: "Katana ZERO", year: 2019, platform: "PC", steam: "460950" },
  { title: "Hotline Miami", year: 2012, platform: "PC", steam: "219150" },
  { title: "Super Meat Boy", year: 2010, platform: "PC", steam: "40800" },
  { title: "Limbo", year: 2010, platform: "PC", steam: "48000" },
  { title: "Inside", year: 2016, platform: "PC", steam: "304430" },
  { title: "Journey", year: 2012, platform: "PC", steam: "638230" },
  { title: "GRIS", year: 2018, platform: "PC", steam: "683320" },
  { title: "Untitled Goose Game", year: 2019, platform: "PC", steam: "837470" },
  { title: "A Short Hike", year: 2019, platform: "PC", steam: "1055540" },
  { title: "Vampire Survivors", year: 2022, platform: "PC", steam: "1794680" },
  { title: "Balatro", year: 2024, platform: "PC", steam: "2379780" },
];

function parseArgs(argv) {
  const out = { url: "", outFile: "", only: "" };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--out") out.outFile = argv[++i] || "";
    else if (arg === "--only") out.only = (argv[++i] || "").toLowerCase();
    else if (!arg.startsWith("--") && !out.url) out.url = arg;
  }
  if (!out.url) out.url = process.env.RADIAL_MEDIA_PROXY_URL || "";
  out.url = out.url.replace(/\/+$/, "");
  return out;
}

async function call(base, path, installId, timeoutMs = 12000) {
  const started = Date.now();
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const response = await fetch(base + path, {
      method: "GET",
      headers: { Accept: "application/json", "X-Radial-Install-Id": installId },
      signal: controller.signal,
    });
    const text = await response.text();
    let body = null;
    try {
      body = JSON.parse(text);
    } catch {
      body = null;
    }
    return {
      status: response.status,
      ms: Date.now() - started,
      cache: response.headers.get("X-Cache") || "NONE",
      retryAfter: response.headers.get("Retry-After") || null,
      body,
    };
  } catch (error) {
    return {
      status: 0,
      ms: Date.now() - started,
      cache: "NONE",
      retryAfter: null,
      body: null,
      error: error && error.name === "AbortError" ? "timeout" : "network",
    };
  } finally {
    clearTimeout(timer);
  }
}

function query(params) {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== null && value !== "") search.set(key, String(value));
  }
  return search.toString();
}

function hasWideIgdb(game) {
  if (!game) return false;
  const lists = [game.artworks, game.screenshots];
  return lists.some((list) =>
    (Array.isArray(list) ? list : []).some((img) => Number(img.width) >= 1280 && Number(img.width) > Number(img.height)),
  );
}

async function smokeGame(base, game, installId) {
  const requests = [];
  const match = await call(base, `/v1/match?${query(game)}`, installId);
  requests.push(match);
  const candidates = match.body && Array.isArray(match.body.candidates) ? match.body.candidates : [];
  const picked = game.steam
    ? candidates.find((c) => c.score === 1) || candidates[0]
    : candidates[0];

  let gameBody = null;
  let gameResult = null;
  if (picked && picked.id) {
    gameResult = await call(base, `/v1/game/${encodeURIComponent(picked.id)}`, installId);
    requests.push(gameResult);
    if (gameResult.status === 200) gameBody = gameResult.body;
  }

  let sgdbGameId = null;
  const sgdbMatch = await call(base, `/v1/sgdb/match?${query({ title: game.title, steam: game.steam })}`, installId);
  requests.push(sgdbMatch);
  if (sgdbMatch.status === 200 && sgdbMatch.body && sgdbMatch.body.gameId) sgdbGameId = sgdbMatch.body.gameId;
  let sgdbArt = null;
  if (sgdbGameId) {
    const artResult = await call(base, `/v1/sgdb/art/${encodeURIComponent(sgdbGameId)}`, installId);
    requests.push(artResult);
    if (artResult.status === 200) sgdbArt = artResult.body;
  }

  const hasMetadata = Boolean(gameBody && gameBody.name);
  const hasCover = Boolean(gameBody && gameBody.cover && gameBody.cover.imageId);
  const hasWide = hasWideIgdb(gameBody);
  const sgdbHeroes = sgdbArt && Array.isArray(sgdbArt.heroes) ? sgdbArt.heroes.length : 0;
  const sgdbGrids = sgdbArt && Array.isArray(sgdbArt.grids) ? sgdbArt.grids.length : 0;
  return {
    title: game.title,
    steam: game.steam || null,
    igdbId: picked ? picked.id : null,
    matchedName: picked ? picked.name : null,
    score: picked ? picked.score : null,
    metadata: hasMetadata,
    portrait: hasCover || sgdbGrids > 0,
    wide: hasWide || sgdbHeroes > 0,
    portraitSource: hasCover ? "igdb" : sgdbGrids > 0 ? "steamgriddb" : "none",
    wideSource: hasWide ? "igdb" : sgdbHeroes > 0 ? "steamgriddb" : "none",
    sgdbGameId,
    statuses: requests.map((r) => r.status),
    requests,
  };
}

function percentile(values, p) {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const index = Math.min(sorted.length - 1, Math.ceil((p / 100) * sorted.length) - 1);
  return sorted[Math.max(0, index)];
}

function summarize(entries) {
  const requests = entries.flatMap((entry) => entry.requests);
  const latencies = requests.map((r) => r.ms);
  const cache = { HIT: 0, MISS: 0, STALE: 0, NONE: 0 };
  const statuses = {};
  for (const r of requests) {
    cache[r.cache] = (cache[r.cache] || 0) + 1;
    statuses[r.status] = (statuses[r.status] || 0) + 1;
  }
  const count = (key) => entries.filter((e) => e[key]).length;
  return {
    games: entries.length,
    metadata: count("metadata"),
    portrait: count("portrait"),
    wide: count("wide"),
    portraitFromIgdb: entries.filter((e) => e.portraitSource === "igdb").length,
    wideFromIgdb: entries.filter((e) => e.wideSource === "igdb").length,
    requests: {
      total: requests.length,
      statuses,
      cache,
      avgMs: latencies.length ? Math.round(latencies.reduce((a, b) => a + b, 0) / latencies.length) : 0,
      p95Ms: percentile(latencies, 95),
      maxMs: latencies.length ? Math.max(...latencies) : 0,
    },
  };
}

async function runPass(base, games, installId, concurrency = 3) {
  const results = new Array(games.length);
  let next = 0;
  const worker = async () => {
    for (;;) {
      const index = next;
      next += 1;
      if (index >= games.length) return;
      results[index] = await smokeGame(base, games[index], installId);
    }
  };
  await Promise.all(Array.from({ length: Math.min(concurrency, games.length) }, worker));
  return results;
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  if (!args.url) {
    console.error("Usage: node proxy/smoke.mjs <worker-url> [--out file.json] [--only text]");
    process.exit(2);
  }
  const games = args.only ? GAMES.filter((g) => g.title.toLowerCase().includes(args.only)) : GAMES;
  const installId = `smoke-${Math.random().toString(36).slice(2, 12)}`;
  const startedAt = new Date().toISOString();
  const health = await call(args.url, "/v1/health", installId);

  const coldEntries = await runPass(args.url, games, installId);
  const warmEntries = await runPass(args.url, games, installId, 4);

  const report = {
    url: args.url,
    startedAt,
    health: { status: health.status, body: health.body },
    cold: summarize(coldEntries),
    warm: summarize(warmEntries),
    perGame: coldEntries.map((entry) => ({
      title: entry.title,
      steam: entry.steam,
      igdbId: entry.igdbId,
      metadata: entry.metadata,
      portrait: entry.portrait,
      wide: entry.wide,
      portraitSource: entry.portraitSource,
      wideSource: entry.wideSource,
      statuses: entry.statuses,
    })),
  };
  const text = JSON.stringify(report, null, 2);
  if (args.outFile) writeFileSync(args.outFile, text, "utf8");
  process.stdout.write(`${text}\n`);
}

main().catch((error) => {
  console.error("smoke failed:", error && error.message ? error.message : String(error));
  process.exit(1);
});
