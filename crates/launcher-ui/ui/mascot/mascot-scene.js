import { MascotAnimation } from './mascot-animation.js';
import { MascotParticles } from './mascot-particles.js';
import { collectRig, applyPointingPose, disposeSceneResources } from './mascot-rig.js';

export class MascotScene {
  constructor(THREE, renderer, gltf, definition, renderSettings, onFrame) {
    this.THREE = THREE;
    this.renderer = renderer;
    this.definition = definition;
    this.renderSettings = renderSettings;
    this.onFrame = onFrame;
    // MascotAnimation already uses this hook for stepDone/event messages. The
    // launcher hosts the mascot in an iframe, so forward those messages to its
    // parent in addition to the optional WebView2 host.
    this.onMessageOut = payload => {
      if (window.parent !== window) window.parent.postMessage(payload, location.origin);
    };
    this.scene = new THREE.Scene();
    this.camera = new THREE.PerspectiveCamera(30, 1, 0.1, 100);
    this.camera.position.set(0, 0, 9);
    this.camera.lookAt(0, 0, 0);
    this.scene.add(new THREE.HemisphereLight(0xdceaff, 0x37304b, 2.1));
    const key = new THREE.DirectionalLight(0xffe6c7, 2.4);
    key.position.set(-3, 6, 5);
    this.scene.add(key);

    this.model = gltf.scene;
    this.mixer = new THREE.AnimationMixer(this.model);
    this.clips = new Map(gltf.animations.map(clip => [clip.name, clip]));
    this.root = new THREE.Group();
    this.root.visible = false;
    this.root.add(this.model);
    this.scene.add(this.root);

    this.bounds = new THREE.Box3().setFromObject(this.model);
    this.model.position.y -= this.bounds.min.y;
    this.modelHeight = Math.max(0.001, this.bounds.getSize(new THREE.Vector3()).y);
    this.modelWidth = Math.max(0.001, this.bounds.getSize(new THREE.Vector3()).x);
    this.shadow = new THREE.Mesh(
      new THREE.CircleGeometry(0.62, 32),
      new THREE.MeshBasicMaterial({ color: 0x05030b, transparent: true, opacity: 0.22, depthWrite: false })
    );
    this.shadow.visible = false;
    this.shadow.scale.set(1, 0.42, 1);
    this.shadow.position.z = -0.08;
    this.scene.add(this.shadow);

    const rig = collectRig(this.model);
    this.morphs = rig.morphs;
    this.materialStates = rig.materialStates;
    this.bones = rig.bones;
    this.particles = new MascotParticles(THREE, this.scene);
    this.extras = { poke: false, jetpack: false, steamVapor: false };

    this.disposed = false;
    this.yawTarget = 0;
    this._lastBoundsPostAt = 0;
    this.viewport = { w: window.innerWidth, h: window.innerHeight, dpr: window.devicePixelRatio || 1 };
    this.wheel = { cx: this.viewport.w / 2, cy: this.viewport.h / 2, r: Math.min(this.viewport.w, this.viewport.h) / 2 };
    this.direction = 'cw';
    this.button = { x: this.viewport.w / 2 - 75, y: this.viewport.h - 72, w: 150, h: 36 };
    this.screenPosition = { x: this.wheel.cx, y: this.wheel.cy };
    this.worldPerPixel = 0;
    this.characterHeightPixels = 80;
    this.characterWidthPixels = 40;
    this.resize(this.viewport.w, this.viewport.h, this.viewport.dpr);
    this.animation = new MascotAnimation(this);
  }

