# Radial Launcher Icon System

Single source of truth for every functional UI icon in the launcher shell
(`index.html`) and the video hero overlay (`hero.html`). Icons are local
vector assets rendered through one registry; there is no icon font, no
raster sprite sheet, no CDN and no runtime network request.

## 1. Design language

- **Canvas:** every icon is drawn on a `24 × 24` viewBox with a 1.8 px
  stroke, round caps and round joins. Geometry keeps at least a 2 px
  optical margin so nothing clips at 16 px.
- **Color:** `stroke="currentColor"` / `fill="currentColor"` only. Icons
  never hard-code hex, rgb, or named colors, so default, hover, active,
  focus, disabled and theme states are inherited from the surrounding
  control (`--accent`, `--accent-bright`, `--text-primary`,
  `--text-muted`, `--green`, `--text-faint`). Opacity variants
  (`fill-opacity`, `stroke-opacity`) are used for depth layers.
- **Style:** rounded, geometric, neon-friendly line icons with selective
  solid fills (`play`, `pause`, `stop`, `pin`, `more`, `settings`) so
  primary actions stay legible over dark artwork and video.
- **Legibility:** 14 px is the practical minimum (dropdown checks, tile
  meta); 16–19 px is the default in toolbars and buttons; 20–24 px is
  reserved for primary actions, the hero overlay and modal headings;
  34 px is the wheel centre hub.
- **Not icons:** the game wheel SVG (`#wheelSvg`), slice artwork/game
  icons, the brand mark (`brand-icon.png` / brand watermark), and the
  initials fallback in card artwork are content/branding and stay outside
  the icon system.

## 2. File layout

```
crates/launcher-ui/ui/
  assets/
    icons/                 41 individual SVG files (source of truth)
      activity.svg
      all-games.svg
      ...
      wheel-view.svg
    icons.js               runtime registry (classic IIFE script)
  modules/
    icons.js               ES-module facade used by UI modules
  index.html               shell markup with <span data-icon="…"> slots
  hero.html                hero overlay markup with data-icon slots
  styles.css               shared .icon / .icon-svg sizing rules
tools/
  gen-icons.mjs            regenerates the registry from assets/icons/*.svg
  test-icon-system.mjs     contract tests (assets, registry, usage, a11y)
```

- Each `assets/icons/<name>.svg` is a complete standalone SVG document:
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24"
  height="24" fill="none" stroke="currentColor" stroke-width="1.8"
  stroke-linecap="round" stroke-linejoin="round">…</svg>`.
- File names are kebab-case and must match `/^[a-z0-9-]+$/`.
- `assets/icons.js` embeds only the inner markup of each SVG between the
  `// <icons:registry>` / `// </icons:registry>` markers. The block is
  generated; never hand-edit it.

## 3. Registry runtime (`assets/icons.js`)

A classic script (no module graph required) so `hero.html` can load it
before its inline script. It exposes `globalThis.RadialIcons`:

| Member | Purpose |
| --- | --- |
| `names()` | Sorted list of registered icon names. |
| `has(name)` | Name validation (`/^[a-z0-9-]+$/` + own property). |
| `body(name)` | Raw inner SVG markup (`""` for unknown names). |
| `svg(name, opts)` | Complete `<svg>` string. `opts`: `{ size, className, label }`. Returns `""` for unknown names. |
| `hydrate(scope)` | Fills every `[data-icon]:not([data-icon-ready])` under `scope` (default `document`). Idempotent. |

Rendering details:

- Output `<svg>` carries `class="icon-svg icon-<name>"`, `focusable="false"`,
  `data-icon-name="<name>"`, and `style="--icon-size:<n>px"` when `size`
  is given (clamped to 8–64 px).
- Accessibility: icons are decorative by default (`aria-hidden="true"`).
  Pass `label` for a meaningful standalone icon to get
  `role="img" aria-label="…"` (attribute-escaped) instead.
