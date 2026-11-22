export class MascotAnimation {
  constructor(scene) {
    this.scene = scene;
    this.active = null;
    this.raf = 0;
    this.lastFrameAt = 0;
    this.nextRenderAt = 0;
    this.visible = !document.hidden;
    this.frameCount = 0;
    this.fpsStart = performance.now();
  }

  play(step, params) {
    const host = this.scene;
    if (host.disposed) throw new Error('Mascot scene has been disposed');
    const clipKey = host.definition.steps[step];
    const clipName = host.definition.clips[clipKey];
    const clip = host.clips.get(clipName);
    if (!clip) throw new Error(`Missing runtime clip for ${step}: ${clipName || clipKey}`);
    const seconds = this.stepDuration(step, params);
    if (step === 'enter' && !host.root.visible) {
      const approach = host.targetFor('enter');
      host.screenPosition = { x: -host.characterWidthPixels * 1.4, y: approach.y };
      host.updateShadowAndPosition();
    }
    const from = { ...host.screenPosition };
    const to = host.targetFor(step);
    host.resetMaterialOpacity();
    host.root.visible = host.shadow.visible = true;
    host.setYaw();
    host.mixer.stopAllAction();
    const action = host.mixer.clipAction(clip);
    action.reset();
    action.timeScale = clip.duration > 0 ? clip.duration / Math.max(0.05, seconds) : 1;
    action.setLoop(step === 'wait' ? host.THREE.LoopRepeat : host.THREE.LoopOnce,
      step === 'wait' ? Infinity : 1);
    action.clampWhenFinished = step !== 'wait';
    action.play();
    this.active = {
      step,
      requestId: Number(params.requestId) || 0,
      duration: step === 'wait' ? Number.POSITIVE_INFINITY : seconds,
      elapsed: 0,
      impactAt: Number(host.definition.timing?.pushImpactSeconds) || 0,
      impactSent: false,
      captureSent: false,
      from,
      to,
      action,
      aborting: false
    };
    host.setMorph(host.definition.morphTargets?.surprised, step === 'react' ? 0.85 : 0);
    this.scheduleFrame();
  }

  abort(params) {
    const host = this.scene;
    if (host.disposed) return;
    const requestId = Number(params.requestId) || 0;
    host.mixer.stopAllAction();
    this.active = {
      step: 'abort', requestId, duration: this.durationFor('abort'), elapsed: 0,
      from: { ...host.screenPosition }, to: { ...host.screenPosition }, aborting: true
    };
    if (!host.root.visible) this.finishActive();
    else this.scheduleFrame();
  }

  stepDuration(step, params) {
    const configured = Number(this.scene.definition.timing?.stepDurationsSeconds?.[step]) || 0.6;
    const multiplier = Math.max(0.05, Number(params.durationScale) || 1);
    return Math.max(0.05, configured * multiplier);
  }

  durationFor(step) {
    return Math.max(0.05, Number(this.scene.definition.timing?.stepDurationsSeconds?.[step]) || 0.18);
  }

  setVisible(value) {
    this.visible = value;
    this.lastFrameAt = 0;
    if (value && (this.active || this.scene.root.visible)) this.scheduleFrame();
    else this.stopFrame();
  }

  scheduleFrame() {
    if (this.scene.disposed || !this.visible || this.raf) return;
    this.raf = requestAnimationFrame(now => this.render(now));
  }

  stopFrame() {
    if (this.raf) cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.lastFrameAt = 0;
  }

  render(now) {
    const host = this.scene;
    this.raf = 0;
    if (host.disposed || !this.visible) return;
    const frameInterval = host.renderSettings.maxFps > 0 ? 1000 / host.renderSettings.maxFps : 0;
    if (frameInterval && this.nextRenderAt && now < this.nextRenderAt - 0.1) {
      this.scheduleFrame();
      return;
    }
    const delta = this.lastFrameAt ? Math.min(0.1, (now - this.lastFrameAt) / 1000) : 0;
    this.lastFrameAt = now;
    if (frameInterval) {
      this.nextRenderAt = this.nextRenderAt ? this.nextRenderAt + frameInterval : now + frameInterval;
      while (this.nextRenderAt <= now) this.nextRenderAt += frameInterval;
    }
    const active = this.active;
    if (active) {
      active.elapsed += delta;
      if (active.aborting) host.applyFade(active.elapsed / active.duration);
      else {
        active.action && host.mixer.update(delta);
        host.updateMovement(active);
        if (active.step === 'push' && !active.impactSent && active.elapsed >= active.impactAt) {
          active.impactSent = true;
          window.chrome?.webview?.postMessage({ type: 'mascot.event', name: 'impact', requestId: active.requestId });
        }
      }
      const captureAt = active.step === 'push' ? active.impactAt
        : active.step === 'enter' || active.step === 'exit' ? 0.2 : 0;
      const capture = host.renderSettings.capture && !active.captureSent && !active.aborting &&
        active.elapsed >= captureAt && ['enter', 'push', 'wait', 'react', 'exit'].includes(active.step);
      if (capture && active.step === 'exit') {
        this.captureSnapshotAtPose(active);
      }
      if (active.elapsed >= active.duration) this.finishActive();
    }
    host.renderer.render(host.scene, host.camera);
    if (active && active.step !== 'exit' && host.renderSettings.capture && !active.captureSent &&
        !active.aborting && active.elapsed >= (active.step === 'push' ? active.impactAt : active.step === 'enter' ? 0.2 : 0) &&
        ['enter', 'push', 'wait', 'react'].includes(active.step)) this.captureSnapshotAtPose(active);
    this.frameCount++;
    const elapsed = now - this.fpsStart;
    if (elapsed >= 1000) {
      host.onFrame(this.frameCount * 1000 / elapsed, host.renderer.info.render.triangles, elapsed);
      this.frameCount = 0;
      this.fpsStart = now;
    }
    if (this.active) this.scheduleFrame();
  }

  captureSnapshotAtPose(active) {
    const host = this.scene;
    const original = { ...host.screenPosition };
    const target = host.targetFor(active.step === 'exit' ? 'wait' : active.step);
    host.screenPosition = target;
    host.updateShadowAndPosition();
    host.renderer.render(host.scene, host.camera);
    active.captureSent = true;
    window.chrome?.webview?.postMessage({
      type: 'mascot.snapshot',
      name: active.step,
      dataUrl: host.renderer.domElement.toDataURL('image/png')
    });
    host.screenPosition = original;
    host.updateShadowAndPosition();
  }

  finishActive() {
    const host = this.scene;
    const active = this.active;
    if (!active) return;
    this.active = null;
    if (active.step === 'exit' || active.aborting) {
      host.root.visible = host.shadow.visible = false;
      host.resetMaterialOpacity();
    }
    if (active.step === 'react' || active.step === 'exit' || active.aborting)
      host.setMorph(host.definition.morphTargets?.surprised, 0);
    window.chrome?.webview?.postMessage({
      type: 'mascot.stepDone', step: active.step, requestId: active.requestId
    });
  }

  dispose() {
    this.stopFrame();
    this.scene.mixer.stopAllAction();
    this.active = null;
  }
}
