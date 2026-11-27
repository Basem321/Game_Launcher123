import { ClipPlayer } from './clip-player.js';
import { StepRunner } from './step-runner.js';
import { AngryBehavior } from './angry-behavior.js';
import { RenderLoop } from './render-loop.js';

export class MascotAnimation {
  constructor(scene) {
    this.scene = scene;
    this.debugCapture = null;
    if (scene.renderSettings.capture) {
      import('./debug-capture.js').then(m => { this.debugCapture = m; }).catch(() => {});
    }

    const emit = (name, detail = {}) => this.emitEvent(name, detail);
    this.player = new ClipPlayer(scene.THREE, scene.mixer, scene.clips, scene.definition, emit);
    this.angry = new AngryBehavior(scene, this.player, emit);
    this.runner = new StepRunner(scene, this.player, emit, (step, requestId) => {
      this.post({ type: 'mascot.stepDone', step, requestId });
    });
    this.loop = new RenderLoop(
      delta => this.tick(delta),
      metrics => scene.onFrame(metrics.fps, scene.renderer.info.render.triangles, metrics)
    );
  }

  post(payload) {
    this.scene.onMessageOut?.(payload);
    window.chrome?.webview?.postMessage(payload);
  }

  emitEvent(name, detail = {}) {
    this.post({ type: 'mascot.event', name, ...detail });
  }

  play(step, params) {
    if (this.scene.disposed) throw new Error('Mascot scene has been disposed');
    this.angry.clear();
    this.runner.start(step, params);
    this.loop.start();
  }

  poke() {
    const active = this.runner.active;
    if (!active || active.aborting) return;
    if (this.angry.active) {
      this.angry.interrupt(active);
      return;
    }
    if (this.angry.start(active)) this.loop.start();
  }

  cancelAngry() {
    const active = this.runner.active;
    if (active && this.angry.active) this.angry.interrupt(active);
  }

  abort(params) {
    if (this.scene.disposed) return;
    this.angry.clear();
    this.runner.abort(params);
    if (!this.scene.root.visible) this.runner.finish();
    else this.loop.start();
  }

  setVisible(value) {
    this.loop.setVisible(value);
    if (value && (this.runner.active || this.scene.root.visible || this.scene.particles.hasActive)) {
      this.loop.start();
    }
  }

  tick(delta) {
    const host = this.scene;
    if (host.disposed) return false;

    const active = this.runner.active;
    if (active) {
      if (this.angry.active) {
        this.angry.update(delta, active);
      } else {
        this.runner.update(delta);
      }
    } else if (host.particles.hasActive) {
      host.updateSteam(delta, false);
      host.updateJetpack(delta, false);
    }

    host.updateYaw(delta);
    host.renderer.render(host.scene, host.camera);

    if (this.debugCapture && active && !this.angry.active) {
      this.debugCapture.captureStepSnapshot(host, active);
    }

    host.onAfterRender?.(this.getHudState());
    return !!(this.runner.active || host.particles.hasActive);
  }

  getHudState() {
    const snap = this.player.getSnapshotState();
    const active = this.runner.active;
    const stats = this.loop.computePacingStats();
    return {
      step: this.angry.active ? `angry(${this.angry.state.phase})` : (active?.step || 'idle'),
      clip: snap.clipName,
      timeScale: snap.timeScale,
      weight: snap.weight,
      running: snap.running,
      clipTime: snap.time,
      refreshHz: this.loop.refreshHz,
      cadenceN: this.loop.cadenceN,
      meanMs: stats.meanMs,
      stdDevMs: stats.stdDevMs,
      yawDeg: this.scene.THREE.MathUtils.radToDeg(this.scene.root.rotation.y)
    };
  }

  dispose() {
    this.loop.stop();
    this.angry.clear();
    this.player.dispose();
    this.runner.active = null;
  }
}
