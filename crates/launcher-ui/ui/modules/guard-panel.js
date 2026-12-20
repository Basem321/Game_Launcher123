import { displayedDetailsGame, invoke, sfx, state } from "./state.js";
import { escapeHtml } from "./theme.js";
import { cycleCollection, goBackWheel, openTimeline, openWrapped, setPage } from "./navigation.js";
import { applyAutoCollection } from "./collections.js";
import { setIcon } from "./icons.js"; import { refreshNetworkPathPanel } from "./network-path-panel.js"; import { refreshLowerPingPanel as refreshLowerPingRelayPanel } from "./lower-ping-relay-panel.js"; import { syncPrimaryNav } from "./primary-navigation.js";
const setSummaryState = (icon, tone) => { const b = document.getElementById("panelSummaryBox"); if (b) b.dataset.tone = tone; setIcon(document.getElementById("panelSummaryIcon"), icon); };
// One notification per suspension action id, per UI run.
const notifiedSuspensions = new Set();
let lastGuardErrorAt = 0;
function guardErrorSound() {
  const now = performance.now();
  if (now - lastGuardErrorAt < 1500) return;
  lastGuardErrorAt = now;
  sfx("guard_error");
}
document.addEventListener("click", async (event) => {
  const restore = event.target.closest("[data-guard-restore]");
  const protect = event.target.closest("[data-guard-protect]");
  if (!restore && !protect) return;
  try {
    if (restore) {
      await invoke("guard_restore_offender", { id: restore.dataset.guardRestore });
    } else {
      await invoke("guard_protect_app", { exe: protect.dataset.guardProtect });
    }
    sfx("guard_success");
  } catch (error) {
    guardErrorSound();
    document.getElementById("panelSummary").textContent = `Guard action failed: ${String(error)}`; setSummaryState("warning", "warn");
    return;
  }
  await refreshGuardPanel();
});
// Manual start hint: selected game's exe basename (service adopts its
// PID if running) or a synthetic manual hint like the tray toggle.
function guardStartHint() {
  const game = displayedDetailsGame();
  const base = String(game?.ExePath || game?.LaunchTarget || "").split(/[\\/]/).pop() || "";
  return /\.exe$/i.test(base) ? base : "manual-panel.exe";
}
async function toggleGuard(command, args, label, onSuccess) {
  let failure = "";
  try {
    const response = await invoke(command, args);
    if (response?.type === "Error") failure = `${response.code || "Guard error"}: ${response.msg || "The request was rejected."}`;
    else onSuccess();
  } catch (error) { failure = String(error); }
  await refreshGuardPanel();
  if (failure) {
    guardErrorSound();
    document.getElementById("panelSummary").textContent = `Guard ${label} failed: ${failure}`; setSummaryState("warning", "warn");
  }
}
document.getElementById("guardStartBtn")?.addEventListener("click", () => {
  sfx("button_confirm");
  const profile = document.getElementById("dryRunProfile")?.value || "balanced";
  return toggleGuard("guard_start", { exeHint: guardStartHint(), profile }, "start", () => {
    sfx("guard_activate"); state.lastGuardActive = true;
  });
});
document.getElementById("guardStopBtn")?.addEventListener("click", () => {
  sfx("button_confirm");
  return toggleGuard("guard_stop", {}, "stop", () => {
    sfx("guard_deactivate"); state.lastGuardActive = false;
  });
});
export async function openTab(tab) { if (state.spinInProgress) return;
  // Legacy names ("guard"/"dryrun"/"telemetry") map onto Guard sections.
  if (tab === "guard") tab = "overview";
  else if (tab === "dryrun") tab = "preview";
  else if (tab === "telemetry") tab = "network";
  const isNet = tab === "netpath";
  const isLp = tab === "lowerping";
  state.currentTab = tab;
  document.querySelectorAll("[data-guard-section]").forEach((button) => {
    const active = !isNet && button.dataset.guardSection === tab;
    button.classList.toggle("active", active);
    button.setAttribute("aria-pressed", String(active));
  });
  // Every top-level and Guard nav click plays the one-shot click sound
  // (never a loop), including re-clicking the already active section.
  sfx("button_click");
  document.querySelectorAll(".advanced-nav .nav-tab").forEach((button) => {
    const active = tab === "launcher" ? button.dataset.tab === "launcher" : isNet ? button.dataset.tab === "netpath" : isLp ? button.dataset.tab === "lowerping" : button.dataset.tab === "guard";
    button.classList.toggle("active", active);
    // BUG-124: plain nav buttons use aria-current, not tab semantics.
    if (active) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  });
  document.getElementById("tab-launcher").style.display = tab === "launcher" ? "flex" : "none";
  document.getElementById("tab-panel").style.display = tab === "launcher" || isNet || isLp ? "none" : "block";
  const netpath = document.getElementById("tab-netpath");
  if (netpath) netpath.style.display = isNet ? "block" : "none";
  const lowerping = document.getElementById("tab-lowerping");
  if (lowerping) lowerping.style.display = isLp ? "block" : "none";
  // The launcher details card never scrolls; tools tabs keep their own scrolling.
  document.getElementById("rightCard")?.classList.toggle("details-locked", tab === "launcher");
  const shell = document.querySelector(".main-shell");
  if (shell) shell.setAttribute("data-tab", tab);
  if (tab === "launcher") return;
  if (isLp) { await refreshLowerPingRelayPanel(); return; }
  if (isNet) await refreshNetworkPathPanel();
  else await refreshGuardPanel(tab);
}
let guardPanelSeq = 0;
export async function refreshGuardPanel(tab = state.currentTab) {
  if (tab === "launcher" || tab === "netpath") return;
  // BUG-117: sequence refreshes — a slower earlier response must never
  // overwrite a newer tab's panel.
  const seq = ++guardPanelSeq;
  const isCurrent = () => seq === guardPanelSeq;
  const out = document.getElementById("panelOutput");
  const structured = document.getElementById("panelStructured");
  const summary = document.getElementById("panelSummary");
  const profileSelect = document.getElementById("dryRunProfile");
  const stopBtn = document.getElementById("guardStopBtn");
  const startBtn = document.getElementById("guardStartBtn");
  const interactive = !!state.features.guard_controls;
  const sect = tab === "guard" ? "overview" : tab === "dryrun" ? "preview" : tab === "telemetry" ? "network" : tab;
  const titles = { overview: "Guard Overview", preview: "Guard Preview", network: "Guard Network" };
  const subtitles = {
    overview: "Current protection state reported by the Radial Guard agent. If the agent is not installed or connected, protection is not active.",
    preview: "Preview the changes a Guard profile would apply before enabling it. This is a genuine dry run: nothing is changed on the system.",
    network: "Live network measurements for processes observed by Radial Guard."
  };
  document.getElementById("panelTitle").textContent = titles[sect];
  document.getElementById("panelEyebrow").textContent = sect === "overview" ? "PROTECTION" : sect === "preview" ? "SAFE PREVIEW" : "LIVE METRICS";
  document.getElementById("panelSub").textContent = subtitles[sect];
  profileSelect.hidden = !(sect === "preview" || (interactive && sect === "overview"));
  stopBtn.hidden = true;
  startBtn.hidden = true;
  structured.hidden = !interactive;
  out.hidden = interactive;
  out.textContent = "Querying Radial Guard…";
  summary.textContent = "Connecting to Guard…"; setSummaryState("guard", "idle");
  try {
    if (interactive && sect === "overview") {
      const savedProfile = await invoke("get_guard_profile", {});
      if (savedProfile) profileSelect.value = savedProfile;
    }
    const cmd = sect === "overview" ? "guard_status" : sect === "preview" ? "guard_dry_run" : "guard_metrics";
    const args = sect === "preview" ? { profile: profileSelect.value || "balanced" } : {};
    const response = await invoke(cmd, args);
    if (!isCurrent()) return;
    out.textContent = JSON.stringify(response, null, 2);
    if (sect === "overview" && response?.type === "Status") {
      const active = !!response.active;
      if (state.lastGuardActive !== undefined && active !== state.lastGuardActive) {
        sfx(active ? "guard_activate" : "guard_deactivate");
      }
      state.lastGuardActive = active;
      if (response.rollback_pending && !state.rollbackWasPending) sfx("guard_warning");
      state.rollbackWasPending = !!response.rollback_pending;
      summary.textContent = active
        ? `Protection active · ${response.profile || "profile unavailable"}${response.game_exe ? ` · ${response.game_exe}` : ""}`
        : "Guard is ready. No active protection session."; setSummaryState("guard", active ? "ok" : "idle");
      document.getElementById("guardText").textContent = active ? "Guard active" : "Guard ready";
      document.getElementById("guardDot").classList.remove("guard-offline");
      if (interactive) {
        stopBtn.hidden = !active;
        startBtn.hidden = active;
        const firstSuspend = (response.adaptive?.actions || []).find(
          (action) => action.kind === "suspend" && action.active && !notifiedSuspensions.has(action.id)
        );
        if (firstSuspend) {
          notifiedSuspensions.add(firstSuspend.id);
          summary.textContent = `${summary.textContent} · Suspended ${firstSuspend.exe} to protect the session`;
        }
        structured.innerHTML = renderGuardStatusHtml(response);
      }
    } else if (sect === "preview" && response?.type === "DryRunReport") {
      sfx(response.warnings?.length ? "guard_warning" : "guard_success");
      const changes = response.would_touch || [];
      const skipped = response.skipped || [];
      summary.textContent = `${changes.length} planned change${changes.length === 1 ? "" : "s"} · ${skipped.length} protected or skipped · ${response.warnings?.length || 0} warning${response.warnings?.length === 1 ? "" : "s"}`; setSummaryState(response.warnings?.length ? "warning" : "check", response.warnings?.length ? "warn" : "ok");
      if (interactive) structured.innerHTML = renderGuardDryRunHtml(response);
    } else if (sect === "network" && response?.type === "Metrics") {
      const rows = response.per_process_bps || [];
      summary.textContent = `${rows.length} process${rows.length === 1 ? "" : "es"} measured${response.ping_ms == null ? "" : ` · ${Number(response.ping_ms).toFixed(0)} ms ping`}`; setSummaryState("activity", "ok");
      if (interactive) structured.innerHTML = renderGuardTelemetryHtml(response);
    } else if (response?.type === "Error") {
      guardErrorSound();
      summary.textContent = `${response.code || "Guard error"}: ${response.msg || "The request was rejected."}`; setSummaryState("warning", "warn");
      document.getElementById("guardText").textContent = "Guard attention";
      document.getElementById("guardDot").classList.add("guard-offline");
      if (interactive) structured.innerHTML = `<p class="guard-warn">${escapeHtml(summary.textContent)}</p>`;
    } else {
      summary.textContent = "Guard response received."; setSummaryState("guard", "idle");
      if (interactive) structured.innerHTML = "";
    }
  } catch (error) {
    guardErrorSound();
    out.textContent = `guard-agent not running (${String(error)})`;
    summary.textContent = "Radial Guard agent is not connected. Start the agent, then refresh this panel."; setSummaryState("warning", "warn");
    document.getElementById("guardText").textContent = "Guard offline";
    document.getElementById("guardDot").classList.add("guard-offline");
    if (interactive) structured.innerHTML = `<p class="guard-warn">${escapeHtml(out.textContent)}</p>`;
  }
}
function renderGuardStatusHtml(s) {
  const list = (title, items) => items?.length
    ? `<h4>${escapeHtml(title)}</h4><ul>${items.map((x) => `<li>${escapeHtml(x)}</li>`).join("")}</ul>` : "";
  return `<div class="guard-grid">
    <div><strong>State:</strong> ${s.active ? "Active" : "Idle"}</div>
    <div><strong>Profile:</strong> ${escapeHtml(s.profile || "—")}</div>
    <div><strong>Game:</strong> ${escapeHtml(s.game_exe || "—")}</div>
    <div><strong>Rollback Pending:</strong> ${s.rollback_pending ? "Yes (use guard-cli recover)" : "No"}</div>
  </div>${renderAdaptiveHtml(s.adaptive)}${list("Applied Changes", s.changes)}${list("Warnings", s.warnings)}`;
}
const ms = (value) => (value == null ? "—" : `${Number(value).toFixed(0)} ms`);

