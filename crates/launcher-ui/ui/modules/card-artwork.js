// Cards-view artwork loading + bounded recovery.
//
// The backend `get_card_artwork` command is the ONLY source of tile
// images: it resolves the match, validates/regenerates the 440×550
// derivative, and returns an absolute path. If an `<img>` fails to
// load (corrupt/truncated derivative, deleted file, asset-scope
// miss), we re-query the backend exactly ONCE so it can validate and
// regenerate; after that we fall back to the game icon. No broken
// image icon is left visible and there is no unbounded retry loop.
import { invoke, state } from "./state.js";
import { toMediaUrl } from "./theme.js";
import { itemIcon, mediaFor, requestGameIcon, requestMedia } from "./hero-media.js";
import { isCompanion } from "./companions.js";
import { updateArtworkProgress as renderProgress } from "./card-artwork-progress.js";

export const MAX_ARTWORK_RETRIES = 1;
const BACKGROUND_RETRY_DELAYS_MS = [15_000, 30_000, 60_000, 120_000, 180_000, 300_000];
const artCache = new Map();
const artPending = new Set();
const artFailed = new Set();
const artSettled = new Set();
const artRetryable = new Set();
const artRetries = new Map();
const artBgRetries = new Map();
const artBgTimers = new Map();
const artTargets = new Map();
const posterTitleKeys = new Set();
const landscapeKeys = new Set();
const landscapeTimers = new Map();
const landscapeRetryCounts = new Map();
const gameKey = (game) => String(game?.UniqueId || game?.Name || "");
const updateArtworkProgress = () => renderProgress(artSettled, artPending, artRetryable);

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

