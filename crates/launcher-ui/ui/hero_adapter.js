// Thin adapter preserving the established hero.html message contract on Tauri 2.
(function () {
  // BUG-104: the app no longer relies on the global Tauri object
  // (`withGlobalTauri: false`). The security boundary is backend-side:
  // build.rs declares AppManifest::commands and the main-window
  // capability grants only those commands, so Tauri's runtime ACL
  // rejects any other invoke — including direct
  // __TAURI_INTERNALS__.invoke calls that bypass this adapter. The
  // allowlist below is only a convenience mirror of that list
  // (command_manifest.rs); it is not the enforcement mechanism.
  const internals = window.__TAURI_INTERNALS__;
  const invoke =
    internals?.invoke ||
    window.__TAURI__?.core?.invoke ||
    null;
  const ALLOWED_COMMANDS = new Set([
    "get_features", "set_features", "get_launcher_settings",
    "set_launcher_settings", "set_lower_ping_enabled",
    "lower_ping_remote_status", "lower_ping_remote_import_link",
    "lower_ping_remote_confirm_peer", "lower_ping_remote_remove_peer",
    "lower_ping_remote_identity", "lower_ping_remote_test_connection",
    "lower_ping_remote_measure", "lower_ping_anti_cheat_status",
    "lower_ping_set_game_consent", "lower_ping_steering_status",
    "lower_ping_steering_start", "lower_ping_steering_stop",
    "auto_update_status", "auto_update_check_now", "auto_update_stage_update",
    "auto_update_rollback", "get_ui_theme", "get_accent_for_game",
    "search_games", "get_theme_override", "export_settings",
    "import_settings", "poll_gamepad", "discover_games", "get_cached_games",
    "load_startup_wheel", "load_sub_wheel", "launch_game",
    "get_pinned_ids", "toggle_pin", "hide_game", "open_game_location",
    "get_play_history", "get_first_seen", "record_first_seen", "get_imported_playtime", "get_local_game_art", "get_card_artwork",
    "get_hero_artwork", "get_local_source_art",
    "get_game_icon", "get_cached_media", "get_media_credential_status",
    "test_media_connections", "set_media_credentials",
    "search_steam_matches", "search_media_matches", "resolve_game_media",
    "rescan_game_media", "save_game_override", "play_sound",
    "audio_loop_start", "audio_loop_stop", "audio_loop_fade_stop",
    "audio_loop_speed", "window_control", "spin_wheel", "guard_status",
    "guard_dry_run", "guard_metrics", "guard_stop", "guard_start",
    "guard_restore_offender", "guard_protect_app", "get_guard_profile",
    "set_guard_profile", "start_voice_recognition", "stop_voice_recognition",
    "network_path_status", "network_path_capabilities", "network_path_validate_profile", "network_path_save_profile", "network_path_set_secret", "network_path_list_adapters", "network_path_test_peer", "network_path_route_preview", "network_path_route_apply", "network_path_route_restore", "network_path_simulator_start", "network_path_simulator_stop", "network_path_diagnostics",
  ]);

  let pendingHeroPayload = null;
  // BUG-113: an explicit stop suppresses redelivery of the last
  // payload on a later frame load (stale hero resurrection).
  let heroStopped = false;

  function deliverHero(payload) {
    if (typeof window.updateHero === "function") {
      window.updateHero(payload);
    }
    const frame = document.getElementById("heroFrame");
    if (frame && frame.contentWindow && typeof frame.contentWindow.updateHero === "function") {
      frame.contentWindow.updateHero(payload);
      return true;
    }
    return false;
  }

  window.addEventListener("DOMContentLoaded", () => {
    const frame = document.getElementById("heroFrame");
    if (frame) {
      frame.addEventListener("load", () => {
        if (pendingHeroPayload && !heroStopped) deliverHero(pendingHeroPayload);
      });
    }
  });

  window.RadialBridge = {
    convertFileSrc(path) {
      return (
        internals?.convertFileSrc?.(path) ||
        window.__TAURI__?.core?.convertFileSrc?.(path) ||
        path
      );
    },
    updateHero(payload) {
      heroStopped = false;
      pendingHeroPayload = payload;
      deliverHero(payload);
    },
    stopVideo() {
      heroStopped = true;
      pendingHeroPayload = null;
      if (typeof window.stopVideo === "function") {
        window.stopVideo();
      }
      const frame = document.getElementById("heroFrame");
      if (frame && frame.contentWindow && typeof frame.contentWindow.stopVideo === "function") {
        frame.contentWindow.stopVideo();
      }
    },
    async invoke(cmd, args) {
      if (!invoke) return null;
      if (!ALLOWED_COMMANDS.has(cmd)) {
        throw new Error(`command not allowed through RadialBridge: ${cmd}`);
      }
      return invoke(cmd, args || {});
    }
  };

  window.addEventListener("message", (event) => {
    // BUG-111-equivalent hardening: only the hero frame may drive the
    // fullscreen class (any other window posting messages is ignored).
    const frame = document.getElementById("heroFrame");
    if (!frame || event.source !== frame.contentWindow) return;
    const data = event.data;
    if (data && data.type === "fullscreen" && typeof data.value === "boolean") {
      document.body.classList.toggle("video-fullscreen", data.value);
    }
  });
})();
