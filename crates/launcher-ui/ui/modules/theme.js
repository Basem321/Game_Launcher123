import { state } from "./state.js";

export function applyUiTheme(theme) {
  if (theme && typeof theme === "object") state.uiTheme = { ...state.uiTheme, ...theme };
  const root = document.documentElement.style;
  const centerR = Math.max(48, Math.min(130, Number(state.uiTheme.centerRadius) || 82));
  const innerR = centerR + Math.max(2, Math.min(28, Number(state.uiTheme.innerGap) || 10));
  const fontScale = Math.max(0.75, Math.min(1.5, Number(state.uiTheme.fontScale) || 1));
  const dimAlpha = Math.max(0.1, Math.min(0.85, Number(state.uiTheme.dimAlpha) || 0.48));
  root.setProperty("--font-scale", String(fontScale));
  root.setProperty("--dim-alpha", String(dimAlpha));
  if (state.uiTheme.fontFamily) document.body.style.fontFamily = state.uiTheme.fontFamily;
  state.uiTheme.centerR = centerR;
  state.uiTheme.innerR = innerR;
  state.uiTheme.outerR = Math.max(innerR + 95, 224);
  state.uiTheme.iconR = Math.round((innerR + state.uiTheme.outerR) * 0.48);
  state.uiTheme.labelR = Math.round((innerR + state.uiTheme.outerR) * 0.56);
  const openEase = Math.max(0.5, Math.min(8, Number(state.uiTheme.openEase) || 3));
  const animSpeed = Math.max(0.4, Math.min(3, Number(state.uiTheme.animSpeed) || 1));
  document.documentElement.style.setProperty("--wheel-open-ms", `${Math.round((280 / openEase) * (1 / animSpeed))}ms`);
  applyAccent(state.uiTheme.accent || "#E11D48");
}

export function applyWheelStyle(wheel) {
  const accent = state.themeOverride?.accent || wheel?.accent || state.uiTheme.accent || "#E11D48";
  applyAccent(accent);
  const center = String(wheel?.center || "close").toLowerCase();
  const title = document.getElementById("centerTitle");
  const sub = document.getElementById("centerSub");
  const dice = document.getElementById("centerDice");
  const isGamble = center === "gamble";
  if (dice) dice.style.display = isGamble ? "block" : "none";
  if (title) {
    title.style.display = isGamble ? "none" : "block";
    title.textContent = center === "back" ? "BACK" : wheel?.name || "Games";
  }
  if (sub) {
    sub.textContent = isGamble ? "GAMBLE" : center === "back" ? "PREVIOUS" : `${state.visibleGames.length} ITEMS`;
  }
}

export function applyAccent(accent) {
  if (!/^#[0-9a-fA-F]{6}$/.test(accent || "")) return;
  document.documentElement.style.setProperty("--accent", accent);
  const n = parseInt(accent.slice(1), 16);
  document.documentElement.style.setProperty("--accent-rgb", `${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}`);
}

export function escapeHtml(value) {
  return String(value ?? "").replace(/[&<>"']/g, (ch) => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;",
  })[ch]);
}

export function randomAccent() {
  const palette = ["#E11D48", "#38BDF8", "#A855F7", "#22C55E", "#F59E0B", "#EC4899"];
  return palette[Math.floor(Math.random() * palette.length)];
}

/// Bottom status bar: real values only (discovered games, distinct provider
/// sources, last successful scan time tracked in-session).
export function updateStatusBar() {
  const gamesEl = document.getElementById("statusGames");
  const sourcesEl = document.getElementById("statusSources");
  const updatedEl = document.getElementById("statusUpdated");
  if (!gamesEl || !sourcesEl || !updatedEl) return;
  const all = state.games.length ? state.games : state.visibleGames;
  gamesEl.textContent = `${all.length} games discovered`;
  const sources = new Set(all.map((g) => String(g?.Source || "").trim()).filter(Boolean));
  sourcesEl.textContent = sources.size ? `${sources.size} sources connected` : "Local library";
  updatedEl.textContent = state.libraryUpdatedAt
    ? `Library updated ${new Date(state.libraryUpdatedAt).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`
    : "Library loaded";
}

export function toMediaUrl(value) {
  const path = String(value || "").trim();
  if (!path) return path;
  // BUG-106: remote metadata may only contribute http(s) media or
  // raster/SVG *image* data URLs. data:text/html, blob:, javascript:
  // and other schemes from untrusted providers are refused (empty).
  if (/^https?:\/\//i.test(path)) return path;
  if (/^data:image\/(?:png|jpe?g|gif|webp|avif|bmp|x-icon|vnd\.microsoft\.icon)[;,]/i.test(path)) return path;
  if (/^data:image\/svg\+xml[;,]/i.test(path)) return path;
  if (/^(?:data:|blob:|javascript:)/i.test(path)) return "";
  return window.RadialBridge.convertFileSrc(path);
}

export function updateCenterHub(game, iconUrl) {
  const centerHub = document.getElementById("centerHub");
  if (!centerHub) return;
  const centerMode = String(state.activeWheel.center || "close").toLowerCase();
  centerHub.dataset.mode = centerMode;
  if (centerMode === "back") {
    centerHub.title = "Back";
    centerHub.setAttribute("aria-label", "Back");
    centerHub.innerHTML = '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m14.5 5-7 7 7 7M8 12h11" stroke="var(--accent-bright)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>';
    return;
  }
  const title = game?.Name ? `Launch ${game.Name}` : "Radial Launcher";
  centerHub.title = title;
  centerHub.setAttribute("aria-label", title);
  if (iconUrl) {
    centerHub.innerHTML = `<img src="${escapeHtml(iconUrl)}" alt="" draggable="false" />`;
  } else {
    centerHub.innerHTML = '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M12 2.5 14.6 9.4 21.5 12l-6.9 2.6L12 21.5l-2.6-6.9L2.5 12l6.9-2.6Z" fill="var(--accent-bright)"/></svg>';
  }
}

export function wedgeBounds(cx, cy, inner, outer, a0, a1, polarFn) {
  const pts = [];
  for (const r of [inner, (inner + outer) / 2, outer]) {
    for (const a of [a0, (a0 + a1) / 2, a1]) pts.push(polarFn(cx, cy, r, a));
  }
  const xs = pts.map((p) => p[0]);
  const ys = pts.map((p) => p[1]);
  const pad = 4;
  const x = Math.min(...xs) - pad;
  const y = Math.min(...ys) - pad;
  return { x, y, w: Math.max(...xs) - x + pad, h: Math.max(...ys) - y + pad };
}

export function wrapSliceLabel(name, count) {
  const clean = String(name || "").trim();
  const maxLine = count <= 4 ? 16 : count <= 6 ? 13 : 11;
  if (clean.length <= maxLine) return [clean];
  const words = clean.split(/\s+/);
  let line1 = "";
  let idx = 0;
  while (idx < words.length && (line1 ? `${line1} ${words[idx]}` : words[idx]).length <= maxLine) {
    line1 = line1 ? `${line1} ${words[idx]}` : words[idx];
    idx += 1;
  }
  if (!line1) {
    line1 = clean.slice(0, maxLine);
    const rest = clean.slice(maxLine).trim();
    return rest ? [line1, rest.slice(0, maxLine)] : [line1];
  }
  const rest = words.slice(idx).join(" ");
  if (!rest) return [line1];
  return [line1, rest.length > maxLine + 2 ? `${rest.slice(0, maxLine + 1)}…` : rest];
}
