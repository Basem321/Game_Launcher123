// Progress indicator helper for Cards View artwork loading.
import { state } from "./state.js";

export function updateArtworkProgress(artSettled, artPending, artRetryable) {
  if (typeof document === "undefined") return;
  const el = document.getElementById("cardsProgress");
  if (!el) return;
  const total = state.visibleGames?.length || state.games?.length || 0;
  if (!total) {
    el.hidden = true;
    return;
  }
  const done = Math.min(total, artSettled.size);
  const busy = artPending.size > 0 || artRetryable.size > 0;
  if (!busy && done >= total) {
    el.hidden = true;
    el.textContent = "";
    return;
  }
  if (done > 0 || busy) {
    el.textContent = `Loading artwork ${done}/${total}`;
    el.hidden = false;
  }
}
