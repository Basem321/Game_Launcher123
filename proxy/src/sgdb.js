import { sgdbGet } from "./upstream.js";
import {
  normalizeSgdbItems,
  sgdbAutocompleteMatch,
  sgdbGameFromPayload,
} from "./normalize.js";

export async function matchSgdb(env, input, deps) {
  if (input.steam) {
    const bySteam = await sgdbGet(env, `/games/steam/${input.steam}`, deps);
    const game = sgdbGameFromPayload(bySteam);
    if (game) return { schema: 1, ...game };
  }
  const payload = await sgdbGet(env, `/search/autocomplete/${encodeURIComponent(input.title)}`, deps);
  const found = sgdbAutocompleteMatch(payload, input.title);
  return found ? { schema: 1, ...found } : null;
}

export async function artSgdb(env, gameId, deps) {
  const query = "nsfw=false&humor=false&epilepsy=false&one_type=false";
  const [heroes, grids, logos] = await Promise.all([
    sgdbGet(env, `/heroes/game/${gameId}?${query}`, deps),
    sgdbGet(env, `/grids/game/${gameId}?${query}`, deps),
    sgdbGet(env, `/logos/game/${gameId}?${query}`, deps),
  ]);
  const body = {
    schema: 1,
    gameId: String(gameId),
    heroes: normalizeSgdbItems(heroes, "heroes"),
    grids: normalizeSgdbItems(grids, "grids"),
    logos: normalizeSgdbItems(logos, "logos"),
  };
  if (body.heroes.length === 0 && body.grids.length === 0 && body.logos.length === 0) return null;
  return body;
}
