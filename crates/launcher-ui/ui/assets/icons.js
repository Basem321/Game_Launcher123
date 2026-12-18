/* Radial Launcher icon registry — single runtime renderer for every UI icon.
 *
 * The ICONS map between the registry markers is generated from the individual
 * SVG files in ./icons/ by tools/gen-icons.mjs. Edit the SVG file, then run
 * `node tools/gen-icons.mjs`; never hand-edit the map (a test enforces sync).
 *
 * Loaded two ways:
 *  - classic <script src="./assets/icons.js"> in index.html and hero.html
 *  - side-effect ES import from modules/icons.js
 * Everything is bundled locally: no network requests, no external fonts.
 */
(function (root) {
  "use strict";
  if (root.RadialIcons) return;

  // <icons:registry>
  const ICONS = {
    "activity": '<path d="M2.6 12h4.2l2.6-6.4 4.4 12.8 2.4-6.4h5.2"/>',
    "all-games": '<path d="M7.4 7.8h9.2a4.7 4.7 0 0 1 4.6 5.6l-.5 2.7a2.6 2.6 0 0 1-4.6 1.2l-1.4-1.9H9.3l-1.4 1.9a2.6 2.6 0 0 1-4.6-1.2l-.5-2.7a4.7 4.7 0 0 1 4.6-5.6Z"/><path d="M8.2 10.3v3.2M6.6 11.9h3.2"/><circle cx="15.2" cy="10.8" r="1" fill="currentColor" stroke="none"/><circle cx="17.4" cy="12.9" r="1" fill="currentColor" stroke="none"/>',
    "back": '<path d="M19 12H5M11.2 5.8 5 12l6.2 6.2"/>',
    "cards-view": '<rect x="8.4" y="3.4" width="11.2" height="14.2" rx="2.2" transform="rotate(10 14 10.5)" fill="currentColor" fill-opacity=".14" stroke-opacity=".55"/><rect x="4.4" y="6.2" width="11.4" height="14.4" rx="2.2" fill="currentColor" fill-opacity=".12"/><path d="M8.8 11.1v4.8l4.2-2.4z" fill="currentColor" stroke="none"/>',
    "check": '<path d="m5 12.6 4.4 4.4L19 7.4"/>',
    "chevron-down": '<path d="m6.5 9.2 5.5 5.5 5.5-5.5"/>',
    "chevron-right": '<path d="m9.2 6.5 5.5 5.5-5.5 5.5"/>',
    "clock": '<circle cx="12" cy="12" r="8.7"/><path d="M12 7.3V12l3.2 1.9"/>',
    "close": '<path d="M6.2 6.2 17.8 17.8M17.8 6.2 6.2 17.8"/>',
    "collections": '<rect x="3.6" y="3.6" width="7.2" height="7.2" rx="1.9" fill="currentColor" fill-opacity=".16"/><rect x="13.2" y="3.6" width="7.2" height="7.2" rx="1.9"/><rect x="3.6" y="13.2" width="7.2" height="7.2" rx="1.9"/><rect x="13.2" y="13.2" width="7.2" height="7.2" rx="1.9" fill="currentColor" fill-opacity=".16"/>',
    "edit": '<path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/><path d="m15 5 4 4"/>',
    "eye-off": '<path d="M2.5 12S6 5.6 12 5.6c1.3 0 2.5.3 3.6.7"/><path d="M6.4 6.8C4 8.4 2.5 12 2.5 12s3.5 6.4 9.5 6.4c1.6 0 3-.4 4.2-1"/><path d="M9.9 9.9a3 3 0 0 0 4.2 4.2"/><path d="M18.2 15.6c1.9-1.6 3.3-3.6 3.3-3.6S18 5.6 12 5.6"/><path d="m3.2 3.2 17.6 17.6"/>',
    "eye": '<path d="M2.5 12S6 5.6 12 5.6 21.5 12 21.5 12 18 18.4 12 18.4 2.5 12 2.5 12Z"/><circle cx="12" cy="12" r="2.9"/>',
    "filter": '<path d="M3.8 5h16.4l-6.4 7.4v5.3l-3.6 1.8v-7.1L3.8 5Z"/>',
    "folder": '<path d="M3.4 7.4a2 2 0 0 1 2-2h4.1l2.1 2.4h7a2 2 0 0 1 2 2v7.8a2 2 0 0 1-2 2H5.4a2 2 0 0 1-2-2V7.4Z"/>',
    "fullscreen": '<path d="M8.6 3.6h-5v5M15.4 3.6h5v5M8.6 20.4h-5v-5M15.4 20.4h5v-5"/>',
    "guard": '<path d="M12 2.8 19.2 5.5v5.7c0 4.5-2.9 8.2-7.2 10-4.3-1.8-7.2-5.5-7.2-10V5.5L12 2.8Z"/><path d="m8.8 11.8 2.2 2.2 4.4-4.4"/>',
    "history": '<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7.5V12l3.5 2"/>',
    "info": '<circle cx="12" cy="12" r="8.8"/><path d="M12 11.2v5.2"/><path d="M12 7.7h.01"/>',
    "launcher": '<g transform="rotate(42 12 12)"><path d="M12 2.4c2.2 1.9 3.4 4.6 3.4 7.6v4.6H8.6V10c0-3 1.2-5.7 3.4-7.6Z"/><circle cx="12" cy="9.2" r="1.5"/><path d="M8.6 11.8 5.9 15.4v2.8l2.7-1.6M15.4 11.8l2.7 3.6v2.8l-2.7-1.6"/><path d="M10.3 14.8c-.3 2.2.2 4.2 1.7 5.7 1.5-1.5 2-3.5 1.7-5.7"/></g><ellipse cx="12" cy="12" rx="10.1" ry="4.3" transform="rotate(-33 12 12)" stroke-opacity=".55"/>',
    "library": '<rect x="3.8" y="4.2" width="3.4" height="14.6" rx="1" fill="currentColor" fill-opacity=".16"/><rect x="9.1" y="4.2" width="3.4" height="14.6" rx="1"/><rect x="14.4" y="4.4" width="3.4" height="14.6" rx="1" transform="rotate(12 16.1 11.7)"/><path d="M3 20.4h18"/>',
    "link": '<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>',
    "loader": '<path d="M12 3.2a8.8 8.8 0 1 0 8.8 8.8"/>',
    "minimize": '<path d="M5.5 12h13"/>',
    "more": '<circle cx="5.2" cy="12" r="1.7" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.7" fill="currentColor" stroke="none"/><circle cx="18.8" cy="12" r="1.7" fill="currentColor" stroke="none"/>',
    "mouse": '<rect x="7.2" y="2.8" width="9.6" height="18.4" rx="4.8"/><path d="M12 6.2v3.4"/>',
    "mute": '<path d="M11 4.6 6.6 8.3H3.5v7.4h3.1l4.4 3.7V4.6Z"/><path d="m15.8 9.4 5.2 5.2M21 9.4l-5.2 5.2"/>',
    "pause": '<rect x="6.4" y="5" width="4.2" height="14" rx="1.4" fill="currentColor" stroke="none"/><rect x="13.4" y="5" width="4.2" height="14" rx="1.4" fill="currentColor" stroke="none"/>',
    "pin-off": '<g transform="rotate(24 12 12)"><path d="M8.6 3.6h6.8l-1 4.8 2.4 2.5v1.7H7.2v-1.7l2.4-2.5-1-4.8Z" fill="currentColor" stroke="currentColor" stroke-width="1.2"/><path d="M12 12.8v7.8"/></g><path d="M4.4 4.4 19.6 19.6"/>',
    "pin": '<g transform="rotate(24 12 12)"><path d="M8.6 3.6h6.8l-1 4.8 2.4 2.5v1.7H7.2v-1.7l2.4-2.5-1-4.8Z" fill="currentColor" stroke="currentColor" stroke-width="1.2"/><path d="M12 12.8v7.8"/></g>',
    "play": '<path d="M7.6 5.2v13.6l11-6.8z" fill="currentColor" stroke="currentColor" stroke-width="1.4"/>',
    "power": '<path d="M12 3.2v8.2"/><path d="M6.9 6.7a7.4 7.4 0 1 0 10.2 0"/>',
    "refresh": '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
    "search": '<circle cx="10.9" cy="10.9" r="6.4"/><path d="m15.7 15.7 4.6 4.6"/>',
    "settings": '<path d="M10.32 5.51L10.51 2.82L13.49 2.82L13.68 5.51L15.4 6.23L17.44 4.46L19.54 6.56L17.77 8.6L18.49 10.32L21.18 10.51L21.18 13.49L18.49 13.68L17.77 15.4L19.54 17.44L17.44 19.54L15.4 17.77L13.68 18.49L13.49 21.18L10.51 21.18L10.32 18.49L8.6 17.77L6.56 19.54L4.46 17.44L6.23 15.4L5.51 13.68L2.82 13.49L2.82 10.51L5.51 10.32L6.23 8.6L4.46 6.56L6.56 4.46L8.6 6.23ZM12 9.1a2.9 2.9 0 1 0 0 5.8 2.9 2.9 0 1 0 0-5.8Z" fill="currentColor" fill-rule="evenodd" stroke="currentColor" stroke-width="1.1"/>',
    "sort": '<path d="M4 7h10M4 12h7M4 17h4"/><path d="M17.5 5.8v12.4m0 0-3.2-3.2m3.2 3.2 3.2-3.2"/>',
    "sparkles": '<path d="M9.8 3.1 11.7 7.9l4.8 1.9-4.8 1.9-1.9 4.8-1.9-4.8L3.1 9.8l4.8-1.9L9.8 3.1Z" fill="currentColor" stroke="currentColor" stroke-width="1.2"/><path d="m18.3 13.6.9 2.2 2.2.9-2.2.9-.9 2.2-.9-2.2-2.2-.9 2.2-.9.9-2.2Z" fill="currentColor" stroke="currentColor" stroke-width=".9"/>',
    "stop": '<rect x="6.2" y="6.2" width="11.6" height="11.6" rx="2.4" fill="currentColor" stroke="none"/>',
    "volume": '<path d="M11 4.6 6.6 8.3H3.5v7.4h3.1l4.4 3.7V4.6Z"/><path d="M15.6 8.7a4.7 4.7 0 0 1 0 6.6"/><path d="M18.4 5.9a8.6 8.6 0 0 1 0 12.2"/>',
    "warning": '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
    "wheel-view": '<circle cx="12" cy="12" r="2.4" fill="currentColor" stroke="none"/><path d="M12.69 4.83A7.2 7.2 0 0 1 16.58 6.44" stroke-width="3.4" stroke-linecap="butt"/><path d="M17.56 7.42A7.2 7.2 0 0 1 19.17 11.31" stroke-width="3.4" stroke-linecap="butt" stroke-opacity=".38"/><path d="M19.17 12.69A7.2 7.2 0 0 1 17.56 16.58" stroke-width="3.4" stroke-linecap="butt" stroke-opacity=".38"/><path d="M16.58 17.56A7.2 7.2 0 0 1 12.69 19.17" stroke-width="3.4" stroke-linecap="butt" stroke-opacity=".38"/><path d="M11.31 19.17A7.2 7.2 0 0 1 7.42 17.56" stroke-width="3.4" stroke-linecap="butt" stroke-opacity=".38"/><path d="M6.44 16.58A7.2 7.2 0 0 1 4.83 12.69" stroke-width="3.4" stroke-linecap="butt" stroke-opacity=".38"/><path d="M4.83 11.31A7.2 7.2 0 0 1 6.44 7.42" stroke-width="3.4" stroke-linecap="butt" stroke-opacity=".38"/><path d="M7.42 6.44A7.2 7.2 0 0 1 11.31 4.83" stroke-width="3.4" stroke-linecap="butt" stroke-opacity=".38"/>',
  };
  // </icons:registry>

  const NAME_RE = /^[a-z0-9-]+$/;
  const SIZE_MIN = 8;
  const SIZE_MAX = 64;

  function has(name) {
    return typeof name === "string" && NAME_RE.test(name) && Object.prototype.hasOwnProperty.call(ICONS, name);
  }

  function body(name) {
    return has(name) ? ICONS[name] : "";
  }

  function names() {
    return Object.keys(ICONS).sort();
  }

  function escapeAttr(value) {
    return String(value).replace(/[&<>"']/g, (ch) => (
      { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch]
    ));
  }

  function clampSize(value) {
    if (value == null || value === "") return 0;
    const n = Number(value);
    if (!Number.isFinite(n) || n <= 0) return 0;
    return Math.min(SIZE_MAX, Math.max(SIZE_MIN, Math.round(n)));
  }

  /// Returns a complete inline <svg> string for a registered icon, or "" for
  /// an unknown name (callers never inject unregistered markup). Decorative by
  /// default (aria-hidden); pass `label` for a standalone meaningful icon.
  function svg(name, opts) {
    if (!has(name)) return "";
    const o = opts || {};
    const classes = ["icon-svg", "icon-" + name];
    if (o.className) {
      for (const part of String(o.className).split(/\s+/)) if (part) classes.push(part);
    }
    const size = clampSize(o.size);
    const style = size ? ' style="--icon-size:' + size + 'px"' : "";
    const a11y = o.label
      ? ' role="img" aria-label="' + escapeAttr(o.label) + '"'
      : ' aria-hidden="true"';
    return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"'
      + ' stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"'
      + ' class="' + classes.join(" ") + '" focusable="false" data-icon-name="' + name + '"'
      + a11y + style + ">" + ICONS[name] + "</svg>";
  }

  /// Fills every [data-icon] element under `scope` that has not been hydrated
  /// yet. Idempotent; safe to call on dynamically inserted subtrees.
  function hydrate(scope) {
    if (typeof document === "undefined") return;
    const host = scope && typeof scope.querySelectorAll === "function" ? scope : document;
    if (typeof host.querySelectorAll !== "function") return;
    const nodes = host.querySelectorAll("[data-icon]:not([data-icon-ready])");
    for (const node of nodes) {
      const name = node.getAttribute("data-icon");
      if (!has(name)) {
        node.setAttribute("data-icon-ready", "missing");
        continue;
      }
      const size = clampSize(node.getAttribute("data-icon-size"));
      if (size && node.style && typeof node.style.setProperty === "function") {
        node.style.setProperty("--icon-size", size + "px");
      }
      node.innerHTML = svg(name);
      node.setAttribute("data-icon-ready", "1");
    }
  }

  root.RadialIcons = Object.freeze({
    version: 1,
    names,
    has,
    body,
    svg,
    hydrate,
  });

  if (typeof document !== "undefined") {
    if (document.readyState === "loading" && typeof document.addEventListener === "function") {
      document.addEventListener("DOMContentLoaded", () => hydrate(document), { once: true });
    } else {
      hydrate(document);
    }
  }
})(typeof globalThis !== "undefined" ? globalThis : window);
