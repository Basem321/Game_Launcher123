// Network Path panel: explicit user-mode controls only. Simulation is
// loopback-only; live multipath/remote peers are unavailable; host-route
// mutation requires a fresh preview token plus elevation and always offers
// ungated restore. No live-traffic or interception claims are made here.
import { escapeHtml } from "./theme.js";
import { invoke, sfx, state } from "./state.js";

const routeView = { preview: null };
const $ = (id) => document.getElementById(id);
const featureOn = () => !!state.features?.network_path_engine;
const pretty = (value) => JSON.stringify(value, null, 2);
const whole = (id, fallback) => {
  const value = Number($(id)?.value);
  return Number.isFinite(value) ? Math.trunc(value) : fallback;
};

function setSummary(text, tone = "idle") {
  const summary = $("netpathSummary");
  if (summary) summary.textContent = text;
  const box = $("netpathSummaryBox");
  if (box) box.dataset.tone = tone;
  const feature = $("netpathFeatureState");
  if (feature) {
    feature.textContent = featureOn()
      ? "Controls enabled: network_path_engine is on in Settings."
      : "Controls disabled: network_path_engine is off in Settings. Read-only diagnostics and owned-route restore remain available.";
  }
}

function showError(prefix, error) {
  sfx("notification_error");
  const message = `${prefix}: ${String(error)}`;
  setSummary(message, "warn");
  const out = $("netpathOutput");
  if (out) out.textContent = message;
}

function updateButtons() {
  const start = $("netpathSimStart");
  if (start) start.disabled = !featureOn();
  const apply = $("netpathApplyBtn");
  if (apply) {
    apply.disabled = !(
      featureOn() &&
      routeView.preview?.can_apply &&
      routeView.preview?.confirmation_token
    );
  }
}

function ensureControls() {
  const host = $("netpathPanel");
  if (!host || $("netpathControls")) return;
  host.innerHTML = `
    <p class="netpath-note netpath-feature" id="netpathFeatureState">Checking network_path_engine feature flag.</p>
    <div class="netpath-grid" id="netpathControls">
      <section class="netpath-card">
        <h3>Loopback simulator</h3>
        <p class="netpath-note">Deterministic reference scenario only: no OS sockets, DNS, routes, or game traffic. Live multipath and custom remote peers are unavailable.</p>
        <div class="netpath-row">
          <label>Seed <input id="netpathSeed" type="number" min="0" step="1" value="1" /></label>
          <label>Policy <select id="netpathPolicy">
            <option value="single_best">single_best</option>
            <option value="controlled_duplication">controlled_duplication</option>
            <option value="adaptive">adaptive</option>
          </select></label>
        </div>
        <div class="netpath-actions">
          <button class="sec-btn" id="netpathSimStart" type="button">Start simulation</button>
          <button class="sec-btn" id="netpathSimStop" type="button">Stop simulation</button>
          <button class="sec-btn" id="netpathTestPeer" type="button">Test loopback peer</button>
          <button class="sec-btn" id="netpathDiagnostics" type="button">Diagnostics</button>
        </div>
        <p class="netpath-note" id="netpathSimStatus">No simulation run yet.</p>
      </section>
      <section class="netpath-card">
        <h3>Read-only adapters</h3>
        <p class="netpath-note">Windows IP Helper adapter discovery only. No adapter, DNS, firewall, or default-route change.</p>
        <div class="netpath-actions">
          <button class="sec-btn" id="netpathAdaptersBtn" type="button">List adapters</button>
        </div>
        <div class="netpath-list" id="netpathAdapters"></div>
      </section>
      <section class="netpath-card netpath-wide">
        <h3>Owned host route (route-only)</h3>
        <p class="netpath-note">Individual /32 or /128 host route only. Apply needs the exact confirmation token and administrator elevation; restore is never gated and only deletes journaled RadialLauncher.NetworkPath routes.</p>
        <div class="netpath-row">
          <label>Destination IP <input id="netpathDest" type="text" placeholder="203.0.113.9" autocomplete="off" /></label>
          <label>Interface index <input id="netpathIfIndex" type="number" min="1" step="1" value="1" /></label>
          <label>Next hop (optional) <input id="netpathNextHop" type="text" placeholder="192.0.2.1" autocomplete="off" /></label>
          <label>Metric <input id="netpathMetric" type="number" min="0" max="65535" step="1" value="25" /></label>
        </div>
        <div class="netpath-actions">
          <button class="sec-btn" id="netpathPreviewBtn" type="button">Preview host route</button>
          <button class="sec-btn" id="netpathApplyBtn" type="button" disabled>Apply with confirmation token</button>
          <button class="sec-btn" id="netpathRestoreBtn" type="button">Restore all owned routes</button>
        </div>
        <div class="netpath-note" id="netpathRouteState" aria-live="polite"></div>
      </section>
    </div>`;
}

