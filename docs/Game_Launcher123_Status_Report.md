# Radial Launcher + Game Guard — تقرير الحالة المحدّث

**المستودع:** `Basem321/Game_Launcher123` (private)
**الـ commit المراجَع:** `d1f0d7e` (HEAD بتاريخ 2026-12-05)، وبيشمل merge فرع `build/all-phases`. المراجعة الأولى كانت على `b93b05b`.
**نوع المراجعة:** قراءة كود ومستندات فقط. لم يتم تشغيل `dotnet build` ولا `cargo build` ولا أي اختبار. أرقام الاختبارات في `docs/BUILD_REPORTS/FINAL.md` (.NET 260 وRust 150) لم أتحقق منها.

**معنى الحالات:**

- **اتصلح:** قرأت الكود الحالي ولقيت الإصلاح (ومعظمه ليه اختبار في الكود).
- **مفتوح:** قرأت الكود الحالي والمشكلة لسه موجودة.
- **غير متحقق:** ما قرأتش الملف بعد التغييرات، أو يحتاج تجربة حية. `[VERIFY]` معناها استنتاج من الكود.

---

## 1) ملخص تنفيذي

- أغلب البنود الحرجة في الـ Guard اتصلحت فعلًا: الـ rollback والـ journal، ونمط الـ pipe في الـ service، وحماية الـ catalog، وعقد الـ PID، وقراءة `library.json`، وأوزان الـ scoring، وحماية الـ agent كوسيط.
- اتبنى `crates/media` و`crates/launcher-ui` (Tauri) وكل الـ providers العشرة في Rust، بعد ما كانوا غايبين. الـ UI المبني بيطابق صورة `New UI UX Rust.png` (التابات وSurprise Me وشريط الاختصارات وFix Match).
- **Regression جديد:** `registry.rs` بقى بيفتح المفتاح فقط ومبقاش بينشئه، فسياسة Delivery Optimization ممكن ما تتطبقش على أجهزة مفيهاش المفتاح (N-01).
- **مشكلة بنيوية جديدة في الـ UI:** كل أوامر Tauri معرّفة `pub fn` عادية، يعني بتشتغل على الـ main thread وفيها عمليات ثقيلة أو شبكة أو pipe بدون timeout (N-02).
- **ناقص من الخطة:** tray وglobal hotkey وauto-update وتتبع playtime في الـ Rust launcher، وواجهة تحكم فعلية في الـ Guard (N-03 إلى N-05).
- **ما اتنفذش حيًا:** `P2-LIVE-01` و`P9-LIVE-01` وVALORANT و`verify-all` بصلاحيات admin، حسب تقاريرك نفسها.

---

## 2) حالة بنود الـ Guard (G وM)

