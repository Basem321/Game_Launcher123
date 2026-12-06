# Codebase Map (CODEMAP)

Generated on: 2026-12-06 09:31:03 (C# source: 115; Rust source: 146)

| File | Lines | Purpose | Key Public APIs |
| :--- | :---: | :--- | :--- |
| `crates/core/src/emulator.rs` | 81 | Read-only emulator and placeholder AppID indicators shared with the C# resolver. | `EmulatorDetector, is_config_file, read_app_id, is_trusted_app_id` |
| `crates/core/src/guard/catalog.rs` | 136 | Allowlist catalog of targets Game Guard is permitted to act upon. | `CatalogEntryKind, CatalogEntry, Catalog, default_builtin, find` |
| `crates/core/src/guard/journal.rs` | 270 | Crash-recovery journal model persisted with fsync before any OS mutation. | `ServiceStartKind, GameRef, JournalState, JournalChange, Journal` |
| `crates/core/src/guard/mod.rs` | 15 | Game Guard pure domain layer: catalog, deny list, profiles, policy planning, and journal types. | `catalog, journal, policy, profile, protected` |
| `crates/core/src/guard/policy.rs` | 227 | Pure Guard policy resolver: combines catalog, profile, runtime context, and Deny List. | `RuntimeContext, PlannedAction, SkippedTarget, PlanResult, PolicyError` |
| `crates/core/src/guard/policy_tests.rs` | 115 | policy_tests | `-` |
| `crates/core/src/guard/profile.rs` | 248 | Guard profile definitions (`guard.json` schema from Master Plan 6.7). | `ThrottleSpec, ProfileConfig, ResolvedProfile, GuardProfiles, validate_catalog` |
| `crates/core/src/guard/protected.rs` | 219 | Hardcoded safety Deny List that always overrides catalogs and user configuration. | `ProtectedContext, ProtectedList, normalize_name, normalize_path, is_protected_exe` |
| `crates/core/src/guard/protected_tests.rs` | 93 | protected_tests | `-` |
| `crates/core/src/guard/telemetry.rs` | 193 | Pure bufferbloat diagnosis and throttle suggestion logic (Section 6.6 / M3). | `BufferbloatKind, BufferbloatAnalysis, analyze_bufferbloat` |
| `crates/core/src/lib.rs` | 10 | Pure domain logic for Radial Launcher and Game Guard. | `guard, mascot, models, naming, parsing` |
| `crates/core/src/mascot.rs` | 10 | Framework-free mascot sequence contracts used by the Rust core. | `-` |
| `crates/core/src/mascot/cancellation.rs` | 59 | cancellation | `CancellationToken, new, cancel, is_cancelled, cancelled` |
| `crates/core/src/mascot/spin_sequence.rs` | 242 | spin_sequence | `StageFuture, CompletionFuture, ImpactHandler, SpinSequenceState, MascotStage` |
| `crates/core/src/mascot/spin_sequence_tests.rs` | 242 | spin_sequence_tests | `-` |
| `crates/core/src/models.rs` | 269 | Core data models matching C# `library.json`, `ItemConfig`, and `settings.json` schemas. | `DetectedGame, get_media_lookup_name, ItemConfig, GroupConfig, LauncherSettings` |
| `crates/core/src/models_tests.rs` | 48 | models_tests | `-` |
| `crates/core/src/naming.rs` | 13 | Name cleaning, normalization, and identity gating matching C# `Core/Naming`. | `-` |
| `crates/core/src/naming/candidate.rs` | 278 | candidate | `NameCandidate, NameCandidateGenerator, generate` |
| `crates/core/src/naming/cleaner.rs` | 277 | Name cleaning and executable-name helpers. | `NameCleaner, clean, is_generic_exe_name, levenshtein_similarity` |
| `crates/core/src/naming/identity_gate.rs` | 50 | Library identity gate matching C# `GameIdentityGate`. | `GameIdentityGate, is_placeholder_title, should_drop_as_not_a_game` |
| `crates/core/src/naming/normalizer.rs` | 130 | Name normalization and identity matching. | `NameNormalizer, normalize, are_same_game, clean_display, collapse_ws` |
| `crates/core/src/naming/title_sanity.rs` | 79 | title_sanity | `TitleSanity, is_sane_name, first_sane` |
| `crates/core/src/parsing.rs` | 182 | Valve Data Format (VDF/ACF) parser matching C# `Core/Parsing/VdfParser.cs`. | `VdfValue, VdfMap, insert, get_section, get_str` |
| `crates/core/src/wheel.rs` | 229 | Pure radial wheel geometry, spin planning, and game sorting matching C# `Core/Wheel`. | `WheelGeometry, polar, slice_span, slice_center_angle, hit_test` |
| `crates/discovery/src/bin/discovery-snapshot.rs` | 13 | discovery-snapshot | `-` |
| `crates/discovery/src/dedup.rs` | 246 | Source-priority deduplication matching C# `GameDiscoveryService.MergeAndDedup`. | `source_priority, is_official_store, merge_and_dedup, merge_and_dedup_with_diagnostics` |
| `crates/discovery/src/lib.rs` | 23 | Rust game discovery primitives matching the current C# launcher. | `dedup, registry, providers, scan_service, discover_all` |
| `crates/discovery/src/providers/battlenet.rs` | 76 | battlenet | `BattleNetProvider` |
| `crates/discovery/src/providers/common.rs` | 133 | common | `game, env_path, program_files, fixed_drive_roots, find_named_dirs` |
| `crates/discovery/src/providers/ea.rs` | 46 | ea | `EaProvider` |
| `crates/discovery/src/providers/epic.rs` | 31 | epic | `EpicProvider` |
| `crates/discovery/src/providers/folder_scan.rs` | 234 | folder_scan | `FolderScanProvider` |
| `crates/discovery/src/providers/gog.rs` | 33 | gog | `GogProvider` |
| `crates/discovery/src/providers/lnk.rs` | 32 | Read-only Windows ShellLink target lookup through `IShellLinkW::GetPath`. | `target` |
| `crates/discovery/src/providers/manual.rs` | 23 | manual | `ManualProvider` |
| `crates/discovery/src/providers/mod.rs` | 47 | Read-only provider implementations; these never launch applications or mutate manifests. | `GameProvider, default_providers` |
| `crates/discovery/src/providers/registry_provider.rs` | 101 | registry_provider | `RegistryProvider` |
| `crates/discovery/src/providers/steam.rs` | 110 | steam | `SteamProvider` |
| `crates/discovery/src/providers/ubisoft.rs` | 22 | ubisoft | `UbisoftProvider` |
| `crates/discovery/src/providers/xbox.rs` | 53 | xbox | `XboxProvider` |
| `crates/discovery/src/registry.rs` | 229 | Lightweight read-only Win32 Registry helpers for game providers. | `to_wide, read_hklm_string, read_hkcu_string, read_reg_dword, read_reg_string` |
| `crates/discovery/src/scan_service.rs` | 169 | Discovery scan service matching C# `GameDiscoveryService.RescanAsync` semantics: | `merge_preserving_failed_provider_games, discover_with_timeouts, load_library_cache, save_library_cache_atomic` |
| `crates/guard-agent/src/agent_pipe_server.rs` | 262 | Local user-session pipe: launcher clients go through the agent, which alone calls the service. | `spawn` |
| `crates/guard-agent/src/detector.rs` | 27 | Event-driven game detector driven by service ETW events and foreground changes. | `AgentStatus, spawn_detector` |
| `crates/guard-agent/src/detector/events.rs` | 73 | events | `spawn_subscriber` |
| `crates/guard-agent/src/detector/foreground.rs` | 81 | foreground | `spawn, stop` |
| `crates/guard-agent/src/detector/runner.rs` | 280 | runner | `DetectorSignal, DetectorTask, stop, spawn` |
| `crates/guard-agent/src/detector/scoring.rs` | 234 | scoring | `ProcessInfo, update_processes, best_candidate, foreground_state, graphics_dll_loaded` |
| `crates/guard-agent/src/detector/scoring_tests.rs` | 121 | scoring_tests | `-` |
| `crates/guard-agent/src/library.rs` | 270 | Read-only loader for RadialLauncher's `library.json` and optional user `guard.json`. | `UserGuardPrefs, KnownGames, load_default, from_library_file, from_library_json` |
| `crates/guard-agent/src/library_tests.rs` | 114 | library_tests | `-` |
| `crates/guard-agent/src/main.rs` | 52 | Radial Guard user-session agent: event-driven detector + tray + global hotkey. | `-` |
| `crates/guard-agent/src/nt_path.rs` | 77 | Converts NT device paths (`\Device\HarddiskVolumeN\...`) from ETW to Win32 drive paths. | `nt_path_to_win32, nt_path_to_win32_with_map` |
| `crates/guard-agent/src/pipe_client.rs` | 179 | Minimal Named Pipe IPC client for `guard-agent`. | `send_request, spawn_heartbeat` |
| `crates/guard-agent/src/scorer.rs` | 196 | Pure game detection scoring (Section 6.1) and 8s/30s debounce state machine. | `DetectionSignals, score, is_game, is_game_with_threshold, DebounceAction` |
| `crates/guard-agent/src/scorer_tests.rs` | 137 | scorer_tests | `-` |
| `crates/guard-agent/src/tray.rs` | 267 | Lightweight Win32 tray icon + global hotkey (`Ctrl+Alt+R`) for `guard-agent`. | `run_tray` |
| `crates/guard-agent/src/tray/actions.rs` | 71 | Tray actions for profile previews and requested network metrics. | `show_dry_run, show_telemetry` |
| `crates/guard-agent/src/tray/launcher.rs` | 61 | launcher | `close_owned_launcher_ui, open_launcher` |
| `crates/guard-agent/src/tray/rollback.rs` | 65 | Tray presentation and retry action for a retained rollback journal. | `refresh_status_from_service, update_tray_icon, retry_recovery` |
| `crates/guard-cli/src/main.rs` | 232 | Small CLI client (`on`, `off`, `status`, `dry-run`) talking to `RadialGuard` over Named Pipe. | `-` |
| `crates/guard-service/src/actuators/mod.rs` | 6 | Win32 actuators for services, Delivery Optimization registry, processes, and NetQoS. | `process, qos, registry, services` |
| `crates/guard-service/src/actuators/process.rs` | 297 | Process tree discovery and safe NtSuspendProcess / NtResumeProcess actuator. | `ProcEntry, snapshot_processes, process_image_path, find_game_pid, collect_process_tree` |
| `crates/guard-service/src/actuators/process_tests.rs` | 71 | process_tests | `-` |
| `crates/guard-service/src/actuators/qos.rs` | 150 | NetQoS `ActiveStore` actuator via native WMI COM (`MSFT_NetQosPolicySettingData`). | `apply_throttle, remove_throttle` |
| `crates/guard-service/src/actuators/registry.rs` | 279 | HKLM Delivery Optimization registry policy actuator with exact rollback. | `read_hklm_dword_with_key_state, read_hklm_dword, set_or_restore_hklm_dword` |
| `crates/guard-service/src/actuators/services.rs` | 17 | services | `ServiceSnapshot, ScmGuard` |
| `crates/guard-service/src/actuators/services/config.rs` | 101 | Read-only SCM configuration queries and service start-type mapping. | `start_configuration, query_start_kind, query_status` |
| `crates/guard-service/src/actuators/services/mutation.rs` | 298 | mutation | `disable_and_stop, restore_service, is_policy_only` |
| `crates/guard-service/src/actuators/services/mutation/tests.rs` | 32 | tests | `-` |
| `crates/guard-service/src/actuators/services/query.rs` | 113 | query | `to_wide, query_active_dependents, inspect_service` |
| `crates/guard-service/src/config.rs` | 183 | Loads and persists protected service configuration, catalog, and profiles. | `ServiceConfig, load_config_with_warnings, load_catalog_with_warnings, load_profiles_with_warnings, save_profiles` |
| `crates/guard-service/src/config_tests.rs` | 139 | config_tests | `-` |
| `crates/guard-service/src/engine.rs` | 229 | Core Guard orchestration engine: startup journal recovery, policy planning, and LIFO rollback. | `GuardEngine, init_and_recover, active_game_exe_shared, manual_off_signal, set_telemetry` |
| `crates/guard-service/src/engine/apply_guard.rs` | 23 | apply_guard | `ApplyFailure, apply_with_immediate_rollback` |
| `crates/guard-service/src/engine/formatting.rs` | 23 | formatting | `summarize_change, summarize_action` |
| `crates/guard-service/src/engine/recovery.rs` | 258 | Explicit journal retry and audited force-clear commands. | `recover, force_clear` |
| `crates/guard-service/src/engine/rollback.rs` | 126 | rollback | `rollback_active, restore_change, rollback_after_agent_disconnect, rollback_after_agent_disconnect_at, rollback_for_service_stop` |
| `crates/guard-service/src/engine/rollback_triggers.rs` | 96 | Pure rollback trigger decisions; the clock is supplied by the caller. | `RollbackTrigger, should_rollback, agent_timeout_elapsed, session_ttl_elapsed, game_process_matches` |
| `crates/guard-service/src/engine/session.rs` | 284 | session | `on_game_started, on_game_stopped` |
| `crates/guard-service/src/engine/session_tests.rs` | 33 | session_tests | `-` |
| `crates/guard-service/src/engine/status.rs` | 245 | status | `status_response_from_disk, status_response, dry_run, add_user_protected, add_user_throttle` |
| `crates/guard-service/src/engine/tests.rs` | 289 | tests | `-` |
| `crates/guard-service/src/engine/tests_fail_closed.rs` | 80 | tests_fail_closed | `-` |
| `crates/guard-service/src/event_hub.rs` | 36 | event_hub | `EventHub, subscribe, unsubscribe, subscriber_count, publish` |
| `crates/guard-service/src/events_pipe.rs` | 182 | Persistent service-to-agent event subscription pipe. | `spawn` |
| `crates/guard-service/src/kernel_process/lifecycle.rs` | 233 | lifecycle | `KernelProcessDemand, set_subscribers, set_guard_enabled, should_run, KernelProcessControl` |
| `crates/guard-service/src/kernel_process/mod.rs` | 5 | mod | `lifecycle, payload, session` |
| `crates/guard-service/src/kernel_process/payload.rs` | 194 | payload | `parse_record` |
| `crates/guard-service/src/kernel_process/session.rs` | 71 | session | `KernelProcessSession, start, stop` |
| `crates/guard-service/src/main.rs` | 209 | Windows Service entry point for `RadialGuard` (no tokio runtime). | `-` |
| `crates/guard-service/src/paths.rs` | 215 | Service filesystem paths, atomic fsync writes, and lightweight file logging. | `GuardPaths, from_program_data, from_data_dir, ensure_dir, verify_secure_dir` |
| `crates/guard-service/src/paths/security.rs` | 189 | security | `verify_secure_input_files, verify_secure_path` |
| `crates/guard-service/src/pipe_server.rs` | 238 | Named Pipe server with SDDL SID DACL, overlapped stop wakeup, and client path validation. | `run_pipe_loop` |
| `crates/guard-service/src/telemetry.rs` | 120 | ETW per-process network bandwidth + ICMP ping monitor + bufferbloat analyzer. | `TelemetrySnapshot, TelemetryControl, set_session_active, request_metrics, TelemetryHandle` |
| `crates/guard-service/src/telemetry/lifecycle.rs` | 61 | / Pure demand gate for the ETW and ICMP worker. | `TelemetryDemand, set_session_active, request_metrics, should_run` |
| `crates/guard-service/src/telemetry/session.rs` | 244 | ETW session implementation, started only while telemetry is demanded. | `TelemetrySession, start, stop` |
| `crates/ipc/src/events.rs` | 70 | events | `GuardEvent, GuardEventEnvelope, new` |
| `crates/ipc/src/lib.rs` | 227 | Shared IPC wire protocol and 4-byte length-prefixed JSON framing | `pipe_server, RequestEnvelope, new, Request, validate` |
| `crates/ipc/src/pipe_server.rs` | 272 | Shared Windows Named Pipe server helpers (SDDL DACL, overlapped accept, bounded I/O). | `to_wide, build_user_pipe_sddl, create_overlapped_pipe, connect_overlapped, run_overlapped_accept_loop` |
| `crates/ipc/src/pipe_stream.rs` | 104 | Overlapped Windows Named Pipe stream with stop-event wakeup and per-operation timeout. | `OverlappedPipeStream, new` |
| `crates/ipc/src/wire_tests.rs` | 131 | wire_tests | `-` |
| `crates/launcher-ui/src/agent_bridge.rs` | 233 | agent_bridge | `send_to_agent, SingleInstanceGuard, try_acquire` |
| `crates/launcher-ui/src/agent_bridge_tests.rs` | 69 | agent_bridge_tests | `-` |
| `crates/launcher-ui/src/audio.rs` | 229 | audio | `SoundEventEntry, SoundMap, bundled, resolve_entry, choose_file` |
| `crates/launcher-ui/src/features.rs` | 104 | features | `FeaturesConfig, resolve_data_dir, default_path, load_from, save_to` |
| `crates/launcher-ui/src/guard_commands.rs` | 106 | guard_commands | `guard_status, guard_dry_run, guard_metrics, guard_stop, guard_start` |
| `crates/launcher-ui/src/icon_commands.rs` | 231 | icon_commands | `get_game_icon` |
| `crates/launcher-ui/src/launcher_settings.rs` | 134 | launcher_settings | `LauncherSettings, load, save, data_dir` |
| `crates/launcher-ui/src/legacy_theme.rs` | 106 | legacy_theme | `LegacyUiTheme, load, sound_path, groups_root` |
| `crates/launcher-ui/src/library_commands.rs` | 204 | library_commands | `discover_games, discover_games_sync, load_startup_wheel, load_sub_wheel, launch_game` |
| `crates/launcher-ui/src/library_history.rs` | 100 | library_history | `record_launch_history, record_group_launch, update_group_launch_log` |
| `crates/launcher-ui/src/library_launch.rs` | 278 | library_launch | `launch_game_sync, resolve_guard_exe_path, open_game_location_sync, get_imported_playtime_sync, get_local_game_art_sync` |
| `crates/launcher-ui/src/library_tests.rs` | 108 | library_tests | `-` |
| `crates/launcher-ui/src/library_wheel.rs` | 211 | library_wheel | `is_shell_target, load_startup_wheel_sync, load_sub_wheel_sync, load_wheel_value, load_group_file` |
| `crates/launcher-ui/src/library_wheel_helpers.rs` | 189 | library_wheel_helpers | `franchise_item_value, load_folder_wheel, manual_item, group_value, manual_id` |
| `crates/launcher-ui/src/main.rs` | 108 | main | `-` |
| `crates/launcher-ui/src/mascot_stage.rs` | 29 | mascot_stage | `plan_immediate_spin` |
| `crates/launcher-ui/src/media_commands.rs` | 244 | media_commands | `MediaCredentialStatus, SteamSearchHit, MediaSearchHit, MediaConnectionTest, get_cached_media` |
| `crates/launcher-ui/src/media_dpapi.rs` | 104 | media_dpapi | `protect_dpapi, unprotect_dpapi` |
| `crates/launcher-ui/src/media_resolve.rs` | 251 | media_resolve | `set_media_credentials_sync, save_game_override_sync, resolve_media_for_game, create_media_resolver, load_media_credentials` |
| `crates/launcher-ui/src/media_search.rs` | 186 | media_search | `search_steam_matches_sync, search_media_matches_sync, search_igdb_matches, search_sgdb_matches` |
| `crates/launcher-ui/src/p8_features.rs` | 179 | p8_features | `contrast_safe_accent, filter_games_by_query, ThemeOverride, load_theme_override, ExportBundle` |
| `crates/launcher-ui/src/playtime.rs` | 179 | Background playtime tracker behind `features.playtime_lastplayed`. | `track_launched_game, process_matches_target, merge_playtime_file, merge_playtime_map` |
| `crates/launcher-ui/src/settings_commands.rs` | 122 | settings_commands | `get_features, set_features, get_launcher_settings, set_launcher_settings, get_ui_theme` |
| `crates/launcher-ui/src/sound_commands.rs` | 51 | sound_commands | `play_sound` |
| `crates/launcher-ui/src/tray_hotkey.rs` | 220 | Optional Win32 tray icon and global hotkey for Tauri launcher UI (N-04). | `init, parse_hotkey` |
| `crates/launcher-ui/src/ui_commands.rs` | 28 | ui_commands | `window_control, spin_wheel` |
| `crates/launcher-ui/src/voice_commands.rs` | 111 | voice_commands | `start_voice_recognition, stop_voice_recognition` |
| `crates/media/src/cache.rs` | 161 | cache | `resolve_media_data_dir, MediaPaths, from_env, from_dir, load_media_cache` |
| `crates/media/src/failure_cache.rs` | 142 | failure_cache | `MediaFailureKind, as_str, from_str, ttl_ms, FailureEntry` |
| `crates/media/src/lib.rs` | 20 | lib | `cache, failure_cache, models, resolver, sources` |
| `crates/media/src/models.rs` | 224 | models | `GameMediaImageCandidate, SteamMediaAlternative, MediaResult, has_image, has_video` |
| `crates/media/src/resolver.rs` | 260 | resolver | `MediaResolver, load, on_credentials_changed, on_rescan_game, on_fix_match` |
| `crates/media/src/Secrets.example.rs` | 3 | Secrets.example | `-` |
| `crates/media/src/Secrets.rs` | 3 | Secrets | `-` |
| `crates/media/src/sources/igdb.rs` | 261 | igdb | `IgdbClientState, invalidate_token, ensure_token, post_with_rate_limit, resolve_igdb` |
| `crates/media/src/sources/igdb_mapper.rs` | 83 | igdb_mapper | `map_igdb_game` |
| `crates/media/src/sources/local.rs` | 13 | local | `build_local_fallback` |
| `crates/media/src/sources/mod.rs` | 70 | mod | `igdb, local, proxy, sgdb, steam` |
| `crates/media/src/sources/proxy.rs` | 62 | proxy | `resolve_proxy` |
| `crates/media/src/sources/sgdb.rs` | 154 | sgdb | `resolve_sgdb` |
| `crates/media/src/sources/steam.rs` | 187 | steam | `resolve_steam` |
| `crates/media/src/sources/wikipedia.rs` | 71 | wikipedia | `resolve_wikipedia` |
| `crates/media/src/time.rs` | 113 | time | `Clock, SystemClock, FakeClock, new, advance_ms` |
| `src/App/CompositionRoot.cs` | 252 | CompositionRoot | `CompositionRoot` |
| `src/App/Config.cs` | 940 | Config | `Config, UITheme` |
| `src/App/Program.cs` | 18 | Application entry point delegating execution to CompositionRoot. | `Program` |
| `src/App/Theming/ColorHelper.cs` | 113 | Calculates and adjusts accent colors, HSV lifts, and artwork average colors. | `ColorHelper` |
| `src/App/Theming/UITheme.cs` | 83 | Theme settings defining wheel visual metrics, fonts, accents, and sound toggles. | `UITheme` |
| `src/App/Views/BackgroundTransitionManager.cs` | 137 | BackgroundTransitionManager | `BackgroundTransitionManager` |
| `src/App/Views/FixMatchDialog.cs` | 480 | Manual match dialog: searches Steam, IGDB and SteamGridDB and lets the user | `FixMatchDialog, MatchKind, ManualMatch` |
| `src/App/Views/HeroCardView.cs` | 248 | HeroCardView | `HeroCardView` |
| `src/App/Views/MascotSpikeOverlay.cs` | 308 | MascotSpikeOverlay | `-` |
| `src/App/Views/MascotSpinWheelAdapter.cs` | 43 | Starts the existing wheel animator and reports its stop to the Core sequence. | `-` |
| `src/App/Views/MascotStageProbe.cs` | 70 | Hidden integration probe for the WebView2 bridge and repeated scene lifecycle. | `-` |
| `src/App/Views/RadialKeyboardHandler.cs` | 162 | Encapsulates keyboard navigation, shortcut keys, and cycling for RadialWindow. | `RadialKeyboardHandler` |
| `src/App/Views/RadialWindow.cs` | 2567 | RadialWindow | `RadialWindow` |
| `src/App/Views/SettingsDialog.cs` | 712 | SettingsDialog | `SettingsDialog` |
| `src/App/Views/WebViewMascotStage.cs` | 216 | WebViewMascotStage | `-` |
| `src/App/Views/WheelView.cs` | 1705 | WheelView | `WheelView` |
| `src/App/WebViewEnvironmentProvider.cs` | 69 | WebViewEnvironmentProvider | `-` |
| `src/Core/Abstractions/IAppPaths.cs` | 12 | Standard file and directory paths used by the application. | `IAppPaths` |
| `src/Core/Abstractions/IClock.cs` | 10 | Abstracts system clock for deterministic testing of cache TTL and timings. | `IClock` |
| `src/Core/Abstractions/IFailureCache.cs` | 11 | Tracks provider failure history to avoid hammering unreachable or unhelpful endpoints. | `IFailureCache` |
| `src/Core/Abstractions/IGameProvider.cs` | 11 | IGameProvider | `IGameProvider` |
| `src/Core/Abstractions/IMascotStage.cs` | 20 | Performs one mascot choreography step without depending on a UI framework. | `IMascotStage` |
| `src/Core/Abstractions/IMediaCache.cs` | 12 | Cache for resolved game media info. | `IMediaCache` |
| `src/Core/Abstractions/IMediaSource.cs` | 16 | Represents a source capable of resolving game media (artwork, logos, videos, metadata). | `IMediaSource` |
| `src/Core/Abstractions/IOverrideRepository.cs` | 12 | Stores and retrieves user manual match overrides. | `IOverrideRepository` |
| `src/Core/Abstractions/ISecretStore.cs` | 10 | Stores and retrieves encrypted application secrets (API keys, tokens). | `ISecretStore` |
| `src/Core/Abstractions/ISoundPlayer.cs` | 9 | Plays user feedback audio cues and UI sound effects. | `ISoundPlayer` |
| `src/Core/Abstractions/ISpinWheel.cs` | 12 | Small boundary between mascot choreography and the existing wheel spin. | `ISpinWheel` |
| `src/Core/Abstractions/ISteamIdResolver.cs` | 12 | Resolves a game title to a verified Steam AppID. | `ISteamIdResolver` |
| `src/Core/Mascot/CharacterDefinition.cs` | 210 | Validated, UI-independent representation of assets/web/mascot/character.json. | `CharacterDefinition, CharacterTiming, CharacterWalk, CharacterTimelineEntry, CharacterClipEvent` |
| `src/Core/Mascot/NullMascotStage.cs` | 31 | No-op choreography that starts the wheel at the push impact point. | `NullMascotStage` |
| `src/Core/Mascot/SpinSequence.cs` | 199 | Runs mascot steps around an existing spin and reveals as soon as it stops. | `SpinSequenceState, SpinSequence` |
| `src/Core/Models/CachedResolution.cs` | 15 | Persisted entry in the Steam resolution cache. | `CachedResolution` |
| `src/Core/Models/DetectedGame.cs` | 48 | DetectedGame | `DetectedGame` |
| `src/Core/Models/GroupConfig.cs` | 15 | GroupConfig | `GroupConfig` |
| `src/Core/Models/ItemConfig.cs` | 24 | ItemConfig | `ItemConfig` |
| `src/Core/Models/MediaFailureKind.cs` | 11 | Classifies media lookup failure kinds and their retention TTLs. | `MediaFailureKind` |
| `src/Core/Models/MediaQuery.cs` | 18 | Query parameters for resolving game media. | `MediaQuery` |
| `src/Core/Models/MediaResult.cs` | 61 | Candidate image URL and resolution metadata. | `GameMediaImageCandidate, SteamMediaAlternative, MediaResult, GameMediaInfo` |
| `src/Core/Models/OverrideEntry.cs` | 10 | Manual user match override for a game entry. | `OverrideEntry` |
| `src/Core/Models/ResolutionResult.cs` | 10 | Result of resolving a game name to a Steam AppID. | `ResolutionResult` |
| `src/Core/Models/SteamSearchResult.cs` | 8 | Search hit returned by Steam Store API. | `SteamSearchResult` |
| `src/Core/Naming/ExecutableClassifier.cs` | 116 | Shared, conservative rules for filtering helper executables and choosing a game binary. | `ExecutableClassifier` |
| `src/Core/Naming/GameIdentityGate.cs` | 33 | GameIdentityGate | `GameIdentityGate` |
| `src/Core/Naming/NameCandidateGenerator.cs` | 137 | Creates a bounded, ordered set of safe search names from an installed title. | `NameCandidate, NameCandidateGenerator` |
| `src/Core/Naming/NameCleaner.cs` | 264 | NameCleaner | `NameCleaner` |
| `src/Core/Naming/NameMatchRules.cs` | 34 | NameMatchRules | `NameMatchRules` |
| `src/Core/Naming/NameNormalizer.cs` | 121 | NameNormalizer | `NameNormalizer` |
| `src/Core/Naming/TitleSanity.cs` | 63 | TitleSanity | `TitleSanity` |
| `src/Core/Parsing/VdfParser.cs` | 164 | VdfParser | `VdfParser` |
| `src/Core/Theming/AccentColorExtractor.cs` | 135 | AccentColorExtractor | `AccentColorExtractor` |
| `src/Core/Theming/PlaytimeFormatter.cs` | 59 | PlaytimeFormatter | `PlaytimeFormatter` |
| `src/Core/Wheel/AutoCollectionBuilder.cs` | 148 | AutoCollectionBuilder | `GameCollection, AutoCollectionBuilder` |
| `src/Core/Wheel/GameSorter.cs` | 27 | GameSorter | `GameSorter` |
| `src/Core/Wheel/SpinPlanner.cs` | 82 | SpinPlanner | `SpinStep, SpinPlan, SpinPlanner` |
| `src/Core/Wheel/WheelGeometry.cs` | 94 | Pure mathematical functions for radial wheel layout, trigonometry, and hit-testing. | `WheelGeometry` |
| `src/Core/Wheel/WheelPaginator.cs` | 30 | Calculates wheel page distribution and slice batching. | `WheelPaginator` |
| `src/Discovery/DiscoverySnapshotRunner.cs` | 36 | Runs the existing providers without initializing cache, logs, watchers, or UI. | `DiscoverySnapshotRunner` |
| `src/Discovery/GameDiscoveryService.cs` | 921 | GameDiscoveryService | `GameDiscoveryService` |
| `src/Discovery/Providers/BattleNetProvider.cs` | 196 | BattleNetProvider | `BattleNetProvider` |
| `src/Discovery/Providers/EaProvider.cs` | 166 | EaProvider | `EAProvider` |
| `src/Discovery/Providers/EpicProvider.cs` | 46 | EpicProvider | `EpicProvider` |
| `src/Discovery/Providers/FolderScanProvider.cs` | 115 | FolderScanProvider | `-` |
| `src/Discovery/Providers/FolderScanProvider.Scan.cs` | 243 | FolderScanProvider.Scan | `-` |
| `src/Discovery/Providers/FolderScanProvider.Shortcuts.cs` | 119 | FolderScanProvider.Shortcuts | `-` |
| `src/Discovery/Providers/GogProvider.cs` | 47 | GogProvider | `GogProvider` |
| `src/Discovery/Providers/ManualProvider.cs` | 33 | ManualProvider | `ManualProvider` |
| `src/Discovery/Providers/RegistryProvider.cs` | 181 | RegistryProvider | `RegistryProvider` |
| `src/Discovery/Providers/SteamProvider.cs` | 173 | SteamProvider | `SteamProvider` |
| `src/Discovery/Providers/UbisoftProvider.cs` | 43 | UbisoftProvider | `UbisoftProvider` |
| `src/Discovery/Providers/XboxProvider.cs` | 166 | XboxProvider | `XboxProvider` |
| `src/Discovery/Support/DriveHelper.cs` | 64 | DriveHelper | `DriveHelper` |
| `src/GlobalUsings.cs` | 19 | GlobalUsings | `-` |
| `src/Infrastructure/Audio/MascotSoundMap.cs` | 120 | Maps semantic mascot events to audio files, probabilities, cooldowns, and easter-egg gating. | `MascotSoundMap, MascotSoundConfig, MascotSoundRule` |
| `src/Infrastructure/Audio/SoundService.cs` | 441 | SoundService | `SoundService` |
| `src/Infrastructure/Audio/Voice.cs` | 98 | Voice | `Voice` |
| `src/Infrastructure/Graphics/BackgroundArtworkService.cs` | 269 | BackgroundArtworkService | `ArtworkSelection, ArtworkCandidatesResult, BackgroundArtworkService` |
| `src/Infrastructure/Graphics/LocalFallbackSource.cs` | 37 | Generates 1920x1080 procedural gradient background artwork from the installed game icon and title. | `LocalFallbackSource` |
| `src/Infrastructure/Settings/AppSettings.cs` | 419 | AppSettings | `-` |
| `src/Infrastructure/Settings/AppSettings.Security.cs` | 135 | AppSettings.Security | `-` |
| `src/Infrastructure/Settings/Secrets.cs` | 8 | Secrets | `Secrets` |
| `src/Infrastructure/Settings/Secrets.example.cs` | 8 | Secrets.example | `Secrets` |
| `src/Infrastructure/Storage/AccentColorStore.cs` | 125 | AccentColorStore | `AccentCacheEntry, AccentColorStore` |
| `src/Infrastructure/Storage/AppPaths.cs` | 37 | Provides standard directory and file paths used by Radial Launcher. | `AppPaths` |
| `src/Infrastructure/Storage/AtomicFile.cs` | 61 | Writes a complete UTF-8 file beside its destination, then atomically replaces it. | `AtomicFile` |
| `src/Infrastructure/Storage/JsonCompat.cs` | 71 | JsonCompat | `JavaScriptSerializer` |
| `src/Infrastructure/Storage/LaunchHistoryStore.cs` | 180 | LaunchHistoryStore | `LaunchHistoryEntry, LaunchHistoryStore` |
| `src/Infrastructure/Storage/OverrideRepository.cs` | 150 | OverrideRepository | `OverrideRepository` |
| `src/Infrastructure/Storage/PinnedStore.cs` | 149 | PinnedStore | `PinnedStore` |
| `src/Infrastructure/Storage/PlaytimeTracker.cs` | 156 | Tracks game playtimes, launch history for Gaming Wrapped, and calculates top played titles. | `PlaytimeTracker` |
| `src/Infrastructure/Storage/SystemClock.cs` | 14 | Standard system clock returning DateTime.UtcNow. | `SystemClock` |
| `src/Infrastructure/Storage/WheelConfigLoader.cs` | 527 | Loads radial wheel configurations from JSON, directories, or auto-discovered game libraries. | `WheelConfigLoader` |
| `src/Infrastructure/Windows/GuardPipeClient.cs` | 88 | GuardPipeClient | `GuardPipeClient` |
| `src/Infrastructure/Windows/Icons.cs` | 181 | Icons | `Icons` |
| `src/Infrastructure/Windows/Native.cs` | 150 | Native | `-` |
| `src/Infrastructure/Windows/ProcessLauncher.cs` | 102 | Starts processes, games, and URL protocol handlers from ItemConfig items. | `ProcessLauncher` |
| `src/Infrastructure/Windows/ShellIntegration.cs` | 89 | ShellIntegration | `-` |
| `src/Infrastructure/Windows/ShortcutResolver.cs` | 30 | Resolves Windows shortcut (.lnk) files to their real target paths via Windows Script Host. | `ShortcutResolver` |
| `src/Infrastructure/Windows/SystemPowerState.cs` | 43 | SystemPowerState | `-` |
| `src/Media/Caching/MediaFailureCache.cs` | 245 | MediaFailureCache | `MediaFailureCache` |
| `src/Media/Identity/SteamIdResolutionService.cs` | 22 | Service resolving game identity to Steam AppIDs, implementing ISteamIdResolver. | `SteamIdResolutionService` |
| `src/Media/Identity/SteamIdResolver.cs` | 522 | Steam's placeholder "Spacewar" AppID. It ships with the client as a sandbox entry, | `SteamIdResolver` |
| `src/Media/MediaResolver.cs` | 442 | Coordinates game media resolution across ordered IMediaSource providers. | `MediaResolver` |
| `src/Media/Reporting/MediaLookupDiagnostics.cs` | 66 | MediaLookupDiagnostics | `MediaLookupTrace, MediaLookupDiagnostics` |
| `src/Media/Reporting/MediaReportService.cs` | 94 | MediaReportService | `MediaReportService` |
| `src/Media/Sources/IgdbMediaService.cs` | 578 | IgdbMediaService | `IgdbMediaService` |
| `src/Media/Sources/IgdbMediaSource.cs` | 29 | Media source resolving cover, metadata, and trailers from IGDB. | `IgdbMediaSource` |
| `src/Media/Sources/ProxyMediaService.cs` | 174 | ProxyMediaService | `ProxyMediaService` |
| `src/Media/Sources/ProxyMediaSource.cs` | 19 | Media source delegating to hosted proxy endpoint. | `ProxyMediaSource` |
| `src/Media/Sources/SteamGridDbService.cs` | 341 | SteamGridDbService | `SteamGridDbService, SteamGridAsset` |
| `src/Media/Sources/SteamGridDbSource.cs` | 24 | Media source resolving artwork, banners, and transparent logos from SteamGridDB. | `SteamGridDbSource` |
| `src/Media/Sources/SteamMediaService.cs` | 273 | SteamMediaService | `SteamMediaService` |
| `src/Media/Sources/SteamMediaSource.cs` | 252 | Media source resolving official store data, artwork, and trailers from Steam Store API. | `SteamMediaSource` |
| `src/Media/Sources/WikipediaMediaService.cs` | 144 | WikipediaMediaService | `WikipediaMediaService` |
| `src/Media/Sources/WikipediaMediaSource.cs` | 19 | Media source resolving game synopsis and box cover from Wikipedia. | `WikipediaMediaSource` |
