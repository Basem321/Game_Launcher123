import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';

const canvas = document.querySelector('#scene');
const readout = document.querySelector('#readout');
const startedAt = performance.now();
const query = new URLSearchParams(location.search);
const debug = query.get('debug') === '1';
const profile = query.get('profile') || 'default';
const settings = {
  maxFps: 60,
  pixelRatio: 1.5,
  antialias: false,
  wideOverlay: false,
  ...(profile === 'baseline' ? { maxFps: 0, pixelRatio: 2, antialias: true, wideOverlay: true } : {}),
  ...(profile === 'no-fps-cap' ? { maxFps: 0 } : {}),
  ...(profile === 'no-dpr-cap' ? { pixelRatio: 2 } : {}),
  ...(profile === 'antialias-on' ? { antialias: true } : {}),
  ...(profile === 'wide-overlay' ? { wideOverlay: true } : {})
};
readout.hidden = !debug;

let renderer;
let scene;
let camera;
let mixer;
let characterRoot;
let animationRoot;
let raf = 0;
let lastRenderAt = 0;
let nextRenderAt = 0;
let lastMetric = 0;
let lastSent = 0;
let frames = 0;
let disposed = false;
let firstFrameReported = false;

function send(type, data = {}) {
  window.chrome?.webview?.postMessage({ type, ...data });
}

function moduleTimings() {
  const resources = performance.getEntriesByType('resource')
    .filter(entry => new URL(entry.name).pathname.includes('/lib/') && entry.name.endsWith('.js'));
  const start = resources.length ? Math.min(...resources.map(entry => entry.startTime)) : 0;
  const end = resources.length ? Math.max(...resources.map(entry => entry.responseEnd)) : 0;
  return { moduleCount: resources.length, moduleWallMs: Math.max(0, end - start) };
}

function resize() {
  if (!renderer || !camera) return;
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, settings.pixelRatio));
  renderer.setSize(window.innerWidth, window.innerHeight, false);
  camera.aspect = window.innerWidth / Math.max(1, window.innerHeight);
  camera.updateProjectionMatrix();
}

function setLoop(running) {
  if (!running) {
    cancelAnimationFrame(raf);
    raf = 0;
    lastRenderAt = 0;
    nextRenderAt = 0;
    return;
  }
  if (!raf && !disposed) raf = requestAnimationFrame(render);
}

function render(now) {
  raf = requestAnimationFrame(render);
  const frameInterval = settings.maxFps > 0 ? 1000 / settings.maxFps : 0;
  if (frameInterval && nextRenderAt && now < nextRenderAt - 0.1) return;

  const deltaSeconds = lastRenderAt ? (now - lastRenderAt) / 1000 : 0;
  lastRenderAt = now;
  if (frameInterval) {
    nextRenderAt = nextRenderAt ? nextRenderAt + frameInterval : now + frameInterval;
    while (nextRenderAt <= now) nextRenderAt += frameInterval;
  }
  mixer?.update(deltaSeconds);
  renderer.render(scene, camera);
  frames++;

  if (!firstFrameReported) {
    firstFrameReported = true;
    send('mascot.first-frame', { elapsedMs: now - startedAt });
  }
  if (now - lastMetric >= 1000) {
    const fps = frames * 1000 / (now - lastMetric || 1);
    if (debug) readout.textContent = `Idle · ${fps.toFixed(0)} FPS · Three.js ${THREE.REVISION}`;
    frames = 0;
    lastMetric = now;
    if (now - lastSent >= 5000) {
      send('mascot.metrics', { fps, triangles: renderer.info.render.triangles });
      lastSent = now;
    }
  }
}

function dispose() {
  if (disposed) return;
  disposed = true;
  setLoop(false);
  window.removeEventListener('resize', resize);
  document.removeEventListener('visibilitychange', onVisibilityChange);
  mixer?.stopAllAction();
  if (mixer && animationRoot) mixer.uncacheRoot(animationRoot);

  const geometries = new Set();
  const materials = new Set();
  const textures = new Set();
  const collectTexture = value => {
    if (value?.isTexture) textures.add(value);
    else if (Array.isArray(value)) value.forEach(collectTexture);
  };
  scene?.traverse(object => {
    if (object.geometry) geometries.add(object.geometry);
    const list = Array.isArray(object.material) ? object.material : [object.material];
    for (const material of list) {
      if (!material) continue;
      materials.add(material);
      Object.values(material).forEach(collectTexture);
      Object.values(material.uniforms || {}).forEach(uniform => collectTexture(uniform?.value));
    }
    object.skeleton?.dispose?.();
  });
  if (scene?.background?.isTexture) textures.add(scene.background);
  if (scene?.environment?.isTexture) textures.add(scene.environment);
  textures.forEach(texture => texture.dispose());
  materials.forEach(material => material.dispose());
  geometries.forEach(geometry => geometry.dispose());
  if (renderer) {
    renderer.renderLists.dispose();
    renderer.dispose();
    renderer.forceContextLoss();
  }
  canvas.width = canvas.height = 1;
  renderer = scene = camera = mixer = characterRoot = animationRoot = null;
  send('mascot.disposed');
}