| ID | الموضوع | الحالة | ملاحظة |
|---|---|---|---|
| G-01 | قراءة `library.json` schema 2 | **اتصلح** | `library.rs` بيقرا object وarray قديمة ويتجاهل `.url` غير exe. المتبقي: المطابقة بالمسار الكامل (`install_dirs`) لسه معتمدة على `ExePath` |
| G-02 | مصدر أحداث العمليات | **اتصلح (تصميمًا)، غير متحقق حيًا** | الكود الجديد بدون `Win32_ProcessStartTrace`؛ ETW من الـ service عبر `events_pipe`. `P2-LIVE-01` لسه معلّق. راجع N-06 وN-07 |
| G-03 | الـ scoring | **اتصلح (مع قرار)** | anti-cheat بقى مربوط بالـ candidate، و`graphics_dll` بيتفحص فعلًا، وborderless بيشتغل. راجع N-08 وN-09 |
| G-04 | عقد الـ PID | **اتصلح** | `GameStarted{exe_hint, profile}` بدون pid (والـ IPC بيرفض أي `pid` من العميل)، و`GameStopped` من غير pid، والـ service بيجيب الـ PID بنفسه. فيه watchdog لانقطاع الـ agent (30 ثانية) وسقف جلسة 12 ساعة. الـ C# `GameProcessMonitor`/`GuardPipeClient`: **غير متحقق** |
| G-05 | فشل جزئي يسيب الخدمة Disabled | **اتصلح** | `apply_with_immediate_rollback` مع اختبارين |
| G-06 | سلامة الـ catalog | **اتصلح** | `verify_secure_dir`/`verify_secure_input_files` في بدء الـ service، و`sanitize_catalog` بيحصر الخدمات ومفاتيح الـ registry و`desired_dword` على الـ built-in (`catalog_rejects_registry_policy_with_modified_desired_dword`). المتبقي الحي فقط: التحقق من `SetOwner` في الـ installer عند التنفيذ |
| G-07 | الـ pipe server | **اتصلح** | تم توحيد نمط الـ overlapped accept/I/O في `radial_ipc::pipe_server` وتطبيقه على `pipe_server.rs` و`events_pipe.rs` و`agent_pipe_server.rs` مع `FILE_FLAG_FIRST_PIPE_INSTANCE` للـ instance الأول فقط، و`stop_event`، وretry مع backoff، واختبار تكامل `pipe_server_test.rs` (`cargo test -p radial-ipc`: 10/10) |
| G-08 | الـ journal | **اتصلح** | LIFO في إعادة المحاولة مع اختبار، و`journal.json.bak`، و`force_clear` بيحاول restore أخير ويتطلب elevation، وخدمة اتشالت بقت نجاح، وحالة `RolledBack` المتروكة على الديسك تُحذف عند البدء (`completed_rolled_back_journal_is_removed_on_startup`) |
| G-09 | الـ agent وسيط | **اتصلح** | whitelist (`GameStarted`/`Off`/`Status`/`DryRun`/`GetMetrics`/`AgentHeartbeat`)، وبيفرض الـ profile. أثره الجانبي: راجع N-10 |
| G-10 | timeouts في الـ agent | **اتصلح** | `pipe_client.rs` يستخدم overlapped I/O بـ `CONNECT_TIMEOUT = 2s` و`PIPE_IO_TIMEOUT_MS = 5s` و`WaitNamedPipeW` على `ERROR_PIPE_BUSY`؛ و`detector/runner.rs` يطبّق backoff أسي (`8s..300s`) عند فشل `Activate` (`failed_activation_backs_off_exponentially_and_resets`). وفي الـ UI: راجع N-02 |
| G-11 | الـ telemetry شغالة دايمًا | **اتصلح في الكود، غير متحقق حيًا** | `set_session_active` بيربط الـ telemetry بالجلسة، وتم تحديث `telemetry/session.rs` لحساب `session_baseline` على مدار الجلسة كاملة. فحص الـ idle الحي (`P2-LIVE-01`) لسه معلّق |
| M-01 | `DOMaxUploadBandwidth` | **اتصلح** | اتشال من الـ catalog، والـ config بيفلتر القديم |
| M-02 | `DoSvc` | **اتصلح** | اتشال من الخدمات، وـ`is_policy_only` في الـ actuator |
| M-03 | أثر الـ throttle | **غير متحقق حيًا** | تم إعداد سكربت قياس A/B في `scripts/user/throttle-ab.ps1` وتسجيله في `PENDING_APPROVALS.md` |
| M-04 | الـ protected list | **اتصلح** | فاصل المسار في المقارنة، و`easyanticheat_eos` بيتطابق، و`protected_folders` في `engine/status.rs` تُملأ من مجلد اللعبة النشطة (`process_image_path`) |
| M-05 | اختيار الـ suspend | **اتصلح** | allowlist لمسارات vendors، وجلسة الـ console فقط |
| M-06 | `resume_pid` | **اتصلح** | بيميّز الـ process اللي خلصت من `ACCESS_DENIED` |
| M-07 | نوع قيمة الـ registry | **اتصلح جزئيًا + regression** | بيفحص `REG_DWORD` والحجم. لكن راجع N-01 |
| M-08 | `qos::remove_throttle` | **اتصلح** | الأخطاء بترجع |
| M-09 | `load_profiles`/`load_config` | **اتصلح** | عند فساد `profiles.json` مع غياب `.bak` صالحة يرفض التفعيل برمز `PROFILES_UNREADABLE` ويسجل في `status`؛ مع وجود `profiles.json.bak` يستعيدها مع تحذير؛ وفساد `config.json` يسجل تحذير قصر الـ pipe على `SYSTEM` و`Administrators` (`cargo test -p guard-service`: 55/55) |
| M-10 | sentinel في الـ inheritance | **اتصلح** | `Option<u32>` مع اختبار |
| M-11 | الـ IPC validation | **اتصلح** | `deny_unknown_fields`، رفض `pid`، حدود الطول، رفض الأحرف التحكمية والمسارات، نطاق `kbps` |
| M-12 | Windows Update أثناء التثبيت | **اتصلح** | بيفحص `TiWorker`/`TrustedInstaller`/`MoUsoCoreWorker` ومفاتيح pending reboot. ملاحظة: `RebootPending` بيفضل أيام، فخدمات التحديث ممكن ما تتلمسش طول المدة دي (سلوك آمن، وثّقه) |
| M-13 | الـ log وملفات temp | **اتصلح** | rotation عند 1 MB وملف temp فريد بـ `create_new` |
| M-14 | coalescing في الـ detector | **اتصلح** | `detector/runner.rs` يطبّق `MIN_EVALUATION_INTERVAL = 500ms` مع اختبار `process_event_bursts_are_coalesced_for_at_least_half_a_second` |
| M-15 | `.lock().unwrap()` مع panic=abort | **اتصلح (مراجَع)** | `Request::Status` يقرأ من القرص دون أخذ lock المحرك (`status_response_from_disk`)، والـ locks الداخلية قصيرة ما عدا تنفيذ الـ actuators |
| M-16 | حجم الملفات | **اتصلح** | تم تقسيم جميع ملفات Rust وJS غير المُضمّنة تحت `crates/` لتصبح < 300 سطر، مع إضافة فحص `tools/check-line-limits.ps1` |
| M-17 | مصدر الـ profile | **اتصلح** | الـ agent بيفرض الـ profile |
| M-18 | توثيق الرسائل الإضافية | **غير متحقق** | |

---

## 3) الـ installer والـ uninstaller

