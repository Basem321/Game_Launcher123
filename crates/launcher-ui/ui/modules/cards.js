import { PAGE_SIZE, displayedDetailsGame, invoke, sfx, state } from "./state.js";
import { applyAutoCollection, isPinned, lastPlayedTime, playtimeMinutes } from "./collections.js";
import { mediaFor } from "./hero-media.js";
import { artworkImageFailed, artworkImageLoaded, ensureArtwork } from "./card-artwork.js";
import { companionFor } from "./companions.js";
import { buildLauncherBadge, buildPinnedBadge, buildPosterTitle, companionSignature, fallbackHueFor, initials } from "./card-overlays.js";
export { fallbackHueFor };
import { launchGame, restoreWheelSelection } from "./navigation.js";
import { showItemMenu } from "./modals.js";
import { spinContextLocked } from "./spin-context.js";
import { formatCardsCount, inTimeWindow as timeMatches, isCardFilterActive } from "./card-filters.js";
import { createIcon } from "./icons.js";
import "./dropdowns.js"; // themed dropdowns for the toolbar selects (side-effect init)

// Cards View replaces ONLY the wheel stage. Selection lives in the
// shared state (page/selected over `visibleGames`), so the existing
// right-side details panel and trusted launch path serve both modes.
let handlers = null, mode = "wheel", userSwitchedMode = false, lastSig = "";
const filters = { query: "", sort: "recent", time: "all" };
const el = (id) => document.getElementById(id);
const norm = (v) => String(v ?? "").toLowerCase();
const normCompact = (v) => norm(v).replace(/[^a-z0-9]/g, "");
const gameKey = (g) => String(g?.UniqueId || g?.Name || "");
function h(tag, cls, text) { const n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; }

// First Seen registry: DetectedGame has no authoritative
// date-added field, so this records when Radial Launcher FIRST
// observed each game — never presented as a historical install
// date. Persisted durably in the backend `first_seen.json`
// (locked/atomic JSON store, earliest timestamp wins). Legacy
// localStorage entries (`radial-first-seen-v1`) migrate once
// through the same earliest-wins merge, then are removed.
let firstSeenLoaded = false;
async function loadFirstSeen() {
  try { state.firstSeen = (await invoke("get_first_seen", {})) || {}; } catch { state.firstSeen = {}; }
  try {
    const legacy = JSON.parse(localStorage.getItem("radial-first-seen-v1") || "{}");
    const entries = Object.fromEntries(Object.entries(legacy).filter(([, v]) => Number(v) > 0));
    if (Object.keys(entries).length) {
      state.firstSeen = (await invoke("record_first_seen", { entries })) || state.firstSeen; localStorage.removeItem("radial-first-seen-v1");
    }
  } catch { /* migration is best-effort; backend data is authoritative */ }
  firstSeenLoaded = true;
}
function registerFirstSeen() {
  if (!firstSeenLoaded) return;
  const fresh = {};
  for (const game of [...state.games, ...state.wheelItems]) {
    const k = gameKey(game);
    if (k && !state.firstSeen[k]) fresh[k] = Date.now();
  }
  if (!Object.keys(fresh).length) return;
  invoke("record_first_seen", { entries: fresh }).then((merged) => { if (merged) state.firstSeen = merged; })
    .catch(() => { /* next poll retries; sorting falls back to name order meanwhile */ });
}

