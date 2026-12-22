// Cards-view artwork loading + bounded recovery.
//
// The backend `get_card_artwork` command is the ONLY source of tile
// images: it resolves the match, validates/regenerates the 440×550
// derivative, and returns an absolute path. If an `<img>` fails to
// load (corrupt/truncated derivative, deleted file, asset-scope
// miss), we re-query the backend exactly ONCE so it can validate and
// regenerate; after that we fall back to the game icon. No broken
// image icon is left visible and there is no unbounded retry loop.
import { invoke } from "./state.js";
import { toMediaUrl } from "./theme.js";
import { itemIcon, mediaFor, requestGameIcon, requestMedia } from "./hero-media.js";

export const MAX_ARTWORK_RETRIES = 1;
const artCache = new Map();
const artPending = new Set();
const artFailed = new Set();
const artRetries = new Map();
const gameKey = (game) => String(game?.UniqueId || game?.Name || "");

/// Bounded-retry decision: one regeneration attempt per game while
/// the tile is still connected, never more.
export function shouldRetryArtwork(attempts, connected) {
  return Boolean(connected) && Number(attempts) < MAX_ARTWORK_RETRIES;
}

/// Recovery decision for a failed tile image. `fallbackFailed`
/// means the icon fallback itself failed to load: the only safe
/// action left is the initials placeholder. This terminates the
/// error -> set src -> error loop deterministically.
export function recoveryAction(attempts, connected, fallbackFailed) {
  if (fallbackFailed) return "placeholder";
  if (shouldRetryArtwork(attempts, connected)) return "retry";
  return "icon";
}

function applyArtUrl(img, tile, url) {
  if (!url || !img.isConnected) return;
  delete img.dataset.fallback;
  img.dataset.artSrc = url;
  img.src = url;
  img.hidden = false;
  const placeholder = tile.querySelector(".tile-placeholder");
  if (placeholder) placeholder.hidden = true;
}

function showIconFallback(game, img, tile) {
  const show = (url) => {
    applyArtUrl(img, tile, url);
    // Mark AFTER applying so a later real artwork apply can clear
    // it; an error from this URL must not trigger another retry.
    if (url) img.dataset.fallback = "1";
  };
  const icon = itemIcon(game);
  if (icon) return show(toMediaUrl(icon));
  requestGameIcon(game, () => {
    const late = itemIcon(game);
    if (late) show(toMediaUrl(late));
  });
}

function requestArtwork(game) {
  return invoke("get_card_artwork", {
    uniqueId: game.UniqueId || "",
    name: game.RawName || game.Name || "",
    steamAppId: game.SteamAppId || mediaFor(game).AppId || "",
  });
}

/// Load (or reuse) the backend-derived artwork for one tile.
export function ensureArtwork(game, img, tile, handlers, { retry = false } = {}) {
  if (!img) return;
  const key = gameKey(game);
  if (!retry && artCache.has(key)) {
    applyArtUrl(img, tile, toMediaUrl(artCache.get(key)));
    return;
  }
  if (!retry && artFailed.has(key)) {
    showIconFallback(game, img, tile);
    return;
  }
  if (artPending.has(key)) return;
  artPending.add(key);
  requestMedia(game, false, handlers);
  requestArtwork(game)
    .then((path) => {
      if (!path) throw new Error("empty artwork path");
      artCache.set(key, path);
      artFailed.delete(key);
      if (img.isConnected) applyArtUrl(img, tile, toMediaUrl(path));
    })
    .catch(() => {
      // Backend resolution failure = no verified art (negative
      // cache); do not spin. A concrete broken-file error is handled
      // by `artworkImageFailed` below with the single retry budget.
      artFailed.add(key);
      if (img.isConnected) showIconFallback(game, img, tile);
    })
    .finally(() => artPending.delete(key));
}

/// `<img>` error recovery: hide the broken image immediately, then
/// ask the backend once to validate/regenerate; otherwise icon, and
/// if the icon itself fails, the initials placeholder (never a
/// broken-image icon, never an unbounded retry loop).
export function artworkImageFailed(game, img, tile, handlers) {
  if (!img) return;
  img.hidden = true;
  img.removeAttribute("src");
  const placeholder = tile.querySelector(".tile-placeholder");
  if (placeholder) placeholder.hidden = false;
  const bg = tile.querySelector?.(".tile-art-bg");
  const vignette = tile.querySelector?.(".tile-art-vignette");
  if (bg) { bg.hidden = true; bg.removeAttribute("src"); }
  if (vignette) vignette.hidden = true;
  delete img.dataset.landscape;
  const key = gameKey(game);
  const attempts = artRetries.get(key) || 0;
  const action = recoveryAction(attempts, img.isConnected, img.dataset.fallback === "1");
  if (action === "placeholder") {
    artFailed.add(key);
    return;
  }
  if (action === "retry") {
    artRetries.set(key, attempts + 1);
    artCache.delete(key);
    ensureArtwork(game, img, tile, handlers, { retry: true });
  } else {
    artFailed.add(key);
    showIconFallback(game, img, tile);
  }
}

/// A real tile image finished loading. The fallback icon does NOT
/// count: a loaded icon must not reset the bounded retry budget or
/// clear the negative state for a game whose artwork is unavailable.
export function shouldResetArtworkRetries(img) {
  return Boolean(img) && img.dataset.fallback !== "1";
}

function syncLandscapeFallback(img, tile) {
  if (!img || !tile) return;
  const bg = tile.querySelector?.(".tile-art-bg");
  const vignette = tile.querySelector?.(".tile-art-vignette");
  const w = Number(img.naturalWidth) || 0;
  const h = Number(img.naturalHeight) || 0;
  const isLandscape = img.dataset.fallback !== "1" && w > 0 && h > 0 && (w / h) > 1.15;
  if (isLandscape) {
    img.dataset.landscape = "1";
    if (bg) { bg.src = img.src; bg.hidden = false; }
    if (vignette) vignette.hidden = false;
  } else {
    delete img.dataset.landscape;
    if (bg) { bg.hidden = true; bg.removeAttribute("src"); }
    if (vignette) vignette.hidden = true;
  }
}

export function artworkImageLoaded(game, img, tile = null) {
  if (tile) syncLandscapeFallback(img, tile);
  if (!shouldResetArtworkRetries(img)) return;
  const key = gameKey(game);
  artRetries.delete(key);
  artFailed.delete(key);
}

/// Fix Match / identity changes must drop the in-session path so the
/// new match is fetched on the next render.
export function forgetArtwork(key) {
  artCache.delete(String(key));
  artFailed.delete(String(key));
  artRetries.delete(String(key));
}

if (typeof document !== "undefined") {
  document.addEventListener("radial-artwork-invalidate", (event) => {
    const key = event?.detail?.key;
    if (key) forgetArtwork(key);
  });
}
