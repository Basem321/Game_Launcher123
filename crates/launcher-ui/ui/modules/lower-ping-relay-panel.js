// Advanced -> Lower the Ping! relay setup panel. Experimental remote UDP
// relay path: import link, confirm fingerprint, show own public key, test
// the authenticated handshake, and run owner-measured A/B probes. No
// ping improvement is claimed without stored results.
import { escapeHtml } from "./theme.js";
import { invoke, sfx, state } from "./state.js";

let lastStatus = null;

function statusText(status) {
  if (!status) return "Loading Lower the Ping! status…";
  if (!status.remoteFeatureEnabled) return "Remote relay opt-in (lower_ping_remote) is off.";
  if (!status.peer) return "Needs relay setup: import a radial-relay:// link from your relay.";
  if (!status.peer.confirmed) return "Imported link is not confirmed: type the relay fingerprint to confirm.";
  const steeringOn = status.steering?.featureEnabled === true || state.features?.lower_ping_steering === true;
  if (steeringOn && status.guardRunning !== true) {
    return "Needs Guard: the RadialGuard service is not running, so steering has no game UDP endpoints to route. Direct routing stays in use.";
  }
  if (status.runtime?.active) {
    const rtt = status.runtime.last_probe_rtt_ms;
    return `Active: authenticated relay probe session${rtt != null ? ` (${Number(rtt).toFixed(1)} ms)` : ""}; no game traffic is steered unless steering is explicitly active.`;
  }
  if (status.runtime?.last_error) return `Degraded: ${status.runtime.last_error}. Direct routing stays in use.`;
  return "Ready: relay peer confirmed. Run Test connection or Measure.";
}

function render(status) {
  lastStatus = status;
  const root = document.getElementById("lowerPingRelayPanel");
  if (!root) return;
  const peer = status?.peer;
  const latest = status?.results?.latest;
  const identity = status?.clientPublicKey || "not generated yet (enable remote and press Generate identity)";
  const steeringOn = status?.steering?.featureEnabled === true || state.features?.lower_ping_steering === true;
  const needsGuard = steeringOn && status?.guardRunning !== true;
  root.innerHTML = `
    <div class="panel-summary" id="lowerPingRelaySummary" data-tone="${status?.runtime?.active && !needsGuard ? "ok" : "idle"}" data-guard="${status?.guardRunning ? "running" : "stopped"}">
      <span id="lowerPingRelayState">${escapeHtml(statusText(status))}</span>
    </div>
    <p class="settings-note">Experimental. Authenticated X25519 relay path for UDP probes and measurement only; steering is a separate elevated helper, IPv4 UDP only, and fails open to direct routing. <strong>No ping improvement is claimed until lower_ping_results.json contains owner-run measurements.</strong></p>
    <label class="settings-row"><span>Enable remote relay path <small>(lower_ping_remote)</small></span><input type="checkbox" id="lpRemoteFeature" ${status?.remoteFeatureEnabled ? "checked" : ""}></label>
    <label class="settings-row"><span>Enable Wintun steering <small>(lower_ping_steering)</small></span><input type="checkbox" id="lpSteeringFeature" ${state.features?.lower_ping_steering ? "checked" : ""}></label>
    <p class="settings-note" id="lpSteeringNote">${escapeHtml(status?.steering?.reason || "")}</p>
    <div class="lp-block">
      <h4>Your client public key</h4>
      <code id="lpClientKey" class="lp-key">${escapeHtml(identity)}</code>
      <button type="button" class="sec-btn" id="lpIdentityBtn">Generate / refresh identity</button>
    </div>
    <div class="lp-block">
      <h4>Relay link</h4>
      <label>Import radial-relay:// link <input type="text" id="lpRelayLink" placeholder="radial-relay://KEY@relay.example.com:41820" autocomplete="off"></label>
      <button type="button" class="sec-btn" id="lpImportBtn">Import link</button>
      ${peer ? `<p class="settings-note">Peer: <strong>${escapeHtml(peer.host)}:${peer.port}</strong><br>Fingerprint: <code>${escapeHtml(peer.fingerprint)}</code> (${peer.confirmed ? "confirmed" : "NOT confirmed"})</p>
      ${peer.confirmed ? "" : `<label>Type the fingerprint above to confirm <input type="text" id="lpConfirmFingerprint" autocomplete="off"></label><button type="button" class="sec-btn" id="lpConfirmBtn">Confirm fingerprint</button>`}` : `<p class="settings-note">No relay peer imported.</p>`}
    </div>
    <div class="lp-block">
      <h4>Connection and measurement</h4>
      <button type="button" class="sec-btn" id="lpTestBtn">Test connection</button>
      <button type="button" class="sec-btn" id="lpRemoveBtn">Remove peer</button>
      <div class="lp-measure-row">
        <label>Target host <input type="text" id="lpTargetHost" placeholder="203.0.113.10" autocomplete="off"></label>
        <label>Port <input type="number" id="lpTargetPort" min="1" max="65535" value="27015"></label>
        <label>Samples per path <input type="number" id="lpSamples" min="100" max="1000" value="100"></label>
        <button type="button" class="sec-btn" id="lpMeasureBtn">Measure</button>
      </div>
      <p class="settings-note" id="lpResultNote">${latest ? `Latest stored measurement: direct mean ${latest.direct?.mean_ms ?? "n/a"} ms, relay mean ${latest.relay?.mean_ms ?? "n/a"} ms, delta (relay − direct) mean ${latest.relay_minus_direct_mean_ms ?? "n/a"} ms, p95 ${latest.relay_minus_direct_p95_ms ?? "n/a"} ms; n=${latest.samples_per_path} per path, loss direct ${latest.direct?.loss ?? "n/a"} / relay ${latest.relay?.loss ?? "n/a"}.` : "No owner-run measurements stored yet."}</p>
    </div>
    <p class="settings-note" id="lowerPingRelayStatus" aria-live="polite" hidden></p>
  `;
}

