import { currentPageGames, dom, invoke, sfx, state } from "./state.js";
import { applyWheelStyle, escapeHtml } from "./theme.js";
import { refreshAutoCollections, sortedGames } from "./collections.js";
import { requestMedia } from "./hero-media.js";
import { resolvePendingMascotSteps, setupMascot, startMascotIntro } from "./mascot-bridge.js";

function featureCheck(key, label) {
  return `<label class="settings-row">${label}<input type="checkbox" data-feature="${key}" ${state.features[key] ? "checked" : ""}></label>`;
}

export function openSettingsModal() {
  state.modalMode = "settings";
  document.getElementById("modalTitle").textContent = "Launcher Settings";
  document.getElementById("modalBody").innerHTML = `
    <div class="settings-section">Audio and Mascot</div>
    <label class="settings-row">Sound effects <input type="checkbox" id="optSound" ${state.prefs.soundsEnabled ? "checked" : ""}></label>
    <label class="settings-row">Sound volume <input type="range" id="optVolume" min="0" max="1" step="0.05" value="${state.prefs.soundVolume ?? 0.7}"></label>
    <label class="settings-row">Hover sound <select id="optHover" style="background:#191d26;color:#fff;padding:5px;border-radius:6px;">
      <option value="hover" ${state.hoverSound === "hover" ? "selected" : ""}>Default Hover</option>
      <option value="hover_1" ${state.hoverSound === "hover_1" ? "selected" : ""}>Soft Tick</option>
      <option value="hover_2" ${state.hoverSound === "hover_2" ? "selected" : ""}>Glass Chime</option>
      <option value="hover_3" ${state.hoverSound === "hover_3" ? "selected" : ""}>Star Whoosh</option>
      <option value="hover_4" ${state.hoverSound === "hover_4" ? "selected" : ""}>Deep Pulse</option>
    </select></label>
    <button class="sec-btn" type="button" data-test-sound>Test hover sound</button>
    <label class="settings-row">Robot animation <input type="checkbox" id="optMascot" ${state.prefs.mascotAnimationEnabled ? "checked" : ""}></label>
    <label class="settings-row">Robot voice easter eggs <input type="checkbox" id="optEaster" ${state.prefs.mascotEasterEggVoice ? "checked" : ""}></label>
    <div class="settings-section">Launcher</div>
    <label class="settings-row">Spin animation <input type="checkbox" id="optSpin" ${state.prefs.spinEnabled ? "checked" : ""}></label>
    <label class="settings-row">Dynamic accent colors <input type="checkbox" id="optAccent" ${state.prefs.accentColors !== false ? "checked" : ""}></label>
    <label class="settings-row">Artwork on wheel slices <input type="checkbox" id="optArtwork" ${state.prefs.slideArtwork !== false ? "checked" : ""}></label>
    <label class="settings-row">Game Guard notifications <input type="checkbox" id="optGuard" ${state.prefs.gameGuardEnabled ? "checked" : ""}></label>
    <label class="settings-row">Media Proxy URL <input type="text" id="optProxy" value="${escapeHtml(state.prefs.mediaProxyUrl || "")}" placeholder="https://…"></label>
    <div class="settings-section">Media Provider Credentials</div>
    <p class="settings-note">Saved keys stay encrypted with Windows DPAPI. Leave blank to keep saved values. IGDB: ${state.mediaCredentialStatus.igdbCredentialsConfigured ? "configured" : "not configured"}; SteamGridDB: ${state.mediaCredentialStatus.steamGridDbKeyConfigured ? "configured" : "not configured"}.</p>
    <label class="settings-row">IGDB Client ID <input type="text" id="optIgdbId" autocomplete="off"></label>
    <label class="settings-row">New IGDB Client Secret <input type="password" id="optIgdbSecret" autocomplete="new-password"></label>
    <label class="settings-row">New SteamGridDB API Key <input type="password" id="optSgdbKey" autocomplete="new-password"></label>
    <label class="settings-row">Clear saved IGDB credentials <input type="checkbox" id="clearIgdb"></label>
    <label class="settings-row">Clear saved SteamGridDB key <input type="checkbox" id="clearSgdb"></label>
    <button class="sec-btn" type="button" data-test-connections>Test IGDB and SteamGridDB keys</button>
    <p class="settings-note" id="providerTestStatus" aria-live="polite"></p>
    <div class="settings-section">Optional Rust Features</div>
    ${featureCheck("accent_per_game", "Per-game accent color")}
    ${featureCheck("playtime_lastplayed", "Record launch history & playtime")}
    ${featureCheck("pin_collections", "Keep pinned games at the top")}
    ${featureCheck("images_per_slice", "Artwork on wheel slices")}
    ${featureCheck("hotkey_search", "Keyboard game search (/) & global hotkey")}
    ${featureCheck("tray_single_instance", "Single instance & tray icon (restart required)")}
    ${featureCheck("guard_controls", "Interactive Guard controls")}
    ${featureCheck("welcome_first_run", "Show first-run welcome")}
    ${featureCheck("xinput", "Xbox controller input")}
    ${featureCheck("themes_json", "Load themes.json overrides")}
    ${featureCheck("cinematic_mode", "Dim launcher chrome")}
    ${featureCheck("settings_export_import", "Settings export and import")}
    ${featureCheck("mascot_poke", "Robot poke effect")}
    ${featureCheck("mascot_jetpack", "Robot jetpack particles")}
    ${featureCheck("mascot_steam_vapor", "Robot steam particles")}
    ${state.features.settings_export_import ? `<div class="settings-row"><button class="sec-btn" data-settings-action="export">Export settings</button><button class="sec-btn" data-settings-action="import">Import settings</button></div>` : ""}`;
  dom.modalOverlay().style.display = "grid";
}

