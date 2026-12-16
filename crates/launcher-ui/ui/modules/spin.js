import { currentPageGames, dom, invoke, sfx, state } from "./state.js";
import { renderDetails, renderWheel } from "./wheel-render.js";
import { setNamedLoopSpeed, startNamedLoop, stopNamedLoop, stopNamedLoopAndWait } from "./hero-media.js";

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

// BUG-116: the caller (surpriseMe via spinToRandom) owns
// state.spinInProgress from before its backend call, so rapid
// activations cannot double-enter here. The flag is shared with
// wheel-render.js, which suppresses pointer commits while it is set.
function animateWheel(target, durationSeconds, handlers) {
  const list = currentPageGames();
  if (list.length <= 1) {
    state.selected = target;
    state.hoveredIndex = null;
    renderWheel(handlers);
    renderDetails(handlers.setPage);
    state.spinInProgress = false;
    return Promise.resolve();
  }
  // BUG-116: the caller (surpriseMe) owns state.spinInProgress from
  // before its backend call, so rapid activations cannot double-enter here.
  const selectionAtSpinStart = state.selected;
  const pageAtSpinStart = state.page;
  const step = 360 / list.length;
  const degrees = 360 * 4 - (target + 0.5) * step;
  const speed = Math.min(3, Math.max(0.4, Number(state.uiTheme.animSpeed) || 1));
  const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const duration = reducedMotion ? 0 : Math.max(0.5, durationSeconds / speed);
  const wheelSvg = dom.wheelSvg();
  wheelSvg.style.transition = "none";
  wheelSvg.style.transform = "rotate(0deg)";
  void wheelSvg.offsetWidth;
  wheelSvg.style.transition = `transform ${duration}s cubic-bezier(.12,.72,.18,1)`;
  wheelSvg.style.transform = `rotate(${degrees}deg)`;
  // Spin audio follows the genuine rotation only: one onset transient, one
  // loop instance whose playback rate tracks angular velocity, a tick per
  // real sector crossing (rate-limited), then loop fade-out + stop + snap.
  state.spinInProgress = true;
  sfx(duration < 1.8 ? "wheel_fast_spin" : "wheel_spin_start");
  let rafId = 0;
  if (!reducedMotion && duration > 0) {
    startNamedLoop("wheel", "wheel_spin_loop");
    const startedAt = performance.now();
    let lastSector = 0;
    let lastTickAt = 0;
    let lastSpeedAt = 0;
    let lastAngle = 0;
    let lastSampleAt = startedAt;
    const sample = () => {
      const now = performance.now();
      const t = Math.min(1, (now - startedAt) / (duration * 1000));
      const angle = Math.abs(degrees) * cubicBezierEase(t);
      const sector = Math.floor(angle / step);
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
      if (t < 1) rafId = requestAnimationFrame(sample);
    };
    rafId = requestAnimationFrame(sample);
  }
  return new Promise((resolve) => setTimeout(async () => {
    try {
      cancelAnimationFrame(rafId);
      if (!reducedMotion && duration > 0) {
        try {
          // Wait for the worker-confirmed fade completion before the stop sound.
          await stopNamedLoopAndWait("wheel");
          sfx("wheel_spin_stop");
        } catch (error) {
          // Fade not confirmed: never fake the stop sound. Best-effort
          // immediate stop, log it, and still finish the visual transition.
          console.warn("wheel loop fade acknowledgement failed; stopping immediately", error);
          stopNamedLoop("wheel", false);
        }
      }
      wheelSvg.style.transition = "none";
      wheelSvg.style.transform = "rotate(0deg)";
      // BUG-116: never overwrite a selection/page the user chose
      // while the spin was running.
      if (state.selected === selectionAtSpinStart && state.page === pageAtSpinStart) {
        state.selected = target;
        state.hoveredIndex = null;
        state.lastHovered = target;
        sfx("wheel_selection_snap");
      }
      renderWheel(handlers);
      renderDetails(handlers.setPage);
    } finally {
      state.spinInProgress = false;
      resolve();
    }
  }, duration * 1000 + 30));
}


export async function spinToRandom(list, handlers, forcedTarget = null) {
  if (state.spinInProgress || (forcedTarget == null && list.length <= 1)) return;
  state.spinInProgress = true;
  try {
    const target = forcedTarget != null && forcedTarget < list.length
      ? forcedTarget
      : Math.floor(Math.random() * list.length);
    const plan = await invoke("spin_wheel", { sliceCount: list.length, targetSlice: target })
      .catch(() => ({ targetSlice: target, totalDurationSeconds: 3.2 }));
    await animateWheel(plan.targetSlice, plan.totalDurationSeconds || 3.2, handlers);
  } finally {
    state.spinInProgress = false;
  }
}
