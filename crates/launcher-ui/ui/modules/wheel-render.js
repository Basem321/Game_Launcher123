import { PAGE_SIZE, currentPageGames, displayedDetailsGame, dom, invoke, sfx, state, trimSessionCaches, wheelInteractionEnabled } from "./state.js";
import { applyAccent, escapeHtml, toMediaUrl, updateCenterHub, updateStatusBar, wedgeBounds, wrapSliceLabel } from "./theme.js";
import { formatPlaytime, formatPlaytimeCompact, lastPlayedTime } from "./collections.js";
import { applyHeroBackdrop, heroBackdropUrl, mediaFor, requestMedia, setBackdrop, updateHero, wheelCoverUrl } from "./hero-media.js";
import { renderFranchisePopouts } from "./wheel-franchise.js";
import { itemIcon, requestGameIcon } from "./wheel_icons.js";
import { companionFor } from "./companions.js";

export function polar(cx, cy, radius, degrees) {
  const rad = ((degrees - 90) * Math.PI) / 180;
  return [cx + radius * Math.cos(rad), cy + radius * Math.sin(rad)];
}

export function arcPath(cx, cy, inner, outer, start, end) {
  const [x1, y1] = polar(cx, cy, outer, start);
  const [x2, y2] = polar(cx, cy, outer, end);
  const [x3, y3] = polar(cx, cy, inner, end);
  const [x4, y4] = polar(cx, cy, inner, start);
  const large = end - start > 180 ? 1 : 0;
  return `M ${x1} ${y1} A ${outer} ${outer} 0 ${large} 1 ${x2} ${y2} L ${x3} ${y3} A ${inner} ${inner} 0 ${large} 0 ${x4} ${y4} Z`;
}
export function renderDetails(setPageFn) {
  const game = displayedDetailsGame();
  updateCenterHub(game, game ? itemIcon(game) : "");
  const totalPages = Math.max(1, Math.ceil(state.visibleGames.length / PAGE_SIZE));
  const pageBtn = dom.pageBtn(), pageLabel = pageBtn.querySelector?.(".btn-label"); const pageText = `Page ${state.page + 1}/${totalPages}`; if (pageLabel) pageLabel.textContent = pageText; else pageBtn.textContent = pageText;
  updateStatusBar();
  if (!game) {
    document.getElementById("gameStats").hidden = true;
    dom.titleEl().textContent = "No games discovered";
    dom.descEl().textContent = "Install a game or use the discovery rescan to populate your library.";
    updateHero(null, {});
    setBackdrop("");
    return;
  }
  const media = mediaFor(game);
  const artKey = String(game.UniqueId || game.Name || "");
  if (!Object.hasOwn(state.localArtCache, artKey) && !state.pendingLocalArt.has(artKey)) {
    state.pendingLocalArt.add(artKey);
    invoke("get_local_game_art", { label: game.Name || "" })
      .then((path) => {
        state.localArtCache[artKey] = path || "";
        if (displayedDetailsGame()?.UniqueId === game.UniqueId) {
          renderWheel(state.wheelHandlers);
          renderDetails(state.wheelHandlers?.setPage);
        }
      })
      .catch(() => { state.localArtCache[artKey] = ""; })
      .finally(() => state.pendingLocalArt.delete(artKey));
  }
  const localHeroPath = media.LocalHeroPath || state.localArtCache[artKey] || "";
  // Backdrop: validated wide Hero, else designed fallback (blurred portrait,
  // icon on accent gradient, or deterministic hue gradient).
  applyHeroBackdrop(game, media, localHeroPath);
  const titleWords = String(game.Name || "Game").trim().split(/\s+/);
  if (titleWords.length > 1) {
    const finalWord = titleWords.pop();
    dom.titleEl().innerHTML = `${escapeHtml(titleWords.join(" "))} <span class="accent-word">${escapeHtml(finalWord)}</span>`;
  } else {
    dom.titleEl().textContent = titleWords[0] || "Game";
  }
  const description = media.Description || game.Desc || media.Genre || game.Genre || "Resolving artwork and game details…";
  const playtime = formatPlaytime(game);
  dom.descEl().textContent = playtime ? `${description} · ${playtime}` : description;
  const statsEl = document.getElementById("gameStats");
  const lastPlayed = lastPlayedTime(game);
  const stats = [];
  const companion = companionFor(game);
  if (companion) {
    const hint = companion.baseName ? ` title="Launcher for ${escapeHtml(companion.baseName)}"` : "";
    stats.push(`<span class="game-stat game-stat-launcher"${hint}>${escapeHtml(companion.label || "Launcher")}</span>`);
  }
  const genre = media.Genre || game.Genre || "";
  if (genre) stats.push(`<span class="game-stat">${escapeHtml(genre)}</span>`);
  if (playtime) stats.push(`<span class="game-stat">${escapeHtml(playtime)}</span>`);
  if (state.features.playtime_lastplayed && lastPlayed > 0) {
    const date = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(lastPlayed);
    stats.push(`<span class="game-stat">Last played <strong>${escapeHtml(date)}</strong></span>`);
  }
  statsEl.innerHTML = stats.join("");
  statsEl.hidden = stats.length === 0;
  updateHero(game, { ...media, LocalHeroPath: localHeroPath });
  // Accent stays on the theme value: the per-game dominant-color
  // recolor was removed (owner direction 2026-12-14) because applying
  // the base accent here and the game's accent asynchronously right
  // after made every accent-gradient element (view switch, Play
  // buttons, glows) visibly flash colors on each selection/hover.
  applyAccent(state.themeOverride?.accent || state.uiTheme.accent || state.activeWheel.accent || "#E11D48");
  requestMedia(game, false, {
    setPage: state.wheelHandlers?.setPage || setPageFn,
    renderWheel: () => renderWheel(state.wheelHandlers),
    renderDetails: () => renderDetails(state.wheelHandlers?.setPage || setPageFn),
  });
}

