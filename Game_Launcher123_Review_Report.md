# Radial Launcher + Game Guard — تقرير المراجعة الكامل

**المستودع:** `Basem321/Game_Launcher123` (private) — commit `b93b05b`
**حالة المراجعة الأصلية:** كانت قراءة كود ومستندات فقط عند commit `b93b05b`، دون تشغيل build أو tests أو تعديل ملفات. أُضيف ملحق حالة التنفيذ أدناه بعد العمل على نسخة الـworking tree الحالية.
**الجمهور:** AI منفّذ. الدور هنا للمراجعة فقط: كل بند يوضّح المشكلة والدليل والإصلاح المطلوب والاختبار المطلوب.

> علامة `[VERIFY]` معناها إن البند مبني على استنتاج من الكود أو وثائق خارجية ولازم يتجرّب فعليًا قبل ما يتعامل معاه أي حد كحقيقة.

## ملحق حالة التنفيذ — 5 ديسمبر 2026

كان تقدير الحالة قبل التنفيذ نحو **5 بنود محسومة، 14 جزئيًا، وحوالي 40 مفتوحة**. هذا التقدير مأخوذ من التقرير الأصلي، وهو قديم؛ البنود التالية فُحصت في الكود الحالي وتُقدّم على الوصف الثابت في الأقسام اللاحقة.

### أُصلح واختُبر في الـworking tree

- **Guard:** قراءة `library.json` schema 2، أحداث العمليات عبر ETW forwarding من الخدمة، scoring مرتبط باللعبة/شجرة العمليات، حماية journal والـrollback، وتحسينات Named Pipe وheartbeat/watchdog وIPC validation. اختبارات هذه المسارات موجودة في Rust.
- **M-01 إلى M-14 وM-16 وM-17:** تعديلات catalog والـactuators والـprofile timing وrollback والـstorage وcoalescing؛ كما قُسّمت خدمة SCM إلى وحدات أصغر. عند وصول `GameStarted` يعتمد الـagent ملف `guard.json` كمصدر profile ويستبدل القيمة القادمة من العميل.
- **Installer P-01 إلى P-04:** agent مطلوب أثناء التثبيت، وإيقافه واستعادته في upgrade، ورفض uninstall عند فشل rollback، وتمرير/حل SID المستخدم.
- **C# C-01 إلى C-05، C-06/C-07، C-08، C-10، C-11 المطابقة، C-12 معرّف الحزمة، C-13/C-14، C-16 إلى C-19:** شُغلت اختبارات .NET بعد التعديلات. `C-15` أُصلح عرض النسخة والـUsage؛ بند single-instance من الخطة ما زال منفصلًا ومفتوحًا.
- **Rust parity R-01 إلى R-09:** providers وmedia وlauncher-ui موجودة في workspace؛ parity والتخزين والـRegistry وقواعد العجلة تغطيها اختبارات/fixtures. تمت إضافة حالات أكثر لـ`wheel.json` وتسميات للثوابت الهندسية.
- **الوثائق:** يجري تحديث README وAGENTS وCODEMAP لتطابق workspace وعدد الاختبارات الفعلي.

### ما زال يحتاج إكمالًا أو تشغيلًا حيًا

- **G-02/G-03 وM-03:** بنية ETW/scoring منفذة، لكن probe بحساب standard user وقياس A/B لـQoS/جلسة لعب لم تُسجّل بعد؛ راجع `docs/BUILD_REPORTS/LIVE_CHECKLIST.md`.
- **G-06:** أُضيف تحقق runtime من owner/DACL لمجلد البيانات والملفات الموجودة `config/catalog/profiles/journal`، مع fail-closed عند فشل القراءة أو ACE غير مدعوم. كما أن الـinstaller يعيّن SYSTEM كمالك، والـcatalog يُنقّى إلى targets مدمجة. اختبار ACL حيّ بصلاحيات Windows مختلفة ما زال مطلوبًا. **M-15 جزئي:** `Status` يقرأ journal دون قفل المحرك، و`Off` يرسل إشارة توقف التفعيل بعد الـactuator الجاري ثم يعمل rollback؛ زمن `Off` ما زال مرتبطًا بمدة الـactuator والـrollback، واختبار الاستجابة الحيّ لم يُنفذ.
- **P-05:** تقليل امتيازات الخدمة اختياري ولم يُنفّذ.
- **C-06b:** غير منطبق على النسخة الحالية؛ `GameProcessMonitor` غير موجود ولا يوجد polling. **C-15:** version/help اتصلحا، لكن single-instance وتمرير args بين النسخ ما زالا غير منفذين.
- **C-11/C-12 `[VERIFY]`:** سلوك `product.db` الفعلي وألعاب Xbox المحمية يحتاجان بيئة تثبيت فعلية؛ تغييرات المطابقة والمعرّف لا تثبت ذلك.
- لا يوجد ادعاء بأن أي اختبار حي أو A/B تم؛ الاختبارات المؤتمتة لا تثبت نتائج الجهاز الفعلية.

### نتيجة الاختبارات الحالية

- `dotnet test -c Release`: **260/260** ناجحة.
- `cargo build --workspace --release`: اكتمل بنجاح.
- `cargo test --workspace --release`: **150/150** ناجحة في التشغيل الكامل الحالي، مع عزل بيانات الاختبار تحت `artifacts/test-data/review-audit`.
- لم يتم إنشاء commit؛ التعديلات ما زالت في working tree.

ملخص القراءة والنطاق في القسم 0 يصفان لقطة المراجعة الأصلية، وليس إعادة تدقيق كاملة لكل الملفات بعد التغييرات.

---

## 0) نطاق المراجعة وحدودها

**اتقرا فعلًا:**

- المستندات: `AGENTS.md`، `README.md`، `RADIAL_GUARD_MASTER_PLAN.md`، `docs/GUARD_DESIGN.md`، `docs/FINAL-REPORT.md`، `docs/RadialLauncher_Deep_Scan_Bugs.md`، `docs/CODEMAP.md`، `docs/SPIKE_REPORTS/AUDIT_2026-11-27.md`، `docs/SPIKE_REPORTS/M1.md`، `.gitignore`.
- Rust: `crates/core` (guard: `protected` و`policy` و`catalog` و`profile` و`journal`، و`wheel.rs` و`models.rs` و`naming/normalizer.rs`)، `crates/ipc`، `crates/guard-service` (`engine` و`recovery` و`actuators/*` و`pipe_server` و`main` و`paths` و`config` و`telemetry`)، `crates/guard-agent` (`detector` و`scorer` و`library` و`agent_pipe_server` و`pipe_client` و`main`)، `crates/discovery` (`dedup` و`registry`).
- C#: `GameDiscoveryService`، `CompositionRoot`، `GameProcessMonitor`، `ProcessLauncher`، `GuardPipeClient`، `DetectedGame`، `NameNormalizer`، `AppSettings`، `IgdbMediaService`، providers (`Steam` و`Xbox` و`BattleNet` و`FolderScan` الأساسي والـ `Shortcuts`).
- Installer: `install.ps1` و`uninstall.ps1`. Fixtures: `tests/fixtures/naming.json`.

