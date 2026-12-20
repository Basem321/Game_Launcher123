import { currentPageGames, dom, invoke, sfx, state } from "./state.js";
import { applyWheelStyle, randomAccent } from "./theme.js";
import { mediaFor } from "./hero-media.js";
import { cancelSpinForContextChange, spinContextLocked } from "./spin-context.js";
import { syncPrimaryNav } from "./primary-navigation.js";

export function enterSyntheticWheel(name, items, style = {}, setPageFn) {
  if (spinContextLocked() || !items.length) return;
  state.wheelHistory.push({
    activeWheel: state.activeWheel, collectionBase: state.collectionBase, wheelItems: state.wheelItems,
    autoCollections: state.autoCollections, collectionCursor: state.collectionCursor, sortChronological: state.sortChronological,
  });
  state.sortChronological = false;
  state.activeWheel = { ...state.collectionBase, name, center: "back", items, ...style, synthetic: true };
  state.autoCollections = [];
  state.collectionCursor = 0;
  state.wheelItems = items;
  applyWheelStyle(state.activeWheel);
  state.visibleGames = [...items];
  setPageFn(0);
  dom.titleEl().textContent = name;
  sfx("navigation_open");
  syncPrimaryNav();
}

export function openGamble(setPageFn) {
  if (spinContextLocked()) return;
  const pool = [...state.games, ...(state.collectionBase.items || []), ...state.wheelItems]
    .filter((game) => game && !game.Wheel && (game.LaunchTarget || game.ExePath))
    .filter((game, index, all) => all.findIndex((item) =>
      String(item.UniqueId || item.Name).toLowerCase() === String(game.UniqueId || game.Name).toLowerCase()) === index);
  if (!pool.length) {
    dom.descEl().textContent = "No launchable games are available for a random wheel.";
    return;
  }
  const bag = [...pool];
  const picks = [];
  while (picks.length < 6 && bag.length) picks.push(bag.splice(Math.floor(Math.random() * bag.length), 1)[0]);
  enterSyntheticWheel("Random", picks, { theme: state.activeWheel.theme || "glass", accent: randomAccent() }, setPageFn);
}

export function openTimeline(setPageFn) {
  if (spinContextLocked()) return;
  const game = currentPageGames()[state.selected];
  if (!game) return;
  const media = mediaFor(game);
  const children = Array.isArray(game.Franchise || media.Franchise) ? (game.Franchise || media.Franchise) : [];
  const entries = [game, ...children].map((entry, index) => {
    const date = entry.Date || entry.ReleaseDate || "";
    const rawName = entry.Name || entry.Label || "Game";
    const parsed = Date.parse(date);
    const prefix = date && Number.isFinite(parsed) ? `${new Date(parsed).getFullYear()} · ` : "";
    const target = entry.LaunchTarget || entry.Path || entry.ExePath || "";
    return {
      ...entry, Name: `${prefix}${rawName}`, RawName: entry.RawName || rawName,
      UniqueId: entry.UniqueId || `${game.UniqueId || rawName}:timeline:${index}`,
      Source: entry.Source || game.Source || "Manual",
      LaunchTarget: target, LaunchArgs: entry.LaunchArgs || entry.Args || "",
      ExePath: entry.ExePath || target, InstallDir: entry.InstallDir || entry.WorkingDir || "",
      SteamAppId: entry.SteamAppId || "", _sortDate: Number.isFinite(parsed) ? parsed : Number.POSITIVE_INFINITY,
    };
  }).sort((a, b) => a._sortDate - b._sortDate);
  if (entries.length === 1 && !Number.isFinite(entries[0]._sortDate)) {
    dom.descEl().textContent = "This title has no franchise or release-date metadata yet.";
    return;
  }
  enterSyntheticWheel(`Timeline · ${game.Name}`, entries, {}, setPageFn);
}

export async function openWrapped(setPageFn, options = {}) {
  if (spinContextLocked()) return;
  const [history, playtime] = await Promise.all([
    invoke("get_play_history", {}),
    invoke("get_imported_playtime", {}),
  ]);
  // A stale request (user returned to Library or started a newer request)
  // must never cancel a current spin or replace the active wheel.
  if (options.isCurrent && !options.isCurrent()) return;
  cancelSpinForContextChange("wrapped");
  state.playHistory = history || {};
  state.importedPlaytime = playtime || state.importedPlaytime;
  const allGames = [...state.games, ...(state.collectionBase.items || []), ...state.wheelItems]
    .filter((game, index, all) => all.findIndex((item) =>
      String(item.UniqueId || item.Name).toLowerCase() === String(game.UniqueId || game.Name).toLowerCase()) === index);
  const normalize = (value) => String(value || "").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  const byName = new Map(allGames.map((game) => [normalize(game.RawName || game.Name), game]));
  const steamRows = Object.entries(state.importedPlaytime)
    .map(([name, minutes]) => {
      const key = normalize(name);
      const game = byName.get(key) || allGames.find((item) => {
        const candidate = normalize(item.RawName || item.Name);
        return candidate && (candidate.includes(key) || key.includes(candidate));
      });
      return { name, minutes: Number(minutes) || 0, game };
    })
    .filter((entry) => entry.minutes > 0 && entry.game)
    .sort((a, b) => b.minutes - a.minutes).slice(0, 12);
  const launchRows = Object.entries(state.playHistory)
    .map(([id, entry]) => {
      const game = allGames.find((item) => item.UniqueId?.toLowerCase() === id.toLowerCase());
      return { game, name: game?.Name || entry.uniqueId || id, count: Number(entry.launchCount) || 0 };
    })
    .filter((entry) => entry.count > 0 && entry.game)
    .sort((a, b) => b.count - a.count).slice(0, 12);
  const entries = steamRows.length
    ? steamRows.map((entry) => ({
      ...entry.game,
      Name: `${(entry.minutes / 60).toFixed(entry.minutes >= 600 ? 0 : 1)} h · ${entry.game.Name}`,
      WrappedMinutes: entry.minutes,
    }))
    : launchRows.map((entry) => ({ ...entry.game, Name: `${entry.count} launches · ${entry.game.Name}` }));
  if (!entries.length) {
    dom.descEl().textContent = "No playtime recorded yet. Playtime comes from Game Groups/_playtime.json; launches from this Rust app are shown when available.";
    return;
  }
  enterSyntheticWheel("Gaming Wrapped", entries, {}, setPageFn);
}
