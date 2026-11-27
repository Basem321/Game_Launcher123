export function createPushState(scene, player, params, from, to, scaleMult) {
  const def = scene.definition;
  const timing = def.timing || {};
  const antSec = Math.max(0, Number(timing.anticipationSeconds) ?? 0.1) * scaleMult;
  const pushSec = Math.max(0.05, (Number(timing.stepDurationsSeconds?.push) || 0.83) * scaleMult);
  const clipName = def.clips[def.steps.push];
  const clip = scene.clips.get(clipName);
  const timeScale = clip && clip.duration > 0
    ? player.clampTimeScale(clip.duration / pushSec, 'push')
    : 1.0;

  const pushEvents = def.clipEvents?.push;
  const eventTime = Array.isArray(pushEvents)
    ? pushEvents.find(e => e.event === 'impact' && typeof e.time === 'number')?.time
    : undefined;
  const impactClipTime = typeof eventTime === 'number'
    ? eventTime
    : (Number(timing.pushImpactSeconds) || 0.2);

  return {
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
}

export function beginPunchClip(scene, player, active, onEvent) {
  active.pushClipStarted = true;
  const played = player.play(scene.definition.steps.push, {
    loop: false,
    timeScale: active.pushTimeScale,
    returnToIdle: true
  });
  active.action = played.action;
  onEvent('swing');
}

export function updatePushStep(scene, player, active, delta, onEvent) {
  if (active.anticipationRemaining > 0) {
    active.anticipationRemaining -= delta;
    const p = 1 - Math.max(0, active.anticipationRemaining) / Math.max(0.01, active.anticipationTotal);
    const back = Math.sin(p * Math.PI * 0.5) * scene.characterWidthPixels * active.recoilRatio * 0.6;
    scene.screenPosition = { x: active.from.x - back, y: active.from.y };
    scene.updateShadowAndPosition();
    if (active.anticipationRemaining <= 0) beginPunchClip(scene, player, active, onEvent);
    return;
  }

  if (!active.pushClipStarted) beginPunchClip(scene, player, active, onEvent);
  player.update(delta);
  applyPushRecoil(scene, active, delta);

  if (!active.impactSent && active.action && active.action.time >= active.impactClipTime) {
    active.impactSent = true;
    active.hitStopRemaining = active.hitStopSeconds;
    active.recoilRemaining = 0.16;
    onEvent('impact', { requestId: active.requestId, actionTime: active.action.time });
  }
}

export function applyPushRecoil(scene, active, delta) {
  if (active.recoilRemaining > 0) {
    active.recoilRemaining = Math.max(0, active.recoilRemaining - delta);
    const t = active.recoilRemaining / 0.16;
    const nudge = Math.sin(t * Math.PI) * scene.characterWidthPixels * active.recoilRatio;
    scene.screenPosition = { x: active.to.x - nudge, y: active.to.y };
    scene.updateShadowAndPosition();
  } else if (active.anticipationRemaining <= 0) {
    scene.screenPosition = { ...active.to };
    scene.updateShadowAndPosition();
  }
}
