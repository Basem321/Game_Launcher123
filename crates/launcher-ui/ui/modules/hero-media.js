import { displayedDetailsGame, dom, invoke, state } from "./state.js";
import { escapeHtml, toMediaUrl } from "./theme.js";
import { refreshAutoCollections } from "./collections.js";
import { backdropPlan, designedBackdropCss, heroFallbackModel } from "./hero-backdrop.js";

export function mediaFor(game) {
  const entry = state.mediaCache[game.UniqueId] || state.mediaCache[game.Name] || {};
  // Identity guard: a cache entry stamped with a different Steam AppID
  // than the game's own can never be this game's media (mixed/stale
  // cache entries would otherwise show another game's trailer under
  // this game's title). Treat it as a miss so resolve runs again.
  const entryAppId = String(entry.AppId || "").trim();
  const gameAppId = String(game.SteamAppId || "").trim();
  if (entryAppId && gameAppId && entryAppId !== gameAppId) return {};
  return entry;
}

/// Named seamless loops (wheel spin). The Rust audio worker keeps exactly one
/// instance per id, so restarting replaces instead of stacking.
export function startNamedLoop(id, event) {
  invoke("audio_loop_start", { loopId: id, event }).catch(() => {});
}

export function stopNamedLoop(id, fade = true) {
  invoke("audio_loop_stop", { loopId: id, fade }).catch(() => {});
}

/// Fades the loop out on the audio worker's clock and resolves only after
/// the worker confirms the sink is gone — follow-up sounds scheduled after
/// this await can never overlap the still-fading loop. Rejections propagate
/// to the caller: a failed acknowledgement must never look like success.
export function stopNamedLoopAndWait(id) {
  return invoke("audio_loop_fade_stop", { loopId: id });
}

export function setNamedLoopSpeed(id, speed) {
  invoke("audio_loop_speed", { loopId: id, speed }).catch(() => {});
}

/// Strict artwork separation: the backdrop behind the wheel uses ONLY the
/// wide Hero asset (remote HeroUrl or local hero artwork). Compact cover /
/// poster images are never reused here; no Hero means the dark fallback.
export function heroBackdropUrl(media, localHeroPath) {
  return media?.HeroUrl || localHeroPath || "";
}

/// Strict artwork separation: wheel slices use ONLY compact cover artwork
/// (CoverUrl, then PosterUrl). Wide Hero banners are never slice images;
/// games without compact artwork keep the existing exe-icon fallback.
export function wheelCoverUrl(media) {
  return media?.CoverUrl || media?.PosterUrl || "";
}