function renderAdaptiveHtml(a) {
  if (!a || !a.active) return "";
  const rtt = `<div><strong>Internet RTT:</strong> ${ms(a.baseline_ms)} baseline → ${ms(a.current_ms)} now`
    + `${a.gateway_ms == null ? "" : ` · gateway ${ms(a.gateway_ms)}`}`
    + `${a.game_ms == null ? "" : ` · game ${ms(a.game_ms)}`}</div>`;
  const note = a.note ? `<p class="guard-warn">${escapeHtml(a.note)}</p>` : "";
  const cause = a.external_cause
    ? `<p class="guard-warn"><strong>External cause:</strong> ${escapeHtml(a.external_cause)}</p>` : "";
  const actions = (a.actions || []).map((x) => `<tr>
      <td>${escapeHtml(x.exe)}</td><td>${escapeHtml(x.kind)}</td>
      <td>${ms(x.ping_before_ms)} → ${ms(x.ping_after_ms)}</td>
      <td>${x.active
        ? `<button class="sec-btn" data-guard-restore="${escapeHtml(x.id)}">Restore</button>
           <button class="sec-btn" data-guard-protect="${escapeHtml(x.exe)}">Protect</button>`
        : "restored"}</td>
    </tr>`).join("");
  const table = actions
    ? `<h4>Adaptive Actions</h4><table><thead><tr><th>App</th><th>Action</th><th>Ping</th><th></th></tr></thead><tbody>${actions}</tbody></table>`
    : "";
  const decisions = (a.decisions || []).slice(-6).map((d) =>
    `<li>${escapeHtml(d.at)} · ${escapeHtml(d.exe)} · ${escapeHtml(d.action)} · ${escapeHtml(d.reason)}</li>`
  ).join("");
  const history = decisions ? `<h4>Recent Decisions</h4><ul>${decisions}</ul>` : "";
  const tunings = (a.tunings || []).length
    ? `<h4>Gated Tuning</h4><ul>${a.tunings.map((t) => `<li>${escapeHtml(t)}</li>`).join("")}</ul>` : "";
  return `<div class="guard-adaptive">${rtt}${note}${cause}${table}${history}${tunings}</div>`;
}