function renderRouteState(preview) {
  const el = $("netpathRouteState");
  if (!el) return;
  if (!preview) {
    el.textContent = "";
    return;
  }
  const conflicts = Array.isArray(preview.conflicts) ? preview.conflicts.length : 0;
  const lines = [
    preview.can_apply ? "Preview ready." : `Preview blocked: ${preview.blocking_reason || "not applicable"}`,
    `Confirmation token: ${preview.confirmation_token || "none (preview blocked)"}`,
    `Elevation required: ${preview.requires_elevation ? "yes - relaunch as administrator before applying" : "no (process is elevated)"}`,
    `Expires (Unix ms): ${preview.expires_ms}`,
    `Conflicts: ${conflicts ? `${conflicts} existing route(s) not owned by Network Path` : "none"}`,
    ...(Array.isArray(preview.warnings) ? preview.warnings.map((warning) => `Warning: ${warning}`) : []),
  ];
  el.innerHTML = lines.map((line) => `<div>${escapeHtml(line)}</div>`).join("");
}

function renderAdapters(snapshot) {
  const el = $("netpathAdapters");
  if (!el) return;
  const list = Array.isArray(snapshot?.adapters) ? snapshot.adapters : [];
  const signature = escapeHtml(String(snapshot?.signature || ""));
  if (!list.length) {
    el.innerHTML = `<p class="netpath-note">No adapters returned (signature ${signature}).</p>`;
    return;
  }
  const items = list.slice(0, 16).map((adapter) => {
    const addresses = (Array.isArray(adapter.addresses) ? adapter.addresses : [])
      .slice(0, 8)
      .map((entry) => `${escapeHtml(String(entry.ip))}/${Number(entry.prefix_len) || 0}`)
      .join(", ");
    return `<li><strong>${escapeHtml(String(adapter.name || "adapter"))}</strong> (index ${Number(adapter.index) || 0}) - ${adapter.oper_up ? "up" : "down"} - MTU ${Number(adapter.mtu) || 0}${adapter.tunnel_like ? " - tunnel/VPN-like" : ""}${addresses ? ` - ${addresses}` : ""}</li>`;
  }).join("");
  const extra = list.length > 16 ? ", showing first 16" : "";
  el.innerHTML = `<p class="netpath-note">Read-only snapshot (signature ${signature}); ${list.length} adapter(s)${extra}.</p><ul>${items}</ul>`;
}

async function refreshStatus(showOutput) {
  try {
    const status = await invoke("network_path_status", {});
    const simulation = status.simulation || {};
    const config = status.config || {};
    const owned = Array.isArray(status.routes?.owned) ? status.routes.owned.length : 0;
    const summary = `Feature ${status.feature_enabled ? "enabled" : "disabled"} - Simulator ${simulation.active ? "running" : "idle"} - Owned routes ${owned} - Profiles ${config.profiles?.length || 0} - Games ${config.games?.length || 0}`;
    setSummary(summary, status.feature_enabled ? "ok" : "warn");
    const boundary = $("netpathBoundary");
    if (boundary && status.boundary) boundary.textContent = status.boundary;
    const simStatus = $("netpathSimStatus");
    if (simStatus) {
      simStatus.textContent = simulation.last
        ? `Last simulation: seed ${simulation.last.seed}, policy ${simulation.last.policy}, healthy paths ${simulation.last.healthy_paths}, forwarded ${simulation.last.forwarded_messages} messages / ${simulation.last.forwarded_bytes} bytes. ${simulation.note || ""}`
        : `No simulation run yet. ${simulation.note || ""}`;
    }
    updateButtons();
    if (showOutput) $("netpathOutput").textContent = pretty(status);
  } catch (error) {
    showError("Network Path status failed", error);
  }
}

async function previewRoute() {
  const destination = $("netpathDest")?.value.trim() || "";
  if (!destination) {
    showError("Host-route preview failed", "destination IP is required");
    return;
  }
  const spec = {
    destination,
    prefix_len: destination.includes(":") ? 128 : 32,
    interface_index: Math.max(1, whole("netpathIfIndex", 1)),
    next_hop: $("netpathNextHop")?.value.trim() || null,
    metric: Math.max(0, Math.min(65535, whole("netpathMetric", 25))),
  };
  const preview = await invoke("network_path_route_preview", { spec });
  routeView.preview = preview;
  renderRouteState(preview);
  $("netpathOutput").textContent = pretty(preview);
  updateButtons();
}

