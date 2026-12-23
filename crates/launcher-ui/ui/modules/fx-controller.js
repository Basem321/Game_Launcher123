// Centralized FX mode & Auto-Pause controller.
// Single owner of `data-fx="full|subtle|off"` on <html>, `.fx-paused` on
// <body>, and pause/resume callbacks for every continuous rAF loop (pulse
// canvas, pointer parallax, card tilt, orbital updates).

const PAUSE_REASONS = new Set();
const SUBSCRIBERS = new Set();
let fxMode = "full";
let guardPollTimer = 0;
let initialized = false;
let gameLaunchPauseTimer = 0;

function normalizeFx(value) {
  const s = String(value || "").trim().toLowerCase();
  return s === "subtle" || s === "off" ? s : "full";
}

function reducedMotionMatches() {
  try {
    return typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  } catch {
    return false;
  }
}

export function getFxMode() {
  if (reducedMotionMatches()) return "off";
  return fxMode;
}

export function isFxPaused() {
  return PAUSE_REASONS.size > 0 || fxMode === "off" || reducedMotionMatches();
}

function syncDomAndNotify() {
  const effective = getFxMode();
  const paused = isFxPaused();
  const doc = globalThis.document;
  const root = doc?.documentElement;
  const body = doc?.body;
  if (root?.dataset) root.dataset.fx = effective;
  if (body?.classList) {
    body.classList.toggle("fx-paused", paused);
    body.classList.toggle("cinematic-paused", paused);
    body.classList.toggle("cinematic-effects-off", effective === "off");
  }
  for (const sub of SUBSCRIBERS) {
    try {
      sub.onStateChange?.({ mode: effective, paused, reasons: [...PAUSE_REASONS] });
    } catch { /* isolate subscribers */ }
  }
}

export function setPauseReason(reason, active) {
  const had = PAUSE_REASONS.has(reason);
  if (active && !had) PAUSE_REASONS.add(reason);
  else if (!active && had) PAUSE_REASONS.delete(reason);
  else return;
  syncDomAndNotify();
}

export function setFxMode(nextMode) {
  fxMode = normalizeFx(nextMode);
  syncDomAndNotify();
}

/// Register a loop subscriber so auto-pause halts all rAF loops together.
export function registerFxSubscriber(sub) {
  SUBSCRIBERS.add(sub);
  try {
    sub.onStateChange?.({ mode: getFxMode(), paused: isFxPaused(), reasons: [...PAUSE_REASONS] });
  } catch { /* ignore */ }
  return () => SUBSCRIBERS.delete(sub);
}

/// Mark a temporary pause after game launch until Guard confirms or window returns.
export function notifyGameLaunched() {
  setPauseReason("game-launching", true);
  clearTimeout(gameLaunchPauseTimer);
  gameLaunchPauseTimer = setTimeout(() => setPauseReason("game-launching", false), 8000);
}

export function notifyGameLaunchFailed() {
  clearTimeout(gameLaunchPauseTimer);
  gameLaunchPauseTimer = 0;
  setPauseReason("game-launching", false);
}

async function pollGuardSession(state, invoke) {
  if (document.hidden || document.visibilityState === "hidden") return;
  if (!state?.prefs?.lowerPingEnabled && !state?.prefs?.gameGuardEnabled) {
    setPauseReason("game-running", false);
    return;
  }
  try {
    const res = await invoke("guard_status", {});
    setPauseReason("game-running", Boolean(res && res.type === "Status" && res.active === true));
  } catch {
    setPauseReason("game-running", false);
  }
}

export function initFxController({ state, invoke }) {
  if (initialized) return;
  initialized = true;

  const syncFromPrefs = () => {
    const stored = state?.prefs?.visualEffects;
    if (stored) setFxMode(stored);
    else if (state?.prefs?.cinematicEffects === false) setFxMode("off");
    else setFxMode("full");
  };

  syncFromPrefs();
  document.addEventListener("radial-prefs-loaded", syncFromPrefs);
  document.addEventListener("visibilitychange", () => {
    setPauseReason("hidden", document.visibilityState === "hidden" || Boolean(document.hidden));
  });
  window.addEventListener("blur", () => setPauseReason("blurred", true));
  window.addEventListener("focus", () => {
    setPauseReason("blurred", false);
    pollGuardSession(state, invoke);
  });
  try {
    const mq = matchMedia("(prefers-reduced-motion: reduce)");
    mq.addEventListener?.("change", () => {
      setPauseReason("reduced-motion", mq.matches);
      syncDomAndNotify();
    });
    setPauseReason("reduced-motion", mq.matches);
  } catch { /* ignore */ }

  setPauseReason("hidden", document.visibilityState === "hidden" || Boolean(document.hidden));

  // Gentle real Guard session poll (only while visible & feature enabled).
  // No fake events — uses real `guard_status` `active` flag.
  guardPollTimer = window.setInterval(() => {
    pollGuardSession(state, invoke);
  }, 10000);
  syncDomAndNotify();
}

export function destroyFxController() {
  clearInterval(guardPollTimer);
  guardPollTimer = 0;
  clearTimeout(gameLaunchPauseTimer);
  gameLaunchPauseTimer = 0;
  SUBSCRIBERS.clear();
  PAUSE_REASONS.clear();
  initialized = false;
}
