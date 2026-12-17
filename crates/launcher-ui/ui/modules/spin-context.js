import { state } from "./state.js";

// IND-07: central coordinator between the spin lifecycle (spin.js) and
// wheel-context mutations (navigation, collections, cards, modals,
// synthetic wheels). Synchronous context-changing actions are blocked while
// a spin is active; async actions that began before a spin cancelled the
// spin cleanly before replacing the visible wheel context.

let activeCancel = null;

export function spinGameKey(game) {
  return String(game?.UniqueId || game?.Name || "");
}

export function spinContextLocked() {
  return !!state.spinInProgress;
}

export function registerSpinCancel(cancelFn) {
  activeCancel = cancelFn;
  return () => {
    if (activeCancel === cancelFn) activeCancel = null;
  };
}

export function cancelSpinForContextChange(reason = "context") {
  if (!state.spinInProgress) return false;
  const cancel = activeCancel;
  activeCancel = null;
  if (typeof cancel === "function") {
    try { cancel(reason); } catch (error) { console.warn("spin context cancellation failed", error); }
  }
  state.spinInProgress = false;
  return true;
}
