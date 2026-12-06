import { PAGE_SIZE, currentPageGames, dom, invoke, selectedDetailsGame, sfx, state } from "./state.js";
import { applyAccent, escapeHtml, toMediaUrl, updateCenterHub, wedgeBounds, wrapSliceLabel } from "./theme.js";
import { formatPlaytime, lastPlayedTime } from "./collections.js";
import { gameIconPath, mediaFor, requestMedia, setBackdrop, updateHero } from "./hero-media.js";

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

function itemIcon(game) {
  const path = gameIconPath(game);
  return path ? state.iconCache[path.toLowerCase()] || "" : "";
}

function requestGameIcon(game, renderWheelFn) {
  const path = gameIconPath(game);
  const key = path.toLowerCase();
  if (!path || Object.hasOwn(state.iconCache, key) || state.pendingIcons.has(key)) return;
  state.pendingIcons.add(key);
  invoke("get_game_icon", { path })
    .then((icon) => {
      state.iconCache[key] = icon || "";
      const onCurrentPage = currentPageGames().some((item) =>
        gameIconPath(item).toLowerCase() === key ||
        (Array.isArray(item.Franchise) && item.Franchise.some((child) => gameIconPath(child).toLowerCase() === key)));
      if (onCurrentPage) renderWheelFn();
    })
    .catch(() => { state.iconCache[key] = ""; })
    .finally(() => state.pendingIcons.delete(key));
}

export function renderDetails(setPageFn) {
  const game = selectedDetailsGame();
  updateCenterHub(game, game ? itemIcon(game) : "");
  const totalPages = Math.max(1, Math.ceil(state.visibleGames.length / PAGE_SIZE));
  dom.pageBtn().textContent = `Page ${state.page + 1}/${totalPages}`;
  if (!game) {
    document.getElementById("gameStats").hidden = true;
    dom.titleEl().textContent = "No games discovered";
    dom.metaEl().textContent = `${state.visibleGames.length} games`;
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
        if (selectedDetailsGame()?.UniqueId === game.UniqueId) {
          renderWheel(setPageFn);
          renderDetails(setPageFn);
        }
      })
      .catch(() => { state.localArtCache[artKey] = ""; })
      .finally(() => state.pendingLocalArt.delete(artKey));
  }
  const localHeroPath = media.LocalHeroPath || state.localArtCache[artKey] || "";
  setBackdrop(media.HeroUrl || media.PosterUrl || media.CoverUrl || localHeroPath);
  dom.metaEl().textContent = `${state.activeWheel.name || "Games"} · ${game.Source || "Local"} • ${state.visibleGames.length} games`;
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
  if (state.features.playtime_lastplayed && lastPlayed > 0) {
    const date = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(lastPlayed);
    stats.push(`<span class="game-stat">Last played <strong>${escapeHtml(date)}</strong></span>`);
  }
  statsEl.innerHTML = stats.join("");
  statsEl.hidden = stats.length === 0;
  updateHero(game, { ...media, LocalHeroPath: localHeroPath });
  applyAccent(state.themeOverride?.accent || state.uiTheme.accent || state.activeWheel.accent || "#F33156");
  if ((state.prefs.accentColors !== false || state.features.accent_per_game) && state.uiTheme.adaptive !== false && media.DominantColor) {
    const selectedId = game.UniqueId;
    invoke("get_accent_for_game", { candidateHex: media.DominantColor })
      .then((hex) => {
        if (selectedDetailsGame()?.UniqueId === selectedId) applyAccent(hex);
      })
      .catch(() => {});
  }
  requestMedia(game, false, {
    setPage: setPageFn,
    renderWheel: () => renderWheel(setPageFn),
    renderDetails: () => renderDetails(setPageFn),
  });
}