export function renderWheel(handlers) {
  state.wheelHandlers = handlers; trimSessionCaches();
  const list = currentPageGames();
  if (state.hoveredIndex !== null && state.hoveredIndex >= list.length) state.hoveredIndex = null;
  if (state.hoveredFranchise && !list.includes(state.hoveredFranchise.parent)) state.hoveredFranchise = null;
  const activeIndex = state.hoveredIndex ?? state.selected;
  const current = displayedDetailsGame();
  updateCenterHub(current, current ? itemIcon(current) : "");
  const slicesEl = dom.slicesEl();
  const wheelSvg = dom.wheelSvg();
  slicesEl.replaceChildren();
  wheelSvg.querySelectorAll("defs [data-slice-clip]").forEach((clip) => clip.remove());
  const count = Math.max(1, list.length);
  const step = 360 / count;
  const gap = count > 1 ? state.uiTheme._sliceGap || 2.5 : 0;
  const redraw = () => renderWheel(handlers);
  // Single hover path for mouseenter + pointermove angle hit-test (immune to stale enter/leave after async redraws).
  const applyHover = (i) => {
    if (!wheelInteractionEnabled() || state.hoveredIndex === i) return;
    const items = currentPageGames();
    const game = items[i];
    if (!game) return;
    const prevParent = items[state.hoveredIndex ?? state.selected];
    state.hoveredIndex = i; state.lastHovered = i; sfx(state.hoverSound);
    if (prevParent !== game && (prevParent?.Franchise?.length || game?.Franchise?.length)) redraw();
    else slicesEl.querySelectorAll(".slice-group").forEach((el, idx) => el.classList.toggle("active", idx === i));
    renderDetails(handlers.setPage);
  }; state.applyHover = applyHover;

  for (let i = 0; i < list.length; i++) {
    const game = list[i];
    const a0 = i * step + gap / 2;
    const a1 = (i + 1) * step - gap / 2;
    const pathData = arcPath(210, 210, state.uiTheme._innerRadius || 62, 188, a0, a1);
    const group = document.createElementNS("http://www.w3.org/2000/svg", "g");
    group.setAttribute("class", `slice-group${i === activeIndex ? " active" : ""}`);
    group.setAttribute("data-index", String(i));
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("class", "slice-path");
    path.setAttribute("d", pathData);
    group.appendChild(path);

    const clipId = `slice-clip-${state.page}-${i}`;
    const clip = document.createElementNS("http://www.w3.org/2000/svg", "clipPath");
    clip.setAttribute("id", clipId);
    clip.setAttribute("data-slice-clip", "true");
    const clipPath = document.createElementNS("http://www.w3.org/2000/svg", "path");
    clipPath.setAttribute("d", pathData);
    clip.appendChild(clipPath);
    wheelSvg.querySelector("defs").appendChild(clip);

    let hasImage = false;
    const gameMedia = mediaFor(game);
    // Preload this game's wide Hero (when its media is already resolved) so a
    // later hover crossfades instantly; the slice itself only ever shows the
    // compact cover below, never the Hero banner.
    const heroUrl = heroBackdropUrl(gameMedia, gameMedia.LocalHeroPath || "");
    if (heroUrl && !state.preloadedHeroes.has(heroUrl)) {
      state.preloadedHeroes.add(heroUrl);
      const preload = new Image();
      preload.src = toMediaUrl(heroUrl);
    }
    if (state.prefs.slideArtwork !== false || state.features.images_per_slice) {
      const imageUrl = wheelCoverUrl(gameMedia);
      if (imageUrl) {
        const b = wedgeBounds(210, 210, state.uiTheme._innerRadius || 62, 188, a0, a1, polar);
        const image = document.createElementNS("http://www.w3.org/2000/svg", "image");
        image.setAttribute("href", toMediaUrl(imageUrl));
        image.setAttribute("x", b.x.toFixed(1));
        image.setAttribute("y", b.y.toFixed(1));
        image.setAttribute("width", b.w.toFixed(1));
        image.setAttribute("height", b.h.toFixed(1));
        image.setAttribute("preserveAspectRatio", "xMidYMid slice");
        image.setAttribute("clip-path", `url(#${clipId})`);
        image.setAttribute("class", "slice-image");
        group.insertBefore(image, path);
        group.classList.add("has-image");
        hasImage = true;
      }
    }
    if (!hasImage) group.classList.remove("has-image");

    const [x, y] = polar(210, 210, hasImage ? 138 : 132, (a0 + a1) / 2);
    const iconUrl = itemIcon(game);
    if (iconUrl && !hasImage) {
      const icon = document.createElementNS("http://www.w3.org/2000/svg", "image");
      icon.setAttribute("href", iconUrl);
      icon.setAttribute("x", (x - 14).toFixed(1));
      icon.setAttribute("y", (y - 24).toFixed(1));
      icon.setAttribute("width", "28");
      icon.setAttribute("height", "28");
      icon.setAttribute("preserveAspectRatio", "xMidYMid meet");
      icon.setAttribute("clip-path", `url(#${clipId})`);
      icon.setAttribute("class", "slice-icon");
      group.appendChild(icon);
    } else if (!iconUrl) {
      requestGameIcon(game, redraw);
    }
    const lines = wrapSliceLabel(game.Name, count);
    const baseSize = (count >= 7 ? 8.8 : 10) * (state.uiTheme.fontScale || 1);
    const label = document.createElementNS("http://www.w3.org/2000/svg", "text");
    label.setAttribute("class", "slice-label");
    label.setAttribute("x", x.toFixed(1));
    label.setAttribute("y", (y + (iconUrl && !hasImage ? 14 : lines.length > 1 ? -4 : 0)).toFixed(1));
    label.setAttribute("font-size", baseSize.toFixed(1));
    label.setAttribute("clip-path", `url(#${clipId})`);
    lines.forEach((line, idx) => {
      const span = document.createElementNS("http://www.w3.org/2000/svg", "tspan");
      span.setAttribute("x", x.toFixed(1));
      if (idx > 0) span.setAttribute("dy", "1.12em");
      span.textContent = line;
      label.appendChild(span);
    });
    group.appendChild(label);
    const played = formatPlaytimeCompact(game);
    if (played && count <= 6) {
      const time = document.createElementNS("http://www.w3.org/2000/svg", "text");
      time.setAttribute("class", "slice-playtime");
      time.setAttribute("x", x.toFixed(1));
      time.setAttribute("y", (y + (iconUrl && !hasImage ? 29 : 13)).toFixed(1));
      time.setAttribute("clip-path", `url(#${clipId})`);
      time.textContent = played;
      group.appendChild(time);
    }

    // BUG-123: slices are keyboard-operable buttons, not pointer-only.
    group.setAttribute("tabindex", "0");
    group.setAttribute("role", "button");
    group.setAttribute("aria-label", `Launch ${game.Name || "game"}`);
    group.addEventListener("focus", () => applyHover(i));
    group.addEventListener("keydown", (event) => {
      if ((event.key === "Enter" || event.key === " ") && wheelInteractionEnabled()) {
        event.preventDefault();
        state.selected = i;
        state.hoveredIndex = null;
        handlers.launchSelected();
      }
    });
    group.addEventListener("mouseenter", () => applyHover(i));
    group.addEventListener("mouseleave", () => {
      // Mid-spin pointer geometry does not match the rotating wheel.
      if (!wheelInteractionEnabled()) return;
      if (state.hoveredIndex === i) {
        // Leaving the slice settles it as the committed selection (hover
        // itself stays preview-only): the wheel keeps showing the last
        // hovered game instead of snapping back to a stale initial index.
        state.selected = i;
        state.hoveredIndex = null;
        slicesEl.querySelectorAll(".slice-group").forEach((el, idx) => {
          el.classList.toggle("active", idx === state.selected);
        });
        renderDetails(handlers.setPage);
      }
    });
    group.addEventListener("click", () => {
      // Clicking commits the hovered slice and launches it; mid-spin
      // clicks are ignored because hit-testing ignores the rotation.
      if (!wheelInteractionEnabled()) return;
      state.selected = i;
      state.hoveredIndex = null;
      handlers.launchSelected();
    });
    group.addEventListener("contextmenu", (event) => {
      event.preventDefault();
      if (!wheelInteractionEnabled()) return;
      state.selected = i;
      state.hoveredIndex = null;
      redraw();
      renderDetails(handlers.setPage);
      handlers.showItemMenu(game, event.clientX, event.clientY);
    });
    slicesEl.appendChild(group);
  }
  if (!wheelSvg.dataset.hoverPointerBound) {
    wheelSvg.dataset.hoverPointerBound = "1";
    wheelSvg.addEventListener("pointermove", (event) => {
      const items = currentPageGames();
      const rect = wheelSvg.getBoundingClientRect();
      if (!wheelInteractionEnabled() || !items.length || !rect.width) return;
      const dx = event.clientX - (rect.left + rect.width / 2); const dy = event.clientY - (rect.top + rect.height / 2);
      if (dx * dx + dy * dy < 4) return;
      const deg = (Math.atan2(dx, -dy) * 180 / Math.PI + 360) % 360;
      state.applyHover?.(Math.min(items.length - 1, Math.floor(deg / (360 / items.length))));
    });
  }
  if (!wheelSvg.dataset.hoverLeaveBound) {
    wheelSvg.dataset.hoverLeaveBound = "1";
    wheelSvg.addEventListener("mouseleave", () => {
      if (!wheelInteractionEnabled()) return;
      if (state.hoveredIndex !== null) {
        state.selected = state.hoveredIndex;
        state.hoveredIndex = null;
        slicesEl.querySelectorAll(".slice-group").forEach((el, idx) => {
          el.classList.toggle("active", idx === state.selected);
        });
        renderDetails(state.wheelHandlers?.setPage);
      }
    });
  }
  renderFranchisePopouts(list, handlers);
}

