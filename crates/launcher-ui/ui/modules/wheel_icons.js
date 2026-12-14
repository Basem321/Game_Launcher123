import { currentPageGames, invoke, state } from "./state.js";
import { gameIconPath } from "./hero-media.js";


/// BUG-119: icon/media completions arrive one-by-one under the
/// pointer; coalesce full rebuilds to one per animation frame.
let renderScheduled = false;
function scheduleRenderWheel(redraw) {
  if (renderScheduled) return;
  renderScheduled = true;
  requestAnimationFrame(() => {
    renderScheduled = false;
    redraw();
  });
}

export function itemIcon(game) {
  const path = gameIconPath(game);
  return path ? state.iconCache[path.toLowerCase()] || "" : "";
}

export function requestGameIcon(game, renderWheelFn) {
  const path = gameIconPath(game);
  const key = path.toLowerCase();
  if (!path || Object.hasOwn(state.iconCache, key) || state.pendingIcons.has(key)) return;
  state.pendingIcons.add(key);
  invoke("get_game_icon", { path })
    .then((icon) => {
      state.iconCache[key] = icon || "";
      const onCurrentPage = currentPageGames().some((item) =>
        gameIconPath(item).toLowerCase() === key ||
        (Array.isArray(item.Franchise) && item.Franchise.some((child) => gameIconPath(child).toLowerCase() === key)));
      if (onCurrentPage) scheduleRenderWheel(renderWheelFn);
    })
    .catch(() => { state.iconCache[key] = ""; })
    .finally(() => state.pendingIcons.delete(key));
}

