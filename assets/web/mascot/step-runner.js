const EASE_EDGE = 0.12;

export class StepRunner {
  constructor(scene, player, onEvent, onStepDone) {
    this.scene = scene;
    this.player = player;
    this.onEvent = onEvent;
    this.onStepDone = onStepDone;
    this.active = null;
  }

  static easeWalk(t) {
    const c = Math.max(0, Math.min(1, t));
    const p = EASE_EDGE;
    const v = 1 / (1 - p);
    if (c < p) return 0.5 * v * (c * c) / p;
    if (c <= 1 - p) return 0.5 * v * p + v * (c - p);
    const u = 1 - c;
    return 1 - 0.5 * v * (u * u) / p;
  }

  computeWalkPlan(clip, from, to, fallbackDuration) {
    const walk = this.scene.definition.walk || {};
    const strideRatio = Math.max(0.2, Number(walk.strideRatio) || 0.72);
    const speedRatio = Math.max(0.3, Number(walk.speedRatio) || 1.65);
    const charH = Math.max(40, this.scene.characterHeightPixels);
    const dist = Math.hypot(to.x - from.x, to.y - from.y);

    if (dist < 4 || !clip || clip.duration <= 0) {
      return { duration: fallbackDuration, timeScale: 1.0, cycles: 1 };
    }

    const stride = charH * strideRatio;
    const speed = charH * speedRatio;
    const rawSeconds = Math.max(0.15, dist / speed);
    const cycles = Math.max(1, Math.round(dist / stride));
    const rawScale = (cycles * clip.duration) / rawSeconds;
    const timeScale = this.player.clampTimeScale(rawScale, `walk(dist=${Math.round(dist)})`);
    const duration = (cycles * clip.duration) / timeScale;
    return { duration, timeScale, cycles };
  }

  start(step, params = {}) {
    const host = this.scene;
    const def = host.definition;
    const scaleMult = Math.max(0.05, Number(params.durationScale) || 1);

    if (step === 'enter' && !host.root.visible) {
      const approach = host.targetFor('enter');
      host.screenPosition = { x: -host.characterWidthPixels * 1.4, y: approach.y };
      host.updateShadowAndPosition();
      host.snapYaw(0, false);
    }

    const from = { ...host.screenPosition };
    const to = host.targetFor(step);
    host.resetMaterialOpacity();
    host.setMorph(def.morphTargets?.angry, 0);
    host.setMorph(def.morphTargets?.surprised, 0);
    host.root.visible = host.shadow.visible = true;

    const faceLeft = step === 'walkAway' || step === 'wait' || step === 'react';
    host.setYaw(step === 'exit' ? 0.35 : 0, faceLeft);

    if (step === 'react') return this.startReact(params, from, to, scaleMult);
    if (step === 'push') return this.startPush(params, from, to, scaleMult);

    const clipKey = def.steps[step];
    const clipName = def.clips[clipKey];
    const clip = host.clips.get(clipName);
    if (!clip) throw new Error(`Missing runtime clip for ${step}: ${clipName || clipKey}`);

    const configuredSec = (Number(def.timing?.stepDurationsSeconds?.[step]) || 0.6) * scaleMult;
    const isWalkStep = step === 'enter' || step === 'reach' || step === 'walkAway' || step === 'exit';
    let duration = step === 'wait' ? Number.POSITIVE_INFINITY : configuredSec;
    let timeScale = 1.0;

    if (isWalkStep) {
      const plan = this.computeWalkPlan(clip, from, to, configuredSec);
      duration = plan.duration * scaleMult;
      timeScale = plan.timeScale;
    } else if (step !== 'wait' && clip.duration > 0) {
      timeScale = this.player.clampTimeScale(clip.duration / Math.max(0.05, duration), step);
    }

    const loop = step === 'enter' || step === 'reach' || step === 'walkAway';
    const played = this.player.play(clipKey, { loop, timeScale, returnToIdle: step === 'wait' });

    this.active = {
      step,
      requestId: Number(params.requestId) || 0,
      duration,
      elapsed: 0,
      from,
      to,
      action: played.action,
      hitStopRemaining: 0,
      recoilRemaining: 0,
      anticipationRemaining: 0,
      impactSent: false,
      captureSent: false,
      aborting: false,
      timeline: null,
      chirpTimer: 2.2
    };

    if (step === 'enter') this.onEvent('appear');
    else if (step === 'reach') this.onEvent('reach');
    else if (step === 'exit') this.onEvent('exit');
    host.postBounds(step === 'enter' || step === 'reach');
    return this.active;
  }

