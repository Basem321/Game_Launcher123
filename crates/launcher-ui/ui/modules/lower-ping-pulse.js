// Lightweight Canvas 2D pulse strip for "Lower the Ping!" Local Anti-Spike Mode.
// Honest monitoring indicator ONLY: never fabricates latency ms, ping values,
// or random spike bursts. When Guard is active, draws a calm low-amplitude
// baseline heartbeat; real event peaks can be pushed via `pushEvent(level)`.
// Automatically halts rAF when Off, hidden, minimized, or when a game runs.
import { getFxMode, isFxPaused, registerFxSubscriber } from "./fx-controller.js";

let canvas = null;
let ctx = null;
let resizeObs = null;
let rafId = 0;
let guardActive = false;
let widthCss = 120;
let heightCss = 28;
let phase = 0;
const samples = [];
const MAX_SAMPLES = 72;
let pendingPeak = 0;

function readAccentRgb() {
  const raw = getComputedStyle(document.documentElement).getPropertyValue("--accent-rgb").trim();
  return /^\d+\s*,\s*\d+\s*,\s*\d+$/.test(raw) ? raw : "225, 29, 72";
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
  drawStaticBaseline();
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

function nextSample() {
  if (pendingPeak > 0) {
    const val = pendingPeak;
    pendingPeak *= 0.45;
    if (pendingPeak < 0.04) pendingPeak = 0;
    return val;
  }
  // Calm, steady, deterministic low-amplitude heartbeat — NOT fake ping spikes.
  phase = (phase + 0.14) % (Math.PI * 2);
  const beat = Math.sin(phase) * 0.12 + (phase > 0.4 && phase < 0.9 ? Math.sin((phase - 0.4) * Math.PI / 0.5) * 0.24 : 0);
  return beat;
}

function drawFrame() {
  if (!ctx) return;
  ctx.clearRect(0, 0, widthCss, heightCss);
  const rgb = readAccentRgb();
  const mid = heightCss * 0.55;
  const amp = heightCss * 0.34;
  // Subtle baseline guide.
  ctx.strokeStyle = `rgba(${rgb}, 0.18)`;
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(0, mid);
  ctx.lineTo(widthCss, mid);
  ctx.stroke();
  if (samples.length < 2) return;
  const stepX = widthCss / (MAX_SAMPLES - 1);
  // Soft trail gradient from transparent left to crisp crimson right.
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

let lastTick = 0;
function loop(now) {
  rafId = 0;
  if (!guardActive || isFxPaused() || getFxMode() === "off") {
    drawStaticBaseline();
    return;
  }
  // Low cadence (~12 fps) keeps CPU/GPU overhead near zero on WebView2.
  if (now - lastTick >= 80) {
    lastTick = now;
    samples.push(nextSample());
    if (samples.length > MAX_SAMPLES) samples.shift();
    drawFrame();
  }
  rafId = requestAnimationFrame(loop);
}

function syncLoop() {
  const canRaf = typeof requestAnimationFrame === "function";
  const shouldRun = canRaf && canvas && guardActive && !isFxPaused() && getFxMode() !== "off";
  if (shouldRun && !rafId) {
    lastTick = 0;
    rafId = requestAnimationFrame(loop);
  } else if (!shouldRun) {
    if (rafId && typeof cancelAnimationFrame === "function") {
      cancelAnimationFrame(rafId);
    }
    rafId = 0;
    drawStaticBaseline();
  }
}

export function setLowerPingPulseActive(active) {
  guardActive = Boolean(active);
  if (!guardActive) {
    samples.length = 0;
    pendingPeak = 0;
  }
  syncLoop();
}

/// Push a real normalized Guard event peak (0..1). No synthetic spikes are generated.
export function pushLowerPingEvent(magnitude = 0.7) {
  const clamped = Math.max(0, Math.min(1, Number(magnitude) || 0));
  if (clamped > pendingPeak) pendingPeak = clamped;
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
