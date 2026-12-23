// Lightweight Canvas 2D pulse strip for "Lower the Ping!" Local Anti-Spike Mode.
// Honest monitoring indicator ONLY: it draws a static hairline at rest and
// never fabricates latency ms, ping values, heartbeat motion, or spike bursts.
// It only animates a short decay trace after `pushLowerPingEvent(level)` is
// given a real Guard event, then stops rAF and returns to the static line.
import { getFxMode, isFxPaused, registerFxSubscriber } from "./fx-controller.js";

const MAX_SAMPLES = 48;
const FRAME_INTERVAL_MS = 80;
const PEAK_DECAY = 0.55;
const FLAT_TAIL_FRAMES = 10;

let canvas = null;
let ctx = null;
let resizeObs = null;
let rafId = 0;
let guardActive = false;
let widthCss = 120;
let heightCss = 28;
let peak = 0;
let flatTail = 0;
let lastTick = 0;
const samples = [];

function readAccentRgb() {
  const raw = getComputedStyle(document.documentElement).getPropertyValue("--accent-rgb").trim();
  return /^\d+\s*,\s*\d+\s*,\s*\d+$/.test(raw) ? raw : "225, 29, 72";
}

function drawStaticBaseline() {
  if (!ctx) return;
  ctx.clearRect(0, 0, widthCss, heightCss);
  const rgb = readAccentRgb();
  const mid = heightCss * 0.55;
  ctx.strokeStyle = guardActive ? `rgba(${rgb}, 0.52)` : "rgba(146, 155, 170, 0.24)";
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.moveTo(0, mid);
  ctx.lineTo(widthCss, mid);
  ctx.stroke();
}

function redraw() {
  if (samples.length) drawFrame();
  else drawStaticBaseline();
}

function sizeCanvas() {
  if (!canvas) return;
  const rect = canvas.getBoundingClientRect();
  widthCss = Math.max(40, Math.round(rect.width || 120));
  heightCss = Math.max(20, Math.round(rect.height || 28));
  const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
  canvas.width = Math.round(widthCss * dpr);
  canvas.height = Math.round(heightCss * dpr);
  ctx = canvas.getContext("2d");
  if (ctx) ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  redraw();
}

function drawFrame() {
  if (!ctx) return;
  ctx.clearRect(0, 0, widthCss, heightCss);
  const rgb = readAccentRgb();
  const mid = heightCss * 0.55;
  const amp = heightCss * 0.34;
  // Subtle baseline guide behind the real event trace.
  ctx.strokeStyle = `rgba(${rgb}, 0.18)`;
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(0, mid);
  ctx.lineTo(widthCss, mid);
  ctx.stroke();
  if (samples.length < 2) return;
  const stepX = widthCss / (MAX_SAMPLES - 1);
  const grad = ctx.createLinearGradient(0, 0, widthCss, 0);
  grad.addColorStop(0, `rgba(${rgb}, 0.08)`);
  grad.addColorStop(0.7, `rgba(${rgb}, 0.72)`);
  grad.addColorStop(1, "rgba(244, 63, 94, 0.98)");
  ctx.strokeStyle = grad;
  ctx.lineWidth = 1.5;
  ctx.lineJoin = "round";
  ctx.lineCap = "round";
  ctx.beginPath();
  const startOffset = MAX_SAMPLES - samples.length;
  for (let i = 0; i < samples.length; i += 1) {
    const x = (startOffset + i) * stepX;
    const y = mid - samples[i] * amp;
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.stroke();
}

function stopAnimation(clearTrace) {
  if (rafId && typeof cancelAnimationFrame === "function") cancelAnimationFrame(rafId);
  rafId = 0;
  lastTick = 0;
  if (clearTrace) {
    samples.length = 0;
    peak = 0;
    flatTail = 0;
  }
}

function loop(now) {
  rafId = 0;
  if (!guardActive || isFxPaused() || getFxMode() === "off") {
    stopAnimation(true);
    drawStaticBaseline();
    return;
  }
  if (!lastTick || now - lastTick >= FRAME_INTERVAL_MS) {
    lastTick = now;
    const value = peak;
    peak *= PEAK_DECAY;
    if (peak < 0.04) peak = 0;
    samples.push(value);
    if (samples.length > MAX_SAMPLES) samples.shift();
    flatTail = peak > 0 ? 0 : flatTail + 1;
    drawFrame();
  }
  if (peak <= 0 && flatTail >= FLAT_TAIL_FRAMES) {
    stopAnimation(true);
    drawStaticBaseline();
    return;
  }
  if (typeof requestAnimationFrame === "function") rafId = requestAnimationFrame(loop);
}

function startEventLoop() {
  if (!canvas || !ctx || rafId) return;
  if (!guardActive || isFxPaused() || getFxMode() === "off") return;
  if (typeof requestAnimationFrame !== "function") {
    samples.push(peak);
    if (samples.length > MAX_SAMPLES) samples.shift();
    peak = 0;
    drawFrame();
    return;
  }
  lastTick = 0;
  rafId = requestAnimationFrame(loop);
}

function syncLoop() {
  const unavailable = !canvas || !ctx || !guardActive || isFxPaused() || getFxMode() === "off";
  if (unavailable) {
    stopAnimation(true);
    drawStaticBaseline();
    return;
  }
  if (peak > 0 || samples.length) startEventLoop();
  else drawStaticBaseline();
}

export function setLowerPingPulseActive(active) {
  guardActive = Boolean(active);
  if (!guardActive) stopAnimation(true);
  syncLoop();
}

/// Push a real normalized Guard event peak (0..1). No synthetic events are
/// generated anywhere in this module; nothing animates without this call.
export function pushLowerPingEvent(magnitude = 0.7) {
  const clamped = Math.max(0, Math.min(1, Number(magnitude) || 0));
  if (clamped <= 0 || !guardActive || isFxPaused() || getFxMode() === "off") return;
  peak = Math.max(peak, clamped);
  flatTail = 0;
  startEventLoop();
}

export function initLowerPingPulse() {
  canvas = document.getElementById("lowerPingPulse");
  if (!canvas || typeof canvas.getContext !== "function") return;
  sizeCanvas();
  if (typeof ResizeObserver === "function") {
    resizeObs?.disconnect();
    resizeObs = new ResizeObserver(sizeCanvas);
    resizeObs.observe(canvas);
  }
  registerFxSubscriber({ onStateChange: () => syncLoop() });
  // Safe read-only hook for future live Guard event streams.
  window.RadialLowerPingPulse = { pushEvent: pushLowerPingEvent };
  syncLoop();
}