/// Tiers 5 and 6 are a layout, not a stretched image: the backend returns
/// `showTitle` and HTML/CSS draws the game title large in the poster's clean
/// lower zone (max 3 lines, RTL-safe). Never painted into the image itself.
export function applyPosterTitle(tile, showTitle, game) {
  const title = tile?.querySelector?.(".tile-poster-title");
  if (!title) return;
  const on = Boolean(showTitle);
  title.hidden = !on;
  tile.classList?.toggle?.("poster-title-on", on);
  if (on) {
    title.textContent = String(game?.Name || game?.RawName || "");
    title.dir = "auto";
  }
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

function requestArtwork(game, upgrade = false, recheck = false) {
  const ownAppId = String(game.SteamAppId || "").trim();
  const fallbackAppId = isCompanion(game) ? "" : (mediaFor(game).AppId || "");
  return invoke("get_card_artwork", {
    uniqueId: game.UniqueId || "",
    name: game.RawName || game.Name || "",
    steamAppId: ownAppId || fallbackAppId,
    upgrade: Boolean(upgrade),
    recheck: Boolean(recheck),
  });
}

function clearLandscapeTimer(key) {
  const timer = landscapeTimers.get(key);
  if (timer != null) { clearTimeout(timer); landscapeTimers.delete(key); }
}

/// Retry weak/transient banners and built posters (tiers 4-6).
/// When the backend marks `retryable` (429, 503, timeout), keep retrying
/// with capped exponential backoff until resolved — never stop permanently.
function scheduleLandscapeUpgrade(game, img, tile, handlers, retryable = false) {
  const key = gameKey(game);
  if ((!landscapeKeys.has(key) && !retryable) || landscapeTimers.has(key) || !img.isConnected) return;
  const count = landscapeRetryCounts.get(key) || 0;
  if (!retryable && count >= BACKGROUND_RETRY_DELAYS_MS.length) return;
  const delay = BACKGROUND_RETRY_DELAYS_MS[Math.min(count, BACKGROUND_RETRY_DELAYS_MS.length - 1)];
  landscapeRetryCounts.set(key, count + 1);
  const timer = setTimeout(() => {
    landscapeTimers.delete(key);
    if ((!landscapeKeys.has(key) && !artRetryable.has(key)) || !img.isConnected) return;
    ensureArtwork(game, img, tile, handlers, { retry: true, mediaRetry: false, upgrade: true });
  }, delay);
  landscapeTimers.set(key, timer);
}

/// Load (or reuse) the backend-derived artwork for one tile.
export function ensureArtwork(game, img, tile, handlers, { retry = false, mediaRetry = null, upgrade = false, recheck = false } = {}) {
  if (!img) return;
  const key = gameKey(game);
  artTargets.set(key, { game, img, tile, handlers });
  if (!retry && artCache.has(key)) {
    applyArtUrl(img, tile, toMediaUrl(artCache.get(key)));
    applyPosterTitle(tile, posterTitleKeys.has(key), game);
    updateArtworkProgress();
    return;
  }
  if (!retry && artFailed.has(key)) {
    if (landscapeKeys.has(key)) return;
    showIconFallback(game, img, tile);
    return;
  }
  if (artPending.has(key)) return;
  artPending.add(key);
  updateArtworkProgress();
  requestMedia(game, mediaRetry == null ? Boolean(retry) : mediaRetry, handlers);
  requestArtwork(game, upgrade, recheck)
    .then((result) => {
      const info = typeof result === "string" ? { path: result } : (result || {});
      const path = info.path;
      if (!path) throw new Error("empty artwork path");
      const manual = Boolean(info.manual);
      const tier = Number(info.tier) || 0;
      const builtPoster = tier >= 4 && !manual;
      const retryable = Boolean(info.retryable) && !manual;
      const showTitle = (Boolean(info.showTitle) || (Boolean(info.isLandscape) && tier !== 4)) && !manual;
      const keepLandscape = (Boolean(info.isLandscape) || builtPoster || retryable || info.provider === "Recovered") && !manual;
      artCache.set(key, path);
      artFailed.delete(key);
      if (retryable) { artRetryable.add(key); artSettled.delete(key); }
      else { artRetryable.delete(key); artSettled.add(key); }
      if (showTitle) posterTitleKeys.add(key); else posterTitleKeys.delete(key);
      if (keepLandscape) {
        landscapeKeys.add(key);
      } else {
        landscapeKeys.delete(key);
        landscapeRetryCounts.delete(key);
        clearLandscapeTimer(key);
      }
      const target = artTargets.get(key) || { game, img, tile, handlers };
      if (target.img.isConnected && target.img.dataset.artSrc !== toMediaUrl(path)) {
        applyArtUrl(target.img, target.tile, toMediaUrl(path));
      }
      applyPosterTitle(target.tile, showTitle, target.game);
      if (keepLandscape) scheduleLandscapeUpgrade(target.game, target.img, target.tile, target.handlers, retryable);
    })
    .catch(() => {
      const target = artTargets.get(key) || { game, img, tile, handlers };
      artRetryable.add(key);
      artSettled.delete(key);
      if (!landscapeKeys.has(key)) {
        artFailed.add(key);
        applyPosterTitle(target.tile, false, target.game);
        if (target.img.isConnected) showIconFallback(target.game, target.img, target.tile);
      }
      const count = artBgRetries.get(key) || 0;
      if (!artBgTimers.has(key)) {
        const delay = BACKGROUND_RETRY_DELAYS_MS[Math.min(count, BACKGROUND_RETRY_DELAYS_MS.length - 1)];
        artBgRetries.set(key, count + 1);
        const timer = setTimeout(() => {
          artBgTimers.delete(key);
          artFailed.delete(key);
          const latest = artTargets.get(key) || target;
          if (latest.img.isConnected) ensureArtwork(latest.game, latest.img, latest.tile, latest.handlers, { retry: true });
        }, delay);
        artBgTimers.set(key, timer);
      }
    })
    .finally(() => {
      artPending.delete(key);
      updateArtworkProgress();
      const target = artTargets.get(key);
      if (!target?.img?.isConnected || !artCache.has(key)) return;
      const url = toMediaUrl(artCache.get(key));
      if (target.img.dataset.artSrc !== url) {
        applyArtUrl(target.img, target.tile, url);
        applyPosterTitle(target.tile, posterTitleKeys.has(key), target.game);
      }
    });
}

/// Bounded recovery when `<img>` fails to load.
export function artworkImageFailed(game, img, tile, handlers) {
  if (!img) return;
  img.hidden = true;
  img.removeAttribute("src");
  applyPosterTitle(tile, false, game);
  const placeholder = tile.querySelector(".tile-placeholder");
  if (placeholder) placeholder.hidden = false;
  const bg = tile.querySelector?.(".tile-art-bg");
  const vignette = tile.querySelector?.(".tile-art-vignette");
  if (bg) { bg.hidden = true; bg.removeAttribute("src"); }
  if (vignette) vignette.hidden = true;
  delete img.dataset.landscape;
  const key = gameKey(game), attempts = artRetries.get(key) || 0;
  const action = recoveryAction(attempts, img.isConnected, img.dataset.fallback === "1");
  if (action === "placeholder") { artFailed.add(key); return; }
  if (action === "retry") { artRetries.set(key, attempts + 1); artCache.delete(key); ensureArtwork(game, img, tile, handlers, { retry: true }); }
  else { artFailed.add(key); showIconFallback(game, img, tile); }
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
  const k = String(key);
  artCache.delete(k);
  artFailed.delete(k);
  artRetries.delete(k);
  artBgRetries.delete(k);
  posterTitleKeys.delete(k);
  artTargets.delete(k);
  landscapeKeys.delete(k);
  landscapeRetryCounts.delete(k);
  clearLandscapeTimer(k);
  const timer = artBgTimers.get(k);
  if (timer != null) { clearTimeout(timer); artBgTimers.delete(k); }
}

if (typeof document !== "undefined") {
  document.addEventListener("radial-artwork-invalidate", (event) => {
    const key = event?.detail?.key;
    if (!key) return;
    const prev = artTargets.get(String(key));
    forgetArtwork(key);
    if (!event?.detail?.recheck) return;
    const game = prev?.game || (state.games || []).find((g) => gameKey(g) === String(key));
    const tile = [...document.querySelectorAll(".game-tile")].find((el) => el.dataset.key === String(key));
    const img = tile?.querySelector(".tile-art-img");
    if (game && tile && img) ensureArtwork(game, img, tile, prev?.handlers || {}, { retry: true, mediaRetry: false, upgrade: true, recheck: true });
  });
}