**لم يتم قراءته (يحتاج جولة تالتة):** `guard-cli`، `tray` وفولدر `tray/`، `core/guard/telemetry.rs`، `core/mascot`، `core/naming/{cleaner,identity_gate}`، `core/parsing.rs`، `crates/*/tests`، باقي fixtures، `tools/`، `proxy/worker.js`، `assets/`، `spikes/`، تقارير `M0` و`M2` و`M3` و`M3_5`، سكربتات `verify-*.ps1`، `ARCHITECTURE.md` و`refactor-plan.md` و`MASCOT-*.md`، providers (`Epic` و`GOG` و`EA` و`Ubisoft` و`Registry` و`Manual` وملفي `FolderScanProvider.Scan.cs`)، `src/Media/*` ما عدا `IgdbMediaService`، و`SteamIdResolver` و`RadialWindow` و`WheelView` و`Config` و`Infrastructure/Storage/*` و`Audio/*`.

**قيد إضافي:** طلب code search (للبحث عن مكان استدعاء `NotifyGameStarted`) انتهى بدون approval، فمفيش grep على الـ callers.

---

## 1) تعليمات للـ AI المنفّذ

1. اقرأ `AGENTS.md` و`RADIAL_GUARD_MASTER_PLAN.md` و`docs/GUARD_DESIGN.md` قبل أي تعديل.
2. commit لكل خطوة. بعد كل خطوة: `dotnet build -c Release` و`dotnet test -c Release` و`cargo clippy --workspace --all-targets -- -D warnings` و`cargo test --workspace`. عدد الاختبارات ما ينقصش.
3. ما تغيّرش schema ملفات `%APPDATA%\RadialLauncher` ولا عقد الرسائل بين C# و`hero.html`.
4. ما تكتب أي مفتاح API في أي ملف أو تقرير أو commit. (الخطة نفسها بتعتبر المفاتيح القديمة متسرّبة.)
5. ما تقولش "خلص" بدون دليل. في التقرير فرّق بوضوح: **اتبنى / اتجرّب فعلًا / اتفترض**.
6. الميزات الجديدة وراها مفتاح تشغيل وافتراضيها مقفول. الـ Spin ما يتأخرش أبدًا.
7. اقف للمراجعة بعد كل مجموعة بنود.

---

## 2) الصورة العامة

- **الـ Guard (Rust):** M1 (service وrollback وA/B على BITS) وM3 (ETW وping) متوثقين بقياسات في `M1.md`. معماريًا سليم (allowlist وdeny list وjournal-before-mutate وLIFO وPID start-time guard)، لكن فيه ثغرات تنفيذية في الاستعادة والـ IPC والاكتشاف تحت.
- **الـ detector/agent (M2):** غير قابل للاعتماد حاليًا: قراءة `library.json` غلط، ومصدر أحداث العمليات غالبًا مش شغال بدون admin، وعقد الـ PID مكسور، وأوزان الاكتشاف غير واقعية.
- **الـ port (M4):** `core` متقدم جزئيًا. `discovery` فيه `dedup` و`registry` فقط (لا providers). مفيش `media` ولا `launcher-ui` ولا Infrastructure.
- **الـ C#:** معظم بنود `Deep_Scan_Bugs` الحرجة اتصلحت (BUG-01 و05 و06 و07 و08 و09 و10 و16 و17 و24). فيه مشاكل جديدة في الـ discovery (فقدان بيانات عند فشل provider) وفي `AppSettings`.
- **الـ docs:** في تناقضات (أعداد الاختبارات، حالة الـ WMI، مواقع `guard.json`/`profiles.json`)، و`README` ما بيذكرش الـ Guard ولا الـ Rust.

---

## 3) أخطاء حرجة وعالية — Game Guard

### G-01 — الـ agent مبيقرأش `library.json` الحقيقي
- **الملف:** `crates/guard-agent/src/library.rs`
- **الدليل:** `GameDiscoveryService.SaveCache` بيكتب `{ "schema": 2, "generatedAt": ..., "games": [...] }`. `from_library_json` بيعمل parse لـ `Vec<DetectedGameEntry>` (array عارية) فبيفشل ويرجع `default()`، فالـ `KnownGames` فاضي دايمًا. الـ audit بيأكد إن الملف الحقيقي schema 2 بالحقول `schema/generatedAt/games`. الاختبار الحالي بيستخدم array عارية فبينجح غلط.
- **مشكلة تانية:** `evaluate_running_processes` بتمرّر `None` كمسار، فمطابقة `install_dirs` عمرها ما بتتنفذ. وألعاب Steam/Epic اللي `LaunchTarget` بتاعها URI و`ExePath` فاضي مش هتتطابق (ولو ExePath غلط كما في C-10 برضه مش هتتطابق).
- **الإصلاح:** parse للـ object والتحقق من `schema == 2`، وقبول الـ array القديمة كـ fallback. جيب مسار الـ exe بدون handle على اللعبة (مثلًا `Win32_Process.ExecutablePath`) أو من بيانات الـ library، واكتب القرار في الـ docs.
- **الاختبار:** fixture مولّد من خرج `SaveCache` الحقيقي.

### G-02 — الـ detector معتمد على مصدر أحداث اتثبت إنه بيفشل بدون admin
- **الملف:** `crates/guard-agent/src/detector.rs`
- **الدليل:** `GUARD_DESIGN.md` بيقول إن `Register-WmiEvent` على `Win32_ProcessStartTrace` من جلسة غير elevated رجع `Access denied` (`0x80131501`) يوم 2026-11-27، وبيوصي بـ ETW forwarding من الـ service. الـ detector لسه بيستخدم نفس الـ query، ولو فشل الاتصال بيكتب "detector is idle". الـ audit (`AUDIT_2026-11-27.md`) بيقول إن الـ live probe بـ standard user "لم يتم التحقق منه"، يعني فيه تناقض بين المستندين.
- **الإصلاح:** قرار صريح من Basem بين: (أ) ETW forwarding من الـ service (رسالة `{pid, started|stopped}` بس للـ agent)، أو (ب) الاعتماد على إشعار اللانشر فقط. بعد القرار: حدّث الكود والـ docs. اعمل probe حقيقي بـ standard user وسجّل النتيجة في `docs/SPIKE_REPORTS`.

