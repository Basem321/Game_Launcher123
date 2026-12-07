import { invoke, state } from "./state.js";
import { escapeHtml } from "./theme.js";

// One notification per suspension action id, per UI run.
const notifiedSuspensions = new Set();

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
  } catch (error) {
    document.getElementById("panelSummary").textContent = `Guard action failed: ${String(error)}`;
    return;
  }
  await refreshGuardPanel();
});

export async function openTab(tab) {
  state.currentTab = tab;
  document.querySelectorAll(".nav-tab").forEach((button) => {
    const active = button.dataset.tab === tab;
    button.classList.toggle("active", active);
    button.setAttribute("aria-selected", active ? "true" : "false");
  });
  document.getElementById("tab-launcher").style.display = tab === "launcher" ? "grid" : "none";
  document.getElementById("tab-panel").style.display = tab === "launcher" ? "none" : "block";
  if (tab === "launcher") {
    document.querySelector(".main-shell")?.setAttribute("data-tab", "launcher");
  } else {
    document.querySelector(".main-shell")?.setAttribute("data-tab", tab);
    await refreshGuardPanel(tab);
  }
}

export async function refreshGuardPanel(tab = state.currentTab) {
  if (tab === "launcher") return;
  const out = document.getElementById("panelOutput");
  const structured = document.getElementById("panelStructured");
  const summary = document.getElementById("panelSummary");
  const profileSelect = document.getElementById("dryRunProfile");
  const stopBtn = document.getElementById("guardStopBtn");
  const interactive = !!state.features.guard_controls;
  const titles = { guard: "Guard Settings", dryrun: "Dry-Run Dialog", telemetry: "Telemetry" };
  const subtitles = {
    guard: "Current protection state reported by the Radial Guard agent.",
    dryrun: "Preview the changes a Guard profile would apply before enabling it.",
    telemetry: "Live network measurements for processes observed by Radial Guard."
  };
  document.getElementById("panelTitle").textContent = titles[tab];
  document.getElementById("panelEyebrow").textContent = tab === "guard" ? "PROTECTION" : tab === "dryrun" ? "SAFE PREVIEW" : "LIVE METRICS";
  document.getElementById("panelSub").textContent = subtitles[tab];
  profileSelect.hidden = !(tab === "dryrun" || (interactive && tab === "guard"));
  stopBtn.hidden = true;
  structured.hidden = !interactive;
  out.hidden = interactive;
  out.textContent = "Querying Radial Guard…";
  summary.textContent = "Connecting to Guard…";
  try {
    if (interactive && tab === "guard") {
      const savedProfile = await invoke("get_guard_profile", {});
      if (savedProfile) profileSelect.value = savedProfile;
    }
    const cmd = tab === "guard" ? "guard_status" : tab === "dryrun" ? "guard_dry_run" : "guard_metrics";
    const args = tab === "dryrun" ? { profile: profileSelect.value || "balanced" } : {};
    const response = await invoke(cmd, args);
    out.textContent = JSON.stringify(response, null, 2);
    if (tab === "guard" && response?.type === "Status") {
      const active = !!response.active;
      summary.textContent = active
        ? `Protection active · ${response.profile || "profile unavailable"}${response.game_exe ? ` · ${response.game_exe}` : ""}`
        : "Guard is ready. No active protection session.";
      document.getElementById("guardText").textContent = active ? "Guard active" : "Guard ready";
      document.getElementById("guardDot").classList.remove("guard-offline");
      if (interactive) {
        stopBtn.hidden = !active;
        const firstSuspend = (response.adaptive?.actions || []).find(
          (action) => action.kind === "suspend" && action.active && !notifiedSuspensions.has(action.id)
        );
        if (firstSuspend) {
          notifiedSuspensions.add(firstSuspend.id);
          summary.textContent = `${summary.textContent} · Suspended ${firstSuspend.exe} to protect the session`;
        }
        structured.innerHTML = renderGuardStatusHtml(response);
      }
    } else if (tab === "dryrun" && response?.type === "DryRunReport") {
      const changes = response.would_touch || [];
      const skipped = response.skipped || [];
      summary.textContent = `${changes.length} planned change${changes.length === 1 ? "" : "s"} · ${skipped.length} protected or skipped · ${response.warnings?.length || 0} warning${response.warnings?.length === 1 ? "" : "s"}`;
      if (interactive) structured.innerHTML = renderGuardDryRunHtml(response);
    } else if (tab === "telemetry" && response?.type === "Metrics") {
      const rows = response.per_process_bps || [];
      summary.textContent = `${rows.length} process${rows.length === 1 ? "" : "es"} measured${response.ping_ms == null ? "" : ` · ${Number(response.ping_ms).toFixed(0)} ms ping`}`;
      if (interactive) structured.innerHTML = renderGuardTelemetryHtml(response);
    } else if (response?.type === "Error") {
      summary.textContent = `${response.code || "Guard error"}: ${response.msg || "The request was rejected."}`;
      document.getElementById("guardText").textContent = "Guard attention";
      document.getElementById("guardDot").classList.add("guard-offline");
      if (interactive) structured.innerHTML = `<p class="guard-warn">${escapeHtml(summary.textContent)}</p>`;
    } else {
      summary.textContent = "Guard response received.";
      if (interactive) structured.innerHTML = "";
    }
  } catch (error) {
    out.textContent = `guard-agent not running (${String(error)})`;
    summary.textContent = "Radial Guard agent is not connected. Start the agent, then refresh this panel.";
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
    `<tr><td>${escapeHtml(p.exe)}</td><td>${p.pid}</td><td>${(p.rx_bps / 1000).toFixed(1)} kbps</td><td>${(p.tx_bps / 1000).toFixed(1)} kbps</td></tr>`
  ).join("");
  const table = rows ? `<table><thead><tr><th>Process</th><th>PID</th><th>RX</th><th>TX</th></tr></thead><tbody>${rows}</tbody></table>` : "<p>No active traffic samples.</p>";
  return `${diag}${sugg}${table}`;
}
