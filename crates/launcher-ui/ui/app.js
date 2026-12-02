(() => {
  const PAGE_SIZE = 8;
  let games = [];
  let mediaCache = {};
  let page = 0;
  let selected = 0;

  const slicesEl = document.getElementById("wheelSlices");
  const pageBtn = document.getElementById("pageBtn");
  const titleEl = document.getElementById("gameTitle");
  const metaEl = document.getElementById("gameMeta");
  const descEl = document.getElementById("gameDesc");
  const heroImg = document.getElementById("heroImg");
  const heroFallback = document.getElementById("heroFallback");

  function polar(cx, cy, r, deg) {
    const rad = ((deg - 90) * Math.PI) / 180;
    return [cx + r * Math.cos(rad), cy + r * Math.sin(rad)];
  }

  function arcPath(cx, cy, rIn, rOut, a0, a1) {
    const [x1, y1] = polar(cx, cy, rOut, a0);
    const [x2, y2] = polar(cx, cy, rOut, a1);
    const [x3, y3] = polar(cx, cy, rIn, a1);
    const [x4, y4] = polar(cx, cy, rIn, a0);
    const large = a1 - a0 > 180 ? 1 : 0;
    return `M ${x1} ${y1} A ${rOut} ${rOut} 0 ${large} 1 ${x2} ${y2} L ${x3} ${y3} A ${rIn} ${rIn} 0 ${large} 0 ${x4} ${y4} Z`;
  }

  function pageGames() {
    if (!games.length) return [];
    const start = page * PAGE_SIZE;
    return games.slice(start, start + PAGE_SIZE);
  }

  function formatTitle(name) {
    const parts = (name || "Game").trim().split(/\s+/);
    if (parts.length <= 1) return name;
    const last = parts.pop();
    return `${parts.join(" ")} <span class="accent-word">${last}</span>`;
  }

  function renderDetails() {
    const list = pageGames();
    const game = list[selected];
    const totalPages = Math.max(1, Math.ceil(games.length / PAGE_SIZE));
    pageBtn.textContent = `Page ${page + 1}/${totalPages}`;
    if (!game) {
      titleEl.textContent = "No games discovered";
      metaEl.textContent = "0 games";
      return;
    }
    const media = mediaCache[game.UniqueId] || mediaCache[game.Name] || {};
    metaEl.textContent = `${game.Source || "Local"} • ${games.length} games`;
    titleEl.innerHTML = formatTitle(game.Name);
    descEl.textContent = media.Description || game.ExePath || game.LaunchTarget || "Ready to launch.";
    const imgUrl = media.HeroUrl || media.PosterUrl || "";
    if (imgUrl) {
      heroImg.src = imgUrl;
      heroImg.style.display = "block";
      heroFallback.style.display = "none";
    } else {
      heroImg.style.display = "none";
      heroFallback.style.display = "grid";
      heroFallback.textContent = game.Name;
    }
  }

  function renderWheel() {
    const list = pageGames();
    slicesEl.innerHTML = "";
    const count = Math.max(1, list.length);
    const step = 360 / count;
    const gap = count > 1 ? 2.5 : 0;
    for (let i = 0; i < list.length; i++) {
      const a0 = i * step + gap / 2;
      const a1 = (i + 1) * step - gap / 2;
      const g = document.createElementNS("http://www.w3.org/2000/svg", "g");
      g.setAttribute("class", `slice-group${i === selected ? " active" : ""}`);
      const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
      path.setAttribute("class", "slice-path");
      path.setAttribute("d", arcPath(210, 210, 62, 188, a0, a1));
      const [lx, ly] = polar(210, 210, 128, (a0 + a1) / 2);
      const txt = document.createElementNS("http://www.w3.org/2000/svg", "text");
      txt.setAttribute("class", "slice-label");
      txt.setAttribute("x", lx.toFixed(1));
      txt.setAttribute("y", ly.toFixed(1));
      const short = (list[i].Name || "").slice(0, 14);
      txt.textContent = short;
      g.appendChild(path);
      g.appendChild(txt);
      g.addEventListener("click", () => { selected = i; renderWheel(); renderDetails(); });
      slicesEl.appendChild(g);
    }
  }

  async function launchSelected() {
    const game = pageGames()[selected];
    if (!game) return;
    const btn = document.getElementById("playBtn");
    btn.textContent = "Launching...";
    try {
      await window.RadialBridge.invoke("launch_game", {
        launchTarget: game.LaunchTarget || "",
        launchArgs: game.LaunchArgs || "",
        exePath: game.ExePath || "",
        name: game.Name || "Game",
      });
    } catch (err) {
      descEl.textContent = String(err);
    } finally {
      setTimeout(() => { btn.textContent = "▶ Play"; }, 900);
    }
  }

  function nextPage() {
    const totalPages = Math.max(1, Math.ceil(games.length / PAGE_SIZE));
    page = (page + 1) % totalPages;
    selected = 0;
    renderWheel();
    renderDetails();
  }

  function stepSelection(delta) {
    const len = pageGames().length;
    if (!len) return;
    selected = (selected + delta + len) % len;
    renderWheel();
    renderDetails();
  }

  async function surpriseMe() {
    const len = pageGames().length;
    if (!len) return;
    const target = Math.floor(Math.random() * len);
    await window.RadialBridge.invoke("spin_wheel", { sliceCount: len, targetSlice: target, mascotReady: false });
    selected = target;
    renderWheel();
    renderDetails();
  }

  async function openTab(tab) {
    document.querySelectorAll(".nav-tab").forEach((b) => b.classList.toggle("active", b.dataset.tab === tab));
    const launcherView = document.getElementById("tab-launcher");
    const panelView = document.getElementById("tab-panel");
    if (tab === "launcher") {
      launcherView.style.display = "block";
      panelView.style.display = "none";
      return;
    }
    launcherView.style.display = "none";
    panelView.style.display = "block";
    const out = document.getElementById("panelOutput");
    const pTitle = document.getElementById("panelTitle");
    pTitle.textContent = tab === "guard" ? "Guard Status" : tab === "dryrun" ? "Guard Dry-Run (balanced)" : "Guard Telemetry";
    out.textContent = "Querying guard-agent...";
    try {
      const cmd = tab === "guard" ? "guard_status" : tab === "dryrun" ? "guard_dry_run" : "guard_metrics";
      const args = tab === "dryrun" ? { profile: "balanced" } : {};
      const res = await window.RadialBridge.invoke(cmd, args);
      out.textContent = JSON.stringify(res, null, 2);
    } catch (e) {
      out.textContent = `guard-agent not running (${e})`;
    }
  }

  document.getElementById("playBtn").addEventListener("click", launchSelected);
  document.getElementById("spinBtn").addEventListener("click", surpriseMe);
  document.getElementById("pageBtn").addEventListener("click", nextPage);
  document.getElementById("infoBtn").addEventListener("click", () => {
    const g = pageGames()[selected];
    if (g) descEl.textContent = `Target: ${g.LaunchTarget || g.ExePath} | ID: ${g.UniqueId}`;
  });
  document.getElementById("minBtn").addEventListener("click", () => window.RadialBridge.invoke("window_control", { action: "minimize" }));
  document.getElementById("closeBtn").addEventListener("click", () => window.RadialBridge.invoke("window_control", { action: "close" }));
  document.querySelectorAll(".nav-tab").forEach((b) => b.addEventListener("click", () => openTab(b.dataset.tab)));
  document.getElementById("wheelSvg").addEventListener("wheel", (e) => { e.preventDefault(); stepSelection(e.deltaY > 0 ? 1 : -1); });
  window.addEventListener("keydown", (e) => {
    if (e.key === "ArrowRight" || e.key === "ArrowDown") stepSelection(1);
    else if (e.key === "ArrowLeft" || e.key === "ArrowUp") stepSelection(-1);
    else if (e.key === "Tab") { e.preventDefault(); nextPage(); }
    else if (e.key.toLowerCase() === "s") surpriseMe();
    else if (e.key === "Enter") launchSelected();
    else if (e.key === "Escape") openTab("launcher");
  });

  (async () => {
    games = (await window.RadialBridge.invoke("discover_games")) || [];
    mediaCache = (await window.RadialBridge.invoke("get_cached_media")) || {};
    renderWheel();
    renderDetails();
  })();
})();
