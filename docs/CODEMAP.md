# Codebase Map (CODEMAP)

Generated on: 2026-12-21 14:52:16 (Rust source: 324)

| File | Lines | Purpose | Key Public APIs |
| :--- | :---: | :--- | :--- |
| `crates/core/src/emulator.rs` | 115 | Read-only emulator and placeholder AppID indicators shared with the media resolver. | `EmulatorDetector, is_config_file, read_app_id, is_trusted_app_id` |
| `crates/core/src/group_config.rs` | 51 | Group (`radial.json`) configuration shape. | `GroupConfig` |
| `crates/core/src/guard/anti_cheat.rs` | 168 | Versioned anti-cheat provider registry (pure data + path/process matching). | `AntiCheatProvider, AntiCheatRegistry, parse, shipped, provider` |
| `crates/core/src/guard/anti_cheat_consent.rs` | 171 | Shared read-only anti-cheat consent policy for Lower the Ping! and Guard. | `consent_refusal_for_exe_opt, consent_refusal_for_exe_in` |
| `crates/core/src/guard/anti_cheat_consent_tests.rs` | 156 | anti_cheat_consent_tests | `-` |
| `crates/core/src/guard/anti_cheat_tests.rs` | 119 | anti_cheat_tests | `-` |
| `crates/core/src/guard/catalog.rs` | 136 | Allowlist catalog of targets Game Guard is permitted to act upon. | `CatalogEntryKind, CatalogEntry, Catalog, default_builtin, find` |
| `crates/core/src/guard/journal.rs` | 136 | Crash-recovery journal model persisted with fsync before any OS mutation. | `ServiceStartKind, GameRef, JournalState, JournalChange, Journal` |
| `crates/core/src/guard/journal_tests.rs` | 193 | journal_tests | `-` |
| `crates/core/src/guard/mod.rs` | 25 | Game Guard pure domain layer: catalog, deny list, profiles, policy planning, and journal types. | `anti_cheat, anti_cheat_consent, catalog, journal, policy` |
| `crates/core/src/guard/policy.rs` | 288 | Pure Guard policy resolver: combines catalog, profile, runtime context, and Deny List. | `RuntimeContext, PlannedAction, SkippedTarget, PlanResult, PolicyError` |
| `crates/core/src/guard/policy_plan_tests.rs` | 201 | policy_plan_tests | `-` |
| `crates/core/src/guard/policy_tests.rs` | 112 | policy_tests | `-` |
| `crates/core/src/guard/profile.rs` | 218 | Guard profile definitions (`guard.json` schema from Master Plan 6.7). | `ThrottleSpec, ProfileConfig, ResolvedProfile, GuardProfiles, validate_catalog` |
| `crates/core/src/guard/profile_tests.rs` | 125 | profile_tests | `-` |
| `crates/core/src/guard/protected.rs` | 258 | Hardcoded safety Deny List that always overrides catalogs and user configuration. | `ProtectedContext, ProtectedList, normalize_name, normalize_path, is_protected_exe` |
| `crates/core/src/guard/protected_tests.rs` | 140 | protected_tests | `-` |
| `crates/core/src/guard/telemetry.rs` | 210 | Pure bufferbloat diagnosis and throttle suggestion logic (Section 6.6 / M3). | `BufferbloatKind, BufferbloatAnalysis, analyze_bufferbloat` |
| `crates/core/src/lib.rs` | 10 | Pure domain logic for Radial Launcher and Game Guard. | `emulator, group_config, guard, models, naming` |
| `crates/core/src/models.rs` | 226 | Core data models matching the established `library.json`, `ItemConfig`, and `settings.json` schemas. | `DetectedGame, get_media_lookup_name, ItemConfig, LauncherSettings` |
| `crates/core/src/models_tests.rs` | 57 | models_tests | `-` |
| `crates/core/src/naming.rs` | 13 | Name cleaning, normalization, and identity gating for the naming pipeline. | `-` |
| `crates/core/src/naming/candidate.rs` | 168 | candidate | `NameCandidate, NameCandidateGenerator, generate` |
| `crates/core/src/naming/candidate_text.rs` | 169 | Raw-name text helpers used by `NameCandidateGenerator`. | `clean_symbols, strip_parentheticals, parenthetical_contents, split_delimiters, noise_words` |
| `crates/core/src/naming/cleaner.rs` | 244 | Name cleaning and executable-name helpers. | `NameCleaner, clean, is_generic_exe_name, levenshtein_similarity` |
| `crates/core/src/naming/cleaner_tables.rs` | 121 | Word tables used by `NameCleaner`. | `-` |
| `crates/core/src/naming/cleaner_version.rs` | 129 | Bracket and version-token stripping for `NameCleaner`. | `strip_brackets, strip_version_tokens, clean_for_similarity` |
| `crates/core/src/naming/identity_gate.rs` | 60 | Library identity gate from the established identity-gate rules. | `GameIdentityGate, is_placeholder_title, should_drop_as_not_a_game` |
| `crates/core/src/naming/normalizer.rs` | 137 | Name normalization and identity matching. | `NameNormalizer, normalize, are_same_game, clean_display, collapse_ws` |
| `crates/core/src/naming/title_sanity.rs` | 117 | title_sanity | `TitleSanity, is_sane_name, first_sane` |
| `crates/core/src/parsing.rs` | 282 | Valve Data Format (VDF/ACF) parser. | `VdfValue, VdfMap, insert, get_section, get_str` |
| `crates/core/src/wheel.rs` | 264 | Pure radial wheel geometry, spin planning, and game sorting for the radial wheel. | `WheelGeometry, polar, slice_span, slice_center_angle, hit_test` |
| `crates/discovery/src/bin/discovery-snapshot.rs` | 15 | discovery-snapshot | `-` |
| `crates/discovery/src/bin/panic_probe.rs` | 169 | Release-mode panic-recovery probe (not a test harness). | `-` |
| `crates/discovery/src/dedup.rs` | 203 | Source-priority deduplication matching the established merge-and-dedup contract. | `source_priority, is_official_store, merge_and_dedup, merge_and_dedup_with_diagnostics` |
| `crates/discovery/src/dedup_tests.rs` | 200 | dedup_tests | `-` |
| `crates/discovery/src/evidence.rs` | 219 | Dynamic, positive game-install evidence used by non-store providers. | `GameEvidence, is_game, inspect_install, paths_have_game_evidence` |
| `crates/discovery/src/evidence_tests.rs` | 214 | evidence_tests | `-` |
| `crates/discovery/src/lib.rs` | 26 | Rust game discovery primitives for the Rust launcher. | `dedup, evidence, library_cache, providers, registry` |
| `crates/discovery/src/library_cache.rs` | 138 | Atomic `library.json` v2 cache persistence (extracted from | `load_library_cache, save_library_cache_atomic` |
| `crates/discovery/src/providers/battlenet.rs` | 174 | battlenet | `BattleNetProvider` |
| `crates/discovery/src/providers/common.rs` | 298 | common | `game, env_path, program_files, fixed_drive_roots, find_named_dirs` |
| `crates/discovery/src/providers/ea.rs` | 105 | ea | `EaProvider` |
| `crates/discovery/src/providers/epic.rs` | 91 | epic | `EpicProvider` |
| `crates/discovery/src/providers/folder_scan.rs` | 249 | folder_scan | `FolderScanProvider` |
| `crates/discovery/src/providers/folder_scan_support.rs` | 262 | Path filters, dynamic game-evidence selection, and ShellLink scanning for | `child_exes, select_verified_game_exe, is_game_container, push_unique_dir, known_folder_path` |
| `crates/discovery/src/providers/folder_scan_tests.rs` | 150 | folder_scan_tests | `-` |
| `crates/discovery/src/providers/gog.rs` | 77 | gog | `GogProvider` |
| `crates/discovery/src/providers/lnk.rs` | 54 | Read-only Windows ShellLink target lookup through `IShellLinkW::GetPath`. | `target` |
| `crates/discovery/src/providers/manual.rs` | 45 | manual | `ManualProvider` |
| `crates/discovery/src/providers/mod.rs` | 84 | Read-only provider implementations; these never launch applications or mutate manifests. | `GameProvider, default_providers` |
| `crates/discovery/src/providers/registry_provider.rs` | 129 | registry_provider | `RegistryProvider` |
| `crates/discovery/src/providers/registry_provider_support.rs` | 43 | Structural helpers for `RegistryProvider` (kept separate from the provider | `is_system_component, parse_display_icon, in_package_cache` |
| `crates/discovery/src/providers/registry_provider_tests.rs` | 34 | registry_provider_tests | `-` |
| `crates/discovery/src/providers/steam.rs` | 272 | steam | `SteamProvider` |
| `crates/discovery/src/providers/ubisoft.rs` | 50 | ubisoft | `UbisoftProvider` |
| `crates/discovery/src/providers/xbox.rs` | 126 | xbox | `XboxProvider` |
| `crates/discovery/src/registry.rs` | 253 | Lightweight read-only Win32 Registry helpers for game providers. | `to_wide, read_hklm_string, read_hkcu_string, read_reg_dword, read_reg_string` |
| `crates/discovery/src/scan_panic_tests.rs` | 246 | scan_panic_tests | `-` |
| `crates/discovery/src/scan_service.rs` | 264 | Discovery scan service matching the established rescan semantics: | `merge_preserving_failed_provider_games, discover_with_timeouts_managed, discover_with_timeouts` |
| `crates/discovery/src/scan_service_tests.rs` | 212 | scan_service_tests | `test_game` |
| `crates/discovery/src/scan_service_worker_tests.rs` | 116 | scan_service_worker_tests | `-` |
| `crates/discovery/src/worker_guard_tests.rs` | 130 | CancelGuard A -> B registration race regression (see the | `-` |
| `crates/discovery/src/worker_manager.rs` | 299 | Persistent bounded discovery worker manager with panic recovery. | `WorkerOutcome, Lifecycle, ProviderResult, StartedRequest, Dispatch` |
| `crates/discovery/src/worker_shutdown_tests.rs` | 281 | Deterministic shutdown-lifecycle tests (FIX 2). Ordering is | `-` |
| `crates/discovery/src/worker_thread.rs` | 174 | Worker-thread loop for `DiscoveryWorkerManager`: runs one | `set_recv_gate_hook_for_test, set_post_send_hook_for_test, lock, run_worker` |
| `crates/guard-agent/src/agent_pipe_server.rs` | 268 | Local user-session pipe: launcher clients go through the agent, which alone calls the service. | `spawn` |
| `crates/guard-agent/src/agent_pipe_server_tests.rs` | 119 | agent_pipe_server_tests | `-` |
| `crates/guard-agent/src/detector.rs` | 28 | Event-driven game detector driven by service ETW events and foreground changes. | `AgentStatus, spawn_detector` |
| `crates/guard-agent/src/detector/events.rs` | 128 | events | `spawn_subscriber` |
| `crates/guard-agent/src/detector/foreground.rs` | 85 | foreground | `spawn, stop` |
| `crates/guard-agent/src/detector/runner.rs` | 257 | runner | `ActivateBackoff, is_cooling_down, record_failure, reset, DetectorSignal` |
| `crates/guard-agent/src/detector/runner_actions.rs` | 63 | Deactivate retry and service-state refresh for the detector runner. | `retry_deactivate, refresh_service_state` |
| `crates/guard-agent/src/detector/runner_tests.rs` | 30 | runner_tests | `-` |
| `crates/guard-agent/src/detector/scoring.rs` | 287 | scoring | `ProcessInfo, update_processes, best_candidate, foreground_state, graphics_dll_loaded` |
| `crates/guard-agent/src/detector/scoring_tests.rs` | 107 | scoring_tests | `-` |
| `crates/guard-agent/src/library.rs` | 242 | Read-only loader for RadialLauncher's `library.json` and optional user `guard.json`. | `UserGuardPrefs, KnownGames, from_library_file, from_library_json, is_discovered_exe` |
| `crates/guard-agent/src/library_load.rs` | 88 | Bounded/cached loading helpers for agent config files (BUG-035/047/054). | `load_default, read_capped, is_game_guard_enabled` |
| `crates/guard-agent/src/library_tests.rs` | 126 | library_tests | `-` |
| `crates/guard-agent/src/main.rs` | 102 | Radial Guard user-session agent: event-driven detector + tray + global hotkey. | `-` |
| `crates/guard-agent/src/nt_path.rs` | 106 | Converts NT device paths (`\Device\HarddiskVolumeN\...`) from ETW to Win32 drive paths. | `nt_path_to_win32, nt_path_to_win32_with_map` |
| `crates/guard-agent/src/pipe_client.rs` | 196 | Minimal Named Pipe IPC client for `guard-agent`. | `send_request, spawn_heartbeat` |
| `crates/guard-agent/src/scorer.rs` | 56 | Pure game detection scoring (Section 6.1) and 8s/30s debounce state machine. | `DetectionSignals, score, is_game, is_game_with_threshold` |
| `crates/guard-agent/src/scorer_debounce.rs` | 269 | scorer_debounce | `DebounceAction, GameDebounce, new, with_delays, observe` |
| `crates/guard-agent/src/scorer_tests.rs` | 199 | scorer_tests | `-` |
| `crates/guard-agent/src/session_report.rs` | 126 | Reports user-session context to the service while a session is active. | `report_due, collect, spawn` |
| `crates/guard-agent/src/session_report_tests.rs` | 72 | session_report_tests | `-` |
| `crates/guard-cli/src/cli_args.rs` | 90 | cli_args | `parse_args, print_usage` |
| `crates/guard-cli/src/main.rs` | 234 | Small CLI client (`on`, `off`, `status`, `dry-run`) talking to `RadialGuard` over Named Pipe. | `-` |
| `crates/guard-service/src/actuators/mod.rs` | 7 | Win32 actuators for services, Delivery Optimization registry, processes, and NetQoS. | `power, process, qos, registry, services` |
| `crates/guard-service/src/actuators/power.rs` | 105 | AC power state and the optional, measurement-gated core-parking candidate. | `on_ac_power, read_core_parking_ac, write_core_parking_ac` |
| `crates/guard-service/src/actuators/process.rs` | 241 | Process tree discovery and safe NtSuspendProcess / NtResumeProcess actuator. | `ProcEntry, snapshot_processes, process_image_path, find_game_pid, collect_process_tree` |
| `crates/guard-service/src/actuators/process/suspend.rs` | 114 | Safe `NtSuspendProcess` / `NtResumeProcess` wrappers with identity checks. | `suspend_pid, resume_pid, is_gone_process_error` |
| `crates/guard-service/src/actuators/process_tests.rs` | 85 | process_tests | `-` |
| `crates/guard-service/src/actuators/qos.rs` | 213 | NetQoS `ActiveStore` actuator via native WMI COM (`MSFT_NetQosPolicySettingData`). | `apply_throttle, apply_adaptive_policy, remove_throttle` |
| `crates/guard-service/src/actuators/registry.rs` | 290 | HKLM Delivery Optimization registry policy actuator with exact rollback. | `read_hklm_dword_with_key_state, read_hklm_dword, set_or_restore_hklm_dword` |
| `crates/guard-service/src/actuators/services.rs` | 17 | services | `ServiceSnapshot, ScmGuard` |
| `crates/guard-service/src/actuators/services/config.rs` | 110 | Read-only SCM configuration queries and service start-type mapping. | `start_configuration, query_start_kind, query_status` |
| `crates/guard-service/src/actuators/services/mutation.rs` | 255 | mutation | `disable_and_stop, restore_service, is_policy_only` |
| `crates/guard-service/src/actuators/services/mutation/tests.rs` | 35 | tests | `-` |
| `crates/guard-service/src/actuators/services/mutation/update_check.rs` | 55 | Windows servicing check: never disable update services mid-servicing. | `is_windows_update_service, windows_update_in_progress` |
| `crates/guard-service/src/actuators/services/query.rs` | 172 | query | `to_wide, query_active_dependents, inspect_service` |
| `crates/guard-service/src/adaptive/baseline.rs` | 125 | Persisted idle RTT baseline. Measurement only happens during a session, so | `Baseline, is_usable, from_quiet_session, load, save` |
| `crates/guard-service/src/adaptive/candidates.rs` | 284 | Candidate scoring. The formula is intentionally simple and auditable: | `Candidate, key, score, rank` |
| `crates/guard-service/src/adaptive/constants.rs` | 191 | Fixed adaptive-Guard values. There are no user sensitivity modes. | `-` |
| `crates/guard-service/src/adaptive/controller.rs` | 268 | Adaptive controller: ranks candidates, runs one causal experiment at a | `ActionIdentity, AdaptiveCommand, action_id, AdaptiveController, new` |
| `crates/guard-service/src/adaptive/controller/degrade.rs` | 216 | Degradation handling and causal-experiment startup. | `on_normal_rtt, on_degraded_rtt, start_experiment` |
| `crates/guard-service/src/adaptive/controller/experiment.rs` | 289 | Causal-experiment evaluation, abort, and user-triggered restoration. | `evaluate_experiment, experiment_bytes, abort, on_result, on_user_restore` |
| `crates/guard-service/src/adaptive/controller/support.rs` | 53 | Decision log and status snapshot synchronization. | `DecisionMetrics, decision, sync_report` |
| `crates/guard-service/src/adaptive/controller/tuning.rs` | 72 | Measurement-gated tuning commands emitted once per session. | `maybe_gate_tunings` |
| `crates/guard-service/src/adaptive/controller_bootstrap_tests.rs` | 37 | Regression test: a first session without a saved baseline must still export | `-` |
| `crates/guard-service/src/adaptive/controller_degrade_tests.rs` | 111 | Degradation paths that decide between acting on a local offender and | `-` |
| `crates/guard-service/src/adaptive/controller_tests.rs` | 292 | controller_tests | `-` |
| `crates/guard-service/src/adaptive/exclusions.rs` | 261 | Hard exclusions evaluated before scoring. The Deny List always wins, and | `ExclusionReason, Permission, is_browser_exe, evaluate, why_excluded` |
| `crates/guard-service/src/adaptive/exclusions_tests.rs` | 199 | exclusions_tests | `-` |
| `crates/guard-service/src/adaptive/experiment.rs` | 185 | Causal experiment state machine: measure `before`, apply one stage, wait a | `Experiment, ExperimentSubject, Evaluation, improved, near_baseline` |
| `crates/guard-service/src/adaptive/flows.rs` | 51 | Flow separation: game UDP is never a candidate. Launcher TCP may be | `FlowClass, classify` |
| `crates/guard-service/src/adaptive/integration_tests.rs` | 245 | End-to-end simulation without Windows APIs: degraded RTT, innocent | `-` |
| `crates/guard-service/src/adaptive/ladder.rs` | 76 | Fixed escalation ladder for a causal experiment. A throttle always comes | `Stage, LoadDirection, direction, first_stage, next_stage` |
| `crates/guard-service/src/adaptive/memory.rs` | 205 | Per-executable conviction/innocence memory stored under | `AdaptiveMemory, MemoryEntry, path_hash, lookup, is_innocent` |
| `crates/guard-service/src/adaptive/mod.rs` | 24 | Adaptive Bandwidth Guard: measurement-driven, fully reversible network contention control. | `baseline, candidates, constants, controller, exclusions` |
| `crates/guard-service/src/adaptive/report.rs` | 47 | Adaptive status payload carried in `Response::Status.adaptive`. The wire | `-` |
| `crates/guard-service/src/adaptive/signals.rs` | 208 | Pure signal types shared by the telemetry sampler and the adaptive controller. | `RttSample, ProcessSample, tcp_tx_bps, tcp_rx_bps, launcher_tcp_total_bps` |
| `crates/guard-service/src/adaptive/tuning.rs` | 183 | Measurement-gated tuning. Every candidate is disabled unless the | `TuningGate, TuningCandidate, label, allowed, load` |
| `crates/guard-service/src/agent_context.rs` | 141 | Identity check and ingest for the user-session agent's pipe connections. | `verified_agent_session, ingest_session_context` |
| `crates/guard-service/src/client_verify.rs` | 120 | Client identity verification for the service/events pipes (BUG-012). | `verify_client_exe, verify_client_exe_named, client_path_allowed` |
| `crates/guard-service/src/config.rs` | 280 | Loads and persists protected service configuration, catalog, and profiles. | `ServiceConfig, parse_ipv4, ping_target_v4, game_ping_target_v4, load_config_with_warnings` |
| `crates/guard-service/src/config_tests.rs` | 165 | config_tests | `-` |
| `crates/guard-service/src/engine.rs` | 240 | Core Guard orchestration engine: startup journal recovery, policy planning, and LIFO rollback. | `GuardEngine, init_and_recover, active_game_exe_shared, manual_off_signal, set_telemetry` |
| `crates/guard-service/src/engine/adaptive_actuate.rs` | 270 | Journal-before-mutation actuation for adaptive commands, plus immediate | `apply_adaptive_command, restore_adaptive_action, change_action_id` |
| `crates/guard-service/src/engine/adaptive_engine.rs` | 251 | Engine integration for the adaptive controller: session-scoped state, | `start_adaptive_session, finish_adaptive_session, adaptive_tick, protect_app, restore_offender` |
| `crates/guard-service/src/engine/apply_guard.rs` | 23 | apply_guard | `ApplyFailure, apply_with_immediate_rollback` |
| `crates/guard-service/src/engine/formatting.rs` | 31 | formatting | `summarize_change, summarize_action` |
| `crates/guard-service/src/engine/journal_store.rs` | 122 | journal_store | `recover_corrupt_journal, remove_journal_backup, persist_journal` |
| `crates/guard-service/src/engine/recovery.rs` | 267 | Explicit journal retry and audited force-clear commands. | `recover, force_clear` |
| `crates/guard-service/src/engine/rollback.rs` | 191 | rollback | `rollback_active, restore_change, rollback_after_agent_disconnect, rollback_after_agent_disconnect_at, rollback_for_service_stop` |
| `crates/guard-service/src/engine/rollback_triggers.rs` | 130 | Pure rollback trigger decisions; the clock is supplied by the caller. | `RollbackTrigger, should_rollback, agent_timeout_elapsed, session_ttl_elapsed, game_process_matches` |
| `crates/guard-service/src/engine/session.rs` | 112 | session | `on_game_started` |
| `crates/guard-service/src/engine/session_apply.rs` | 217 | session_apply | `apply_plan_actions` |
| `crates/guard-service/src/engine/session_stopped.rs` | 51 | session_stopped | `on_game_stopped` |
| `crates/guard-service/src/engine/session_tests.rs` | 36 | session_tests | `-` |
| `crates/guard-service/src/engine/status.rs` | 293 | status | `status_response_from_disk, status_response, dry_run, add_user_protected, add_user_throttle` |
| `crates/guard-service/src/engine/tests.rs` | 264 | tests | `-` |
| `crates/guard-service/src/engine/tests_fail_closed.rs` | 88 | tests_fail_closed | `-` |
| `crates/guard-service/src/engine/tests_status.rs` | 62 | tests_status | `-` |
| `crates/guard-service/src/engine/tests_watchdog_retry.rs` | 171 | tests_watchdog_retry | `-` |
| `crates/guard-service/src/event_hub.rs` | 45 | event_hub | `EventHub, subscribe, unsubscribe, subscriber_count, publish` |
| `crates/guard-service/src/events_pipe.rs` | 157 | Persistent service-to-agent event subscription pipe. | `spawn` |
| `crates/guard-service/src/kernel_process/lifecycle.rs` | 244 | lifecycle | `KernelProcessDemand, set_subscribers, set_guard_enabled, should_run, KernelProcessControl` |
| `crates/guard-service/src/kernel_process/mod.rs` | 5 | mod | `lifecycle, payload, session` |
| `crates/guard-service/src/kernel_process/payload.rs` | 211 | payload | `parse_record` |
| `crates/guard-service/src/kernel_process/session.rs` | 73 | session | `KernelProcessSession, start, stop` |
| `crates/guard-service/src/main.rs` | 287 | Windows Service entry point for `RadialGuard` (no tokio runtime). | `-` |
| `crates/guard-service/src/paths.rs` | 251 | Service filesystem paths, atomic fsync writes, and lightweight file logging. | `GuardPaths, from_program_data, from_data_dir, ensure_dir, verify_secure_dir` |
| `crates/guard-service/src/paths/security.rs` | 206 | security | `verify_secure_input_files, verify_secure_path` |
| `crates/guard-service/src/pipe_server.rs` | 278 | Named Pipe server with SDDL SID DACL, overlapped stop wakeup, and client path validation. | `run_pipe_loop` |
| `crates/guard-service/src/session_feed.rs` | 80 | User-session context reported by `guard-agent`. | `ContextSnapshot, SessionFeed, shared, record, snapshot` |
| `crates/guard-service/src/session_feed_tests.rs` | 98 | session_feed_tests | `-` |
| `crates/guard-service/src/shutdown.rs` | 20 | Bounded thread joins used during service shutdown. | `join_with_timeout` |
| `crates/guard-service/src/telemetry.rs` | 149 | ETW per-process network bandwidth + ICMP ping monitor + bufferbloat analyzer. | `TelemetrySnapshot, TelemetryControl, set_session_active, request_metrics, TelemetryHandle` |
| `crates/guard-service/src/telemetry/lifecycle.rs` | 61 | / Pure demand gate for the ETW and ICMP worker. | `TelemetryDemand, set_session_active, request_metrics, should_run` |
| `crates/guard-service/src/telemetry/probes.rs` | 206 | Windows network probes used only while a game session is active: | `NetworkEnvironment, on_ac_power, network_environment, icmp_ping_ms` |
| `crates/guard-service/src/telemetry/process_probe.rs` | 292 | Read-only process identity probes used by adaptive telemetry: full image | `ProcessIdentity, identity, session_id, active_console_session, service_pids` |
| `crates/guard-service/src/telemetry/rates.rs` | 216 | Pure per-process byte history used by the adaptive telemetry sampler. | `NetBytes, total, rx, tx, AveragedBytes` |
| `crates/guard-service/src/telemetry/sampler.rs` | 269 | 1 s telemetry sampler. Runs only while a game session is active; computes | `SamplerConfig, run_sampler` |
| `crates/guard-service/src/telemetry/session.rs` | 185 | ETW session implementation, started only while telemetry is demanded. | `TelemetrySession, start, stop` |
| `crates/ipc/src/events.rs` | 73 | events | `GuardEvent, GuardEventEnvelope, new` |
| `crates/ipc/src/lib.rs` | 295 | Shared IPC wire protocol and 4-byte length-prefixed JSON framing | `session_context, pipe_server, RequestEnvelope, new, Request` |
| `crates/ipc/src/pipe_server.rs` | 262 | Shared Windows Named Pipe server helpers (SDDL DACL, overlapped accept, bounded I/O). | `to_wide, is_valid_sid, build_user_pipe_sddl, create_overlapped_pipe, connect_overlapped` |
| `crates/ipc/src/pipe_sid.rs` | 52 | Current-user SID lookup for pipe SDDL construction. | `current_user_sid` |
| `crates/ipc/src/pipe_stream.rs` | 134 | Overlapped Windows Named Pipe stream with stop-event wakeup and per-operation timeout. | `OverlappedPipeStream, new` |
| `crates/ipc/src/session_context.rs` | 119 | User-session signals that a LocalSystem service cannot read itself. | `sanitize_pids, active_audio_pids, foreground_pid, current_pid` |
| `crates/ipc/src/session_context_tests.rs` | 45 | session_context_tests | `-` |
| `crates/ipc/src/wire.rs` | 81 | Shared wire payloads for metrics and adaptive status. | `ProcessBps, AdaptiveReport, AdaptiveActionReport, AdaptiveDecision` |
| `crates/ipc/src/wire_tests.rs` | 244 | wire_tests | `-` |
| `crates/launcher-ui/src/agent_bridge.rs` | 298 | agent_bridge | `send_to_agent, SingleInstanceGuard, try_acquire` |
| `crates/launcher-ui/src/agent_bridge_tests.rs` | 92 | agent_bridge_tests | `-` |
| `crates/launcher-ui/src/artwork_cache.rs` | 283 | Authoritative card-artwork cache association (BUG-A). | `stem_lock, ArtworkSidecar, read_sidecar, is_legacy_landscape_sidecar, store_original` |
| `crates/launcher-ui/src/artwork_cache_tests.rs` | 222 | Regression tests for the authoritative artwork association | `-` |
| `crates/launcher-ui/src/artwork_commands.rs` | 152 | Cards-view artwork: verified portrait downloads cached under | `steam_capsule_url, steam_header_url, image_extension, cache_stem, artwork_dir` |
| `crates/launcher-ui/src/artwork_commands_tests.rs` | 194 | artwork_commands_tests | `-` |
| `crates/launcher-ui/src/artwork_dims.rs` | 123 | Pure image-dimension parsing for artwork validation (PNG, JPEG, GIF, | `image_dimensions, is_wide_dimensions` |
| `crates/launcher-ui/src/artwork_dims_tests.rs` | 64 | artwork_dims_tests | `-` |
| `crates/launcher-ui/src/artwork_download.rs` | 259 | Validated remote artwork downloads: HTTPS-only, host | `is_remote_candidate, validate_remote_image_url, RemoteResponse, ClassifiedResponse, ClassifiedFetch` |
| `crates/launcher-ui/src/artwork_download_tests.rs` | 181 | Deterministic transport-mock tests for the single remote-image | `-` |
| `crates/launcher-ui/src/artwork_failcache.rs` | 299 | Artwork negative-cache records, made atomic against credential | `fail_record_lock, ArtworkConfigGuard, lock_artwork_config, should_skip_retry, now_ms` |
| `crates/launcher-ui/src/artwork_hero.rs` | 256 | Keyless wide hero artwork cache with backoff-aware retry. | `resolve_hero_artwork_with, resolve_hero_artwork_with_candidates, get_hero_artwork` |
| `crates/launcher-ui/src/artwork_hero_fetch.rs` | 52 | Network fetchers for wide hero artwork (Steam store media + throttled | `fetch_store_real, throttle_hero_fetch` |
| `crates/launcher-ui/src/artwork_hero_tests.rs` | 228 | artwork_hero_tests | `-` |
| `crates/launcher-ui/src/artwork_ladder.rs` | 182 | Keyless Steam artwork ladder (no API key, no scraping): | `StoreMedia, steam_cdn_url, steam_header_url, steam_logo_url, steam_portrait_ladder` |
| `crates/launcher-ui/src/artwork_ladder_tests.rs` | 188 | artwork_ladder_tests | `-` |
| `crates/launcher-ui/src/artwork_local.rs` | 187 | Local (non-Steam, keyless, offline) artwork discovery: | `xml_attr, microsoft_game_config_assets, parse_url_icon, local_art_candidates, get_local_source_art` |
| `crates/launcher-ui/src/artwork_local_tests.rs` | 101 | artwork_local_tests | `-` |
| `crates/launcher-ui/src/artwork_lockhook.rs` | 45 | Test-only lock-boundary hook for the artwork fail-record | `FailLockEvent, set_fail_lock_hook_for_test, fire_fail_lock_hook` |
| `crates/launcher-ui/src/artwork_queue.rs` | 174 | Pure pacing/retry policy for keyless artwork fetches. | `RetryKind, label, long_cache_allowed, from_status, backoff_ms` |
| `crates/launcher-ui/src/artwork_queue_tests.rs` | 69 | artwork_queue_tests | `-` |
| `crates/launcher-ui/src/artwork_race_tests.rs` | 178 | Deterministic artwork invalidation race tests at the | `-` |
| `crates/launcher-ui/src/artwork_resolve.rs` | 291 | Unified card-artwork resolution: ONE backend pipeline for | `validated_local_file, ordered_resolver_candidates, thumb_from_local_candidates, artwork_from_remote_candidate, cached_derivative` |
| `crates/launcher-ui/src/artwork_resolve_tests.rs` | 244 | artwork_resolve_tests | `-` |
| `crates/launcher-ui/src/artwork_sgdb.rs` | 65 | Pure SteamGridDB artwork helpers (grid ranking + strict title identity). | `select_grid_url, strict_title_key, unique_strict_match_id` |
| `crates/launcher-ui/src/artwork_thumb.rs` | 276 | Normalized card-artwork derivatives with strict resource limits. | `set_read_hook_for_test, ensure_card_thumbnail` |
| `crates/launcher-ui/src/artwork_thumb_cache.rs` | 107 | On-disk derivative cache helpers: bounded source reads, exact | `thumb_base, read_source_bounded, existing_thumbnail, write_atomic` |
| `crates/launcher-ui/src/artwork_thumb_safety_tests.rs` | 241 | Adversarial image-safety tests for the thumbnail pipeline: | `-` |
| `crates/launcher-ui/src/artwork_thumb_tests.rs` | 232 | artwork_thumb_tests | `-` |
| `crates/launcher-ui/src/audio.rs` | 280 | audio | `EffectiveAudio, audio_audible, effective_audio, apply_settings_mix, play_embedded_sound` |
| `crates/launcher-ui/src/audio_assets.rs` | 273 | Bundled Sound Pack V2 assets: event resolution and embedded WAV bytes. | `SoundCategory, resolve_packaged_sound, embedded_sound` |
| `crates/launcher-ui/src/audio_queue.rs` | 45 | Audio worker queue initialization (BUG-096): bounded ready wait | `audio_sender` |
| `crates/launcher-ui/src/audio_worker.rs` | 299 | Central rodio worker: one-shot queue plus named seamless loops whose | `DoneSender, AudioMessage, MixState, fade_multiplier, effective_volume` |
| `crates/launcher-ui/src/auto_update.rs` | 244 | Conservative auto-update: check-only by default behind `auto_update_check` | `AutoUpdateSettings, settings_path, load_settings, UpdateFetcher, HttpsFetcher` |
| `crates/launcher-ui/src/auto_update_tests.rs` | 198 | auto_update_tests | `-` |
| `crates/launcher-ui/src/auto_update_verify.rs` | 132 | Pure verification helpers for conservative auto-update: canonical manifest | `ManifestBody, canonical_bytes, parse_version, verify_manifest_bytes, verify_installer_sha256` |
| `crates/launcher-ui/src/command_manifest.rs` | 100 | Canonical Tauri custom-command list (BUG-104, backend enforcement). | `allow_permission` |
| `crates/launcher-ui/src/command_manifest_tests.rs` | 237 | BUG-104 regression tests: the Tauri backend ACL â€” not the | `-` |
| `crates/launcher-ui/src/features.rs` | 239 | features | `FeaturesConfig, resolve_data_dir, default_path, lock_core_flags, load_from` |
| `crates/launcher-ui/src/first_seen.rs` | 179 | First-seen registry for Cards View sorting. | `merge_first_seen, get_first_seen, record_first_seen` |
| `crates/launcher-ui/src/guard_commands.rs` | 189 | guard_commands | `guard_status, guard_dry_run, guard_metrics, guard_stop, guard_start` |
| `crates/launcher-ui/src/guard_probe.rs` | 73 | Read-only probe of the optional RadialGuard Windows service. Local | `is_running_state, guard_service_running` |
| `crates/launcher-ui/src/icon_commands.rs` | 260 | icon_commands | `get_game_icon` |
| `crates/launcher-ui/src/json_store.rs` | 235 | Unified crash-safe JSON persistence for launcher data files (BUG-090). | `write_atomic, store_json_value, update_json_object` |
| `crates/launcher-ui/src/json_store_tests.rs` | 85 | json_store_tests | `-` |
| `crates/launcher-ui/src/launch_helpers.rs` | 101 | Post-launch safe helper for the Game Guard `GameStarted` notification. | `LaunchAutoRunPlan, plan_launch_auto_run, GuardGameStarted, guard_exe_basename, run_post_launch_helpers` |
| `crates/launcher-ui/src/launch_helpers_tests.rs` | 129 | launch_helpers_tests | `-` |
| `crates/launcher-ui/src/launch_target.rs` | 159 | Backend validation of launch-target shapes (BUG-087/088/104). | `is_shell_target, validate_shell_target, validate_file_target, explorer_exe_path` |
| `crates/launcher-ui/src/launcher_settings.rs` | 169 | launcher_settings | `LauncherSettings, normalize_display_mode, sounds_audible, category_volume, load` |
| `crates/launcher-ui/src/launcher_settings_tests.rs` | 131 | launcher_settings_tests | `-` |
| `crates/launcher-ui/src/legacy_theme.rs` | 165 | legacy_theme | `LegacyUiTheme, load, sound_path, sound_path_with_root, groups_root` |
| `crates/launcher-ui/src/library_commands.rs` | 298 | library_commands | `trusted_launch, discover_games, get_cached_games, game_visible, discover_games_sync` |
| `crates/launcher-ui/src/library_history.rs` | 118 | library_history | `record_launch_history, record_group_launch, update_group_launch_log` |
| `crates/launcher-ui/src/library_launch.rs` | 275 | library_launch | `launch_game_sync, open_game_location_sync, get_imported_playtime_sync, get_local_game_art_sync, find_executable` |
| `crates/launcher-ui/src/library_tests.rs` | 203 | library_tests | `-` |
| `crates/launcher-ui/src/library_wheel.rs` | 248 | library_wheel | `is_shell_target, load_startup_wheel_sync, load_sub_wheel_sync, load_wheel_value, load_group_file` |
| `crates/launcher-ui/src/library_wheel_helpers.rs` | 229 | library_wheel_helpers | `franchise_item_value, load_folder_wheel, manual_item, group_value, manual_id` |
| `crates/launcher-ui/src/lower_ping_commands.rs` | 240 | Transaction-safe Lower the Ping! toggle command. | `LowerPingState, set_lower_ping_enabled_sync, set_lower_ping_enabled` |
| `crates/launcher-ui/src/lower_ping_commands_file_tests.rs` | 189 | lower_ping_commands_file_tests | `-` |
| `crates/launcher-ui/src/lower_ping_commands_tests.rs` | 245 | lower_ping_commands_tests | `-` |
| `crates/launcher-ui/src/lower_ping_concurrency_tests.rs` | 241 | lower_ping_concurrency_tests | `-` |
| `crates/launcher-ui/src/lower_ping_consent.rs` | 214 | Per-game anti-cheat consent policy. Games matching the shipped | `ProviderWarning, GameConsentStatus, game_key, game_status_in, set_game_consent_in` |
| `crates/launcher-ui/src/lower_ping_consent_commands.rs` | 113 | Validated Tauri commands for honest Local Anti-Spike status and per-game | `local_status_sync, lower_ping_local_status, lower_ping_anti_cheat_status, lower_ping_set_game_consent` |
| `crates/launcher-ui/src/lower_ping_consent_store.rs` | 124 | Persistence for per-game anti-cheat consents. The legacy filename | `GameConsent, ConsentFile, consent_path, validate_consent_file, load_consent_from` |
| `crates/launcher-ui/src/lower_ping_consent_store_tests.rs` | 105 | lower_ping_consent_store_tests | `-` |
| `crates/launcher-ui/src/lower_ping_consent_tests.rs` | 110 | lower_ping_consent_tests | `-` |
| `crates/launcher-ui/src/lower_ping_cross_process_child.rs` | 282 | Child-process worker for the cross-process transaction tests. | `-` |
| `crates/launcher-ui/src/lower_ping_cross_process_fixtures.rs` | 156 | Shared fixtures for the cross-process tests: isolated temp data | `test_root, setup, seed_stores, read_json, cleanup` |
| `crates/launcher-ui/src/lower_ping_cross_process_harness.rs` | 229 | Child-process harness: spawns the current test binary in child-worker | `Child, send, send_go, expect_line, result` |
| `crates/launcher-ui/src/lower_ping_cross_process_lock_tests.rs` | 169 | Cross-process lock tests G-I: separate data directories, | `-` |
| `crates/launcher-ui/src/lower_ping_cross_process_race_tests.rs` | 189 | Cross-process race tests A-E: concurrent Lower Ping ON/OFF, unrelated | `-` |
| `crates/launcher-ui/src/lower_ping_cross_process_rollback_tests.rs` | 205 | Cross-process rollback and 3-process tests D-E: fault-injected ON | `-` |
| `crates/launcher-ui/src/lower_ping_cross_process_termination_tests.rs` | 163 | Cross-process termination/timeout test F: process termination | `-` |
| `crates/launcher-ui/src/lower_ping_cross_process_tests.rs` | 35 | Genuine separate-OS-process tests for the settings/features | `-` |
| `crates/launcher-ui/src/lower_ping_file_concurrency_tests.rs` | 228 | lower_ping_file_concurrency_tests | `-` |
| `crates/launcher-ui/src/main.rs` | 201 | main | `-` |
| `crates/launcher-ui/src/media_commands.rs` | 101 | media_commands | `media_credentials, SteamSearchHit, MediaSearchHit, get_cached_media, search_steam_matches` |
| `crates/launcher-ui/src/media_credentials.rs` | 204 | media_credentials | `clear_legacy_keys, load_media_credentials` |
| `crates/launcher-ui/src/media_dpapi.rs` | 142 | media_dpapi | `protect_dpapi, unprotect_dpapi` |
| `crates/launcher-ui/src/media_health.rs` | 112 | Read-only media health summary (`--media-health`): counts cached artwork, | `health_json_in, health_json` |
| `crates/launcher-ui/src/media_health_tests.rs` | 64 | media_health_tests | `-` |
| `crates/launcher-ui/src/media_legacy_keys.rs` | 99 | Read-only parser for the legacy plaintext `keys.json` credential file. | `LegacyKeys, parse_legacy_keys` |
| `crates/launcher-ui/src/media_online.rs` | 156 | Online media service configuration, per-install id and status commands. | `resolve_worker_url, load_online_config_readonly_in, load_online_config_in, load_online_config, reset_install_id_in` |
| `crates/launcher-ui/src/media_online_tests.rs` | 98 | media_online_tests | `-` |
| `crates/launcher-ui/src/media_override.rs` | 91 | Fix Match persistence + positive-artwork-association | `persist_override` |
| `crates/launcher-ui/src/media_resolve.rs` | 240 | media_resolve | `set_media_credentials_sync, save_game_override_sync, resolve_card_media_sync, resolve_media_for_game, create_media_resolver` |
| `crates/launcher-ui/src/media_resolve_tests.rs` | 278 | Credential-save ordering tests (FIX 3): persistence first, | `-` |
| `crates/launcher-ui/src/media_search.rs` | 118 | media_search | `search_steam_matches_sync, search_media_matches_sync` |
| `crates/launcher-ui/src/network_path_commands.rs` | 94 | Read-only Tauri diagnostics for local network adapters. No command | `feature_enabled, run_blocking, status_payload, probe_status, diagnostics_payload` |
| `crates/launcher-ui/src/network_path_commands_tests.rs` | 130 | network_path_commands_tests | `-` |
| `crates/launcher-ui/src/p8_features.rs` | 183 | p8_features | `contrast_safe_accent, filter_games_by_query, ThemeOverride, load_theme_override, ExportBundle` |
| `crates/launcher-ui/src/playtime.rs` | 242 | Background playtime tracker behind `features.playtime_lastplayed`. | `track_launched_game, process_matches_target, merge_playtime_file, merge_playtime_map` |
| `crates/launcher-ui/src/self_test.rs` | 69 | `--self-test`: prints a single JSON document to stdout and exits. It never | `self_test_json` |
| `crates/launcher-ui/src/settings_commands.rs` | 270 | settings_commands | `get_features_sync, set_features_sync, get_features, set_features, get_launcher_settings_sync` |
| `crates/launcher-ui/src/settings_concurrency_tests.rs` | 192 | settings_concurrency_tests | `-` |
| `crates/launcher-ui/src/settings_fields.rs` | 205 | Field-scoped persistence for `LauncherSettings` and `FeaturesConfig`. | `save_fields, save_all, save_lower_ping_enabled, save_fields_to, save_all_to` |
| `crates/launcher-ui/src/settings_tx.rs` | 237 | Shared serialization boundary for `settings.json` and `features.json`. | `SettingsTransactionGuard, was_abandoned, lock_settings_transaction, lock_settings_transaction_at_dir, try_lock_settings_transaction` |
| `crates/launcher-ui/src/shell_cli.rs` | 257 | Early-exit CLI flags mirroring the established CLI surface: | `handle_early_flags` |
| `crates/launcher-ui/src/sound_commands.rs` | 161 | sound_commands | `play_sound, audio_loop_start, audio_loop_stop, audio_loop_fade_stop, audio_loop_speed` |
| `crates/launcher-ui/src/tray_hotkey.rs` | 283 | Optional Win32 tray icon and global hotkey for Tauri launcher UI (N-04). | `init, parse_hotkey` |
| `crates/launcher-ui/src/tray_icon.rs` | 38 | Loads the application icon embedded in `launcher-ui.exe` (resource id | `app_icon` |
| `crates/launcher-ui/src/trusted_launch.rs` | 254 | Launch resolution from a trusted record (BUG-087): the ONLY path | `ResolvedLaunch, find_record, find_record_by_path, same_path, path_within_roots` |
| `crates/launcher-ui/src/trusted_launch_tests.rs` | 287 | BUG-087 (backend binding) regression tests. Resolution is | `-` |
| `crates/launcher-ui/src/trusted_records.rs` | 199 | Backend-owned trusted game records for launch binding (BUG-087). | `TrustedRecord, from_detected, records_from_library_cache, records_from_manual_registry, wheel_records` |
| `crates/launcher-ui/src/ui_commands.rs` | 39 | ui_commands | `window_control, spin_wheel` |
| `crates/launcher-ui/src/voice_commands.rs` | 143 | voice_commands | `start_voice_recognition, stop_voice_recognition` |
| `crates/media/src/api_client_resolver_tests.rs` | 80 | api_client_resolver_tests | `-` |
| `crates/media/src/api_client_support.rs` | 158 | Test-only helpers for the real-Ureq provider integration tests. | `TestUreqTransport, with_timeout, CapturedReq, MockReply, spawn_mock_http` |
| `crates/media/src/api_client_tests.rs` | 265 | api_client_tests | `-` |
| `crates/media/src/artwork_select.rs` | 297 | Per-field best-artwork selection across IGDB, SteamGridDB and Steam. | `is_wide_valid, is_portrait_valid, wide_rank, portrait_rank, select_best_artwork` |
| `crates/media/src/cache.rs` | 239 | cache | `resolve_media_data_dir, MediaPaths, from_env, from_dir, load_media_cache` |
| `crates/media/src/failure_cache.rs` | 299 | failure_cache | `MediaFailureKind, as_str, from_str, ttl_ms, FailureEntry` |
| `crates/media/src/failure_cache_concurrency_tests.rs` | 294 | Deterministic transaction-overlap tests: blocking inside the | `-` |
| `crates/media/src/failure_cache_lock_tests.rs` | 244 | Transaction lock-boundary proofs (FIX 4): production-path | `-` |
| `crates/media/src/failure_cache_tests.rs` | 262 | failure_cache_tests | `-` |
| `crates/media/src/lib.rs` | 92 | lib | `artwork_select, cache, failure_cache, models, online` |
| `crates/media/src/models.rs` | 189 | models | `GameMediaImageCandidate, SteamMediaAlternative, MediaResult, has_image, has_video` |
| `crates/media/src/online.rs` | 182 | Online media service configuration (public Worker URL + install id). | `OnlineMediaConfig, worker_active, normalize_worker_url, valid_install_id, generate_install_id` |
| `crates/media/src/resolved_ids.rs` | 114 | Permanently stored resolved provider ids per game, so later runs call | `ResolvedIdsEntry, ResolvedIds, load, save, get` |
| `crates/media/src/resolver.rs` | 254 | resolver | `MediaResolver, load, on_credentials_changed, resolve` |
| `crates/media/src/resolver_merge.rs` | 115 | Field-wise merge used by the ordered media source pipeline. | `merge_into` |
| `crates/media/src/resolver_online.rs` | 190 | Online media service chain (IGDB first, SteamGridDB art second) plus the | `with_online, with_developer_keys, remember_resolved_ids, resolve_igdb_source, resolve_sgdb_source` |
| `crates/media/src/resolver_run.rs` | 117 | resolver_run | `with_endpoints, on_rescan_game, on_fix_match, run_source` |
| `crates/media/src/Secrets.example.rs` | 3 | Secrets.example | `-` |
| `crates/media/src/Secrets.rs` | 3 | Secrets | `-` |
| `crates/media/src/sources/endpoints.rs` | 47 | / Base URLs for external media providers. | `ProviderEndpoints, for_mock_base` |
| `crates/media/src/sources/igdb.rs` | 221 | igdb | `resolve_igdb, resolve_igdb_with_endpoints, escape_igdb_query` |
| `crates/media/src/sources/igdb_mapper.rs` | 144 | igdb_mapper | `map_igdb_game` |
| `crates/media/src/sources/igdb_state.rs` | 169 | igdb_state | `IgdbClientState, invalidate_token, ensure_token, ensure_token_at, post_with_rate_limit` |
| `crates/media/src/sources/local.rs` | 13 | local | `build_local_fallback` |
| `crates/media/src/sources/mod.rs` | 98 | mod | `endpoints, igdb, local, sgdb, steam` |
| `crates/media/src/sources/sgdb.rs` | 216 | sgdb | `resolve_sgdb, resolve_sgdb_with_endpoints` |
| `crates/media/src/sources/steam.rs` | 293 | steam | `resolve_steam, resolve_steam_with_endpoints` |
| `crates/media/src/sources/wikipedia.rs` | 104 | wikipedia | `resolve_wikipedia, resolve_wikipedia_with_endpoints` |
| `crates/media/src/sources/worker.rs` | 297 | IGDB/SteamGridDB resolution through the media Worker (public URL + install id only). | `resolve_worker_igdb, resolve_worker_sgdb` |
| `crates/media/src/sources/worker_search.rs` | 108 | Fix Match search helpers through the online media service Worker. | `WorkerSearchHit, search_igdb, search_sgdb` |
| `crates/media/src/sources/worker_sgdb_tests.rs` | 111 | worker_sgdb_tests | `-` |
| `crates/media/src/sources/worker_tests.rs` | 237 | worker_tests | `-` |
| `crates/media/src/time.rs` | 160 | time | `Clock, SystemClock, FakeClock, new, advance_ms` |
| `crates/media/src/transport.rs` | 134 | HTTP transport abstraction shared by the media providers. | `HttpResponse, HttpTransport, UreqTransport, map_ureq` |
| `crates/media/src/worker_client.rs` | 290 | Worker HTTP client with short timeouts, jittered exponential backoff, | `WorkerErrorKind, WorkerError, is_skip, failure_kind, CircuitBreaker` |
| `crates/media/src/worker_client_tests.rs` | 250 | worker_client_tests | `-` |
| `crates/media/src/worker_parse.rs` | 238 | Normalization of media Worker JSON into bounded client models. | `WorkerCandidate, schema_ok, bounded_text, numeric_id, valid_igdb_image_id` |
| `crates/media/src/worker_parse_sgdb.rs` | 128 | SteamGridDB Worker payload parsing (host allowlist + bounded candidates). | `allowed_sgdb_url, parse_sgdb_match, parse_sgdb_art` |
| `crates/network-path/src/adapters/mod.rs` | 231 | Read-only Windows adapter discovery and change signatures. | `AdapterAddress, AdapterInfo, AdapterSnapshot, from_adapters, enumerate_adapters` |
| `crates/network-path/src/adapters/windows.rs` | 155 | Windows IP Helper read-only adapter enumeration (`GetAdaptersAddresses`). | `enumerate` |
| `crates/network-path/src/error.rs` | 29 | Structured, secret-free error for read-only adapter diagnostics. | `EngineError, new, Result` |
| `crates/network-path/src/lib.rs` | 8 | Read-only Windows network adapter diagnostics. | `adapters, error` |
| `crates/release-sign/src/main.rs` | 87 | Signs auto-update manifests with Ed25519. The private key is read ONLY | `-` |