// --- Real-data filtering/sorting over the current collection ---
function matchesSearch(game, query) {
  if (!query) return true;
  const media = mediaFor(game), q = norm(query), qc = normCompact(query);
  const hay = [game.Name, game.RawName, game.Source, game.Genre, media.Genre, media.Title].map(norm).filter(Boolean);
  return hay.some((x) => x.includes(q)) || (!!qc && hay.some((x) => normCompact(x).includes(qc)));
}
function inTimeWindow(game, w) {
  // "today" = local calendar day; 7d/30d = rolling windows (card-filters.js).
  return timeMatches(lastPlayedTime(game), w);
}
function sortCards(list) {
  const seen = state.firstSeen || {};
  const seenTs = (g) => { const v = Number(seen[gameKey(g)] || 0); return Number.isFinite(v) && v > 0 ? v : null; };
  const byName = (a, b) => String(a.Name || "").localeCompare(String(b.Name || ""), undefined, { sensitivity: "base" }); const lp = (g) => lastPlayedTime(g), pt = (g) => playtimeMinutes(g);
  const sorts = {
    recent: (a, b) => (lp(b) - lp(a)) || byName(a, b),
    most: (a, b) => (pt(b) - pt(a)) || (lp(b) - lp(a)) || byName(a, b),
    // Unrecorded playtime sorts last for "least", never as a real 0.
    least: (a, b) => (!pt(a) && !pt(b)) ? byName(a, b) : !pt(a) ? 1 : !pt(b) ? -1 : (pt(a) - pt(b)) || byName(a, b),
    nameAsc: byName, nameDesc: (a, b) => byName(b, a),
    // First Seen (not Date Added): missing timestamps always sort
    // last in both directions — never treated as a real epoch date.
    seenNew: (a, b) => { const [ta, tb] = [seenTs(a), seenTs(b)]; return ta == null && tb == null ? byName(a, b) : ta == null ? 1 : tb == null ? -1 : (tb - ta) || byName(a, b); },
    seenOld: (a, b) => { const [ta, tb] = [seenTs(a), seenTs(b)]; return ta == null && tb == null ? byName(a, b) : ta == null ? 1 : tb == null ? -1 : (ta - tb) || byName(a, b); },
  };
  return list.sort(sorts[filters.sort] || sorts.recent);
}
export function computeFilteredGames() {
  const base = (state.wheelItems?.length ? state.wheelItems : state.games).filter((g) => g && !(g.Wheel && !g.UniqueId));
  return sortCards(base.filter((g) => matchesSearch(g, filters.query) && inTimeWindow(g, filters.time)));
}
const selectedIndex = () => state.page * PAGE_SIZE + state.selected;
export function applyFiltered({ preserve = true, render = true } = {}) {
  if (spinContextLocked()) return state.visibleGames;
  const prevId = preserve ? gameKey(displayedDetailsGame()) : "";
  const baseCount = (state.wheelItems?.length ? state.wheelItems : state.games).length;
  state.visibleGames = computeFilteredGames();
  let idx = prevId ? state.visibleGames.findIndex((g) => gameKey(g) === prevId) : -1; if (idx < 0) idx = 0;
  state.page = Math.floor(idx / PAGE_SIZE); state.selected = idx % PAGE_SIZE; state.hoveredIndex = null; state.hoveredFranchise = null;
  syncTileSelection();
  el("cardsCount").textContent = formatCardsCount(state.visibleGames.length, baseCount);
  el("cardClearFilters").hidden = !isCardFilterActive(filters);
  if (render && prevId !== gameKey(state.visibleGames[idx])) handlers?.renderDetails();
  return state.visibleGames;
}
function syncTileSelection() {
  const sel = selectedIndex();
  document.querySelectorAll(".game-tile").forEach((t) => { const on = Number(t.dataset.idx) === sel; t.classList.toggle("selected", on); t.setAttribute("aria-pressed", String(on)); });
}
function selectGame(game, { scroll = false } = {}) {
  if (spinContextLocked()) return;
  const idx = state.visibleGames.findIndex((g) => gameKey(g) === gameKey(game)); if (idx < 0) return;
  state.page = Math.floor(idx / PAGE_SIZE); state.selected = idx % PAGE_SIZE;
  state.hoveredIndex = null; state.hoveredFranchise = null; state.lastHovered = state.selected;
  syncTileSelection(); handlers?.renderDetails();
  if (scroll) document.querySelector(`.game-tile[data-idx="${idx}"]`)?.scrollIntoView({ block: "nearest" });
}
function openMenu(game, x, y) {
  if (spinContextLocked()) return;
  document.querySelector(`.game-tile[data-key="${CSS.escape(gameKey(game))}"]`)?.focus({ preventScroll: true });
  showItemMenu(game, x, y, handlers);
}

