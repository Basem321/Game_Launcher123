// Primary top-bar navigation (Library / Gaming Wrapped).
// Kept deliberately separate from the Advanced dialog's `.nav-tab` tabs:
// this module only ever queries `.primary-nav` / `.primary-nav-link`, so
// Guard/Network Path section state can never leak into primary navigation
// (or the other way round). Active state is always derived from the real
// wheel context (`state.activeWheel`), never from the last clicked button.
import { state } from "./state.js";

export const WRAPPED_WHEEL_NAME = "Gaming Wrapped";

/// True only for the real Gaming Wrapped synthetic wheel. Random, Timeline
/// and ordinary collections stay in the Library destination.
export function isWrappedWheel(wheel = state.activeWheel) {
  return !!(wheel && wheel.synthetic && wheel.name === WRAPPED_WHEEL_NAME);
}

/// Destination that matches the current wheel context.
export function activePrimaryView() {
  return isWrappedWheel() ? "wrapped" : "library";
}

/// Sync the two primary buttons from the actual UI context: exactly one
/// active button and exactly one aria-current="page".
export function syncPrimaryNav(root) {
  const scope = root || (typeof document !== "undefined" ? document : null);
  const links = scope && typeof scope.querySelectorAll === "function"
    ? scope.querySelectorAll(".primary-nav-link")
    : [];
  const active = activePrimaryView();
  for (const link of links) {
    const on = link?.dataset?.primaryView === active;
    link?.classList?.toggle("active", on);
    if (on) link?.setAttribute("aria-current", "page");
    else link?.removeAttribute("aria-current");
  }
}

/// Wire the scoped primary navigation buttons. Handlers are injected so
/// this module never duplicates wheel navigation or creates an import
/// cycle with navigation.js / guard-panel.js.
export function initPrimaryNavigation(handlers = {}) {
  const nav = typeof document !== "undefined" ? document.querySelector(".primary-nav") : null;
  if (!nav || typeof nav.querySelectorAll !== "function") return;
  const links = nav.querySelectorAll(".primary-nav-link");
  for (const button of links) {
    button.addEventListener("click", () => {
      const view = button.dataset?.primaryView;
      if (view === "library") {
        try { handlers.onLibrary?.(); } finally { syncPrimaryNav(); }
      } else if (view === "wrapped") {
        // Never activate Wrapped optimistically: navigation.openWrapped()
        // calls syncPrimaryNav() after the real wheel context changes.
        try {
          const result = handlers.onWrapped?.();
          if (result && typeof result.catch === "function") result.catch(() => syncPrimaryNav());
        } catch {
          syncPrimaryNav();
        }
      }
    });
  }
  syncPrimaryNav();
}
