import { dom, invoke, sfx, state, wheelInteractionEnabled } from "./state.js";
import { gameIconPath } from "./hero-media.js";
import { renderDetails } from "./wheel-render.js";

function childIconUrl(child) {
  const path = gameIconPath(child);
  return path ? state.iconCache[path.toLowerCase()] || "" : "";
}

function requestChildIcon(child, redraw) {
  const path = gameIconPath(child);
  const key = path.toLowerCase();
  if (!path || Object.hasOwn(state.iconCache, key) || state.pendingIcons.has(key)) return;
  state.pendingIcons.add(key);
  invoke("get_game_icon", { path })
    .then((icon) => {
      state.iconCache[key] = icon || "";
      if (icon) redraw();
    })
    .catch(() => { state.iconCache[key] = ""; })
    .finally(() => state.pendingIcons.delete(key));
}

export function renderFranchisePopouts(list, handlers) {
  const parentIndex = state.hoveredIndex ?? state.selected;
  const parent = list[parentIndex];
  if (!parent || !Array.isArray(parent.Franchise) || !parent.Franchise.length) return;
  const children = parent.Franchise
    .filter((child) => child && (child.LaunchTarget || child.Path || child.ExePath))
    .slice(0, 6);
  if (!children.length) return;
  const parentAngle = (parentIndex + 0.5) * 360 / list.length;
  const spread = children.length > 1 ? Math.min(38, 8 + children.length * 5) : 0;
  const redraw = () => handlers.renderWheel();
  children.forEach((child, childIndex) => {
    const offset = children.length > 1 ? -spread / 2 + spread * childIndex / (children.length - 1) : 0;
    const [x, y] = polar(210, 210, 197, parentAngle + offset);
    const group = document.createElementNS("http://www.w3.org/2000/svg", "g");
    group.setAttribute("class", "franchise-popout");
    group.setAttribute("transform", `translate(${x.toFixed(1)} ${y.toFixed(1)})`);
    const childIcon = childIconUrl(child);
    if (childIcon) {
      const image = document.createElementNS("http://www.w3.org/2000/svg", "image");
      image.setAttribute("href", childIcon);
      image.setAttribute("x", "-7");
      image.setAttribute("y", "-7");
      image.setAttribute("width", "14");
      image.setAttribute("height", "14");
      image.setAttribute("preserveAspectRatio", "xMidYMid meet");
      image.setAttribute("class", "franchise-icon");
      group.appendChild(image);
    } else {
      requestChildIcon(child, redraw);
    }
    // BUG-122/123: invisible 40px hit area + keyboard operability.
    const hit = document.createElementNS("http://www.w3.org/2000/svg", "circle");
    hit.setAttribute("r", "20");
    hit.setAttribute("fill", "rgba(0,0,0,0)");
    hit.setAttribute("pointer-events", "all");
    group.appendChild(hit);
    const circle = document.createElementNS("http://www.w3.org/2000/svg", "circle");
    circle.setAttribute("r", "9");
    circle.setAttribute("class", state.hoveredFranchise?.parent === parent && state.hoveredFranchise.child === child
      ? "franchise-chip active" : "franchise-chip");
    group.appendChild(circle);
    const label = document.createElementNS("http://www.w3.org/2000/svg", "text");
    label.setAttribute("class", "franchise-label");
    label.textContent = String(childIndex + 1);
    group.appendChild(label);
    const title = document.createElementNS("http://www.w3.org/2000/svg", "title");
    title.textContent = child.Name || child.Label || "Franchise game";
    group.appendChild(title);
    group.addEventListener("mouseenter", () => {
      if (!wheelInteractionEnabled()) return;
      if (state.hoveredFranchise?.child !== child) {
        state.hoveredFranchise = { parent, child };
        sfx("menu_item_hover");
        redraw();
        renderDetails(handlers.setPage);
      }
    });
    group.addEventListener("mouseleave", () => {
      if (!wheelInteractionEnabled()) return;
      if (state.hoveredFranchise?.child === child) {
        state.hoveredFranchise = null;
        redraw();
        renderDetails(handlers.setPage);
      }
    });
    group.setAttribute("tabindex", "0");
    group.setAttribute("role", "button");
    group.setAttribute(
      "aria-label",
      `Launch ${child.Name || child.Label || "franchise game"}`,
    );
    group.addEventListener("focus", () => {
      if (!wheelInteractionEnabled()) return;
      if (state.hoveredFranchise?.child !== child) {
        state.hoveredFranchise = { parent, child };
        redraw();
        renderDetails(handlers.setPage);
      }
    });
    group.addEventListener("keydown", (event) => {
      if ((event.key === "Enter" || event.key === " ") && wheelInteractionEnabled()) {
        event.preventDefault();
        handlers.launchGame(child);
      }
    });
    group.addEventListener("click", () => {
      if (!wheelInteractionEnabled()) return;
      handlers.launchGame(child);
    });
    dom.slicesEl().appendChild(group);
  });
}

function polar(cx, cy, radius, degrees) {
  const rad = ((degrees - 90) * Math.PI) / 180;
  return [cx + radius * Math.cos(rad), cy + radius * Math.sin(rad)];
}
