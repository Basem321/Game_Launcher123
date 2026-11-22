import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';

const canvas = document.querySelector('#scene');
const readout = document.querySelector('#readout');
let renderer;
let scene;
let camera;
let mixer;
let raf = 0;
let frames = 0;
let lastMetric = 0;
let lastSent = 0;
let disposed = false;

function send(type, data = {}) {
  window.chrome?.webview?.postMessage({ type, ...data });
}

function resize() {
  if (!renderer || !camera) return;
  const pixelRatio = Math.min(window.devicePixelRatio || 1, 2);
  renderer.setPixelRatio(pixelRatio);
  renderer.setSize(window.innerWidth, window.innerHeight, false);
  camera.aspect = window.innerWidth / Math.max(1, window.innerHeight);
  camera.updateProjectionMatrix();
}

function setLoop(running) {
  if (!running) {
    cancelAnimationFrame(raf);
    raf = 0;
    return;
  }
  if (!raf && !disposed) raf = requestAnimationFrame(render);
}

function render(now) {
  raf = requestAnimationFrame(render);
  mixer?.update(Math.min(0.05, (now - (render.previous || now)) / 1000));
  render.previous = now;
  renderer.render(scene, camera);
  frames++;

  if (now - lastMetric >= 1000) {
    const fps = frames * 1000 / (now - lastMetric || 1);
    readout.textContent = `Idle · ${fps.toFixed(0)} FPS · Three.js ${THREE.REVISION}`;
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
  if (scene) {
    scene.traverse(object => {
      object.geometry?.dispose?.();
      const materials = Array.isArray(object.material) ? object.material : [object.material];
      for (const material of materials) {
        if (!material) continue;
        for (const value of Object.values(material))
          if (value?.isTexture) value.dispose();
        material.dispose?.();
      }
    });
  }
  renderer?.dispose();
}

async function start() {
  const started = performance.now();
  renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true, powerPreference: 'low-power' });
  renderer.setClearColor(0x000000, 0);
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  scene = new THREE.Scene();
  camera = new THREE.PerspectiveCamera(30, 1, 0.1, 100);
  camera.position.set(0, 2.6, 9);
  camera.lookAt(0, 1.25, 0);
  scene.add(new THREE.HemisphereLight(0xdceaff, 0x37304b, 2.1));
  const key = new THREE.DirectionalLight(0xffe6c7, 2.4);
  key.position.set(-3, 6, 5);
  scene.add(key);

  const response = await fetch('./character.json');
  if (!response.ok) throw new Error(`character.json returned ${response.status}`);
  const definition = await response.json();
  if (!definition.model || !definition.clips?.idle || !definition.tuning)
    throw new Error('character.json is missing model, clips.idle, or tuning');

  const gltf = await new GLTFLoader().loadAsync(new URL(definition.model, location.href).href);
  const clip = gltf.animations.find(candidate => candidate.name === definition.clips.idle);
  if (!clip) throw new Error(`Missing idle clip: ${definition.clips.idle}`);

  const bounds = new THREE.Box3().setFromObject(gltf.scene);
  const height = Math.max(0.001, bounds.getSize(new THREE.Vector3()).y);
  const cameraHeight = 2 * camera.position.z * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2));
  const fit = cameraHeight * 0.55 / height * Number(definition.tuning.scale || 1);
  const character = new THREE.Group();
  character.scale.setScalar(fit);
  character.rotation.y = THREE.MathUtils.degToRad(Number(definition.tuning.yawDegrees || 0));
  character.position.y = -bounds.min.y * fit;
  character.add(gltf.scene);
  scene.add(character);

  const shadow = new THREE.Mesh(
    new THREE.CircleGeometry(0.62, 32),
    new THREE.MeshBasicMaterial({ color: 0x05030b, transparent: true, opacity: 0.22, depthWrite: false })
  );
  shadow.rotation.x = -Math.PI / 2;
  shadow.scale.set(1, 0.42, 1);
  shadow.position.y = 0.008;
  scene.add(shadow);

  mixer = new THREE.AnimationMixer(gltf.scene);
  mixer.clipAction(clip).play();
  resize();
  window.addEventListener('resize', resize);
  document.addEventListener('visibilitychange', () => setLoop(!document.hidden));
  window.addEventListener('pagehide', dispose, { once: true });
  lastMetric = performance.now();
  readout.textContent = 'RobotExpressive · Idle · starting renderer…';
  send('mascot.ready', { loadMs: performance.now() - started, triangles: renderer.info.render.triangles });
  setLoop(!document.hidden);
}

start().catch(error => {
  readout.textContent = 'Mascot unavailable';
  send('mascot.error', { message: String(error?.message || error) });
  renderer?.dispose();
});
