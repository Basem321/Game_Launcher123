(() => {
  const PAGE_SIZE = 8;
  let games = [];
  let mediaCache = {};
  let page = 0;
  let selected = 0;
  let lastHovered = -1;
  let soundEnabled = true;
  let hoverSound = "hover";
  let mascotEnabled = true;
  let easterEggEnabled = false;
  let modalMode = null;

  const slicesEl = document.getElementById("wheelSlices");
  const pageBtn = document.getElementById("pageBtn");
  const titleEl = document.getElementById("gameTitle");
  const metaEl = document.getElementById("gameMeta");
  const descEl = document.getElementById("gameDesc");
  const heroImg = document.getElementById("heroImg");
  const heroFallback = document.getElementById("heroFallback");
  const mascotFrame = document.getElementById("mascotFrame");
  const modalOverlay = document.getElementById("modalOverlay");

  function sfx(event) {
    if (!soundEnabled) return;
    window.RadialBridge.invoke("play_sound", { event, easterEggEnabled }).catch(() => {});
  }

  function mascotCall(fnName, arg) {
    if (!mascotEnabled) return;
    try {
      const w = mascotFrame.contentWindow;
      if (w && typeof w[fnName] === "function") w[fnName](arg);
    } catch {}
  }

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
      txt.textContent = (list[i].Name || "").slice(0, 14);
      g.appendChild(path);
      g.appendChild(txt);
      g.addEventListener("mouseenter", () => {
        if (lastHovered !== i) { lastHovered = i; sfx(hoverSound); }
      });
      g.addEventListener("click", () => {
        sfx("click");
        selected = i;
        renderWheel();
        renderDetails();
      });
      slicesEl.appendChild(g);
    }
  }

  async function launchSelected() {
    const game = pageGames()[selected];
    if (!game) return;
    sfx("launch");
    sfx("bye");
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
    sfx("click");
    const totalPages = Math.max(1, Math.ceil(games.length / PAGE_SIZE));
    page = (page + 1) % totalPages;
    selected = 0;
    renderWheel();
    renderDetails();
  }

  function stepSelection(delta) {
    const len = pageGames().length;
    if (!len) return;
    sfx(hoverSound);
    selected = (selected + delta + len) % len;
    renderWheel();
    renderDetails();
  }

  async function surpriseMe() {
    const len = pageGames().length;
    if (!len) return;
    sfx("surprise");
    const target = Math.floor(Math.random() * len);
    await window.RadialBridge.invoke("spin_wheel", { sliceCount: len, targetSlice: target, mascotReady: mascotEnabled });
    mascotCall("playMascotSpin", { targetSlice: target });
    selected = target;
    renderWheel();
    renderDetails();
  }

  function openSettingsModal() {
    modalMode = "settings";
    document.getElementById("modalTitle").textContent = "Settings";
    document.getElementById("modalBody").innerHTML = `
      <label><input type="checkbox" id="optSound" ${soundEnabled ? "checked" : ""}/> Enable Sound Effects</label>
      <label>Hover Sound:
        <select id="optHover" style="background:#191d26;color:#fff;padding:4px;border-radius:6px;">
          <option value="hover" ${hoverSound==="hover"?"selected":""}>Default Hover</option>
          <option value="hover_1" ${hoverSound==="hover_1"?"selected":""}>Soft Tick</option>
          <option value="hover_2" ${hoverSound==="hover_2"?"selected":""}>Glass Chime</option>
          <option value="hover_3" ${hoverSound==="hover_3"?"selected":""}>Star Whoosh</option>
          <option value="hover_4" ${hoverSound==="hover_4"?"selected":""}>Deep Pulse</option>
        </select>
      </label>
      <label><input type="checkbox" id="optMascot" ${mascotEnabled ? "checked" : ""}/> Enable Robot Mascot</label>
      <label><input type="checkbox" id="optEaster" ${easterEggEnabled ? "checked" : ""}/> Robot Voice Easter Eggs</label>`;
    modalOverlay.style.display = "grid";
  }

  function openFixMatchModal() {
    const g = pageGames()[selected];
    if (!g) return;
    modalMode = "fix";
    document.getElementById("modalTitle").textContent = `Fix Match — ${g.Name}`;
    document.getElementById("modalBody").innerHTML = `
      <label>Custom Title:<input id="fixTitle" value="${g.Name}" style="width:100%;padding:6px;background:#191d26;color:#fff;border:1px solid rgba(255,255,255,0.12);border-radius:6px;"/></label>
      <label>Steam App ID (optional):<input id="fixAppId" value="${g.SteamAppId || ""}" style="width:100%;padding:6px;background:#191d26;color:#fff;border:1px solid rgba(255,255,255,0.12);border-radius:6px;"/></label>`;
    modalOverlay.style.display = "grid";
  }

  document.getElementById("modalCloseBtn").addEventListener("click", () => { modalOverlay.style.display = "none"; });
  document.getElementById("modalSaveBtn").addEventListener("click", async () => {
    if (modalMode === "settings") {
      soundEnabled = document.getElementById("optSound").checked;
      hoverSound = document.getElementById("optHover").value;
      mascotEnabled = document.getElementById("optMascot").checked;
      easterEggEnabled = document.getElementById("optEaster").checked;
      mascotFrame.style.display = mascotEnabled ? "block" : "none";
    } else if (modalMode === "fix") {
      const g = pageGames()[selected];
      const title = document.getElementById("fixTitle").value.trim();
      const steamAppId = document.getElementById("fixAppId").value.trim();
      if (g && title) {
        await window.RadialBridge.invoke("save_game_override", { uniqueId: g.UniqueId, title, steamAppId });
        g.Name = title;
        renderWheel();
        renderDetails();
      }
    }
    sfx("click");
    modalOverlay.style.display = "none";
  });

  async function openTab(tab) {
    sfx("click");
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
    document.getElementById("panelTitle").textContent = tab === "guard" ? "Guard Status" : tab === "dryrun" ? "Guard Dry-Run (balanced)" : "Guard Telemetry";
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
  document.getElementById("settingsBtn").addEventListener("click", openSettingsModal);
  document.getElementById("fixBtn").addEventListener("click", openFixMatchModal);
  document.getElementById("infoBtn").addEventListener("click", () => {
    sfx("click");
    const g = pageGames()[selected];
    if (g) descEl.textContent = `Target: ${g.LaunchTarget || g.ExePath} | ID: ${g.UniqueId}`;
  });
  document.getElementById("minBtn").addEventListener("click", () => window.RadialBridge.invoke("window_control", { action: "minimize" }));
  document.getElementById("closeBtn").addEventListener("click", () => { sfx("exit"); window.RadialBridge.invoke("window_control", { action: "close" }); });
  document.querySelectorAll(".nav-tab").forEach((b) => b.addEventListener("click", () => openTab(b.dataset.tab)));
  document.getElementById("wheelSvg").addEventListener("wheel", (e) => { e.preventDefault(); stepSelection(e.deltaY > 0 ? 1 : -1); });
  window.addEventListener("keydown", (e) => {
    if (modalOverlay.style.display !== "none") {
      if (e.key === "Escape") modalOverlay.style.display = "none";
      return;
    }
    if (e.key === "ArrowRight" || e.key === "ArrowDown") stepSelection(1);
    else if (e.key === "ArrowLeft" || e.key === "ArrowUp") stepSelection(-1);
    else if (e.key === "Tab") { e.preventDefault(); nextPage(); }
    else if (e.key.toLowerCase() === "s") surpriseMe();
    else if (e.key.toLowerCase() === "p") { sfx(easterEggEnabled ? "taunt" : "angry"); }
    else if (e.key === "Enter") launchSelected();
    else if (e.key === "Escape") openTab("launcher");
  });

  (async () => {
    games = (await window.RadialBridge.invoke("discover_games")) || [];
    mediaCache = (await window.RadialBridge.invoke("get_cached_media")) || {};
    renderWheel();
    renderDetails();
    sfx("appear");
  })();
})();