export function openFixMatchModal(game) {
  if (!game) return;
  state.modalMode = "fix";
  document.getElementById("modalTitle").textContent = `Fix Match — ${game.Name}`;
  document.getElementById("modalBody").innerHTML = `
    <div class="settings-row">
      <select id="fixProvider" aria-label="Media provider">
        <option value="steam">Steam</option><option value="igdb">IGDB</option><option value="steamgriddb">SteamGridDB</option>
      </select>
      <input id="fixSearch" type="text" value="${escapeHtml(game.Name)}" aria-label="Search game match">
      <button class="sec-btn" type="button" data-fix-search>Search</button>
    </div>
    <div id="fixResults" style="display:flex;flex-direction:column;gap:5px;max-height:180px;overflow:auto;"></div>
    <label>Display name<input id="fixTitle" type="text" value="${escapeHtml(game.Name)}"></label>
    <label>Selected match ID<input id="fixMatchId" type="text" inputmode="numeric" value="${escapeHtml(game.SteamAppId || "")}" placeholder="Choose a search result or enter an ID"></label>
    <p style="color:var(--text-muted)">Steam App ID 480 is blocked. IGDB and SteamGridDB searches need saved credentials. Matches are shared with the C# launcher.</p>`;
  dom.modalOverlay().style.display = "grid";
}

export function closeModal() {
  dom.modalOverlay().style.display = "none";
  state.modalMode = null;
}