- Hydration runs automatically on `DOMContentLoaded` when the script is
  loaded in a document. Dynamically inserted markup can call
  `RadialIcons.hydrate(root)` or use the facade helpers.
- No `fetch`, `XMLHttpRequest`, `import()`, `WebSocket` or external URL
  is present in the registry (only the SVG XML namespace).

## 4. ES-module facade (`modules/icons.js`)

UI modules never write inline `<svg>` or glyphs. They import:

| Helper | Use |
| --- | --- |
| `iconSvg(name, opts)` | SVG markup string (for template literals / `innerHTML`). |
| `createIcon(name, opts)` | Returns `<span class="icon …"><svg …></span>` DOM node. `opts.className` is added to the wrapper. |
| `setIcon(target, name, opts)` | Replaces `target`'s content with one registry icon (e.g. modal heading, guard summary). |
| `setButtonContent(button, { icon, label, busy, ariaLabel })` | Swaps a button between icon+label states while keeping its id, listeners and disabled state. Adds `.btn-label` and toggles `.is-busy` (spinner). |
| `hydrateIcons(root)` | Runs registry hydration on a subtree. |

The facade imports `../assets/icons.js` for side effects, so modules work
even when the classic script tag was not evaluated first.

## 5. Usage patterns

### Static HTML (`index.html`, `hero.html`)

```html
<script src="./assets/icons.js"></script>
...
<button class="sec-btn" id="panelRefreshBtn">
  <span class="icon" data-icon="refresh" aria-hidden="true"></span> Refresh
</button>
```

`hydrate()` replaces the empty span with the registry SVG on
`DOMContentLoaded`. Optional `data-icon-size="20"` sets `--icon-size` on
the wrapper.

### Dynamic DOM (modules)

```js
import { createIcon, iconSvg, setIcon, setButtonContent } from "./icons.js";

button.append(createIcon("play"), document.createTextNode("Play"));
setIcon(document.getElementById("modalIcon"), "edit");
setButtonContent(rescanBtn, { icon: "loader", label: "Scanning…", busy: true,
  ariaLabel: "Scanning installed games" });
```

### Sizing and color (CSS)

`styles.css` owns the shared rules:

```css
.icon { display: inline-flex; align-items: center; justify-content: center;
        flex: none; pointer-events: none; }
.icon-svg { width: var(--icon-size, 18px); height: var(--icon-size, 18px);
            display: block; pointer-events: none; color: inherit;
            transition: color .18s ease, opacity .18s ease, transform .18s ease; }
.btn-label { display: inline-block; }
.is-busy .icon-svg { animation: iconSpin .9s linear infinite; }
```

Components set the size on the wrapper or the control via the
`--icon-size` custom property (for example `.sec-btn .icon { --icon-size:
16px; }`, `.center-hub { --icon-size: 34px; }`). `hero.html` repeats the
minimal `.icon` / `.icon-svg` rules inside its own `<style>` because it is
a standalone document. Colors come from the control's `color`; no
per-icon color overrides are needed. Hover/active micro-motion (rotate on
pin/sparkles, nudge on page chevron, scale on play) is also expressed in
CSS on the wrapper or `.icon-<name>` class. `prefers-reduced-motion:
reduce` disables all animation/transition globally, including the busy
spinner.

## 6. Adding or changing an icon

1. Create or edit `crates/launcher-ui/ui/assets/icons/<name>.svg` (24×24
   viewBox, `currentColor`, stroke 1.8, round caps/joins, no hex colors,
   no `<style>`, no raster/external references, no single quotes in the
   body).
2. Run `node tools/gen-icons.mjs` to regenerate the registry block in
   `assets/icons.js`.
3. Use it via `data-icon="<name>"` in HTML or the facade helpers in JS.
4. Run `node tools/gen-icons.mjs --check` and
   `node --test tools/test-icon-system.mjs`.
