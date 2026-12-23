// Launch ignition visual ripple + preview zoom (compositor-only).
import { getFxMode, notifyGameLaunched, notifyGameLaunchFailed } from "./fx-controller.js";

const RIPPLE_LIFETIME_MS = 480;
const RIPPLE_CLOSE_TARGET_MS = 450;
const MIN_CLOSE_DELAY_MS = 130;
let activeRipple = null;
let rippleTimer = 0;

function removeActiveRipple() {
  if (rippleTimer) { clearTimeout(rippleTimer); rippleTimer = 0; }
  if (activeRipple) { activeRipple.remove(); activeRipple = null; }
}

/// Close delay after a successful launch: enough for the 450ms ripple to
/// finish when starting from the click, never less than 130ms; Off skips
/// the ripple so only the short 130ms acknowledgement remains.
export function computeLaunchCloseDelay(elapsedMs, fxMode = getFxMode()) {
  if (fxMode === "off") return MIN_CLOSE_DELAY_MS;
  const elapsed = Math.max(0, Number(elapsedMs) || 0);
  return Math.max(MIN_CLOSE_DELAY_MS, RIPPLE_CLOSE_TARGET_MS - elapsed);
}

export function getLaunchCloseDelay(clickedAt) {
  const now = typeof performance !== "undefined" && typeof performance.now === "function" ? performance.now() : Date.now();
  return computeLaunchCloseDelay(now - Number(clickedAt || 0), getFxMode());
}

export function triggerLaunchIgnition(button) {
  removeActiveRipple();
  const artBox = document.getElementById("artworkBox");
  if (getFxMode() !== "off") {
    const rect = button?.getBoundingClientRect?.();
    if (rect && typeof document !== "undefined") {
      const rip = document.createElement("span");
      rip.className = "launch-ripple";
      rip.style.left = `${rect.left + rect.width / 2}px`;
      rip.style.top = `${rect.top + rect.height / 2}px`;
      document.body.appendChild(rip);
      activeRipple = rip;
      rippleTimer = setTimeout(() => {
        rippleTimer = 0;
        if (activeRipple === rip) activeRipple = null;
        rip.remove();
      }, RIPPLE_LIFETIME_MS);
    }
    artBox?.classList?.add("is-launching");
  }
  notifyGameLaunched();
  return () => artBox?.classList?.remove("is-launching");
}

export function resetLaunchIgnition(clearZoom) {
  removeActiveRipple();
  clearZoom?.();
  document.getElementById("artworkBox")?.classList?.remove("is-launching");
  notifyGameLaunchFailed();
}