export async function saveModal(callbacks) {
  try {
    if (state.modalMode === "settings") {
      const nextPrefs = {
        soundsEnabled: document.getElementById("optSound").checked,
        soundVolume: Number(document.getElementById("optVolume").value),
        mascotAnimationEnabled: document.getElementById("optMascot").checked,
        mascotEasterEggVoice: document.getElementById("optEaster").checked,
        spinEnabled: document.getElementById("optSpin").checked,
        accentColors: document.getElementById("optAccent").checked,
        slideArtwork: document.getElementById("optArtwork").checked,
        gameGuardEnabled: document.getElementById("optGuard").checked,
        mediaProxyUrl: document.getElementById("optProxy").value.trim(),
      };
      const nextFeatures = { ...state.features };
      document.querySelectorAll("[data-feature]").forEach((input) => {
        nextFeatures[input.dataset.feature] = input.checked;
      });
      const credentialInput = {
        igdbClientId: document.getElementById("optIgdbId").value.trim(),
        igdbClientSecret: document.getElementById("optIgdbSecret").value.trim(),
        steamGridDbApiKey: document.getElementById("optSgdbKey").value.trim(),
        clearIgdb: document.getElementById("clearIgdb").checked,
        clearSgdb: document.getElementById("clearSgdb").checked,
      };
      if (Object.values(credentialInput).some((value) => value)) {
        await invoke("set_media_credentials", credentialInput);
        state.mediaCredentialStatus = await invoke("get_media_credential_status", {});
      }
      await invoke("set_launcher_settings", { settings: nextPrefs });
      await invoke("set_features", { features: nextFeatures });
      const wasMascotEnabled = !!state.prefs.mascotAnimationEnabled;
      const mascotFrame = dom.mascotFrame();
      if (wasMascotEnabled && !nextPrefs.mascotAnimationEnabled && mascotFrame.contentWindow) {
        mascotFrame.contentWindow.postMessage({ type: "mascot.abort", params: {} }, location.origin);
        resolvePendingMascotSteps(false);
        state.mascotIntroStarted = false;
      }
      state.prefs = nextPrefs;
      state.features = nextFeatures;
      state.themeOverride = state.features.themes_json
        ? await invoke("get_theme_override", {}).catch(() => null)
        : null;
      if (state.themeOverride?.font_family) document.body.style.fontFamily = state.themeOverride.font_family;
      else document.body.style.fontFamily = `${state.uiTheme.fontFamily || "Segoe UI"}, system-ui, sans-serif`;
      state.hoverSound = document.getElementById("optHover").value;
      localStorage.setItem("radial-hover-sound", state.hoverSound);
      mascotFrame.style.display = state.prefs.mascotAnimationEnabled ? "block" : "none";
      document.body.classList.toggle("cinematic-mode", state.features.cinematic_mode);
      applyWheelStyle(state.activeWheel);
      callbacks.renderWheel();
      callbacks.renderDetails();
      setupMascot();
      if (!wasMascotEnabled && state.prefs.mascotAnimationEnabled) {
        state.mascotIntroStarted = false;
        startMascotIntro();
      }
    } else if (state.modalMode === "fix") {
      const game = currentPageGames()[state.selected];
      const title = document.getElementById("fixTitle").value.trim();
      const provider = document.getElementById("fixProvider").value;
      const matchId = document.getElementById("fixMatchId").value.trim();
      if (game && title) {
        await invoke("save_game_override", { uniqueId: game.UniqueId, title, provider, matchId });
        game.Name = title;
        if (provider === "steam") game.SteamAppId = matchId;
        delete state.mediaCache[game.UniqueId];
        callbacks.renderWheel();
        callbacks.renderDetails();
      }
    }
    sfx("click");
    closeModal();
  } catch (error) {
    document.getElementById("modalTitle").textContent = `Could not save: ${String(error)}`;
  }
}

export function showItemMenu(game, x, y, callbacks) {
  const menuEl = dom.menuEl();
  const pinned = state.pinnedIds.some((id) => id.toLowerCase() === game.UniqueId.toLowerCase());
  menuEl.replaceChildren();
  const actions = [
    [pinned ? "Unpin from Top" : "Pin to Top", async () => {
      const pinnedState = await invoke("toggle_pin", { uniqueId: game.UniqueId });
      state.pinnedIds = await invoke("get_pinned_ids", {});
      game._pinned = pinnedState;
      if (state.autoCollections.length) refreshAutoCollections(true, callbacks.setPage);
      else {
        state.visibleGames = sortedGames();
        callbacks.setPage(state.page);
      }
    }],
    ["Rescan Media", async () => {
      delete state.mediaCache[game.UniqueId];
      dom.descEl().textContent = "Refreshing artwork and details…";
      requestMedia(game, true, callbacks);
    }],
    ["Fix Match…", () => openFixMatchModal(game)],
    ["Open File Location", () => invoke("open_game_location", {
      launchTarget: game.LaunchTarget || "", exePath: game.ExePath || "",
    })],
    ["Hide Game", async () => {
      await invoke("hide_game", { uniqueId: game.UniqueId });
      const index = state.games.findIndex((entry) => entry.UniqueId === game.UniqueId);
      if (index >= 0) state.games.splice(index, 1);
      if (state.activeWheel.isLibraryHub) {
        state.collectionBase.items = state.games;
        refreshAutoCollections(true, callbacks.setPage);
      } else {
        state.wheelItems = state.wheelItems.filter((entry) => entry.UniqueId !== game.UniqueId);
        state.visibleGames = sortedGames();
        callbacks.setPage(0);
      }
    }],
    ["Settings…", openSettingsModal],
  ];
  for (const [label, action] of actions) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = label;
    button.addEventListener("click", async () => {
      menuEl.style.display = "none";
      try { await action(); } catch (error) { dom.descEl().textContent = String(error); }
    });
    menuEl.appendChild(button);
  }
  menuEl.style.display = "block";
  const rect = menuEl.getBoundingClientRect();
  menuEl.style.left = `${Math.min(x, innerWidth - rect.width - 8)}px`;
  menuEl.style.top = `${Math.min(y, innerHeight - rect.height - 8)}px`;
}