  startPush(params, from, to, scaleMult) {
    const def = this.scene.definition;
    const timing = def.timing || {};
    const antSec = Math.max(0, Number(timing.anticipationSeconds) ?? 0.1) * scaleMult;
    const pushSec = Math.max(0.05, (Number(timing.stepDurationsSeconds?.push) || 0.83) * scaleMult);
    const clipName = def.clips[def.steps.push];
    const clip = this.scene.clips.get(clipName);
    const timeScale = clip && clip.duration > 0
      ? this.player.clampTimeScale(clip.duration / pushSec, 'push')
      : 1.0;

    const pushEvents = def.clipEvents?.push;
    const eventTime = Array.isArray(pushEvents)
      ? pushEvents.find(e => e.event === 'impact' && typeof e.time === 'number')?.time
      : undefined;
    const impactClipTime = typeof eventTime === 'number'
      ? eventTime
      : (Number(timing.pushImpactSeconds) || 0.2);

    this.active = {
      step: 'push',
      requestId: Number(params.requestId) || 0,
      duration: antSec + pushSec,
      elapsed: 0,
      from,
      to,
      action: null,
      pushClipStarted: false,
      pushTimeScale: timeScale,
      impactClipTime,
      hitStopSeconds: Math.max(0, Number(timing.hitStopSeconds) ?? 0.06),
      recoilRatio: Math.max(0, Number(timing.recoilRatio) ?? 0.14),
      hitStopRemaining: 0,
      recoilRemaining: 0,
      anticipationTotal: antSec,
      anticipationRemaining: antSec,
      impactSent: false,
      captureSent: false,
      aborting: false
    };

    if (antSec <= 0.001) this.beginPunchClip(this.active);
    this.scene.postBounds(false);
    return this.active;
  }

  beginPunchClip(active) {
    active.pushClipStarted = true;
    const played = this.player.play(this.scene.definition.steps.push, {
      loop: false,
      timeScale: active.pushTimeScale,
      returnToIdle: true
    });
    active.action = played.action;
    this.onEvent('swing');
  }

  startReact(params, from, to, scaleMult) {
    const def = this.scene.definition;
    const entries = Array.isArray(def.timeline?.react) && def.timeline.react.length > 0
      ? def.timeline.react.map(e => ({ clip: e.clip, at: Number(e.at) * scaleMult, event: e.event, fired: false }))
      : [{ clip: def.steps.react, at: 0, event: 'bye', fired: false }];

    const lastAt = entries.reduce((m, e) => Math.max(m, e.at), 0);
    const configured = (Number(def.timing?.stepDurationsSeconds?.react) || (lastAt + 0.8)) * scaleMult;
    const duration = Math.max(configured, lastAt + 0.65);

    this.active = {
      step: 'react',
      requestId: Number(params.requestId) || 0,
      duration,
      elapsed: 0,
      from,
      to,
      action: null,
      timeline: entries,
      impactSent: false,
      captureSent: false,
      aborting: false
    };
    this.advanceReactTimeline(this.active);
    this.scene.postBounds(false);
    return this.active;
  }

  advanceReactTimeline(active) {
    const entries = active.timeline;
    if (!entries) return;
    for (let i = 0; i < entries.length; i++) {
      const entry = entries[i];
      if (entry.fired || active.elapsed < entry.at) continue;
      entry.fired = true;
      const nextAt = i + 1 < entries.length ? entries[i + 1].at : active.duration;
      const segDur = Math.max(0.1, nextAt - entry.at);
      const clip = this.scene.clips.get(this.scene.definition.clips[entry.clip]);
      const rawScale = clip && clip.duration > 0 ? clip.duration / segDur : 1.0;
      const played = this.player.play(entry.clip, { loop: false, timeScale: rawScale, returnToIdle: true });
      active.action = played.action;
      if (entry.clip === 'wave') this.scene.setYaw(1, true);
      if (entry.event) this.onEvent(entry.event);
    }
  }

