import { PAGE_SIZE, currentPageGames, dom, invoke, sfx, state } from "./state.js";
import { renderDetails, renderWheel } from "./wheel-render.js";
import { setNamedLoopSpeed, startNamedLoop, stopNamedLoop, stopNamedLoopAndWait } from "./hero-media.js";
import { registerSpinCancel, spinGameKey } from "./spin-context.js";
import { bumpOrbitArrow } from "./orbit-arrow.js";

// Easing of the CSS transition below (cubic-bezier(.12,.72,.18,1)), solved by
// bisection so sector ticks and loop speed follow the actual visual angle.
function cubicBezierEase(x) {
  if (x <= 0) return 0;
  if (x >= 1) return 1;
  const [x1, y1, x2, y2] = [0.12, 0.72, 0.18, 1];
  let lo = 0;
  let hi = 1;
  let t = x;
  for (let i = 0; i < 10; i++) {
    const mt = 1 - t;
    const cx = 3 * mt * mt * t * x1 + 3 * mt * t * t * x2 + t * t * t;
    if (cx < x) lo = t; else hi = t;
    t = (lo + hi) / 2;
  }
  const mt = 1 - t;
  return 3 * mt * mt * t * y1 + 3 * mt * t * t * y2 + t * t * t;
}

function resetWheelMotion(wheelSvg) {
  if (!wheelSvg?.style) return;
  wheelSvg.style.transition = "none";
  wheelSvg.style.transform = "rotate(0deg)";
}

function keysFor(items) {
  return (items || []).map(spinGameKey);
}

function sameKeys(items, keys) {
  if (!Array.isArray(items) || items.length !== keys.length) return false;
  for (let i = 0; i < keys.length; i++) {
    if (spinGameKey(items[i]) !== keys[i]) return false;
  }
  return true;
}

// IND-07: context is verified against the snapshot captured before the backend
// call, so a page/list/collection replacement can never animate or commit a
// target index from an obsolete page.
function contextValid(session) {
  if (state.page !== session.page) return false;
  if (state.activeWheel !== session.activeWheel) return false;
  if (!sameKeys(state.visibleGames, session.allKeys)) return false;
  return sameKeys(currentPageGames(), session.pageKeys);
}

function targetValid(session) {
  const pageGames = currentPageGames();
  return Number.isInteger(session.target)
    && session.target >= 0
    && session.target < pageGames.length
    && spinGameKey(pageGames[session.target]) === session.targetKey;
}

function selectionTouched(session) {
  return (state.selectionRevision || 0) !== session.selectionRevisionAtStart
    || state.selected !== session.selectionAtStart;
}

function clearSpinHover() {
  state.hoveredIndex = null;
  state.hoveredFranchise = null;
}

function renderSpinState(session) {
  const handlers = session.handlers || state.wheelHandlers || {};
  const pages = Math.max(1, Math.ceil(state.visibleGames.length / PAGE_SIZE));
  if (!Number.isInteger(state.page) || state.page < 0 || state.page >= pages) state.page = 0;
  const length = currentPageGames().length;
  if (!length) state.selected = 0;
  else if (!Number.isInteger(state.selected) || state.selected < 0 || state.selected >= length) state.selected = 0;
  try { renderWheel(handlers); } catch (error) { console.warn("spin wheel render failed", error); }
  try { renderDetails(handlers.setPage); } catch (error) { console.warn("spin details render failed", error); }
}

function safeCleanup(label, fn) {
  try { fn(); } catch (error) { console.warn(`spin ${label} cleanup failed`, error); }
}

