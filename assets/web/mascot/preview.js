import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { MascotScene } from './mascot-scene.js';

const stage = document.querySelector('#stage');
const mockOverlay = document.querySelector('#mockOverlay');
const hud = document.querySelector('#hud');
const slidersRoot = document.querySelector('#sliders');
const jsonOut = document.querySelector('#jsonOut');
const statusEl = document.querySelector('#status');

let mascot;
let definition;
let sequenceTimer = 0;

function layoutMetrics() {
  const w = window.innerWidth;
  const h = window.innerHeight;
  const r = Math.min(260, Math.max(150, Math.min(w, h) * 0.28));
  const cx = w * 0.54;
  const cy = h * 0.45;
  const button = { x: cx - 75, y: cy + r + 42, w: 150, h: 36 };
  return { viewport: { w, h, dpr: window.devicePixelRatio || 1 }, wheel: { cx, cy, r }, button };
}

function drawMockWheel(impactFlash = false) {
  const ctx = mockOverlay.getContext('2d');
  const { viewport, wheel, button } = layoutMetrics();
  mockOverlay.width = viewport.w;
  mockOverlay.height = viewport.h;
  ctx.clearRect(0, 0, viewport.w, viewport.h);
  ctx.strokeStyle = '#7c3aed88';
  ctx.lineWidth = 3;
  ctx.beginPath();
  ctx.arc(wheel.cx, wheel.cy, wheel.r, 0, Math.PI * 2);
  ctx.stroke();
  ctx.fillStyle = impactFlash ? '#9333ea' : '#2e1065cc';
  ctx.strokeStyle = '#c084fc';
  ctx.fillRect(button.x, button.y, button.w, button.h);
  ctx.strokeRect(button.x, button.y, button.w, button.h);
  ctx.fillStyle = '#f3e8ff';
  ctx.font = '13px Segoe UI, sans-serif';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText('Surprise Me', button.x + button.w / 2, button.y + button.h / 2);
}

function buildSliders() {
  const specs = [
    { key: 'strideRatio', label: 'strideRatio', min: 0.3, max: 1.4, step: 0.02, get: () => definition.walk.strideRatio, set: v => { definition.walk.strideRatio = v; } },
    { key: 'speedRatio', label: 'speedRatio', min: 0.5, max: 3.0, step: 0.05, get: () => definition.walk.speedRatio, set: v => { definition.walk.speedRatio = v; } },
    { key: 'fadeSeconds', label: 'fadeSeconds', min: 0.15, max: 0.25, step: 0.01, get: () => definition.fadeSeconds, set: v => { definition.fadeSeconds = v; } },
    { key: 'hitStopSeconds', label: 'hitStop (s)', min: 0.0, max: 0.15, step: 0.01, get: () => definition.timing.hitStopSeconds, set: v => { definition.timing.hitStopSeconds = v; } },
    { key: 'yawSmoothSeconds', label: 'yawSmooth (s)', min: 0.03, max: 0.4, step: 0.01, get: () => definition.timing.yawSmoothSeconds, set: v => { definition.timing.yawSmoothSeconds = v; } }
  ];
  for (const s of specs) {
    const row = document.createElement('div');
    row.className = 'row';
    const val = document.createElement('span');
    const input = document.createElement('input');
    input.type = 'range';
    input.min = s.min;
    input.max = s.max;
    input.step = s.step;
    input.value = s.get();
    val.textContent = Number(input.value).toFixed(2);
    input.addEventListener('input', () => {
      const n = Number(input.value);
      s.set(n);
      val.textContent = n.toFixed(2);
      refreshJsonPreview();
    });
    const label = document.createElement('span');
    label.textContent = s.label;
    row.append(label, input, val);
    slidersRoot.append(row);
  }
}

function refreshJsonPreview() {
  jsonOut.value = JSON.stringify({
    fadeSeconds: Number(definition.fadeSeconds.toFixed(2)),
    walk: {
      strideRatio: Number(definition.walk.strideRatio.toFixed(2)),
      speedRatio: Number(definition.walk.speedRatio.toFixed(2))
    },
    timing: {
      hitStopSeconds: Number(definition.timing.hitStopSeconds.toFixed(2)),
      yawSmoothSeconds: Number(definition.timing.yawSmoothSeconds.toFixed(2))
    }
  }, null, 2);
}

function updateHud(state) {
  if (!state) return;
  hud.innerHTML =
    `step: <b>${state.step}</b><br>` +
    `clip: ${state.clip}<br>` +
    `timeScale: ${state.timeScale.toFixed(3)} | weight: ${state.weight.toFixed(2)}<br>` +
    `running: ${state.running} | t: ${state.clipTime.toFixed(2)}s<br>` +
    `yaw: ${state.yawDeg.toFixed(1)}°<br>` +
    `pacing: ${Math.round(state.refreshHz)}Hz / ${state.cadenceN}x (${state.meanMs.toFixed(1)}±${state.stdDevMs.toFixed(2)}ms)`;
}

function runFullSequence() {
  clearTimeout(sequenceTimer);
  const queue = ['enter', 'reach', 'push', 'walkAway', 'wait', 'react', 'exit'];
  let idx = 0;
  const next = () => {
    if (idx >= queue.length) return;
    const step = queue[idx++];
    mascot.play(step, { requestId: idx });
    if (step === 'wait') sequenceTimer = setTimeout(next, 2200);
  };
  mascot.onStepDonePreview = () => { if (idx < queue.length && queue[idx - 1] !== 'wait') next(); };
  next();
}

async function init() {
  definition = await (await fetch('./character.json')).json();
  const renderer = new THREE.WebGLRenderer({ canvas: stage, alpha: true, antialias: false, powerPreference: 'low-power' });
  renderer.setClearColor(0x000000, 0);
  const gltf = await new GLTFLoader().loadAsync('./character.glb');
  mascot = new MascotScene(THREE, renderer, gltf, definition, { maxFps: 60, pixelRatio: 1.5, antialias: false, capture: false }, () => {});
  mascot.onAfterRender = updateHud;
  mascot.onMessageOut = msg => {
    if (msg.type === 'mascot.event') {
      statusEl.textContent = `event: ${msg.name}`;
      if (msg.name === 'impact') { drawMockWheel(true); setTimeout(() => drawMockWheel(false), 140); }
    } else if (msg.type === 'mascot.stepDone') {
      mascot.onStepDonePreview?.(msg.step);
    }
  };

  const applyLayout = () => {
    const m = layoutMetrics();
    drawMockWheel(false);
    mascot.setup({ ...m, spinDirection: 'cw' });
  };
  applyLayout();
  window.addEventListener('resize', applyLayout);

  buildSliders();
  refreshJsonPreview();
  statusEl.textContent = 'Ready (no bridge)';

  document.querySelectorAll('#stepButtons [data-step]').forEach(btn => {
    btn.addEventListener('click', () => {
      clearTimeout(sequenceTimer);
      mascot.onStepDonePreview = null;
      mascot.play(btn.dataset.step, { requestId: 1 });
    });
  });
  document.querySelector('#pokeBtn').addEventListener('click', () => mascot.poke());
  document.querySelector('#runSeqBtn').addEventListener('click', runFullSequence);
  document.querySelector('#copyJsonBtn').addEventListener('click', async () => {
    try { await navigator.clipboard.writeText(jsonOut.value); statusEl.textContent = 'Copied tuning JSON!'; }
    catch { jsonOut.select(); statusEl.textContent = 'Selected JSON (copy with Ctrl+C)'; }
  });
}

init().catch(err => { statusEl.textContent = err.message; });