export function renderWheel(handlers) {
  const list = currentPageGames();
  const current = selectedDetailsGame();
  updateCenterHub(current, current ? itemIcon(current) : "");
  const slicesEl = dom.slicesEl();
  const wheelSvg = dom.wheelSvg();
  slicesEl.replaceChildren();
  wheelSvg.querySelectorAll("defs [data-slice-clip]").forEach((clip) => clip.remove());
  const count = Math.max(1, list.length);
  const step = 360 / count;
  const gap = count > 1 ? state.uiTheme._sliceGap || 2.5 : 0;
  const redraw = () => renderWheel(handlers);

  for (let i = 0; i < list.length; i++) {
    const game = list[i];
    const a0 = i * step + gap / 2;
    const a1 = (i + 1) * step - gap / 2;
    const pathData = arcPath(210, 210, state.uiTheme._innerRadius || 62, 188, a0, a1);
    const group = document.createElementNS("http://www.w3.org/2000/svg", "g");
    group.setAttribute("class", `slice-group${i === state.selected ? " active" : ""}`);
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
    if (state.prefs.slideArtwork !== false || state.features.images_per_slice) {
      const gameMedia = mediaFor(game);
      const localArt = gameMedia.LocalHeroPath || state.localArtCache[String(game.UniqueId || game.Name || "")] || "";
      const imageUrl = gameMedia.PosterUrl || gameMedia.HeroUrl || localArt;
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
    const played = formatPlaytime(game);
    if (played && count <= 6) {
      const time = document.createElementNS("http://www.w3.org/2000/svg", "text");
      time.setAttribute("class", "slice-playtime");
      time.setAttribute("x", x.toFixed(1));
      time.setAttribute("y", (y + (iconUrl && !hasImage ? 29 : 13)).toFixed(1));
      time.setAttribute("clip-path", `url(#${clipId})`);
      time.textContent = played.replace(" h played", "h");
      group.appendChild(time);
    }

    group.addEventListener("mouseenter", () => {
      if (state.lastHovered !== i) {
        state.lastHovered = i;
        state.selected = i;
        sfx(state.hoverSound);
        slicesEl.querySelectorAll(".slice-group").forEach((el, idx) => {
          el.classList.toggle("active", idx === i);
        });
        renderDetails(handlers.setPage);
      }
    });
    group.addEventListener("click", () => handlers.launchSelected());
    group.addEventListener("contextmenu", (event) => {
      event.preventDefault();
      state.selected = i;
      redraw();
      renderDetails(handlers.setPage);
      handlers.showItemMenu(game, event.clientX, event.clientY);
    });
    slicesEl.appendChild(group);
  }
  renderFranchisePopouts(list, handlers);
}

function renderFranchisePopouts(list, handlers) {
  const parent = list[state.selected];
  if (!parent || !Array.isArray(parent.Franchise) || !parent.Franchise.length) return;
  const children = parent.Franchise
    .filter((child) => child && (child.LaunchTarget || child.Path || child.ExePath))
    .slice(0, 6);
  if (!children.length) return;
  const parentAngle = (state.selected + 0.5) * 360 / list.length;
  const spread = children.length > 1 ? Math.min(38, 8 + children.length * 5) : 0;
  const redraw = () => renderWheel(handlers);
  children.forEach((child, childIndex) => {
    const offset = children.length > 1 ? -spread / 2 + spread * childIndex / (children.length - 1) : 0;
    const [x, y] = polar(210, 210, 197, parentAngle + offset);
    const group = document.createElementNS("http://www.w3.org/2000/svg", "g");
    group.setAttribute("class", "franchise-popout");
    group.setAttribute("transform", `translate(${x.toFixed(1)} ${y.toFixed(1)})`);
    const childIconUrl = itemIcon(child);
    if (childIconUrl) {
      const image = document.createElementNS("http://www.w3.org/2000/svg", "image");
      image.setAttribute("href", childIconUrl);
      image.setAttribute("x", "-7");
      image.setAttribute("y", "-7");
      image.setAttribute("width", "14");
      image.setAttribute("height", "14");
      image.setAttribute("preserveAspectRatio", "xMidYMid meet");
      image.setAttribute("class", "franchise-icon");
      group.appendChild(image);
    } else {
      requestGameIcon(child, redraw);
    }
    const circle = document.createElementNS("http://www.w3.org/2000/svg", "circle");
    circle.setAttribute("r", "9");
    circle.setAttribute("class", state.hoveredFranchise?.parent === parent && state.hoveredFranchise.child === child
      ? "franchise-chip active" : "franchise-chip");
    group.appendChild(circle);
    const label = document.createElementNS("http://www.w3.org/2000/svg", "text");
    label.setAttribute("class", "franchise-label");
    label.textContent = String(childIndex + 1);
    group.appendChild(label);
    const title = document.createElementNS("http://www.w3.org/2000/svg", "title");
    title.textContent = child.Name || child.Label || "Franchise game";
    group.appendChild(title);
    group.addEventListener("mouseenter", () => {
      if (state.hoveredFranchise?.child !== child) {
        state.hoveredFranchise = { parent, child };
        sfx(state.hoverSound);
        redraw();
        renderDetails(handlers.setPage);
      }
    });
    group.addEventListener("mouseleave", () => {
      if (state.hoveredFranchise?.child === child) {
        state.hoveredFranchise = null;
        redraw();
        renderDetails(handlers.setPage);
      }
    });
    group.addEventListener("click", () => handlers.launchGame(child));
    dom.slicesEl().appendChild(group);
  });
}