### G-03 — منطق الـ scoring غير واقعي
- **الملفات:** `scorer.rs` و`detector.rs`
- **الدليل:**
  - `graphics_dll_loaded` ثابت `false`. الـ library match = 3 والـ threshold = 4. فأي لعبة بدون anti-cheat وبدون D3D exclusive fullscreen في foreground (borderless مثلًا) مش هتفعّل أبدًا.
  - لو المستخدم عمل alt-tab أكتر من 30 ثانية، الـ candidate بيختفي والـ Guard بيتقفل أثناء اللعب.
  - `anti_cheat_active` علم عام مش مربوط بالـ candidate. `vgc` بيشتغل دايمًا لو Valorant متسطبة، فأي exe في الـ library (أو أي D3D fullscreen) بياخد +3 ويفعّل.
- **الإصلاح:** اربط الـ anti-cheat بالـ candidate (نفس folder أو شجرة العملية). خلّي إشعار اللانشر هو المصدر الأساسي، والـ scoring fallback. أعد معايرة الأوزان بسيناريوهات حقيقية. استخدم `restore_delay_s` و`detect_delay_s` من الـ profile بدل الثوابت.
- **الاختبار:** borderless، alt-tab 60 ثانية، `vgc` شغال مع exe مش لعبة.

### G-04 — عقد الـ PID مكسور (الـ Guard ممكن يفضل شغال بعد اللعبة)
- **الدليل:**
  1. `GameProcessMonitor.cs` في `finally` بيستدعي `GuardPipeClient.NotifyGameStopped((uint)Environment.ProcessId)`، وده PID **اللانشر** مش اللعبة.
  2. الـ service في `on_game_stopped` بيتجاهل أي PID مختلف عن PID الـ journal ("ignored GameStopped").
  3. `scorer.rs`: لما اللعبة ترجع بـ PID جديد (101) خلال 30 ثانية، الـ state بيتحول لـ `Active{101}` بدون ما يبعت حاجة للـ service. بعدين `Deactivate{101}` بيتتجاهل. الاختبار الحالي (`debounce_requires_8s_start_and_30s_stop`) بيثبّت السلوك ده.
  4. في الملفات اللي اتقرت (`GameProcessMonitor` و`ProcessLauncher` و`CompositionRoot`) ما لقيتش أي استدعاء لـ `NotifyGameStarted`. `[VERIFY]` بـ grep.
  5. مفيش watchdog في الـ service: بند الخطة 6.4 "الـ agent انقطع ومفيش لعبة شغالة" غير مطبق. والـ agent لما يخرج (من الـ tray مثلًا) مفيش مسار بيبلّغ الـ service `[VERIFY]` (لم يتم قراءة `tray.rs`).
- **الإصلاح:** صلّح الـ C# يبعت PID اللعبة. عند تغيّر الـ PID ابعت `GameStopped(old)` ثم `GameStarted(new)`. ضيف watchdog في الـ service يتحقق من وجود الـ pid+exe بدون handle (ToolHelp كل N ثانية) مع TTL أقصى للجلسة، ورسالة heartbeat اختيارية من الـ agent.

### G-05 — فشل جزئي في الـ actuator بيسيب الخدمة Disabled بدون journal
- **الملفات:** `engine.rs` و`actuators/services.rs`
- **الدليل:** `disable_and_stop` بتغيّر الـ start type لـ `DISABLED` الأول، وبعدين لو `ControlService(STOP)` فشل بتبقى `Err`. الـ engine عند `Err` بيعمل `journal.changes.pop()` ويحفظ. النتيجة: الخدمة (BITS/wuauserv) تفضل Disabled بدون أي سجل للاستعادة.
- **الإصلاح:** عند أي فشل بعد التغيير، نفّذ `restore_service(name, snap.original_start, snap.was_running)` قبل الـ `pop`، أو سيب الـ entry في الـ journal (الـ rollback idempotent). انتظار الـ stop (6 ثواني) لازم يتحقق من النتيجة ويسجّل "disabled but still running". تعامل مع `STOP_PENDING` عند الـ restore.
- **الاختبار:** fault injection: فشل `STOP` بعد `DISABLED`، والتأكد إن الحالة الأصلية رجعت.

### G-06 — سلامة `catalog.json` هي حدود الأمان
- **اتنفّذ في الكود:** `paths/security.rs` يفحص owner وDACL لمجلد البيانات والملفات الموجودة `config.json` و`catalog.json` و`profiles.json` و`journal.json` قبل تهيئة الـengine. يرفض null DACL، ACE غير القابل للقراءة، وأي allow ACE غير مدعوم أو يمنح كتابة لغير SYSTEM/Administrators؛ الفشل يمنع تشغيل الخدمة. `install.ps1` يعطّل الوراثة، يضبط SYSTEM وAdministrators كـFullControl وUsers كـReadAndExecute، ويعيّن SYSTEM مالكًا ثم يتحقق منه. `config.rs` يقصر أسماء الخدمات وregistry targets على allowlist مدمجة.
- **المتبقي للتحقق:** لا يوجد اختبار حيّ يغيّر ACL فعلية على Windows ويتأكد أن الخدمة ترفض الملف؛ هذا يحتاج تجربة elevated موثقة. لو أُنشئ مجلد البيانات مجددًا بـACL موروث غير آمن، الخدمة ترفض البدء بدل إصلاحه تلقائيًا.

### G-07 — الـ Named Pipe server
- **الملف:** `guard-service/src/pipe_server.rs`
- **الدليل:**
  - كل عميل بيتعمل له instance جديد بـ `FILE_FLAG_FIRST_PIPE_INSTANCE` (max instances = 1). بين قفل الـ instance وإنشاء الجديد فيه نافذة ممكن حد يحجز فيها الاسم، وساعتها `CreateNamedPipeW` يفشل والـ loop بيعمل `break` فيموت الـ IPC للأبد.
  - عميل واحد فاتح الاتصال بيمنع باقي العملاء (الـ CLI مثلًا).
  - `stop_event` بيتراقب بس أثناء انتظار الاتصال، مش جوه `handle_client`، فإيقاف الـ service ممكن يتعلّق.
  - `File::from_raw_handle` على handle مفتوح بـ `FILE_FLAG_OVERLAPPED` مع قراءة/كتابة synchronous من غير `OVERLAPPED` غير مسموح حسب وثائق Microsoft `[VERIFY]`.
  - الـ SDDL بيدّي الـ user SID صلاحية `GA` (تشمل `WRITE_DAC` وإنشاء instances). الأنسب `GRGW`.
  - الـ `read_frame` بلا timeout.
