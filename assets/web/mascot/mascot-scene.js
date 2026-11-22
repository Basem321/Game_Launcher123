import { MascotAnimation } from './mascot-animation.js';

export class MascotScene {
  constructor(THREE, renderer, gltf, definition, renderSettings, onFrame) {
    this.THREE = THREE;
    this.renderer = renderer;
    this.definition = definition;
    this.renderSettings = renderSettings;
    this.onFrame = onFrame;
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
    this.actions = new Map();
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
    this.morphs = [];
    this.materialStates = new Map();
    this.collectMorphsAndMaterials();

    this.disposed = false;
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

  collectMorphsAndMaterials() {
    this.model.traverse(object => {
      if (!object.isMesh) return;
      if (object.morphTargetDictionary) this.morphs.push(object);
      const materials = Array.isArray(object.material) ? object.material : [object.material];
      for (const material of materials) {
        if (!material || this.materialStates.has(material)) continue;
        this.materialStates.set(material, { opacity: material.opacity, transparent: material.transparent });
      }
    });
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
    this.resize(Number(viewport.w) || window.innerWidth,
      Number(viewport.h) || window.innerHeight,
      Number(viewport.dpr) || window.devicePixelRatio || 1);
    this.setYaw();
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

  setVisible(value) {
    this.animation.setVisible(value);
  }

  play(step, params) { this.animation.play(step, params); }

  abort(params) { this.animation.abort(params); }

  targetFor(step) {
    const buttonCenterX = this.button.x + this.button.w / 2;
    const buttonCenterY = this.button.y + this.button.h / 2;
    const buttonGroundY = buttonCenterY + this.characterHeightPixels * 0.45;
    const approach = {
      x: this.button.x - this.characterWidthPixels * 0.35,
      y: buttonGroundY
    };
    const press = {
      x: buttonCenterX - this.characterWidthPixels * 0.2,
      y: buttonGroundY
    };
    const reference = this.definition.tuning.referencePosition || { x: -1, y: 0.52 };
    const watch = {
      x: this.wheel.cx + this.wheel.r * Number(reference.x) - this.characterWidthPixels * 0.35,
      y: this.wheel.cy + this.wheel.r * Number(reference.y)
    };
    if (step === 'enter') return approach;
    if (step === 'reach' || step === 'push') return press;
    if (step === 'walkAway' || step === 'wait' || step === 'react') return watch;
    return { x: -this.characterWidthPixels * 1.4, y: watch.y };
  }

  setYaw() {
    const base = Number(this.definition.tuning.yawDegrees) || 0;
    this.root.rotation.y = this.THREE.MathUtils.degToRad(base + (this.direction === 'cw' ? 0 : 180));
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

  updateMovement(active) {
    if (!active.to || !active.from || active.step === 'push' || active.step === 'wait' || active.step === 'react') return;
    const t = Math.min(1, active.elapsed / Math.max(0.05, active.duration));
    const eased = t * t * (3 - 2 * t);
    this.screenPosition = {
      x: active.from.x + (active.to.x - active.from.x) * eased,
      y: active.from.y + (active.to.y - active.from.y) * eased
    };
    this.updateShadowAndPosition();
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
  }

  dispose() {
    if (this.disposed) return;
    this.disposed = true;
    this.animation.dispose();
    this.mixer.uncacheRoot(this.model);
    const geometries = new Set();
    const materials = new Set(this.materialStates.keys());
    const textures = new Set();
    const collectTexture = value => {
      if (value?.isTexture) textures.add(value);
      else if (Array.isArray(value)) value.forEach(collectTexture);
    };
    this.scene.traverse(object => {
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
    if (this.scene.background?.isTexture) textures.add(this.scene.background);
    if (this.scene.environment?.isTexture) textures.add(this.scene.environment);
    textures.forEach(texture => texture.dispose());
    materials.forEach(material => material.dispose());
    geometries.forEach(geometry => geometry.dispose());
    this.renderer.renderLists.dispose();
    this.renderer.dispose();
    this.renderer.forceContextLoss();
    this.renderer.domElement.width = this.renderer.domElement.height = 1;
    this.root.clear();
    this.scene.clear();
  }
}