| ID | الحالة | ملاحظة |
|---|---|---|
| P-01 (الـ agent auto-start) | **اتصلح** | `install.ps1` يسجّل `RadialGuardAgent` بمسار محاط بعلامتي تنصيص تحت `HKEY_USERS\$userSid\...\Run` و`uninstall.ps1` يزيله |
| P-02 (الـ upgrade والـ agent شغال) | **اتصلح** | `install.ps1` يوقف `guard-agent.exe` عبر `Stop-InstalledAgent` قبل النسخ ويستعيد الخدمة والوكيل عبر `trap` عند أي فشل |
| P-03 (uninstall بدون rollback ناجح) | **اتصلح** | بيوقف الـ agent أولًا، ويرفض لو `off` فشل أو الـ journal موجود (حتى مع `-PurgeData`) |
| P-04 (`allowed_user_sid`) | **اتصلح** | يدعم `-UserSid` أو يستنتج المستخدم التفاعلي عبر `Win32_ComputerSystem` ويضبط `SetOwner` لـ `SYSTEM` (`S-1-5-18`) على `%ProgramData%\RadialGuard` |
| P-05 (hardening للـ service: `sidtype`/`privs`) | **مفتوح (مقترح)** | تم توثيق مقترح `sc sidtype`/`privs` وتحليل أثره على `NtSuspendProcess`/WMI/ETW في `PENDING_APPROVALS.md` |

---

## 4) الـ C#