- **الإصلاح:** instance listening دايم قبل خدمة العميل، retry بدل `break`، overlapped I/O سليم مع timeouts، مراقبة `stop_event` أثناء الجلسة، صلاحيات أضيق.
- **في `main.rs`:** `init_and_recover()` بيشتغل قبل تسجيل الـ control handler وقبل `StartPending`. مفيش `StopPending` ولا `wait_hint`، فالـ rollback الطويل ممكن يخلّي SCM يقتل الـ service.

### G-08 — الـ journal وإمكانية الرجوع
- **الدليل:**
  - `rollback_with` بيبني `remaining` بالترتيب العكسي ويخزّنه كما هو، فالمحاولة التانية بتبقى FIFO بدل LIFO لما يبقى فيه فشلين أو أكتر. الاختبار الحالي فيه عنصر واحد بس.
  - journal تالف بيتساب "intact" ويفضل `ROLLBACK_PENDING` للأبد، من غير نسخة `.bak` ولا snapshot للحالة الأصلية.
  - journal بحالة `RolledBack` على الديسك بيحجب أي جلسة جديدة (`recover_open_journal` بيتعامل مع `Open` بس).
  - `restore_service` على خدمة اتشالت بيفشل للأبد (لازم `ERROR_SERVICE_DOES_NOT_EXIST` يعتبر نجاح).
  - `RecoverForceClear` بيمسح الـ journal بدون محاولة أخيرة للاستعادة، وأي عميل مصرّح بيقدر يبعتها.
- **الإصلاح:** اعكس `remaining` قبل التخزين، `journal.bak` بعد كل كتابة ناجحة، معالجة `RolledBack`، تمييز الأخطاء الدائمة من المؤقتة، و`RecoverForceClear` للـ CLI الـ elevated فقط مع محاولة restore أخيرة وطباعة أوامر `sc config` اليدوية.

### G-09 — الـ agent يمرّر كل أنواع الطلبات للـ service
- **الدليل:** `agent_pipe_server.rs` بيعمل `send_request(envelope.kind)` لأي variant، بما فيها `Recover` و`RecoverForceClear` و`AddUserThrottle`. وبيرد على pipe بدون تحقق من هوية العميل (DACL للـ user بس). الخطة بتقول الـ agent هو الـ pipe client الوحيد، وده يخلّيه confused deputy.
- **الإصلاح:** whitelist للأنواع المسموح بيها من اللانشر (`GameStarted` و`GameStopped` و`Status` و`DryRun`). تحقق إن الـ pid موجود والـ exe name مطابق قبل التمرير.

### G-10 — الـ agent: لا timeouts ولا retry
- `pipe_client.rs` بيفتح الـ pipe مباشرة بدون retry لـ `ERROR_PIPE_BUSY` وبدون timeout على القراءة. `detector` و`agent_pipe_server` بيستدعوه من threads فيها loop، فخدمة بطيئة تجمّد الاكتشاف. وفي `main.rs` الـ `join` للـ detector ممكن يتعلّق للأبد، وخيط الـ pipe server بيتعمل `ConnectNamedPipe` synchronous فمفيهوش مراقبة لـ `stop`.
- `Activate` لما يفشل بيعمل `force_reset` ويعيد المحاولة كل 8 ثواني بلا backoff.

### G-11 — الـ telemetry شغالة دايمًا
- **الملف:** `guard-service/src/telemetry.rs`
- ETW + ping كل ثانية لـ `1.1.1.1` ثم `8.8.8.8` بيشتغلوا طول عمر الـ service حتى بدون لعبة وبدون تفعيل الـ Guard. الخطة بتقول الـ ping للراوتر/DNS/سيرفر اللعبة. الأفضل تشغيله أثناء الجلسة أو عند الطلب، مع هدف قابل للضبط (default gateway).
- الـ baseline = أقل قيمة في آخر 30 ثانية، فأثناء تحميل مستمر أكتر من 30 ثانية الـ baseline نفسه يبقى مزدحم وتشخيص الـ bufferbloat يفشل. استخدم baseline قبل التفعيل أو لفترة أطول.
- أحداث UDPv6 (`58/59`) غير محسوبة `[VERIFY]`. و`logman.exe` بيتشغّل بالاسم بدل المسار الكامل `%SystemRoot%\System32\logman.exe`.

---

## 4) أخطاء متوسطة — Game Guard

