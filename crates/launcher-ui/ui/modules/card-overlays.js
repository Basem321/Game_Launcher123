// Card tile overlays and deterministic fallback helpers:
// - companion "Launcher" badge (top-left, mirrors the pinned pill)
// - HTML/CSS poster title used by poster tiers 5 and 6
// - deterministic bundled-fallback hue/initials for offline placeholders
import { createIcon } from "./icons.js";

export const initials = (name) =>
  String(name || "?").trim().split(/\s+/).slice(0, 2).map((w) => w[0]?.toUpperCase() || "").join("") || "?";

/// Deterministic bundled-fallback hue (0-359) for a game identity,
/// so every game gets a distinguishable offline placeholder —
/// same game, same colors, every launch; no network involved.
export function fallbackHueFor(key) {
  let hash = 0;
  for (const ch of String(key || "")) hash = ((hash * 31) + ch.codePointAt(0)) >>> 0;
  return hash % 360;
}

/// Tiers 5/6 draw the title with HTML/CSS inside the poster's clean lower
/// zone; shown only when the backend reports `showTitle` (max 3 lines via CSS).
export function buildPosterTitle() {
  const el = document.createElement("div");
  el.className = "tile-poster-title";
  el.hidden = true;
  el.dir = "auto";
  el.setAttribute("aria-hidden", "true");
  return el;
}

export function buildLauncherBadge(companion) {
  const badge = document.createElement("span");
  badge.className = "tile-launcher";
  badge.textContent = companion.label || "Launcher";
  const hint = companion.baseName ? `Launcher for ${companion.baseName}` : "Launcher";
  badge.title = hint;
  badge.setAttribute("aria-label", hint);
  return badge;
}

export function buildPinnedBadge() {
  const pin = document.createElement("span");
  pin.className = "tile-pin";
  pin.append(createIcon("pin"), document.createTextNode("Pinned"));
  return pin;
}

/// Stable signature of the companion map so Cards View re-renders on change.
export function companionSignature(companions) {
  return Object.keys(companions || {}).sort()
    .map((k) => `${k}:${companions[k]?.baseUniqueId || ""}`).join(",");
}
