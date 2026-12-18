import { state } from "./state.js";
import { applyWheelStyle } from "./theme.js";
import { normalizeTimestampMs } from "./card-filters.js";
import { spinContextLocked } from "./spin-context.js";

export function isPinned(game) {
  return !!game?.UniqueId && state.pinnedIds.some((id) => id.toLowerCase() === game.UniqueId.toLowerCase());
}

export function lastPlayedTime(game) {
  const id = String(game?.UniqueId || game?.Name || "");
  const entry = Object.entries(state.playHistory).find(([key]) => key.toLowerCase() === id.toLowerCase())?.[1];
  // launch_history.json (written by record_launch_history) stores
  // `lastLaunchedUtc` as an ISO-8601 UTC string; legacy/imported
  // shapes use lastPlayed/timestamp or a bare number/string. Older
  // builds missed `lastLaunchedUtc` and reported 0 (never played).
  const raw = entry?.lastPlayed || entry?.LastPlayed || entry?.lastLaunchedUtc
    || entry?.LastLaunchedUtc || entry?.timestamp || entry;
  return normalizeTimestampMs(raw);
}

export function playtimeMinutes(game) {
  const id = String(game?.UniqueId || game?.Name || "");
  const entry = Object.entries(state.playHistory).find(([key]) => key.toLowerCase() === id.toLowerCase())?.[1];
  const direct = Number(entry?.minutes || entry?.Minutes || entry?.playtimeMinutes || 0);
  if (direct > 0) return direct;
  const normalize = (value) => String(value || "").toLowerCase().replace(/[^a-z0-9]/g, "");
  const name = normalize(game?.Name);
  const match = Object.entries(state.importedPlaytime).find(([key]) => {
    const candidate = normalize(key);
    return candidate && name && (candidate === name || candidate.includes(name) || name.includes(candidate));
  });
  return match ? Number(match[1]) : 0;
}

export function formatPlaytime(game) {
  const minutes = playtimeMinutes(game);
  if (minutes <= 0) return "";
  const hours = minutes / 60;
  return hours >= 1 ? `${hours.toFixed(1)}h played` : `${Math.round(minutes)}m played`;
}

/// Compact wheel-slice label (`12.5h` / `45m`): drops the ` played`
/// suffix only. Cards keep the full `formatPlaytime` wording.
export function formatPlaytimeCompact(game) {
  const text = formatPlaytime(game);
  return text ? text.replace(/ played$/, "") : "";
}

export function sortGameList(items, chronological = state.sortChronological) {
  return [...items].sort((a, b) => {
    const pinDiff = Number(isPinned(b)) - Number(isPinned(a));
    if (pinDiff !== 0) return pinDiff;
    if (chronological) {
      const yearA = Number((state.mediaCache[a.UniqueId] || state.mediaCache[a.Name] || {}).ReleaseYear || a.ReleaseYear || 9999);
      const yearB = Number((state.mediaCache[b.UniqueId] || state.mediaCache[b.Name] || {}).ReleaseYear || b.ReleaseYear || 9999);
      if (yearA !== yearB) return yearA - yearB;
    }
    return String(a.Name || "").localeCompare(String(b.Name || ""), undefined, { sensitivity: "base" });
  });
}

export function sortedGames() {
  return sortGameList(state.wheelItems);
}

export function buildAutoCollections(items) {
  if (!items?.length) return [];
  const collections = [{ name: "All Games", items }];
  if (state.features.pin_collections && state.pinnedIds.length) {
    const pinned = items.filter(isPinned);
    if (pinned.length) collections.push({ name: "Pinned", items: pinned });
  }
  if (state.features.playtime_lastplayed) {
    const recent = [...items]
      .filter((game) => lastPlayedTime(game) > 0)
      .sort((a, b) => lastPlayedTime(b) - lastPlayedTime(a))
      .slice(0, 12);
    if (recent.length) collections.push({ name: "Recently Played", items: recent });
  }
  const byGenre = new Map();
  for (const game of items) {
    const rawGenre = (state.mediaCache[game.UniqueId] || state.mediaCache[game.Name] || {}).Genre || game.Genre || "";
    const seenForGame = new Set();
    for (const part of String(rawGenre).split(/[,/]/)) {
      let label = part.trim();
      const lower = label.toLowerCase();
      if (!label || lower === "game") continue;
      if (lower === "role-playing (rpg)") label = "RPG";
      const key = label.toLowerCase();
      if (seenForGame.has(key)) continue;
      seenForGame.add(key);
      if (!byGenre.has(key)) byGenre.set(key, { name: label, items: [] });
      byGenre.get(key).items.push(game);
    }
  }
  for (const entry of [...byGenre.values()].sort((a, b) => (b.items.length - a.items.length) || a.name.localeCompare(b.name))) {
    collections.push({ name: entry.name, items: entry.items });
  }
  return collections;
}

export function applyAutoCollection(index, setPage) {
  if (spinContextLocked() || !state.autoCollections.length) return;
  state.collectionCursor = (index + state.autoCollections.length) % state.autoCollections.length;
  const collection = state.autoCollections[state.collectionCursor];
  state.activeWheel = { ...state.collectionBase, name: collection.name, items: collection.items };
  state.wheelItems = collection.items;
  state.visibleGames = sortGameList(collection.items);
  applyWheelStyle(state.activeWheel);
  setPage(0);
}

export function refreshAutoCollections(preserveName, setPage) {
  if (spinContextLocked()) return false;
  const name = preserveName ? state.autoCollections[state.collectionCursor]?.name : "All Games";
  state.autoCollections = buildAutoCollections(state.collectionBase.items || []);
  const nextIndex = Math.max(0, state.autoCollections.findIndex((collection) => collection.name === name));
  if (state.autoCollections.length) {
    const next = state.autoCollections[nextIndex];
    const nextGames = sortGameList(next.items);
    // Background metadata refreshes (for example a media genre arriving from
    // the resolver, or the Local fallback's ignored "Game" label) must not
    // yank the wheel back to page 1 / selection 0 when the active collection
    // is unchanged. Returns false so callers can re-render in place.
    const unchanged = state.collectionCursor === nextIndex
      && state.visibleGames.length === nextGames.length
      && state.visibleGames.every((game, index) => game === nextGames[index]);
    if (unchanged) return false;
    applyAutoCollection(nextIndex, setPage);
    return true;
  }
  state.activeWheel = state.collectionBase;
  state.wheelItems = state.activeWheel.items || state.games;
  state.visibleGames = sortGameList(state.wheelItems);
  applyWheelStyle(state.activeWheel);
  setPage(0);
  return true;
}