| ID | الملف | المشكلة | الإصلاح |
|---|---|---|---|
| M-01 | `catalog.rs` | `DOMaxUploadBandwidth = 0` الخطة نفسها (§11) بتقول إن 0 غالبًا يعني "بدون حد". لو حد عنده cap الـ Guard يشيله. (في الاختبار القيمة كانت absent.) | قيمة restrictive أو حذفه، وتأكد من وثائق MS `[VERIFY]` |
| M-02 | `catalog.rs`, `profile.rs` | `DoSvc` لسه في الـ catalog وفي profile `balanced` رغم إن §11 بيقول `Access denied` على تغيير الـ start type | شيله من الخدمات واكتفي بسياسة الـ registry |
| M-03 | `qos.rs`, profile | NetQoS بيحد الـ outbound بس (§11). الـ default بيعمل throttle لـ `steamwebhelper.exe` مش `steam.exe` اللي بيحمّل. الـ A/B في `M1.md` اتقاس لإيقاف BITS فقط، مش للـ throttle | قياس A/B للـ throttle قبل أي ادعاء بتحسّن الـ ping |
| M-04 | `engine.rs`, `protected.rs` | `protected_folders` دايمًا فاضية في `build_runtime_ctx`. PATH_MARKERS 5 بس و`/easyanticheat/` مش بيطابق `easyanticheat_eos`. المقارنة `starts_with` بدون فاصل بتطابق `mytitle2` مع `mytitle` | املأها من الـ library (read-only) ومن مسارات anti-cheat المعروفة، وقارن بحد فاصل |
| M-05 | `process.rs` | `find_suspend_candidates` بتعلّق أي process اسمها `Dropbox.exe`/`OneDrive.exe` من أي مكان، وكمان من sessions مستخدمين تانيين | تحقق من المسار المتوقع أو الـ publisher وsession الحالي |
| M-06 | `process.rs` | `resume_pid` بترجّع `Ok` لو `OpenProcess` فشل حتى مع `ACCESS_DENIED`، فالـ process ممكن يفضل معلّق والـ journal يتمسح | ميّز `ERROR_INVALID_PARAMETER` (انتهت) من غيرها |
| M-07 | `registry.rs` | `read_hklm_dword` بيتجاهل نوع القيمة. الرجوع لـ `None` بيسيب الـ key | افحص `REG_DWORD`، وسجّل `key_created` واحذف الـ key الفاضي |
| M-08 | `qos.rs` | `remove_throttle` بتتجاهل فشل `DeleteInstance` وبترجّع `Ok` | ارجع بخطأ لو الـ policy لسه موجودة |
| M-09 | `config.rs` | `load_profiles`/`load_config` بيرجعوا default بصمت لو الـ JSON بايظ، فبيضيع `user_protected` وSID الـ pipe | fail closed + log + نسخة `.bak` |
| M-10 | `profile.rs` | sentinel `30` و`8` في الـ inheritance: child مستحيل يحدد 30 صراحة لو الـ parent مختلف | `Option<u32>` |
| M-11 | `ipc/lib.rs` | `validate()` بدون حد أقصى للطول أو أحرف التحكم أو فحص `pid > 4`. `user_protected` بلا سقف. مفيش `deny_unknown_fields` | أضف الحدود |
| M-12 | `services.rs` | مفيش فحص لتثبيت تحديث جاري (`TiWorker`/pending reboot) قبل إيقاف `wuauserv`/`UsoSvc` | أجّل الإيقاف أثناء التثبيت |
| M-13 | `paths.rs` | `log_msg` بلا rotation. `write_atomic_fsync` بيستخدم اسم temp ثابت بدون `create_new` | rotation وملف temp فريد |
| M-14 | `detector.rs` | كل حدث بدء/إيقاف process بيعمل snapshot كامل بدون coalescing | حد أدنى ~500ms بين التقييمات |
| M-15 (جزئي) | `engine.rs`, `pipe_server.rs` | `Status` يقرأ journal دون قفل المحرك. `Off` يرسل إشارة مسبقة؛ أثناء activation يتوقف بعد الـactuator الجاري ويراجع journal قبل بقية الخطة. زمنه ما زال يشمل هذا الـactuator والـrollback، والـmutations متسلسلة. لم يُنفذ probe حيّ. panic داخل الخدمة fail-stop؛ journal يتيح recovery عند إعادة التشغيل. | المتبقي: probe لزمن الاستجابة وتقييم تقسيم actuator/state مع الحفاظ على ترتيب الـjournal. |
| M-16 | الملفات | `engine.rs` (~20 KB) و`services.rs` (~12 KB) أكبر بكتير من حد 300 سطر | قسّمهم |
| M-17 | `guard-agent/main.rs` | الـ profile بيتقرا مرة واحدة عند البدء، وفي نفس الوقت اللانشر بيبعت `profile` في الطلب (مصدران) | مصدر واحد |
| M-18 | `ipc/lib.rs` | رسائل `Recover` و`RecoverForceClear` و`GetMetrics` وpipe الـ agent غير موثّقة في §6.5 | حدّث الخطة |

---

## 5) الـ installer والـ uninstaller

- **P-01:** `install.ps1` بينسخ `guard-agent.exe` لو موجود فقط (`if (Test-Path ...)`) ومبيسجّلوش في أي auto-start. الخطة بتقول الـ agent دايمًا شغال. **الإصلاح:** Run key أو Scheduled Task عند الـ logon، وفشل واضح لو الـ binary مش موجود.
- **P-02:** الـ upgrade بيوقف الـ service بس مش الـ agent. لو الـ agent شغال، `Copy-Item` على `guard-agent.exe` يفشل بعد ما الـ service اتوقف، فالتثبيت يقف نص نص. **الإصلاح:** وقّف الـ agent أولًا، وأعد تشغيل الـ service لو أي خطوة فشلت.
- **P-03:** `uninstall.ps1` بيستخدم `$ErrorActionPreference = 'Continue'` و`& $cliExe off 2>$null`. لو الـ rollback فشل بيكمل يمسح الـ service والـ binaries، ومع `-PurgeData` يمسح `journal.json`. النتيجة خدمات ممكن تفضل Disabled للأبد. كمان انتظار الـ stop 8 ثواني بس ثم يمسح. **الإصلاح:** توقّف لو `off` فشل أو الـ journal موجود، وارفض `-PurgeData` في الحالة دي، ووقّف الـ agent أولًا.
- **P-04:** `allowed_user_sid` من `Win32_ComputerSystem.UserName`: ممكن يرجع حساب غلط أو فاضي في RDP أو لو التثبيت بحساب admin مختلف، وSID واحد بس. **الإصلاح:** وثّق الافتراض أو اسمح بتمرير `-UserSid`.
- **P-05 (hardening اختياري):** مفيش `sc sidtype` ولا تقليل privileges للـ service (شغالة LocalSystem كامل).

---

## 6) أخطاء الـ C#

