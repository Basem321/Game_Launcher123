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
  applyAccent(state.uiTheme.accent || "#F33156");
}

export function applyWheelStyle(wheel) {
  const accent = state.themeOverride?.accent || wheel?.accent || state.uiTheme.accent || "#F33156";
  applyAccent(accent);
  const center = String(wheel?.center || "close").toLowerCase();
  const title = document.getElementById("centerTitle");
  const sub = document.getElementById("centerSub");
  const dice = document.getElementById("centerDice");
  const isGamble = center === "gamble";
  dice.style.display = isGamble ? "block" : "none";
  title.style.display = isGamble ? "none" : "block";
  title.textContent = center === "back" ? "BACK" : wheel?.name || "Games";
  sub.textContent = isGamble ? "GAMBLE" : center === "back" ? "PREVIOUS" : `${state.visibleGames.length} ITEMS`;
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
  const palette = ["#F33156", "#38BDF8", "#A855F7", "#22C55E", "#F59E0B", "#EC4899"];
  return palette[Math.floor(Math.random() * palette.length)];
}

export function toMediaUrl(value) {
  const path = String(value || "");
  if (!path || /^(?:https?:|data:|blob:|asset:)/i.test(path)) return path;
  return window.RadialBridge.convertFileSrc(path);
}