| ID | الموضوع | الحالة | ملاحظة |
|---|---|---|---|
| C-01 | فقدان ألعاب عند فشل provider | **اتصلح** | `MergePreservingFailedProviderGames` |
| C-02 | `Cancel` ثم `Dispose` على الـ CTS | **اتصلح** | كل scan بيمتلك الـ CTS بتاعه ويعمل `Dispose` في `finally` |
| C-03 | كتابة غير atomic | **اتصلح** | `AtomicFile` للـ cache وللـ settings |
| C-04 | حل Steam IDs بيعطّل الـ scan | **اتصلح** | `ResolveMetadataInBackgroundAsync` بعد نشر النتايج |
| C-05 | watchers مكررة | **اتصلح** | |
| C-06 | قص الاسم عند `" for "` | **اتصلح** (C# وRust) | تم تعديل `strip_known_for_suffix` في `normalizer.rs` لمسح كل مواضع `" for "` مثل C# مع اختبار `Need for Speed for PC` -> `need for speed` |
| C-07 | الترقيم في الـ normalizer | **اتصلح** | الاتنين بيحوّلوا الترقيم لمسافة |
| C-08 | ثلاث نسخ من منطق helper exe | **اتصلح جزئيًا** | `SteamProvider` و`FolderScanProvider` موحدان على `ExecutableClassifier.SelectPrimaryExecutable`، و`BattleNet`/`EA`/`Xbox` يستخدمون `Config.IsHelperExecutable` (دالة واحدة مركزية) |
| C-09 | `GuardPipeClient` بدون timeout/log | **اتصلح** | `GuardPipeClient.cs` يستخدم `Connect(500ms)` و`ReadTimeout/WriteTimeout = 2000ms` و`Trace.TraceWarning` ويرسل `{v:1, type:"GameStarted", exe_hint, profile}` بدون `pid` |
| C-10 | `ExePath = exes[0]` في Steam | **اتصلح** (C# وRust) | `ExecutableClassifier` / `primary_game_exe` مع اختبار |
| C-11 | `BattleNetProvider` (fuzzy match، `product.db`، مجلدات `Battle.net.<ver>`) | **اتصلح** | يستخدم `assets/data/battlenet_products.json` و`Config.IsHelperExecutable` ومعالجة أخطاء محدودة |
| C-12 | `XboxProvider` (PFN، `UniqueId`، `catch {}`) | **اتصلح** | يستخرج `MainPackageFamilyName` من `MicrosoftGame.Config` ويبني `UniqueId` مستقرًا |
| C-13 | أسماء شخصية في `ExcludedShortcutNames` | **اتصلح** | تم نقل القائمة إلى `assets/data/name_filters.json` و`FolderScanProvider.cs` يقرؤها ديناميكيًا |
| C-14 | `.url`: `ExePath` = `IconFile` | **مفتوح (توثيق)** | |
| C-15 | `CompositionRoot` (`--version`، `Usage`، flags الـ mascot) | **اتصلح** | يدعم `--version`/`-v` و`Usage` وجميع flags الـ mascot (`--mascot-hidden-test` إلخ) |
| C-16 | DPAPI يفشل مفتوحًا | **اتصلح في الأغلب** | `AppSettings` بيعالج `CryptographicException`. **غير متحقق:** سلوك `ProtectString` نفسه (ملف partial تاني) |
| C-17 | `Load`/`Save` في الـ settings | **اتصلح** | نسخة احتياطية للتالف، وكتابة atomic، وهجرة `keys.json`، وقبول `http/https` فقط للـ proxy |
| C-18 | المفاتيح الافتراضية | **جزئي** | `Secrets.cs` untracked و`.gitignore` بيستثنيه. `BLOCKED-SECRETS` في تقاريرك: **تدوير المفاتيح عليك**. وأي exe بيتوزع بيحمل المفاتيح (الحل: الـ proxy). ما قريتش أي قيمة |
| C-19 | `IgdbMediaService` (C#) | **اتصلح** | يستخدم `HttpStatusCode` و`res.Dispose()` عند `429` ويجدد التوكن عند `401` ويهرب `\` و`"` ويقبل `HttpClient` محقونًا |

---

## 5) الـ Rust port (R)

| ID | الموضوع | الحالة | ملاحظة |
|---|---|---|---|
| R-01 | الـ providers | **اتصلح** | عشرة providers، وتمت إضافة `scan_service.rs` (timeouts لكل provider، وcancellation، ودمج الكاش القديم عند الفشل، وحفظ atomic لـ `library.json` v2) مع اختبار `timed_out_provider_preserves_cached_games_and_atomic_cache_round_trips` |
| R-02 | Unicode lowercasing في `dedup.rs` | **اتصلح** | يستخدم `to_lowercase()` مع اختبار `dedup_uses_unicode_case_folding_for_executable_paths` |
| R-03 | Desktop/Documents المعاد توجيهها لـ OneDrive | **اتصلح** | `folder_scan.rs` يستخدم `SHGetKnownFolderPath` لـ `FOLDERID_Desktop` و`FOLDERID_Documents` بجانب `USERPROFILE` |
| R-04 | log "possible duplicate" | **اتصلح** | `dedup::merge_and_dedup_with_diagnostics` مع اختبار `dedup_returns_duplicate_diagnostics_for_review` |
| R-05 | تطابق الـ normalizer | **اتصلح** | متطابق مع C# بما فيها `" for "` المتعددة (`normalizer_handles_multiple_for_clauses_matching_csharp`) |
| R-06 | `LauncherSettings` يحافظ على الحقول المجهولة | **اتصلح** | `#[serde(flatten)]` مع اختبار `launcher_settings_round_trip_unknown_fields_without_overwriting_them` |
| R-07 | `registry.rs` (النوع و`REG_EXPAND_SZ`) | **اتصلح** | يفحص `REG_SZ`/`REG_EXPAND_SZ` ويوسّع `REG_EXPAND_SZ` مع اختبار `registry_enumeration_retries_larger_buffers_and_stops_only_at_end_or_error` |
| R-08 | parity العجلة (hit-test وspin) | **اتصلح** | `wheel_fixture_matches_rust` في `radial-core` |
| R-09 | خريطة Battle.net الثابتة | **اتصلح** | منقولة إلى `assets/data/battlenet_products.json` مع اختبار `battlenet_data_matches_csharp_product_table` |
| R-10 | الـ `media` crate | **اتصلح** | المصادر الستة والـ cache وDPAPI موجودة، وتم إصلاح `igdb.rs` (أفضل score، جمع كل الـ genres، تهريب `\`، وتجديد token عند `401`) مع اختبار `igdb_selects_best_score_joins_genres_escapes_backslash_and_refreshes_401` |

---

## 6) بنود جديدة (N)

- **N-01 — Regression في `guard-service/src/actuators/registry.rs`:** **اتصلح** (التفاصيل: `RegCreateKeyExW` مع `KEY_WOW64_64KEY` وACL افتراضي عند غياب المفتاح، وتسجيل `key_created` في `JournalChange::Registry` مع `#[serde(default)]`، وحذف المفتاح عند الـ rollback فقط إذا كان فاضي تمامًا. الاختبارات: `cargo test -p radial-core -p guard-service` — `legacy_registry_journal_without_key_created_deserializes_as_false` و`missing_key_is_created_on_write_and_deleted_on_rollback_only_when_empty`؛ والفحص الحي على `HKLM` معلّق في `scripts/elevated/verify-registry-key-create.ps1` و`PENDING_APPROVALS.md`).
- **N-02 — أوامر Tauri على الـ main thread:** **اتصلح** (في Tauri 2 الأوامر المتزامنة `pub fn` تشتغل على الـ main thread؛ تم تحويل جميع أوامر الـ I/O والشبكة والـ pipe والصوت والصوتيات في `guard_commands.rs` و`library_commands.rs` و`media_commands.rs` و`settings_commands.rs` و`icon_commands.rs` و`sound_commands.rs` و`voice_commands.rs` إلى `async fn` مع `tauri::async_runtime::spawn_blocking`، وإضافة timeout 2s وretry لـ `ERROR_PIPE_BUSY` في `agent_bridge.rs`، وإرسال `GameStarted` في خلفية `launch_game`. الاختبارات: `cargo test -p launcher-ui` 15/15 بما فيها `missing_agent_pipe_fails_promptly` و`stalled_agent_pipe_times_out_within_budget`).
- **N-03 — الـ Guard UI للقراءة فقط:** **اتصلح خلف flag** (`features.guard_controls = false` افتراضيًا؛ عند التفعيل يعرض حالة الـ Guard المهيكلة واختيار الـ profile عبر `guard.json` وزر إيقاف الجلسة `guard_stop` وقوائم Dry-Run وجدول Telemetry مع `diagnosis` و`suggestion`، بدون توسيع الـ whitelist لـ `Recover`/`RecoverForceClear`).
- **N-04 — ناقص من الخطة (M7):** **اتصلح جزئيًا (tray/hotkey خلف flags، وauto-update موثّق فقط)** (تمت إضافة `tray_hotkey.rs` خلف `tray_single_instance`/`hotkey_search` مع قائمة tray وإيقاف Guard نظيف عند الخروج وglobal hotkey قابل للضبط عبر `global_hotkey` واختبار `parses_configurable_global_hotkey_strings`؛ ووثيقة تصميم الـ auto-update في `docs/AUTO_UPDATE_DESIGN.md` وسُجّل القرار في `PENDING_APPROVALS.md`).
- **N-05 — تتبع playtime في الـ Rust launcher:** **اتصلح خلف flag** (تمت إضافة `playtime.rs` خلف `features.playtime_lastplayed = false` لمراقبة العملية بالاسم والمسار بدون تسريب handles عبر `OwnedHandle`، والدمج في `Documents\Game Groups\_playtime.json` بنفس schema الـ C#، مع اختباري `merges_playtime_without_overwriting_existing_csharp_entries` و`process_matching_requires_matching_path_when_target_path_is_known`).
- **N-06 — `events_pipe.rs`:** **اتصلح** (تم تحويله إلى `radial_ipc::pipe_server::run_overlapped_accept_loop` متعدد الـ instances مع `stop_event` وretry بـ backoff و`OverlappedPipeStream` لمنع تعليق المشترك البطيء، وإعادة محاولة ETW مع backoff وتسجيل الخطأ في `Response::Status.warnings`، وتوثيق حدود الخصوصية مع `allowed_user_sid` + `verify_client_exe`).
- **N-07 — مسار الصورة في أحداث ETW:** **اتصلح** (تمت إضافة `nt_path.rs` لتحويل مسارات NT `\Device\HarddiskVolumeN\...` إلى Win32 عبر `QueryDosDeviceW` وتطبيقها في `KnownGames::is_discovered_exe` و`detector/scoring.rs` مع اختبار `converts_nt_harddisk_volume_paths_to_win32_drive_paths`؛ ملاحظة: `start_time` في الحدث يبقى `raw_timestamp` للمطابقة الداخلية مع `ProcessStopped`).
- **N-08 — الـ library لوحدها كفاية للتفعيل:** **اتصلح (افتراضي آمن + قرار معلّق للمالك)** (تم خفض وزن `in_discovered_library` إلى `+3` وإضافة `activation_threshold` قابل للضبط في `guard.json` بافتراضي `4` أي إشارتين على الأقل، مع تسجيل السؤال في `PENDING_APPROVALS.md`).
- **N-09 — فحص الـ graphics DLL:** **اتصلح (افتراضي آمن + قرار معلّق للمالك)** (تم قفل `CreateToolhelp32Snapshot(TH32CS_SNAPMODULE)` افتراضيًا خلف `check_graphics_dll = false` في `guard.json` حتى لا تُفتح لقطات module على عمليات ألعاب محمية بـ anti-cheat، وسُجّل القرار في `PENDING_APPROVALS.md`).
- **N-10 — مسار `AddUserProtected`/`AddUserThrottle`:** **معلّق بقرار للمالك (الافتراضي الآمن: CLI فقط)** (تم تسجيل السؤال في `PENDING_APPROVALS.md` وبقيت الأوامر محجوبة في `agent_pipe_server.rs`).
- **N-11 — حجم الملفات (قاعدة 300 سطر):** **اتصلح** (تم تقسيم `app.js` إلى ES modules تحت `ui/modules/`، و`library_commands.rs` و`media_commands.rs` و`pipe_server.rs` و`session.rs` و`library.rs` و`process.rs` و`ipc/lib.rs` و`scoring.rs` و`engine/tests.rs` و`igdb.rs` و`scorer.rs` و`tray.rs` و`models.rs` و`protected.rs` و`agent_bridge.rs`؛ وفحص `tools/check-line-limits.ps1` يؤكد `0` ملفات >= 300 سطر).
- **N-12 — أذونات الـ pipes:** **اتصلح** (SDDL الثلاثة pipes تستخدم الآن قناع الصلاحيات الصريح `0x00120183` = `FILE_READ_DATA|FILE_WRITE_DATA|FILE_READ_ATTRIBUTES|FILE_WRITE_ATTRIBUTES|READ_CONTROL|SYNCHRONIZE` بدون `FILE_APPEND_DATA`/`WRITE_DAC`/`WRITE_OWNER`/`GA`، مع تحديث العملاء لاستخدام `open_pipe_client`، واختبار `sddl_grants_explicit_rw_without_append_or_dac_and_blocks_extra_user_instances` في `radial-ipc`).
- **N-13 — `launch_game`:** **اتصلح** (يستنتج `exe_hint` من `exe_path` أو `launch_target` أو `ExePath` في المكتبة المكتشفة، ويقرأ الـ profile من `guard.json` بدل القيمة الثابتة، ويرسل `GameStarted` في background thread بدون تعطيل الـ UI).
- **N-14 — الـ Guard والأجهزة:** **اتصلح** (تم قصر `RADIAL_GUARD_DATA_DIR` في `guard-service/src/paths.rs` على `#[cfg(any(debug_assertions, test))]` بحيث يستخدم الـ release `%ProgramData%\RadialGuard` دائمًا).
- **N-15 — نظافة الـ repo:** **اتصلح** (تم نقل `Game_Launcher123_Review_Report.md` و`Game_Launcher123_Status_Report.md` إلى `docs/` و`New UI UX Rust.png` و`Old UI UX C#.jpeg` إلى `docs/design/` عبر `git mv`، والتحقق من خلو `docs/BUILD_REPORTS/*.csv` و`P0_live_state.txt` من مسارات شخصية `C:\Users\` أو أسماء المستخدم عبر `Select-String` (0 نتائج)، والتحقق من `git log` أنه لا يحتوي `Secrets.cs`/`Secrets.rs`/`.env`/`keys.json` في التعديلات، وتحديث `.gitignore` و`AGENTS.md` و`docs/CODEMAP.md` و`README.md`).
- **N-16 — `search_steam_matches`:** **متحقق (أمر خلفي متوافق للخلفية)** (`search_steam_matches` مسجّل في `crates/launcher-ui/src/main.rs` كـ `async fn` ويغلف `search_steam_matches_sync` المستخدمة داخليًا في `search_media_matches_sync`، بينما واجهة JS تستدعي `search_media_matches`؛ الإبقاء عليه لا يسبب خطأً ويحفظ التوافق الخلفي).
- **N-17 — الـ UX:** **معلّق بقرار للمالك** (سُجّل في `docs/BUILD_REPORTS/PENDING_APPROVALS.md` قرار مقارنة سلوك عجلة الـ Collections والـ sub-wheel/paging بين واجهة Rust وواجهة C#).

### 6.1) Adaptive Bandwidth Guard (A-01 … A-10)

- **A-01 — محرك adaptive داخل الـ service:** **اتصلح** (جلسة adaptive تبدأ/تنتهي مع جلسة الـ Guard، تعمل من watchdog كل 5 ثوانٍ عبر `engine.adaptive_tick()`، وكل قرار/تنفيذ داخل `guard-service`؛ `crates/guard-service/src/adaptive/` و`engine/adaptive_engine.rs` و`engine/adaptive_actuate.rs`). الاختبارات: `adaptive::integration_tests::simulated_session_restores_innocent_keeps_guilty_and_empties_the_journal` و`engine::session::apply_failure_tests::*`.
- **A-02 — الإشارات:** **اتصلح (ومتحقق حيًا 2026-12-08 في A-LIVE-06)** (RTT للـ gateway/internet/game كل ثانية مع median آخر 5، وETW 3s/10s tx/rx مع UDPv4/v6، وprobes للـ tunnel/route/DNS/AC/service/session، وتقرير `SessionContext` من `guard-agent` داخل جلسة المستخدم للـ audio/foreground لأن service في session 0 لا يراها؛ مقياس غير موثوق = لا إجراء). الاختبارات: `adaptive::signals::tests::*` و`adaptive::baseline::tests::*` و`radial_ipc::session_context::tests::*`. التحقق الحي: `audio` بلّغ عن PID ‏1328 (32 سطرًا) و`foreground` عن PID ‏15716 (28 سطرًا)، واللودر لم يتلقَّ أي قرار في السيناريوهين.
- **A-03 — الاستثناءات:** **اتصلح (ومتحقق حيًا 2026-12-08 في A-LIVE-06)** (`ProtectedList` أولًا، ثم VPN/tunnel/audio/foreground/services/other-session/security/unverifiable، مع استخدام تقرير agent الطازج فقط خلال 5s ومن الـ console session النشطة؛ المتصفح لا يُعلّق إلا بـ `network.mojom.NetworkService`). الاختبارات: `adaptive::exclusions_tests::*` و`session_feed::tests::*` وproperty test `adaptive::candidates::tests::deny_vpn_and_game_processes_never_surface_as_candidates`. التحقق الحي: كل الإجراءات في السيناريوهين استهدفت `chrome.exe` فقط، ولم يتلقَّ أي من اللودرين (`audio-load.exe` / `fg-load.exe`) قرارًا.
- **A-04 — اللانشر TCP فقط:** **اتصلح** (`Permission.tcp_only`، `Candidate.tcp_only`، `AdaptiveCommand::Throttle{tcp_only}`، و`IPProtocolMatchCondition=1` في NetQoS؛ لا تعليق للانشر وUDP اللعبة لا يُلمس). الاختبارات: `adaptive::flows::tests::game_is_separated_and_launcher_is_tcp_only` و`adaptive::controller_tests::launcher_gets_tcp_only_throttle_and_is_never_suspended`.
- **A-05 — الـ journal والـ rollback:** **اتصلح** (`TuningRegistry`/`CoreParking` مع `action_id`، `#[serde(default)]` للتوافق القديم، journal قبل أي mutation، rollback LIFO، رجوع فوري عند فشل التطبيق). الاختبارات: `radial_core::guard::journal::tests::*` و`adaptive::integration_tests::*`.
- **A-06 — بوابة القياس:** **اتصلح (معطّلة افتراضيًا)** (DSCP 46/8 و`TcpAckFrequency=1` و`CPMINCORES=100` على AC فقط بعد ≥3 تشغيلات عشوائية و≥10% تحسّن p95 في `tuning_gate.json`؛ ملف تالف = كل التحسينات معطلة). الاختبارات: `adaptive::tuning::tests::*` و`adaptive::experiment::tests::*`. القياس الحي معلّق في `PENDING_APPROVALS.md` و`ADAPTIVE_CALIBRATION.md`؛ لا يوجد ادعاء تحسّن بأرقام.
- **A-07 — IPC والـ agent:** **اتصلح** (`ProtectApp{exe}` و`RestoreOffender{id}` فقط، تحقق طول/أحرف/رفض PID، وwhitelist الـ agent بالظبط). الاختبارات: `radial_ipc::wire_tests::*` و`guard_agent::agent_pipe_server::tests::agent_relays_only_user_facing_requests`.
- **A-08 — واجهة الـ Guard:** **اتصلح خلف `features.guard_controls`** (أوامر `guard_restore_offender`/`guard_protect_app` مع رفض عند تعطيل الـ flag؛ عرض الإجراءات النشطة وRTT والـ baseline والسبب الخارجي والتحسينات المقيّدة وإشعار أول تعليق في `guard-panel.js`). الاختبارات: `launcher_ui::guard_commands::tests::adaptive_controls_require_the_feature_flag`.
- **A-09 — سكربتات المعايرة:** **جاهزة، لم تُشغّل** (`adaptive-rtt.ps1`، `adaptive-load.ps1`، `adaptive-calibrate.ps1`، `adaptive-tuning-ab.ps1`، و`scripts/admin/calibrate-tuning.ps1`). لا admin/live/anti-cheat تم تشغيله؛ كل ذلك مسجّل في `PENDING_APPROVALS.md` والنتائج ستُكتب في `ADAPTIVE_CALIBRATION.md`.
- **A-10 — حد 300 سطر:** **اتصلح** (تقسيم `cleaner.rs` و`candidate.rs` و`folder_scan.rs` و`resolver.rs` و`media_pipeline_test.rs` و`mutation.rs` و`spin_sequence_tests.rs` و`exclusions.rs`؛ `tools/check-line-limits.ps1` يرجع PASS).


---

## 7) اللي اتقرا في الجولة دي والجولات السابقة

**Rust:** `core/guard/{protected,policy,catalog,profile,journal}.rs`، `core/wheel.rs`، `core/models.rs`، `core/naming/normalizer.rs`، `ipc/{lib,events,pipe_server,pipe_stream}.rs`، `guard-service/{main,config,paths,paths/security,pipe_server,events_pipe,event_hub}.rs`، `engine/{session,recovery,rollback,rollback_triggers,status}.rs`، `actuators/{process,registry,qos}.rs` و`actuators/services/{mod,mutation,config}.rs`، `kernel_process/{lifecycle,payload,session}.rs`، `telemetry/session.rs`، `guard-agent/{main,library,scorer,nt_path,pipe_client,agent_pipe_server}.rs` و`tray/*` و`detector/{events,runner,scoring}.rs`، `guard-cli/src/main.rs`، `discovery/{lib,dedup,registry,scan_service}.rs` و`providers/{mod,steam,folder_scan}.rs`، `media/sources/igdb.rs`، `launcher-ui/src/{main,features,agent_bridge,guard_commands,library_commands,media_commands,settings_commands,icon_commands,sound_commands,voice_commands,playtime,tray_hotkey}.rs`، `launcher-ui/ui/{index.html,app.js,hero_adapter.js,modules/*.js}`.

**C#:** `GameDiscoveryService`، `CompositionRoot`، `AppSettings`، `NameNormalizer`، `SteamProvider`، `XboxProvider`، `BattleNetProvider`، `FolderScanProvider` و`.Shortcuts`، `GameProcessMonitor`، `ProcessLauncher`، `GuardPipeClient`، `PlaytimeTracker`، `IgdbMediaService`، `DetectedGame`.

**Installer/Docs/Tools:** `installer/install.ps1`، `installer/uninstall.ps1`، `.gitignore`، `AGENTS.md`، `README.md`، `RADIAL_GUARD_MASTER_PLAN.md`، `FINAL_PLAN.md`، `docs/{ARCHITECTURE,GUARD_DESIGN,AUTO_UPDATE_DESIGN,CODEMAP}.md`، `docs/BUILD_REPORTS/{FINAL,C6,LIVE_CHECKLIST,PENDING_APPROVALS}.md`، `tools/{gen-codemap.ps1,check-line-limits.ps1}`.

## 8) اللي لسه ما اتقراش

- لا توجد ملفات حرجة متبقية بدون فحص في نطاق حزم العمل (WP-1..WP-11). ما لم يُنفّذ هو الفحوص الحية التي تتطلب صلاحيات Administrator أو تشغيل ألعاب فعلية (انظر القسم 10).

## 9) نتيجة التحقق

### قبل التعديل (Baseline)
- `dotnet build -c Release`: نجح (`0 Warning(s)`, `0 Error(s)`).
- `dotnet test -c Release --no-build`: نجح (`260 passed, 0 failed, 0 skipped, Total: 260`).
- `cargo fmt --all -- --check`: فشل (`exit 1` — فروقات تنسيق موجودة مسبقًا في الـ workspace).
- `cargo clippy --workspace --all-targets -- -D warnings`: نجح (`exit 0`, `0` تحذيرات).
- `cargo test --workspace`: نجح (`150 passed, 0 failed, 0 ignored`: `guard-agent` 20، `guard-cli` 1، `guard-service` 49، `launcher-ui` 13، `radial-core` 40، `radial-discovery` 15، `radial-ipc` 8، `radial-media` 4).

### بعد التعديل (Final Verification)
- `powershell -ExecutionPolicy Bypass -File .\tools\gen-codemap.ps1`: نجح (`Generated CODEMAP with 115 C# and 185 Rust files`).
- `powershell -ExecutionPolicy Bypass -File .\tools\check-line-limits.ps1`: نجح (`PASS: All Rust and non-vendored JS files under crates/ are <= 299 lines`).
- `dotnet build -c Release`: نجح (`0 Warning(s)`, `0 Error(s)`).
- `dotnet test -c Release --no-build`: نجح (`260 passed, 0 failed, 0 skipped, Total: 260`).
- `cargo clippy --workspace --all-targets -- -D warnings`: نجح (`exit 0`, `0` تحذيرات).
- `cargo test --workspace --release`: نجح (`269 passed, 0 failed, 0 ignored`: `guard-agent` 28، `guard-cli` 1، `guard-service` 135، `launcher-ui` 20، `radial-core` 43، `radial-discovery` 16، `radial-ipc` 21، `radial-media` 5).
- `cargo fmt --all -- --check`: نجح (`exit 0` بعد `cargo fmt --all`، صفر فروقات).

## 10) الفحوص الحية — الحالة الحقيقية (آخر مزامنة 2026-12-09)

> نتائج `A-LIVE-01/02/03/05/06` في `ADAPTIVE_CALIBRATION.md` و`PENDING_APPROVALS.md`.
> في 2026-12-09 نُفذت الفحوص التالية: `P2-LIVE-01` و`P9-LIVE-01` و`N-01` (Admin)،
> و`P9-LIVE-02` (idle) وpipe squatting (بدون Admin). الملخص الموحد:
> `docs/BUILD_REPORTS/LIVE_VERIFICATION_20261209.md`.

| # | البند | الحالة | المطلوب |
|---|---|---|---|
| 1 | `P2-LIVE-01` — idle telemetry 120s | **PASS 2026-12-09**: 0 ICMP probes / 120s | — |
| 2 | `P9-LIVE-01` — install + ETW + uninstall lock | **PASS 2026-12-09**: service Running، ETW idle=False، uninstall رفض locked journal، agent restored | — |
| 3 | `N-01` — HKLM registry create/rollback | **PASS 2026-12-09**: create/write/keep/delete + rollback | — |
| 4 | `P9-LIVE-02` — A/B ping + memory أثناء gameplay | idle تم: **2.20 MB** Private WS، ping mean 74.8 ms | جلسة لعبة حقيقية + Guard ON/OFF |
| 5 | `M-03` — throttle A/B | لم يُنفذ | `scripts/user/throttle-ab.ps1` مع لعبة غير محمية |
| 6 | `P9-LIVE-03` — real-game session + Tauri click-through | لم يُنفذ | لعبة حقيقية + سطح مكتب تفاعلي |
| 7 | `A-LIVE-04` — kernel anti-cheat | محظور افتراضيًا | موافقة صريحة + حساب disposable (اختياري) |
| 8 | قرارات `N-04/N-08/N-09/N-10/N-15/N-17/A-OWNER-01` | افتراضات آمنة مطبقة | تأكيد المالك |
| 9 | `BLOCKED-SECRETS` | لم تُدوّر | تدوير مفاتيح IGDB/SGDB عند المالك |
| 10 | `P-05` — service hardening | اقتراح فقط | اختياري |

**تم تنفيذه في 2026-12-09 بصلاحيات Admin (build الحالي):**
- `P2-LIVE-01`: **PASS** — 0 سطور `TELEMETRY ICMP_PROBE` خلال 120 ثانية.
- `P9-LIVE-01`: **PASS** — الخدمة Running، جلسة `RadialGuardKernelProcess` متوقفة عند idle، و`uninstall.ps1` رفض الحذف مع `journal.json` مقفول. لم يكن هناك journal حقيقي، فأنشأ السكربت journal اصطناعيًا صالحًا للاختبار ثم حذفه، وأعاد تشغيل `guard-agent` بعد أن أوقفته محاولة الحذف.
- `N-01`: **PASS** — إنشاء/كتابة/الحفاظ على مفتاح غير فارغ/حذف المفتاح الفارغ تحت `HKLM\SOFTWARE\RadialGuardTest`، ثم حذف الجذر بالكامل.
- الـ binaries المثبتة مطابقة لـ `target\release`:
  - `guard-service.exe`: `A8905853...0DDF`
  - `guard-cli.exe`: `4492BB7E...C49C`
  - `guard-agent.exe`: `BEE3B2FA...A927`

**تم تنفيذه في 2026-12-09 بدون Admin:**
- `P9-LIVE-02` idle: `guard-service` 0.92 MB + `guard-agent` 1.28 MB = **2.20 MB** Private Working Set (الهدف < 15 MB)، وTotal WS = 17.05 MB.
- `Pipe squatting`: الثلاثة pipes (`RadialGuard` / `RadialGuardEvents` / `RadialGuardAgent`) رفضت instance ثانيًا من جلسة Medium integrity.
- الإثباتات: `live/P9-LIVE-02-idle-20261209.json` و`live/pipe-squat-20261209-093754.json`.

**ملاحظة:** `verify-all.ps1` و`p2-verify-idle-telemetry.ps1` يقرآن من `target\release`، لذلك يجب `cargo build --workspace --release` قبل جلسة الـ Admin. يمكن تشغيل الثلاثة بأمر واحد: `scripts/elevated/verify-pending.ps1`.
