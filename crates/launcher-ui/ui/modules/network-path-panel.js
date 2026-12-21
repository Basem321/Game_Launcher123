// Network Path panel: read-only adapter diagnostics only. No mutation
// commands, route/service/secret/config files, simulator, relay, or
// traffic steering exist. No ping improvement is claimed.
import { escapeHtml } from "./theme.js";
import { invoke, sfx, state } from "./state.js";

const $ = (id) => document.getElementById(id);
const featureOn = () => !!state.features?.network_path_engine;

function setSummary(text, tone = "idle") {
  const summary = $("netpathSummary");
  if (summary) summary.textContent = text;
  const box = $("netpathSummaryBox");
  if (box) box.dataset.tone = tone;
  const feature = $("netpathFeatureState");
  if (feature) {
    feature.textContent = featureOn()
      ? "network_path_engine is on in Advanced. Only read-only diagnostics are available."
      : "network_path_engine is off in Advanced. Read-only diagnostics remain available when you opt in.";
  }
}

function showError(prefix, error) {
  sfx("notification_error");
  const message = `${prefix}: ${String(error)}`;
  setSummary(message, "warn");
  const out = $("netpathOutput");
  if (out) out.textContent = message;
}

function ensureControls() {
  const host = $("netpathPanel");
  if (!host || $("netpathControls")) return;
  host.innerHTML = `
    <div class="netpath-grid" id="netpathControls">
      <section class="netpath-card">
        <h3>Read-only diagnostics</h3>
        <p class="netpath-note">Local status, legacy file presence, and Windows IP Helper adapter discovery only. No adapter, route, DNS, firewall, game-process, or game-launch change.</p>
        <div class="netpath-actions">
          <button class="sec-btn" id="netpathDiagnostics" type="button">Diagnostics summary</button>
          <button class="sec-btn" id="netpathAdaptersBtn" type="button">List adapters</button>
        </div>
        <div class="netpath-list" id="netpathWarnings"></div>
      </section>
      <section class="netpath-card netpath-wide">
        <h3>Adapters</h3>
        <div class="netpath-list" id="netpathAdapters"></div>
      </section>
    </div>`;
}

function renderStatus(status) {
  const files = status?.legacy_files || {};
  const present = ["network_path_json", "network_path_secrets_json", "network_path_routes_json"]
    .filter((key) => files[key] === true).length;
  setSummary(
    `Read-only diagnostics · feature ${status?.feature_enabled ? "enabled" : "disabled"} · ${present} legacy file(s) present · mode ${status?.query_mode || "read_only"}`,
    status?.feature_enabled ? "ok" : "idle",
  );
  const boundary = $("netpathBoundary");
  if (boundary && status?.boundary) boundary.textContent = status.boundary;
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

function renderWarnings(warnings) {
  const el = $("netpathWarnings");
  if (!el) return;
  const list = Array.isArray(warnings) ? warnings : [];
  el.innerHTML = list.length
    ? `<p class="netpath-note">Local spike warnings:</p><ul>${list.map((item) => `<li>${escapeHtml(String(item))}</li>`).join("")}</ul>`
    : "";
}

async function refreshStatus(showOutput) {
  try {
    const status = await invoke("network_path_status", {});
    renderStatus(status);
    if (showOutput) $("netpathOutput").textContent = JSON.stringify(status, null, 2);
  } catch (error) {
    showError("Network Path status failed", error);
  }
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
  if (id !== "netpathDiagnostics" && id !== "netpathAdaptersBtn") return;
  sfx("button_click");
  try {
    if (id === "netpathDiagnostics") {
      const result = await invoke("network_path_diagnostics", {});
      $("netpathOutput").textContent = JSON.stringify(result, null, 2);
      const summary = result?.summary || {};
      const warnings = Array.isArray(result?.warnings) ? result.warnings : [];
      renderWarnings(warnings);
      const probe = result?.probe_status?.status || "not_run";
      setSummary(
        `Read-only diagnostics · ${Number(summary.adapter_count) || 0} adapter(s), ${Number(summary.oper_up_count) || 0} up, ${Number(summary.tunnel_like_count) || 0} tunnel/VPN-like, ${Number(summary.address_count) || 0} address(es) · probe ${probe} · ${warnings.length} warning(s)`,
        "ok",
      );
    } else {
      const snapshot = await invoke("network_path_list_adapters", {});
      renderAdapters(snapshot);
      $("netpathOutput").textContent = JSON.stringify(snapshot, null, 2);
    }
  } catch (error) {
    showError("Network Path diagnostics failed", error);
  }
}

export async function refreshNetworkPathPanel() {
  ensureControls();
  await refreshStatus(true);
}

function bind() {
  const root = $("tab-netpath");
  if (!root || root.dataset.netpathBound) return;
  root.dataset.netpathBound = "1";
  root.addEventListener("click", (event) => {
    onAction(event).catch((error) => showError("Network Path diagnostics failed", error));
  });
}

bind();
