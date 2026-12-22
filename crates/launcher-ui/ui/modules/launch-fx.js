// Launch ignition visual ripple + preview zoom (compositor-only).
import { getFxMode, notifyGameLaunched, notifyGameLaunchFailed } from "./fx-controller.js";

export function triggerLaunchIgnition(button) {
  const artBox = document.getElementById("artworkBox");
  if (getFxMode() !== "off") {
    const rect = button?.getBoundingClientRect?.();
    if (rect && typeof document !== "undefined") {
      const rip = document.createElement("span");
      rip.className = "launch-ripple";
      rip.style.left = `${rect.left + rect.width / 2}px`;
      rip.style.top = `${rect.top + rect.height / 2}px`;
      document.body.appendChild(rip);
      setTimeout(() => rip.remove(), 480);
    }
    artBox?.classList?.add("is-launching");
  }
  notifyGameLaunched();
  return () => artBox?.classList?.remove("is-launching");
}

export function resetLaunchIgnition(clearZoom) {
  clearZoom?.();
  notifyGameLaunchFailed();
}