function onVisibilityChange() {
  setLoop(!document.hidden);
}

async function start() {
  const rendererStarted = performance.now();
  renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: settings.antialias, powerPreference: 'low-power' });
  renderer.setClearColor(0x000000, 0);
  scene = new THREE.Scene();
  camera = new THREE.PerspectiveCamera(30, 1, 0.1, 100);
  camera.position.set(0, 2.6, 9);
  camera.lookAt(0, 1.25, 0);
  scene.add(new THREE.HemisphereLight(0xdceaff, 0x37304b, 2.1));
  const key = new THREE.DirectionalLight(0xffe6c7, 2.4);
  key.position.set(-3, 6, 5);
  scene.add(key);
  resize();
  const rendererMs = performance.now() - rendererStarted;
  send('mascot.phase', { name: 'renderer-created', elapsedMs: rendererMs });

  const definitionResponse = await fetch('./character.json');
  if (!definitionResponse.ok) throw new Error(`character.json returned ${definitionResponse.status}`);
  const definition = await definitionResponse.json();
  if (!definition.model || !definition.clips?.idle || !definition.tuning)
    throw new Error('character.json is missing model, clips.idle, or tuning');

  const modelStarted = performance.now();
  const gltf = await new GLTFLoader().loadAsync(new URL(definition.model, location.href).href);
  const modelMs = performance.now() - modelStarted;
  const idleClip = gltf.animations.find(candidate => candidate.name === definition.clips.idle);
  if (!idleClip) throw new Error(`Missing idle clip: ${definition.clips.idle}`);

  animationRoot = gltf.scene;
  const bounds = new THREE.Box3().setFromObject(animationRoot);
  const height = Math.max(0.001, bounds.getSize(new THREE.Vector3()).y);
  const cameraHeight = 2 * camera.position.z * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2));
  const fit = cameraHeight * 0.55 / height * Number(definition.tuning.scale || 1);
  characterRoot = new THREE.Group();
  characterRoot.scale.setScalar(fit);
  characterRoot.rotation.y = THREE.MathUtils.degToRad(Number(definition.tuning.yawDegrees || 0));
  const reference = definition.tuning.referencePosition || { x: 0, y: 0 };
  const halfViewport = camera.position.z * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2));
  characterRoot.position.set(Number(reference.x || 0) * halfViewport * camera.aspect,
    -bounds.min.y * fit + Number(reference.y || 0) * halfViewport, 0);
  characterRoot.add(animationRoot);
  scene.add(characterRoot);

  const shadow = new THREE.Mesh(
    new THREE.CircleGeometry(0.62, 32),
    new THREE.MeshBasicMaterial({ color: 0x05030b, transparent: true, opacity: 0.22, depthWrite: false })
  );
  shadow.rotation.x = -Math.PI / 2;
  shadow.scale.set(1, 0.42, 1);
  shadow.position.set(characterRoot.position.x, 0.008, 0);
  scene.add(shadow);

  mixer = new THREE.AnimationMixer(animationRoot);
  mixer.clipAction(idleClip).play();
  window.addEventListener('resize', resize);
  document.addEventListener('visibilitychange', onVisibilityChange);
  window.addEventListener('pagehide', dispose, { once: true });
  window.mascotDispose = dispose;
  lastMetric = performance.now();
  const modules = moduleTimings();
  send('mascot.ready', {
    loadMs: modelMs,
    modelMs,
    rendererMs,
    moduleCount: modules.moduleCount,
    moduleWallMs: modules.moduleWallMs,
    totalMs: performance.now() - startedAt,
    triangles: renderer.info.render.triangles,
    fpsCap: settings.maxFps || 0,
    pixelRatioCap: settings.pixelRatio,
    antialias: settings.antialias,
    profile
  });
  setLoop(!document.hidden);
}

start().catch(error => {
  if (debug) readout.textContent = 'Mascot unavailable';
  send('mascot.error', { message: String(error?.message || error) });
  dispose();
});