async function applyRoute() {
  if (!featureOn()) {
    showError("Host-route apply unavailable", "network_path_engine is disabled in Settings");
    return;
  }
  const token = routeView.preview?.confirmation_token || "";
  if (!token) {
    showError("Host-route apply unavailable", "preview a host route first to obtain a confirmation token");
    return;
  }
  const result = await invoke("network_path_route_apply", { confirmationToken: token });
  routeView.preview = null;
  renderRouteState(null);
  $("netpathRouteState").innerHTML = `<div>Applied owned host route (${escapeHtml(String(result.state || "applied"))}); journal records: ${Number(result.journal_records) || 0}. Restore is explicit.</div>`;
  $("netpathOutput").textContent = pretty(result);
  updateButtons();
  await refreshStatus(false);
}

async function restoreRoutes() {
  const result = await invoke("network_path_route_restore", {});
  const restored = Array.isArray(result.restored) ? result.restored.length : 0;
  const absent = Array.isArray(result.cleared_absent) ? result.cleared_absent.length : 0;
  const failed = Array.isArray(result.failed) ? result.failed.length : 0;
  routeView.preview = null;
  renderRouteState(null);
  $("netpathRouteState").innerHTML = `<div>Restore report: ${restored} restored, ${absent} already absent (cleared), ${failed} failed, ${Number(result.remaining_owned) || 0} owned remaining.${failed ? " See output for failure codes." : ""}</div>`;
  $("netpathOutput").textContent = pretty(result);
  await refreshStatus(false);
}

async function onAction(event) {
  const button = event.target.closest("button");
  if (!button || button.disabled) return;
  const id = button.id;
  if (id === "netpathRefreshBtn") {
    sfx("button_click");
    await refreshNetworkPathPanel();
    return;
  }
  if (!id || !id.startsWith("netpath")) return;
  sfx("button_click");
  try {
    if (id === "netpathSimStart") {
      if (!featureOn()) return showError("Simulation unavailable", "network_path_engine is disabled in Settings");
      const seed = Math.max(0, whole("netpathSeed", 1));
      const policy = $("netpathPolicy")?.value || "single_best";
      const result = await invoke("network_path_simulator_start", { seed, policy });
      $("netpathOutput").textContent = pretty(result);
      $("netpathSimStatus").textContent = `Simulation finished: ${result.healthy_paths} healthy path(s), ${result.forwarded_messages} message(s), ${result.forwarded_bytes} bytes. ${result.note || ""}`;
      await refreshStatus(false);
    } else if (id === "netpathSimStop") {
      const result = await invoke("network_path_simulator_stop", {});
      $("netpathOutput").textContent = pretty(result);
      $("netpathSimStatus").textContent = "Simulation stopped. No OS sockets or system changes were made.";
      await refreshStatus(false);
    } else if (id === "netpathTestPeer") {
      const result = await invoke("network_path_test_peer", { seed: Math.max(0, whole("netpathSeed", 1)) });
      $("netpathOutput").textContent = pretty(result);
      $("netpathSimStatus").textContent = "Loopback simulation peer test only. Live remote peer unavailable.";
    } else if (id === "netpathDiagnostics") {
      $("netpathOutput").textContent = pretty(await invoke("network_path_diagnostics", {}));
    } else if (id === "netpathAdaptersBtn") {
      const snapshot = await invoke("network_path_list_adapters", {});
      renderAdapters(snapshot);
      $("netpathOutput").textContent = pretty(snapshot);
    } else if (id === "netpathPreviewBtn") {
      await previewRoute();
    } else if (id === "netpathApplyBtn") {
      await applyRoute();
    } else if (id === "netpathRestoreBtn") {
      await restoreRoutes();
    }
  } catch (error) {
    showError("Network Path action failed", error);
  }
}

export async function refreshNetworkPathPanel() {
  ensureControls();
  updateButtons();
  await refreshStatus(true);
}

function bind() {
  const root = $("tab-netpath");
  if (!root || root.dataset.netpathBound) return;
  root.dataset.netpathBound = "1";
  root.addEventListener("click", (event) => {
    onAction(event).catch((error) => showError("Network Path action failed", error));
  });
}

bind();
