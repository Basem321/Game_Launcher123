// Top-of-wheel arrow marker: knocked whenever a slice passes the top
// during a spin or the selection/page changes, then springs back to its
// resting place. Dependency-free so spin and navigation can call it
// without importing rendering modules.
const MIN_HIT_GAP_MS = 80;
let lastHitAt = 0;

export function bumpOrbitArrow() {
  const arrow = document.getElementById("orbitArrow");
  if (!arrow?.classList) return;
  if (globalThis.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches) return;
  const now = performance.now();
  if (now - lastHitAt < MIN_HIT_GAP_MS) return;
  lastHitAt = now;
  arrow.classList.remove("is-hit");
  void arrow.offsetWidth; // restart the CSS keyframes on every hit
  arrow.classList.add("is-hit");
}
