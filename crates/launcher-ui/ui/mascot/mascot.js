import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { MascotScene } from './mascot-scene.js';

const canvas = document.querySelector('#scene');
const readout = document.querySelector('#readout');
const startedAt = performance.now();
const query = new URLSearchParams(location.search);
const debug = query.get('debug') === '1';
const profile = query.get('profile') || 'default';
const renderSettings = {
  maxFps: 60,
  pixelRatio: 1.5,
  antialias: false,
  capture: query.get('capture') === '1',
  ...(profile === 'baseline' ? { maxFps: 0, pixelRatio: 2, antialias: true } : {}),
  ...(profile === 'no-fps-cap' ? { maxFps: 0 } : {}),
  ...(profile === 'no-dpr-cap' ? { pixelRatio: 2 } : {}),
  ...(profile === 'antialias-on' ? { antialias: true } : {})
};
readout.hidden = !debug;

let renderer;
let mascot;
let disposed = false;
let firstFrameSent = false;
let lastMetricAt = performance.now();
let metricFrames = 0;

function send(type, data = {}) {
  const payload = { type, ...data };
  if (window.parent !== window) window.parent.postMessage(payload, location.origin);
  window.chrome?.webview?.postMessage(payload);
}

function moduleTimings() {
  const resources = performance.getEntriesByType('resource')
    .filter(entry => new URL(entry.name).pathname.includes('/lib/') && entry.name.endsWith('.js'));
  const start = resources.length ? Math.min(...resources.map(entry => entry.startTime)) : 0;
  const end = resources.length ? Math.max(...resources.map(entry => entry.responseEnd)) : 0;
  return { moduleCount: resources.length, moduleWallMs: Math.max(0, end - start) };
}

function validateDefinition(definition, animations) {
  if (!definition.model || !definition.clips || !definition.steps || !definition.tuning)
    throw new Error('character.json is missing model, clips, steps, or tuning');
  const available = new Set(animations.map(animation => animation.name));
  for (const [key, name] of Object.entries(definition.clips)) {
    if (!available.has(name)) throw new Error(`Missing clip ${key}: ${name}`);
  }
  for (const [step, key] of Object.entries(definition.steps)) {
    if (!definition.clips[key]) throw new Error(`Step ${step} references unknown clip key ${key}`);
  }
  if (!definition.clips[definition.steps.push] || !definition.clips[definition.steps.wait])
    throw new Error('character.json must map push and wait to clips');
}

async function start() {
  const definitionResponse = await fetch('./character.json');
  if (!definitionResponse.ok) throw new Error(`character.json returned ${definitionResponse.status}`);
  const definition = await definitionResponse.json();

  const rendererStarted = performance.now();
  renderer = new THREE.WebGLRenderer({
    canvas,
    alpha: true,
    antialias: renderSettings.antialias,
    powerPreference: 'low-power'
  });
  renderer.setClearColor(0x000000, 0);
  const rendererMs = performance.now() - rendererStarted;
  send('mascot.phase', { name: 'renderer-created', elapsedMs: rendererMs });

  const modelStarted = performance.now();
  const gltf = await new GLTFLoader().loadAsync(new URL(definition.model, location.href).href);
  const modelMs = performance.now() - modelStarted;
  validateDefinition(definition, gltf.animations);
  mascot = new MascotScene(THREE, renderer, gltf, definition, renderSettings, onFrame);
  mascot.root.visible = true;
  renderer.compile(mascot.scene, mascot.camera);
  mascot.root.visible = false;
  window.addEventListener('resize', onResize);
  window.addEventListener('pagehide', dispose, { once: true });
  document.addEventListener('visibilitychange', onVisibilityChange);
  window.addEventListener('message', onMessage);
  window.chrome?.webview?.addEventListener('message', onMessage);
  window.mascotDispose = dispose;

  const modules = moduleTimings();
  send('mascot.ready', {
    modelMs,
    rendererMs,
    moduleCount: modules.moduleCount,
    moduleWallMs: modules.moduleWallMs,
    totalMs: performance.now() - startedAt,
    triangles: renderer.info.render.triangles,
    fpsCap: renderSettings.maxFps,
    pixelRatioCap: renderSettings.pixelRatio,
    antialias: renderSettings.antialias,
    documentHidden: document.hidden,
    profile
  });
}

function onMessage(event) {
  const message = event.data || {};
  try {
    if (message.type === 'mascot.setup') mascot?.setup(message);
    else if (message.type === 'mascot.extras') mascot?.setExtras(message);
    else if (message.type === 'mascot.play') mascot?.play(message.step, message.params || {});
    else if (message.type === 'mascot.poke' && mascot?.extras.poke) mascot.poke();
    else if (message.type === 'mascot.cancelAngry') mascot?.cancelAngry();
    else if (message.type === 'mascot.abort') mascot?.abort(message.params || {});
    else if (message.type === 'mascot.dispose') dispose();
  } catch (error) {
    send('mascot.error', { message: String(error?.message || error) });
  }
}

function onResize() {
  mascot?.resize(window.innerWidth, window.innerHeight, window.devicePixelRatio || 1);
}

function onVisibilityChange() {
  mascot?.setVisible(!document.hidden);
}

function onFrame(fps, triangles, metrics = {}) {
  if (!firstFrameSent) {
    firstFrameSent = true;
    send('mascot.first-frame', { elapsedMs: performance.now() - startedAt });
  }
  if (debug) {
    const hz = Math.round(metrics.refreshHz || 60);
    const n = metrics.cadenceN || 1;
    const mean = (metrics.meanMs || 0).toFixed(1);
    const std = (metrics.stdDevMs || 0).toFixed(2);
    readout.textContent = `${fps.toFixed(0)} FPS (${hz}Hz/${n}x, ${mean}±${std}ms) · Three.js ${THREE.REVISION}`;
    send('mascot.metrics', { fps, triangles, refreshHz: hz, cadenceN: n, meanMs: metrics.meanMs || 0, stdDevMs: metrics.stdDevMs || 0 });
  }
}

function dispose() {
  if (disposed) return;
  disposed = true;
  window.removeEventListener('resize', onResize);
  window.removeEventListener('message', onMessage);
  document.removeEventListener('visibilitychange', onVisibilityChange);
  window.chrome?.webview?.removeEventListener('message', onMessage);
  const sceneOwnsRenderer = !!mascot;
  mascot?.dispose();
  mascot = null;
  if (renderer && !sceneOwnsRenderer) {
    renderer.dispose();
    renderer.forceContextLoss();
    renderer.domElement.width = renderer.domElement.height = 1;
  }
  send('mascot.disposed');
}

start().catch(error => {
  if (debug) readout.textContent = 'Mascot unavailable';
  send('mascot.error', { message: String(error?.message || error) });
  dispose();
});