function renderGuardDryRunHtml(r) {
  const list = (title, items) => `<h4>${escapeHtml(title)} (${items?.length || 0})</h4>` +
    (items?.length ? `<ul>${items.map((x) => `<li>${escapeHtml(x)}</li>`).join("")}</ul>` : "<p>None</p>");
  return list("Would Touch", r.would_touch) + list("Skipped / Protected", r.skipped) + list("Warnings", r.warnings);
}

function renderGuardTelemetryHtml(m) {
  const diag = m.diagnosis ? `<p><strong>Diagnosis:</strong> ${escapeHtml(m.diagnosis)}</p>` : "";
  const sugg = m.suggestion ? `<p><strong>Suggestion:</strong> ${escapeHtml(m.suggestion)}</p>` : "";
  const rows = (m.per_process_bps || []).slice(0, 12).map((p) =>
    `<tr><td>${escapeHtml(p.exe)}</td><td>${Number.isFinite(Number(p.pid)) ? Math.trunc(Number(p.pid)) : ""}</td><td>${(Number(p.rx_bps || 0) / 1000).toFixed(1)} kbps</td><td>${(Number(p.tx_bps || 0) / 1000).toFixed(1)} kbps</td></tr>`
  ).join("");
  const table = rows ? `<table><thead><tr><th>Process</th><th>PID</th><th>RX</th><th>TX</th></tr></thead><tbody>${rows}</tbody></table>` : "<p>No active traffic samples.</p>";
  return `${diag}${sugg}${table}`;
}