function finishSession(session, { render = false } = {}) {
  if (!session || session.done) return;
  session.done = true;
  state.spinInProgress = false;
  safeCleanup("timer", () => clearTimeout(session.timerId)); session.timerId = 0;
  safeCleanup("frame", () => cancelAnimationFrame(session.rafId)); session.rafId = 0;
  safeCleanup("motion", () => resetWheelMotion(session.wheelSvg || dom.wheelSvg()));
  if (session.audioStarted) { session.audioStarted = false; safeCleanup("loop", () => stopNamedLoop("wheel", false)); }
  clearSpinHover();
  const unregister = session.unregister; session.unregister = null;
  if (typeof unregister === "function") safeCleanup("unregister", unregister);
  const resolveCancel = session.resolveCancel; session.resolveCancel = null;
  if (typeof resolveCancel === "function") safeCleanup("cancel", resolveCancel);
  const resolveAnimation = session.resolveAnimation; session.resolveAnimation = null;
  if (typeof resolveAnimation === "function") safeCleanup("animation", resolveAnimation);
  if (render) safeCleanup("render", () => renderSpinState(session));
}

function cancelSession(session, reason = "context") {
  if (!session || session.done) return;
  session.cancelled = true;
  session.reason = reason;
  finishSession(session, { render: true });
}

function finishSingleTarget(session) {
  if (!selectionTouched(session) && targetValid(session)) {
    state.selected = session.target;
    state.lastHovered = session.target;
    sfx("wheel_selection_snap");
    bumpOrbitArrow();
  }
  clearSpinHover();
  session.settledCleanly = true;
  renderSpinState(session);
  finishSession(session);
}

async function settleSpin(session) {
  session.timerId = 0;
  if (session.done || session.cancelled) return;
  if (session.rafId) {
    cancelAnimationFrame(session.rafId);
    session.rafId = 0;
  }
  try {
    if (session.audioStarted) {
      try {
        await stopNamedLoopAndWait("wheel");
        if (!session.done && !session.cancelled) sfx("wheel_spin_stop");
      } catch (error) {
        if (session.done || session.cancelled) return;
        // Fade not confirmed: never fake the stop sound. Best-effort
        // immediate stop, log it, and still finish the visual transition.
        console.warn("wheel loop fade acknowledgement failed; stopping immediately", error);
        stopNamedLoop("wheel", false);
      } finally {
        session.audioStarted = false;
      }
    }
    if (session.done || session.cancelled) return;
    resetWheelMotion(session.wheelSvg || dom.wheelSvg());
    const validContext = contextValid(session);
    const touched = selectionTouched(session);
    if (!touched && validContext && targetValid(session)) {
      state.selected = session.target;
      state.lastHovered = session.target;
      sfx("wheel_selection_snap");
      bumpOrbitArrow();
    }
    clearSpinHover();
    session.settledCleanly = true;
    renderSpinState(session);
  } catch (error) {
    console.warn("wheel spin settle failed", error);
    resetWheelMotion(session.wheelSvg || dom.wheelSvg());
  } finally {
    finishSession(session, { render: !session.settledCleanly });
  }
}

