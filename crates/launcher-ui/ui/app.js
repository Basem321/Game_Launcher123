(() => {
  const PAGE_SIZE = 8;
  const games = [];
  let wheelItems = games;
  let activeWheel = { name: "Games", source: "", center: "gamble" };
  const wheelHistory = [];
  let collectionCursor = 0;
  let collectionBase = activeWheel;
  let autoCollections = [];
  const mediaCache = {};
  const localArtCache = {};
  const iconCache = {};
  const pendingIcons = new Set();
  const pendingLocalArt = new Set();
  const pendingMedia = new Set();
  const pendingMascotSteps = new Map();
  let visibleGames = games;
  let playHistory = {};
  let importedPlaytime = {};
  let mediaCredentialStatus = { igdbCredentialsConfigured: false, steamGridDbKeyConfigured: false };
  let pinnedIds = [];
  let features = {};
  let prefs = {};
  let page = 0;
  let selected = 0;
  let hoveredFranchise = null;
  let lastHovered = -1;
  let lastHoverSoundAt = 0;
  let hoverSound = "hover";
  let uiTheme = {
    centerRadius: 82, innerGap: 10, slicePad: 1.6, tileSize: 50,
    animSpeed: 1, openEase: 3, fontScale: 1, dimAlpha: 0.48,
    fontFamily: "Segoe UI", accent: "", adaptive: true, sounds: true,
  };
  let themeOverride = null;
  let activeBackdrop = "A";
  let currentBackdropUrl = "";
  let modalMode = null;
  let sortChronological = false;
  let mascotReady = false;
  let mascotIntroStarted = false;
  let mascotRequestId = 0;
  let mascotBounds = null;
  let spinImpactHandler = null;
  let lastGamepadButtons = 0;
  let currentTab = "launcher";

  const slicesEl = document.getElementById("wheelSlices");
  const wheelSvg = document.getElementById("wheelSvg");
  const pageBtn = document.getElementById("pageBtn");
  const titleEl = document.getElementById("gameTitle");
  const metaEl = document.getElementById("gameMeta");
  const descEl = document.getElementById("gameDesc");
  const heroFallback = document.getElementById("heroFallback");
  const heroFrame = document.getElementById("heroFrame");
  const mascotFrame = document.getElementById("mascotFrame");
  const modalOverlay = document.getElementById("modalOverlay");
  const menuEl = document.getElementById("itemMenu");

  function invoke(name, args) {
    return window.RadialBridge.invoke(name, args || {});
  }

  function applyUiTheme(theme) {
    if (theme && typeof theme === "object") uiTheme = { ...uiTheme, ...theme };
    const clamp = (value, min, max, fallback) => {
      const n = Number(value);
      return Number.isFinite(n) ? Math.min(max, Math.max(min, n)) : fallback;
    };
    const center = clamp(uiTheme.centerRadius, 60, 120, 82);
    const fontScale = clamp(uiTheme.fontScale, 0.75, 1.6, 1);
    const tileScale = clamp(uiTheme.tileSize, 34, 72, 50) / 50;
    document.documentElement.style.setProperty("--center-hub-size", `${center * 1.122}px`);
    document.documentElement.style.setProperty("--wheel-label-scale", String(fontScale));
    document.documentElement.style.setProperty("--theme-dim-alpha", String(clamp(uiTheme.dimAlpha, 0, 0.9, 0.48)));
    document.body.style.fontFamily = `${uiTheme.fontFamily || "Segoe UI"}, system-ui, sans-serif`;
    if (/^#[0-9a-f]{6}$/i.test(uiTheme.accent || "")) {
      document.documentElement.style.setProperty("--accent", uiTheme.accent);
    }
    uiTheme._innerRadius = Math.round((center + clamp(uiTheme.innerGap, 0, 44, 10)) * (62 / 92));
    uiTheme._sliceGap = clamp(uiTheme.slicePad, 0, 12, 1.6) * (2.5 / 1.6);
    uiTheme._tileScale = tileScale;
    applyWheelStyle(activeWheel);
  }

  function applyWheelStyle(wheel) {
    applyAccent(themeOverride?.accent || uiTheme.accent || wheel?.accent || "#F33156");
    const theme = String(wheel?.theme || "neon").toLowerCase();
    document.body.classList.remove("theme-neon", "theme-glass", "theme-stealth", "theme-vivid", "theme-capri", "theme-glitch");
    if (["neon", "glass", "stealth", "vivid", "capri", "glitch"].includes(theme)) {
      document.body.classList.add(`theme-${theme}`);
    }
  }

  function applyAccent(accent) {
    if (/^#[0-9a-f]{6}$/i.test(String(accent || ""))) {
      document.documentElement.style.setProperty("--accent", accent);
    }
  }

  function sfx(event) {
    if (!prefs.soundsEnabled || uiTheme.sounds === false) return;
    if (event.startsWith("hover") && Date.now() - lastHoverSoundAt < 70) return;
    if (event.startsWith("hover")) lastHoverSoundAt = Date.now();
    invoke("play_sound", { event }).catch(() => {});
  }

  function mascotPost(payload) {
    if (!prefs.mascotAnimationEnabled || !mascotFrame.contentWindow) return false;
    mascotFrame.contentWindow.postMessage(payload, location.origin);
    return true;
  }

  function resolvePendingMascotSteps(result = false) {
    for (const complete of pendingMascotSteps.values()) complete(result);
    pendingMascotSteps.clear();
  }

  function mascotStep(step, timeoutMs = 24000) {
    if (!mascotReady || !prefs.mascotAnimationEnabled) return Promise.resolve(false);
    const requestId = ++mascotRequestId;
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        pendingMascotSteps.delete(requestId);
        resolve(false);
      }, timeoutMs);
      pendingMascotSteps.set(requestId, (ok) => {
        clearTimeout(timer);
        resolve(ok);
      });
      mascotPost({ type: "mascot.play", step, params: { requestId } });
    });
  }

  function setupMascot() {
    if (!mascotReady || !prefs.mascotAnimationEnabled) return;
    mascotPost({
      type: "mascot.extras",
      poke: !!features.mascot_poke,
      jetpack: !!features.mascot_jetpack,
      steamVapor: !!features.mascot_steam_vapor,
    });
    const wheel = document.querySelector(".wheel-wrap").getBoundingClientRect();
    const button = document.getElementById("spinBtn").getBoundingClientRect();
    mascotPost({
      type: "mascot.setup",
      viewport: { w: innerWidth, h: innerHeight, dpr: devicePixelRatio || 1 },
      wheel: { cx: wheel.left + wheel.width / 2, cy: wheel.top + wheel.height / 2, r: wheel.width / 2 },
      button: { x: button.left, y: button.top, w: button.width, h: button.height },
      spinDirection: "cw",
    });
  }

  function startMascotIntro() {
    if (!mascotReady || !prefs.mascotAnimationEnabled || mascotIntroStarted) return;
    mascotIntroStarted = true;
    setupMascot();
    mascotStep("enter").then((entered) => {
      if (!entered || !prefs.mascotAnimationEnabled) return false;
      return mascotStep("reach");
    }).then((reached) => {
      if (!reached || !prefs.mascotAnimationEnabled) return false;
      return mascotStep("walkAway");
    }).then((walkedAway) => {
      if (walkedAway && prefs.mascotAnimationEnabled) {
        mascotPost({ type: "mascot.play", step: "wait", params: {} });
      }
    });
  }

  window.addEventListener("resize", setupMascot);
  heroFrame.addEventListener("load", () => renderDetails());
  mascotFrame.addEventListener("load", () => {
    setTimeout(() => {
      if (!mascotReady) setupMascot();
    }, 150);
  });

  function escapeHtml(value) {
    return String(value ?? "").replace(/[&<>"']/g, (ch) => ({
      "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;",
    })[ch]);
  }

  function currentPageGames() {
    if (!visibleGames.length) return [];
    const start = page * PAGE_SIZE;
    return visibleGames.slice(start, start + PAGE_SIZE);
  }

  function selectedDetailsGame() {
    const parent = currentPageGames()[selected];
    return hoveredFranchise?.parent === parent ? hoveredFranchise.child : parent;
  }

  function mediaFor(game) {
    return mediaCache[game.UniqueId] || mediaCache[game.Name] || {};
  }

  function toMediaUrl(value) {
    const path = String(value || "");
    if (!path || /^(?:https?:|data:|blob:|asset:)/i.test(path)) return path;
    return window.RadialBridge.convertFileSrc(path);
  }

  function setBackdrop(value) {
    const url = toMediaUrl(value);
    if (url === currentBackdropUrl) return;
    currentBackdropUrl = url;
    const front = document.getElementById(activeBackdrop === "A" ? "gameBackdropA" : "gameBackdropB");
    if (!url) {
      document.getElementById("gameBackdropA").style.opacity = "0";
      document.getElementById("gameBackdropB").style.opacity = "0";
      return;
    }
    const next = activeBackdrop === "A" ? "B" : "A";
    const nextElement = document.getElementById(next === "A" ? "gameBackdropA" : "gameBackdropB");
    const escaped = url.replace(/[\\"\n\r]/g, (ch) => `\\${ch}`);
    nextElement.style.backgroundImage = `linear-gradient(90deg, rgba(7,8,11,0.1), rgba(7,8,11,0.72)), url("${escaped}")`;
    nextElement.style.opacity = "0.2";
    front.style.opacity = "0";
    activeBackdrop = next;
  }

  function updateHero(game, media) {
    if (!game) {
      window.RadialBridge.stopVideo();
      return;
    }
    const image = media.HeroUrl || media.PosterUrl || media.CoverUrl || media.LocalHeroPath || "";
    const hasVideo = !!(media.VideoUrl || (media.VideoIds || []).length);
    heroFallback.textContent = image || hasVideo ? "" : "No game artwork available";
    heroFallback.style.display = image || hasVideo ? "none" : "grid";
    window.RadialBridge.updateHero({
      title: game.Name || "Game",
      genre: media.Genre || "",
      desc: media.Description || "",
      posterUrl: toMediaUrl(media.PosterUrl || media.HeroUrl || media.CoverUrl || media.LocalHeroPath || ""),
      logoUrl: toMediaUrl(media.LogoUrl || media.LocalLogoPath || ""),
      videoUrl: media.VideoUrl || "",
      videoType: media.VideoType || "",
      videoIds: media.VideoIds || [],
      source: media.Source || "",
    });
  }

  function requestMedia(game, force = false) {
    if (!game || !game.UniqueId) return;
    const key = `${game.UniqueId}:${force ? "rescan" : "load"}`;
    if (pendingMedia.has(key) || (!force && Object.hasOwn(mediaCache, game.UniqueId))) return;
    pendingMedia.add(key);
    const command = force ? "rescan_game_media" : "resolve_game_media";
    invoke(command, {
      uniqueId: game.UniqueId,
      name: game.RawName || game.Name || "",
      steamAppId: game.SteamAppId || "",
    }).then((media) => {
      const oldGenre = mediaFor(game).Genre || "";
      if (media) mediaCache[game.UniqueId] = media;
      if (media && oldGenre !== (media.Genre || "") && autoCollections.length) {
        refreshAutoCollections();
        return;
      }
      if (selectedDetailsGame()?.UniqueId === game.UniqueId) {
        renderWheel();
        renderDetails();
      }
    }).catch((error) => {
      if (selectedDetailsGame()?.UniqueId === game.UniqueId) {
        descEl.textContent = `Media lookup failed: ${String(error)}`;
      }
    }).finally(() => pendingMedia.delete(key));
  }

  function renderDetails() {
    const game = selectedDetailsGame();
    const totalPages = Math.max(1, Math.ceil(visibleGames.length / PAGE_SIZE));
    pageBtn.textContent = `Page ${page + 1}/${totalPages}`;
    if (!game) {
      document.getElementById("gameStats").hidden = true;
      titleEl.textContent = "No games discovered";
      metaEl.textContent = `${visibleGames.length} games`;
      descEl.textContent = "Install a game or use the discovery rescan to populate your library.";
      updateHero(null, {});
      setBackdrop("");
      return;
    }
    const media = mediaFor(game);
    const artKey = String(game.UniqueId || game.Name || "");
    if (!Object.hasOwn(localArtCache, artKey) && !pendingLocalArt.has(artKey)) {
      pendingLocalArt.add(artKey);
      invoke("get_local_game_art", { label: game.Name || "" })
        .then((path) => {
          localArtCache[artKey] = path || "";
          if (selectedDetailsGame()?.UniqueId === game.UniqueId) {
            renderWheel();
            renderDetails();
          }
        })
        .catch(() => { localArtCache[artKey] = ""; })
        .finally(() => pendingLocalArt.delete(artKey));
    }
    const localHeroPath = media.LocalHeroPath || localArtCache[artKey] || "";
    setBackdrop(media.HeroUrl || media.PosterUrl || media.CoverUrl || localHeroPath);
    metaEl.textContent = `${activeWheel.name || "Games"} · ${game.Source || "Local"} • ${visibleGames.length} games`;
    const titleWords = String(game.Name || "Game").trim().split(/\s+/);
    if (titleWords.length > 1) {
      const finalWord = titleWords.pop();
      titleEl.innerHTML = `${escapeHtml(titleWords.join(" "))} <span class="accent-word">${escapeHtml(finalWord)}</span>`;
    } else {
      titleEl.textContent = titleWords[0] || "Game";
    }
    const description = media.Description || game.Desc || media.Genre || game.Genre || "Resolving artwork and game details…";
    const playtime = formatPlaytime(game);
    descEl.textContent = playtime ? `${description} · ${playtime}` : description;
    const statsEl = document.getElementById("gameStats");
    const lastPlayed = lastPlayedTime(game);
    const stats = [];
    if (features.playtime_lastplayed && lastPlayed > 0) {
      const date = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(lastPlayed);
      stats.push(`<span class="game-stat">Last played <strong>${escapeHtml(date)}</strong></span>`);
    }
    statsEl.innerHTML = stats.join("");
    statsEl.hidden = stats.length === 0;
    updateHero(game, { ...media, LocalHeroPath: localHeroPath });
    applyAccent(themeOverride?.accent || uiTheme.accent || activeWheel.accent || "#F33156");
    if ((prefs.accentColors !== false || features.accent_per_game) && uiTheme.adaptive !== false && media.DominantColor) {
      const selectedId = game.UniqueId;
      invoke("get_accent_for_game", { candidateHex: media.DominantColor })
        .then((hex) => {
          if (selectedDetailsGame()?.UniqueId === selectedId) applyAccent(hex);
        })
        .catch(() => {});
    }
    requestMedia(game);
  }

  function renderWheel() {
    const list = currentPageGames();
    const centerMode = String(activeWheel.center || "close").toLowerCase();
    const centerHub = document.getElementById("centerHub");
    const centerTitle = centerMode === "gamble" ? "Random games" : centerMode === "back" ? "Back" : "Close";
    centerHub.title = centerTitle;
    centerHub.setAttribute("aria-label", centerTitle);
    centerHub.dataset.mode = centerMode;
    const centerIcons = {
      gamble: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><rect x="4" y="4" width="16" height="16" rx="4" stroke="var(--accent-bright)" stroke-width="2"/><circle cx="8" cy="8" r="1.3" fill="var(--accent-bright)"/><circle cx="16" cy="8" r="1.3" fill="var(--accent-bright)"/><circle cx="12" cy="12" r="1.3" fill="var(--accent-bright)"/><circle cx="8" cy="16" r="1.3" fill="var(--accent-bright)"/><circle cx="16" cy="16" r="1.3" fill="var(--accent-bright)"/></svg>',
      back: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m14.5 5-7 7 7 7M8 12h11" stroke="var(--accent-bright)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>',
      close: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18" stroke="var(--accent-bright)" stroke-width="2" stroke-linecap="round"/></svg>',
    };
    if (centerHub.dataset.iconMode !== centerMode) {
      centerHub.innerHTML = centerIcons[centerMode] || centerIcons.close;
      centerHub.dataset.iconMode = centerMode;
    }
    slicesEl.replaceChildren();
    wheelSvg.querySelectorAll("defs [data-slice-clip]").forEach((clip) => clip.remove());
    const count = Math.max(1, list.length);
    const step = 360 / count;
    const gap = count > 1 ? uiTheme._sliceGap || 2.5 : 0;
    for (let i = 0; i < list.length; i++) {
      const game = list[i];
      const a0 = i * step + gap / 2;
      const a1 = (i + 1) * step - gap / 2;
      const pathData = arcPath(210, 210, uiTheme._innerRadius || 62, 188, a0, a1);
      const group = document.createElementNS("http://www.w3.org/2000/svg", "g");
      group.setAttribute("class", `slice-group${i === selected ? " active" : ""}`);
      group.setAttribute("data-index", String(i));
      const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
      path.setAttribute("class", "slice-path");
      path.setAttribute("d", pathData);
      group.appendChild(path);

      let hasImage = false;
      if (prefs.slideArtwork !== false || features.images_per_slice) {
        const gameMedia = mediaFor(game);
        const localArt = gameMedia.LocalHeroPath || localArtCache[String(game.UniqueId || game.Name || "")] || "";
        const imageUrl = gameMedia.PosterUrl || gameMedia.HeroUrl || localArt;
        if (imageUrl) {
          const clipId = `slice-clip-${page}-${i}`;
          const clip = document.createElementNS("http://www.w3.org/2000/svg", "clipPath");
          clip.setAttribute("id", clipId);
          clip.setAttribute("data-slice-clip", "true");
          const clipPath = document.createElementNS("http://www.w3.org/2000/svg", "path");
          clipPath.setAttribute("d", pathData);
          clip.appendChild(clipPath);
          const defs = wheelSvg.querySelector("defs");
          defs.appendChild(clip);
          const image = document.createElementNS("http://www.w3.org/2000/svg", "image");
          image.setAttribute("href", toMediaUrl(imageUrl));
          image.setAttribute("x", "0");
          image.setAttribute("y", "0");
          image.setAttribute("width", "420");
          image.setAttribute("height", "420");
          image.setAttribute("preserveAspectRatio", "xMidYMid slice");
          image.setAttribute("clip-path", `url(#${clipId})`);
          image.setAttribute("class", "slice-image");
          group.insertBefore(image, path);
          group.classList.add("has-image");
          hasImage = true;
        }
      }
      if (!hasImage) group.classList.remove("has-image");

      const [x, y] = polar(210, 210, 128, (a0 + a1) / 2);
      const iconUrl = itemIcon(game);
      if (iconUrl) {
        const icon = document.createElementNS("http://www.w3.org/2000/svg", "image");
        icon.setAttribute("href", iconUrl);
        icon.setAttribute("x", (x - 12).toFixed(1));
        icon.setAttribute("y", (y - 18).toFixed(1));
        icon.setAttribute("width", "24");
        icon.setAttribute("height", "24");
        icon.setAttribute("preserveAspectRatio", "xMidYMid meet");
        icon.setAttribute("class", "slice-icon");
        group.appendChild(icon);
      } else {
        requestGameIcon(game);
      }
      const label = document.createElementNS("http://www.w3.org/2000/svg", "text");
      label.setAttribute("class", "slice-label");
      label.setAttribute("x", x.toFixed(1));
      label.setAttribute("y", (y + (iconUrl ? 21 : 0)).toFixed(1));
      label.setAttribute("font-size", String(11 * (uiTheme.fontScale || 1) * Math.sqrt(uiTheme._tileScale || 1)));
      label.textContent = (game.Name || "").slice(0, count > 6 ? 16 : 22);
      group.appendChild(label);
      const played = formatPlaytime(game);
      if (played) {
        const time = document.createElementNS("http://www.w3.org/2000/svg", "text");
        time.setAttribute("class", "slice-playtime");
        time.setAttribute("x", x.toFixed(1));
        time.setAttribute("y", (y + 15).toFixed(1));
        time.textContent = played.replace(" h played", "h");
        group.appendChild(time);
      }

      group.addEventListener("mouseenter", () => {
        if (lastHovered !== i) {
          lastHovered = i;
          selected = i;
          sfx(hoverSound);
          renderWheel();
          renderDetails();
        }
      });
      group.addEventListener("click", () => launchSelected());
      group.addEventListener("contextmenu", (event) => {
        event.preventDefault();
        selected = i;
        renderWheel();
        renderDetails();
        showItemMenu(game, event.clientX, event.clientY);
      });
      slicesEl.appendChild(group);
    }
    renderFranchisePopouts(list);
  }

  function gameIconPath(game) {
    return String(game?.IconPath || game?.iconPath || game?.Path || game?.LaunchTarget || game?.ExePath || "");
  }

  function itemIcon(game) {
    const path = gameIconPath(game);
    return path ? iconCache[path.toLowerCase()] || "" : "";
  }

  function requestGameIcon(game) {
    const path = gameIconPath(game);
    const key = path.toLowerCase();
    if (!path || Object.hasOwn(iconCache, key) || pendingIcons.has(key)) return;
    pendingIcons.add(key);
    invoke("get_game_icon", { path })
      .then((icon) => {
        iconCache[key] = icon || "";
        const onCurrentPage = currentPageGames().some((item) =>
          gameIconPath(item).toLowerCase() === key ||
          (Array.isArray(item.Franchise) && item.Franchise.some((child) => gameIconPath(child).toLowerCase() === key)));
        if (onCurrentPage) renderWheel();
      })
      .catch(() => { iconCache[key] = ""; })
      .finally(() => pendingIcons.delete(key));
  }

  function renderFranchisePopouts(list) {
    const parent = list[selected];
    if (!parent || !Array.isArray(parent.Franchise) || !parent.Franchise.length) return;
    const children = parent.Franchise
      .filter((child) => child && (child.LaunchTarget || child.Path || child.ExePath))
      .slice(0, 6);
    if (!children.length) return;
    const parentAngle = (selected + 0.5) * 360 / list.length;
    const spread = children.length > 1 ? Math.min(38, 8 + children.length * 5) : 0;
    children.forEach((child, childIndex) => {
      const offset = children.length > 1
        ? -spread / 2 + spread * childIndex / (children.length - 1)
        : 0;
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
        requestGameIcon(child);
      }
      const circle = document.createElementNS("http://www.w3.org/2000/svg", "circle");
      circle.setAttribute("r", "9");
      circle.setAttribute("class", hoveredFranchise?.parent === parent && hoveredFranchise.child === child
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
        if (hoveredFranchise?.child !== child) {
          hoveredFranchise = { parent, child };
          sfx(hoverSound);
          renderWheel();
          renderDetails();
        }
      });
      group.addEventListener("mouseleave", () => {
        if (hoveredFranchise?.child === child) {
          hoveredFranchise = null;
          renderWheel();
          renderDetails();
        }
      });
      group.addEventListener("click", () => launchGame(child));
      slicesEl.appendChild(group);
    });
  }

  function polar(cx, cy, radius, degrees) {
    const rad = ((degrees - 90) * Math.PI) / 180;
    return [cx + radius * Math.cos(rad), cy + radius * Math.sin(rad)];
  }

  function arcPath(cx, cy, inner, outer, start, end) {
    const [x1, y1] = polar(cx, cy, outer, start);
    const [x2, y2] = polar(cx, cy, outer, end);
    const [x3, y3] = polar(cx, cy, inner, end);
    const [x4, y4] = polar(cx, cy, inner, start);
    const large = end - start > 180 ? 1 : 0;
    return `M ${x1} ${y1} A ${outer} ${outer} 0 ${large} 1 ${x2} ${y2} L ${x3} ${y3} A ${inner} ${inner} 0 ${large} 0 ${x4} ${y4} Z`;
  }

  function isPinned(game) {
    const id = String(game?.UniqueId || game?.Name || "").toLowerCase();
    return pinnedIds.some((candidate) => String(candidate).toLowerCase() === id);
  }

  function lastPlayedTime(game) {
    const id = String(game?.UniqueId || game?.Name || "");
    const entry = Object.entries(playHistory).find(([key]) => key.toLowerCase() === id.toLowerCase())?.[1];
    const raw = entry?.lastLaunchedUtc || entry?.LastLaunchedUtc || "";
    const time = Date.parse(raw);
    return Number.isFinite(time) ? time : 0;
  }

  function playtimeMinutes(game) {
    const id = String(game?.UniqueId || game?.Name || "");
    const entry = Object.entries(playHistory).find(([key]) => key.toLowerCase() === id.toLowerCase())?.[1];
    const recorded = Number(entry?.minutes ?? entry?.Minutes) || 0;
    if (recorded > 0) return recorded;
    const normalize = (value) => String(value || "").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
    const name = normalize(game?.RawName || game?.Name);
    const match = Object.entries(importedPlaytime).find(([key]) => {
      const candidate = normalize(key);
      return candidate && name && (candidate === name || candidate.includes(name) || name.includes(candidate));
    });
    return Number(match?.[1]) || 0;
  }

  function formatPlaytime(game) {
    const minutes = playtimeMinutes(game);
    if (minutes <= 0) return "";
    const hours = minutes / 60;
    return `${hours >= 10 ? hours.toFixed(0) : hours.toFixed(1)} h played`;
  }

  function sortGameList(items, chronological = sortChronological) {
    const out = [...items];
    if (chronological) {
      out.sort((a, b) => {
        const da = new Date(a.Date || a.ReleaseDate || mediaFor(a).ReleaseDate || mediaFor(a).Date || "").getTime();
        const db = new Date(b.Date || b.ReleaseDate || mediaFor(b).ReleaseDate || mediaFor(b).Date || "").getTime();
        if (Number.isFinite(da) && Number.isFinite(db)) return da - db;
        if (Number.isFinite(da)) return -1;
        if (Number.isFinite(db)) return 1;
        return a.Name.localeCompare(b.Name);
      });
    } else {
      out.sort((a, b) => Number(isPinned(b)) - Number(isPinned(a)) ||
        lastPlayedTime(b) - lastPlayedTime(a) ||
        String(a.Name || "").localeCompare(String(b.Name || "")));
    }
    return out;
  }

  function sortedGames() {
    return sortGameList(wheelItems);
  }

  function buildAutoCollections(items) {
    const collections = [];
    if (!items?.length) return collections;
    collections.push({ name: "All Games", items: sortGameList(items, false) });
    const favorites = items.filter(isPinned);
    if (favorites.length) collections.push({ name: "Favorites", items: sortGameList(favorites, false) });
    const recent = items.filter((game) => lastPlayedTime(game) > 0)
      .sort((a, b) => lastPlayedTime(b) - lastPlayedTime(a)).slice(0, 16);
    if (recent.length) collections.push({ name: "Recent", items: recent });

    const sourceGroups = new Map();
    for (const game of items) {
      const raw = String(game.Source || "").trim();
      if (!raw) continue;
      const source = /^folderscan$/i.test(raw) ? "Local" : raw;
      const key = source.toLowerCase();
      if (!sourceGroups.has(key)) sourceGroups.set(key, { name: source, items: [] });
      sourceGroups.get(key).items.push(game);
    }
    [...sourceGroups.values()]
      .sort((a, b) => b.items.length - a.items.length || a.name.localeCompare(b.name))
      .forEach((group) => collections.push({ ...group, items: sortGameList(group.items, false) }));

    const genres = new Map();
    for (const game of items) {
      const raw = game.Genre || mediaFor(game).Genre || "";
      const seen = new Set();
      for (const token of String(raw).split(/[\/;,]+/)) {
        let genre = token.trim();
        if (/\(RPG\)/i.test(genre)) genre = "RPG";
        else if (genre.indexOf("(") > 0) genre = genre.slice(0, genre.indexOf("(")).trim();
        const key = genre.toLowerCase();
        if (!key || seen.has(key)) continue;
        seen.add(key);
        if (!genres.has(key)) genres.set(key, { name: genre, items: [] });
        genres.get(key).items.push(game);
      }
    }
    [...genres.values()]
      .filter((group) => group.items.length >= 3)
      .sort((a, b) => b.items.length - a.items.length || a.name.localeCompare(b.name))
      .forEach((group) => collections.push({ ...group, items: sortGameList(group.items, false) }));
    return collections;
  }

  function applyAutoCollection(index) {
    if (!autoCollections.length) return;
    collectionCursor = (index + autoCollections.length) % autoCollections.length;
    const collection = autoCollections[collectionCursor];
    activeWheel = { ...collectionBase, name: collection.name, items: collection.items };
    wheelItems = collection.items;
    visibleGames = sortGameList(collection.items);
    applyWheelStyle(activeWheel);
    setPage(0);
  }

  function refreshAutoCollections(preserveName = true) {
    const name = preserveName ? autoCollections[collectionCursor]?.name : "All Games";
    autoCollections = buildAutoCollections(collectionBase.items || []);
    const nextIndex = Math.max(0, autoCollections.findIndex((collection) => collection.name === name));
    if (autoCollections.length) {
      applyAutoCollection(nextIndex);
    } else {
      activeWheel = collectionBase;
      wheelItems = activeWheel.items || games;
      visibleGames = sortGameList(wheelItems);
      applyWheelStyle(activeWheel);
      setPage(0);
    }
  }

  function rememberWheel() {
    wheelHistory.push({ activeWheel, collectionBase, wheelItems, autoCollections, collectionCursor, sortChronological });
  }

  function setPage(next) {
    const pages = Math.max(1, Math.ceil(visibleGames.length / PAGE_SIZE));
    page = (next + pages) % pages;
    selected = 0;
    hoveredFranchise = null;
    lastHovered = -1;
    renderWheel();
    renderDetails();
    setupMascot();
  }

  async function launchSelected() {
    const game = currentPageGames()[selected];
    if (!game) return;
    if (game.Wheel) {
      try {
        await openSubWheel(game.Wheel);
      } catch (error) {
        descEl.textContent = `Could not open ${game.Wheel}: ${String(error)}`;
      }
      return;
    }
    await launchGame(game);
  }

  async function launchGame(game) {
    if (!game) return;
    sfx("launch");
    sfx("bye");
    window.RadialBridge.stopVideo();
    const button = document.getElementById("playBtn");
    button.textContent = "Launching…";
    try {
      await invoke("launch_game", {
        launchTarget: game.LaunchTarget || "",
        launchArgs: game.LaunchArgs || "",
        exePath: game.ExePath || "",
        workingDir: game.InstallDir || "",
        name: game.Name || "Game",
        uniqueId: game.UniqueId || "",
        steamAppId: game.SteamAppId || "",
      });
      setTimeout(() => invoke("window_control", { action: "close" }).catch(() => {}), 130);
    } catch (error) {
      descEl.textContent = `Could not launch ${game.Name}: ${String(error)}`;
      button.textContent = "▶ Play";
    }
  }

  function nextPage(direction = 1) {
    sfx("click");
    setPage(page + direction);
  }

  function stepSelection(delta) {
    const length = currentPageGames().length;
    if (!length) return;
    selected = (selected + delta + length) % length;
    lastHovered = selected;
    sfx(hoverSound);
    renderWheel();
    renderDetails();
  }

  function animateWheel(target, durationSeconds) {
    const list = currentPageGames();
    if (list.length <= 1) {
      selected = target;
      renderWheel();
      renderDetails();
      return Promise.resolve();
    }
    const step = 360 / list.length;
    const degrees = 360 * 4 - (target + 0.5) * step;
    const speed = Math.min(3, Math.max(0.4, Number(uiTheme.animSpeed) || 1));
    const duration = matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : Math.max(0.5, durationSeconds / speed);
    wheelSvg.style.transition = "none";
    wheelSvg.style.transform = "rotate(0deg)";
    void wheelSvg.offsetWidth;
    wheelSvg.style.transition = `transform ${duration}s cubic-bezier(.12,.72,.18,1)`;
    wheelSvg.style.transform = `rotate(${degrees}deg)`;
    const tick = setInterval(() => sfx("hover"), 120);
    return new Promise((resolve) => setTimeout(() => {
      clearInterval(tick);
      wheelSvg.style.transition = "none";
      wheelSvg.style.transform = "rotate(0deg)";
      selected = target;
      lastHovered = target;
      renderWheel();
      renderDetails();
      resolve();
    }, duration * 1000 + 30));
  }

  async function surpriseMe() {
    const list = currentPageGames();
    if (!prefs.spinEnabled || list.length <= 1) return;
    sfx("dice");
    sfx("surprise");
    const target = Math.floor(Math.random() * list.length);
    const plan = await invoke("spin_wheel", { sliceCount: list.length, targetSlice: target, mascotReady })
      .catch(() => ({ targetSlice: target, totalDurationSeconds: 3.2 }));
    const runWheel = () => animateWheel(plan.targetSlice, plan.totalDurationSeconds || 3.2);
    if (!mascotReady || !prefs.mascotAnimationEnabled) {
      await runWheel();
      return;
    }

    let spinPromise = null;
    let started = false;
    spinImpactHandler = () => {
      if (!started) {
        started = true;
        spinPromise = runWheel();
      }
    };
    const startAfterPush = async () => {
      await mascotStep("enter");
      await mascotStep("reach");
      await mascotStep("push");
      if (!started) spinImpactHandler();
      await mascotStep("walkAway");
      if (spinPromise) await spinPromise;
      await mascotStep("react");
      await mascotStep("exit");
    };
    try {
      await startAfterPush();
    } catch {
      if (!started) await runWheel();
    } finally {
      spinImpactHandler = null;
      if (!started) await runWheel();
    }
  }

  function openSettingsModal() {
    modalMode = "settings";
    document.getElementById("modalTitle").textContent = "Launcher Settings";
    document.getElementById("modalBody").innerHTML = `
      <div class="settings-section">Audio and Mascot</div>
      <label class="settings-row">Sound effects <input type="checkbox" id="optSound" ${prefs.soundsEnabled ? "checked" : ""}></label>
      <label class="settings-row">Sound volume <input type="range" id="optVolume" min="0" max="1" step="0.05" value="${prefs.soundVolume ?? 0.7}"></label>
      <label class="settings-row">Hover sound <select id="optHover" style="background:#191d26;color:#fff;padding:5px;border-radius:6px;">
        <option value="hover" ${hoverSound === "hover" ? "selected" : ""}>Default Hover</option>
        <option value="hover_1" ${hoverSound === "hover_1" ? "selected" : ""}>Soft Tick</option>
        <option value="hover_2" ${hoverSound === "hover_2" ? "selected" : ""}>Glass Chime</option>
        <option value="hover_3" ${hoverSound === "hover_3" ? "selected" : ""}>Star Whoosh</option>
        <option value="hover_4" ${hoverSound === "hover_4" ? "selected" : ""}>Deep Pulse</option>
      </select></label>
      <button class="sec-btn" type="button" data-test-sound>Test hover sound</button>
      <label class="settings-row">Robot animation <input type="checkbox" id="optMascot" ${prefs.mascotAnimationEnabled ? "checked" : ""}></label>
      <label class="settings-row">Robot voice easter eggs <input type="checkbox" id="optEaster" ${prefs.mascotEasterEggVoice ? "checked" : ""}></label>
      <div class="settings-section">Launcher</div>
      <label class="settings-row">Spin animation <input type="checkbox" id="optSpin" ${prefs.spinEnabled ? "checked" : ""}></label>
      <label class="settings-row">Dynamic accent colors <input type="checkbox" id="optAccent" ${prefs.accentColors !== false ? "checked" : ""}></label>
      <label class="settings-row">Artwork on wheel slices <input type="checkbox" id="optArtwork" ${prefs.slideArtwork !== false ? "checked" : ""}></label>
      <label class="settings-row">Game Guard notifications <input type="checkbox" id="optGuard" ${prefs.gameGuardEnabled ? "checked" : ""}></label>
      <label class="settings-row">Media Proxy URL <input type="text" id="optProxy" value="${escapeHtml(prefs.mediaProxyUrl || "")}" placeholder="https://…"></label>
      <div class="settings-section">Media Provider Credentials</div>
      <p class="settings-note">Saved keys stay encrypted with Windows DPAPI. Leave blank to keep saved values. IGDB: ${mediaCredentialStatus.igdbCredentialsConfigured ? "configured" : "not configured"}; SteamGridDB: ${mediaCredentialStatus.steamGridDbKeyConfigured ? "configured" : "not configured"}.</p>
      <label class="settings-row">IGDB Client ID <input type="text" id="optIgdbId" autocomplete="off"></label>
      <label class="settings-row">New IGDB Client Secret <input type="password" id="optIgdbSecret" autocomplete="new-password"></label>
      <label class="settings-row">New SteamGridDB API Key <input type="password" id="optSgdbKey" autocomplete="new-password"></label>
      <label class="settings-row">Clear saved IGDB credentials <input type="checkbox" id="clearIgdb"></label>
      <label class="settings-row">Clear saved SteamGridDB key <input type="checkbox" id="clearSgdb"></label>
      <button class="sec-btn" type="button" data-test-connections>Test IGDB and SteamGridDB keys</button>
      <p class="settings-note" id="providerTestStatus" aria-live="polite"></p>
      <div class="settings-section">Optional Rust Features</div>
      ${featureCheck("accent_per_game", "Per-game accent color")}
      ${featureCheck("playtime_lastplayed", "Record launch history")}
      ${featureCheck("pin_collections", "Keep pinned games at the top")}
      ${featureCheck("images_per_slice", "Artwork on wheel slices")}
      ${featureCheck("hotkey_search", "Keyboard game search (/)")}
      ${featureCheck("tray_single_instance", "Single running launcher instance (restart required)")}
      ${featureCheck("welcome_first_run", "Show first-run welcome")}
      ${featureCheck("xinput", "Xbox controller input")}
      ${featureCheck("themes_json", "Load themes.json overrides")}
      ${featureCheck("cinematic_mode", "Dim launcher chrome")}
      ${featureCheck("settings_export_import", "Settings export and import")}
      ${featureCheck("mascot_poke", "Robot poke effect")}
      ${featureCheck("mascot_jetpack", "Robot jetpack particles")}
      ${featureCheck("mascot_steam_vapor", "Robot steam particles")}
      ${features.settings_export_import ? `<div class="settings-row"><button class="sec-btn" data-settings-action="export">Export settings</button><button class="sec-btn" data-settings-action="import">Import settings</button></div>` : ""}`;
    modalOverlay.style.display = "grid";
  }

  function featureCheck(key, label) {
    return `<label class="settings-row">${label}<input type="checkbox" data-feature="${key}" ${features[key] ? "checked" : ""}></label>`;
  }

  function openFixMatchModal(game) {
    if (!game) return;
    modalMode = "fix";
    document.getElementById("modalTitle").textContent = `Fix Match — ${game.Name}`;
    document.getElementById("modalBody").innerHTML = `
      <div class="settings-row">
        <select id="fixProvider" aria-label="Media provider">
          <option value="steam">Steam</option><option value="igdb">IGDB</option><option value="steamgriddb">SteamGridDB</option>
        </select>
        <input id="fixSearch" type="text" value="${escapeHtml(game.Name)}" aria-label="Search game match">
        <button class="sec-btn" type="button" data-fix-search>Search</button>
      </div>
      <div id="fixResults" style="display:flex;flex-direction:column;gap:5px;max-height:180px;overflow:auto;"></div>
      <label>Display name<input id="fixTitle" type="text" value="${escapeHtml(game.Name)}"></label>
      <label>Selected match ID<input id="fixMatchId" type="text" inputmode="numeric" value="${escapeHtml(game.SteamAppId || "")}" placeholder="Choose a search result or enter an ID"></label>
      <p style="color:var(--text-muted)">Steam App ID 480 is blocked. IGDB and SteamGridDB searches need saved credentials. Matches are shared with the C# launcher.</p>`;
    modalOverlay.style.display = "grid";
  }

  function closeModal() {
    modalOverlay.style.display = "none";
    modalMode = null;
  }

  async function saveModal() {
    try {
      if (modalMode === "settings") {
        const nextPrefs = {
          soundsEnabled: document.getElementById("optSound").checked,
          soundVolume: Number(document.getElementById("optVolume").value),
          mascotAnimationEnabled: document.getElementById("optMascot").checked,
          mascotEasterEggVoice: document.getElementById("optEaster").checked,
          spinEnabled: document.getElementById("optSpin").checked,
          accentColors: document.getElementById("optAccent").checked,
          slideArtwork: document.getElementById("optArtwork").checked,
          gameGuardEnabled: document.getElementById("optGuard").checked,
          mediaProxyUrl: document.getElementById("optProxy").value.trim(),
        };
        const nextFeatures = { ...features };
        document.querySelectorAll("[data-feature]").forEach((input) => {
          nextFeatures[input.dataset.feature] = input.checked;
        });
        const credentialInput = {
          igdbClientId: document.getElementById("optIgdbId").value.trim(),
          igdbClientSecret: document.getElementById("optIgdbSecret").value.trim(),
          steamGridDbApiKey: document.getElementById("optSgdbKey").value.trim(),
          clearIgdb: document.getElementById("clearIgdb").checked,
          clearSgdb: document.getElementById("clearSgdb").checked,
        };
        if (Object.values(credentialInput).some((value) => value)) {
          await invoke("set_media_credentials", credentialInput);
          mediaCredentialStatus = await invoke("get_media_credential_status", {});
        }
        await invoke("set_launcher_settings", { settings: nextPrefs });
        await invoke("set_features", { features: nextFeatures });
        const wasMascotEnabled = !!prefs.mascotAnimationEnabled;
        if (wasMascotEnabled && !nextPrefs.mascotAnimationEnabled && mascotFrame.contentWindow) {
          mascotFrame.contentWindow.postMessage({ type: "mascot.abort", params: {} }, location.origin);
          resolvePendingMascotSteps(false);
          mascotIntroStarted = false;
        }
        prefs = nextPrefs;
        features = nextFeatures;
        themeOverride = features.themes_json
          ? await invoke("get_theme_override", {}).catch(() => null)
          : null;
        if (themeOverride?.font_family) document.body.style.fontFamily = themeOverride.font_family;
        else document.body.style.fontFamily = `${uiTheme.fontFamily || "Segoe UI"}, system-ui, sans-serif`;
        hoverSound = document.getElementById("optHover").value;
        localStorage.setItem("radial-hover-sound", hoverSound);
        mascotFrame.style.display = prefs.mascotAnimationEnabled ? "block" : "none";
        document.body.classList.toggle("cinematic-mode", features.cinematic_mode);
        applyWheelStyle(activeWheel);
        renderWheel();
        renderDetails();
        setupMascot();
        if (!wasMascotEnabled && prefs.mascotAnimationEnabled) {
          mascotIntroStarted = false;
          startMascotIntro();
        }
      } else if (modalMode === "fix") {
        const game = currentPageGames()[selected];
        const title = document.getElementById("fixTitle").value.trim();
        const provider = document.getElementById("fixProvider").value;
        const matchId = document.getElementById("fixMatchId").value.trim();
        if (game && title) {
          await invoke("save_game_override", { uniqueId: game.UniqueId, title, provider, matchId });
          game.Name = title;
          if (provider === "steam") game.SteamAppId = matchId;
          delete mediaCache[game.UniqueId];
          renderWheel();
          renderDetails();
        }
      }
      sfx("click");
      closeModal();
    } catch (error) {
      document.getElementById("modalTitle").textContent = `Could not save: ${String(error)}`;
    }
  }

  function showItemMenu(game, x, y) {
    const pinned = pinnedIds.some((id) => id.toLowerCase() === game.UniqueId.toLowerCase());
    menuEl.replaceChildren();
    const actions = [
      [pinned ? "Unpin from Top" : "Pin to Top", async () => {
        const state = await invoke("toggle_pin", { uniqueId: game.UniqueId });
        pinnedIds = await invoke("get_pinned_ids", {});
        game._pinned = state;
        if (autoCollections.length) refreshAutoCollections();
        else {
          visibleGames = sortedGames();
          setPage(page);
        }
      }],
      ["Rescan Media", async () => {
        delete mediaCache[game.UniqueId];
        descEl.textContent = "Refreshing artwork and details…";
        await requestMedia(game, true);
      }],
      ["Fix Match…", () => openFixMatchModal(game)],
      ["Open File Location", () => invoke("open_game_location", {
        launchTarget: game.LaunchTarget || "", exePath: game.ExePath || "",
      })],
      ["Hide Game", async () => {
        await invoke("hide_game", { uniqueId: game.UniqueId });
        const index = games.findIndex((entry) => entry.UniqueId === game.UniqueId);
        if (index >= 0) games.splice(index, 1);
        if (activeWheel.isLibraryHub) {
          collectionBase.items = games;
          refreshAutoCollections();
        } else {
          wheelItems = wheelItems.filter((entry) => entry.UniqueId !== game.UniqueId);
          visibleGames = sortedGames();
          setPage(0);
        }
      }],
      ["Settings…", openSettingsModal],
    ];
    for (const [label, action] of actions) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.addEventListener("click", async () => {
        menuEl.style.display = "none";
        try { await action(); } catch (error) { descEl.textContent = String(error); }
      });
      menuEl.appendChild(button);
    }
    menuEl.style.display = "block";
    const rect = menuEl.getBoundingClientRect();
    menuEl.style.left = `${Math.min(x, innerWidth - rect.width - 8)}px`;
    menuEl.style.top = `${Math.min(y, innerHeight - rect.height - 8)}px`;
  }

  function randomAccent() {
    const hue = Math.floor(Math.random() * 360);
    const chroma = 0.72 * 0.95;
    const x = chroma * (1 - Math.abs((hue / 60) % 2 - 1));
    const [r, g, b] = hue < 60 ? [chroma, x, 0]
      : hue < 120 ? [x, chroma, 0]
        : hue < 180 ? [0, chroma, x]
          : hue < 240 ? [0, x, chroma]
            : hue < 300 ? [x, 0, chroma] : [chroma, 0, x];
    const match = `#${[r, g, b].map((value) => Math.round((value + 0.266) * 255).toString(16).padStart(2, "0")).join("")}`;
    return match;
  }

  function openGamble() {
    const pool = [...games, ...(collectionBase.items || []), ...wheelItems]
      .filter((game) => game && !game.Wheel && (game.LaunchTarget || game.ExePath))
      .filter((game, index, all) => all.findIndex((item) =>
        String(item.UniqueId || item.Name).toLowerCase() === String(game.UniqueId || game.Name).toLowerCase()) === index);
    if (!pool.length) {
      descEl.textContent = "No launchable games are available for a random wheel.";
      return;
    }
    const bag = [...pool];
    const picks = [];
    while (picks.length < 6 && bag.length) {
      picks.push(bag.splice(Math.floor(Math.random() * bag.length), 1)[0]);
    }
    sfx("dice");
    enterSyntheticWheel("Random", picks, {
      theme: activeWheel.theme || "glass",
      accent: randomAccent(),
    });
  }

  function openTimeline() {
    const game = currentPageGames()[selected];
    if (!game) return;
    const media = mediaFor(game);
    const franchise = game.Franchise || media.Franchise || [];
    const children = Array.isArray(franchise) ? franchise : [];
    const entries = [game, ...children].map((entry, index) => {
      const date = entry.Date || entry.ReleaseDate || "";
      const rawName = entry.Name || entry.Label || "Game";
      const parsed = Date.parse(date);
      const prefix = date && Number.isFinite(parsed) ? `${new Date(parsed).getFullYear()} · ` : "";
      const target = entry.LaunchTarget || entry.Path || entry.ExePath || "";
      return {
        ...entry,
        Name: `${prefix}${rawName}`,
        RawName: entry.RawName || rawName,
        UniqueId: entry.UniqueId || `${game.UniqueId || rawName}:timeline:${index}`,
        Source: entry.Source || game.Source || "Manual",
        LaunchTarget: target,
        LaunchArgs: entry.LaunchArgs || entry.Args || "",
        ExePath: entry.ExePath || target,
        InstallDir: entry.InstallDir || entry.WorkingDir || "",
        SteamAppId: entry.SteamAppId || "",
        _sortDate: Number.isFinite(parsed) ? parsed : Number.POSITIVE_INFINITY,
      };
    }).sort((a, b) => a._sortDate - b._sortDate);
    if (entries.length === 1 && !Number.isFinite(entries[0]._sortDate)) {
      descEl.textContent = "This title has no franchise or release-date metadata yet.";
      return;
    }
    enterSyntheticWheel(`Timeline · ${game.Name}`, entries);
  }

  async function openWrapped() {
    const [history, playtime] = await Promise.all([
      invoke("get_play_history", {}),
      invoke("get_imported_playtime", {}),
    ]);
    playHistory = history || {};
    importedPlaytime = playtime || importedPlaytime;
    const allGames = [...games, ...(collectionBase.items || []), ...wheelItems]
      .filter((game, index, all) => all.findIndex((item) =>
        String(item.UniqueId || item.Name).toLowerCase() === String(game.UniqueId || game.Name).toLowerCase()) === index);
    const normalize = (value) => String(value || "").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
    const byName = new Map(allGames.map((game) => [normalize(game.RawName || game.Name), game]));
    const steamRows = Object.entries(importedPlaytime)
      .map(([name, minutes]) => {
        const key = normalize(name);
        const game = byName.get(key) || allGames.find((item) => {
          const candidate = normalize(item.RawName || item.Name);
          return candidate && (candidate.includes(key) || key.includes(candidate));
        });
        return { name, minutes: Number(minutes) || 0, game };
      })
      .filter((entry) => entry.minutes > 0 && entry.game)
      .sort((a, b) => b.minutes - a.minutes)
      .slice(0, 12);
    const launchRows = Object.entries(playHistory)
      .map(([id, entry]) => {
        const game = allGames.find((item) => item.UniqueId?.toLowerCase() === id.toLowerCase());
        return { game, name: game?.Name || entry.uniqueId || id, count: Number(entry.launchCount) || 0 };
      })
      .filter((entry) => entry.count > 0 && entry.game)
      .sort((a, b) => b.count - a.count)
      .slice(0, 12);
    const entries = steamRows.length
      ? steamRows.map((entry) => ({
          ...entry.game,
          Name: `${(entry.minutes / 60).toFixed(entry.minutes >= 600 ? 0 : 1)} h · ${entry.game.Name}`,
          WrappedMinutes: entry.minutes,
        }))
      : launchRows.map((entry) => ({ ...entry.game, Name: `${entry.count} launches · ${entry.game.Name}` }));
    if (!entries.length) {
      descEl.textContent = "No playtime recorded yet. Playtime comes from Game Groups/_playtime.json; launches from this Rust app are shown when available.";
      return;
    }
    enterSyntheticWheel("Gaming Wrapped", entries);
  }

  function enterSyntheticWheel(name, items, style = {}) {
    if (!items.length) return;
    rememberWheel();
    sortChronological = false;
    activeWheel = { ...collectionBase, name, center: "back", items, ...style, synthetic: true };
    autoCollections = [];
    collectionCursor = 0;
    wheelItems = items;
    applyWheelStyle(activeWheel);
    visibleGames = [...items];
    setPage(0);
    titleEl.textContent = name;
    sfx("open");
  }

  async function rescanLibrary() {
    const button = document.getElementById("rescanBtn");
    button.disabled = true;
    button.textContent = "Scanning…";
    try {
      const found = await invoke("discover_games", {});
      games.splice(0, games.length, ...(found || []));
      if (collectionBase.isLibraryHub || activeWheel.isLibraryHub) {
        collectionBase = { ...collectionBase, items: games, isLibraryHub: true };
        activeWheel = collectionBase;
        wheelItems = games;
        refreshAutoCollections(false);
      } else {
        visibleGames = sortedGames();
        page = 0;
        selected = 0;
        renderWheel();
        renderDetails();
        setupMascot();
      }
    } catch (error) {
      descEl.textContent = `Library scan failed: ${String(error)}`;
    } finally {
      button.disabled = false;
      button.textContent = "↻ Rescan";
    }
  }

  async function toggleSort() {
    sortChronological = !sortChronological;
    visibleGames = sortedGames();
    setPage(0);
    descEl.textContent = sortChronological ? "Sorted by release date." : "Sorted alphabetically.";
  }

  async function openSubWheel(name) {
    const next = await invoke("load_sub_wheel", { name, source: activeWheel.source || "" });
    if (!next?.items?.length) throw new Error("The wheel has no launchable items.");
    rememberWheel();
    sortChronological = false;
    activeWheel = next;
    collectionBase = next;
    autoCollections = [];
    collectionCursor = 0;
    wheelItems = next.items;
    visibleGames = sortedGames();
    applyWheelStyle(activeWheel);
    setPage(0);
    titleEl.textContent = activeWheel.name || name;
    sfx("open");
  }

  async function cycleCollection(delta) {
    if (autoCollections.length > 1) {
      applyAutoCollection(collectionCursor + delta);
      sfx("click");
      return;
    }
    const collections = wheelItems.filter((game) => game.Wheel);
    if (collections.length < 2) return;
    collectionCursor = (collectionCursor + delta + collections.length) % collections.length;
    await openSubWheel(collections[collectionCursor].Wheel);
  }

  function goBackWheel() {
    if (!wheelHistory.length) return false;
    const previous = wheelHistory.pop();
    activeWheel = previous.activeWheel;
    collectionBase = previous.collectionBase;
    wheelItems = previous.wheelItems || activeWheel.items || games;
    autoCollections = previous.autoCollections || [];
    collectionCursor = previous.collectionCursor || 0;
    sortChronological = !!previous.sortChronological;
    visibleGames = sortedGames();
    applyWheelStyle(activeWheel);
    setPage(0);
    titleEl.textContent = activeWheel.name || "Games";
    return true;
  }

  async function openTab(tab) {
    sfx("click");
    currentTab = tab;
    document.querySelectorAll(".nav-tab").forEach((button) => {
      const active = button.dataset.tab === tab;
      button.classList.toggle("active", active);
      button.setAttribute("aria-selected", String(active));
    });
    const panel = tab !== "launcher";
    document.getElementById("tab-launcher").style.display = panel ? "none" : "block";
    document.getElementById("tab-panel").style.display = panel ? "block" : "none";
    if (!panel) return;
    await refreshGuardPanel();
  }

  async function refreshGuardPanel() {
    const tab = currentTab;
    if (!["guard", "dryrun", "telemetry"].includes(tab)) return;
    const out = document.getElementById("panelOutput");
    const structured = document.getElementById("panelStructured");
    const summary = document.getElementById("panelSummary");
    const profileSelect = document.getElementById("dryRunProfile");
    const stopBtn = document.getElementById("guardStopBtn");
    const interactive = !!features.guard_controls;
    const titles = { guard: "Guard Settings", dryrun: "Dry-Run Dialog", telemetry: "Telemetry" };
    const subtitles = {
      guard: "Current protection state reported by the Radial Guard agent.",
      dryrun: "Preview the changes a Guard profile would apply before enabling it.",
      telemetry: "Live network measurements for processes observed by Radial Guard."
    };
    document.getElementById("panelTitle").textContent = titles[tab];
    document.getElementById("panelEyebrow").textContent = tab === "guard" ? "PROTECTION" : tab === "dryrun" ? "SAFE PREVIEW" : "LIVE METRICS";
    document.getElementById("panelSub").textContent = subtitles[tab];
    profileSelect.hidden = !(tab === "dryrun" || (interactive && tab === "guard"));
    stopBtn.hidden = true;
    structured.hidden = !interactive;
    out.hidden = interactive;
    out.textContent = "Querying Radial Guard…";
    summary.textContent = "Connecting to Guard…";
    try {
      if (interactive && tab === "guard") {
        const savedProfile = await invoke("get_guard_profile", {});
        if (savedProfile) profileSelect.value = savedProfile;
      }
      const cmd = tab === "guard" ? "guard_status" : tab === "dryrun" ? "guard_dry_run" : "guard_metrics";
      const args = tab === "dryrun" ? { profile: profileSelect.value || "balanced" } : {};
      const response = await invoke(cmd, args);
      out.textContent = JSON.stringify(response, null, 2);
      if (tab === "guard" && response?.type === "Status") {
        const active = !!response.active;
        summary.textContent = active
          ? `Protection active · ${response.profile || "profile unavailable"}${response.game_exe ? ` · ${response.game_exe}` : ""}`
          : "Guard is ready. No active protection session.";
        document.getElementById("guardText").textContent = active ? "Guard active" : "Guard ready";
        document.getElementById("guardDot").classList.remove("guard-offline");
        if (interactive) {
          stopBtn.hidden = !active;
          structured.innerHTML = renderGuardStatusHtml(response);
        }
      } else if (tab === "dryrun" && response?.type === "DryRunReport") {
        const changes = response.would_touch || [];
        const skipped = response.skipped || [];
        summary.textContent = `${changes.length} planned change${changes.length === 1 ? "" : "s"} · ${skipped.length} protected or skipped · ${response.warnings?.length || 0} warning${response.warnings?.length === 1 ? "" : "s"}`;
        if (interactive) structured.innerHTML = renderGuardDryRunHtml(response);
      } else if (tab === "telemetry" && response?.type === "Metrics") {
        const rows = response.per_process_bps || [];
        summary.textContent = `${rows.length} process${rows.length === 1 ? "" : "es"} measured${response.ping_ms == null ? "" : ` · ${Number(response.ping_ms).toFixed(0)} ms ping`}`;
        if (interactive) structured.innerHTML = renderGuardTelemetryHtml(response);
      } else if (response?.type === "Error") {
        summary.textContent = `${response.code || "Guard error"}: ${response.msg || "The request was rejected."}`;
        document.getElementById("guardText").textContent = "Guard attention";
        document.getElementById("guardDot").classList.add("guard-offline");
        if (interactive) structured.innerHTML = `<p class="guard-warn">${escapeHtml(summary.textContent)}</p>`;
      } else {
        summary.textContent = "Guard response received.";
        if (interactive) structured.innerHTML = "";
      }
    } catch (error) {
      out.textContent = `guard-agent not running (${String(error)})`;
      summary.textContent = "Radial Guard agent is not connected. Start the agent, then refresh this panel.";
      document.getElementById("guardText").textContent = "Guard offline";
      document.getElementById("guardDot").classList.add("guard-offline");
      if (interactive) structured.innerHTML = `<p class="guard-warn">${escapeHtml(out.textContent)}</p>`;
    }
  }

  function renderGuardStatusHtml(s) {
    const list = (title, items) => items?.length
      ? `<h4>${escapeHtml(title)}</h4><ul>${items.map((x) => `<li>${escapeHtml(x)}</li>`).join("")}</ul>` : "";
    return `<div class="guard-grid">
      <div><strong>State:</strong> ${s.active ? "Active" : "Idle"}</div>
      <div><strong>Profile:</strong> ${escapeHtml(s.profile || "—")}</div>
      <div><strong>Game:</strong> ${escapeHtml(s.game_exe || "—")}</div>
      <div><strong>Rollback Pending:</strong> ${s.rollback_pending ? "Yes (use guard-cli recover)" : "No"}</div>
    </div>${list("Applied Changes", s.changes)}${list("Warnings", s.warnings)}`;
  }

  function renderGuardDryRunHtml(r) {
    const list = (title, items) => `<h4>${escapeHtml(title)} (${items?.length || 0})</h4>` +
      (items?.length ? `<ul>${items.map((x) => `<li>${escapeHtml(x)}</li>`).join("")}</ul>` : "<p>None</p>");
    return list("Would Touch", r.would_touch) + list("Skipped / Protected", r.skipped) + list("Warnings", r.warnings);
  }

  function renderGuardTelemetryHtml(m) {
    const diag = m.diagnosis ? `<p><strong>Diagnosis:</strong> ${escapeHtml(m.diagnosis)}</p>` : "";
    const sugg = m.suggestion ? `<p><strong>Suggestion:</strong> ${escapeHtml(m.suggestion)}</p>` : "";
    const rows = (m.per_process_bps || []).slice(0, 12).map((p) =>
      `<tr><td>${escapeHtml(p.exe)}</td><td>${p.pid}</td><td>${(p.rx_bps / 1000).toFixed(1)} kbps</td><td>${(p.tx_bps / 1000).toFixed(1)} kbps</td></tr>`
    ).join("");
    const table = rows ? `<table><thead><tr><th>Process</th><th>PID</th><th>RX</th><th>TX</th></tr></thead><tbody>${rows}</tbody></table>` : "<p>No active traffic samples.</p>";
    return `${diag}${sugg}${table}`;
  }

  function onMascotMessage(event) {
    if (event.source !== mascotFrame.contentWindow) return;
    const message = event.data || {};
    if (message.type === "mascot.ready") {
      mascotReady = true;
      setupMascot();
      startMascotIntro();
    } else if (message.type === "mascot.stepDone") {
      const complete = pendingMascotSteps.get(message.requestId);
      if (complete) {
        pendingMascotSteps.delete(message.requestId);
        complete(true);
      }
    } else if (message.type === "mascot.event") {
      if (message.name) sfx(message.name);
      if (message.name === "impact" && spinImpactHandler) spinImpactHandler();
    } else if (message.type === "mascot.bounds") {
      mascotBounds = message;
    } else if (message.type === "mascot.error") {
      mascotReady = false;
      resolvePendingMascotSteps(false);
      console.warn("Mascot stage failed:", message.message);
    }
  }

  window.addEventListener("message", onMascotMessage);
  window.addEventListener("click", (event) => {
    if (!features.mascot_poke || !mascotBounds?.canPoke) return;
    if (event.clientX < mascotBounds.x || event.clientX > mascotBounds.x + mascotBounds.w ||
        event.clientY < mascotBounds.y || event.clientY > mascotBounds.y + mascotBounds.h) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    mascotPost({ type: "mascot.poke" });
  }, true);
  document.addEventListener("click", (event) => {
    if (!menuEl.contains(event.target)) menuEl.style.display = "none";
  });
  document.getElementById("modalCloseBtn").addEventListener("click", closeModal);
  document.getElementById("modalSaveBtn").addEventListener("click", saveModal);
  document.getElementById("modalBody").addEventListener("click", async (event) => {
    if (event.target.closest("[data-test-sound]")) {
      sfx(hoverSound);
      return;
    }
    if (event.target.closest("[data-test-connections]")) {
      const button = event.target.closest("[data-test-connections]");
      const status = document.getElementById("providerTestStatus");
      button.disabled = true;
      status.textContent = "Testing IGDB and SteamGridDB…";
      try {
        const result = await invoke("test_media_connections", {
          igdbClientId: document.getElementById("optIgdbId").value.trim(),
          igdbClientSecret: document.getElementById("optIgdbSecret").value.trim(),
          steamGridDbApiKey: document.getElementById("optSgdbKey").value.trim(),
        });
        status.textContent = `IGDB: ${result.igdbOk ? "✓ " : "✕ "}${result.igdbMessage}  ·  SteamGridDB: ${result.steamGridDbOk ? "✓ " : "✕ "}${result.steamGridDbMessage}`;
      } catch (error) {
        status.textContent = `Connection test failed: ${String(error)}`;
      } finally {
        button.disabled = false;
      }
      return;
    }
    if (event.target.closest("[data-fix-search]")) {
      const query = document.getElementById("fixSearch").value.trim();
      const provider = document.getElementById("fixProvider").value;
      const resultsEl = document.getElementById("fixResults");
      const labels = { steam: "Steam", igdb: "IGDB", steamgriddb: "SteamGridDB" };
      const label = labels[provider] || provider;
      resultsEl.textContent = `Searching ${label}…`;
      try {
        const results = await invoke("search_media_matches", { query, provider });
        resultsEl.replaceChildren();
        for (const result of results || []) {
          const button = document.createElement("button");
          button.type = "button";
          button.className = "sec-btn";
          button.textContent = `${result.name} · ${result.id}`;
          button.addEventListener("click", () => {
            document.getElementById("fixTitle").value = result.name;
            document.getElementById("fixMatchId").value = result.id;
          });
          resultsEl.appendChild(button);
        }
        if (!results?.length) resultsEl.textContent = `No ${label} matches found.`;
      } catch (error) {
        resultsEl.textContent = `${label} search failed: ${String(error)}`;
      }
      return;
    }
    const action = event.target.closest("[data-settings-action]")?.dataset.settingsAction;
    if (!action) return;
    const path = prompt(action === "export" ? "Export features to JSON file path" : "Import features from JSON file path");
    if (!path) return;
    try {
      if (action === "export") {
        await invoke("export_settings", { destPath: path });
      } else {
        features = await invoke("import_settings", { srcPath: path });
        await invoke("set_features", { features });
        document.body.classList.toggle("cinematic-mode", !!features.cinematic_mode);
        renderWheel();
        setupMascot();
        openSettingsModal();
      }
    } catch (error) {
      document.getElementById("modalTitle").textContent = `Settings transfer failed: ${String(error)}`;
    }
  });
  document.getElementById("playBtn").addEventListener("click", launchSelected);
  const centerHub = document.getElementById("centerHub");
  centerHub.addEventListener("click", () => {
    const mode = String(activeWheel.center || "close").toLowerCase();
    if (mode === "gamble") openGamble();
    else if (mode === "back") {
      if (!goBackWheel()) invoke("window_control", { action: "close" });
    } else {
      sfx("exit");
      window.RadialBridge.stopVideo();
      invoke("window_control", { action: "close" });
    }
  });
  centerHub.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      event.stopPropagation();
      centerHub.click();
    }
  });
  document.getElementById("spinBtn").addEventListener("click", surpriseMe);
  document.getElementById("rescanBtn").addEventListener("click", rescanLibrary);
  pageBtn.addEventListener("click", () => nextPage());
  document.getElementById("settingsBtn").addEventListener("click", openSettingsModal);
  document.getElementById("guardPill").addEventListener("click", () => openTab("guard"));
  document.getElementById("panelRefreshBtn").addEventListener("click", () => refreshGuardPanel());
  document.getElementById("dryRunProfile").addEventListener("change", async (e) => {
    if (features.guard_controls && activeTab === "guard") {
      try { await invoke("set_guard_profile", { profile: e.target.value }); } catch {}
    }
    refreshGuardPanel();
  });
  document.getElementById("guardStopBtn").addEventListener("click", async () => {
    try { await invoke("guard_stop", {}); } catch {}
    refreshGuardPanel();
  });
  document.getElementById("fixBtn").addEventListener("click", () => openFixMatchModal(currentPageGames()[selected]));
  document.getElementById("infoBtn").addEventListener("click", () => {
    const game = currentPageGames()[selected];
    if (game) descEl.textContent = `Target: ${game.LaunchTarget || game.ExePath} | ID: ${game.UniqueId}`;
  });
  document.getElementById("minBtn").addEventListener("click", () => invoke("window_control", { action: "minimize" }));
  document.getElementById("closeBtn").addEventListener("click", () => {
    sfx("exit");
    window.RadialBridge.stopVideo();
    invoke("window_control", { action: "close" });
  });
  document.querySelectorAll(".nav-tab").forEach((button) => button.addEventListener("click", () => openTab(button.dataset.tab)));
  wheelSvg.addEventListener("wheel", (event) => {
    event.preventDefault();
    if (event.shiftKey && autoCollections.length > 1) {
      cycleCollection(event.deltaY > 0 ? -1 : 1);
      return;
    }
    if (visibleGames.length <= PAGE_SIZE && autoCollections.length > 1) {
      cycleCollection(event.deltaY > 0 ? -1 : 1);
      return;
    }
    nextPage(event.deltaY > 0 ? -1 : 1);
  }, { passive: false });

  window.addEventListener("keydown", async (event) => {
    if (modalOverlay.style.display !== "none") {
      if (event.key === "Escape") closeModal();
      return;
    }
    if (event.target.matches("input,textarea,select")) return;
    if (event.key === "Escape") {
      if (currentTab !== "launcher") openTab("launcher");
      else if (goBackWheel()) return;
      else {
        sfx("exit");
        window.RadialBridge.stopVideo();
        invoke("window_control", { action: "close" });
      }
    } else if (event.key === "Backspace") {
      if (goBackWheel()) event.preventDefault();
    } else if (event.key.toLowerCase() === "q") {
      cycleCollection(-1).catch(() => {});
    } else if (event.key.toLowerCase() === "e") {
      cycleCollection(1).catch(() => {});
    } else if (event.key.toLowerCase() === "v" && !event.repeat) {
      const phrases = [...games, ...wheelItems].flatMap((game) => [
        game.Name,
        ...(Array.isArray(game.Franchise) ? game.Franchise.map((child) => child.Name || child.Label) : []),
      ]).filter(Boolean);
      invoke("start_voice_recognition", { phrases: [...new Set(phrases)] })
        .catch((error) => { descEl.textContent = `Voice recognition unavailable: ${String(error)}`; });
    } else if (["ArrowRight", "ArrowDown"].includes(event.key)) stepSelection(1);
    else if (["ArrowLeft", "ArrowUp"].includes(event.key)) stepSelection(-1);
    else if (event.key === "PageDown") { event.preventDefault(); nextPage(1); }
    else if (event.key === "PageUp") { event.preventDefault(); nextPage(-1); }
    else if (event.key === "Tab") { event.preventDefault(); cycleCollection(event.shiftKey ? -1 : 1); }
    else if (event.key === "Enter") launchSelected();
    else if (event.key.toLowerCase() === "g") {
      if (String(activeWheel.center || "close").toLowerCase() === "gamble") openGamble();
    } else if (event.key === " " || event.key.toLowerCase() === "s") surpriseMe();
    else if (event.key.toLowerCase() === "c") toggleSort();
    else if (event.key.toLowerCase() === "t") openTimeline();
    else if (event.key.toLowerCase() === "w") openWrapped();
    else if (event.key.toLowerCase() === "p") {
      sfx(prefs.mascotEasterEggVoice ? "taunt" : "angry");
      mascotPost({ type: "mascot.poke" });
    } else if (event.key === "/" && features.hotkey_search) {
      event.preventDefault();
      const query = prompt("Search installed games");
      if (query !== null) {
        visibleGames = query.trim() ? await invoke("search_games", { query }) : sortedGames();
        setPage(0);
      }
    }
    const keyNum = Number(event.key);
    if (keyNum >= 1 && keyNum <= 9) {
      const index = keyNum - 1;
      if (index < currentPageGames().length) {
        selected = index;
        renderWheel();
        launchSelected();
      }
    }
  });

  window.addEventListener("keyup", (event) => {
    if (event.key === "v" || event.key === "V") {
      invoke("stop_voice_recognition", {}).then((phrase) => {
        if (!phrase) return;
        const normalizedPhrase = String(phrase).trim().toLowerCase();
        const found = visibleGames.findIndex((game) => String(game.Name || "").toLowerCase() === normalizedPhrase);
        if (found < 0) {
          const parentIndex = visibleGames.findIndex((game) => (game.Franchise || []).some((child) =>
            String(child.Name || child.Label || "").toLowerCase() === normalizedPhrase));
          if (parentIndex >= 0) {
            const parent = visibleGames[parentIndex];
            const child = parent.Franchise.find((item) =>
              String(item.Name || item.Label || "").toLowerCase() === normalizedPhrase);
            page = Math.floor(parentIndex / PAGE_SIZE);
            selected = parentIndex % PAGE_SIZE;
            hoveredFranchise = { parent, child };
            renderWheel();
            renderDetails();
            return;
          }
          const globalGame = games.find((game) => String(game.Name || "").toLowerCase() === normalizedPhrase);
          const allGamesCollection = autoCollections.findIndex((collection) => collection.name === "All Games");
          if (globalGame && allGamesCollection >= 0) {
            applyAutoCollection(allGamesCollection);
            const globalIndex = visibleGames.findIndex((game) => game.UniqueId === globalGame.UniqueId);
            if (globalIndex >= 0) {
              page = Math.floor(globalIndex / PAGE_SIZE);
              selected = globalIndex % PAGE_SIZE;
              renderWheel();
              renderDetails();
              return;
            }
          }
          descEl.textContent = `No game matched “${phrase}”.`;
          return;
        }
        page = Math.floor(found / PAGE_SIZE);
        selected = found % PAGE_SIZE;
        renderWheel();
        renderDetails();
      }).catch(() => {});
    }
  });

  async function pollGamepad() {
    if (!features.xinput) return;
    try {
      const buttons = await invoke("poll_gamepad", {});
      if (buttons === null || buttons === lastGamepadButtons) return;
      const pressed = buttons & ~lastGamepadButtons;
      if (pressed & 0x1000) launchSelected();
      else if (pressed & 0x2000) nextPage();
      else if (pressed & 0x0100) stepSelection(-1);
      else if (pressed & 0x0200) stepSelection(1);
      lastGamepadButtons = buttons;
    } catch { }
  }

  async function initialize() {
    try {
      [prefs, features, pinnedIds, playHistory, importedPlaytime, mediaCredentialStatus, uiTheme] = await Promise.all([
        invoke("get_launcher_settings", {}),
        invoke("get_features", {}),
        invoke("get_pinned_ids", {}),
        invoke("get_play_history", {}),
        invoke("get_imported_playtime", {}),
        invoke("get_media_credential_status", {}),
        invoke("get_ui_theme", {}),
      ]);
      prefs ||= {};
      features ||= {};
      pinnedIds ||= [];
      playHistory ||= {};
      importedPlaytime ||= {};
      mediaCredentialStatus ||= { igdbCredentialsConfigured: false, steamGridDbKeyConfigured: false };
      applyUiTheme(uiTheme);
      const savedHoverSound = localStorage.getItem("radial-hover-sound");
      hoverSound = ["hover", "hover_1", "hover_2", "hover_3", "hover_4"].includes(savedHoverSound) ? savedHoverSound : "hover";
      mascotFrame.style.display = prefs.mascotAnimationEnabled === false ? "none" : "block";
      document.body.classList.toggle("cinematic-mode", !!features.cinematic_mode);
      const [foundGames, cached, startupWheel] = await Promise.all([
        invoke("discover_games", {}),
        invoke("get_cached_media", {}),
        invoke("load_startup_wheel", {}).catch(() => null),
      ]);
      for (const game of foundGames || []) games.push(game);
      Object.assign(mediaCache, cached || {});
      const isGamesHub = !startupWheel?.items?.length;
      activeWheel = isGamesHub
        ? { name: "Games", source: "", center: "gamble", items: games, isLibraryHub: true }
        : startupWheel;
      collectionBase = activeWheel;
      wheelItems = activeWheel.items || games;
      autoCollections = buildAutoCollections(collectionBase.items || []);
      if (autoCollections.length) {
        applyAutoCollection(0);
      } else {
        visibleGames = sortedGames();
        applyWheelStyle(activeWheel);
        renderWheel();
        renderDetails();
      }
      sfx("open");
      setupMascot();
      if (features.themes_json) {
        themeOverride = await invoke("get_theme_override", {}).catch(() => null);
        if (themeOverride?.font_family) document.body.style.fontFamily = themeOverride.font_family;
        applyWheelStyle(activeWheel);
      }
      if (features.welcome_first_run && !localStorage.getItem("radial-welcome-seen")) {
        localStorage.setItem("radial-welcome-seen", "1");
        document.getElementById("gameDesc").textContent = "Welcome to Radial Launcher. Hover a game, right-click for actions, or press S to spin.";
      }
      // If the iframe announced ready before settings loaded, startMascotIntro
      // here after preferences are known.
      startMascotIntro();
      setInterval(pollGamepad, 120);
    } catch (error) {
      titleEl.textContent = "Launcher failed to initialize";
      descEl.textContent = String(error);
    }
  }

  initialize();
})();
