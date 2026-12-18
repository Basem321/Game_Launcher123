// Thin ES-module facade over the shared icon registry (assets/icons.js).
// Components call these helpers instead of hand-writing inline SVG or
// unicode/emoji glyphs. The registry itself is a classic script so
// hero.html can load it without a module graph; importing it here is a
// no-op when it already ran.
import "../assets/icons.js";

const registry = () => globalThis.RadialIcons;

/// Complete <svg> markup for an icon name ("" for unknown names).
export function iconSvg(name, opts = {}) {
  const api = registry();
  return api ? api.svg(name, opts) : "";
}

/// Wrapper <span class="icon"> containing one registry icon. Safe for
/// DOM APIs: the markup comes only from the static registry.
export function createIcon(name, opts = {}) {
  const wrap = document.createElement("span");
  wrap.className = opts.className ? `icon ${opts.className}` : "icon";
  wrap.innerHTML = iconSvg(name, opts);
  return wrap;
}

/// Replace the contents of an existing element with one registry icon.
export function setIcon(target, name, opts = {}) {
  if (!target) return;
  target.innerHTML = iconSvg(name, opts);
}

/// Swap a button between icon+label states without touching its id,
/// listeners, disabled flag, or surrounding markup (e.g. Play -> Launching).
export function setButtonContent(button, { icon, label, busy = false, ariaLabel } = {}) {
  if (!button) return;
  button.replaceChildren();
  if (icon) button.appendChild(createIcon(icon));
  if (label != null) {
    const text = document.createElement("span");
    text.className = "btn-label";
    text.textContent = label;
    button.appendChild(text);
  }
  if (ariaLabel) button.setAttribute("aria-label", ariaLabel);
  button.classList.toggle("is-busy", !!busy);
}

/// Hydrate any [data-icon] elements inside a freshly rendered subtree.
export function hydrateIcons(root) {
  registry()?.hydrate(root);
}
