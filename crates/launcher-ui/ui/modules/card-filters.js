// Pure date/filter helpers for Cards View (no DOM, no app state) so
// the calendar semantics can be unit-tested deterministically with
// Node. Semantics are deliberately honest about the data model:
// the time filter matches on the game's LAST PLAYED timestamp.
// It never represents playtime accumulated inside the window —
// lifetime playtime is tracked separately and shown as-is.

export const DAY_MS = 86400e3;

/**
 * Normalize a stored timestamp to epoch milliseconds, or 0 when the
 * value is missing/malformed. Accepts: epoch ms (>1e11), epoch
 * seconds (<=1e11, e.g. legacy stores), numeric strings, and ISO
 * strings (Date.parse handles offsets/Z).
 */
export function normalizeTimestampMs(value) {
  if (value == null || value === "") return 0;
  let ms;
  if (typeof value === "number") {
    ms = value;
  } else if (typeof value === "string") {
    const trimmed = value.trim();
    if (!trimmed) return 0;
    ms = /^\d+(\.\d+)?$/.test(trimmed) ? Number(trimmed) : Date.parse(trimmed);
  } else {
    return 0;
  }
  if (!Number.isFinite(ms) || ms <= 0) return 0;
  // Heuristic split: epoch seconds for current dates are ~1e9,
  // epoch ms are ~1e12; 1e11 sits safely between the two eras.
  return ms < 1e11 ? Math.round(ms * 1000) : ms;
}

/** Start (local midnight, system timezone) of the day containing `nowMs`. */
export function startOfLocalDayMs(nowMs) {
  const d = new Date(nowMs);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/**
 * Whether a game last played at `lastMs` matches a time filter,
 * evaluated as of `nowMs`:
 * - "all": always true (no filtering, missing values included).
 * - "today": the same local calendar day as `nowMs`
 *   ([local midnight, now]) — NOT a rolling 24h window, so a game
 *   played yesterday at 23:55 does not match today at 08:30.
 * - "7d"/"30d": rolling windows of exactly 7/30 × 24h ending now.
 * Windowed filters never match missing/malformed timestamps, and
 * future timestamps (clock skew / bad data) never match a window.
 */
export function inTimeWindow(lastMs, window, nowMs = Date.now()) {
  if (window === "all") return true;
  if (!Number.isFinite(lastMs) || lastMs <= 0 || lastMs > nowMs) return false;
  if (window === "today") return lastMs >= startOfLocalDayMs(nowMs);
  const days = window === "7d" ? 7 : window === "30d" ? 30 : null;
  if (days == null) return true;
  return nowMs - lastMs <= days * DAY_MS;
}

/** True when search, sort, or time differs from the default Cards View. */
export function isCardFilterActive(filters = {}) {
  return Boolean(String(filters.query || "").trim()) || (filters.sort || "recent") !== "recent" || (filters.time || "all") !== "all";
}

/** Short count copy: "10 games" when unfiltered, "3 of 10" while filtered. */
export function formatCardsCount(shown, total) {
  const n = Math.max(0, Number(shown) || 0), all = Math.max(0, Number(total) || 0);
  if (all === 0) return "0 games";
  if (n === all) return `${all} ${all === 1 ? "game" : "games"}`;
  return `${n} of ${all}`;
}
