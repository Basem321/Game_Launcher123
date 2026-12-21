import { igdbPost, readKvJson, writeKvJson, UpstreamError } from "./upstream.js";
import { boundedText, normalizeIgdbGame, yearFromUnix } from "./normalize.js";
import { normalizeTitleKey, titleSimilarity } from "./validate.js";

const STEAM_SOURCE_KEY = "igdb_steam_source_v1";

async function steamSourceId(env, deps) {
  const cached = await readKvJson(env, STEAM_SOURCE_KEY);
  if (cached && cached.id) return String(cached.id);
  try {
    const rows = await igdbPost(env, "external_game_sources", "fields id,name; limit 50;", deps);
    const steam = rows.find((row) => normalizeTitleKey(row && row.name) === "steam");
    if (steam && Number.isSafeInteger(Number(steam.id)) && Number(steam.id) > 0) {
      const id = String(steam.id);
      await writeKvJson(env, STEAM_SOURCE_KEY, { id }, 30 * 24 * 3600);
      return id;
    }
  } catch (error) {
    if (error instanceof UpstreamError && error.reason === "igdb_unconfigured") throw error;
    // Fall back to the documented category = 1 filter below.
  }
  return null;
}

async function matchBySteam(env, steam, deps) {
  const sourceId = await steamSourceId(env, deps);
  const where = sourceId
    ? `where external_game_source = ${sourceId} & uid = "${steam}";`
    : `where category = 1 & uid = "${steam}";`;
  const rows = await igdbPost(
    env,
    "external_games",
    `fields game,name,uid; ${where} limit 5;`,
    deps,
  );
  const ids = [];
  for (const row of rows) {
    const gameId = Number(row && row.game);
    if (Number.isSafeInteger(gameId) && gameId > 0 && !ids.includes(gameId)) ids.push(gameId);
  }
  if (ids.length === 0) return [];
  const games = await igdbPost(
    env,
    "games",
    `fields name,first_release_date; where id = (${ids.join(",")}); limit 5;`,
    deps,
  );
  return games
    .map((game) => ({
      id: String(game.id),
      name: boundedText(game.name, 200),
      releaseYear: yearFromUnix(game.first_release_date),
      score: 1,
    }))
    .filter((item) => /^\d+$/.test(item.id) && item.name)
    .sort((a, b) => ids.indexOf(Number(a.id)) - ids.indexOf(Number(b.id)))
    .slice(0, 5);
}

export async function matchIgdb(env, input, deps) {
  if (input.steam) {
    const exact = await matchBySteam(env, input.steam, deps);
    if (exact.length > 0) return { schema: 1, candidates: exact };
  }
  const query =
    `search "${input.title}"; ` +
    "fields name,first_release_date,platforms.name; where version_parent = null; limit 10;";
  const rows = await igdbPost(env, "games", query, deps);
  const platformKey = normalizeTitleKey(input.platform || "");
  const scored = rows
    .map((row) => {
      const id = Number(row && row.id);
      const name = boundedText(row && row.name, 200);
      if (!Number.isSafeInteger(id) || id <= 0 || !name) return null;
      const releaseYear = yearFromUnix(row.first_release_date);
      let score = titleSimilarity(input.title, name);
      if (input.year && releaseYear && Math.abs(input.year - releaseYear) <= 1) score += 0.08;
      if (platformKey && Array.isArray(row.platforms)) {
        const matches = row.platforms.some((p) => normalizeTitleKey(p && p.name) === platformKey);
        if (matches) score += 0.04;
      }
      return { id: String(id), name, releaseYear, score: Math.round(Math.min(1, score) * 1000) / 1000 };
    })
    .filter(Boolean)
    .sort((a, b) => b.score - a.score)
    .slice(0, 5);
  return { schema: 1, candidates: scored };
}

export async function gameIgdb(env, id, deps) {
  const query =
    "fields name,summary,genres.name,first_release_date," +
    "involved_companies.developer,involved_companies.publisher,involved_companies.company.name," +
    "cover.image_id,artworks.image_id,artworks.width,artworks.height," +
    "screenshots.image_id,screenshots.width,screenshots.height,url; " +
    `where id = ${id}; limit 1;`;
  const rows = await igdbPost(env, "games", query, deps);
  if (!rows.length) return null;
  return normalizeIgdbGame(rows[0], id);
}