  setup(message) {
    const viewport = message.viewport || {};
    const wheel = message.wheel || {};
    const button = message.button || {};
    this.direction = message.spinDirection === 'ccw' ? 'ccw' : 'cw';
    this.wheel = {
      cx: Number(wheel.cx) || this.viewport.w / 2,
      cy: Number(wheel.cy) || this.viewport.h / 2,
      r: Math.max(1, Number(wheel.r) || this.wheel.r)
    };
    this.button = {
      x: Number(button.x) || this.button.x,
      y: Number(button.y) || this.button.y,
      w: Math.max(1, Number(button.w) || this.button.w),
      h: Math.max(1, Number(button.h) || this.button.h)
    };
    this.resize(
      Number(viewport.w) || window.innerWidth,
      Number(viewport.h) || window.innerHeight,
      Number(viewport.dpr) || window.devicePixelRatio || 1
    );
    this.snapYaw(0, false);
    window.chrome?.webview?.postMessage({
      type: 'mascot.phase', name: 'setup', width: this.viewport.w,
      height: this.viewport.h, dpr: this.viewport.dpr,
      pixelRatio: this.renderer.getPixelRatio(), wheel: this.wheel, button: this.button
    });
  }

  resize(width, height, dpr) {
    if (this.disposed) return;
    this.viewport = { w: Math.max(1, width), h: Math.max(1, height), dpr: Math.max(1, dpr) };
    this.renderer.setPixelRatio(Math.min(this.viewport.dpr, this.renderSettings.pixelRatio));
    this.renderer.setSize(this.viewport.w, this.viewport.h, false);
    this.camera.aspect = this.viewport.w / this.viewport.h;
    this.camera.updateProjectionMatrix();
    this.worldPerPixel = 2 * this.camera.position.z * Math.tan(this.THREE.MathUtils.degToRad(this.camera.fov / 2)) / this.viewport.h;
    const scale = Math.max(0.05, Number(this.definition.tuning.scale) || 1);
    this.characterHeightPixels = Math.max(40, this.wheel.r * 0.82 * scale);
    this.characterWidthPixels = this.characterHeightPixels * this.modelWidth / this.modelHeight;
    this.root.scale.setScalar(this.characterHeightPixels * this.worldPerPixel / this.modelHeight);
    this.updateShadowAndPosition();
  }

  setVisible(value) { this.animation.setVisible(value); }
  setExtras(message) {
    this.extras = {
      poke: !!message.poke,
      jetpack: !!message.jetpack,
      steamVapor: !!message.steamVapor
    };
  }
  play(step, params) { this.animation.play(step, params); }
  poke() { this.animation.poke(); }
  cancelAngry() { this.animation.cancelAngry(); }
  abort(params) { this.animation.abort(params); }

  targetFor(step) {
    const buttonCenterX = this.button.x + this.button.w / 2;
    const buttonCenterY = this.button.y + this.button.h / 2;
    const buttonGroundY = buttonCenterY + this.characterHeightPixels * 0.45;
    const approach = { x: this.button.x - this.characterWidthPixels * 0.35, y: buttonGroundY };
    const press = { x: buttonCenterX - this.characterWidthPixels * 0.2, y: buttonGroundY };
    const reference = this.definition.tuning.referencePosition || { x: 1, y: 0.52 };
    const refX = Number(reference.x);
    const watch = {
      x: this.wheel.cx + this.wheel.r * refX + (refX >= 0 ? 1 : -1) * this.characterWidthPixels * 0.35,
      y: this.wheel.cy + this.wheel.r * Number(reference.y)
    };
    if (step === 'enter') return approach;
    if (step === 'reach' || step === 'push') return press;
    if (step === 'walkAway' || step === 'wait' || step === 'react') return watch;
    if (step === 'exit') return { x: this.screenPosition.x, y: -this.characterHeightPixels * 1.6 };
    return { x: -this.characterWidthPixels * 1.4, y: watch.y };
  }

  computeYawRadians(facingUserBlend = 0, faceLeft = false) {
    const base = Number(this.definition.tuning.yawDegrees) || 0;
    const normalDeg = (base + (this.direction === 'cw' ? 0 : 180)) * (faceLeft ? -1 : 1);
    return this.THREE.MathUtils.degToRad(normalDeg * (1 - facingUserBlend));
  }

  setYaw(facingUserBlend = 0, faceLeft = false) { this.yawTarget = this.computeYawRadians(facingUserBlend, faceLeft); }

  snapYaw(facingUserBlend = 0, faceLeft = false) {
    this.yawTarget = this.computeYawRadians(facingUserBlend, faceLeft);
    this.root.rotation.y = this.yawTarget;
  }

