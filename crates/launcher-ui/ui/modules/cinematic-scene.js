// Radial Cinematic Experience controller:
// Restrained 2.5D background parallax, single-card hover tilt, hidden/reduced-
// motion pausing, and brief view/selection transitions. Decorative only; never
// moves interactive foreground controls, never fetches media, no idle loop.

export const PARALLAX_LIMITS = Object.freeze({ bg: 4, glow: 5, fg: 2 });
export const CARD_TILT_LIMIT_DEG = 6;
export const POINTER_MIN_INTERVAL_MS = 16; // rAF cadence on active hover only
export const MAX_PARTICLES = 6;
const NARROW_VIEWPORT_MAX = 760;

export function clamp(value, min, max) {
  const n = Number(value);
  return Number.isFinite(n) ? Math.min(max, Math.max(min, n)) : 0;
}
const round2 = (v) => Math.round(v * 100) / 100 || 0;
const nowMs = () => (typeof performance !== "undefined" ? performance.now() : Date.now());

export function computeParallaxOffsets(clientX, clientY, width, height) {
  const nx = clamp((Number(clientX) / (Number(width) || 1)) * 2 - 1, -1, 1);
  const ny = clamp((Number(clientY) / (Number(height) || 1)) * 2 - 1, -1, 1);
  return {
    bgX: round2(clamp(-nx * PARALLAX_LIMITS.bg, -PARALLAX_LIMITS.bg, PARALLAX_LIMITS.bg)),
    bgY: round2(clamp(-ny * PARALLAX_LIMITS.bg, -PARALLAX_LIMITS.bg, PARALLAX_LIMITS.bg)),
    glowX: round2(clamp(nx * PARALLAX_LIMITS.glow, -PARALLAX_LIMITS.glow, PARALLAX_LIMITS.glow)),
    glowY: round2(clamp(ny * PARALLAX_LIMITS.glow, -PARALLAX_LIMITS.glow, PARALLAX_LIMITS.glow)),
    fgX: round2(clamp(nx * PARALLAX_LIMITS.fg, -PARALLAX_LIMITS.fg, PARALLAX_LIMITS.fg)),
    fgY: round2(clamp(ny * PARALLAX_LIMITS.fg, -PARALLAX_LIMITS.fg, PARALLAX_LIMITS.fg)),
  };
}

export function computeCardTilt(clientX, clientY, rect, limitDeg = CARD_TILT_LIMIT_DEG) {
  const w = Number(rect?.width) || 0;
  const h = Number(rect?.height) || 0;
  if (w <= 0 || h <= 0) return { rx: 0, ry: 0, gx: 50, gy: 50 };
  const px = clamp((Number(clientX) - (Number(rect.left) || 0)) / w, 0, 1);
  const py = clamp((Number(clientY) - (Number(rect.top) || 0)) / h, 0, 1);
  const cap = Math.max(0, Number(limitDeg) || 0);
  return {
    rx: round2(clamp((0.5 - py) * 2 * cap, -cap, cap)),
    ry: round2(clamp((px - 0.5) * 2 * cap, -cap, cap)),
    gx: round2(px * 100),
    gy: round2(py * 100),
  };
}

export function canUsePointerEffects({
  enabled = true, hidden = false, reducedMotion = false, finePointer = true, width = 1280,
} = {}) {
  return Boolean(enabled) && !hidden && !reducedMotion && Boolean(finePointer) && Number(width) > NARROW_VIEWPORT_MAX;
}

function queryMatches(query) {
  try { return typeof matchMedia === "function" ? Boolean(matchMedia(query)?.matches) : false; }
  catch { return false; }
}

function watchMedia(query, onChange) {
  try {
    const mq = typeof matchMedia === "function" ? matchMedia(query) : null;
    if (!mq || typeof mq.addEventListener !== "function") return () => {};
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener?.("change", onChange);
  } catch { return () => {}; }
}