function animateWheel(session, durationSeconds) {
  return new Promise((resolve) => {
    session.resolveAnimation = resolve;
    if (session.done || session.cancelled) {
      resolve();
      return;
    }
    if (!contextValid(session) || !targetValid(session)) {
      session.reason = "stale-context";
      finishSession(session, { render: true });
      return;
    }
    session.wheelSvg = dom.wheelSvg();
    const list = currentPageGames();
    if (list.length <= 1) {
      finishSingleTarget(session);
      return;
    }
    const step = 360 / list.length;
    const target = session.target;
    const degrees = 360 * 4 - (target + 0.5) * step;
    const speed = Math.min(3, Math.max(0.4, Number(state.uiTheme.animSpeed) || 1));
    const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const duration = reducedMotion ? 0 : Math.max(0.5, durationSeconds / speed);
    const wheelSvg = session.wheelSvg;
    wheelSvg.style.transition = "none";
    wheelSvg.style.transform = "rotate(0deg)";
    void wheelSvg.offsetWidth;
    wheelSvg.style.transition = `transform ${duration}s cubic-bezier(.12,.72,.18,1)`;
    wheelSvg.style.transform = `rotate(${degrees}deg)`;
    session.phase = "animating";
    // Spin audio follows the genuine rotation only: one onset transient, one
    // loop instance whose playback rate tracks angular velocity, a tick per
    // real sector crossing (rate-limited), then loop fade-out + stop + snap.
    sfx(duration < 1.8 ? "wheel_fast_spin" : "wheel_spin_start");
    if (!reducedMotion && duration > 0) {
      session.audioStarted = true;
      startNamedLoop("wheel", "wheel_spin_loop");
      const startedAt = performance.now();
      let lastSector = 0;
      let lastArrowSector = 0;
      let lastTickAt = 0;
      let lastSpeedAt = 0;
      let lastAngle = 0;
      let lastSampleAt = startedAt;
      const sample = () => {
        if (session.done || session.cancelled) return;
        const now = performance.now();
        const t = Math.min(1, (now - startedAt) / (duration * 1000));
        const angle = Math.abs(degrees) * cubicBezierEase(t);
        const sector = Math.floor(angle / step);
        if (sector !== lastArrowSector) {
          lastArrowSector = sector;
          bumpOrbitArrow();
        }
        if (sector !== lastSector && now - lastTickAt >= 45) {
          lastSector = sector;
          lastTickAt = now;
          sfx("wheel_sector_tick");
        }
        if (now - lastSpeedAt >= 80) {
          const velocityDegPerSec = Math.abs(angle - lastAngle) / Math.max(1, now - lastSampleAt) * 1000;
          setNamedLoopSpeed("wheel", Math.min(2.2, Math.max(0.35, velocityDegPerSec / 720)));
          lastSpeedAt = now;
          lastAngle = angle;
          lastSampleAt = now;
        }
        if (t < 1) session.rafId = requestAnimationFrame(sample);
        else session.rafId = 0;
      };
      session.rafId = requestAnimationFrame(sample);
    }
    session.timerId = setTimeout(() => { void settleSpin(session); }, duration * 1000 + 30);
  });
}

export function spinToRandom(list, handlers, forcedTarget = null) {
  if (state.spinInProgress || (forcedTarget == null && list.length <= 1)) return Promise.resolve();
  if (!Array.isArray(list) || !list.length) return Promise.resolve();
  const validForced = forcedTarget != null && Number.isInteger(forcedTarget) && forcedTarget >= 0 && forcedTarget < list.length;
  const target = validForced ? forcedTarget : Math.floor(Math.random() * list.length);
  const pageKeys = keysFor(list);
  const session = {
    handlers,
    list: [...list],
    page: state.page,
    activeWheel: state.activeWheel,
    pageKeys,
    allKeys: keysFor(state.visibleGames),
    target,
    targetKey: pageKeys[target],
    selectionAtStart: state.selected,
    selectionRevisionAtStart: state.selectionRevision || 0,
    phase: "pending",
    cancelled: false,
    done: false,
    settledCleanly: false,
    wheelSvg: null,
    timerId: 0,
    rafId: 0,
    audioStarted: false,
    resolveAnimation: null,
    resolveCancel: null,
    unregister: null,
  };
  state.spinInProgress = true;
  session.unregister = registerSpinCancel((reason) => cancelSession(session, reason));
  const cancelPromise = new Promise((resolve) => { session.resolveCancel = resolve; });
  const backend = Promise.resolve()
    .then(() => invoke("spin_wheel", { sliceCount: list.length, targetSlice: target }))
    .catch(() => ({ targetSlice: target, totalDurationSeconds: 3.2 }));
  return (async () => {
    try {
      const plan = await Promise.race([backend, cancelPromise]);
      if (session.cancelled || session.done) return;
      if (!contextValid(session) || !targetValid(session)) {
        session.reason = "stale-context";
        finishSession(session, { render: true });
        return;
      }
      // The plan supplies timing only: target index and game identity stay
      // pinned to the pre-backend snapshot and are re-verified before settle.
      const planDuration = Number(plan?.totalDurationSeconds);
      const durationSeconds = Number.isFinite(planDuration) && planDuration > 0 ? planDuration : 3.2;
      await animateWheel(session, durationSeconds);
    } catch (error) {
      console.warn("spin lifecycle failed", error);
    } finally {
      finishSession(session, { render: !session.settledCleanly });
    }
  })();
}