  updateYaw(delta) {
    const current = this.root.rotation.y;
    let diff = (this.yawTarget - current) % (Math.PI * 2);
    if (diff > Math.PI) diff -= Math.PI * 2;
    if (diff < -Math.PI) diff += Math.PI * 2;
    if (Math.abs(diff) < 0.0005) { this.root.rotation.y = this.yawTarget; return; }
    const smoothSec = Math.max(0.02, Number(this.definition.timing?.yawSmoothSeconds) || 0.15);
    const alpha = delta > 0 ? 1 - Math.exp(-delta / smoothSec) : 0.25;
    const maxStep = this.THREE.MathUtils.degToRad(19.5);
    this.root.rotation.y = current + Math.max(-maxStep, Math.min(maxStep, diff * alpha));
  }

  postBounds(canPoke) {
    const now = performance.now();
    if (canPoke && now - this._lastBoundsPostAt < 45) return;
    this._lastBoundsPostAt = now;
    const w = Math.max(44, this.characterWidthPixels * 1.35);
    const h = Math.max(60, this.characterHeightPixels * 1.15);
    const payload = {
      type: 'mascot.bounds', x: this.screenPosition.x - w * 0.5, y: this.screenPosition.y - h,
      w, h, canPoke: !!canPoke && this.root.visible
    };
    if (window.parent !== window) window.parent.postMessage(payload, location.origin);
    window.chrome?.webview?.postMessage(payload);
  }

  screenToWorld(position) {
    return {
      x: (position.x - this.viewport.w / 2) * this.worldPerPixel,
      y: (this.viewport.h / 2 - position.y) * this.worldPerPixel
    };
  }

  updateShadowAndPosition() {
    const world = this.screenToWorld(this.screenPosition);
    this.root.position.set(world.x, world.y, 0);
    this.shadow.position.set(world.x, world.y - this.characterHeightPixels * this.worldPerPixel * 0.06, -0.08);
    const radius = Math.max(0.4, this.characterWidthPixels * this.worldPerPixel * 0.48);
    this.shadow.scale.set(radius, radius * 0.42, 1);
  }

  setMorph(name, weight) {
    if (!name) return;
    for (const object of this.morphs) {
      const index = object.morphTargetDictionary?.[name];
      if (index !== undefined) object.morphTargetInfluences[index] = weight;
    }
  }

  applyFade(progress) {
    const opacity = Math.max(0, 1 - progress);
    for (const [material, state] of this.materialStates) {
      material.transparent = true;
      material.opacity = state.opacity * opacity;
    }
  }

  resetMaterialOpacity() {
    for (const [material, state] of this.materialStates) {
      material.opacity = state.opacity;
      material.transparent = state.transparent;
    }
    this.setAngryTint(0);
  }

  setAngryTint(amount) {
    const t = Math.max(0, Math.min(1, amount));
    const angryColor = new this.THREE.Color(0xff2020);
    const angryEmissive = new this.THREE.Color(0x5a0606);
    for (const [material, state] of this.materialStates) {
      if (material.color && state.color) material.color.copy(state.color).lerp(angryColor, t * 0.78);
      if (material.emissive && state.emissive) material.emissive.copy(state.emissive).lerp(angryEmissive, t);
    }
  }

  applyPointingPose(strength, elapsed) {
    applyPointingPose(this.THREE, this.root, this.bones, strength, elapsed);
  }

  updateSteam(delta, emitting) {
    if (!this.extras.steamVapor) return;
    this.particles.updateSteam(delta, emitting, this.bones.Head, this.root.position, this.root.scale, this.characterWidthPixels * this.worldPerPixel);
  }

  updateJetpack(delta, emitting) {
    if (!this.extras.jetpack) return;
    this.particles.updateJetpack(delta, emitting, this.bones.Torso, this.root.position, this.root.scale, this.characterWidthPixels * this.worldPerPixel);
  }

  dispose() {
    if (this.disposed) return;
    this.disposed = true;
    this.particles.dispose();
    this.animation.dispose();
    this.mixer.uncacheRoot(this.model);
    disposeSceneResources(this.scene, this.renderer, this.materialStates);
    this.root.clear();
    this.scene.clear();
  }
}
