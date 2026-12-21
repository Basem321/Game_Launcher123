// Per-game Lower the Ping! toggle from the context menu. Detects registered
// anti-cheat providers through the backend and requires an explicit warning
// acknowledgement before enabling; withdrawal is always available.
import { dom, invoke, sfx, state } from "./state.js";
import { escapeHtml } from "./theme.js";

function renderDialog(game, status) {
  const body = document.getElementById("modalBody");
  if (!body) return;
  const exePath = game.ExePath || game.LaunchTarget || "";
  const enabled = status.consent_required ? status.consented : true;
  const warnings = (status.providers || [])
    .map((p) => `<li><strong>${escapeHtml(p.name)}</strong>: ${escapeHtml(p.warning)}</li>`)
    .join("");
  body.innerHTML = `
    <p class="settings-note">Local Anti-Spike Mode. Lower the Ping! is a local switch only: it never launches, opens, or intercepts the game process and never sends game traffic to a remote server. No base ISP or server ping improvement is claimed.</p>
    <p><strong>${escapeHtml(game.Name || "Game")}</strong> — executable: <code>${escapeHtml(status.exe_stem || "unknown")}</code></p>
    ${status.consent_required
      ? `<div class="lp-anticheat-warning"><p>This game has a registered anti-cheat provider. Automatic engagement is blocked; enabling is your explicit per-game choice.</p><ul>${warnings}</ul>
         <label class="settings-row"><input type="checkbox" id="lpAckWarning"> I read the warning and accept the risk for this game only</label></div>`
      : `<p class="settings-note">No registered anti-cheat provider was detected for this game.</p>`}
    <p class="settings-note">Current policy: <strong>${enabled ? "Lower the Ping! allowed for this game" : "Blocked by anti-cheat policy"}</strong></p>
    <button type="button" class="sec-btn" id="lpConsentToggle">${enabled ? "Disable Lower the Ping! for this game" : "Enable Lower the Ping! for this game"}</button>
    <p class="settings-note" id="lpConsentStatus" aria-live="polite" hidden></p>
  `;
  document.getElementById("lpConsentToggle")?.addEventListener("click", async () => {
    const note = document.getElementById("lpConsentStatus");
    const nextAllowed = !enabled;
    const acknowledged = !!document.getElementById("lpAckWarning")?.checked;
    try {
      await invoke("lower_ping_set_game_consent", {
        uniqueId: game.UniqueId || "",
        exePath,
        allowed: nextAllowed,
        acknowledged,
        acknowledgedProviders: nextAllowed ? (status.providers || []).map((p) => p.id) : [],
      });
      sfx(nextAllowed ? "toggle_on" : "toggle_off");
      const refreshed = await invoke("lower_ping_anti_cheat_status", {
        uniqueId: game.UniqueId || "",
        exePath,
      });
      renderDialog(game, refreshed);
      const nextNote = document.getElementById("lpConsentStatus");
      if (nextNote) {
        nextNote.hidden = false;
        nextNote.textContent = nextAllowed ? "Enabled for this game only." : "Disabled for this game.";
      }
    } catch (error) {
      sfx("notification_error");
      if (note) {
        note.hidden = false;
        note.textContent = String(error);
      }
    }
  });
}

export async function openLowerPingGameDialog(game) {
  if (!game) return;
  const exePath = game.ExePath || game.LaunchTarget || "";
  let status;
  try {
    status = await invoke("lower_ping_anti_cheat_status", {
      uniqueId: game.UniqueId || "",
      exePath,
    });
  } catch (error) {
    dom.descEl().textContent = `Lower the Ping! policy check failed: ${String(error)}`;
    return;
  }
  sfx("popup_open");
  state.modalMode = "lowerping-consent";
  document.getElementById("modalTitle").textContent = "Lower the Ping! — This Game";
  renderDialog(game, status);
  dom.modalOverlay().style.display = "grid";
}