### Discovery
- **C-01 (عالي) فقدان بيانات عند فشل provider:** في `RunAllProvidersAsync` أي provider عدّى 10 ثواني أو فشل بيرجع قايمة فاضية، وبعدين `_library = results` بيستبدل المكتبة كلها وبيتحفظ في الـ cache. ألعاب الـ provider ده بتختفي لحد الـ scan الجاي (مثلًا Steam على HDD نايم). **الإصلاح:** لما provider يفشل احتفظ بألعابه القديمة (حسب `Source`) وسجّل الفشل.
- **C-02:** `RescanAsync` بيعمل `Cancel()` ثم `Dispose()` على الـ CTS بينما الـ scan القديم لسه بيستخدم `linkedCts.Token` فممكن `ObjectDisposedException`. **الإصلاح:** كل scan يمتلك الـ CTS بتاعه.
- **C-03:** `SaveCache` و`SaveHiddenIds` و`AppSettings.Save` بيستخدموا `File.WriteAllText` مباشرة (مش atomic). والـ agent (Rust) بيقرأ `library.json` كل 60 ثانية. **الإصلاح:** temp ثم replace.
- **C-04:** خطوة حل Steam IDs جوه الـ scan بدون timeout إجمالي، والـ progress مبيوصلش 100% قبل ما الشبكة تخلص. **الإصلاح:** انشر النتايج الأول وكمّل الـ resolve في الخلفية.
- **C-05:** `Initialize(forceRescan:true)` مرة تانية بيضيف FileSystemWatchers مكررة.
- **C-06 (مشترك C# وRust) — قص الاسم عند `" for "`:** `NameNormalizer.Normalize` بيقص عند أول `" for "`. `Need for Speed Heat` و`Need for Speed Unbound` الاتنين بيبقوا `need`. الـ dedup بالاسم بيشيل واحد لما `SteamAppId` فاضي (وهو فاضي وقت الـ dedup لغير Steam). **الإصلاح:** قص بس عند لواحق معروفة (`for Windows`/`PC`/`account`).
- **C-07:** علامات الترقيم في الـ C# بتتشال بدون مسافة (`Spider-Man` → `spiderman`)، فمطابقة `Spider-Man` مع `Spider Man` بتفشل. (القاعدة الحالية لازم تتثبت بـ fixtures قبل أي تغيير؛ راجع R-05.)

### Providers
- **C-10 (مهم للـ Guard):** `SteamProvider` بيحط `ExePath = exes[0]` أي أول exe أبجديًا في الجذر، وكتير بيبقى `UnityCrashHandler64.exe` أو launcher stub. النتيجة: playtime tracking بيتخطى (`IsHelperExecutable`)، وقايمة `exe_names` عند الـ agent بتتبني على exe غلط، وـ dedup بالـ `ExePath` بيتأثر. **الإصلاح:** اختيار أدق (أكبر exe غير helper، أو `Binaries\Win64\*-Shipping.exe` لـ UE).
- **C-11:** `BattleNetProvider`: مطابقة fuzzy بـ `IndexOf` في الاتجاهين على اسم المجلد، فمجلد اسمه `Warcraft` يطابق أول منتج فيه الكلمة، وده ممكن يطلّق المنتج الغلط. فرع `Battle.net.config` غالبًا مش بيلاقي `InstallPath` لأن المسارات الحقيقية في `product.db` `[VERIFY]`. ومجلدات `Battle.net.<version>` ممكن تظهر كأنها لعبة.
- **C-12:** `XboxProvider`: `MainPackageFamilyName` مش دايمًا موجود في `MicrosoftGame.config`، فالأغلب هيرجع لمسار exe مباشر وقد يفشل على ألعاب Game Pass المحمية `[VERIFY]`. و`UniqueId = Xbox_{Normalize(folder)}` بيدمج إصدارات مختلفة. و`catch {}` بيبلع كل الأخطاء بدون log.
- **C-13:** `FolderScanProvider.ExcludedShortcutNames` لسه فيه أسماء برامج شخصية (`Antigravity` و`Cursor` و`NetMod` و`Flowgorithm` و`OpenCode` و`Personal - Edge`)، والـ audit بيقول إن الاستثناء الشخصي اتشال لكن ده كان اسم مجلد بس. وكمان `IsGameContainerName` بتستخدم `Contains("games")` فـ `Epic Games` و`Riot Games` و`Rockstar Games` هتتعامل كـ containers. **الإصلاح:** نقل القوائم لملف بيانات (زي `name_filters.json`) وقاعدة أضيق للـ containers.
- **C-14:** `.url` shortcuts: `ExePath` بيتحط فيه `IconFile`. مقبول كـ "icon source" لكن الـ Guard والـ dedup بيتعاملوا معاه كـ exe؛ اكتب تعليقًا واضحًا أو حقل منفصل.
- **C-08:** تلات نسخ من منطق "helper executable": `Config.IsHelperExecutable` و`ProcessLauncher.IsHelperExecutable` و`HelperExeKeywords` في FolderScan، بتختلف في الكلمات (`agent` و`update` و`patch` و`helper` و`report`)، وده بيستبعد ألعاب شرعية. وكمان `FindExecutableInFolder` بتاخد `valid[0]` عشوائي. **الإصلاح:** مصدر واحد مع اختبارات.

### التتبع والتشغيل
- **C-06b — متابعة تشغيل اللعبة (الوصف الأصلي قديم):** `GameProcessMonitor` غير موجود في tree الحالي؛ `ProcessLauncher` يطلق العملية دون `GetProcessesByName` أو polling، والنافذة تُغلق بعد اختيار اللعبة. لذلك تسريب `Process[]` وانتظار 60 ثانية لا ينطبقان على التنفيذ الحالي. فصل launch monitoring عن UI يظل مطلبًا فقط إذا أُعيدت إضافة monitor.
- **C-09 — `GuardPipeClient`:** `pipe.Read` بدون timeout، فالـ Task ممكن يتعلّق، وكل الأخطاء بتتبلع بدون أي log (مقبول للميزة الاختيارية لكن اعمل log على مستوى debug).
- **C-15 — `CompositionRoot` (جزئي):** `--version` صار يعرض version metadata للمشروع بلا اسم/رابط ثابتين، والـUsage يوثق `--demo` و`--open` و`--version` وflags diagnostics. الـmascot probes تُقرأ من args مباشرة في `RadialWindow`/`WebViewEnvironmentProvider`، وعدم مرورها داخل `ParseArgs` ليس عطلًا. مفيش single-instance للـlauncher (الخطة M7) — ما زال مفتوحًا.

### الإعدادات والأسرار
- **C-16 (عالي) — `AppSettings.ProtectString` بتفشل مفتوحة:** لو `CryptProtectData` فشل بترجّع **النص الأصلي**، فالسر بيتكتب plaintext جوه حقل `IgdbClientSecretEncrypted` في `settings.json` بدون أي تنبيه. وكمان `UnprotectString` لو فشلت بترجّع الـ cipher كما هو (لو الملف اتنسخ لجهاز/مستخدم تاني، الـ "سر" بيبقى الـ base64 نفسه والمصادقة تفشل بدون تفسير). **الإصلاح:** رجّع فشل صريح/فاضي + log، وأضف prefix نسخة (`dpapi:v1:`) لتمييز المشفّر من غيره، وصفّر الـ buffers.
- **C-17:** `Load()` بيبلع أي خطأ parse ويرجع defaults، وبعدها أول `Save()` بيكتب فوق الملف التالف (فقدان إعدادات). `Save()` بيرجّع `bool` (تحسّن عن BUG-18) لكنه بيسجّل في `Debug.WriteLine` فقط. `keys.json` بيتقرا plaintext وبيتعمل `configured=true` بدون ترحيل لتشفير. `HasMediaProxy` بيقبل أي scheme (`Uri.TryCreate(..., Absolute)`)، والأنسب `http/https` فقط.
- **C-18 — المفاتيح الافتراضية:** `AppSettings` بياخد المفاتيح الافتراضية من `Secrets` وبتتبني جوه الـ exe بقرار من المالك (`FINAL-REPORT` §3 و§9). الملفان `Secrets.cs`/`Secrets.rs` مش مرفوعين في الـ tree الحالي (فيه `Secrets.example.cs` بس) و`.gitignore` بيستثنيهم، وده سليم. لكن أي exe بيتوزع بيحمل المفاتيح. **المطلوب:** افحص تاريخ الـ git (`git log -p -- '*Secrets*'`) وتأكد إن مفيش مفتاح اتعمله commit قبل كده، ولو لقيت دوّر المفاتيح. للتوزيع استخدم `proxy/worker.js`. ما تكتبش أي قيمة في أي تقرير.
- **C-19 — `IgdbMediaService` (BUG-16 وBUG-17 اتصلحوا):** الـ token مربوط بـ Client ID وبيتجدد بـ POST form. المتبقي: (أ) `DescribeRequestFailure` بيطابق نص الرسالة (`"401"`/`"429"`) بدل `HttpRequestException.StatusCode`؛ (ب) `HttpResponseMessage` لـ 429 مش بيتعمل له `Dispose` قبل إعادة المحاولة، وفي `TestConnectionAsync` برضه؛ (ج) `_token` بيتقرا خارج الـ semaphore (race مع `InvalidateToken`)، ولو IGDB رجّع 401 أثناء الـ token صالح زمنيًا مفيش إبطال تلقائي؛ (د) `Replace("\"", "\\\"")` بدون escape للـ backslash، فاسم ينتهي بـ `\` بيكسر الـ query؛ (هـ) الخدمات static وبتقرا `AppSettings.Current`، ومعاها HttpClient منفصل (10 ثواني) عن اللي في `CompositionRoot` (15 ثانية)، وده بيعارض أهداف الـ DI/Layer separation ويصعّب الـ port. والـ namespace `RadialLauncher` مش `RadialLauncher.Media.Sources`.

### حالة `Deep_Scan_Bugs`
اتصلحوا في الكود المقروء: BUG-01 وBUG-05 وBUG-06 وBUG-07 وBUG-08 وBUG-09 وBUG-10 وBUG-16 وBUG-17 وBUG-24، وBUG-04 للـ Battle.net جزئيًا. لم يتم التحقق من: 02 و03 و11 إلى 15 و18 إلى 23 و25 و26. الملف بتاريخ 9 نوفمبر قبل الـ refactor، فلازم يتحدّث بحالة كل بند (مفتوح/مصلَّح/غير قابل للتطبيق) مع إشارة للـ commit.

---

## 7) الـ Rust port مقابل الـ C# (M4–M7)

### الموجود
`core` فيه `models` و`naming` (cleaner وnormalizer وidentity_gate) و`parsing` و`wheel` (geometry وspin planner وsorter) و`mascot` و`guard/*`. `discovery` فيه `dedup` و`registry` helpers فقط.

### الناقص (حسب listing الـ workspace والـ audit)
- **providers العشرة** (Steam وEpic وGOG وXbox وEA وUbisoft وBattle.net وRegistry وFolderScan وManual) وmanifest parsers (ACF/Epic `.item`/`MicrosoftGame.config`) و`RescanAsync` (timeouts وcancellation وgeneration id) وwatchers وcache وhide.
- **`NameCandidateGenerator` و`NameMatchRules` و`TitleSanity`** (في C# `Core/Naming`) غير ظاهرين في `core/naming` (cleaner وidentity_gate وnormalizer فقط).
- **`media` crate بالكامل (M5):** Steam وProxy وIGDB وSteamGridDB وWikipedia وLocalFallback، `MediaResolver`، `MediaFailureCache`، `SteamIdResolver`، تقارير الـ media. وكمان DPAPI (`CryptUnprotectData`) غير موجود، فمستحيل يفك مفاتيح `settings.json`.
- **`launcher-ui` (Tauri، M6):** العجلة والـ Hero والـ settings والـ context menu والـ Fix Match والـ Wrapped والـ Timeline والـ Voice والـ Mascot.
- **Infrastructure:** `PinnedStore` و`PlaytimeTracker` و`LaunchHistoryStore` و`AccentColorStore` و`WheelConfigLoader` و`OverrideRepository` و`ProcessLauncher` و`ShellIntegration` و`SoundService` و`Voice` و`BackgroundArtworkService`.
- **الزيادات المطلوبة في الخطة (M7):** single instance، tray وhotkey عام، ثيمات JSON، تصدير/استيراد الإعدادات، XInput، Cinematic mode، شاشة الترحيب.

### ثغرات parity في الكود الموجود
- **R-01 — كل الـ providers غايبة** (راجع فوق). الـ audit بيعترف بكده.
- **R-02:** `dedup.rs` بيستخدم `to_ascii_lowercase()` و`eq_ignore_ascii_case` بدل `ToLowerInvariant`/`OrdinalIgnoreCase`. مسارات بحروف غير ASCII (مسارات عربية أو لاتينية بعلامات) ممكن تتعامل غلط في الـ dedup. استخدم Unicode lowercasing.
- **R-03:** `is_common_folder` بيبني Desktop وDocuments من `USERPROFILE\Desktop` و`USERPROFILE\Documents`، بينما الـ C# بيستخدم `Environment.GetFolderPath`. مع OneDrive Known Folder Move الـ Desktop الفعلي `%OneDrive%\Desktop`، فالـ Rust مش هيعتبره common والـ dedup بالـ `InstallDir` ممكن يبوظ. استخدم `SHGetKnownFolderPath`.
- **R-04:** الـ C# بيسجّل "possible duplicate" والـ Rust لا. شغّل نفس التشخيص.
- **R-05 — `NameNormalizer` مش مطابق:** الـ Rust بيحوّل أي علامة ترقيم لمسافة قبل شيل edition words (`Half-Life 2` → `half life 2`)، والـ C# بيشيلها بدون مسافة (`halflife 2`). `tests/fixtures/naming.json` مفيهوش حالات hyphen ولا apostrophe ولا unicode ولا `" for "`، فالتباين ما بيتكشفش. كمان فيه fixture بيثبّت سلوك غريب كأنه صحيح (`"Game [old [release]] edition"` → `"Game ]"`). **الإصلاح:** فعّل fixtures شاملة قبل ما تعلن تطابق، وقرر مرجع واحد (المرجع هو الـ C# الحالي لحد ما يتعدّل صراحة).
- **R-06:** `LauncherSettings` في `models.rs` subset يدوي من `AppSettings`. لو Rust قرأ وكتب `settings.json`، أي حقل C# غير معروف بيتمسح. أضف `#[serde(flatten)] extra: Map<String, Value>`. و`has_media_proxy` معمولة بتحقق يدوي بدل URL parser ومختلفة عن `Uri.TryCreate`.
- **R-07:** `discovery/registry.rs`: `read_reg_string` مبيفحصش النوع ولا بيعمل expand لـ `REG_EXPAND_SZ` (`%ProgramFiles%` شائع في `InstallLocation`). `enum_subkeys` بيوقف عند أول خطأ مش عند `ERROR_NO_MORE_ITEMS` فقط.
- **R-08:** `wheel.rs`: ثوابت سحرية (`64.0` و`6.0` و`62.0` و`11.0` و`26..68`) متكررة بدون مصدر، ومفيش اختبارات مقارنة مع الـ C# (`wheel.json` fixture صغير 2 KB). لازم fixtures أكبر لـ `hit_test` وfranchise وspin plan.
- **R-09 — تعارض الخطة مع نفسها:** الـ audit رفع إن `BattleNetProvider` بيعتمد على خريطة product-id → اسم ثابتة (`assets/data/battlenet_products.json`) والقاعدة بتمنع أسماء ألعاب hardcoded مع الحفاظ على السلوك. **المطلوب:** قرار من Basem، والأنسب تفضل data file خارج الكود وتتحمل زي `name_filters.json`.

---

## 8) فجوات التوثيق

- **أعداد الاختبارات:** `README` "140"، `AGENTS.md` "140+"، `FINAL-REPORT` "86 ثم 106"، الـ audit ".NET 216 وRust 36". وحّد المصدر.
- **`CODEMAP.md`:** متولّد 2026-11-22 قبل الـ Guard، ومفيهوش `GuardPipeClient`. مفيش أداة توليد للـ Rust (`tools/gen-codemap` في الخطة).
- **`README.md`:** مفيهوش أي ذكر للـ Guard ولا للـ Rust workspace ولا طريقة build/test بتاعتهم. وبيقول `git clone https://github.com/<you>/radial-launcher.git`.
- **أسماء ومسارات:** الخطة بتسمي crate `agent` والكود `guard-agent`. الخطة بتقول `guard.json` فيه profiles، والكود بيستخدمه لـ prefs (`manual_exes` وغيرها) وبيحط الـ profiles في `%ProgramData%\RadialGuard\profiles.json`، فالمستخدم العادي مش هيقدر يعدّل profile (الـ ACL read-only له). وثّق القرار.
- **الـ IPC:** `Recover` و`RecoverForceClear` و`GetMetrics` وpipe الـ agent مش موثقين في §6.5.
- **تناقض WMI:** `GUARD_DESIGN.md` (فشل Access denied) مقابل `AUDIT` ("لم يتم التحقق").
- **`Deep_Scan_Bugs.md`:** يحتاج حالة لكل بند.
- **`AGENTS.md`:** بيتجاهل الـ Rust بالكامل (الـ commands والـ layers).
- **أسرار:** الخطة بتقول `Secrets.rs`، و`AGENTS.md` بيقول `Secrets.cs` untracked، و`FINAL-REPORT` بيذكر مفاتيح افتراضية في `AppSettings`. وحّد الوصف (الحالي: القيم من `Secrets`).

---

## 9) الاختبارات المطلوبة

**Guard (Rust):**
1. fixture حقيقي من خرج `SaveCache` لـ `library.rs`، بما فيها `ExePath` فاضي و`LaunchTarget` URI.
2. journal بفشلين أو أكتر والتأكد من LIFO في المحاولة التانية.
3. journal تالف، journal `RolledBack`، وخدمة اتشالت.
4. fault injection: فشل `STOP` بعد `DISABLED`، والتأكد من الرجوع.
5. تغيّر PID أثناء الجلسة (relaunch) وإيقاف الجلسة بالـ PID الجديد.
6. scoring: borderless، alt-tab 60 ثانية، `vgc` شغال مع exe مش لعبة.
7. pipe: عميلين، عميل بطيء، stop أثناء اتصال، حجز الاسم بين الـ instances.
8. ACL: `catalog.json` قابل للكتابة من user عادي لازم الـ service ترفضه.
9. registry: قيمة `REG_SZ` موجودة، ورجوع لـ `None` بدون ترك key.
10. IPC validation: أطوال كبيرة، أحرف تحكم، `pid` 0 و4.
11. uninstall: فشل `off` لازم يوقف العملية ويرفض `PurgeData`.

**C#:**
12. provider بيـ timeout مع مكتبة موجودة: الألعاب القديمة تفضل.
13. كتابة atomic للـ cache وقراءة متزامنة.
14. `Need for Speed Heat/Unbound` من Epic/EA بدون `SteamAppId`.
15. `AppSettings`: فشل DPAPI، نسخ `settings.json` لجهاز تاني، ملف تالف.
16. `ExePath` الصحيح لألعاب Steam (Unity وUE).

**Parity (C# ↔ Rust) بـ fixtures مشتركة:**
17. `normalize` مع hyphen وapostrophe وunicode و`" for "` وedition words.
18. `dedup` مع Desktop مُعاد توجيهه لـ OneDrive ومسارات غير ASCII.
19. `hit_test` و`try_franchise_hit` و`plan_spin` بمجموعة أكبر من الحالات.
20. قراءة/كتابة `settings.json` مع حقول غير معروفة.

---

## 10) ترتيب التنفيذ المقترح

1. **سلامة النظام:** G-05 ثم G-08 ثم G-06 ثم P-03.
2. **الـ Guard يشتغل فعلًا:** G-04 ثم G-01 ثم C-10 ثم G-02 (بعد قرار Basem) ثم G-03.
3. **متانة الـ IPC:** G-07 وG-09 وG-10 وG-11 وبنود M-01 إلى M-18.
4. **C#:** C-01 وC-03 وC-16 وC-17 ثم C-06 وC-06b وC-08 وC-13 وC-18/C-19.
5. **الـ installer:** P-01 وP-02 وP-04.
6. **الـ Rust port:** fixtures مشتركة أولًا (R-05 وR-02 وR-03)، بعدين providers (R-01)، بعدين `media` (M5)، بعدين `launcher-ui` (M6)، بعدين M7.
7. **التوثيق:** القسم 8.

**معيار القبول لكل مرحلة:** build بدون warnings، وعدد الاختبارات لا ينقص، وأرقام قياس حقيقية (A/B للـ ping، Private Working Set، CPU)، وتقرير بيفرّق بين اتبنى واتجرّب واتفترض، وتقف للمراجعة.

---

## 11) اللي لسه يحتاج مراجعة

راجع القائمة في القسم 0 ("لم يتم قراءته"). أولوياتها: `tray.rs` (مسار الخروج والـ Guard active)، `guard-cli`، `core/guard/telemetry.rs`، `SteamIdResolver` و`Media/*` (باقي الـ sources والـ cache)، `RadialWindow` (ما فيه من استدعاء `NotifyGameStarted`)، `Infrastructure/Storage/*`، providers (`Epic` و`GOG` و`EA` و`Ubisoft` و`Registry`)، وتقارير `M0` و`M2` و`M3` و`M3_5`، وسكربتات `verify-*.ps1`.
