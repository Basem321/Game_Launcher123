import { dom, sfx, state } from "./state.js";

export function mascotPost(payload) {
  const mascotFrame = dom.mascotFrame();
  if (!mascotFrame?.contentWindow || state.prefs.mascotAnimationEnabled === false) return;
  mascotFrame.contentWindow.postMessage(payload, window.location.origin);
}

export function resolvePendingMascotSteps(result = false) {
  for (const [, entry] of state.pendingMascotSteps) {
    clearTimeout(entry.timer);
    entry.resolve(result);
  }
  state.pendingMascotSteps.clear();
}

export function mascotStep(step, timeoutMs = 24000) {
  if (!state.mascotReady || state.prefs.mascotAnimationEnabled === false) return Promise.resolve(false);
  const requestId = ++state.mascotRequestId;
  return new Promise((resolve) => {
    const timer = setTimeout(() => {
      state.pendingMascotSteps.delete(requestId);
      resolve(false);
    }, timeoutMs);
    state.pendingMascotSteps.set(requestId, { resolve, timer });
    mascotPost({ type: "mascot.play", step, params: { requestId } });
  });
}

export function setupMascot() {
  if (state.prefs.mascotAnimationEnabled === false) {
    dom.mascotFrame().style.display = "none";
    return;
  }
  dom.mascotFrame().style.display = "block";
  const wheelRect = dom.wheelSvg().getBoundingClientRect();
  const buttonRect = document.getElementById("spinBtn").getBoundingClientRect();
  mascotPost({
    type: "mascot.setup",
    viewport: { w: window.innerWidth, h: window.innerHeight, dpr: window.devicePixelRatio || 1 },
    wheel: {
      cx: wheelRect.left + wheelRect.width / 2,
      cy: wheelRect.top + wheelRect.height / 2,
      r: wheelRect.width * 0.44,
    },
    button: {
      x: buttonRect.left,
      y: buttonRect.top,
      w: buttonRect.width,
      h: buttonRect.height,
    },
    spinDirection: 1,
    features: {
      poke: !!state.features.mascot_poke,
      jetpack: !!state.features.mascot_jetpack,
      steamVapor: !!state.features.mascot_steam_vapor,
    },
  });
}

export function startMascotIntro() {
  if (state.mascotIntroStarted || !state.mascotReady || state.prefs.mascotAnimationEnabled === false) return;
  state.mascotIntroStarted = true;
  mascotPost({ type: "mascot.play", step: "intro", params: { requestId: ++state.mascotRequestId } });
}

export function onMascotMessage(event) {
  const mascotFrame = dom.mascotFrame();
  if (event.source !== mascotFrame.contentWindow) return;
  const message = event.data || {};
  if (message.type === "mascot.ready") {
    state.mascotReady = true;
    setupMascot();
    startMascotIntro();
  } else if (message.type === "mascot.event") {
    if (message.name === "impact" && state.spinImpactHandler) state.spinImpactHandler();
    if (message.name === "taunt" && !state.prefs.mascotEasterEggVoice) return;
    sfx(message.name);
  } else if (message.type === "mascot.bounds") {
    state.mascotBounds = message;
  } else if (message.type === "mascot.stepDone") {
    const pending = state.pendingMascotSteps.get(message.requestId);
    if (pending) {
      clearTimeout(pending.timer);
      state.pendingMascotSteps.delete(message.requestId);
      pending.resolve(true);
    }
  } else if (message.type === "mascot.error") {
    state.mascotReady = false;
    resolvePendingMascotSteps(false);
  }
}