function say(message, isError = false) {
  const el = document.getElementById("lowerPingRelayStatus");
  if (!el) return;
  el.textContent = message || "";
  el.hidden = !message;
  if (message) el.dataset.tone = isError ? "error" : "ok";
}

async function saveFeature(field, enabled) {
  const next = { ...state.features, [field]: enabled };
  const saved = await invoke("set_features", { features: next, changed: [field] });
  state.features = saved && typeof saved === "object" ? { ...state.features, [field]: saved[field] === true } : next;
  document.dispatchEvent(new CustomEvent("radial-prefs-loaded"));
}

export async function refreshLowerPingPanel() {
  try {
    const status = await invoke("lower_ping_remote_status", {});
    render(status);
  } catch (error) {
    render(null);
    say(`Could not read Lower the Ping! status: ${String(error)}`, true);
  }
}

async function act(work, success) {
  try {
    await work();
    sfx("button_confirm");
    await refreshLowerPingPanel();
    if (success) say(success);
  } catch (error) {
    sfx("notification_error");
    say(String(error), true);
  }
}

export function initLowerPingRelayPanel() {
  const root = document.getElementById("tab-lowerping");
  if (!root) return;
  root.addEventListener("change", (event) => {
    const target = event.target;
    if (target.id === "lpRemoteFeature" || target.id === "lpSteeringFeature") {
      const field = target.id === "lpRemoteFeature" ? "lower_ping_remote" : "lower_ping_steering";
      const wanted = target.checked;
      act(() => saveFeature(field, wanted)).catch(() => {});
    }
  });
  root.addEventListener("click", (event) => {
    if (event.target?.id === "lowerPingRelayRefreshBtn") { refreshLowerPingPanel().catch(() => {}); return; }
    const id = event.target?.id;
    if (!id) return;
    if (id === "lpImportBtn") {
      const link = document.getElementById("lpRelayLink")?.value || "";
      act(() => invoke("lower_ping_remote_import_link", { link }), "Link imported. Verify the fingerprint out-of-band, then confirm it.");
    } else if (id === "lpConfirmBtn") {
      const fingerprint = document.getElementById("lpConfirmFingerprint")?.value || "";
      act(() => invoke("lower_ping_remote_confirm_peer", { fingerprint }), "Fingerprint confirmed.");
    } else if (id === "lpIdentityBtn") {
      act(() => invoke("lower_ping_remote_identity", {}), "Client identity ready. Add the public key on the relay with radial-relay add-client.");
    } else if (id === "lpTestBtn") {
      act(async () => {
        const result = await invoke("lower_ping_remote_test_connection", {});
        say(`Handshake and encrypted echo succeeded (${Number(result.probe_rtt_ms).toFixed(1)} ms). This does not route game traffic.`);
      });
    } else if (id === "lpRemoveBtn") {
      act(() => invoke("lower_ping_remote_remove_peer", {}), "Relay peer removed.");
    } else if (id === "lpMeasureBtn") {
      const targetHost = document.getElementById("lpTargetHost")?.value || "";
      const targetPort = Number(document.getElementById("lpTargetPort")?.value || 0);
      const samples = Number(document.getElementById("lpSamples")?.value || 100);
      say("Measuring alternating direct/relay probes…");
      act(async () => {
        const result = await invoke("lower_ping_remote_measure", { targetHost, targetPort, samplesPerPath: samples });
        const r = result.report;
        say(`Stored measurement: n=${r.samples_per_path}/path, relay − direct mean ${r.relay_minus_direct_mean_ms ?? "n/a"} ms, p95 ${r.relay_minus_direct_p95_ms ?? "n/a"} ms.`);
      });
    }
  });
  refreshLowerPingPanel().catch(() => {});
}