export function createCinematicController({ state, doc = globalThis.document, win = globalThis.window } = {}) {
  let enabled = state?.prefs?.cinematicEffects !== false;
  let rafId = 0, throttleTimer = 0, pendingPointer = null, lastUpdateAt = 0;
  let activeTile = null, destroyed = false;
  let lastCardsMode = Boolean(doc?.body?.classList?.contains("cards-mode"));
  let lastWrappedActive = false;
  const timers = { pulse: 0, view: 0, wrapped: 0 };
  const transientRafs = { pulse: 0, view: 0, wrapped: 0 };
  const transientTargets = { pulse: null, view: null, wrapped: null };

  const isReducedMotion = () => queryMatches("(prefers-reduced-motion: reduce)");
  const isFinePointer = () => queryMatches("(hover: hover)") && queryMatches("(pointer: fine)");
  const isHidden = () => Boolean(doc?.hidden);

  function setRootOffsets(bgX, bgY, glowX, glowY, fgX, fgY) {
    const style = doc?.documentElement?.style;
    if (!style?.setProperty) return;
    style.setProperty("--parallax-bg-x", `${bgX}px`);
    style.setProperty("--parallax-bg-y", `${bgY}px`);
    style.setProperty("--parallax-glow-x", `${glowX}px`);
    style.setProperty("--parallax-glow-y", `${glowY}px`);
    style.setProperty("--parallax-fg-x", `${fgX}px`);
    style.setProperty("--parallax-fg-y", `${fgY}px`);
  }

  function resetTile(tile) {
    if (!tile) return;
    tile.style?.setProperty("--tile-rx", "0deg");
    tile.style?.setProperty("--tile-ry", "0deg");
    tile.style?.setProperty("--tile-glare-opacity", "0");
    const glare = tile.querySelector?.(".tile-glare");
    if (glare?.style) glare.style.transform = "translate3d(-40%, -40%, 0)";
    if (tile.dataset) delete tile.dataset.tilting;
  }

  function clearActiveTile() {
    if (activeTile) { resetTile(activeTile); activeTile = null; }
  }

  function cancelPendingFrame() {
    if (throttleTimer) { clearTimeout(throttleTimer); throttleTimer = 0; }
    if (rafId) {
      try { win?.cancelAnimationFrame?.(rafId); } catch { /* noop */ }
      rafId = 0;
    }
    pendingPointer = null;
  }

  function clearTransient(key) {
    if (timers[key]) { clearTimeout(timers[key]); timers[key] = 0; }
    if (transientRafs[key]) {
      try { win?.cancelAnimationFrame?.(transientRafs[key]); } catch { /* noop */ }
      transientRafs[key] = 0;
    }
    const target = transientTargets[key];
    if (target) {
      target.el?.classList?.remove(target.className);
      transientTargets[key] = null;
    }
  }

  function clearAllTransients() {
    for (const key of Object.keys(timers)) clearTransient(key);
  }

  function resetAll() {
    cancelPendingFrame();
    clearAllTransients();
    setRootOffsets(0, 0, 0, 0, 0, 0);
    clearActiveTile();
  }

  const active = () => canUsePointerEffects({
    enabled, hidden: isHidden(), reducedMotion: isReducedMotion(),
    finePointer: isFinePointer(), width: win?.innerWidth ?? 1280,
  });

  function syncClasses() {
    doc?.body?.classList?.toggle("cinematic-effects-off", !enabled);
    doc?.body?.classList?.toggle("cinematic-paused", isHidden());
  }

  function flushPointer() {
    rafId = 0;
    const pointer = pendingPointer;
    pendingPointer = null;
    if (!pointer || destroyed || !active()) { resetAll(); return; }
    lastUpdateAt = nowMs();
    const o = computeParallaxOffsets(pointer.x, pointer.y, win?.innerWidth || 1, win?.innerHeight || 1);
    setRootOffsets(o.bgX, o.bgY, o.glowX, o.glowY, o.fgX, o.fgY);
    if (activeTile && activeTile.isConnected === false) activeTile = null;
    const tile = pointer.tile;
    if (tile && tile.isConnected !== false) {
      if (activeTile && activeTile !== tile) resetTile(activeTile);
      activeTile = tile;
      const subtle = doc?.documentElement?.dataset?.fx === "subtle";
      const t = computeCardTilt(pointer.x, pointer.y, tile.getBoundingClientRect?.(), subtle ? 3 : CARD_TILT_LIMIT_DEG);
      tile.style?.setProperty("--tile-rx", `${t.rx}deg`);
      tile.style?.setProperty("--tile-ry", `${t.ry}deg`);
      tile.style?.setProperty("--tile-glare-x", `${t.gx}%`);
      tile.style?.setProperty("--tile-glare-y", `${t.gy}%`);
      tile.style?.setProperty("--tile-glare-opacity", subtle ? "0.45" : "0.9");
      const glare = tile.querySelector?.(".tile-glare");
      if (glare?.style) glare.style.transform = `translate3d(${(t.gx - 50) * 0.65}%, ${(t.gy - 50) * 0.65}%, 0)`;
      if (tile.dataset) tile.dataset.tilting = "1";
    } else if (activeTile) {
      clearActiveTile();
    }
  }

  function findCardsTile(target) {
    const grid = doc?.getElementById?.("cardsGrid");
    if (!grid || !target?.closest) return null;
    const tile = target.closest(".game-tile");
    return tile && (typeof grid.contains !== "function" || grid.contains(tile)) ? tile : null;
  }

  function scheduleFlush() {
    if (rafId || throttleTimer || !pendingPointer) return;
    const wait = lastUpdateAt > 0 ? POINTER_MIN_INTERVAL_MS - (nowMs() - lastUpdateAt) : 0;
    const queueRaf = () => {
      throttleTimer = 0;
      if (destroyed || !pendingPointer || !active()) { pendingPointer = null; return; }
      if (typeof win?.requestAnimationFrame === "function") rafId = win.requestAnimationFrame(flushPointer);
      else flushPointer();
    };
    if (wait > 0) throttleTimer = setTimeout(queueRaf, wait);
    else queueRaf();
  }

  function onPointerMove(event) {
    if (destroyed || (event?.pointerType && event.pointerType !== "mouse" && event.pointerType !== "pen") || !active()) return;
    pendingPointer = { x: event.clientX, y: event.clientY, tile: findCardsTile(event.target) };
    scheduleFlush();
  }

  function triggerTransientClass(el, className, durationMs, key) {
    clearTransient(key);
    if (!el?.classList || !enabled || isHidden() || isReducedMotion()) return;
    transientTargets[key] = { el, className };
    const apply = () => {
      transientRafs[key] = 0;
      if (!destroyed && enabled && !isHidden() && !isReducedMotion()) el.classList.add(className);
    };
    if (typeof win?.requestAnimationFrame === "function") transientRafs[key] = win.requestAnimationFrame(apply);
    else apply();
    timers[key] = setTimeout(() => clearTransient(key), durationMs);
  }

  function setEnabled(next) {
    enabled = next !== false;
    syncClasses();
    if (!enabled) resetAll();
  }

  const onVisibility = () => { syncClasses(); if (isHidden()) resetAll(); };
  const onLeave = () => resetAll();
  const onResize = () => { if (!active()) resetAll(); };
  const onPrefsLoaded = () => setEnabled(state?.prefs?.cinematicEffects !== false);
  const cleanups = [];
  const bind = (target, type, fn, opts) => {
    if (!target?.addEventListener) return;
    target.addEventListener(type, fn, opts);
    cleanups.push(() => target.removeEventListener?.(type, fn, opts));
  };

  syncClasses();
  bind(doc, "pointermove", onPointerMove, { passive: true });
  bind(doc?.documentElement, "pointerleave", onLeave);
  bind(doc, "visibilitychange", onVisibility);
  bind(doc, "radial-prefs-loaded", onPrefsLoaded);
  bind(win, "blur", onLeave);
  bind(win, "resize", onResize, { passive: true });
  cleanups.push(watchMedia("(prefers-reduced-motion: reduce)", () => { if (isReducedMotion()) resetAll(); }));
  cleanups.push(watchMedia("(hover: hover) and (pointer: fine)", () => { if (!isFinePointer()) resetAll(); }));

  const observers = [];
  const observe = (el, opts, cb) => {
    if (!el || typeof MutationObserver !== "function") return;
    const obs = new MutationObserver(cb);
    obs.observe(el, opts);
    observers.push(obs);
  };
  observe(doc?.getElementById?.("gameTitle"), { childList: true, characterData: true }, () => {
    triggerTransientClass(doc?.getElementById?.("rightCard"), "is-selection-pulse", 440, "pulse");
  });
  observe(doc?.body, { attributes: true, attributeFilter: ["class"] }, () => {
    const cardsMode = Boolean(doc.body.classList?.contains("cards-mode"));
    if (cardsMode === lastCardsMode) return;
    lastCardsMode = cardsMode;
    clearActiveTile();
    triggerTransientClass(cardsMode ? doc.getElementById?.("cardsView") : doc.querySelector?.(".wheel-stage"), "is-view-entering", 220, "view");
  });
  observe(doc?.querySelector?.(".primary-nav"), { subtree: true, attributes: true, attributeFilter: ["aria-current"] }, () => {
    const wrappedActive = doc.querySelector?.('[data-primary-view="wrapped"]')?.getAttribute?.("aria-current") === "page";
    if (wrappedActive && !lastWrappedActive) triggerTransientClass(doc.querySelector?.(".wheel-wrap"), "is-wrapped-entering", 250, "wrapped");
    lastWrappedActive = wrappedActive;
  });
  observe(doc?.getElementById?.("cardsGrid"), { childList: true }, () => {
    if (activeTile && activeTile.isConnected === false) activeTile = null;
  });

  function destroy() {
    destroyed = true;
    resetAll();
    observers.forEach((o) => o.disconnect?.());
    observers.length = 0;
    cleanups.forEach((fn) => fn());
    cleanups.length = 0;
  }

  return {
    setEnabled, reset: resetAll, destroy,
    hasPendingFrame: () => rafId !== 0 || throttleTimer !== 0 || Object.values(transientRafs).some(Boolean),
    isEnabled: () => enabled,
  };
}

let singleton = null;
export function initCinematicScene(options = {}) {
  if (singleton) singleton.destroy();
  singleton = createCinematicController(options);
  return singleton;
}
export function setCinematicEffectsEnabled(enabled) { singleton?.setEnabled(enabled); }