export function setBackdrop(value) {
  let url = toMediaUrl(value);
  if (/images\.igdb\.com\/igdb\/image\/upload\//i.test(url)) {
    url = url.replace(/\/t_(?:thumb|cover_small|cover_big|screenshot_med)\//i, "/t_1080p/");
  }
  if (url === state.currentBackdropUrl) return;
  state.currentBackdropUrl = url;
  const request = ++state.backdropRequest;
  const layerA = document.getElementById("gameBackdropA");
  const layerB = document.getElementById("gameBackdropB");
  if (!url) {
    layerA.className = "game-backdrop";
    layerB.className = "game-backdrop";
    layerA.style.backgroundImage = "";
    layerB.style.backgroundImage = "";
    layerA.style.opacity = "0";
    layerB.style.opacity = "0";
    return;
  }
  // Steam heroes arrive as 460x215 header.jpg thumbnails — stretched
  // over a fullscreen backdrop they look blurry. Prefer the much
  // larger library_hero.jpg rendition and fall back to the original
  // URL when a game has no hero asset (404) so the backdrop survives.
  const candidates = [url];
  const steamHero = url.replace(/(\/steam\/apps\/\d+\/)header\.jpg([?#].*)?$/i, "$1library_hero.jpg$2");
  if (steamHero !== url) candidates.unshift(steamHero);
  const fail = () => {
    if (request !== state.backdropRequest) return;
    state.currentBackdropUrl = "";
    layerA.className = "game-backdrop";
    layerB.className = "game-backdrop";
    layerA.style.opacity = "0";
    layerB.style.opacity = "0";
  };
  const apply = (candidate, probe) => {
    // Ignore stale loads: a newer hover/selection already superseded this one.
    if (request !== state.backdropRequest) return;
    // Only genuinely wide, high-resolution artwork may become the backdrop
    // (460x215 Steam headers fall back to the designed background).
    if (probe.naturalWidth < 1280 || probe.naturalHeight <= 0 || probe.naturalWidth / probe.naturalHeight < 1.3) { fail(); return; }
    const front = state.activeBackdrop === "A" ? layerA : layerB;
    const next = state.activeBackdrop === "A" ? "B" : "A";
    const nextElement = next === "A" ? layerA : layerB;
    nextElement.className = "game-backdrop";
    const escaped = candidate.replace(/[\\"\n\r]/g, (ch) => `\\${ch}`);
    nextElement.style.backgroundImage = `linear-gradient(90deg, rgba(7,8,11,0.05), rgba(7,8,11,0.34)), url("${escaped}")`;
    nextElement.style.opacity = "0.92";
    front.style.opacity = "0";
    state.activeBackdrop = next;
  };
  // Preload before crossfading so rapid hover sweeps never flash a broken
  // or half-decoded image; failures fall back to the dark background.
  const tryCandidate = (index) => {
    const probe = new Image();
    probe.onload = () => apply(candidates[index], probe);
    probe.onerror = () => {
      if (request !== state.backdropRequest) return;
      if (index + 1 < candidates.length) tryCandidate(index + 1); else fail();
    };
    probe.src = candidates[index];
  };
  tryCandidate(0);
}

const heroArtCache = new Map();
const pendingHeroArt = new Set();

function currentAccent() {
  return getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() || "#E11D48";
}

/// Designed backdrop (no validated wide image): blurred portrait, icon on an
/// accent gradient, or initials on a deterministic hue gradient.
export function showDesignedBackdrop(plan) {
  const layerA = document.getElementById("gameBackdropA");
  const layerB = document.getElementById("gameBackdropB");
  if (!layerA || !layerB) return;
  state.backdropRequest += 1;
  state.currentBackdropUrl = `designed:${plan.kind}:${plan.hue}`;
  state.activeBackdrop = "A";
  layerB.className = "game-backdrop";
  layerB.style.backgroundImage = "";
  layerB.style.opacity = "0";
  layerA.className = `game-backdrop is-designed${plan.kind === "blurred-portrait" ? " is-blurred" : ""}`;
  layerA.style.backgroundImage = designedBackdropCss(plan);
  layerA.style.opacity = plan.kind === "blurred-portrait" ? "0.85" : "0.95";
}

/// Asks the backend for a validated keyless wide hero (Steam asset ladder for
/// Steam AppIDs, Xbox/.url local art otherwise) and upgrades the backdrop when
/// one arrives. Failures are silent: the designed backdrop stays visible.
export function requestHeroArtwork(game, media, localHeroPath = "") {
  if (!game || localHeroPath) return;
  const key = `${game.UniqueId || game.Name}:${game.SteamAppId || media?.AppId || ""}`;
  if (heroArtCache.has(key)) {
    setBackdrop(heroArtCache.get(key));
    return;
  }
  if (pendingHeroArt.has(key)) return;
  pendingHeroArt.add(key);
  const steamAppId = String(game.SteamAppId || media?.AppId || "").trim();
  const sourcePath = String(game.ExePath || game.LaunchTarget || "").trim();
  let request;
  if (steamAppId) {
    request = invoke("get_hero_artwork", { uniqueId: game.UniqueId || "", name: game.Name || "", steamAppId });
  } else if (sourcePath) {
    request = invoke("get_local_source_art", { path: sourcePath });
  } else {
    pendingHeroArt.delete(key);
    return;
  }
  request.then((path) => {
    if (!path) return;
    heroArtCache.set(key, path);
    if (displayedDetailsGame()?.UniqueId === game.UniqueId) setBackdrop(path);
  }).catch(() => {}).finally(() => pendingHeroArt.delete(key));
}

/// Single backdrop entry point for the details view.
export function applyHeroBackdrop(game, media, localHeroPath = "") {
  if (!game) {
    setBackdrop("");
    return;
  }
  const wide = heroBackdropUrl(media, localHeroPath);
  if (wide) setBackdrop(wide);
  else showDesignedBackdrop(backdropPlan(game, media, { localHeroPath, accent: currentAccent() }));
  requestHeroArtwork(game, media, localHeroPath);
}

export function safeVideoUrl(value, videoType) {
  const raw = String(value || "").trim();
  if (!raw) return "";
  if (String(videoType || "").trim().toLowerCase() === "youtube") return raw;
  return /^https?:\/\//i.test(raw) ? raw : "";
}

export function updateHero(game, media) {
  const heroFallback = dom.heroFallback();
  if (!game) {
    // BUG-113: clear the previous game's fallback icon too.
    heroFallback.textContent = "";
    heroFallback.innerHTML = "";
    heroFallback.style.display = "none";
    window.RadialBridge.stopVideo();
    return;
  }
  const image = media.HeroUrl || media.PosterUrl || media.CoverUrl || media.LocalHeroPath || "";
  const hasVideo = !!(media.VideoUrl || (media.VideoIds || []).length);
  const accent = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim();
  const icon = !image && !hasVideo ? itemIcon(game) : "";
  if (image || hasVideo) {
    heroFallback.textContent = "";
    heroFallback.innerHTML = "";
    heroFallback.style.display = "none";
  } else {
    // Designed fallback: icon on an accent/hue gradient, else initials on a
    // deterministic hue gradient. Never a bare "no artwork" message while a
    // cover, logo, or icon exists.
    const model = heroFallbackModel(game, media, { accent, icon });
    if (model.kind === "icon") {
      heroFallback.innerHTML = `<div class="hero-fallback-designed" style="background:${escapeHtml(model.background)}"><img src="${escapeHtml(toMediaUrl(model.icon))}" alt="" style="width:72px;height:72px;object-fit:contain;border-radius:16px;filter:drop-shadow(0 8px 20px rgba(0,0,0,.55))" /></div>`;
    } else {
      heroFallback.innerHTML = `<div class="hero-fallback-designed" style="background:${escapeHtml(model.background)}"><span class="hero-fallback-monogram">${escapeHtml(model.initials)}</span></div>`;
    }
    heroFallback.style.display = "grid";
  }
  window.RadialBridge.updateHero({
    title: game.Name || "Game",
    // BUG-113: hero reads data.accent — actually send the live accent var.
    accent,
    genre: media.Genre || "",
    desc: media.Description || "",
    posterUrl: toMediaUrl(image),
    logoUrl: toMediaUrl(media.LogoUrl || media.LocalLogoPath || ""),
    videoUrl: safeVideoUrl(media.VideoUrl, media.VideoType),
    videoType: media.VideoType || "",
    videoIds: media.VideoIds || [],
    source: media.Source || "",
    igdbUrl: media.IgdbUrl || "",
    igdbGameId: media.IgdbGameId || "",
    sgdbGameId: media.SteamGridDbGameId || "",
    imageSource: media.ImageSource || "",
  });
}

export function requestMedia(game, force, callbacks) {
  if (!game || !game.UniqueId) return;
  const key = `${game.UniqueId}:${force ? "rescan" : "load"}`;
  if (state.pendingMedia.has(key) || (!force && Object.hasOwn(state.mediaCache, game.UniqueId))) return;
  state.pendingMedia.add(key);
  const command = force ? "rescan_game_media" : "resolve_game_media";
  invoke(command, {
    uniqueId: game.UniqueId,
    name: game.RawName || game.Name || "",
    steamAppId: game.SteamAppId || "",
  }).then((media) => {
    const oldGenre = mediaFor(game).Genre || "";
    if (media) state.mediaCache[game.UniqueId] = media;
    if (media && oldGenre !== (media.Genre || "") && state.autoCollections.length) {
      if (!refreshAutoCollections(true, callbacks.setPage) && displayedDetailsGame()?.UniqueId === game.UniqueId) {
        callbacks.renderWheel();
        callbacks.renderDetails();
      }
      return;
    }
    if (displayedDetailsGame()?.UniqueId === game.UniqueId) {
      callbacks.renderWheel();
      callbacks.renderDetails();
    }
  }).catch((error) => {
    if (displayedDetailsGame()?.UniqueId === game.UniqueId) {
      dom.descEl().textContent = `Media lookup failed: ${String(error)}`;
    }
  }).finally(() => state.pendingMedia.delete(key));
}

export function gameIconPath(game) {
  return String(game?.ExePath || game?.LaunchTarget || "").trim();
}

export function itemIcon(game) {
  if (game?.IconDataUrl) return game.IconDataUrl;
  const key = gameIconPath(game).toLowerCase();
  if (key && state.iconCache[key]) return state.iconCache[key];
  const media = mediaFor(game);
  if (state.features.images_per_slice) {
    return toMediaUrl(media.LogoUrl || media.LocalLogoPath || media.CoverUrl || media.PosterUrl || "");
  }
  return toMediaUrl(media.LocalLogoPath || "");
}

export function requestGameIcon(game, renderWheel) {
  const path = gameIconPath(game);
  if (!path) return;
  const key = path.toLowerCase();
  if (Object.hasOwn(state.iconCache, key) || state.pendingIcons.has(key)) return;
  state.pendingIcons.add(key);
  invoke("get_game_icon", { path })
    .then((dataUrl) => {
      state.iconCache[key] = dataUrl || "";
      if (dataUrl) renderWheel();
    })
    .catch(() => { state.iconCache[key] = ""; })
    .finally(() => state.pendingIcons.delete(key));
}