5. `node --test tools/test-*.mjs` covers the whole JS suite; the
   `tools/check-line-limits.ps1` rule (≤299 lines per JS file under
   `crates/`) still applies.

CI guard: `tools/test-icon-system.mjs` fails if an asset is malformed, a
registry entry is out of sync, a markup/JS reference names an unknown
icon, an asset is unreferenced, legacy glyphs/inline icon SVGs reappear,
or the shared CSS/facade contracts change.

## 7. Accessibility

- Decorative icons are `aria-hidden="true"` and `focusable="false"`; the
  control's visible text or `aria-label` supplies the accessible name.
- Icon-only buttons keep explicit `aria-label` (window controls, card
  actions, search clear, hero controls).
- State changes announced to assistive tech are carried by text, not by
  the icon alone: Guard summary keeps `aria-live="polite"` and changes
  its icon/tone together with the message; `setButtonContent` swaps the
  visible `.btn-label` and accepts `ariaLabel` so busy states (e.g.
  "Scanning installed games") are not misannounced.
- Focus styling is unchanged: `:focus-visible` outlines still apply to
  buttons/inputs/selects, and icons have `pointer-events: none` so they
  never steal clicks or focus.
- Icons meet the 3:1 non-text contrast target through the inherited
  token colors; icon-only controls rely on the same tokens as their text.

## 8. Performance

- All 41 SVGs total ~14 KB uncompressed on disk; the registry
  (`assets/icons.js`) embeds only path/shape markup and is ~11 KB loaded
  as one local script.
- No network requests, no runtime fetches, no font downloads, no icon
  images, no sprite sheets.
- Icons are inline SVG, so they inherit CSS color/animation without
  repaints from external resources; `hydrate()` runs once per element
  (`data-icon-ready`).

## 9. Icon inventory and audit (old → new)

Every functional icon in the UI was inventoried before the redesign and
replaced. "Old" describes the previous implementation in the shell.

