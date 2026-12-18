// Custom dropdowns for the library toolbar <select> elements.
//
// Native select popups render with the OS/WebView default chrome and
// cannot be styled (the options list showed as a plain grey Windows
// menu), so each toolbar select is wrapped in a themed button+listbox
// that mirrors its options. The native select stays in the DOM (value
// store + change source for the existing handlers): choosing an item
// sets select.value and dispatches a bubbling "change", exactly like
// the native control. Dynamic options (collectionSelect is rebuilt as
// collections change) are picked up via MutationObserver, and program-
// matic value sets (clearFilters, collection cycling) via a light sync.

import { createIcon } from "./icons.js";

const enhanced = [];

function setOpen(d, open) {
  if (open) for (const other of enhanced) if (other !== d) setOpen(other, false);
  d.open = open;
  d.wrap.classList.toggle("open", open);
  d.btn.setAttribute("aria-expanded", String(open));
  d.list.hidden = !open;
}

function sync(d) {
  const opt = d.select.options[d.select.selectedIndex];
  d.label.textContent = opt ? opt.textContent : "";
  for (const li of d.list.children) {
    const on = li.dataset.value === d.select.value;
    li.classList.toggle("selected", on);
    li.setAttribute("aria-selected", String(on));
  }
  d.lastValue = d.select.value;
}

function buildItems(d) {
  const items = [...d.select.options].map((o) => {
    const li = document.createElement("li");
    li.className = "dd-item";
    li.append(document.createTextNode(o.textContent), createIcon("check", { className: "dd-check" }));
    li.dataset.value = o.value;
    li.setAttribute("role", "option");
    li.setAttribute("aria-selected", "false");
    li.tabIndex = -1;
    return li;
  });
  d.list.replaceChildren(...items);
  sync(d);
}

function choose(d, value) {
  if (d.select.value !== value) {
    d.select.value = value;
    d.select.dispatchEvent(new Event("change", { bubbles: true }));
  }
  sync(d);
  setOpen(d, false);
  d.btn.focus();
}

function focusItem(d, index) {
  const items = [...d.list.children];
  if (!items.length) return;
  const clamped = Math.max(0, Math.min(index, items.length - 1));
  items[clamped].focus();
}

function enhance(select) {
  if (!select || select.dataset.ddEnhanced || !select.parentNode || !select.options) return;
  const wrap = document.createElement("span");
  wrap.className = "dd-wrap";
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = `dd-btn ${select.className}`.trim();
  btn.setAttribute("aria-haspopup", "listbox");
  btn.setAttribute("aria-expanded", "false");
  const aria = select.getAttribute("aria-label");
  if (aria) btn.setAttribute("aria-label", aria);
  const label = document.createElement("span");
  label.className = "dd-label";
  const chev = createIcon("chevron-down", { className: "dd-chev" });
  if (select.dataset.ddIcon) btn.append(createIcon(select.dataset.ddIcon, { className: "dd-lead" }), label, chev);
  else btn.append(label, chev);
  const list = document.createElement("ul");
  list.className = "dd-list";
  list.setAttribute("role", "listbox");
  list.hidden = true;
  select.parentNode.insertBefore(wrap, select);
  wrap.append(btn, list, select);
  wrap.hidden = select.hidden;
  select.classList.add("dd-native");
  select.setAttribute("aria-hidden", "true");
  select.tabIndex = -1;

  const d = { select, wrap, btn, label, list, open: false, lastValue: null };
  enhanced.push(d);
  buildItems(d);

  btn.addEventListener("click", () => setOpen(d, !d.open));
  btn.addEventListener("keydown", (e) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      e.stopPropagation();
      setOpen(d, !d.open);
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      e.stopPropagation();
      setOpen(d, true);
      const sel = [...d.list.children].findIndex((li) => li.dataset.value === select.value);
      focusItem(d, sel >= 0 ? sel : 0);
    }
  });
  list.addEventListener("click", (e) => {
    const li = e.target.closest(".dd-item");
    if (li) choose(d, li.dataset.value);
  });
  list.addEventListener("keydown", (e) => {
    const items = [...d.list.children];
    const idx = items.indexOf(document.activeElement);
    if (e.key === "ArrowDown") { e.preventDefault(); e.stopPropagation(); focusItem(d, idx + 1); }
    else if (e.key === "ArrowUp") { e.preventDefault(); e.stopPropagation(); focusItem(d, idx - 1); }
    else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      e.stopPropagation();
      if (idx >= 0) choose(d, items[idx].dataset.value);
    } else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); setOpen(d, false); d.btn.focus(); }
    else if (e.key === "Tab") { setOpen(d, false); e.stopPropagation(); }
  });
  if (typeof MutationObserver !== "undefined") {
    new MutationObserver(() => {
      d.wrap.hidden = select.hidden;
      buildItems(d);
    }).observe(select, { childList: true, attributes: true, attributeFilter: ["hidden"] });
  }
}

if (typeof document !== "undefined") {
  document.addEventListener("click", (e) => {
    for (const d of enhanced) if (!d.wrap.contains(e.target)) setOpen(d, false);
  });
  const init = () => {
    for (const id of ["cardSort", "cardTime", "collectionSelect"]) {
      const select = document.getElementById(id);
      if (select) enhance(select);
    }
    // Programmatic value sets (clearFilters, collection cycling) do not
    // fire change; poll cheaply so the button label/selection follow.
    setInterval(() => {
      for (const d of enhanced) {
        if (d.select.value !== d.lastValue) sync(d);
      }
    }, 300);
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init, { once: true });
  else init();
}