// --- Top navigation pills, delegated hover sounds, modal input sounds ---
// Launcher pill always returns to the base hub wheel; action pills own
// .active while their wheel is showing.
function markActiveNav(predicate) {
  document.querySelectorAll(".advanced-nav .nav-tab").forEach((b) => { const on = predicate(b); b.classList.toggle("active", on); if (b.dataset.tab) { if (on) b.setAttribute("aria-current", "page"); else b.removeAttribute("aria-current"); } });
}
export function returnToBaseWheel() {
  while (state.wheelHistory.length && goBackWheel()) { /* unwind to hub */ }
  if (state.autoCollections.length > 1 && state.collectionCursor !== 0) applyAutoCollection(0, setPage);
}
export function syncNavAfterBack() { syncPrimaryNav(); if (!state.wheelHistory.length) markActiveNav((b) => b.dataset.tab === "launcher"); }

document.querySelectorAll("[data-guard-section]").forEach((button) => button.addEventListener("click", () => openTab(button.dataset.guardSection)));
document.querySelectorAll(".advanced-nav .nav-tab").forEach((button) => button.addEventListener("click", () => {
  if (button.dataset.navAction) return;
  // No press click here: the panel transition sound in openTab is the feedback.
  if (button.dataset.tab === "launcher") returnToBaseWheel();
  openTab(button.dataset.tab);
}));
document.querySelectorAll(".advanced-nav [data-nav-action]").forEach((button) => button.addEventListener("click", () => {
  // No press click either: the destination wheel's own sound is the feedback.
  if (state.spinInProgress) return;
  const action = button.dataset.navAction; markActiveNav((b) => b.dataset.navAction === action);
  if (action === "collections") cycleCollection(1).catch(() => {});
  else if (action === "wrapped" && !(state.activeWheel?.synthetic && state.activeWheel.name === "Gaming Wrapped")) openWrapped(); else if (action === "timeline") openTimeline();
}));

// One delegated hover sound per control enter: menu entries get their own
// asset, other buttons share button hover; wheel sectors use game_hover.
let lastHoverEl = null;
document.addEventListener("pointerover", (event) => {
  const menuBtn = event.target.closest?.(".item-menu button");
  const el = menuBtn || event.target.closest?.(".advanced-nav .nav-tab, .guard-subtab, .guard-pill, .sec-btn, .play-btn, .surprise-btn, .win-btn, .lower-ping-toggle, .primary-nav-link");
  if (el === lastHoverEl) return;
  lastHoverEl = el;
  if (el) sfx(menuBtn ? "menu_item_hover" : "button_hover");
});
document.addEventListener("pointerout", (event) => { if (lastHoverEl && !lastHoverEl.contains(event.relatedTarget)) lastHoverEl = null; });
document.getElementById("modalBody").addEventListener("change", (event) => {
  if (event.target.matches('input[type="checkbox"]')) sfx(event.target.checked ? "toggle_on" : "toggle_off");
});
document.getElementById("modalBody").addEventListener("input", (event) => {
  if (event.target.matches('input[type="range"], select')) sfx("slider_tick");
});
