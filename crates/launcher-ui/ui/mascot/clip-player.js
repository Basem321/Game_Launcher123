const MIN_TIMESCALE = 0.8;
const MAX_TIMESCALE = 1.25;

export class ClipPlayer {
  constructor(THREE, mixer, clips, definition, onEvent) {
    this.THREE = THREE;
    this.mixer = mixer;
    this.clips = clips;
    this.definition = definition;
    this.onEvent = onEvent;
    this.currentAction = null;
    this.currentKey = '';
    this.currentClip = null;
    this.lastPhase = 0;
    this.lastTime = 0;
    this.firedTimeEvents = new Set();
    this.autoReturnToIdle = false;
    this.onFinishedBound = event => this.handleFinished(event);
    this.mixer.addEventListener('finished', this.onFinishedBound);
  }

  get fadeSeconds() {
    const raw = Number(this.definition.fadeSeconds);
    if (!Number.isFinite(raw)) return 0.2;
    return Math.min(0.25, Math.max(0.15, raw));
  }

  clampTimeScale(requestedScale, context) {
    if (!Number.isFinite(requestedScale) || requestedScale <= 0) return 1.0;
    const clamped = Math.min(MAX_TIMESCALE, Math.max(MIN_TIMESCALE, requestedScale));
    if (Math.abs(clamped - requestedScale) > 0.001) {
      console.info(`[mascot] timeScale clamped (${context}): ${requestedScale.toFixed(3)} -> ${clamped.toFixed(3)}`);
    }
    return clamped;
  }

  play(clipKey, options = {}) {
    const clipName = this.definition.clips[clipKey];
    const clip = this.clips.get(clipName);
    if (!clip) throw new Error(`Missing runtime clip for ${clipKey}: ${clipName || clipKey}`);

    const loopMode = options.loop ? this.THREE.LoopRepeat : this.THREE.LoopOnce;
    const fade = options.fadeSeconds ?? this.fadeSeconds;
    const scale = this.clampTimeScale(options.timeScale ?? 1.0, clipKey);
    const startTime = Math.max(0, options.startTime || 0);

    const next = this.mixer.clipAction(clip);
    next.enabled = true;
    next.reset();
    next.setEffectiveTimeScale(scale);
    next.setEffectiveWeight(1);
    next.setLoop(loopMode, loopMode === this.THREE.LoopRepeat ? Infinity : 1);
    next.clampWhenFinished = !options.loop;
    next.time = startTime;
    next.play();

    const prev = this.currentAction;
    if (prev && prev !== next) {
      prev.crossFadeTo(next, fade, true);
    } else if (!prev) {
      next.fadeIn(fade);
    }

    this.currentAction = next;
    this.currentKey = clipKey;
    this.currentClip = clip;
    this.autoReturnToIdle = !options.loop && options.returnToIdle !== false && clipKey !== 'idle';
    this.lastPhase = clip.duration > 0 ? (startTime % clip.duration) / clip.duration : 0;
    this.lastTime = startTime;
    this.firedTimeEvents.clear();
    return { action: next, clip, timeScale: scale };
  }

  handleFinished(event) {
    if (!this.autoReturnToIdle || event.action !== this.currentAction) return;
    this.autoReturnToIdle = false;
    this.play('idle', { loop: true, timeScale: 1.0, returnToIdle: false });
  }

  update(delta) {
    this.mixer.update(delta);
    this.dispatchClipEvents();
  }

  dispatchClipEvents() {
    const action = this.currentAction;
    const clip = this.currentClip;
    if (!action || !clip || clip.duration <= 0) return;

    const events = this.definition.clipEvents?.[this.currentKey];
    if (!Array.isArray(events) || events.length === 0) return;

    const t = action.time;
    const phase = (t % clip.duration) / clip.duration;
    const prevPhase = this.lastPhase;
    const wrapped = phase < prevPhase;

    for (let i = 0; i < events.length; i++) {
      const entry = events[i];
      if (!entry?.event || entry.event === 'impact') continue;
      if (typeof entry.phase === 'number') {
        const target = entry.phase;
        const crossed = (!wrapped && prevPhase < target && phase >= target) ||
          (wrapped && (prevPhase < target || phase >= target));
        if (crossed) this.onEvent(entry.event, { actionTime: t, phase });
      } else if (typeof entry.time === 'number' && !this.firedTimeEvents.has(i) && t >= entry.time) {
        this.firedTimeEvents.add(i);
        this.onEvent(entry.event, { actionTime: t, phase });
      }
    }

    this.lastPhase = phase;
    this.lastTime = t;
  }

  fadeOut(seconds) {
    if (this.currentAction) this.currentAction.fadeOut(Math.max(0.05, seconds));
    this.autoReturnToIdle = false;
  }

  getSnapshotState() {
    const action = this.currentAction;
    return {
      clipKey: this.currentKey || '-',
      clipName: this.currentClip?.name || '-',
      timeScale: action ? action.getEffectiveTimeScale() : 1,
      weight: action ? action.getEffectiveWeight() : 0,
      running: action ? action.isRunning() : false,
      time: action ? action.time : 0
    };
  }

  dispose() {
    this.mixer.removeEventListener('finished', this.onFinishedBound);
    this.mixer.stopAllAction();
    this.currentAction = null;
  }
}
