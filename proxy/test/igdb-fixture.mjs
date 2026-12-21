import { fakeFetch } from "./helpers.mjs";

export function igdbHandler(options = {}) {
  let tokenCalls = 0;
  let gamesCalls = 0;
  let authFailuresLeft = options.authFailures ?? 0;
  const fetch = fakeFetch(async (entry) => {
    if (entry.url.startsWith("https://id.twitch.tv/oauth2/token")) {
      tokenCalls += 1;
      return { body: { access_token: "tok-secret-123", expires_in: 3600 } };
    }
    if (entry.url.endsWith("/v4/external_game_sources")) {
      return { body: [{ id: 1, name: "Steam" }] };
    }
    if (entry.url.endsWith("/v4/external_games")) {
      if (entry.body.includes('uid = "12345"')) return { body: [{ game: 42, name: "Mock Game" }] };
      return { body: [] };
    }
    if (entry.url.endsWith("/v4/games")) {
      gamesCalls += 1;
      if (authFailuresLeft > 0) {
        authFailuresLeft -= 1;
        return { status: 401, body: { message: "expired" } };
      }
      if (options.gamesError) return { status: options.gamesError, body: { message: "secret upstream body" } };
      if (entry.body.includes("where id = (42)")) {
        return { body: [{ id: 42, name: "Mock Game", first_release_date: 1609459200 }] };
      }
      if (entry.body.includes("where id = 42")) {
        return {
          body: [
            {
              id: 42,
              name: "Mock Game",
              summary: "A summary",
              genres: [{ name: "Action" }, { name: "RPG" }],
              first_release_date: 1609459200,
              involved_companies: [
                { developer: true, publisher: false, company: { name: "Dev One" } },
                { developer: false, publisher: true, company: { name: "Pub One" } },
              ],
              cover: { image_id: "cover_1" },
              artworks: [{ image_id: "art_1", width: 1920, height: 1080 }, { image_id: "../bad" }],
              screenshots: [{ image_id: "shot_1", width: 1920, height: 1080 }],
              url: "https://www.igdb.com/games/mock-game",
            },
          ],
        };
      }
      if (entry.body.includes("where id = 999")) return { body: [] };
      if (entry.body.includes("where id = 77")) {
        return { body: [{ id: 77, name: "Fresh Game", summary: "fresh", url: "https://www.igdb.com/games/77" }] };
      }
      if (options.delayMs) await new Promise((r) => setTimeout(r, options.delayMs));
      return {
        body: [
          { id: 5, name: "Mock Quest", first_release_date: 1609459200, platforms: [{ name: "PC" }] },
          { id: 6, name: "Other Game", first_release_date: 1500000000 },
        ],
      };
    }
    throw new Error(`unexpected fetch ${entry.url}`);
  });
  return { ...fetch, counts: () => ({ tokenCalls, gamesCalls }) };
}