  abort(params) {
    const requestId = Number(params.requestId) || 0;
    const duration = Math.max(0.05, Number(this.scene.definition.timing?.stepDurationsSeconds?.abort) || 0.18);
    this.player.fadeOut(duration);
    this.scene.particles.clear();
    this.scene.postBounds(false);
    this.active = {
      step: 'abort',
      requestId,
      duration,
      elapsed: 0,
      from: { ...this.scene.screenPosition },
      to: { ...this.scene.screenPosition },
      aborting: true
    };
    return this.active;
  }

  update(delta) {
    const active = this.active;
    if (!active) return;
    const host = this.scene;

    if (active.hitStopRemaining > 0) {
      active.hitStopRemaining -= delta;
      this.applyPushRecoil(active, delta);
      return;
    }

    active.elapsed += delta;
    host.updateSteam(delta, false);
    host.updateJetpack(delta, active.step === 'exit' && !active.aborting);

    if (active.aborting) {
      host.applyFade(active.elapsed / active.duration);
    } else if (active.step === 'push') {
      this.updatePush(active, delta);
    } else {
      this.player.update(delta);
      this.updateWalkPosition(active);
      if (active.step === 'enter' || active.step === 'reach') host.postBounds(true);
      if (active.step === 'react') this.advanceReactTimeline(active);
      if (active.step === 'wait') {
        active.chirpTimer -= delta;
        if (active.chirpTimer <= 0) {
          active.chirpTimer = 3.2;
          this.onEvent('idleChirp');
        }
      }
    }

    if (active.elapsed >= active.duration) this.finish();
  }

  updatePush(active, delta) {
    const host = this.scene;
    if (active.anticipationRemaining > 0) {
      active.anticipationRemaining -= delta;
      const p = 1 - Math.max(0, active.anticipationRemaining) / Math.max(0.01, active.anticipationTotal);
      const back = Math.sin(p * Math.PI * 0.5) * host.characterWidthPixels * active.recoilRatio * 0.6;
      host.screenPosition = { x: active.from.x - back, y: active.from.y };
      host.updateShadowAndPosition();
      if (active.anticipationRemaining <= 0) this.beginPunchClip(active);
      return;
    }

    if (!active.pushClipStarted) this.beginPunchClip(active);
    this.player.update(delta);
    this.applyPushRecoil(active, delta);

    if (!active.impactSent && active.action && active.action.time >= active.impactClipTime) {
      active.impactSent = true;
      active.hitStopRemaining = active.hitStopSeconds;
      active.recoilRemaining = 0.16;
      this.onEvent('impact', { requestId: active.requestId, actionTime: active.action.time });
    }
  }

  applyPushRecoil(active, delta) {
    const host = this.scene;
    if (active.recoilRemaining > 0) {
      active.recoilRemaining = Math.max(0, active.recoilRemaining - delta);
      const t = active.recoilRemaining / 0.16;
      const nudge = Math.sin(t * Math.PI) * host.characterWidthPixels * active.recoilRatio;
      host.screenPosition = { x: active.to.x - nudge, y: active.to.y };
      host.updateShadowAndPosition();
    } else if (active.anticipationRemaining <= 0) {
      host.screenPosition = { ...active.to };
      host.updateShadowAndPosition();
    }
  }

  updateWalkPosition(active) {
    if (!active.to || !active.from) return;
    if (active.step !== 'enter' && active.step !== 'reach' && active.step !== 'walkAway' && active.step !== 'exit') return;
    const t = Math.min(1, active.elapsed / Math.max(0.05, active.duration));
    const eased = StepRunner.easeWalk(t);
    this.scene.screenPosition = {
      x: active.from.x + (active.to.x - active.from.x) * eased,
      y: active.from.y + (active.to.y - active.from.y) * eased
    };
    this.scene.updateShadowAndPosition();
    this.scene.shadow.material.opacity = active.step === 'exit' ? 0.22 * Math.max(0, 1 - t * 1.4) : 0.22;
  }

  finish() {
    const active = this.active;
    if (!active) return;
    this.active = null;
    this.scene.postBounds(false);
    if (active.step === 'exit' || active.aborting) {
      this.scene.root.visible = this.scene.shadow.visible = false;
      this.scene.resetMaterialOpacity();
      this.scene.particles.clear();
    }
    if (active.step === 'react' || active.step === 'exit' || active.aborting) {
      this.scene.setMorph(this.scene.definition.morphTargets?.surprised, 0);
      this.scene.setMorph(this.scene.definition.morphTargets?.angry, 0);
      this.scene.setYaw(0, false);
    }
    this.onStepDone(active.step, active.requestId);
  }
}