// --- Artwork: ONE backend pipeline (`get_card_artwork` resolves
// manual Fix Match > resolver media > verified cache > Steam >
// SGDB server-side and returns the normalized derivative). All
// loading/retry/icon-fallback logic lives in card-artwork.js.
let artObserver = null;
function observeTiles() {
  artObserver?.disconnect();
  artObserver = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      const key = entry.target.dataset.key;
      const game = state.visibleGames.find((g) => gameKey(g) === key) || state.wheelItems?.find((g) => gameKey(g) === key);
      if (game) { ensureArtwork(game, entry.target.querySelector(".tile-art-img"), entry.target, handlers); artObserver.unobserve(entry.target); }
    }
  }, { root: el("cardsView"), rootMargin: "240px" });
  document.querySelectorAll(".game-tile").forEach((t) => artObserver.observe(t));
}
function buildTile(game, idx) {
  const tile = h("article", "game-tile"); tile.dataset.idx = String(idx); tile.dataset.key = gameKey(game);
  tile.tabIndex = 0; tile.setAttribute("role", "button"); tile.setAttribute("aria-label", `Select ${game.Name || "game"}`);
  const media = mediaFor(game), art = h("div", "tile-art tile-media-clip");
  const bg = h("img", "tile-art-bg"); bg.alt = ""; bg.draggable = false; bg.hidden = true; bg.setAttribute("aria-hidden", "true");
  const vignette = h("span", "tile-art-vignette"); vignette.hidden = true; vignette.setAttribute("aria-hidden", "true");
  const glare = h("span", "tile-glare"); glare.setAttribute("aria-hidden", "true");
  const img = h("img", "tile-art-img"); img.alt = ""; img.draggable = false; img.hidden = true; img.loading = "lazy";
  const posterTitle = buildPosterTitle();
  const placeholder = h("div", "tile-placeholder", initials(game.Name));
  const hue = fallbackHueFor(gameKey(game)); placeholder.style.background = `linear-gradient(160deg, hsl(${hue} 42% 27%), hsl(${(hue + 45) % 360} 48% 15%))`;
  img.addEventListener("error", () => artworkImageFailed(game, img, tile, handlers));
  img.addEventListener("load", () => artworkImageLoaded(game, img, tile, handlers));
  art.append(bg, vignette, img, posterTitle, placeholder, glare);
  if (isPinned(game)) art.appendChild(buildPinnedBadge());
  const companion = companionFor(game);
  if (companion) art.appendChild(buildLauncherBadge(companion));
  // No developer/publisher field exists in the data model, so the
  // subtitle shows genre only (source labels like "Steam"/
  // "Registry"/"FolderScan" are intentionally not displayed).
  const subtitle = media.Genre || game.Genre || "";
  const sub = h("p", "tile-sub", subtitle); sub.hidden = !subtitle;
  const metaItem = (icon, text) => { const n = h("span", "tile-meta-item"); n.append(createIcon(icon), document.createTextNode(text)); return n; };
  const meta = h("div", "tile-meta"); const minutes = playtimeMinutes(game);
  if (minutes > 0) { const hrs = minutes / 60; meta.appendChild(metaItem("clock", `${hrs >= 1 ? `${hrs >= 10 ? Math.round(hrs) : hrs.toFixed(1)}h` : `${Math.round(minutes)}m`} played`)); }
  const last = lastPlayedTime(game);
  if (last > 0 && state.features.playtime_lastplayed !== false) meta.appendChild(h("span", null, `Last played ${new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(last)}`));
  const play = h("button", "play-btn tile-play"); play.type = "button"; play.append(createIcon("play"), document.createTextNode("Play"));
  play.addEventListener("click", (e) => { e.stopPropagation(); if (!spinContextLocked()) launchGame(game); });
  const menuBtn = h("button", "sec-btn tile-menu-btn"); menuBtn.type = "button"; menuBtn.appendChild(createIcon("more"));
  menuBtn.setAttribute("aria-label", `Actions for ${game.Name || "game"}`);
  menuBtn.addEventListener("click", (e) => { e.stopPropagation(); selectGame(game); const r = menuBtn.getBoundingClientRect(); openMenu(game, r.left, r.bottom + 4); });
  const actions = h("div", "tile-actions", null); actions.append(play, menuBtn);
  const body = h("div", "tile-body", null); body.append(h("h3", null, game.Name || "Unknown game"), sub, meta, actions);
  const inner = h("div", "tile-inner", null); inner.append(art, body); tile.appendChild(inner);
  tile.addEventListener("click", () => { sfx("button_click"); selectGame(game); }); tile.addEventListener("focus", () => selectGame(game));
  tile.addEventListener("mouseenter", (e) => { if (!e.movementX && !e.movementY) return; sfx("button_hover"); selectGame(game); });
  tile.addEventListener("contextmenu", (e) => { e.preventDefault(); selectGame(game); openMenu(game, e.clientX, e.clientY); });
  tile.addEventListener("keydown", (e) => { if ((e.key === "Enter" || e.key === " ") && e.target === tile) { e.preventDefault(); e.stopPropagation(); sfx("button_click"); selectGame(game); } });
  return tile;
}
export function renderCards() {
  const view = el("cardsView"), grid = el("cardsGrid"), scrollTop = view.scrollTop;
  grid.replaceChildren();
  state.visibleGames.forEach((game, idx) => grid.appendChild(buildTile(game, idx)));
  el("cardsEmpty").hidden = state.visibleGames.length > 0;
  grid.hidden = state.visibleGames.length === 0;
  if (!state.visibleGames.length) {
    el("cardsEmptyText").textContent = !state.games.length && !state.libraryUpdatedAt ? "Discovering games…"
      : filters.query ? `No games match “${filters.query}”.`
      : filters.time !== "all" ? "No games were played in this period. Play history may be unavailable for older entries."
      : "No games discovered yet. Use Rescan to search your PC.";
  }
  syncTileSelection(); observeTiles(); view.scrollTop = scrollTop;
}
function syncCollectionSelect() {
  const select = el("collectionSelect"), names = state.autoCollections.map((c) => c.name), sig = names.join("|");
  if (select.dataset.sig !== sig) {
    select.dataset.sig = sig;
    select.replaceChildren(...names.map((name, i) => { const o = h("option", null, name); o.value = String(i); return o; }));
    select.hidden = names.length <= 1;
  }
  select.hidden = names.length <= 1;
  if (names.length > 1 && document.activeElement !== select) select.value = String(state.collectionCursor % names.length);
}
function persistMode(next) {
  try { localStorage.setItem("radial-display-mode", next); } catch { /* backend remains authoritative */ }
  if (state.prefs?.soundsEnabled !== undefined) {
    state.prefs = { ...state.prefs, displayMode: next };
    invoke("set_launcher_settings", { settings: state.prefs, changed: ["displayMode"] })
      .then((saved) => {
        if (saved?.displayMode) state.prefs = { ...state.prefs, displayMode: saved.displayMode };
      })
      .catch(() => {});
  }
}
// Leaving Cards View must restore the wheel's own list and ordering.
// Cards filtering/sorting mutates the shared visibleGames/page/selected,
// so without this the wheel would keep the card order (and any active
// card filter) after switching back. The game currently shown in the
// details panel stays selected by identity (navigation.js).
export function setDisplayMode(next, { save = true } = {}) {
  if (spinContextLocked()) return;
  mode = next === "cards" ? "cards" : "wheel";
  document.body.classList.toggle("cards-mode", mode === "cards");
  el("cardsView").hidden = mode !== "cards"; el("cardsControls").hidden = mode !== "cards";
  for (const btn of document.querySelectorAll("[data-view-mode]")) {
    const on = btn.dataset.viewMode === mode; btn.classList.toggle("active", on); btn.setAttribute("aria-pressed", String(on));
  }
  if (save) { userSwitchedMode = true; persistMode(mode); }
  if (mode === "cards") { applyFiltered({ preserve: true, render: true }); renderCards(); }
  else restoreWheelSelection(handlers);
}
function clearFilters() {
  Object.assign(filters, { query: "", sort: "recent", time: "all" });
  el("cardSearch").value = ""; el("cardSearchClear").hidden = true; el("cardSort").value = "recent"; el("cardTime").value = "all";
  if (mode !== "cards") return;
  applyFiltered({ preserve: true, render: true });
  renderCards();
}
function signature() {
  return [mode, state.games.length, state.wheelItems?.length || 0, state.collectionCursor, state.pinnedIds.length, Object.keys(state.mediaCache).length,
    Object.keys(state.firstSeen || {}).length, state.libraryUpdatedAt || 0, state.autoCollections.map((c) => c.name).join("|"), companionSignature(state.companions), state.visibleGames.map(gameKey).join(",")].join("#");
}
// Lightweight sync with wheel-side state (library load/rescan,
// Tab/Q/E collection cycling, pin toggles, media resolution); the
// wheel code paths themselves stay untouched.
export function initCards(wheelHandlers) {
  handlers = wheelHandlers;
  document.querySelectorAll("[data-view-mode]").forEach((b) => b.addEventListener("click", () => setDisplayMode(b.dataset.viewMode)));
  let timer = null;
  const refilter = () => { if (mode !== "cards") return; applyFiltered({ preserve: true, render: true }); renderCards(); };
  el("cardSearch").addEventListener("input", (e) => {
    el("cardSearchClear").hidden = !e.target.value; clearTimeout(timer);
    timer = setTimeout(() => { filters.query = e.target.value.trim(); refilter(); }, 120);
  });
  el("cardSearchClear").addEventListener("click", () => { el("cardSearch").value = ""; el("cardSearchClear").hidden = true; el("cardSearch").focus(); filters.query = ""; refilter(); });
  el("cardSort").addEventListener("change", (e) => { filters.sort = e.target.value; refilter(); });
  el("cardTime").addEventListener("change", (e) => { filters.time = e.target.value; refilter(); });
  el("cardClearFilters").addEventListener("click", clearFilters);
  el("cardsEmptyClear").addEventListener("click", clearFilters);
  el("collectionSelect").addEventListener("change", (e) => {
    applyAutoCollection(Number(e.target.value), handlers.setPage);
    if (mode === "cards") { applyFiltered({ preserve: false, render: true }); renderCards(); }
  });
  document.addEventListener("keydown", (e) => {
    if (mode !== "cards" || el("modalOverlay").style.display !== "none" || e.target.matches?.("input, select, textarea") || e.target.closest?.(".dd-wrap")) return;
    // Wheel-only shortcuts must not fire against the hidden wheel
    // (digits launch, Space/S spin, G/C/T drive the wheel stage).
    // W is intentionally NOT intercepted: Gaming Wrapped is an
    // application-wide shortcut owned by app.js (openWrapped),
    // which must work in Cards View too. Arrows navigate cards;
    // Tab/Q/E collection cycling stay live via app.js.
    const wheelOnly = e.key === " " || /^[1-9]$/.test(e.key) || ["s", "g", "c", "t"].includes(e.key.toLowerCase());
    if (wheelOnly && !e.target.closest?.("button")) { e.preventDefault(); e.stopPropagation(); return; }
    const delta = ["ArrowRight", "ArrowDown"].includes(e.key) ? 1 : ["ArrowLeft", "ArrowUp"].includes(e.key) ? -1 : 0;
    if (!delta || !state.visibleGames.length) return;
    e.preventDefault(); e.stopPropagation();
    selectGame(state.visibleGames[(selectedIndex() + delta + state.visibleGames.length) % state.visibleGames.length], { scroll: true });
  }, true);
  loadFirstSeen();
  document.addEventListener("radial-companions-changed", () => { if (mode === "cards") { applyFiltered({ preserve: true, render: true }); renderCards(); } });
  let stored = null; try { stored = localStorage.getItem("radial-display-mode"); } catch { /* ignore */ }
  if (stored === "cards") setDisplayMode("cards", { save: false });
  setInterval(() => {
    // Each sync step is isolated: a failure in first-seen or the
    // collection selector must never block the render sync below.
    try { registerFirstSeen(); } catch { /* retried next tick */ } try { syncCollectionSelect(); } catch { /* retried next tick */ }
    if (!userSwitchedMode && state.prefs?.displayMode && norm(state.prefs.displayMode) !== mode) setDisplayMode(state.prefs.displayMode, { save: false });
    const sig = signature();
    if (sig !== lastSig) {
      lastSig = sig;
      // Cards filtering is applied ONLY while Cards View is active:
      // in wheel mode the wheel owns visibleGames, ordering and
      // selection, and background media resolutions must not reshuffle
      // them mid-hover or mid-spin.
      if (mode === "cards") { applyFiltered({ preserve: true, render: false }); renderCards(); }
    }
  }, 600);
}
