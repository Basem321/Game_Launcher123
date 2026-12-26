// Companion launcher links (backend `get_companions` / `unlink_companion`).
// A companion keeps its own name, executable and playtime, inherits the base
// game's media, and shows a "Launcher" label. "Not a launcher" unlinks it and
// persists the opt-out so rescans never re-link it.
import { invoke, state } from "./state.js";

const keyOf = (game) => String(game?.UniqueId || game?.Name || "");

export function companionFor(game) {
  const map = state.companions || {};
  const uid = String(game?.UniqueId || "").trim();
  if (uid && map[uid]) return map[uid];
  const name = String(game?.Name || "").trim();
  if (name && map[name]) return map[name];
  const key = keyOf(game);
  return key && map[key] ? map[key] : null;
}

export function companionLabel(game) {
  const info = companionFor(game);
  return info ? String(info.label || "Launcher") : "";
}

export function isCompanion(game) {
  return Boolean(companionFor(game));
}

export function applyCompanions(map) {
  state.companions = map && typeof map === "object" && !Array.isArray(map) ? map : {};
  return state.companions;
}

export async function loadCompanions() {
  try {
    return applyCompanions(await invoke("get_companions", {}));
  } catch {
    return state.companions || {};
  }
}

export async function unlinkCompanion(game) {
  const uniqueId = String(game?.UniqueId || "").trim();
  if (!uniqueId) throw new Error("missing game id");
  const map = await invoke("unlink_companion", { uniqueId });
  applyCompanions(map);
  delete state.mediaCache[uniqueId];
  delete state.mediaCache[game?.Name || ""];
  document.dispatchEvent(new CustomEvent("radial-artwork-invalidate", { detail: { key: uniqueId } }));
  document.dispatchEvent(new CustomEvent("radial-companions-changed", { detail: { key: uniqueId } }));
  return state.companions;
}

/// Item-menu action for a linked companion: "Not a launcher" undoes the link
/// and persists the opt-out so rescans never re-link it. Null for normal games.
export function companionMenuAction(game, callbacks) {
  if (!companionFor(game)) return null;
  return ["close", "Not a launcher", async () => {
    await unlinkCompanion(game);
    callbacks.renderWheel?.();
    callbacks.renderDetails?.();
  }];
}