| Area | Control | Old implementation | New icon |
| --- | --- | --- | --- |
| Top bar | Launcher tab | Inline `<svg>` logo | `launcher` |
| Top bar | Guard tab | Inline `<svg>` shield | `guard` |
| Top bar | Settings button | Inline `<svg>` gear | `settings` |
| Top bar | Minimize | Unicode `−` | `minimize` |
| Top bar | Close | Unicode `×` | `close` |
| Library toolbar | Wheel View | `◎` glyph | `wheel-view` |
| Library toolbar | Cards View | `▦` glyph | `cards-view` |
| Library toolbar | Collection select | Native select, no icon | `collections` (dropdown lead) |
| Library toolbar | Sort select | Native select, no icon | `sort` (dropdown lead) |
| Library toolbar | Time filter select | Native select, no icon | `filter` (dropdown lead) |
| Library toolbar | Dropdown indicator | CSS border triangle | `chevron-down` |
| Library toolbar | Dropdown selected item | `::after { content: "✓" }` | `check` |
| Library toolbar | Card search | No leading icon | `search` |
| Library toolbar | Search clear | `×` text | `close` |
| Library toolbar | Clear Filters buttons | `× Clear Filters` | `close` |
| Cards view | Empty state | Text only | `library` |
| Cards view | Pinned badge | `📌 Pinned` emoji | `pin` |
| Cards view | Playtime meta | `🕒` emoji | `clock` |
| Cards view | Play button | `▶ Play` glyph | `play` |
| Cards view | Card actions menu | `⋯` glyph | `more` |
| Wheel | Center hub default | Inline `<svg>` star | `launcher` |
| Wheel | Center hub back mode | Inline `<svg>` arrow | `back` |
| Wheel | Hint bar mouse | `◉` glyph | `mouse` |
| Wheel | Surprise Me | `✿` glyph (`.gift-icon`) | `sparkles` |
| Wheel | Rescan | Text only | `refresh` (busy: `loader`) |
| Wheel | Page button | Text only | `chevron-right` |
| Right panel | Play Game | `▶` glyph | `play` (busy: `loader`) |
| Right panel | More Info | `ⓘ` glyph (`.info-symbol`) | `info` |
| Right panel | Fix Match | `✎` glyph | `edit` |
| Guard panel | Overview sub-tab | Text only | `guard` |
| Guard panel | Preview sub-tab | Text only | `eye` |
| Guard panel | Network sub-tab | Text only | `activity` |
| Guard panel | Start Guard | Text only | `power` |
| Guard panel | Stop Guard | Text only | `stop` |
| Guard panel | Refresh | `↻` glyph | `refresh` |
| Guard panel | Summary state | Text only | `guard` / `check` / `warning` / `activity` (tone-colored) |
| Guard panel | Dry-run table / warnings | Text only | `check` / `warning` (summary state) |
| Status bar | Games found | Inline `<svg>` gamepad | `all-games` |
| Status bar | Sources | Inline `<svg>` link | `link` |
| Status bar | Last update | Inline `<svg>` refresh | `history` |
| Modal | Heading badge | `.badge-dot` CSS dot | `settings` (settings) / `edit` (fix match) |
| Modal | Close button | Text only | `close` |
| Modal | Save Changes | Text only | `check` |
| Modal | Fix Match search | Text only | `search` |
| Context menu | Pin / Unpin | Text only | `pin` / `pin-off` |
| Context menu | Rescan Media | Text only | `refresh` |
| Context menu | Fix Match… | Text only | `edit` |
| Context menu | Open File Location | Text only | `folder` |
| Context menu | Hide Game | Text only | `eye-off` |
| Context menu | Settings… | Text only | `settings` |
| Hero overlay | Genre badge | Inline `<svg>` | `sparkles` |
| Hero overlay | Playtime meta | Inline `<svg>` clock | `clock` |
| Hero overlay | Play overlay / control | Inline `<svg>` play | `play` |
| Hero overlay | Pause state | Inline `<svg>` pause | `pause` |
| Hero overlay | Mute state | Inline `<svg>` muted speaker | `mute` |
| Hero overlay | Volume state | Inline `<svg>` speaker | `volume` |
| Hero overlay | Fullscreen | Inline `<svg>` | `fullscreen` |

Complete asset list (41): `activity`, `all-games`, `back`, `cards-view`,
`check`, `chevron-down`, `chevron-right`, `clock`, `close`, `collections`,
`edit`, `eye`, `eye-off`, `filter`, `folder`, `fullscreen`, `guard`,
`history`, `info`, `launcher`, `library`, `link`, `loader`, `minimize`,
`more`, `mouse`, `mute`, `pause`, `pin`, `pin-off`, `play`, `power`,
`refresh`, `search`, `settings`, `sort`, `sparkles`, `stop`, `volume`,
`warning`, `wheel-view`.

Legacy hooks removed: `.gift-icon`, `.info-symbol`, `.badge-dot` usage in
the modal heading, `.nav-tab svg` / `.settings-btn svg` sizing rules,
`.dd-chev` border triangle, `.dd-item.selected::after` check glyph, and
every emoji/unicode functional glyph listed above.

## 10. Validation

- `node tools/gen-icons.mjs --check` — registry in sync with SVGs.
- `node --test tools/test-icon-system.mjs` — asset format, registry API,
  reference integrity, no legacy glyphs/inline icon SVGs, CSS/facade
  contracts.
- `node --test tools/test-*.mjs` — full JS regression suite.
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --
  -D warnings`, `cargo test --workspace --release` — workspace gates.
- `powershell -ExecutionPolicy Bypass -File .\tools\check-line-limits.ps1`
  — source line limit.
- Visual QA: release executable at 1590×942, 1024×768 and 390×844 across
  Wheel, Cards, Guard, Settings modal, context menu and hero controls.
