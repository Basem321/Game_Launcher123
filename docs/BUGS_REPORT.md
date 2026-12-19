# تقرير فحص شامل — Radial Launcher / Game Guard

> **نوع المهمة:** مراجعة كود فقط (Read-Only Audit). لم يُصلَح أي شيء، ولم يُعدَّل أي ملف كود.
> **الفرع:** `audit/full-bug-report` — **المستودع:** `Basem321/Game_Launcher123`
> **الأساس (HEAD عند بدء الفحص):** `d9cf3ac` — **تاريخ الفحص:** 2026-12-10
> **البيئة:** Windows، `cargo 1.100.0` / `rustc 1.100.0` (الـ toolchain متاح فعليًا وتم التشغيل).
> **الملف الوحيد المنشأ:** هذا التقرير. ملف PNG غير متتبع كان موجودًا مسبقًا في شجرة العمل ولم يُلمس.

## منهجية الفحص (كيف تمت القراءة)

1. قُرئت أولًا الوثائق الحاكمة الست: `AGENTS.md`، `FINAL_PLAN.md`، `docs/ARCHITECTURE.md`،
   `docs/CODEMAP.md`، `docs/PARITY_REPORT.md`، `docs/BUILD_REPORTS/PENDING_APPROVALS.md`.
2. قُرئ كل ملف مصدر في النطاق (أ–ز) **فعليًا** — التقسيم: خدمة Guard + محركاتها،
   agent/CLI/IPC/core، discovery/media، launcher-ui (Rust)، واجهة JS/HTML/CSS،
   المثبّت والسكربتات والاعتماديات وتاريخ git. تفاصيل التغطية في §7.
3. **الكود هو الحكم**؛ لم يُعتمد على التقارير السابقة («اتصلح») ولا على الاختبارات كدليل صحة.
4. كل بند له دليل من الكود: مسار + أسطر + مقتطف (<10 أسطر). ما لم يوجد له دليل حُذف.
5. التصنيف صارم: **مؤكد من الكود** = السلوك يتبع مباشرة من النص المقروء؛
   **مشتبه فيه (يحتاج تشغيل)** = آلية الكود مؤكدة لكن الأثر/الاستغلال يحتاج تشغيلًا حيًا.
6. لم تُكتب أي قيمة سرّية في هذا التقرير. فحص الأسرار يذكر المكان والنوع والطول فقط (§6).

---

## 1. ملخص تنفيذي

- **إجمالي البنود الموثقة بالأدلة:** 142 بندًا
  (Critical: 2 · High: 10 · Medium: 59 · Low: 66 · Info: 5)
- **مؤكد من الكود كليًا أو جزئيًا:** 139 بندًا (101 مؤكد نقي + 38 آليته مؤكدة وأثره مشتبه) ·
  **مشتبه نقي (يحتاج تشغيل):** 3 بنود

### أخطر 5 بنود

| # | البند | لماذا هو الأخطر |
|---|---|---|
| 1 | **BUG-001** — فشل الـ rollback لا يعاد مرارًا أبدًا من الـ watchdog | خدمة معطّلة أو عملية معلّقة تبقى كذلك **إلى أجل غير مسمى** رغم أن الخدمة حية وتكتب سجلًا طبيعيًا |
| 2 | **BUG-090** — كتابات `settings.json`/`features.json` غير ذرّية متعددة الكتّاب | انقطاع كهرباء أثناء كتابة واحدة يمسح الإعدادات **ومفاتيح DPAPI** بصمت، والتحميل التالي يعيد التفعيلات الخطرة افتراضيًا |
| 3 | **BUG-126** — المثبّت ينسخ الثنائيات فوق خدمة شغّالة قبل إيقافها | ترقية بـ Guard مفعّل قد تنتهي بثنائيات مختلطة إصدارات أو Setup منهار بعد الكتابة فوق الخدمة |
| 4 | **BUG-087 + BUG-103/104** — سطح تنفيذ أوامر Tauri مفتوح + CSP بـ `unsafe-inline` | أي حقن HTML/JS في الواجهة يتحول إلى تنفيذ كود كمستخدم عبر `launch_game` وغيرها |
| 5 | **BUG-003** — `journal.json` تالف = قفل دائم، و`.bak` لا يُقرأ أبدًا | تلف ملف واحد يوقف Guard كليًا حتى يتدخل مسؤول يدويًا بـ force-clear فيتخلى عن الإصلاحات أصلًا |

### ما تم تشغيله فعليًا (المخرجات الحقيقية)

| الأمر | النتيجة |
|---|---|
| `cargo fmt --all -- --check` | **ناجح** — `FMT_EXIT=0` (لا فروق تنسيق) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **ناجح** — `CLIPPY_EXIT=0`، `Finished dev profile` في 1m14s، صفر أخطاء/تحذيرات |
| `cargo test --workspace --release` | **ناجح** — **279 passed، 0 failed** (`TEST_EXIT=0`)، بناء release في 6m04s. ملاحظة: `AGENTS.md` يقول «267 tests» — الرقم الفعلي عند HEAD هو 279 |
| `powershell -File .\tools\check-line-limits.ps1` | **ناجح** — `PASS: All Rust and non-vendored JS files under crates/ are <= 299 lines` |
| `cargo audit` / `cargo deny` | **غير متاحين** في البيئة (`cargo-audit: NOT AVAILABLE`) — لم تُدَّعَ أي نتيجة CVE؛ الاعتماديات فُحصت قراءةً فقط (BUG-140) |
| `gh` (GitHub CLI) | **غير متاح** (`gh is not recognized`) — فُتح الـ PR عبر واجهة git/API البديلة وذُكر في وصف التسليم §10 |

> نجاح الاختبارات لا ينفي البنود أدناه: معظمها في مسارات حية (خدمة LocalSystem،
> انقطاع كهرباء، سباقات، تلف ملفات) لا تغطيها اختبارات الوحدة، وبعض البنود
> (BUG-088/089) تخص ضعف الاختبارات نفسها.

### ما لم يُفحص / ما لم يُشغَّل

- **لم يُشغَّل حيًا على Windows:** تثبيت `Setup.exe` فعلي، تقييد شبكة أثناء لعبة حقيقية،
  النقر عبر Tauri فوق لعبة حقيقية، فكّ DPAPI على ملف حقيقي من C# المؤرشف، سلوك SCM
  عند مهلة إيقاف طويلة. كل هذه مُصنّفة «مشتبه» حيث وردت (§8).
- **غير مقروء:** ملفات `spikes/` الأربعة (`spike01/05/06/07/src/main.rs`) — ليست ضمن
  أعضاء الـ workspace ولا ضمن نطاق الطلب (أ–ز)؛ قُرئت `Cargo.toml` الخاصة بها فقط.
  ملفات بيانات `assets/data/*.json` قُرئت عبر الاختبارات والكود المستهلك لا حرفيًا بكاملها.
  `Cargo.lock` (483 حزمة) فُكّك كاملًا برمجيًا (أسماء/إصدارات) لا سطرًا سطرًا.
  `ui/hls.min.js` (412KB، سطر واحد مُصغّر) فُحص هيكليًا (إصدار/حجم/مواضع التحميل) لا دلاليًا.
- **فرع `archive/csharp-final` / وسم `csharp-final` المذكوران في `AGENTS.md` غير موجودين
  في هذا الـ clone** (لا tags محلية؛ `origin` فيه `main` فقط). تاريخ C# متاح فقط عبر
  أسلاف `main` قبل `fcf18c0`. فحص الأسرار التاريخي محدود بذلك (§6).

---

## 2. جدول الفهرس

> الشدة: **Critical** = يترك النظام متغيرًا أو يفقد بيانات أو تصعيد صلاحيات ·
> **High** · **Medium** · **Low** · **Info**

| ID | الشدة | الفئة | الملف:السطر | الحالة | ملخص |
|---|---|---|---|---|---|
<!-- INDEX -->
| BUG-001 | Critical | الاسترجاع والاتساق | `guard-service/src/engine/rollback.rs:5-18,82-85` | مؤكد | فشل rollback لا retry من watchdog |
| BUG-002 | High | الاسترجاع/الإيقاف | `guard-service/src/main.rs:195-214` | مؤكد/مشتبه | StopPending بعد joins غير محدودة |
| BUG-003 | High | الاسترجاع/البيانات | `guard-service/src/engine.rs:105-127,228-243` | مؤكد | journal تالف يقفل Guard و.bak ميت |
| BUG-004 | Low | معالجة أخطاء | `guard-service/src/engine/session.rs:97-203` | مؤكد | persist مهمل بعد restored؛ تباعد ذاكرة/قرص |
| BUG-005 | Low | منطق/حالة | `guard-service/src/engine/session.rs:259-270` | مؤكد | Off يقرّ نجاحًا زائفًا عند فشل retry |
| BUG-006 | Medium | تزامن/أداء | `guard-service/src/engine/session.rs:80-94,213-234` | مؤكد | قفل المحرك أثناء actuators بطيئة |
| BUG-007 | High | تعليق/أداء | `guard-service/src/actuators/qos.rs:100-135` | مشتبه | WBEM_INFINITE بلا timeout تحت القفل |
| BUG-008 | Medium | منطق/استرجاع | `guard-service/src/engine/adaptive_engine.rs:174-202` | مؤكد | RestoreOffender يحذف الحالة قبل التنفيذ |
| BUG-009 | Low | منطق | `guard-service/src/actuators/services/query.rs:63-84` | مؤكد | فشل تعداد dependents يُعامل كـ«لا معتمدين» |
| BUG-010 | Medium | منطق/أمان | `guard-service/src/telemetry/sampler.rs:88-99` | مؤكد | غياب تقرير agent = سقوط لاستشعار session-0 الأعمى |
| BUG-011 | Low | IPC | `guard-service/src/pipe_server.rs:24,113-129` | مؤكد | خمول 10s → BAD_REQUEST وقطع؛ trickle يمسك instance |
| BUG-012 | Low | أمان/IPC | `guard-service/src/pipe_server.rs:196-225` | مؤكد/مشتبه | verify_client_exe: نافذة PID + أي exe بالدليل + install_dir فارغ |
| BUG-013 | Low | منطق adaptive | `guard-service/src/adaptive/controller/degrade.rs:93-97` | مؤكد | سقف «لكل حادثة» فعليًا لكل جلسة ولا يُصفَّر |
| BUG-014 | Low | أمان/ACL | `guard-service/src/paths/security.rs:32-48` | مؤكد | فحص ACL يغفل tuning_gate و.bak |
| BUG-015 | Low | أداء/قياس | `guard-service/src/telemetry/sampler.rs:50-69` | مؤكد | دورة «1s» قد تصبح ~4s فيُحسب المعدل خطأ |
| BUG-016 | Low | أخطاء/FFI | `guard-service/src/telemetry/session.rs:61-65` (+agent) | مؤكد | lock().unwrap() في callbacks مع panic=abort |
| BUG-017 | Low | موارد | `guard-service/src/actuators/process/suspend.rs:89-101` | مؤكد | LoadLibraryW بلا FreeLibrary كل suspend/resume |
| BUG-018 | Medium | تزامن/أمان | `guard-agent/src/agent_pipe_server.rs:50-95` | مؤكد | agent أحادي الخيط يعلقه عميل مقطّر للأبد |
| BUG-019 | Medium | unsafe/FFI | `ipc/src/pipe_stream.rs:65-72` | مؤكد/مشتبه | cancel overlapped قد يحرر قبل الإكمال |
| BUG-020 | Medium | موارد | `ipc/src/pipe_server.rs:199-207` | مؤكد | panic بالمعالج يسرّب مقبض pipe |
| BUG-021 | Medium | منطق | `guard-agent/src/main.rs:21-30` | مؤكد | فشل mutex منع التكرار يُتجاهل |
| BUG-022 | Low | موارد | `guard-agent/src/pipe_client.rs:76-79` | مؤكد | تسريب مقبض عند فشل إنشاء حدث |
| BUG-023 | Medium | منطق/استرجاع | `guard-agent/src/detector/runner.rs:211-236` | مؤكد | فشل إلغاء detector بلا retry |
| BUG-024 | Medium | منطق/حالة | `guard-agent/src/detector/events.rs:31-46` | مؤكد | تعطيل Guard يقتل مشترك الأحداث نهائيًا |
| BUG-025 | Medium | تعليق/أداء | `guard-agent/src/detector/events.rs:24-46` | مؤكد | قراءة متزامنة بلا مهلة + دوران بلا نوم |
| BUG-026 | Medium | منطق | `guard-agent/src/scorer.rs:116-137` | مؤكد/مشتبه | تجاهل هوية exe عند إعادة استخدام PID |
| BUG-027 | Medium | منطق | `guard-agent/src/session_report.rs:65-90` | مؤكد | أخطاء صوت تُرسل «لا صوت» وحالة نشط قديمة |
| BUG-028 | Medium | أمان/حظر | `core/src/guard/protected.rs:146-193` | مؤكد/مشتبه | تطبيع مسار غير دلالي ومسارات None |
| BUG-029 | Low | منطق | `core/src/guard/protected.rs:135-214` | مؤكد/مشتبه | 8.3 يهرب وبادئات عريضة تحمي أبرياء |
| BUG-030 | Low | منطق/أمان | `core/src/guard/policy.rs:114-152` | مؤكد | مفاتيح dependents هشة وسياسات registry بلا بوابة |
| BUG-031 | Low | منطق | `core/src/guard/policy.rs:187-221` | مؤكد | exe غير مُنقّى واجتماع suspend+throttle |
| BUG-032 | Low | منطق/أخطاء | `core/src/guard/profile.rs:145-188` | مؤكد/مشتبه | وراثة مستوى واحد وتأخيرات بلا سقف |
| BUG-033 | Medium | إدخال/منطق | `core/src/parsing.rs:52-111` | مؤكد | VDF بلا حد عمق ولا رموز شرطية |
| BUG-034 | Low | أداء | `core/src/naming/cleaner.rs:87-103` | مؤكد/مشتبه | naming تربيعي على مدخلات طويلة |
| BUG-035 | Low | موارد/بيانات | `guard-agent/src/library.rs:99-255` | مؤكد | تحميل JSON بلا سقف وفشل صامت |
| BUG-036 | Low | تزامن/أخطاء | `guard-agent/src/detector/foreground.rs:76-80` | مؤكد/مشتبه | lock().unwrap() بالـ tray/callback |
| BUG-037 | Low | تحقق IPC | `ipc/src/lib.rs:130-242` | مؤكد | PIDs وأسماء تمر الحارس السلكي |
| BUG-038 | Low | أمان | `ipc/src/pipe_server.rs:53-63` | مؤكد/مشتبه | SID يُلصق بـ SDDL بلا تحقق |
| BUG-039 | Low | أمان/سباق | `ipc/src/pipe_server.rs:168-193` | مشتبه | إسقاط حماية first-instance بعد أول دورة |
| BUG-040 | Low | أداء | `guard-agent/src/tray.rs:60-199` | مؤكد | مكالمات pipe تحجب خيط الواجهة |
| BUG-041 | Low | منطق | `guard-agent/src/tray.rs:47-258` | مؤكد | بروفايل tray قديم بعد التحديث |
| BUG-042 | Low | موارد/أمان | `guard-agent/src/tray/launcher.rs:6-38` | مؤكد/مشتبه | أيتام لانشر وtaskkill بلا فحص حياة |
| BUG-043 | Low | أمان | `guard-agent/src/tray/launcher.rs:44-51` | مؤكد | تنفيذ مسار guard.json بعد وجود فقط |
| BUG-044 | Low | منطق/CLI | `guard-cli/src/main.rs:34-122` | مؤكد | status-json ينجح على Error وبلا مهلة |
| BUG-045 | Low | منطق | `guard-agent/src/agent_pipe_server.rs:23-124` | مؤكد | إغلاق UI قبل قبول الخدمة وأعطال صامتة |
| BUG-046 | Low | منطق | `guard-agent/src/nt_path.rs:8-51` | مؤكد | خريطة محركات للأبد وأول هدف فقط |
| BUG-047 | Low | بيانات/أداء | `guard-agent/src/library.rs:82-172` | مؤكد | مخطط مستقبلي يفرغ وإعادة تحميل دفعات |
| BUG-048 | Low | أداء | `guard-agent/src/detector/scoring.rs:56-228` | مؤكد/مشتبه | تقييم O(P²·32) ولقطات وحدات |
| BUG-049 | Low | منطق | `core/src/emulator.rs:43-52` | مؤكد | ثقة AppID غير متسقة (0480) |
| BUG-050 | Low | منطق | `core/src/wheel.rs:38-232` | مؤكد/مشتبه | NaN وقسمة صفر ومقارنات غير نقية |
| BUG-051 | Low | بيانات | `core/src/models.rs:106-226` | مؤكد | null صريح وextra مكرر وحجوم مفتوحة |
| BUG-052 | Low | منطق | `core/src/naming/title_sanity.rs:13-28` | مؤكد | كلمات عامة ترفض عناوين شرعية |
| BUG-053 | Low | منطق | `core/src/guard/telemetry.rs:39-120` | مؤكد | محمي كمستهلك وحيد وNaN سليم |
| BUG-054 | Low | توافق | `guard-agent/src/library.rs:231-245` | مؤكد | PascalCase للعلم يُتجاهل |
| BUG-055 | Info | اختبارات | `guard-agent/src/library_tests.rs:106-122` | مؤكد | env عالمي بلا مزامنة بالاختبارات |
| BUG-056 | High | بيانات | `media/src/resolver.rs:232-234` | مؤكد | fallback لا-صورة يُخزَّن نجاح 30 يومًا |
| BUG-057 | High | بيانات | `media/src/cache.rs:166-176` | مؤكد | كاش وسائط غير ذري وبلا مزامنة |
| BUG-058 | Medium | بيانات/تزامن | `discovery/src/scan_service.rs:113-127` | مؤكد/مشتبه | tmp ثابت مشترك بلا fsync |
| BUG-059 | Medium | شبكة/أداء | `media/src/models.rs:194-214` | مؤكد | بلا مهلة قراءة وAgent جديد لكل طلب |
| BUG-060 | Medium | أخطاء/بيانات | `media/src/models.rs:217-229` | مؤكد | جسم فارغ خطأً → NotFound 7 أيام |
| BUG-061 | Medium | شبكة | `media/src/sources/mod.rs:61-81` | مؤكد | 400/401/403 ‏InvalidKey وRetry-After مهمل |
| BUG-062 | Medium | منطق/موارد | `media/src/sources/igdb.rs:41-242` | مؤكد | توكن IGDB مرتبط بـ id فقط وتسريب طوابع |
| BUG-063 | Medium | بيانات | `media/src/sources/steam.rs:13-180` | مؤكد | hero/logo مختلقان يحجبان البدائل |
| BUG-064 | Medium | منطق | `discovery/src/dedup.rs:100-164` | مؤكد | علامات شبحية من لعبة مسقطة |
| BUG-065 | Low | منطق | `discovery/src/dedup.rs:128-164` | مؤكد/مشتبه | تميّز رسمي بنصوص خام وأول حامل فقط |
| BUG-066 | Medium | أمان بيانات | `discovery/src/providers/steam.rs:78` | مؤكد | مسارات manifests تهرب من مجلد التثبيت |
| BUG-067 | Medium | حقن URI | `discovery/src/providers/epic.rs:56` | مؤكد | معرّفات متاجر بلا تعقيم وبلا فحص وجود |
| BUG-068 | Medium | منطق | `discovery/src/providers/folder_scan.rs:188-254` | مؤكد | .url/.bat كألعاب وحارس ويندوز يُخدع |
| BUG-069 | Medium | منطق/تعليق | `discovery/src/providers/lnk.rs:13-34` | مؤكد/مشتبه | ShellLink يسقط على MTA وUNC يعلّق |
| BUG-070 | Medium | موارد | `discovery/src/scan_service.rs:26-98` | مؤكد | خيوط زومبي بلا إلغاء وفجوات حفظ |
| BUG-071 | Medium | منطق | `discovery/src/providers/battlenet.rs:96-108` | مؤكد | مطابقة HashMap غير حتمية |
| BUG-072 | Medium | منطق | `discovery/.../registry_provider.rs:48-221` | مؤكد | EA substring وGit بالداخل وDisplayIcon |
| BUG-073 | Medium | منطق | `discovery/src/providers/common.rs:119-227` | مؤكد | الأكبر يفوز ومجلد *.exe مرشح |
| BUG-074 | Medium | أمان/شبكة | `media/src/sources/proxy.rs:12-61` | مؤكد/مشتبه | proxy وروابط صور بلا تحقق مخطط |
| BUG-075 | Low | أمان | `media/src/sources/sgdb.rs:23-89` | مؤكد/مشتبه | حقن override id وفيض i32 |
| BUG-076 | Low | أداء/بيانات | `media/src/sources/igdb_mapper.rs:36-75` | مؤكد | مصفوفات مرشحين بلا سقف |
| BUG-077 | Low | شبكة | `media/src/sources/steam.rs:43-46` | مؤكد | أول ≥400 يجهض بقية المرشحين |
| BUG-078 | Low | بيانات | `media/src/failure_cache.rs:34-153` | مؤكد | طوابع مستقبلية وأنواع مجهولة ونمو |
| BUG-079 | Low | منطق | `media/src/time.rs:65-90` | مؤكد/مشتبه | إزاحات تُرمى وpanic محتمل بكسر |
| BUG-080 | Low | بيانات | `media/src/resolver_merge.rs:5-42` | مؤكد | دمج يسقط حقولًا وتجاوز يمسح معرّفات |
| BUG-081 | Low | أداء | `discovery/src/dedup.rs:35-46` | مؤكد | COM لكل مرشح وseen خطية وjunctions |
| BUG-082 | Low | بيانات | `discovery/src/scan_service.rs:100-111` | مؤكد | كاش مكتبة تالف يُدهس وسجل بلا سقف |
| BUG-083 | Low | منطق | `discovery/src/providers/steam.rs:54-77` | مؤكد | stateflags fail-open وManual ينتحل |
| BUG-084 | Info | توثيق | `media/src/resolver.rs:138-168` | مؤكد/مشتبه | ترتيب IGDB قبل Proxy مخالف للعقد |
| BUG-085 | Medium | اختبارات | `media/tests/support/mod.rs:29-55` | مؤكد | محاكي يُقنّع الطلبات الخاطئة |
| BUG-086 | Medium | اختبارات | `discovery/src/scan_service.rs:171-213` | مؤكد | بيئة حقيقية ومسارات ثابتة وفجوات |
| BUG-087 | High | أمان | `launcher-ui/src/library_launch.rs:47-283` | مؤكد | launch_game تنفيذ تعسفي للواجهة |
| BUG-088 | High | أمان | `launcher-ui/src/library_launch.rs:125-151` | مؤكد | سطح مسارات Tauri غير مقيد |
| BUG-089 | High | أسرار/DPAPI | `launcher-ui/src/media_dpapi.rs:43-114` | مؤكد | فشل فك صامت وسقوط وإحياء مفاتيح |
| BUG-090 | Critical | بيانات | `launcher-ui/src/launcher_settings.rs:66-145` | مؤكد | settings غير ذرية متعددة الكتّاب |
| BUG-091 | Medium | أمان | `launcher-ui/src/settings_commands.rs:18-26` | مؤكد | تصعيد ذاتي للأعلام وبوابة غير متسقة |
| BUG-092 | Medium | أداء | `launcher-ui/src/playtime.rs:39-105` | مؤكد/مشتبه | خيط لكل إطلاق واستطلاع لقطة كاملة |
| BUG-093 | Medium | بيانات/تزامن | `launcher-ui/src/playtime.rs:145-173` | مؤكد | سباق tmp ثابت وتصفير عند التلف |
| BUG-094 | Medium | موارد | `launcher-ui/src/audio.rs:201-213` | مؤكد | قناة وحلقات صوت بلا سقف |
| BUG-095 | Medium | تزامن | `launcher-ui/src/audio_worker.rs:139-159` | مؤكد | انتظار fade مسقط وفشل صامت |
| BUG-096 | Medium | تعليق | `launcher-ui/src/audio.rs:201-213` | مؤكد/مشتبه | تهيئة صوت بلا مهلة وفشل مخزَّن للأبد |
| BUG-097 | Medium | منطق | `launcher-ui/src/tray_hotkey.rs:40-112` | مؤكد | اختصار افتراضي صامت ومفتاح عارٍ |
| BUG-098 | Medium | تزامن/موارد | `launcher-ui/src/tray_hotkey.rs:34-133` | مؤكد | single-instance مشروط وتسريب نافذة |
| BUG-099 | Low | موارد | `launcher-ui/src/voice_commands.rs:20-105` | مؤكد/مشتبه | يتامى PowerShell وقفل أثناء استطلاع |
| BUG-100 | Low | موارد | `launcher-ui/src/icon_commands.rs:16-50` | مؤكد | قراءة بلا سقف وكاش للأبد |
| BUG-101 | Low | موارد | `launcher-ui/src/shell_cli.rs:125-141` | مؤكد | تسريب HKEY عند فشل set_value |
| BUG-102 | Low | منطق | `launcher-ui/src/p8_features.rs:27-35` | مؤكد/مشتبه | hex panic وهروب ناقص وسباقات صغيرة |
| BUG-103 | Medium | أمان | `launcher-ui/tauri.conf.json:30` | مؤكد | CSP ‏unsafe-inline وhttps مفتوح |
| BUG-104 | Medium | أمان | `launcher-ui/tauri.conf.json:10` | مؤكد | جسر Tauri بلا allowlist |
| BUG-105 | Low | أمان | `launcher-ui/ui/index.html:100` | مؤكد | iframe hero بلا sandbox |
| BUG-106 | Medium | أمان | `launcher-ui/ui/modules/theme.js:76-80` | مؤكد/مشتبه | toMediaUrl يمرّر data/blob/https |
| BUG-107 | Low | أمان | `launcher-ui/ui/modules/hero-media.js:105` | مؤكد/مشتبه | تهرب ناقص بمغرق HTML |
| BUG-108 | Medium | أمان | `launcher-ui/ui/hero.html:1046-1057` | مؤكد | معرّفات YouTube غير معقمة |
| BUG-109 | Low | أمان | `launcher-ui/ui/hero.html:600-917` | مؤكد | أصل substring وأوامر '*' |
| BUG-110 | Info | مكتبة | `launcher-ui/ui/hls.min.js:1` | مؤكد | HLS مورد بلا سلامة وبلا تقييد مضيف |
| BUG-111 | Medium | عقد واجهة | `launcher-ui/ui/hero.html:526-531` | مؤكد | إشعار fullscreen ميت في Tauri |
| BUG-112 | Medium | سباقات | `launcher-ui/ui/hero.html:989-1178` | مؤكد/مشتبه | stopVideo لا يلغي تحديثًا معلقًا |
| BUG-113 | Low | عقد/حالة | `launcher-ui/ui/hero_adapter.js:5-44` | مؤكد/مشتبه | حمولة معلقة وأيقونة قديمة وحقول ميتة |
| BUG-114 | Medium | موارد/سباق | `launcher-ui/ui/app.js:225-281` | مؤكد | pollGamepad بلا إلغاء ولا حارس |
| BUG-115 | Medium | سباقات | `launcher-ui/ui/modules/navigation.js:38-61` | مؤكد | launchGame بلا حارس إعادة دخول |
| BUG-116 | Medium | سباقات حالة | `launcher-ui/ui/modules/navigation.js:98-193` | مؤكد | دوران يدهس الاختيار وعلم يعلق |
| BUG-117 | Medium | سباقات حالة | `launcher-ui/ui/modules/guard-panel.js:60-98` | مؤكد | لوحة Guard بلا تسلسل ردود |
| BUG-118 | Medium | منطق واجهة | `launcher-ui/ui/app.js:113-223` | مؤكد | Enter مزدوج وasync بلا catch وkeyup |
| BUG-119 | Low | أداء/حالة | `launcher-ui/ui/modules/wheel-render.js:31-71` | مؤكد/مشتبه | رندر كامل لكل أيقونة وهوفير عالق |
| BUG-120 | Low | أخطاء | `launcher-ui/ui/hero_adapter.js:45-48` | مؤكد | نار-وانسَ وتفكيك null |
| BUG-121 | Medium | موارد | `launcher-ui/ui/modules/state.js:7-32` | مؤكد | كاشات وتاريخ بلا سقف وسالب للأبد |
| BUG-122 | Medium | إتاحة | `launcher-ui/ui/styles.css:171-468` | مؤكد | أهداف دون 40px |
| BUG-123 | Medium | إتاحة | `launcher-ui/ui/modules/wheel-render.js:241-268` | مؤكد | pointer-only وبلا إدارة تركيز |
| BUG-124 | Low | إتاحة | `launcher-ui/ui/index.html:22-156` | مؤكد | tablist/cinematic/نصوص/حركة |
| BUG-125 | High | أمان/تصعيد | `installer/RadialSetup.iss:86-88` | مشتبه | powershell.exe غير مؤهل بالمثبّت |
| BUG-126 | High | مثبّت | `installer/RadialSetup.iss:49-102` | مؤكد/مشتبه | نسخ فوق خدمة شغالة قبل إيقافها |
| BUG-127 | Medium | مثبّت | `installer/install.ps1:72-196` | مؤكد/مشتبه | فشل منتصف يترك خدمة مختلطة |
| BUG-128 | Medium | مثبّت | `installer/uninstall.ps1:55-69` | مؤكد | إزالة مرفوضة تقتل agent للأبد |
| BUG-129 | Medium | مثبّت | `installer/uninstall.ps1:89-125` | مؤكد | جمـود بعد حذف الخدمة وحذف {app} |
| BUG-130 | Medium | مثبّت/ACL | `installer/install.ps1:120-145` | مشتبه | زرع مسبق لا يُعاد تقسيته |
| BUG-131 | Medium | أمان proxy | `proxy/worker.js:36-356` | مؤكد | محلّل مفتوح ينفق حصة المالك |
| BUG-132 | Low | منطق | `proxy/worker.js:319-333` | مؤكد | محدد معدل غير ذري per-PoP |
| BUG-133 | Low | سلامة | `proxy/worker.js:48-242` | مؤكد/مشتبه | مفتاح كاش يتجاهل مرشحين وتوكن public |
| BUG-134 | Low | أمان | `installer/verify-m1.ps1:5-151` | مؤكد/مشتبه | مسارات TEMP ثابتة بسكربتات مرفوعة |
| BUG-135 | Low | أمان | `scripts/admin/elevated-install.ps1:24-30` | مؤكد | تنفيذ كود مستودع قابل للكتابة مرفوعًا |
| BUG-136 | Low | أسرار | `.gitignore:13-21` | مؤكد | فجوات أنماط أسرار مستقبلية |
| BUG-137 | Low | مثبّت | `installer/install.ps1:198-200` | مؤكد/مشتبه | agent يبدأ بهوية المسؤول |
| BUG-138 | Low | مثبّت | `installer/install.ps1:178-183` | مشتبه | اقتباس هش بمسارات ذات مسافة |
| BUG-139 | Low | أمان | `scripts/admin/calibrate-tuning.ps1:18-73` | مؤكد | بلا Requires وبلا فحص ACL |
| BUG-140 | Low | اعتماديات | `Cargo.lock:1-4551` | مؤكد | ازدواج/قدم وبلا --locked (لا CVE) |
| BUG-141 | Info | سكربتات | `scripts/user/adaptive-tuning-ab.ps1:63-69` | مؤكد | Invoke-Expression لسلاسل مشغل |
| BUG-142 | Info | بناء | `crates/media/src/lib.rs:8-22` | مؤكد | clone جديدة لا تُبنى دون نسخ Secrets |
---

## 3. البنود التفصيلية

### BUG-001 — فشل الـ rollback لا يُعاد محاولته أبدًا من الـ watchdog؛ النظام يبقى متغيرًا إلى أجل غير مسمى
- **الشدة:** Critical · **الفئة:** الاسترجاع والاتساق · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-service/src/engine/rollback.rs:5-18, 82-85, 89-113`
- **الوصف:** `rollback_active()` تسحب الـ journal بـ `take()` وتمسح الطوابع الزمنية قبل أي استرجاع. إن فشل أي تغيير، يُحفظ المتبقي على القرص ويُعاد الخطأ للمستدعي — لكن الـ watchdog (`rollback_after_agent_disconnect_at`) يخرج فورًا عندما `active_journal == None`، وقبل حتى فحص TTL. لا retry دوري إطلاقًا.
- **سيناريو الإعادة:** أثناء Off يدوي أو انقطاع agent أو TTL يفشل استرجاع واحد عابرًا (خطأ WMI في QoS، مهلة بدء خدمة). تُحفظ التغييرات الفاشلة في `journal.json` وتُردّ الأخطاء مرة واحدة. كل tick لاحق (كل 5 ثوانٍ) يصطدم بالخروج المبكر. لا شيء يتحرك حتى يرسل أحدهم `Off`/`Recover`/`GameStarted` جديدًا أو تُعاد تشغيل الخدمة — وهذه الأحداث قد لا تقع أبدًا.
- **الأثر على المستخدم:** خدمة معطّلة تبقى معطّلة، عملية معلّقة تبقى معلّقة (`NtSuspendProcess`)، سياسة QoS تبقى مطبقة — بصمت، وبعد أن ظن المستخدم أن Guard توقف.
- **الدليل:**
```rust
pub fn rollback_active(&mut self) -> Vec<String> {
    self.finish_adaptive_session();
    let Some(mut journal) = self.active_journal.take() else {
        if let Some(telemetry) = &self.telemetry {
            telemetry.set_session_active(false);
        }
        return Vec::new();
    };
    self.agent_last_seen = None;
    self.session_started = None;
```
```rust
pub(super) fn rollback_after_agent_disconnect_at(&mut self, now: Instant) -> Vec<String> {
    let Some(journal) = &self.active_journal else {
        return Vec::new();
    };
```
- **الإصلاح المقترح:** عند فشل rollback ابقِ/أعد تحميل الـ journal على القرص في مسار watchdog (أعد قراءة `journal.json` دوريًا عند `active_journal == None`) أو لا تسحب النسخة الحية بـ `take()` إلا عند النجاح الكامل؛ أعد المحاولة مع backoff وسجّل كل محاولة.
- **اختبار مقترح:** journal فيه تغيير غير قابل للاسترجاع مؤقتًا (خدمة وهمية) → نفّذ rollout فاشل → تأكد أن tick الـ watchdog اللاحق يعيد المحاولة وينجح عند زوال العائق، دون أي طلب جديد.

### BUG-002 — إيقاف الخدمة: `StopPending` يُبلَّغ فقط بعد joins غير محدودة، وفشل التبليغ يتخطى الـ rollback
- **الشدة:** High · **الفئة:** الاسترجاع والاتساق/الإتاحة · **الحالة:** مؤكد (الترتيب) / مشتبه (مهلة SCM)
- **المكان:** `crates/guard-service/src/main.rs:188-221` (والمسار المبكر `:110-132`)
- **الوصف:** ترتيب الإيقاف: انتظار `run_pipe_loop` ← join الـ watchdog ← join الـ events pipe ← `telem.stop()` ← `kernel_process.stop()` ← **عندها فقط** `StopPending` (checkpoint 2، wait_hint ‏30s) ← rollback. كل الـ joins غير محدودة زمنيًا، والـ checkpoint لا يتقدم أبدًا أثناء الـ rollback ذاته. أسوأ: استدعاء `set_service_status(StopPending)` منتهٍ بـ `?` — فشله يُنهي `run_service` **قبل** سطر الـ rollback أصلًا.
- **سيناريو الإعادة:** إيقاف/إيقاف تشغيل بينما الـ watchdog داخل `adaptive_tick` طويلة، أو عميل pipe تقطّر بايتات (BUG-011) ممسكًا بـ instance، أو WMI معلق (BUG-007). الـ joins لا تنتهي → `StopPending` لا يصل SCM أبدًا ضمن المهلة → SCM يعلن التعليق وقد يقتل العملية أثناء استرجاع نصف مكتمل؛ أو فشل عابر واحد في واجهة الحالة فيتخطى الـ rollback كليًا حتى الإقلاع التالي.
- **الأثر:** عند Shutdown حقيقي قد تُقتل الخدمة قبل إلغاء تعليق العمليات/إرجاع الخدمات إلى حالها؛ الاعتماد كليًا على استرجاع الإقلاع التالي الذي قد لا يقع قبل إعادة تشغيل Windows.
- **الدليل:**
```rust
watchdog_stop.store(true, Ordering::Relaxed);
let _ = watchdog.join();
let _ = events_pipe_handle.join();
telem.stop();
kernel_process.stop();

// Report StopPending while rollback runs; SCM otherwise assumes the stop
// is hung once the default wait hint expires.
status_handle.set_service_status(ServiceStatus {
    ...current_state: ServiceState::StopPending, checkpoint: 2, ...
})?;

// Ensure any active session is cleanly rolled back on service stop/shutdown.
let errs = engine.lock().unwrap().rollback_for_service_stop();
```
- **الإصلاح المقترح:** بلّغ `StopPending` فور استلام Stop وقبل أي join، وتقدّم بالـ checkpoint أثناء الـ rollback، واجعل فشل التبليغ غير قاتل للـ rollback (سجّل واستمر)، واستخدم joins محدودة الزمن مع مسار rollback عند التجاوز.
- **اختبار مقترح:** خدمة تجريبية بحيثية WMI معلقة مُدخلة قسرًا → اطلب Stop → تأكد زمنيًا أن `StopPending` وصل SCM قبل انتهاء أي join، وأن الـ rollback نُفّذ رغم فشل تبليغ حالة مُحقن.

### BUG-003 — `journal.json` تالف يقفل Guard نهائيًا؛ `.bak` لا يُقرأ أبدًا ولا يُحذف، وقد يكون قديمًا أو جزئيًا
- **الشدة:** High · **الفئة:** الاسترجاع والاتساق/البيانات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-service/src/engine.rs:105-127, 228-243`؛ `engine/rollback.rs:26-32`؛ `engine/recovery.rs:58-67`؛ `engine/session.rs:33-41`
- **الوصف:** عند فساد `journal.json` ينسخ الكود الملف التالف إلى `.bak` **فقط إن لم يوجد `.bak`**، يتركه كما هو، ويخرج دون محاولة أي استرجاع. الغالب أن `.bak` موجود أصلًا (لأن `persist_journal` يكتب اللقطة السابقة هناك عند كل حفظ) فيكتفي برسالة «backup already exists» المضللة. لا يوجد في المستودع كله أي قراءة لـ `journal.json.bak` (بحث شامل) ولا أي حذف له بعد نجاح rollback. `fs::copy` المستعمل غير ذري: انهيار أثناء النسخ يترك `.bak` جزئيًا يمنع أي حفظ لاحق. و`persist_journal` ينسخ الملف الحالي إلى `.bak` **دون التحقق منه** (بخلاف `save_profiles`)، فjournal تالف يدويًا يدهس آخر نسخة سليمة عند أول persist تالٍ.
- **سيناريو الإعادة:** اقطع/أفسد بايتات من `journal.json` أثناء جلسة نشطة (أو انقطاع كهرباء في لحظة كتابة غير ذرية خارج الخدمة). الإقلاع التالي: «CORRUPT … backup already exists» ثم كل `GameStarted` يرد `ROLLBACK_PENDING` للأبد. المخرج الوحيد `RecoverForceClear` (يتطلب elevated) الذي **يُسقط التغييرات أصلًا** بدل استرجاعها.
- **الأثر:** قفل تفعيل كامل دائم بسبب ملف واحد؛ وخيار الاسترداد الوحيد هو التخلي عن إرجاع النظام لحالته الأصلية. والنصيحة الضمنية («عندنا backup») كاذبة عمليًا.
- **الدليل:**
```rust
let Ok(journal) = serde_json::from_str::<Journal>(&raw) else {
    let backup = self.paths.journal_file.with_extension("json.bak");
    let message = if !backup.exists() {
        match fs::copy(&self.paths.journal_file, &backup) {
            Ok(_) => format!("CORRUPT journal.json found on startup; leaving intact and preserving {}", backup.display()),
            ...
        }
    } else {
        "CORRUPT journal.json found on startup; leaving intact (backup already exists)".to_string()
    };
    log_msg(&self.paths.log_file, &message);
    return;
};
```
- **الإصلاح المقترح:** عند فساد الأساسي: تحقق من `.bak` (طابق schema/جلسة)، استرجعه أو على الأقل اعرض محتواه في التحذير واجعل `Status` يُبلّغ بحالة «فاسد-غير-قابل-للاسترجاع» بوضوح؛ احفظ `.bak` بـ `write_atomic_fsync`، تحقق من صلاحية النسخة قبل دهسها، واحذف `.bak` مع نجاح rollback (أو أعد تسميته مؤرشفًا).
- **اختبار مقترح:** journal سليم بلقطتين متتاليتين (A ثم B) → أفسد الأساسي → تأكد أن الإقلاع يستنتج أن `.bak` = A (أقدم بتغيير واحد) ويُبلّغ بذلك صراحة بدل «already exists»، وأنه لا يُدهس `.bak` سليم عند persist تالٍ.

### BUG-004 — فشل `persist_journal` بعد «مسترجَع» يُبتلع في كل المواضع؛ تباعد صامت بين الذاكرة والقرص
- **الشدة:** Low · **الفئة:** معالجة الأخطاء/الاتساق · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-service/src/engine/session.rs:97-100, 138-141, 170-173, 200-203`؛ `engine/adaptive_actuate.rs:205-213`؛ `engine.rs:239-242`؛ `engine/status.rs:122-128, 161-171`
- **الوصف:** (أ) في فروع `ApplyFailure::Restored` الأربعة: يُسحب التغيير من الذاكرة ثم `let _ = self.persist_journal(&journal)` — فشل الحفظ لا يُسجَّل ولا يظهر للمستخدم؛ إن انهارت الخدمة في هذه النافذة أُعيد تشغيل تغيير كان قد أُلغي بنجاح (غالبًا idempotent فالخطورة منخفضة). (ب) `restore_adaptive_action` يرد `true` حتى لو فشل persist التنظيف (يُسجَّل فقط). (ج) `persist_journal` يكتب الأساسي ثم `.bak` لأول مرة: فشل الثاني يجعل الكاتب يظن الكل فشل فيسحب تغييرًا **مكتوبًا فعلًا** على القرص (`push_and_sync` يفعل pop عند الخطأ). (د) `add_user_protected/throttle` يعدّلان الذاكرة قبل الحفظ ويُبقيان التعديل بعد `SAVE_FAILED`.
- **سيناريو الإعادة:** املأ قرص `%ProgramData%` أو امنع الكتابة لحظة `push_and_sync` بعد تطبيق ناجح: التغيير مطبق ومجله على القرص أصلًا لكن الذاكرة تخلو منه → rollback عند انتهاء الجلسة لن يرجعه (يُرجَع عند استرجاع الإقلاع فقط إن نجا الـ journal).
- **الدليل:**
```rust
ApplyFailure::Restored(e) => {
    journal.changes.pop();
    let _ = self.persist_journal(&journal);
    notes.push(format!("service {name} skipped: {e}"));
}
```
- **الإصلاح المقترح:** عامل كل persist فاشل كخطأ مرئي: أضفه للـ notes والأخطاء المردودة، ولا تسحب من الذاكرة إلا بعد تأكد الحفظ؛ في `add_user_*` تراجع عن التعديل عند فشل الحفظ أو أعد تحميل الملف.
- **اختبار مقترح:** حقن فشل كتابة (دليل للقراءة فقط) عند أول `persist` بعد استرجاع ناجح → تأكد أن الرد يحمل الخطأ وأن الذاكرة والقرص متطابقان.

### BUG-005 — زرّ Off (اليدوي) يقرّ «Guard already inactive» حتى عندما يفشل الـ retry أو الـ journal تالف
- **الشدة:** Low · **الفئة:** منطق/حالة · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-service/src/engine/session.rs:259-270`
- **الوصف:** عند عدم وجود جلسة حية يستدعي `on_game_stopped` الـ `recover_open_journal()` ثم يرد `Ack "Guard already inactive"` دون النظر في النتيجة — بخلاف `recovery::recover` التي ترد `ROLLBACK_PENDING` بصواب. بعد فشل rollback (BUG-001) أو مع journal تالف يظن المستخدم/الواجهة أن كل شيء نُظّف بينما التغييرات والـ journal باقيان.
- **الدليل:**
```rust
if self.active_journal.is_none() {
    self.recover_open_journal();
    if let Some(telemetry) = &self.telemetry {
        telemetry.set_session_active(false);
    }
    return Response::Ack { message: "Guard already inactive".into() };
}
```
- **الإصلاح المقترح:** تحقق بعد المحاولة: إن بقي `journal.json` أعد `Error ROLLBACK_PENDING` مثل `recovery::recover`.
- **اختبار مقترح:** journal غير قابل للاسترجاع على القرص ولا جلسة حية → أرسل `Off` → توقع خطأ لا Ack.

### BUG-006 — قفل المحرك (engine Mutex) يُمسك أثناء actuators بطيئة؛ إلغاء Off فحصه بين الأفعال فقط
- **الشدة:** Medium · **الفئة:** التزامن/الأداء · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-service/src/engine/session.rs:80-94, 213-234`؛ `main.rs:167-185`؛ `pipe_server.rs:141-189`؛ `actuators/services/mutation.rs:102-110`
- **الوصف:** `GameStarted` كاملًا تحت `Mutex<GuardEngine>`: snapshot عمليات، تعداد معتمدي الخدمات عبر SCM، كتابات journal مُزامَنة (fsync) لكل تغيير، انتظار إيقاف خدمة حتى 6 ثوانٍ، مكالمات WMI متزامنة. طلب `Off` الواصل أثناء ذلك يضع العلم قبل القفل (صحيح) لكن **رده** يتأخر حتى ينتهي الفعل الجاري وفحص `manual_off_requested.swap(false)` بين الأفعال؛ أول فعل من جلسة متسابقة يُطبق دائمًا ثم يُسترجع. `DryRun` أيضًا يمسك القفل أثناء تعداد SCM. `Status` مُخفف بـ `try_lock` + قراءة قرصية. **ملاحظة إيجابية متحققة:** لا «تسميم علم» — `on_game_stopped` يمسح العلم تحت نفس القفل، وOff منتظر خلف GameStarted منزلق ينتهي دائمًا بحالة off.
- **سيناريو الإعادة:** جلسة تفعيل بخمس خدمات كل منها ينتظر إيقافه: heartbeat الـ agent وOff ينتظران ثوانٍ؛ الـ watchdog (نفس القفل) يتأخر؛ إن تجاوز التأخير مهلة اتصال العميل تظهر أخطاء وهمية.
- **الدليل:**
```rust
// A manual Off may arrive while an actuator is running. Finish
// the current mutation, then stop applying new actions and roll
// back the already journaled work before releasing the engine.
if self.manual_off_requested.swap(false, std::sync::atomic::Ordering::AcqRel) {
```
- **الإصلاح المقترح:** أخرج العمل البطيء (SCM/WMI/enumeration) من القفل قدر الإمكان أو اجعل `GameStarted` على مرحلتين (تخطيط تحت القفل، تنفيذ بقفل أدق)؛ افحص علم الإلغاء قبل كل actuator لا بعده فقط.
- **اختبار مقترح:** قِس زمن استجابة `Status`/`Off` أثناء محاكاة actuator نائمة 5 ثوانٍ؛ توقع ألا يتجاوز زمن الرد حدًا معلنًا.

### BUG-007 — إزالة QoS تنتظر بلا حدود (`WBEM_INFINITE`)؛ كل WMI متزامن تحت قفل المحرك بلا مهلة
- **الشدة:** High · **الفئة:** التعليق/إدارة الموارد · **الحالة:** مشتبه فيه (يحتاج تشغيل) — آلية الكود مؤكدة
- **المكان:** `crates/guard-service/src/actuators/qos.rs:100-106, 118-135` (وكل `apply/remove` في الملف)
- **الوصف:** `ExecQuery` بـ `WBEM_FLAG_RETURN_IMMEDIATELY` ثم `enumerator.Next(WBEM_INFINITE, …)` — انتظار أبدي مدمج في WMI. سياق الـ WMI لا يضبط `timeout` لأي من `ExecQuery`/`PutInstance`/`DeleteInstance`. كل هذا يجري تحت قفل المحرك (BUG-006) وفي مسارات rollback والإيقاف (BUG-002).
- **سيناريو الإعادة:** تعليق مزود WMI/QoS أثناء إلغاء جلسة: `Next` لا يعود أبدًا → المحرك ميت فعليًا (عدا Status القرصي) → إيقاف الخدمة يعلق قبل `StopPending` → عند القتل يبقى الـ journal مجدولًا للإقلاع التالي فقط.
- **الدليل:**
```rust
let hr = enumerator.Next(WBEM_INFINITE, &mut objs, &mut returned);
```
- **الإصلاح المقترح:** اضبط مهلة على سياق WMI (wbem `IWbemContext` timeout/أو استخدم `Next` بمهلة finite مع تكرار محدود) واعتبر التجاوز خطأ قابلًا لإعادة المحاولة بدل تعليق أبدي.
- **اختبار مقترح:** حيّ: علّق خدمة WMI (`Winmgmt` provider) أثناء `guard-cli off` وراقب أن الرد يعود بخطأ ضمن مهلة معلنة وأن `StopPending` يصل SCM.

### BUG-008 — «استعادة فورية» للمخالف تحذف حالة المتحكّم قبل تنفيذ الاسترجاع؛ فشل الاسترجاع لا يُعاد طلبه أبدًا
- **الشدة:** Medium · **الفئة:** منطق/استرجاع · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-service/src/engine/adaptive_engine.rs:174-202`؛ `adaptive/controller/experiment.rs:257-266`؛ `adaptive/controller/degrade.rs:46-49`
- **الوصف:** `on_user_restore`/`abort` يحذفان إجراء المتحكّم (ويعلّمان الـ exe بريئًا ويمسحان التجربة) **قبل** أن ينفذ المحرك الاسترجاع. إن فشل `restore_change` بقيت خانة الـ journal صحيحة لكن المتحكّم نسي كل شيء: طلب `RestoreOffender` الثاني يرد Ack «لا إجراء نشط»، و`ProtectApp` الثاني يرد Ack «تمت الاستعادة» — بينما الخنق/التعليق ما زال مطبقًا حتى نهاية الجلسة (قد تصل 12 ساعة TTL).
- **سيناريو الإعادة:** مستخدم يضغط «استعادة» على تطبيق مخنوق؛ WMI يفشل لحظيًا؛ الواجهة تعرض نجاحًا؛ التطبيق يبقى مخنوقًا بلا أي زر فعّال لإعادة المحاولة.
- **الدليل:**
```rust
let known = self.adaptive.as_ref()
    .is_some_and(|controller| controller.report().actions.iter().any(|a| a.id == id));
if !known {
    return Response::Ack { message: format!("no active adaptive action '{id}'") };
}
```
- **الإصلاح المقترح:** نفّذ الاسترجاع أولًا؛ لا احذف حالة المتحكّم إلا بعد نجاح مؤكد، واجعل معرفة «المعروف» تستند أيضًا لخانات الـ journal (المصدر الحقيقي للاسترجاع المعلق) لا لتقرير المتحكّم فقط.
- **اختبار مقترح:** فشل استرجاع مُحقن لمرة واحدة → طلب استعادة ثانٍ يجب أن يعيد المحاولة وينجح لا أن يرد Ack فارغًا.

### BUG-009 — فشل تعداد الخدمات المعتمدة يُفسَّر كـ«لا معتمدين» (fail-open) فيُوقَف خدمة لها معتمدون أحياء
- **الشدة:** Low · **الفئة:** منطق · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-service/src/actuators/services/query.rs:63-84, 122-124`؛ `services/mutation.rs:62-67`
- **الوصف:** `EnumDependentServicesW` عند أي خطأ (بما فيه نقص الـ buffer إذا نمت المجموعة بين مكالمة الحجم — نتيجتها مهملة بـ `let _ =` — ومكالمة الجلب) ترجع `Vec::new()`. الـ snapshot يسجل معتمدين فارغين ويستمر `disable_and_stop` في تعطيل خدمة تعتمد عليها خدمات شغالة أخرى.
- **الدليل:**
```rust
if ok.is_err() || count == 0 {
    return Vec::new();
}
```
- **الإصلاح المقترح:** أعد `Result` من التعداد؛ عند الخطأ تخطَّ الخطة لهذه الخدمة بـ note صريح (fail-closed) بدل «لا معتمدين».
- **اختبار مقترح:** mock SCM يفشل في مكالمة الجلب → تأكد أن الخطة تستبعد الخدمة مع تحذير.

### BUG-010 — غياب/قدم تقرير الـ agent يسقط بصمت إلى استشعار سطح-جلسة-0 الأعمى (أذونات الصوت/الأمامية)
- **الشدة:** Medium · **الفئة:** منطق/أمان · **الحالة:** مؤكد من الكود (الأثر مشروط بصحة الـ agent)
- **المكان:** `crates/guard-service/src/telemetry/sampler.rs:83-99`؛ `session_feed.rs:57-69`
- **الوصف:** التقرير الطازج يُحتفظ به 5 ثوانٍ. تقرير **فارغ لكن طازج** يخنق السقوط بحق (موثق في الكود). أما تقرير **قديم/غائب** فالحل: استشعار الخدمة لسطح مكتب session-0 الذي لا يرى نافذة المستخدم الأمامية ولا جلسات صوته — يرجع فارغًا فيتعامل الاستبعاد معه كـ«مؤكد: ليس أماميًا ولا صوتيًا». تطبيق حمّال ثقيل في المقدمة يصبح مؤهلًا لتصعيد التعليق (مع تخفيف: تطبيقات الاتصال ممنوعة من التعليق أصلًا).
- **سيناريو الإعادة:** الـ agent يتعثر ثوانٍ أثناء جلسة adaptive → تقرير يبرد → sampler يسقط للاستشعار الأعمى → قرار تعليق على عملية المقدمة الصوتية نفسها التي وُجد الـ feed لحمايتها.
- **الدليل:**
```rust
let agent_context = session_feed.snapshot(Some(active_session), Instant::now());
let (foreground, audio) = match &agent_context {
    Some(context) => (context.foreground_pid, context.audio_pids.iter().copied().collect()),
    None => (probes::foreground_pid(), probes::audio_pids().into_iter().collect()),
};
```
- **الإصلاح المقترح:** عند غياب تقرير طازج اجعل الأمامية/الصوت «غير معروف» لا «لا شيء»: امنع تصعيد التعليق عند نقص المعرفة، وأبقِ آخر تقرير معروف مع وسم قدمه بدل مسحه عند 5s.
- **اختبار مقترح:** محاكاة غياب agent لثوانٍ أثناء حضوور عملية أمامية صوتية → لا قرار تعليق يجب أن يصدر.

### BUG-011 — اتصال pipe خامل 10 ثوانٍ يُجاب بـ `BAD_REQUEST` زائف ويُقطع؛ والعميل المقطّر يمسك instance إلى الأبد
- **الشدة:** Low · **الفئة:** IPC/بروتوكول · **الحالة:** مؤكد من الكود (أثر العملاء المدمجين منفي — كلٌّ منها one-shot)
- **المكان:** `crates/guard-service/src/pipe_server.rs:24, 113-130`؛ مهلة القراءة لكل `ReadFile` في `crates/ipc/src/pipe_stream.rs:41-63`
- **الوصف:** مهلة `PIPE_IO_TIMEOUT_MS=10_000` لكل عملية قراءة مفردة. اتصال خامل بين إطارين >10s يولّد `TimedOut` — لا يساوي `UnexpectedEof` ولا `Interrupted` — فيكتب الخادم إطار `BAD_REQUEST` على pipe ما زال مفتوحًا ثم يقطع الحلقة ويغلق. العكس: عميل يرسل بايتًا كل <10s يصفّر المهلة للأبد ممسكًا واحدة من 16 instance (مقيدة بثنائيات مجلد التثبيت فقط).
- **سيناريو الإعادة:** عميل دائم الاتصال مستقبلي (أو نسخة agent أقدم بمهلة نبض >10s) يفقد جلسته كل 10 ثوانٍ خمول ويتلقى إطار خطأ غير متوقع؛ وعميل مريض/خبيث بنفس المستخدم يقنن instance بلا نهاية.
- **الدليل:**
```rust
const PIPE_IO_TIMEOUT_MS: u32 = 10_000;
...
Err(error) => {
    if error.kind() != std::io::ErrorKind::UnexpectedEof
        && error.kind() != std::io::ErrorKind::Interrupted
    {
        let _ = write_frame(&mut stream, &Response::Error { code: "BAD_REQUEST".into(), ... });
    }
    break;
}
```
- **الإصلاح المقترح:** عامل `TimedOut` كإغلاق هادئ (لا إطار خطأ)، وافرض مهلة **كلية** على الإطار الواحد لا لكل بايت، و/أو مهلة خمول معلنة للعميل.
- **اختبار مقترح:** اتصال يبقى خاملًا 12 ثانية ثم يرسل إطارًا سليمًا — يجب أن يُقبل أو يُغلق بهدوء دون إطار `BAD_REQUEST` غامض.

### BUG-012 — `verify_client_exe`: نافذة إعادة استخدام PID متبقية، أي ثنائي داخل دليل التثبيت موثوق بالكامل، و`install_dir` فارغ يفتح الباب للكل
- **الشدة:** Low · **الفئة:** الأمان/تصعيد صلاحيات · **الحالة:** مؤكد (الآلية) / مشتبه (الاستغلال — مشروط مسبقًا بشدة)
- **المكان:** `crates/guard-service/src/pipe_server.rs:196-225`؛ النسخ المكررة في `events_pipe.rs:157-184` و`agent_context.rs:87-110`؛ `config.rs:16-35`
- **الوصف:** (1) PID من `GetNamedPipeClientProcessId` ثم `OpenProcess` — بينهما نافذة موت/إعادة استخدام: المقبض يثبّت العملية عند الاستعلام (فلا انزلاق بين الاستعلام والفحص) لكن إعادة التخصيص قبل `OpenProcess` تعني فحص عملية أخرى (نظام التشغيل يخصص PID شبه تسلسليًا، والعملية الجديدة يجب أن تكون أصلًا داخل `install_dir` لتمر — أي ثنائي موثوق منشور). (2) لا فحص اسم exe ولا توقيع: أي ملف قابل للتنفيذ يوضع داخل `%ProgramFiles%\RadialGuard` (يتطلب صلاحية كاتب على الدليل) هو عميل كامل الصلاحية، بما فيه `RecoverForceClear` عند توفر elevation. (3) **`install_dir` فارغًا صراحةً في `config.json`**: الـ serde default يعمل عند غياب الحقل فقط؛ قيمة `""` صريحة تمر، فتصبح `allowed_dir = "/"` وكل مسار عميل يبدأ بـ `/` → **كل العملاء مقبولون**. لا يوجد أي تحقق/تحذير من الفراغ في `load_config_with_warnings`.
- **سيناريو الإعادة:** (3) مسؤول يضع `install_dir: ""` في config (أو مولّد config خارجي) فينهار فحص العميل كليًا بلا أي تحذير في Status. (1)(2) تتطلبان كودًا شغّالًا داخل دليل التثبيت أصلًا — دفاع-بعمق لا تجاوز عملي.
- **الدليل:**
```rust
let client_path = ProtectedList::normalize_path(&String::from_utf16_lossy(&buf[..len as usize]));
let mut allowed_dir = ProtectedList::normalize_path(install_dir);
if !allowed_dir.ends_with('/') { allowed_dir.push('/'); }
if client_path.starts_with(&allowed_dir) { Ok(()) } else { Err(...) }
```
- **الإصلاح المقترح:** رفض `install_dir` الفارغ/الجذر عند تحميل config (حذّر وافشل في إقلاع pipe أو اسقط لقيمة افتراضية)؛ أضف allowlist أسماء ثنائيات (`guard-cli.exe`, `guard-agent.exe`, `launcher-ui.exe`) خاصة للطلبات المميزة؛ وثّق أن حماية PID تعتمد على كتابة الدليل.
- **اختبار مقترح:** config بـ `install_dir:""` → أي عميل خارجي يجب أن يُرفض؛ وعميل داخل الدليل باسم غريب (`evil.exe`) يجب أن يُرفض للطلبات المميزة إن طُبقت الـ allowlist.

### BUG-013 — سقف «مرشحين لكل حادثة» فعليًا لكل جلسة ولا يُصفَّر أبدًا
- **الشدة:** Low · **الفئة:** منطق adaptive · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-service/src/adaptive/controller/degrade.rs:93-97, 128`؛ `adaptive/constants.rs:53-56`
- **الوصف:** `self.tried` تُدفع فقط في `start_experiment` ولا تُمسح عند عودة RTT طبيعي ولا عند الاستعادة ولا بين الحوادث. بعد 3 تجارب في جلسة (قد تمتد 12 ساعة) يستسلم المتحكّم نهائيًا ويُبلّغ «السبب خارجي (ISP/router)» حتى لتدهور جديد تمامًا يستطيع المستخدم الطعن فيه.
- **الدليل:**
```rust
if self.tried.len() >= MAX_CANDIDATES_PER_INCIDENT {
    self.report.external_cause = Some("No local offender improved RTT; likely external (ISP/router)".into());
    return;
}
```
- **الإصلاح المقترح:** صفّر `tried` عند استقرار RTT لفترة هدوء موثقة أو عند بدء حادثة جديدة (تجاوز عتبة بعد فترة طبيعية).
- **اختبار مقترح:** حادثتان متباعدتان بمخالفين مختلفين كليًا → الثانية يجب أن تُجرَّب لا أن تُرفض كـ«خارجية».

### BUG-014 — فحص أمان الإقلاع يغفل `tuning_gate.json` و`profiles.json.bak` وملفات adaptive
- **الشدة:** Low · **الفئة:** الأمان/ACL · **الحالة:** مؤكد (الإغفال) / مشتبه (الاستغلال)
- **المكان:** `crates/guard-service/src/paths/security.rs:32-48`؛ مقابل الاستهلاك في `adaptive/tuning.rs:48-58` و`config.rs:210-221`
- **الوصف:** `verify_secure_input_files` يفحص 4 ملفات فقط. `tuning_gate.json` — الذي بتحقق ذاتي (runs/improvement_pct مُدخلة في الملف) يُفعّل كتابات SYSTEM على registry/power/QoS — غير مفحوص. `profiles.json.bak` يُقرأ كاحتياطي غير مفحوص. DACL ملف منفرد متساهل داخل دليل سليم (DACLs الملفات مستقلة عن الأب) يجتاز الإقلاع؛ الاستغلال ما زال يتطلب كتابة يمنعها عادةً DACL الدليل فالشدة منخفضة.
- **الدليل:**
```rust
for path in [&paths.config_file, &paths.catalog_file, &paths.profiles_file, &paths.journal_file] {
```
- **الإصلاح المقترح:** وسّع القائمة لتشمل `tuning_gate.json(+.bak)` و`profiles.json.bak` وملفي adaptive، أو مرّر كل `GuardPaths` المعرّفة من المكوّن.
- **اختبار مقترح:** امنح Users كتابة على `tuning_gate.json` فقط → يجب أن يرفض الإقلاع.

### BUG-015 — دورة قياس «1 ثانية» قد تتمدد إلى ~4 ثوانٍ تحت الفقد فيُحسب معدل البايتات خطأ
- **الشدة:** Low · **الفئة:** الأداء/صحة القياس · **الحالة:** مؤكد (البنية) / مشتبه (المقدار)
- **المكان:** `crates/guard-service/src/telemetry/sampler.rs:50-69`؛ `telemetry/rates.rs:66-106`
- **الوصف:** كل تكرار: نوم 1s ثم قياسات شبكة + حتى ثلاث ICMP pings تسلسلية (مهلة 1s لكل) + snapshots + فتح عمليات. تحت فقدان حزم تقترب الدورة من 4s، لكن `RateHistory::push` يسجل عينة واحدة لكل تكرار ويقسم على عدد العينات كأنها ثوانٍ — فيتضخم BPS المحسوب وتتشوه نوافذ 3s/10s وعتبات RTT. أي في أسوأ ظرف (شبكة سيئة) وهو ظرف تفعيل adaptive نفسه.
- **الدليل:**
```rust
while !stop.load(Ordering::Relaxed) {
    thread::sleep(Duration::from_millis(RTT_SAMPLE_INTERVAL_MS));
    ...
    let drained: HashMap<u32, NetBytes> = { ... };
```
- **الإصلاح المقترح:** خزّن الطابع الزمني مع كل عينة وطبّع على الزمن الفعلي المنقضي بين العينات لا على العدد.
- **اختبار مقترح:** محاكاة دورة 4s مع بايتات ثابتة → المعدل يجب أن يطابق القيمة الحقيقية لا 4 أضعافها.

### BUG-016 — `lock().unwrap()` إنتاجي داخل callbacks الـ ETW والخيوط، مع `panic = "abort"` في release
- **الشدة:** Low · **الفئة:** معالجة الأخطاء/التزامن · **الحالة:** مؤكد (النمط)
- **المكان:** `crates/guard-service/src/telemetry/session.rs:61-65`؛ `kernel_process/session.rs:40-44`؛ `event_hub.rs:33-38`؛ ومواضع `lock().unwrap()` في `main.rs:100,152,174,214` و`pipe_server.rs:36,84,162,188` و`engine.rs:163,210`؛ نمط مكرر في `guard-agent` (BUG-036). مرجع الإعداد: `Cargo.toml:26` ‏`panic = "abort"`.
- **الوصف:** في release أول panic في أي مكان يُجهض العملية كلها (لا unwind فلا poison recovery أصلًا). الـ callbacks داخل ferrisetw تقفل `byte_map`/`starts` بـ `unwrap` وتنشر تحت قفل المشتركين — أي انتهاك عقد buffer من Win32 يغذي `from_raw_parts` (مثال: `actuators/services/query.rs:85-87`) يتحول إلى إجهاض خدمة وموت الجلسة بدل فشل خيط محتوي. الـ journal على القرص يحمي التغييرات لحسن الحظ فيبقى الأثر «موت جلسة» لا «نظام تالف».
- **الدليل:**
```rust
let event = payload::parse_record(event_id, &parser, record.raw_timestamp() as u64,
    &mut callback_starts.lock().unwrap());
```
- **الإصلاح المقترح:** استخدم `lock().unwrap_or_else(|p| p.into_inner())` في callbacks (كما يفعل `log_msg` أصلًا في `paths.rs:168-170`) وحوّل أي panic محتمل في parsing إلى حدث مرفوض.
- **اختبار مقترح:** تسميم قفل مقصود في callback → الخدمة تستمر وتسجل الحدث بدل الإجهاض.

### BUG-017 — عدّاد مرجعية `LoadLibraryW("ntdll.dll")` يُسرَّب عند كل suspend/resume
- **الشدة:** Low · **الفئة:** إدارة الموارد · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-service/src/actuators/process/suspend.rs:89-102`
- **الوصف:** `load_nt_functions` تستدعي `LoadLibraryW` في كل `suspend_pid`/`resume_pid` ولا تستدعي `FreeLibrary` أبدًا — العدّاد يتزايد بلا حد في خدمة طويلة العمر مع دورات adaptive كثيرة. (نظيره في `telemetry/process_probe.rs` يحمّل مرة واحدة عبر `OnceLock` بصواب.)
- **الدليل:**
```rust
let ntdll = LoadLibraryW(w!("ntdll.dll")).map_err(...)?;
let s_ptr = GetProcAddress(ntdll, s!("NtSuspendProcess")).ok_or_else(...)?;
```
- **الإصلاح المقترح:** حمّل مرة واحدة بـ `OnceLock<(NtSuspendFn, NtResumeFn)>` مثل نظير الـ probe.
- **اختبار مقترح:** مئات دورات suspend/resume → عدّاد التحميل ثابت (رصد عبر module refcount في اختبار حي).

### BUG-018 — خادم الـ agent أحادي الخيط: عميل مقطّر بايت-كل-أقل-من-5s يُعلّقه إلى الأبد
- **الشدة:** Medium · **الفئة:** التزامن/الأمان · **الحالة:** مؤكد (تركيب آليات)
- **المكان:** `crates/guard-agent/src/agent_pipe_server.rs:50-72, 91-95`؛ `crates/ipc/src/pipe_stream.rs:41-63`؛ `crates/ipc/src/lib.rs:258-270`
- **الوصف:** الـ agent يقبل عميلًا واحدًا في كل مرة (لا spawn). مهلة الـ `OverlappedPipeStream` ‏(5s في الـ agent) لكل `ReadFile` مفردة، و`read_exact` يجمع؛ عميل نفس-المستخدم يرسل بايت كل <5s فيصفّر المهلة للأبد وتتعلق كل طلبات التحكم باللانشر خلفه.
- **الدليل:**
```rust
if connect_overlapped(pipe, pipe_event, stop_event) {
    handle_client(pipe, &status, stop_event);
}
```
- **الإصلاح المقترح:** spawn لكل عميل (كما خدمة الـ service) + مهلة كلية على الإطار + حد عميل متزامن.
- **اختبار مقترح:** عميل يقطّر بايت/4s → عميل ثانٍ سليم يجب أن يُخدم خلال مهلة معلنة.

### BUG-019 — إلغاء overlapped I/O قد يحرر `OVERLAPPED` والبفرات while العملية ما زالت معلقة (unchecked cancel wait)
- **الشدة:** Medium · **الفئة:** unsafe/FFI/إدارة الموارد · **الحالة:** مؤكد (مسار unchecked) / مشتبه (الإثارة)
- **المكان:** `crates/ipc/src/pipe_stream.rs:65-72`؛ `crates/guard-agent/src/pipe_client.rs:149-158`؛ `crates/ipc/src/pipe_server.rs:132-144`؛ `crates/launcher-ui/src/agent_bridge.rs:139-142` (نفس النمط)
- **الوصف:** بعد `CancelIoEx` يُنتظر الحدث 5s (أو 500ms في `connect_overlapped`) ونتيجة الانتظار مهملة (`let _ =`). إن بقيت العملية معلقة بعد المهلة، يعود المستدعي فيهدم `OVERLAPPED` على الـ stack والبفرات ثم المقابض — استعمال بعد التحرير/الإغلاق في معالجة إكمال FFI. إضافة: `ResetEvent` نتائجه مهملة في كل موضع.
- **الدليل:**
```rust
let _ = CancelIoEx(self.handle, Some(overlapped));
let _ = WaitForSingleObject(self.event, 5_000);
...
Err(io::Error::new(io::ErrorKind::TimedOut, "pipe I/O timed out"))
```
- **الإصلاح المقترح:** تحقق من انتهاء الانتظار؛ عند البقاء معلقًا لا تحرر البفر/المقبض (أبقِ الملكية في مهمة detached تملكه حتى الإكمال) — واجعل مهلة الانتظار غير صفرية وموثقة.
- **اختبار مقترح:** عميل يُبقي العملية معلقة قسرًا ثم يقطع؛ راقب غياب تحطم/فساد ذاكرة (PageHeap/Debug build تحت ASAN غير متاح — يُكتفى بفحص عدم عودتنا قبل الإكمال).

### BUG-020 — Panic داخل معالج عميل pipe يسرّب المقبض والـ instance (لا scope guard)
- **الشدة:** Medium · **الفئة:** إدارة الموارد/الأخطاء · **الحالة:** مؤكد من الكود
- **المكان:** `crates/ipc/src/pipe_server.rs:199-207`
- **الوصف:** مقبض الـ pipe خام؛ `DisconnectNamedPipe`/`CloseHandle` بعد عودة الـ handler فقط. الـ panic يمر عبرهما بالـ unwind (في debug/test) تاركًا المقبض مسربًا والـ instance محجوزًا؛ وفي الـ agent أحادية الخيط السابقة (BUG-018) يقتل panic خيط الخادم نهائيًا. في release ‏`panic=abort` يجعل المسألة إجهاض عملية (BUG-016) فالأثر العملي أخف — لكن النمط نفسه (اعتماد على عودة طبيعية) هش في كل بروفايل.
- **الدليل:**
```rust
clients.push(thread::spawn(move || {
    let pipe_h = HANDLE(pipe_raw as *mut c_void);
    handler(pipe_h, stop_h);
    unsafe { let _ = DisconnectNamedPipe(pipe_h); let _ = CloseHandle(pipe_h); }
}));
```
- **الإصلاح المقترح:** RAII guard يغلق المقبض في `Drop` (النمط موجود أصلًا في `HandleGuard` بالخدمة).
- **اختبار مقترح:** handler يpanic عن قصد في/runsصل عميل تالٍ بنجاح على نفس الخيط.

### BUG-021 — فشل إنشاء Mutex منع التكرار في الـ agent يُتجاهل ويكمل التشغيل (نسختان متنازعتان)
- **الشدة:** Medium · **الفئة:** منطق/تزامن · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/main.rs:21-30`
- **الوصف:** إن فشلت `CreateMutexW` يستمر الإقلاع كأن شيئًا لم يكن. نسختا agent متزامنتان تعنيان مكتشفي أحداث وصواني وخادمي pipe متصارعين يرسلان `GameStarted`/`Off` متناقضة.
- **الدليل:**
```rust
let mutex = unsafe { CreateMutexW(None, false, w!("Local\\RadialGuardAgentMutex")) };
if let Ok(h) = mutex {
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS { return; }
}
```
- **الإصلاح المقترح:** أي فشل إنشاء = رفض إقلاع مع رسالة مسجلة (fail-closed)، مثل فحص `ALREADY_EXISTS` أصلًا.
- **اختبار مقترح:** محاكاة فشل إنشاء → الإقلاع يتوقف ولا يظهر صينية.

### BUG-022 — تسريب مقبض الـ pipe في `ServicePipe::open` عند فشل إنشاء الحدث؛ ونبضات الـ heartbeat تكرر التسريب
- **الشدة:** Low · **الفئة:** إدارة الموارد · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/pipe_client.rs:76-79`
- **الوصف:** يُفتح مقبض الـ pipe ثم `CreateEventW(...)?` — عند الفشل يُرجع الخطأ دون إغلاق المقبض المفتوح. مع إعادة محاولات الـ heartbeat يتراكم التسريب ويُستنزف جدول المقابض.
- **الدليل:**
```rust
let event = unsafe { CreateEventW(None, true, false, None) }
    .map_err(|e| format!("CreateEventW failed: {e}"))?;
return Ok(Self { handle, event });
```
- **الإصلاح المقترح:** RAII أو إغلاق صريح في مسار الخطأ.
- **اختبار مقترح:** قسر فشل إنشاء حدث → عدّاد مقابض العملية ثابت بعد N محاولة.

### BUG-023 — فشل إلغاء تفعيل الـ detector بلا retry؛ وردود غير متوقعة تُبتلع فيبقى Guard مفعّلًا بعد خروج اللعبة
- **الشدة:** Medium · **الفئة:** منطق/استرجاع · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/detector/runner.rs:211-236`
- **الوصف:** `advance()` انتقلت أصلًا إلى `Idle` قبل تنفيذ `Off`. عند رد `Error` أو خطأ شبكة يُسجل `last_note` و`refresh_service_state` فقط — لا pending-deactivation ولا retry. أي رد غير متوقع على أي طلب يترك حالة المحلية والخدمة متباعدتين. الإطفاء عند خروج الـ agent قد يصل متأخرًا جدًا.
- **الدليل:**
```rust
Ok(Response::Error { msg, .. }) | Err(msg) => {
    status.lock().unwrap().last_note = Some(format!("Deactivate failed: {msg}"));
    refresh_service_state(status);
}
_ => {}
```
- **الإصلاح المقترح:** حالة `PendingDeactivate` تبقى حتى تأكيد `Off` مع backoff؛ الردود غير المتوقعة تُعامَل كفشل قابل لإعادة المحاولة.
- **اختبار مقترح:** رد خطأ لمرة واحدة على `Off` → يجب إعادة المحاولة تلقائيًا حتى الإطفاء المؤكد.

### BUG-024 — تعطيل Guard يقتل خيط مشترك أحداث العمليات نهائيًا، والعمليات القديمة تبقى في الخريطة للأبد
- **الشدة:** Medium · **الفئة:** منطق/حالة · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/detector/events.rs:31-46`؛ `detector/runner.rs:97-131`
- **الوصف:** عند `!is_game_guard_enabled()` يreturn الخيط بدل الإيقاف المؤقت/إعادة الاتصال؛ إعادة التفعيل لا تعيد إنشاءه أبدًا فتضيع أحداث العمليات حتى إعادة تشغيل الـ agent. خريطة `processes` في الـ runner لا تُمسح ولا تُزامَن بعد إعادة الاتصال/فقدان أحداث إيقاف، فتبقى مدخلات PID ميتة تولّد مرشحين وهميين.
- **الدليل:**
```rust
if stop.load(Ordering::Relaxed) || !is_game_guard_enabled() {
    return;
}
```
- **الإصلاح المقترح:** حلقة اشتراك تبقى حية: تنام معطلة وتعيد الاتصال عند التفعيل، وعند كل (إعادة) اتصال أعد بناء الخريطة من لقطة نظيفة.
- **اختبار مقترح:** عطّل ثم فعّل Guard ثم شغّل عملية مرشحة → يجب التقاطها دون إعادة تشغيل الـ agent.

### BUG-025 — مشترك أحداث الـ agent يقرأ من pipe متزامن غير محدود زمنيًا، ويدور بلا نوم عند فشل الكتابة
- **الشدة:** Medium · **الفئة:** تعليق/أداء · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/detector/events.rs:24-46`
- **الوصف:** `open_pipe_client` ينشئ ملفًا متزامنًا؛ `read_frame` قد يحجب إلى الأبد متجاهلًا علمي الإيقاف/التعطيل حتى وصول بيانات أو قطع. وفشل `write_frame` يعيد المحاولة فورًا بـ `continue` بلا أي sleep — دوران CPU.
- **الدليل:**
```rust
let Ok(mut pipe) = open_pipe_client(EVENTS_PIPE_NAME) else { continue; };
if write_frame(...Subscribe).is_err() { continue; }
match read_frame::<_, GuardEventEnvelope>(&mut pipe) { ... }
```
- **الإصلاح المقترح:** استخدم overload stream بمهلة قصيرة كما بقية العملاء، وأضف backoff عند فشل الكتابة.
- **اختبار مقترح:** خادم أحداث صامت → الخيط يستجيب للإيقاف خلال ثوانٍ؛ وفشل كتابة لا يرفع CPU.

### BUG-026 — آلة الـ debounce تتجاهل هوية الـ exe عند إعادة استخدام PID وتبدّل PID النشط بصمت
- **الشدة:** Medium · **الفئة:** منطق · **الحالة:** مؤكد (المنطق) / مشتبه (الأثر downstream)
- **المكان:** `crates/guard-agent/src/scorer.rs:116-137`
- **الوصف:** في `PendingStart` عند تغيّر PID يُعاد ضبط الـ exe من العينة الجديدة لكن الانتقالات الأخرى تحتفظ بالقديم (نص الـ exe المرتبط بـ PID ميت يُبقى)؛ وفي `Active` أي PID جديد يبدّل النشط دون أي انتقال IPC (لا إلغاء للقديم ولا تفعيل للجديد) — تباعد بين `exe_hint` المرسل للخدمة والحالة المحلية.
- **الدليل:**
```rust
(Phase::Active { pid: active_pid }, Some((pid, _))) => {
    if active_pid != pid { self.phase = Phase::Active { pid }; }
}
```
- **الإصلاح المقترح:** قارن (pid, exe, start_time) معًا؛ أي تغيّر هوية = إنهاء صريح للموجب وبدء موجب جديد عبر IPC.
- **اختبار مقترح:** PID أعيد استخدامه بـ exe مختلف أثناء الانتظار/التفعيل → لا `GameStarted` بهوية قديمة.

### BUG-027 — تقرير الجلسة: حالة «نشط» قديمة لا تُحدَّث عند فشل الاستشعار، وأخطاء COM تُرسَل كـ«لا صوت»
- **الشدة:** Medium · **الفئة:** منطق/موثوقية · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/session_report.rs:65-90`؛ `crates/ipc/src/session_context.rs:52-91`
- **الوصف:** (أ) استشعار غير Status/خطأ يترك قيمة `active` السابقة للأبد. (ب) كل فشل تعداد COM (تهيئة، استعلام) يرجع `Vec::new()` — غير مميّز عن «لا صوت فعليًا» — ويُرسَل كتغيّر حقيقي، فيرفع الخدمة استثناءات صوتية كانت قائمة (انظر BUG-010 لجهة الخدمة).
- **الدليل:**
```rust
if let Some(seen) = session_active() { active = seen; }
...
if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
    return Vec::new();
}
```
- **الإصلاح المقترح:** ثلاثي الحالة (موجود/غير موجود/غير معروف)؛ عند «غير معروف» لا ترسل تقريرًا أو أرسل علم `unknown` تتجاهله الخدمة محافظةً على الاستثناءات السابقة.
- **اختبار مقترح:** فشل COM مُحقن → لا يصل أي تقرير فارغ جديد للخدمة خلال فشل الاستشعار.

### BUG-028 — مطابقة المسارات المحمية غير مُطبِّعة دلاليًا (لا `..` لا روابط رمزية لا 8.3 لا `\\?\`)، وكثير من المستدعين يمرّرون `None`
- **الشدة:** Medium · **الفئة:** الأمان/قائمة الحظر · **الحالة:** مؤكد (الغياب) / مشتبه (التجاوز الفعلي)
- **المكان:** `crates/core/src/guard/protected.rs:146-148, 181-193`؛ المستدعون بـ `None`: `guard/policy.rs:174, 209`، `guard-agent/src/detector/scoring.rs:67-74`، `guard/telemetry.rs:75`
- **الوصف:** `normalize_path` = trim + استبدال `\` بـ `/` + lowercase فقط. لا حلّ لـ `..` و`.` والمكررات والبادئات وjunctions والاختصارات 8.3. ومسارات الحماية بالمجلدات (anti-cheat folders مشتقات من المسار) ميتة عمليًا في policy/scoring/telemetry لأنها تمرر `None`. الفحوص الاسمية تبقى لكن أي حماية معتمدة على المجلد تُفوَّت عند مسار غير قياسي.
- **الدليل:**
```rust
pub fn normalize_path(raw: &str) -> String {
    raw.trim().replace('\\', "/").to_ascii_lowercase()
}
```
- **الإصلاح المقترح:** طبّع دلاليًا (حلّ مكوّنات، إزالة بادئات `\\?\`، مطابقة بلا حالة على المكونات) ومرّر المسارات أينما توفرت؛ على الأقل وثّق أن الحماية المجلدية تعتمد على caller يمرر مسارًا قياسيًا.
- **اختبار مقترح:** مسارات مكافئة دلاليًا (`C:\Games\..\Games\X.EXE`، `X~1.EXE`، junction) يجب أن تطابق المحمي في كل المستدعين.

### BUG-029 — مطابقة الأسماء المحمية: 8.3 تهرب (`SVCHOS~1`) والبادئات العريضة تحمي أبرياء (`system…`, `vgc…`)
- **الشدة:** Low · **الفئة:** منطق · **الحالة:** مؤكد (المنطق النصي) / مشتبه (الوصول عبر ETW)
- **المكان:** `crates/core/src/guard/protected.rs:135-143, 209-214`
- **الوصف:** `SVCHOS~1.EXE` لا يطابق `svchost`؛ وبالمقابل `stem.starts_with(lp)` يحمي أي اسم يبدأ بـ `system/idle/services/vgc` حتى لو كان لعبة/أداة شرعية. إيجابيات كاذبة وسلبيات كاذبة من نفس السطر.
- **الدليل:**
```rust
stem == lp || stem.starts_with(&lp)
```
- **الإصلاح المقترح:** مطابقة تامة للجذع بعد توسيع 8.3 للأسماء المعروفة، أو قائمة بادئات مقصودة موثقة بأمثلة مضادة في الاختبارات.
- **اختبار مقترح:** `SVCHOS~1.EXE` محمي؛ `systemraider.exe` (لعبة مفترضة) غير محمي بالبادئة وحدها.

### BUG-030 — سياسة الخدمات تعتمد على مفاتيح خريطة معتمدين مُخفضة بتفاؤل من المستدعي، وسياسات registry بلا أي بوابة بروفايل/حماية
- **الشدة:** Low · **الفئة:** منطق/أمان · **الحالة:** مؤكد من الكود
- **المكان:** `crates/core/src/guard/policy.rs:114-120, 138-152`
- **الوصف:** (أ) الخريطة `service_dependents` نفسها لا تُطبَّع؛ إدخال `"BITS"` بدل `"bits"` الموثق يفوّت المعتمدين النشطين فتُخطَّط الخدمة للتعطيل. (ب) كل إدخالات registry بالكتالوج تُخطَّط **لأي بروفايل** بلا فحص حماية — كتالوج معدل/خاطئ ينتج تعديلات سجل غير مشروطة (حد الثقة إداري عبر `sanitize_catalog` في الخدمة، لكن الـ core نفسه بلا دفاع).
- **الدليل:**
```rust
let key = ProtectedList::normalize_name(&entry.target);
let deps = ctx.service_dependents.get(&key).map(Vec::as_slice).unwrap_or(&[]);
...
for entry in catalog.registry_policies() {
    out.actions.push(PlannedAction::SetRegistryDword { ... });
}
```
- **الإصلاح المقترح:** طبّع مفاتيح الخريطة داخل المخطط نفسه؛ ومرّر سياسات registry عبر نفس بوابات الحماية/البروفايل أو وثّق صراحة أنها إدارية المصدر فقط.
- **اختبار مقترح:** خريطة بمفاتيح مختلطة الحالة؛ وبروفايل أدنى مع سياسة registry — يجب أن يُحترم التقييد.

### BUG-031 — تخطيط الـ policy لا ينقّي سلاسل exe وقد يخطط suspend+throttle معًا لنفس الـ exe؛ وقيم kbps الصغيرة تُرفع بصمت
- **الشدة:** Low · **الفئة:** منطق · **الحالة:** مؤكد من الكود
- **المكان:** `crates/core/src/guard/policy.rs:187-221`؛ `guard/catalog.rs:109-114`
- **الوصف:** بحث الكتالوج يطبع المسار الكامل لاسم الملف لكن السلسلة الأصلية (قد تكون مسارًا من البروفايل) تُبث كما هي للـ actuator. تخطيطا التعليق والخنق مستقلان فexe واحد قد يحصل على كليهما. وقيم 1–15 kbps تُرفع لـ 16 بصمت (`max(16)`) خلافًا لما طلبه البروفايل/الواجهة.
- **الدليل:**
```rust
combined.insert(k, (t.exe.clone(), t.kbps.max(16), false));
```
- **الإصلاح المقترح:** طبّع للاسم الأساسي عند التخطيط؛ امنع اجتماع suspend+throttle لنفس الهدف (التعليق يغني)؛ وثّق/بلّغ رفع الحد الأدنى في التحذيرات.
- **اختبار مقترح:** بروفايل بـ exe مسارّي وkbps=4 → الخطة باسم ملف وبلا اجتماع الفعلين وبتنبيه صريح.

### BUG-032 — وراثة البروفايلات مستوى واحد فقط؛ تأخيرات الكشف بلا سقف قد تفيض `Instant + Duration` فتpanic
- **الشدة:** Low · **الفئة:** منطق/أخطاء · **الحالة:** مؤكد (غياب السقف) / مشتبه (الفيض)
- **المكان:** `crates/core/src/guard/profile.rs:145-159, 187-188`؛ `guard-agent/src/scorer.rs:166-172`
- **الوصف:** سلسلة A→B→C لا تورّث C عبر B. وقيم `detect_delay_s`/`restore_delay_s` من `profiles.json` (أو `guard.json`) تصل إلى `since + Duration` بلا تحقق: قيمة خيالية ضخمة قد تفيض تمثيل `Instant` فتpanic (والـ panic=abort في release). و`RADIAL_GUARD_DATA_DIR` يختار ملف البروفايلات دون تحقق مسار في كود الـ agent.
- **الدليل:**
```rust
if let Some(parent) = self.profiles.get(parent_name) {
    services.extend(parent.services.iter().cloned());
}
...
Phase::PendingStart { since, .. } => Some(since + self.start_debounce),
```
- **الإصلاح المقترح:** وراثة متعدية مع كشف دورات؛ سقف معلن للتأخيرات (مثلًا ≤3600s) يُطبق عند التحميل مع تحذير.
- **اختبار مقترح:** سلسلة ثلاثية المستويات تُورث كاملة؛ وتأخير 10^18 ثانية لا يpanic بل يُسقَف.

### BUG-033 — محلل VDF/ACF: تجشؤ تعسفي العمق بلا حد (فيض مكدس) + لا معالجة رموز شرطية + إفساد `\n`/`\t` في المسارات أحادية الشرطة الخلفية
- **الشدة:** Medium · **الفئة:** منطق/إدخال غير موثوق · **الحالة:** مؤكد من الكود
- **المكان:** `crates/core/src/parsing.rs:52-79, 86-111`
- **الوصف:** `parse_block` يتجشؤ لكل `{` بلا حد عمق وبلا حد حجم إدخال — ملف ACF/VDF خبيث/تالف معشش عميقًا يُفيض المكدس (سقوط عملية المسح). رموز مثل `[$WIN32]` تُعامَل كمفاتيح فتزيح التحليل كله. وتسلسل `'\n' => '\n'` يحوّل مقطع مسار يبدأ بـ `\n` أو `\t` بعد شرطة واحدة إلى مسافة تحكم.
- **الدليل:**
```rust
if chars[*idx] == '{' {
    *idx += 1;
    let mut child = VdfMap::default();
    parse_block(chars, idx, &mut child);
...
'n' => out.push('\n'), 't' => out.push('\t'),
other => { out.push('\\'); out.push(other); }
```
- **الإصلاح المقترح:** حد عمق (مثلًا 64) وحد حجم عند الأبواب المستدعية؛ تخطّي الرموز الشرطية كتعليقات؛ فكّ هروب محافظ على المسارات.
- **اختبار مقترح:** VDF مع 1000 `{` متداخلة لا يسقط؛ ومسارات بها `\new` مقاطع تُحفظ حرفيًا.

### BUG-034 — عمليات naming تربيعية زمنيًا على مدخلات طويلة (Levenshtein، تقشير إصدارات، مسح أقواس)
- **الشدة:** Low · **الفئة:** الأداء · **الحالة:** مؤكد (التعقيد) / مشتبه (أثر DoS عملي)
- **المكان:** `crates/core/src/naming/cleaner.rs:87-103`؛ `naming/cleaner_version.rs:75-90`؛ `naming/candidate_text.rs:34-42`
- **الوصف:** جدول Levenshtein ‏`(n+1)×(m+1)`؛ وتقشير الإصدار يعيد بناء اللاحقة كاملة عند كل حد؛ ومسح الأقواس يبحث اللاحقات مرارًا. أسماء معالجة طويلة/خبيثة (من manifests/registry) تتحول إلى عمل تربيعي لكل لعبة في مسح مكتبة.
- **الدليل:**
```rust
let remaining: String = chars[start..].iter().collect();
let lower = remaining.to_ascii_lowercase();
```
- **الإصلاح المقترح:** حدود طول إدخال عند أبواب النداء؛ واستبدال إعادة البناء بفهارس على الشريحة نفسها.
- **اختبار مقترح:** اسم 100KB يجب أن يُعالج ضمن حد زمني معلن (أو يُرفض بطول) لا أن يستهلك ثوانٍ.

### BUG-035 — محمّلات ملفات الـ agent تقرأ JSON غير المحدد الحجم وتبتلع كل فشل بصمتٍ كافتراضيات
- **الشدة:** Low · **الفئة:** الموارد/البيانات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/library.rs:99-104, 170-175, 201-216, 237-255`
- **الوصف:** `library.json` و`guard.json` و`profiles.json` و`features.json` و`settings.json` تُقرأ بلا سقف حجم (`read_to_string` كامل في الذاكرة) وأي فشل تحليل يصبح افتراضيًا/قائمة فارغة/‏false بلا أي تشخيص. ملف محلي ضخم يستنزف الذاكرة؛ وملف تالف يدويًا يُسقط إعدادات المستخدم بصمت (انظر أيضًا BUG-049).
- **الدليل:**
```rust
let Ok(raw) = fs::read_to_string(path) else { return Self::default(); };
Self::from_library_json(&raw)
```
- **الإصلاح المقترح:** سقف حجم عند القراءة (مثلًا 16MiB) مع تحذير مسجل؛ وميّز «غير موجود» عن «موجود لكن تالف» في الحالة/السجل.
- **اختبار مقترح:** ملف 100MiB لا يُحمَّل كاملًا؛ وملف تالف يولّد تحذيرًا مرئيًا لا فراغًا صامتًا.

### BUG-036 — خيوط/أقفال الـ tray والـ detector: `lock().unwrap()` منتشرة (بينها داخل `extern` callback) وقفل مائل = panic
- **الشدة:** Low · **الفئة:** التزامن/الأخطاء · **الحالة:** مؤكد (النمط) / مشتبه (الزناد الأول)
- **المكان:** `crates/guard-agent/src/detector/foreground.rs:76-80`؛ `tray.rs:195, 265`؛ `detector/runner.rs:203, 213, 224, 232`؛ `tray/rollback.rs:21, 58, 65`
- **الوصف:** بعكس خادم الـ pipe الذي يتعافى من الـ poison، مسارات tray/detector تستخدم `unwrap` على الأقفال؛ أي panic سابق أثناء إمساك قفل يحوّل كل.acquire تالٍ إلى panic متسلسل، وأحدها داخل `foreground_callback` ‏(`extern "system"`) — عبور حدود FFI بـ panic. مع `panic=abort` الأثر إجهاض الـ agent كليًا (انظر BUG-016).
- **الدليل:**
```rust
if let Some(sender) = sender.lock().unwrap().as_ref() {
```
- **الإصلاح المقترح:** `unwrap_or_else(|p| p.into_inner())` في كل مواضع الـ agent (النمط الصحيح موجود في `paths.rs` بالخدمة)، وحماية الـ callback بحدود `catch_unwind` في debug على الأقل.
- **اختبار مقترح:** تسميم قفل الحالة مقصودًا → الـ tray يستمر ويُسجل التحذير بدل السقوط.

### BUG-037 — تحقق أسلاك IPC متساهل: PIDs منظومة/مكررة/`u32::MAX` تمر في SessionContext؛ وأسماء كـ `..` و`*` تمر للـ exe/profile
- **الشدة:** Low · **الفئة:** الأمان/تحقق مدخلات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/ipc/src/lib.rs:130-148, 229-242`
- **الوصف:** `validate` على `SessionContext` يتحقق من العدد فقط (≤64): ‏PID ‏0، PIDs منظومة، تكرارات، و`foreground_pid` تعسفي كلها تمر (التطهير موجود في مجمّع الـ agent لا في الحارس السلكي — أثره محدود لأنها استثناءات فقط، لكن الحارس يجب ألا يعتمد على حسن نية المرسل). و`valid_wire_name` يرفض `\ / :` والتحكم لكن يقبل `..` و`.` و`*game*` وأسماء بلا `.exe` — أي downstream يعامل القيمة كمسار/نمط يُخدع. و`encode_frame` يُسلسل كاملًا قبل تطبيق سقف 64KiB (القراءة آمنة: الطول يُفحص قبل التخصيص).
- **الدليل:**
```rust
if active_audio_pids.len() > MAX_SESSION_PIDS {
    return Err("active_audio_pids exceeds the 64 PID cap");
}
```
- **الإصلاح المقترح:** طبّق `sanitize_pids` داخل `validate` (إسقاط 0/مكرر/فوق السقف)؛ وارفض `.`/`..` والأحرف البرية في أسماء exe؛ وافحص الحجم بعد التسلسل الرخيص أو اكتب streamed مع عداد.
- **اختبار مقترح:** إطار SessionContext بـ `[0,0,4294967295]` وexe_hint=`..` يُرفض عند الحارس.

### BUG-038 — مُنشئ SDDL الـ pipe يُدخل سلسلة SID بلا تحقق (حقن ACE نظري)
- **الشدة:** Low · **الفئة:** الأمان · **الحالة:** مؤكد (غياب التحقق) / مشتبه (الاستغلال)
- **المكان:** `crates/ipc/src/pipe_server.rs:53-63`
- **الوصف:** `format!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;{mask};;;{sid})")` مع `sid.trim()` فقط. SID حامل `)`/`(` قد يغيّر ACEs. عمليًا المصدر الوحيد المفحوص هو `current_user_sid()` من `ConvertSidToStringSidW` فيحدّ الوصول. (القناع نفسه `0x00120183` سليم: بلا append وبلا WRITE_DAC/OWNER — انظر §6.)
- **الإصلاح المقترح:** تحقق بنمط SID صارم (`S-1-5-...` أرقامًا وشرطات فقط) داخل الباني وارفِض غيره.
- **اختبار مقترح:** SID بـ `)(A;;GA;;;)` مرفوض عند البناء.

### BUG-039 — حماية الـ first-instance تُسقَط بعد أول دورة قبول؛ سباق squat بين التكرارات
- **الشدة:** Low · **الفئة:** الأمان/السباق · **الحالة:** مشتبه فيه (يحتاج تشغيل)
- **المكان:** `crates/ipc/src/pipe_server.rs:168-193`؛ مستخدم في `guard-agent/src/agent_pipe_server.rs:50-70`
- **الوصف:** `FILE_FLAG_FIRST_PIPE_INSTANCE` على أول instance فقط؛ أي عملية نفس-المستخدم تسابق إنشاء الاسم بين التكرارات قد تحجز الاسم لنفسها (موثق حيًا في `PENDING_APPROVALS` أن فحص الـ squat نجح لحظة الفحص، لكن النافذة بعد أول instance قائمة نظريًا).
- **الدليل:**
```rust
first_instance = false;
```
- **الإصلاح المقترح:** أبقِ العلم على الإنشاءات الإضافية أيضًا أو تحقق دوريًا من ملكية الاسم؛ على الأقل وثّق النافذة وقلّص زمنها.
- **اختبار مقترح:** بعد قبول أول عميل، حاول إنشاء instance بنفس الاسم من نفس المستخدم — يجب أن يفشل بنفس قوة المحاولة الأولى.

### BUG-040 — مكالمات pipe متزامنة على خيط Tray/UI تحجب الواجهة ثوانٍ
- **الشدة:** Low · **الفئة:** الأداء/الواجهة · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/tray.rs:60-62, 191-199`؛ `tray/actions.rs:8-74`؛ `pipe_client.rs:26-27, 141-158`
- **الوصف:** الإقلاع وعرض قائمة السياق وDry-Run وTelemetry تستدعي `send_request` على خيط مضخة الرسائل؛ وصل/قراءة/إلغاء الـ pipe قد يجمّد الـ tray ثوانٍ (ومع BUG-019 أطول).
- **الدليل:**
```rust
let _ = send_request(Request::Off);
```
- **الإصلاح المقترح:** انقل الطلبات إلى خيط عامل مع تحديث الحالة عبر رسائل، أو مهلة صارمة قصيرة على مسار الواجهة.
- **اختبار مقترح:** خدمة لا ترد → قائمة السياق تظهر خلال <250ms مع مؤشر انتظار.

### BUG-041 — بروفايل الـ tray قديم بعد تحديث حالة الخدمة (يُقرأ من نسخة إقلاع ثابتة)
- **الشدة:** Low · **الفئة:** منطق/حالة · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/tray.rs:47-59, 252-258`؛ `tray/actions.rs:8-10`؛ `tray/rollback.rs:20-30`
- **الوصف:** التحديث الدوري يغير `AgentStatus.profile` لكن التفعيل اليدوي وDry-Run يقرآن العنصر الثاني غير القابل للتغيير من `TrayCtx` الملتقط عند الإقلاع — قد يُفعَّل/يُعايَن بروفايل غير الذي تعرضه الأيقونة.
- **الإصلاح المقترح:** مصدر حقيقة واحد للبروفايل الحالي يُقرأ عند الفعل لا عند الإقلاع.
- **اختبار مقترح:** غيّر البروفايل من الـ CLI أثناء تشغيل الـ tray → فعل يدوي لاحق يستخدم الجديد.

### BUG-042 — تتبع لانشر الـ UI المملوكة ييتّم عمليات عند الاستبدال، ومسار `taskkill` بلا فحص حياة (نافذة إعادة استخدام PID)
- **الشدة:** Low · **الفئة:** إدارة الموارد/الأمان · **الحالة:** مؤكد (اليتم) / مشتبه (أذى إعادة الاستخدام)
- **المكان:** `crates/guard-agent/src/tray/launcher.rs:6-38`
- **الوصف:** إعادة الفتح تستبدل `Child` المخزن فيسقط القديم دون kill/wait (يتم). الإغلاق يطلق خيطًا منفصلًا يصدر `taskkill /PID <pid>` دون `try_wait` أولًا للتحقق أن الابن المملوك ما زال حيًا — PID أُعيد استخدامه يعني قتل عملية غريبة. بالإضافة: `taskkill` و`explorer.exe`/`powershell.exe` تُحلّ عبر PATH (انظر BUG-102/152).
- **الدليل:**
```rust
let _ = Command::new("taskkill").args(["/PID", &pid]).output();
```
- **الإصلاح المقترح:** أغلق القديم صراحة عند الاستبدال؛ وفي الإغلاق تحقق بأن المقبض ما زال نفس الـ Child الحي (واستخدم terminate على المقبض نفسه لا taskkill بالاسم).
- **اختبار مقترح:** افتح مرتين → النسخة الأولى تُغلق؛ وأغلق بعد موت الابن وإعادة استخدام PIDه → لا يُقتل الغريب.

### BUG-043 — الـ agent ينفّذ مسار اللانشر من `guard.json` بعد فحص وجود فقط
- **الشدة:** Low · **الفئة:** الأمان · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/tray/launcher.rs:44-51`
- **الوصف:** `prefs.launcher_exe` من ملف مستخدم محلي يُنفَّذ إن وُجد — بلا توقيع/مجلد/نوع. نافذة TOCTOU بين `exists()` والـ spawn. الحدّ نفسه (ملف المستخدم) لكن غياب أي تحقق يعني أن تعديلًا خبيثًا للملف (أو زرع رابط) يصبح تنفيذًا عند نقرة الصينية.
- **الدليل:**
```rust
if let Some(exe) = prefs.launcher_exe {
    if std::path::Path::new(&exe).exists() {
        let _ = Command::new(exe).spawn();
```
- **الإصلاح المقترح:** قصر التنفيذ على مجلد التثبيت الثابت أو ثنائيات معروفة الأسماء؛ وتحقق من النوع (ملف منتظم) قرب الـ spawn.
- **اختبار مقترح:** مسار خارج التثبيت/مجلد باسم exe → لا تنفيذ.

### BUG-044 — `guard-cli`: ‏`status-json` يعود بنجاح (exit 0) على ردود `Error`؛ وأوامر تتجاهل وسائط زائدة؛ وبلا مهلة كلية ضد خدمة لا ترد
- **الشدة:** Low · **الفئة:** منطق/الواجهة · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-cli/src/main.rs:34-52, 84-122`
- **الوصف:** في وضع JSON تُطبع الاستجابة ويُنهى بـ 0 حتى لو كانت `Response::Error` (الوضع النصي يخرج 1 بصواب) — سكربتات تعتمد على الكود تُخدع. ‏`off/status/metrics` تتجاهل كل الوسائط التالية؛ وبعض الأوامر تتجاهل جزءًا منها. وعميل الـ pipe المتزامن بلا مهلة يجعل خدمة تقبل ولا ترد تعلّق الـ CLI للأبد.
- **الدليل:**
```rust
if json_output {
    match serde_json::to_string_pretty(&resp) { Ok(text) => println!("{text}"), ... }
} else if !print_response(resp) { process::exit(1); }
```
- **الإصلاح المقترح:** موحّد `exit(1)` على أي `Response::Error`؛ ورفض الوسائط الزائدة؛ ومهلة كلية للطلب.
- **اختبار مقترح:** خدمة ترد Error → `status-json` يخرج 1؛ وخدمة صامتة → CLI ينهي بمهلة معلنة.

### BUG-045 — الـ agent يغلق واجهة اللانشر قبل أن تقبل الخدمة التفعيل؛ وأعطال إقلاع الـ agent-pipe صامتة
- **الشدة:** Low · **الفئة:** منطق/تشخيص · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/agent_pipe_server.rs:23-37, 110-124`
- **الوصف:** عند أي طلب `GameStarted` صالح شكليًا يُغلق الـ agent الـ UI المملوكة ثم يرسل للخدمة — حتى لو رفضت الخدمة التفعيل (`ROLLBACK_PENDING` مثلًا) تكون الواجهة قد أُغلقت عبثًا. وأعطال إنشاء الـ pipe (`current_user_sid`، حدث الإيقاف) تُبتلع بـ return صامت بلا سجل: الـ tray والكاشف يعملان بينما عملاء اللانشر لا يستطيعون الاتصال أبدًا، بلا أثر تشخيصي.
- **الدليل:**
```rust
if matches!(request, Request::GameStarted { .. }) {
    crate::tray::close_owned_launcher_ui();
}
match send_request(request) { ... }
```
- **الإصلاح المقترح:** أغلق الواجهة عند Ack الخدمة لا عند النية؛ وسجّل أعطال إقلاع الـ pipe في حالة الـ agent المرئية.
- **اختبار مقترح:** خدمة ترفض GameStarted → واجهة اللانشر تبقى مفتوحة؛ وقطع SID مُحقن → إقلاع مسجل السبب.

### BUG-046 — خريطة أحرف NT→Win32 (`nt_path`) تُبنى مرة للأبد؛ ومسارات متعددة الأهداف تُطوى لأول هدف
- **الشدة:** Low · **الفئة:** منطق · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/nt_path.rs:8-14, 36-51`
- **الوصف:** `DOS_MAP` ‏`OnceLock` للأبد: أحرف/وحدات تُضاف بعد أول استعمال لا تظهر أبدًا. و`find` يأخذ أول هدف غير فارغ في `REG_MULTI_SZ` وقد يدهس محرك لاحق نفس الجهاز — مسارات ETW تُترجم لمحرك خاطئ أو لا تُترجم فتفشل مطابقة المجلدات المحمية/المكتشفة.
- **الدليل:**
```rust
static DOS_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
...
if let Some(target) = raw.split('\0').find(|s| !s.is_empty()) {
    map.insert(target.to_owned(), drive);
}
```
- **الإصلاح المقترح:** إعادة بناء عند miss معقّد (cache مع TTL/إبطال عند فشل الترجمة)، وخريطة جهاز→عدة أحرف أو الأقصر أولوية موثقة.
- **اختبار مقترح:** محرك افتراضي جديد بعد أول ترجمة → يُكتشف دون إعادة تشغيل الـ agent.

### BUG-047 — تحميل المكتبة في الـ agent: مخطط مستقبلي/‏BOM يسقط لصفر ألعاب بصمت؛ وإعادة تحميل كاملة عند كل دفعة أحداث؛ وقمع اختصارات URL للمصدر FolderScan فقط
- **الشدة:** Low · **الفئة:** البيانات/الأداء · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/library.rs:82-137`؛ `detector/runner.rs:156-172`
- **الوصف:** (أ) `schema != 2` أو BOM أو أي عطل wrapper → قائمة فارغة بلا تشخيص (حماية زائدة آمنة لكن إحباط صامت للتوافق الأمامي). (ب) كل تقييم (حتى كل 500ms في الدفعات) يعيد قراءة وتحليل `library.json` كاملة + `guard.json`؛ ملف يُستبدل لحظيًا أثناء القراءة قد يُفرغ المعروفة فيدفع إيقافًا كاذبًا. (ج) قمع أيقونات اختصارات URL (`steam.exe` من حقل ExePath) مطبق فقط عندما `source == "FolderScan"` وبقية المصادر بإهداف URL تضيف أيقونة اللانشر لأسماء المكتشفة (إيجابية كاذبة محدودة بعتبة الإشارات).
- **الدليل:**
```rust
serde_json::from_str::<LibraryV2Wrapper>(raw)
    .map(|w| if w.schema == 2 { w.games } else { Vec::new() })
    .unwrap_or_default()
```
- **الإصلاح المقترح:** تحميل مع كشف تغيّر (mtime/hash) وتخزين مؤقت؛ وتشخيص سبب الفراغ؛ وتوحيد قمع URL لكل المصادر ذات أهداف `://`.
- **اختبار مقترح:** ملف BOM ومخطط 3 → تحذير مصرّح لا فراغ؛ وتقييمات متتالية دون تغيّر ملف لا تعيد القراءة.

### BUG-048 — تقييم المرشحين في الكاشف O(P²·32) مع لقطات Toolhelp عند تفعيل فحص DLL الرسوميات
- **الشدة:** Low · **الفئة:** الأداء · **الحالة:** مؤكد (التعقيد) / مشتبه (الأثر)
- **المكان:** `crates/guard-agent/src/detector/scoring.rs:56-105, 109-121, 201-228`
- **الوصف:** لكل عملية مسح علاقات anti-cheat ضد الكل وصعود شجرة أبوة حتى 32 خطوة. مع `check_graphics_dll` مفعّلًا تُؤخذ لقطات وحدات لعمليات قريبة العتبة أثناء التقييمات. فيضان إنشاء عمليات يؤخر معالجة الكاشف.
- **الإصلاح المقترح:** فهارس حسب PID/أبوة؛ وحدّ لعدد فحوص الوحدات لكل تقييم.
- **اختبار مقترح:** 5000 عملية وهمية → زمن تقييم ضمن ميزانية معلنة.

### BUG-049 — فحوص ثقة AppID للمحاكيات غير متسقة بين المساعدين (`0480`/`+123` تمر هنا وتُرفض هناك)
- **الشدة:** Low · **الفئة:** منطق · **الحالة:** مؤكد من الكود
- **المكان:** `crates/core/src/emulator.rs:43-52`
- **الوصف:** `is_trusted_app_id` يقبل `"0480"` و`"+123"` (`parse::<u64>` و`!= "480"` النصي) بينما `read_app_id` يطبّع ويرفض فوق `i32::MAX` بصورة مختلفة — نفس القيمة تُوثَّق وتُرفض في مسارين، وحماية 480 (أداة Steam التجريبية) تُهزم بـ `0480`.
- **الدليل:**
```rust
!value.is_empty() && value != "480" && value.parse::<u64>().is_ok_and(|id| id > 0)
```
- **الإصلاح المقترح:** مصدر حقيقة واحد: رقّم أولًا ثم قارن عدديًا مع الاستثناءات، وارفض الصور غير القياسية (`+`/أصفار بادئة) عند الأبواب.
- **اختبار مقترح:** `"0480"` و`"+480"` و`480` كلها غير موثوقة؛ و`"9999999999"` (>i32max) تُرفض في المسارين.

### BUG-050 — رياضيات العجلة تقبل NaN/أعدادًا متطرفة وسالبة، وقسمة على صفر، ومكالمات مقارنة غير نقية تفسد الترتيب
- **الشدة:** Low · **الفئة:** منطق · **الحالة:** مؤكد (المسارات) / مشتبه (الوصول من مستدعين)
- **المكان:** `crates/core/src/wheel.rs:38-60, 149-197, 203-232`
- **الوصف:** إحداثيات NaN تجعل مقارنات المسافة كاذبة فيرجع cast ‏`0` بدل `-1`؛ ‏`plan_spin` حساب `2 * slice_count` دون فحص ومدد سالبة/NaN مقبولة؛ ‏`fan_child_angle` يقسم على `m` دون حارس صفر. و`GameSorter` يستدعي closures المستدعي (`is_pinned/last_played_ts`) داخل المقارن مرارًا — closures غير نقية/متغيرة تجعل علاقان المقارنة غير متسقة (sort غير معرف السلوك عمليًا) وبطيئة. و`unique_id = Some("")` يكتم بديل التسمية لأن `Option::or` يسقط على `None` فقط.
- **الإصلاح المقترح:** تحقق `is_finite` ومدى المدد/الأعداد عند أبواب الدوال العامة؛ والتقط قيم الـ closure مرة واحدة في مصفوفات قبل الفرز.
- **اختبار مقترح:** إحداثيات NaN وعدد شرائح 0 → نتائج `-1`/خطأ معلن لا شريحة 0 وهمية.

### BUG-051 — نموذج الإعدادات: `null` صريح يكسر الافتراضي، وبنية `extra` قد تكرر مفاتيح معروفة، وحجوم غير محققة
- **الشدة:** Low · **الفئة:** البيانات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/core/src/models.rs:106-128, 164-184, 222-226`
- **الوصف:** `GroupConfig.accent` يحصل على الافتراضي `#FF7A2E` عند الغياب فقط؛ JSON بـ `null` صريح → `None`. و`LauncherSettings.extra` يُبث كما هو فبنى برمجيًا بمفاتيح مكررة (يُكتم `HasMediaProxy` فقط). و`sound_volume` بلا تحقق مدى.
- **الإصلاح المقترح:** `#[serde(default)]` مع normalizer للـ null؛ ومنع مفاتيح `extra` المعروفة عند الإنشاء؛ وclamp الحجوم عند التحميل.
- **اختبار مقترح:** JSON بـ `"accent": null` يُنتج الافتراضي؛ وextra حامل `"SoundVolume"` لا يكرر المفتاح.

### BUG-052 — فحص سلامة العناوين يرفض عناوين شرعية بكلمات عامة، وتقسيمه بالمسافة فقط فيُخدع بالتبويبات
- **الشدة:** Low · **الفئة:** منطق naming · **الحالة:** مؤكد من الكود
- **المكان:** `crates/core/src/naming/title_sanity.rs:13-28`
- **الوصف:** أي كلمة مفصولة بمسافة مثل Game/Data/Test/Player ترفض الاسم كله (عناوين شرعية كثيرة تحتويها)، بينما مركّب مفصول بتبويب يتهرب من الفحص نفسه.
- **الإصلاح المقترح:** قاعدة مركبة (كلمة عامة وحدها أو بهيمنة) بدل أي حضور؛ وتقسيم على كل whitespace.
- **اختبار مقترح:** عنوان شرعي متعدد الكلمات بكلمة عامة يُقبل؛ ومركب تبويبي خبيث يُرفض.

### BUG-053 — تحليل bufferbloat في الـ core: العملية المحمية/اللعبة قد تُسمّى «البث الوحيد»، وقيم ping ‏NaN تُقرأ «سليم»
- **الشدة:** Low · **الفئة:** منطق · **الحالة:** مؤكد من الكود
- **المكان:** `crates/core/src/guard/telemetry.rs:39-81, 103-120`
- **الوصف:** عدّ المستهلكين النشطين يشمل المحميات/اللعبة قبل استبعادها من اختيار «المستهلك» فتُلام عملية محظورة خطأً. ومقارنات NaN (baseline/current) كاذبة فتُعاد `Healthy`.
- **الدليل:**
```rust
let single_exe = if active_consumers == 1 {
    single_consumer_name
} else {
    None
};
```
- **الإصلاح المقترح:** استبعد المحميات قبل العدّ؛ وعالج non-finite كـ«غير معروف» لا «سليم».
- **اختبار مقترح:** baseline=NaN → نتيجة «unknown»؛ ولعبة وحيدة مستهلكة → لا لوم.

### BUG-054 — اختلاف إملائي في علم اللانشر: الـ agent يقرأ snake_case فقط وبلاغ PascalCase (الموثق/التاريخي) يُتجاهل بصمت
- **الشدة:** Low · **الفئة:** البيانات/التوافق · **الحالة:** مؤكد من الكود (الملفات المولّدة سليمة)
- **المكان:** `crates/guard-agent/src/library.rs:231-245`؛ مقابل الكاتب في `launcher-ui/src/features.rs:19-41, 88-94`
- **الوصف:** اسم المفتاح `use_tauri_launcher` فقط؛ ملف مكتوب يدويًا بـ `UseTauriLauncher` (الصيغة في الخطط والوثائق) يُتجاهل فيرجع للانشر القديم بصمت. الملفات المولّدة من الكاتب الحالي snake_case فلا أثر عملي.
- **الإصلاح المقترح:** اقبل الصيغتين مع أولوية موثقة، أو وثّق وأصدر تحذيرًا عند المفتاح غير المعروف.
- **اختبار مقترح:** features.json بـ PascalCase → يُقرأ العلم كما لو كتب يدويًا.

### BUG-055 — اختبار بيئة يعدّل حالة عالمية للعملية (env) دون مزامنة: flaky وتلوث بين الاختبارات المتوازية
- **الشدة:** Info · **الفئة:** الاختبارات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/guard-agent/src/library_tests.rs:106-122` (+ نمط مماثل في `guard-service/src/paths.rs:232-250` و`config_tests`)
- **الوصف:** `set_var` على `RADIAL_LAUNCHER_DATA_DIR` داخل اختبار يعمل بالتوازي مع آخرين في نفس الثنائي؛ observer آخر قد يرى القيمة الغريبة، وpanic قبل الاستعادة يترك البيئة ملوثة لبقية الrun.
- **الدليل:**
```rust
std::env::set_var("RADIAL_LAUNCHER_DATA_DIR", &custom);
assert_eq!(launcher_data_dir().unwrap(), custom);
```
- **الإصلاح المقترح:** حقن مسار صريح في الدوال قيد الاختبار بدل env، أو serial-exec للاختبارات البيئية (`#[serial]`) مع استعادة في Drop guard.
- **اختبار مقترح:** تشغيل الحزمة كاملة تحت `--test-threads=16` مرارًا دون فشل متقطع.

### BUG-056 — بديل «لا صورة» المحلي يُخزَّن كنجاح 30 يومًا فيحجب الفن دائمًا ولا يُحييه تغيير المفاتيح
- **الشدة:** High · **الفئة:** البيانات/المنطق · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/resolver.rs:106-108, 232-234`؛ `cache.rs:60-64`؛ `resolver.rs:63-68`
- **الوصف:** عند فشل كل المصادر (أوفلاين/لا مفاتيح) يُدمج `build_local_fallback` (بلا صورة) ثم يُدخل **بلا شرط** في كاش النجاح (TTL ‏30 يومًا). `resolve()` يرجع الكاش قبل أي مصدر/فشل، و`on_credentials_changed` يمسح الفشل ولا يمسح كاش الوسائط — إضافة مفاتيح صالحة لاحقًا لا تُحيي الفن حتى إعادة مسح يدوية. النتائج الجزئية (صورة بلا فيديو) تتجمد بدورها عن مصادر فيديو لاحقة.
- **سيناريو الإعادة:** أول تشغيل أوفلاين → كل الألعاب بلا فن لمدة 30 يومًا رغم عودة الشبكة/المفاتيح بعد دقائق.
- **الدليل:**
```rust
self.cache.insert(cache_key, merged.clone());
let _ = save_media_cache(&self.paths.cache_file, &self.cache);
let _ = self.failures.save(&self.paths.failure_cache_file);
```
- **الإصلاح المقترح:** لا تُخزّن نتيجة بلا صورة في كاش النجاح (أو TTL قصير جدًا لها)؛ ومسح كاش الوسائط عند تغيير بيانات الاعتماد.
- **اختبار مقترح:** فشل كل المصادر ثم نجاحها → الاستجابة الثانية يجب أن تحمل الصورة لا الـ fallback.

### BUG-057 — كتابات كاش الوسائط غير ذرّية، بلا مزامنة، وبإعادة كتابة الملف الكامل بعد كل resolve
- **الشدة:** High · **الفئة:** البيانات/فقدان البيانات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/cache.rs:166-176`؛ الاستدعاءات في `resolver.rs:67-74, 89-91, 230-234`
- **الوصف:** `fs::write` يقتطع الوجهة في مكانها: لا tmp+rename ولا `sync_all`. يطبق على `cache.json` و`overrides.json` و`cache_failures.json` و`steam_resolution_cache.json` ويُنفَّذ بعد **كل** `resolve()`. انقطاع/انهيار منتصف الكتابة أو كاتبان متزامنان → JSON مبتور → كل محمّل يرجع فارغًا بصمت فتضيع كل الوسائط المخزنة **وأوامر Fix-Match المستخدم**. وأيضًا كلفة O(n) لكل لعبة (O(n²) للمكتبة كلها).
- **الدليل:**
```rust
pub(crate) fn write_pretty_json<T: serde::Serialize>(...) -> std::io::Result<()> {
    ...
    let json = serde_json::to_string_pretty(value)?;
    fs::write(path, json)
}
```
- **الإصلاح المقترح:** كتابة ذرية tmp-فريد+rename+sync (النمط موجود في خدمة Guard `paths.rs`)؛ وتجميع/توقيت الحفظ بدل الحفظ الفوري لكل resolve.
- **اختبار مقترح:** قتل العملية منتصف كتابة كبيرة → الملف السابق سليم؛ وحلّ مكتبة 500 لعبة بكتابة واحدة مجمعة.

### BUG-058 — «حفظ ذري» لمكتبة الاكتشاف: اسم tmp ثابت مشترك وبلا مزامنة قبل rename
- **الشدة:** Medium · **الفئة:** البيانات/التزامن · **الحالة:** مؤكد (بلا fsync) / مشتبه (نتيجة السباق)
- **المكان:** `crates/discovery/src/scan_service.rs:113-127`
- **الوصف:** tmp باسم ثابت `{path}.tmp` لا بيانات فريدة: كاتبان متزامنان قد يسرق أحدهما ملف الآخر الجاري أو يفشل بغياب المصدر؛ فشل الـ rename يترك `.tmp` يتيمًا بلا تنظيف. ولا `sync_all` قبل الـ rename ففقدان طاقة بعد الـ rename قد يترك `library.json` تالفًا رغم اسم «atomic».
- **الدليل:**
```rust
let tmp = PathBuf::from(format!("{}.tmp", path.display()));
fs::write(&tmp, json)?;
fs::rename(&tmp, path)
```
- **الإصلاح المقترح:** tmp فريد (pid+counter مثل خدمة Guard) + `sync_all` قبل rename + تنظيف عند الخطأ.
- **اختبار مقترح:** حفظان متزامنان من خيطين → لا فشل ولا يتيم؛ وانقطاع محاكى قبل rename يبقي الملف القديم.

### BUG-059 — نقل HTTP: بلا مهلة قراءة/كلية، وAgent جديد (اتصال TLS جديد) لكل طلب
- **الشدة:** Medium · **الفئة:** الأداء/التعليق · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/models.rs:194-214`؛ افتراضيات ureq 2.12.1 ‏(`Cargo.lock`)
- **الوصف:** `ureq::get/post` بلا Agent مشترك = handshake TLS جديد لكل بحث مرشح. افتراضيات الإصدار المثبت: مهلة وصل 30s، **مهلات قراءة/كتابة/كلية `None`**، إعادة توجيه 5، `https_only=false`. نقطة تقطير بطيئة في أي مصدر تحجب `resolve()` للأبد على خيط المستدعي — لا مهلة لكل مصدر ولا للخط كله في `resolver.rs`. (إيجابي: التحقق TLS مفعّل، والـ Authorization لا يُمرَّر عبر redirects افتراضيًا؛ لكن غياب `https_only` لا يرفض تخفيض https→http، والجذور من لقطة webpki بالحزمة لا مخزن OS.)
- **الدليل:**
```rust
fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
    let mut req = ureq::get(url);
    ...
    map_ureq(req.call())
}
```
- **الإصلاح المقترح:** Agent مشترك واحد؛ مهلات قراءة/كلية صريحة (مثلًا 10s قراءة/30s كلية) ومهلة خط كاملة في الـ resolver؛ و`https_only(true)` إن أمكن.
- **اختبار مقترح:** خادم يقطّر بايت/ثانية → `resolve` يعود بخطأ ضمن المهلة المعلنة (يحتاج اختبار نقل حقيقي، غائب اليوم BUG-086).

### BUG-060 — أخطاء قراءة جسم HTTP تُبتلع كجسم فارغ ثم تُخزَّن NotFound لـ 7 أيام؛ وسقف 20MB المعلن غير مطبق أصلًا
- **الشدة:** Medium · **الفئة:** معالجة الأخطاء/البيانات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/models.rs:217-229`؛ `cache.rs:10, 74-80`؛ استهلاك في `sources/steam.rs:98-103`، `sgdb.rs:53-58`، `proxy.rs:43-48`
- **الوصف:** `resp.into_string().unwrap_or_default()` — ureq يخطئ فوق 10MiB (بعد فك الضغط) أو على قراءة مبتورة، فتصبح `""` مع بقاء status. ‏200 بجسم تالف → «invalid JSON» → `NotFound` يُحظر المصدر للعبة 7 أيام. وثابت `MAX_IMAGE_BYTES` ‏(20MB) ودالة `validate_image_size` **لا تستدعيهما أي كود إنتاجي** (definition+test فقط — بحث شامل)؛ خط الوسائط لا يdownload بايتات صور أصلًا فالسقف المعلن وهمي في هذا المسار.
- **الدليل:**
```rust
Ok(resp) => {
    let status = resp.status();
    let body = resp.into_string().unwrap_or_default();
    Ok(HttpResponse { status, body })
}
```
- **الإصلاح المقترح:** حوّل خطأ الجسم إلى `Network`/transient (لا NotFound) مع body مقطوع عند حد معلن؛ واحذف السقف الميت أو طبّقه حيث تُجلب البايتات فعلًا.
- **اختبار مقترح:** استجابة 200 بجسم 11MiB → لا NotFound مخزن؛ بل خطأ عابر قابل لإعادة المحاولة قريبًا.

### BUG-061 — تصنيف حالات HTTP يخلط 400/401/403 كـ«مفتاح فاسد» بشرط دائري دائمًا، ويتجاهل `Retry-After` كليًا
- **الشدة:** Medium · **الفئة:** منطق/شبكة · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/sources/mod.rs:61-81`؛ `resolver.rs:286-291`؛ `models.rs:179-183`؛ `failure_cache.rs:45-51`
- **الوصف:** (أ) 400 (قد يكون خطأ استعلامنا نحن) و401/403 (قد يكون WAF على Steam بلا مفتاح أصلًا) كلها `InvalidKey` بحظر 24h للعبة/مصدر. (ب) شرط التسجيل في الـ resolver دائم الصدق شكليًا (`!matches(InvalidKey) || == InvalidKey`) — فرع ميت يوثق نية مكسورة. (ج) `HttpResponse` يحمل status+body فقط: ترويسات `Retry-After`/حدود المعدل تُرمى عند النقل فلا مصدر يلتزم بتلميحات التراجع (IGDB يستخدم [300,900]ms ثابتة)؛ وبقية المصادر بلا retry ‏429 إطلاقًا (فشل فوري + حظر 24h).
- **الدليل:**
```rust
400 => (MediaFailureKind::InvalidKey, String::from("invalid key (400)")),
...
if !matches!(kind, MediaFailureKind::InvalidKey)
    || kind == MediaFailureKind::InvalidKey
{
    self.failures.record(unique_id, source_name, kind, self.clock);
}
```
- **الإصلاح المقترح:** صنّف 403/401 بلا سياق مفتاح كعابرة؛ ومرّر الترويسات عبر `HttpResponse` واحترم `Retry-After`؛ وأصلح الشرط للحالة المقصودة (تسجيل InvalidKey الحقيقي فقط أو لا تسجيل بلا مفتاح مُعدّ).
- **اختبار مقترح:** 403 من Steam بلا مفاتيح IGDB/SGDB → لا سجل `InvalidKey`؛ و429 مع `Retry-After: 2` → إعادة محاولة بعد ثانيتين تقريبًا.

### BUG-062 — ثغرات توكن IGDB: ربط بـ client_id فقط (تدوير السر لا يُبطل)، مسار override بلا تجديد 401، تسريب طوابع زمنية بلا سقف، وحساب انتهاء متفائل
- **الشدة:** Medium · **الفئة:** منطق/موارد · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/sources/igdb.rs:21/109, 41-44, 82-85, 165-194, 206-242`
- **الوصف:** (أ) التوكن مربوط بـ `client_id` لا بالسر: تدوير السر بنفس الـ id يعيد استخدام التوكن القديم حتى انتهائه ما لم يُستدعَ `on_credentials_changed`. (ب) مسار override ‏(165-194) بلا retry تجديد عند 401 بينما مسار المرشحين لديه (218-237) → توكن منتهٍ = فشل `InvalidKey` للأوامر اليدوية. (ج) في حلقة المرشحين عند 401 يبقى `fresh_token` محليًا ثم تستمر اللاحقات بإرسال التوكن الأصلي المنتهي (`&token` عند 210) فيعيد جلب توكن لكل مرشح. (د) `request_timestamps_ms` push-only بلا تقليم إطلاقًا — نمو غير محدود في resolver طويل العمر. (هـ) ‏`(expires_in - 300).max(60)`: `expires_in<=300` يُخزَّن 60 ثانية مضمونة الفشل بـ401؛ والحساب بلا فحص على فيض/سالب (release يلتف، debug قد يpanic).
- **الدليل:**
```rust
if bound_id == id && now < self.token_expires_ms { return Ok(tok.clone()); }
```
- **الإصلاح المقترح:** اربط التوكن ببصمة (id+secret)؛ وحّد مسار التجديد لكل المسارات وحدّث المتغير في الحلقة؛ قلّم الطوابع لمنافذ المعدل الفعلية؛ وclamp ‏`expires_in` الصالح فقط.
- **اختبار مقترح:** تدوير سر بنفس id → توكن جديد؛ وoverride بتوكن منتهٍ → تجديد ونجاح؛ وآلاف الطلبات → حجم قائمة الطوابع محدود.

### BUG-063 — Steam يخترع روابط hero/logo دائمًا فتُحسب «صورة حقيقية» وتحجب كل البدائل؛ ومعرّف معروف فاشل لا يسقط لبحث العنوان
- **الشدة:** Medium · **الفئة:** منطق بيانات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/sources/steam.rs:13-18, 98-104, 151-153, 174-180`؛ `models.rs:129-134`؛ `resolver.rs:171-202`
- **الوصف:** رابطا `library_hero.jpg`/`logo.png` يُبثّان بلا شرط؛ `has_image()` تصبح true فيتخطى الـ resolver ‏SGDB/Wikipedia. ألعاب أقدم/أنواع بلا hero تحصل على صورة 404 مكسورة في الواجهة وبلا أي مصدر بديل يُستشار. و`known_app_id` الفاشل في التفاصيل يرجع `Failed(NotFound)` بلا سقوط لبحث العنوان، فيتسمم Steam لسبعة أيام على معرّف قديم/بأصفار بادئة (`"0480"` يجتاز `!= "480"` عند :15 ثم يفوّت `json.get(app_id)` عند :104).
- **الدليل:**
```rust
let hero_url = format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/library_hero.jpg");
let logo_url = format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/logo.png");
```
- **الإصلاح المقترح:** تحقق من وجود الأصل (أو ضع هذين كمرشحين لا كصور مثبتة) واسمح للبدائل عند غياب الفن الفعلي؛ وأسقط لبحث العنوان عند فشل المعروف؛ وطبّع المعرّفات رقميًا قبل المقارنات.
- **اختبار مقترح:** لعبة بلا library_hero ومع SGDB صالح → نتيجة SGDB لا رابط 404 ‏Steam.

### BUG-064 — علامات dedup الشبحية: لعبة سقطت بالاسم تظل تحظر ألعابًا مميزة لاحقة بـ exe/مجلدها
- **الشدة:** Medium · **الفئة:** منطق discovery · **الحالة:** مؤكد من الكود (تتبع)
- **المكان:** `crates/discovery/src/dedup.rs:100-126, 128-164`
- **الوصف:** علامتا exe path وinstall dir تُدرجان **قبل** فحص الاسم الذي قد يُسقط اللعبة بالمطابقة الاسمية؛ لا تراجع أبدًا. لعبة G2 تسقط باسم G1 المحفوظة لكن exe‏ B ومجلد I2 يبقيان مسجلين، فتُهيمن لاحقًا على لعبة Registry شرعية بمجلد I2 رغم أن G2 غير موجودة في الناتج.
- **الدليل:**
```rust
if let Entry::Vacant(slot) = seen_exe_paths.entry(norm_exe) {
    slot.insert(game.clone());
} else { dominated = true; }
...
seen_install_dirs.insert(norm_dir, game.clone());
```
- **الإصلاح المقترح:** أدرج العلامات بعد القبول النهائي فقط، أو أعد إخراجها عند أي إسقاط؛ واختبِر حالة «الشبح» صراحة.
- **اختبار مقترح:** ثلاثية [G1‏ Steam، G2‏ بنفس الاسم/exe-مختلف/مجلد-I2 مسقطة، G3 بـ I2] → G3 يجب أن تبقى.

### BUG-065 — اختبار «المميّز الرسمي» في dedup يعتمد نصوصًا خامًا (شرطة أخيرة/حقول فارغة/أصفار بادئة) فنبقي مكررًا أو نسقط أصليًا خطأً
- **الشدة:** Low · **الفئة:** منطق dedup · **الحالة:** مؤكد (الهيكل) / مشتبه (الحالات الحدية)
- **المكان:** `crates/discovery/src/dedup.rs:128-164` (جدول الاسم يحمل أول حامل فقط: 160-162)
- **الوصف:** (أ) الجدول الاسمي يُملأ عند الـ vacant فقط؛ لعبة ثانية مميزة رسمية بنفس الاسم المحفوظة لا تُضاف، فثالثة مكررة للأخيرة (بمسار/شرطة مختلفة) قد تمر مقابل الأولى وحدها. (ب) المقارنات نصوص خام (`eq_ignore_ascii_case` على install_dir/launch_target): ‏`C:\Games\X\` مقابل `C:\Games\X` «مميزة» كاذبة؛ ورسميان بمجلد فارغ لا يستطيعان التميز أبدًا فيسقط الثاني دائمًا. و`has_distinct_steam_id` يعامل `"0101"` و`"101"` معرّفين متمايزين.
- **الدليل:**
```rust
&& !game.install_dir.eq_ignore_ascii_case(&existing.install_dir)
&& !game.launch_target.eq_ignore_ascii_case(&existing.launch_target);
```
- **الإصلاح المقترح:** طبّع المسارات (بلا شرطة أخيرة، حلّ رموز) والمعرّفات رقميًا قبل المقارنة؛ وأدرج كل المحفوظين في الجداول حتى الرسميين المميزين.
- **اختبار مقترح:** نفس اللعبة بشرطة أخيرة مختلفة تُسقط؛ وثالثة مكررة للثانية الرسمية تُسقط.

### BUG-066 — مسارات من manifests تخرج من مجلد التثبيت (`join` بأهداف مطلقة/`..`) فترتبط المكتبة بـ exe غريب
- **الشدة:** Medium · **الفئة:** منطق/أمان بيانات · **الحالة:** مؤكد من الكود (لا فحص احتواء)
- **المكان:** `crates/discovery/src/providers/steam.rs:78`؛ `epic.rs:48-51`؛ `xbox.rs:52-57`
- **الوصف:** `Path::join` بقيمة مطلقة يستبدل الأساس، وبمقاطع `..\` يعبر للخارج. ‏ACF ‏`installdir` مختلق (`..\..\Windows`)، أو Epic ‏`launch_executable`، أو Xbox ‏`Executable Name` يسجل exe خارج مجلد اللعبة (Xbox يكتفي بـ `is_file`). الأثر: ربط خاطئ في `library.json` وتلوث هوية dedup، وSteam يمسح الدليل الهارب بحثًا عن «exe أساسي». الـ manifests محلية/شبه موثوقة فالشدة متوسطة.
- **الدليل:**
```rust
let install_dir = steamapps.join("common").join(state.get_str("installdir")?);
```
- **الإصلاح المقترح:** بعد الـ join تحقق من الاحتواء النصي/الدلالي تحت الأساس وارفض الخارج بـ note؛ وطبّع المكوّنات قبل الربط.
- **اختبار مقترح:** ACF بـ `installdir: ..\..\evil` → لا لعبة خارج `common` ولا exe غريب مسجل.

### BUG-067 — معرّفات المتاجر تُلصق بلا تعقيم في URIs التشغيل، ومزودات بلا أي فحص وجود فتصبح أهداف تشغيلها ألعابًا خاطئة
- **الشدة:** Medium · **الفئة:** منطق/حقن URI · **الحالة:** مؤكد من الكود
- **المكان:** `epic.rs:56`؛ `ea.rs:44`؛ `ubisoft.rs:30`؛ `battlenet.rs:61,104`؛ `xbox.rs:59`؛ `steam.rs:89`؛ `gog.rs:31`؛ غياب التحقق في `epic.rs:42-62` و`gog.rs:17-53`
- **الوصف:** ‏`app_name` ‏Epic‏ JSON تعسفي (`/ ? # %` مسافات) يُلصق في `com.epicgames.launcher://apps/{app}...` بلا `url_encode` — حقن باراميترات/مسار URI وتشغيل لعبة خاطئة. معرّفات registry (EA/Ubisoft/GOG/BNet/PFN) لا تحوي `\` لكن قد تحوي `/ ? # !`. ولا `url_encode`/تحقق رقمي في أي مسار. ويتضاعف بغياب فحوص الوجود: Epic لا يتحقق `is_dir/is_file` إطلاقًا، GOG لا يتحقق `PATH/EXE`‏، Ubisoft يبث `exe_path` فارغًا دائمًا — صفوف registry هامدة تصبح مداخل شبحية هدف تشغيلها تطبيق آخر.
- **الدليل:**
```rust
&format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true"),
```
- **الإصلاح المقترح:** `url_encode`/تحقق رقمي لكل معرّف قبل اللصق؛ وفحص وجود للمجلد/الهدف حيث توفر مصدر الحقيقة، أو وسم المدخل «غير متحقق» وإخفاؤه من التشغيل.
- **اختبار مقترح:** Epic بـ `app_name = "x?action=uninstall"` → URI معقّم أو اللعبة تُرفض؛ وصف GOG بلا مجلد → لا مدخل قابل للتشغيل.

### BUG-068 — FolderScan يحوّل أي هدف `.url` واختصارات `.bat/.cmd` إلى «ألعاب»، وحارس `\windows\` يُخدع بالشرطة الأمامية
- **الشدة:** Medium · **الفئة:** منطق discovery · **الحالة:** مؤكد من الكود
- **المكان:** `crates/discovery/src/providers/folder_scan.rs:188-209, 225-254`
- **الوصف:** أي سطر `URL=` في أي `.url` (‏`http://`، ‏`file://`، أي مخطط) يصبح لعبة FolderScan قابلة للتشغيل (`URL_<name>`) — اختصارات مثبتّات/محدّثات سطح المكتب تُعرض كألعاب. وأهداف `.lnk` بامتدادات `.bat/.cmd` مقبولة والملف نفسه هدف التشغيل. حارس النظام فحص substring على صورة `\` المائلة المُخفضة: ‏`C:/Windows/...` يتهرب.
- **الدليل:**
```rust
let Some(target) = text.lines().find_map(|line| {
    line.trim().strip_prefix("URL=").or_else(|| line.trim().strip_prefix("url="))
}) ...
```
- **الإصلاح المقترح:** قصر `.url` على مخططات ألعاب معروفة (`steam://` ونحوه)؛ وارفض أهداف batch/script كألعاب؛ وطبّع الشرطتين قبل فحص النظام.
- **اختبار مقترح:** `.url` بهدف `https://example.com` و`.lnk` لملف `.bat` → لا مدخل لعبة.

### BUG-069 — حلّ ShellLink يفشل بصمت على خيوط MTA، ودورة COM كاملة لكل اختصار، وفحص UNC قد يعلّق المسح للأبد
- **الشدة:** Medium · **الفئة:** منطق/تعليق · **الحالة:** مؤكد (الـ apartment) / مشتبه (تعليق UNC)
- **المكان:** `crates/discovery/src/providers/lnk.rs:13-23, 34`؛ `folder_scan.rs:225`؛ `lib.rs:10-15`
- **الوصف:** `CoInitializeEx(STA)` على خيط MTA مسبقًا يرجع `RPC_E_CHANGED_MODE` → كل حلّ ‏`.lnk` يرجع `None` بصمت لذلك الخيط (و`discover_all()` يعمل على خيط المستدعي؛ `scan_service` وحدها تفرخ خيوطًا جديدة). كل اختصار يدفع دورة init/uninit كاملة. ثم `target.is_file()` يتبع المسار — هدف UNC ميت هناك (أو في فحوص أي مزود) يحجب على مهلات SMB التي لا تستطيع مهلة الـ scan-service مقاطعتها (BUG-071). و`SLGP_RAWPATH` يترك `%VAR%` غير موسّعة فيسقط الاختصار عند بوابة `is_file`.
- **الدليل:**
```rust
let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
if initialized.is_err() { return None; }
```
- **الإصلاح المقترح:** فاوض على الشقة الحالية (استخدم الخيط كما هو أو افرز محلّل الاختصارات في خيط STA مخصص طويل العمر)؛ ووسّع المتغيرات؛ ولا تتبع شبكيًا في مسار المسح بلا مهلة.
- **اختبار مقترح:** استدعِ المزود من خيط MTA → اختصارات ‏`.lnk` تُحل؛ وهدف UNC غير قابل للوصول → لا تعليق بلا نهاية.

### BUG-070 — مهلات scan-service تسرّب خيوط مزودات زومبي لا تُقتل ولا تُلغى؛ وفجوات حفظ الكاش عند الفشل
- **الشدة:** Medium · **الفئة:** إدارة الموارد/المنطق · **الحالة:** مؤكد من الكود
- **المكان:** `crates/discovery/src/scan_service.rs:26-43, 45-98`
- **الوصف:** الخيط المفرَّخ لا يُضمَّن (join) أصلًا عند انتهاء المهلة — لأن `GameProvider` بلا إلغاء تعاوني. إعادة المسح المتكررة تراكم خيوطًا معلقة تمسح متزامنة (FolderScan عالق على junction/UNC نموذجيًا). فجوات الحفظ: (أ) مزود يرجع فارغًا بسرعة (registry غير مقروء) ليس «فاشلًا» فتُرمى ألعابه المخزنة سابقًا؛ (ب) مطابقة المصدر المحفوظ حساسة للحالة حرفيًا (`"steam"` المخزنة لا تُحفظ عندما يمهل ‏`"Steam"`)`.
- **الدليل:**
```rust
std::thread::spawn(move || { let result = provider.discover(); let _ = tx.send(result); });
...
Err(_) => { failed_sources.insert(name.clone()); ... break; }
```
- **الإصلاح المقترح:** إلغاء تعاوني عبر علم إيقاف يفحصه المزودون في حلقاتهم + join محدود؛ وعامل «رجوع فارغ غير متوقع» كمشتبه فاحفظ الكاش لذلك المصدر؛ وطبّع مقارنة المصدر.
- **اختبار مقترح:** مزود معلق قابل للإلغاء → بعد المهلة لا خيط حي؛ ومزود فارغ سريع → ألعاب الكاش لذلك المصدر محفوظة.

### BUG-071 — مطابقة Battle.net الاحتياطية بالمجلدات غير حتمية (ترتيب HashMap) وقائمة على الاحتواء النصي
- **الشدة:** Medium · **الفئة:** منطق discovery · **الحالة:** مؤكد من الكود
- **المكان:** `crates/discovery/src/providers/battlenet.rs:11-13, 96-108`
- **الوصف:** `products` ‏HashMap (ترتيب تكرار عشوائي لكل نسخة). عندما يحوي اسم مجلد قصير عناوين منتجات عديدة، `find` النصي (احتواء متبادل مُخفض) يرجع مطابقة اعتباطية → هدف `battlenet://{uid}` خاطئ وهوية `BNet_{uid}` خاطئة تتغير بين التشغيلات. وفروع المجلدات لا تسجل في `seen` ‏(77-118)، وجذور مكررة (EA ‏ProgramFiles/ProgramW6432 متماثلة، Xbox) تعيد بث نفس الألعاب داخل المزود (dedup downstream يخفي المداخل لا كلفة المسح).
- **الدليل:**
```rust
let matched = products.iter().find(|(_, title)| {
    name.to_ascii_lowercase().contains(&title.to_ascii_lowercase())
        || title.to_ascii_lowercase().contains(&name.to_ascii_lowercase())
});
```
- **الإصلاح المقترح:** فرز حتمي (أفضل تطابق بطول/تطابق كلمات)؛ وسجّل فروع المجلدات في `seen`.
- **اختبار مقترح:** مجلد باسم محتوىً في عنوانين → المطابقة الحتمية الموثقة نفسها كل مرة.

### BUG-072 — إرشادات RegistryProvider: ناشر «EA» كـ substring يطابق Team17، واستبعاد «Git» يطابق Digital، وتقصير DisplayIcon بالفاصلة يكسر المسارات المقتبسة
- **الشدة:** Medium · **الفئة:** منطق discovery · **الحالة:** مؤكد من الكود
- **المكان:** `crates/discovery/src/providers/registry_provider.rs:48-101, 134-155, 214-221`؛ `registry.rs:134-138`
- **الوصف:** `PUBLISHERS` تحوي `"EA"` فـ `contains("ea")` يطابق «Team17» و«Dear…». وأي ‏DisplayName يحوي `"Git"` يُستبعد — يشمل «…Digital…» («d-i-g-i-t»). و`is_game` يشتعل على substrings ‏`Game/Edition/Remastered/Launcher/Player` (أدوات مساعدة إيجابيات كاذبة). وتفكيك ‏DisplayIcon بـ `split(',')` يكسر مسارات مقتبسة تحوي فاصلة، وأيقونات `%VAR%` ‏REG_SZ لا تُوسَّع (تُوسَّع REG_EXPAND_SZ فقط) فيسقط للاحتياطي. وفرع الأيقونة يتجاوز فلتر الـ helper إلا قائمة سوداء قصيرة لا تلتقط `…Setup.exe`.
- **الدليل:**
```rust
PUBLISHERS.iter().any(|value| publisher.to_ascii_lowercase().contains(&value.to_ascii_lowercase()))
```
- **الإصلاح المقترح:** مطابقة حدود كلمات للناشرين؛ واستبعاد Git ككلمة مستقلة؛ ومحلّل DisplayIcon يحترم الاقتباس ويوسع REG_SZ؛ ووحد فلتر الـ helper في كل الفروع.
- **اختبار مقترح:** ناشر Team17 وأيقونة `"C:\A,B\g.exe",0` وعنوان فيه Digital → قرارات صحيحة موثقة.

### BUG-073 — `select_primary_exe`: الأكبر حجمًا يفوز، فلتر المساعدين يفوّت ويحظر خطأً، ومجلدات باسم `*.exe` مرشحة
- **الشدة:** Medium · **الفئة:** منطق discovery · **الحالة:** مؤكد من الكود
- **المكان:** `crates/discovery/src/providers/common.rs:71-80, 100-131, 193-227`
- **الوصف:** بعد فحوصات shipping/اسم/launcher يفوز **أكبر** exe متبقٍ حجمًا: ‏prereq مجمّع مثل `UEPrereqSetup_x64.exe` (الجذع ينتهي ‏`_x64` فتغيب قاعدة `ends_with("setup")` عنده) قد يهزم exe اللعبة الحقيقي. وبالمقابل النهايات المحظورة (`repair/helper/install/…`) تحجب ألعابًا شرعية (`ShipRepair.exe`). ‏`exe_files()` وتجميع ‏`Binaries\Win64` يصفّيان بالامتداد فقط بلا `is_file()` — **مجلد باسم `*.exe` مرشح** (بعكس FolderScan). وبـ `preferred_name=None` (احتياطي Registry) الفائز ببساطة أكبر غير-مساعد في المجلد.
- **الدليل:**
```rust
let size = path.metadata().map(|m| m.len()).unwrap_or_default();
(shipping, name_match, non_launcher, size)
```
- **الإصلاح المقترح:** ترتيب أولويات دلالي قبل الحجم؛ وفحص `is_file`؛ وقواعد helper مضبوطة بالجذع الكامل لا النهاية النصية.
- **اختبار مقترح:** مجلد فيه `UEPrereqSetup_x64.exe` (10MB) و`Game-Win64-Shipping.exe` (2MB) → يفوز الثاني؛ ومجلد `Fake.exe/` لا يُعد.

### BUG-074 — نقطة الـ Proxy وروابط الصور من كل المصادر موثوقة بالكامل بلا تحقق مخطط/مضيف
- **الشدة:** Medium · **الفئة:** الأمان/الشبكة · **الحالة:** مؤكد (الكود) / مشتبه (الاستغلال)
- **المكان:** `crates/media/src/sources/proxy.rs:12-29, 43-61`؛ `sgdb.rs:66-82`؛ `wikipedia.rs:41-50`؛ `igdb_mapper.rs:41-58`؛ مقابل بوابة اللانشر في `launcher-ui` (normalize يضيف شرطة فقط)
- **الوصف:** `media_proxy_url` يُقبل بأي مخطط/مضيف/مسار في الـ crate (لا allowlist، لا https إلزامي). JSON الـ Proxy ‏`MediaResult` موثوق جملة واحدة (فحص حضور صورة/فيديو فقط): proxy مخترق/شبكة محلية/ميتمان http يزور `source/app_id`/روابط ثم تُدمج وتُخزَّن 30 يومًا. نفس النمط لروابط صور SGDB/Wikipedia حرفيًا وأي مخطط، واستيفاء IGDB ‏`image_id`. لا تحقق مخطط https في أي مكان بالـ crate (بحث شامل). الاستغلال يتطلب التحكم بالـ proxy المضبوط أو نقطة TLS فهو مشتبه.
- **الدليل:**
```rust
let url = format!("{base}/resolve?name={}&candidates={}", url_encode(raw_name), url_encode(&joined));
```
- **الإصلاح المقترح:** اشترط https للمضيفات البعيدة (مع استثناء localhost موثق للاختبار)، وتحقق أن روابط الصور/الفيديو المدمجة https ومضيفها من مزود معروف أو على الأقل مخطط آمن.
- **اختبار مقترح:** proxy يرد بصورة `http://evil…` → تُرفض/تُستبعد الروابط غير الـ https.

### BUG-075 — معرّف SGDB التجاوزي يُلصق كما هو في مسار API (حقن مسار) وترتيب المقاسات قد يفيض i32
- **الشدة:** Low · **الفئة:** الأمان/منطق · **الحالة:** مؤكد (الحقن) / مشتبه (الفيض)
- **المكان:** `crates/media/src/sources/sgdb.rs:23-38, 66-89, 140-141`
- **الوصف:** ‏`override_id` من `overrides.json` يُستيفأ بلا تعقيم في `…/heroes/game/{game_id}` — قيمة مثل `../users/current` تغيّر طرف الـ API المستدعى حاملًا مفتاح الـ bearer (المعرّفات المشتقة بحثًا آمنة u64). والمقاسات تُصبّ `as i32` من i64 ثم تُضرب i32: قيم مختلقة 50000×50000 تفيض (panic في debug، التفاف فرز في release). المضيف ثابت فالأثر محصور في مسارات SGDB.
- **الدليل:**
```rust
let hero_url = format!("https://www.steamgriddb.com/api/v2/heroes/game/{game_id}");
...
.then_with(|| (b.width * b.height).cmp(&(a.width * a.height)))
```
- **الإصلاح المقترح:** تحقق رقمي/تعقيم للمعرّف التجاوزي؛ وحساب مساحة بـ i64 مع clamp.
- **اختبار مقترح:** override id بـ `../` يُرفض؛ ومقاسات 50000×50000 لا panic ولا يلتف الترتيب.

### BUG-076 — مصفوفات مرشحين بلا سقف تصل لكاش 30 يومًا (صور IGDB/SGDB/Proxy)
- **الشدة:** Low · **الفئة:** الأداء/البيانات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/sources/igdb_mapper.rs:36-75`؛ `sgdb.rs:66-107`؛ `proxy.rs:43-54`
- **الوصف:** IGDB يجمّع كل artworks/screenshots (الفيديوهات وحدها محدودة ‏`take(3)`)؛ SGDB يبقي كل الأبطال المرتبين؛ الـ Proxy يفك المصفوفات جملة. الحد الوحيد سقف ureq ‏10MiB — ما زال ينتج ~10⁵ مدخلات تُطبع pretty في `cache.json` عند كل حفظ (BUG-057).
- **الإصلاح المقترح:** سوّق ‏`take(N)` معلنًا لكل نوع مرشح (مثلًا 20) عند الاستقبال.
- **اختبار مقترح:** استجابة بـ 1000 artwork → المخزَّن ≤ السقف المعلن.

### BUG-077 — أول استجابة ≥400 تُجهض بقية المرشحين (Steam/Wikipedia/SGDB)
- **الشدة:** Low · **الفئة:** منطق شبكة · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/sources/steam.rs:43-46`؛ `wikipedia.rs:29-32`؛ `sgdb.rs:126-128`
- **الوصف:** 500/403 عابر على المرشح #1 يترك #2–#6 بلا محاولة (Wikipedia وحده يستثني 404 للاستمرار). ثم يُخزَّن الفشل ويُحجب المصدر عن اللعبة 24h رغم أن اسم مرشح آخر كان سيطابق.
- **الدليل:**
```rust
if resp.status >= 400 {
    let (kind, reason) = classify_http_status(resp.status);
    return SourceOutcome::Failed { kind, reason };
}
```
- **الإصلاح المقترح:** كمّل للمرشح التالي على أخطاء عابرة وسجّل أسوأ نتيجة فقط عند فشل الكل.
- **اختبار مقترح:** مرشح أول 403 ثم ثانٍ ناجح → نتيجة ناجحة بتrace موثّق.

### BUG-078 — دلالات كاش الفشل: طوابع مستقبلية تمدد الحظر، أنواع مجهولة تصبح NotFound ‏7 أيام، والمنتهيات لا تُقليم أبدًا، ومفاتيح حساسة للحالة مقابل مسح مُخفض
- **الشدة:** Low · **الفئة:** البيانات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/failure_cache.rs:34-51, 72-85, 112-153`
- **الوصف:** ‏`at` مستقبلي → `elapsed` سالب → حظر `ttl + skew`. ‏`kind` مجهول/مطبع خطأ يُحمَّل `NotFound` ‏(7d) بدل قابل إعادة المحاولة ‏(1d). ‏`load()` لا يصفّي TTL والمنتهي لا يُزال عند الحفظ — نمو رتيب للملف. ‏`NotAGame` ‏(30d) بلا منتج في الـ crate أصلًا. والمفاتيح حساسة للحالة بينما `clear_for_game` يخفض — مداخل عالقة ممكنة. ومحملات الكاش كلها `read_to_string` بلا سقف حجم على ملفات محلية.
- **الدليل:**
```rust
_ => Self::NotFound,
...
let elapsed = clock.now_unix_ms().saturating_sub(at_ms);
if elapsed < ttl { Some(...) }
```
- **الإصلاح المقترح:** عالِج المستقبلي كحديث الآن (clamp 0)؛ ومجهول النوع كـ Network؛ قلّم المنتهي عند الحفظ؛ ووحد حالة المفتاح.
- **اختبار مقترح:** طابع +1h مستقبل → حظر ≤ TTL لا TTL+skew؛ ونوع مجهول → 24h لا 7 أيام.

### BUG-079 — محلل ISO-8601 يتجاهل إزاحات المنطقة الزمنية، وقد يpanic على كسور ثوانٍ متعددة البايتات، ويقبل حقولًا خارج المدى
- **الشدة:** Low · **الفئة:** منطق/أخطاء · **الحالة:** مؤكد (الإزاحة/المدى) / مشتبه (الـ panic)
- **المكان:** `crates/media/src/time.rs:65-90`
- **الوصف:** لاحقة `+02:00` تُفصل وتُرمى (الوقت الحائطي يُعامل UTC) — طوابع غير UTC قديمة تزيح TTLs ساعات. لا تحقق مدى شهر/يوم/ساعة. و`padded[..3]` قد يpanic إن وقعت البايتة 3 داخل حرف متعدد البايتات (طابع كاش مختلق) — الإدخال ملفات كاش محلية فالشدة منخفضة. وسنوات ضخمة تفيض حساب `days_from_civil` بلا فحص.
- **الدليل:**
```rust
let time_no_tz = time_part.split(['+', '-']).next()?;
...
let padded = format!("{frac:0<3}");
padded[..3].parse().ok()?
```
- **الإصلاح المقترح:** طبّق الإزاحة أو ارفض الطوابع المزاحة صراحة؛ وقسّم بالحروف لا البايتات؛ وتثبت المدى قبل الحساب.
- **اختبار مقترح:** ‏`…+02:00` يُحسب كـUTC صحيح؛ وطابع بكسر `abé` لا يpanic.

### BUG-080 — دمج الوسائط يُسقط حقولًا وينسب مصدرًا مضللًا، وكاتب تجاوز Steam يمسح معرّفات IGDB/SGDB السابقة وحارس 480 يفوّت `0480`
- **الشدة:** Low · **الفئة:** منطق بيانات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/resolver_merge.rs:5-42`؛ `cache.rs:96-117`
- **الوصف:** `merge_into` لا ينسخ أبدًا `title` (العنوان القياسي من Steam يضيع ويبقى اسم الإدخال)، ولا `local_hero/logo_path` ولا `dominant_color` ولا تشخيصات ‏`*_lookup_result` لكل مصدر. وإن أعطى Steam ميتاداتا بلا صورة يبقى `source="Steam"` بينما لاحقًا `image_source="SteamGridDB"` — نسب مشوه. و`set_steam_override` يستبدل المدخلة كلها بمعرّفات IGDB/SGDB فارغة فيُسقط تجاوزات مخزنة بصمت. وحارس `aid=="480"` يفوّت `"0480"`/`"+480"`.
- **الدليل:**
```rust
if dst.source.is_empty() { dst.source = src.source; }
...
if !dst.has_image() && src_has_image { dst.hero_url = src.hero_url; ... }
```
- **الإصلاح المقترح:** انسخ الحقول الناقصة صراحة أو وثّق الإسقاط؛ وادمج التجاوز بدل استبداله؛ وطبّع حارس 480 رقميًا.
- **اختبار مقترح:** تجاوز Steam على مدخلة لها IGDB id → الـ IGDB id يبقى؛ و`"0480"` لا يُحفظ تجاوزًا.

### BUG-081 — أداء discovery: مكالمات known-folder ‏COM لكل مرشح، و`metadata()` داخل مقارن الفرز، ومسوح `seen` خطية، وتباع junctions
- **الشدة:** Low · **الفئة:** الأداء · **الحالة:** مؤكد من الكود (التكرار تجنّب بحث لا نهائي — مُتحقق: العمق محدود)
- **المكان:** `crates/discovery/src/dedup.rs:35-46`؛ `providers/common.rs:40-58, 143-166`؛ `providers/folder_scan_support.rs:7-23`؛ `folder_scan.rs:37-84`
- **الوصف:** `is_common_folder` يصدر 5 ‏`SHGetKnownFolderPath` لكل مرشح له install dir بلا أي تخزين. و`select_primary_exe` يستدعي `metadata()` مرة لكل مقارنة فرز. وقوائم `seen` خطية في عدة مزودات → O(n²). والتكرار نفسه **محدود العمق (2) فلا حلقة لا نهائية** — لكن junctions تُتبع (`is_dir/is_file` في كل مكان) فـ junction باسم مثل `Games` نحو جذر قرص/مكتبة آخر يضاعف/يهرب المسح (يُخفف بالـ uid seen فقط)، وفحوص `fixed_drive_roots` ‏(26 ‏`GetDriveTypeW`) تتكرر لكل مزود.
- **الدليل:**
```rust
let known_paths = [ known_folder(&FOLDERID_Desktop), ... ];
```
- **الإصلاح المقترح:** خزّن المجلدات المعروفة مرة للمهمة؛ والتقط الأحجام في مصفوفة واحدة قبل الفرز؛ واستخدم `HashSet` للـ seen؛ ولا تتبع junctions في المسح الافتراضي أو اكشفها ووثقها.
- **اختبار مقترح:** مكتبة 2000 مدخل → عدد مكالمات known-folder ثابت صغير؛ وjunction نحو الجذر → لا مسح هاربٍ.

### BUG-082 — تجاهل صامت لمسارات كاش المكتبة (BOM/مخطط≠2/أي عطل) فيُدهس عند الحفظ التالي؛ وسجل وسائط بلا سقف وبعناوين غير معقمة
- **الشدة:** Low · **الفئة:** البيانات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/discovery/src/scan_service.rs:100-111`؛ `crates/media/src/cache.rs:146-164`
- **الوصف:** `load_library_cache` يرجع فارغًا (ثم يُدهس عند الحفظ التالي) لـ: JSON بـ BOM (يفشل فحص `starts_with('{')`)، أو أي كائن ‏`schema != 2`، أو أي عطل تحليل — بلا نسخ احتياطي ولا تشخيص. و`append_media_log` يلحق عناوين بلا تعقيم (عنوان فيه newline يزور سطور السجل) في ملف لا يُدوَّر ولا يُسقَّف أبدًا، وينشئ أدلة/ملفات عند كل محاولة مصدر بما فيها التخطي.
- **الإصلاح المقترح:** عند التلف احفظ نسخة مرفوضة التاريخ قبل أي دهس وحذّر؛ وعقّم الأسطر في السجل ودوّره بسقف حجم.
- **اختبار مقترح:** مكتبة بـ BOM → تُقرأ بعد تجريد BOM أو تُحفظ نسختها التالفة قبل الدهس؛ وعنوان بنيو لاين → سطر سجل واحد سليم.

### BUG-083 — فلتر Steam fail-open على ‏stateflags، ومداخل Manual قد تنتحل مصادر رسمية
- **الشدة:** Low · **الفئة:** منطق discovery · **الحالة:** مؤكد من الكود
- **المكان:** `providers/steam.rs:54-77`؛ `providers/manual.rs:11-28`؛ `dedup.rs:12-33`
- **الوصف:** استبعاد `"Proton "` (مسافة ذيلية، احتواء مُخفض) يفوّت «Proton» العارية؛ وفلاتر substring ‏ (`SDK`, `Redistribut`, …) قد ترفض عناوين شرعية تحوي تلك التسلسلات. و‏`stateflags` الفاشل تحليله يُعامَل «مثبّت» (بسبب `is_some_and`). و`ManualProvider` يرجع مداخل `games.json` حرفيًا — مدخلة تدّعي `"Source":"Steam"` تحصل أولوية 0 وامتياز رسمي في dedup. ملف المستخدم أصلًا فالأثر محصور بالمكتبات المعدلة يدويًا/الخبيثة محليًا.
- **الإصلاح المقترح:** الحاجة لعلم تثبيت صريح قابل للتحليل أو رفض عند الغموض؛ وقصر امتياز المصدر الرسمي على مزودات النظام لا البيانات اليدوية.
- **اختبار مقترح:** مدخلة Manual بـ Steam → تُعامَل كمصدر يدوي لا رسمي؛ وstateflags تالف → لا لعبة شبحية.

### BUG-084 — ترتيب خط الوسائط الفعلي IGDB قبل Proxy مخالف للعقد الموثق (Steam→Proxy→IGDB→SGDB→Wiki→Local)
- **الشدة:** Info · **الفئة:** التوثيق/المنطق · **الحالة:** مؤكد (عدم التطابق) / مشتبه (أيهما المقصود)
- **المكان:** `crates/media/src/resolver.rs:138-168` مقابل `AGENTS.md:15` و`docs/ARCHITECTURE.md:30-32`
- **الوصف:** تعليقات الكود ترقّم IGDB «2» والـ Proxy «3»، فيُنفق حصة/مصادقة IGDB قبل الـ proxy المجاني على الأرجح. إما الكود أو الوثائق خطأ — يُرفع كدليل فقط لصاحب القرار.
- **الإصلاح المقترح:** وحّد الترتيب مع العقد الموثق أو حدّث العقد والأرقام في التعليقات مع تعليل.
- **اختبار مقترح:** اختبار ترتيب يكشف مصدر الوسائط الأول عند توفر الكل.

### BUG-085 — اختبارات الوسائط: المُحاكي يُخفي الترويسات والأجسام والترتيب ويُقنّع الطلبات غير المتوقعة بـ404؛ واختبار المعدل يخلط التراجع بالتباعد
- **الشدة:** Medium · **الفئة:** الاختبارات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/tests/support/mod.rs:29-55`؛ `tests/media_pipeline_test.rs:98-143, 254-257`؛ `src/lib.rs:74-77`
- **الوصف:** المطابقة أول-substring على قائمة مشتركة، وغير المطابق يرجع 404 مُصنَّعًا بدل إفشال الاختبار — طلبات زائدة/خاطئة مقنّعة. الترويسات والأجسام تُتجاهل (`_headers`/`_body`) فلا اختبار يلتقط authorization خاطئًا أو ترميز جسم توكن أو حقن استعلام IGDB (يُختبَر الـ escaper النقي فقط). واختبار المعدل: `sleep_noop` يُقدّم `FakeClock` فعليًا والتراجع 300ms وحده يحقق تأكيد التباعد ≥250ms — التباعد لا يُعزل ولا يُعدّ نداءات النوم. غياب كامل لاختبارات: `UreqTransport` نفسه (مهلات/حجم/redirects)، الـ proxy، Wikipedia، ترتيب SGDB ومسار التجاوز، تجاوز معرف Steam المعروف، BUG-056 وBUG-061 وBUG-080 وطوابع TTL المستقبلية. و`lib.rs:74-77` تأكيد شبه دائري. مشاركة أدلة ثابتة بـ `let _ = remove` للتنظيف المهمل قد تلوث/تُفلّي زيفًا.
- **الدليل:**
```rust
fn get(&self, url: &str, _headers: &[(&str, &str)], ...) ...
if let Some(pos) = q.iter().position(|(pat, _)| url.contains(pat)) { ... }
```
- **الإصلاح المقترح:** محاكي صارم يفشل على غير المتوقع ويتحقق من الترويسات/الأجسام؛ واختبار تباعد معزول بعدّ النداءات؛ وتغطية للمسارات المذكورة أعلاه.
- **اختبار مقترح:** تغيير مقصود في ترويسة Authorization يجب أن يُفشل اختبارًا حاليًا (لا يفعل).

### BUG-086 — اختبارات discovery: تعتمد على بيئة حقيقية (known folders)، وتتقاسم مسارات ثابتة فتتrace، وتفوت منطق المزودات حيث تعيش الأخطاء
- **الشدة:** Medium · **الفئة:** الاختبارات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/discovery/src/dedup.rs:179-189`؛ `scan_service.rs:171-213`؛ `providers/steam.rs:173-197`؛ `providers/folder_scan_tests.rs:9-89`؛ `providers/battlenet.rs:135-149`
- **الوصف:** اختبار القواعد العامة ‏`unwrap()` لمجلدات Desktop/Documents حقيقية — يفشل على CI غير تفاعلي. واختبارات scan/folder/steam تكتب تحت مسارات ثابتة مشتركة في `artifacts/...` (scan-service دليل ثابت واحد لكل التشغيلات) فعمليات `cargo test` المتوازية تتسابق على نفس `.tmp`/المكتبة، و`remove_dir_all().unwrap()` هش ضد AV على Windows. واختبار المهلة (نائم 300ms مقابل مهلة 40ms) قد يرعش إن تأخر خيط الـ harness ‏>260ms. فجوات تغطية في مواضع الأخطاء أعلاه بالضبط: لا اختبارات لمطابقة Epic/Xbox/GOG/EA/Ubisoft/Battle.net (اختبار BNet يثبّت جدول المنتجات فقط بما فيه `len()==16` هش)، ولا عبور مسارات الـ manifests، ولا تحليل XML ‏Xbox، ولا سلوك شقق ‏`.lnk`، ولا قراءة قيم registry (المصنّف النقي فقط)، ولا ترشيح `select_primary_exe`. والـ fixture الـ dedup يُؤكَّد مرتين بلا حالات جديدة (لا ghost/third/شرطة).
- **الإصلاح المقترح:** كنّي مجلدات الاختبار أو تجاوز بـ skip مصرح؛ أدلة فريدة لكل تشغيل + تنظيف بـ guard؛ واختبارات المزودات المذكورة ب fixtures محايدة.
- **اختبار مقترح:** تشغيل متوازٍ ×5 بلا فشل متقطع على CI بلا Desktop.

### BUG-087 — أمر `launch_game` تنفيذ كود تعسفي لأي محتوى WebView (ShellExecuteW بلا تحقق من الهدف)
- **الشدة:** High · **الفئة:** الأمان/أسطح الأوامر · **الحالة:** مؤكد (التصميم) — يتطلب اختراق محتوى WebView
- **المكان:** `crates/launcher-ui/src/library_launch.rs:47-60, 231-283`؛ التسجيل `main.rs:78`؛ المدخلات `library_commands.rs:92-100`؛ أهداف القشرة `library_launch.rs:125-151` ومساعد `is_shell_target`
- **الوصف:** واجهة Tauri تستقبل `launch_target/launch_args/exe_path/working_dir` من الـ frontend وتطلقها عبر `ShellExecuteW` بلا أي قائمة سماح؛ `is_shell_target` يقبل أي ‏`contains("://")` و`steam:` و`shell:appsfolder` إلخ. هدف مجلد يختار أول ‏`.exe` غير «مساعد» بقائمة حظر تافهة التجاوز (`evil.exe` مثلًا). عجلات المجلدات تعرض `.bat/.cmd/.msc/.lnk/.url` كأهداف. مع CSP بـ `unsafe-inline` و`withGlobalTauri:true` (BUG-105/106) أي XSS يتحول فورًا إلى تشغيل exe/بروتوكول تعسفي بوسائط تعسفية بحساب المستخدم.
- **سيناريو الإعادة:** حقن JS واحد (حالي أو مستقبلي من ميتاداتا وسائط) يستدعي `invoke("launch_game", {launchTarget:"ms-settings:…"/مسار exe خبيث…})`.
- **الدليل:**
```rust
let result = unsafe {
    windows::Win32::UI::Shell::ShellExecuteW(None,
        PCWSTR(operation.as_ptr()), PCWSTR(target_wide.as_ptr()),
        PCWSTR(args_wide.as_ptr()), /* working_dir … */
        SW_SHOWNORMAL) };
```
- **الإصلاح المقترح:** تأصيل كل هدف تشغيل في مكتبة مكتشفة (مطابقة لمدخل حالي بما فيه args) أو قائمة مخططات صريحة؛ ورفض أهداف الشل العامة.
- **اختبار مقترح:** أي هدف خارج المكتشف (http تعسفي، exe غير مجدول) → يُرفض رغم سلامة شكله.

### BUG-088 — سطح ملفات/مسارات Tauri غير مقيد: قراءة/كتابة/تعداد تعسفي من أي سكربت واجهة
- **الشدة:** High · **الفئة:** الأمان/أسطح الأوامر · **الحالة:** مؤكد من الكود
- **المكان:** `library_launch.rs:125-151` ‏(`open_game_location`)؛ `library_wheel.rs:26-51` ‏(`load_sub_wheel`)؛ `settings_commands.rs:91-116` ‏(تصدير/استيراد)؛ `icon_commands.rs:37-50`
- **الوصف:** (أ) ‏`open_game_location`: أي مسار موجود يُفتح في Explorer بلا فحص انتماء للعبة مكتشفة. (ب) ‏`load_sub_wheel(name, source)`: ‏`PathBuf::from(name)` إن وُجد يُحمَّل مباشرة، وإلا `…join(&target)` — و`join` بهدف مطلق **يستبدل** الأساس، فيعدد أدلّة/ملفات تعسفية (`load_folder_wheel`). (ج) ‏`export_settings(dest)` يكتب JSON في أي مسار وينشئ أدلته؛ ‏`import_settings(src)` يقرأ أي مسار. (د) ‏`get_game_icon` يقرأ أي ملف صورة بلا سقف حجم ويعيده base64 للواجهة. النتيجة (مع BUG-087): أي محتوى مخترق يقرأ صورًا ويعدّد أدلّة ويدَهس ملفات.
- **الدليل:**
```rust
let mut explorer = Command::new("explorer.exe");
if path.is_file() { explorer.arg(format!("/select,{}", path.display())); }
else { explorer.arg(path); }
```
- **الإصلاح المقترح:** قيّد كل أوامر المسار بمجلدات البيانات/المكتبة المكتشفة مع حلّ تطبيع يرفض الخارج؛ وسقّف حجم الأيقونة.
- **اختبار مقترح:** مسارات `C:\Windows\…` و`../..` وأهداف مطلقة في كل أمر → رفض موثق.

### BUG-089 — DPAPI (حكم H): entropy معدوم وscope مستخدم ضمني، وفشل فك التحميل صامت مع سقوط لنص صريح وإحياء مفاتيح محذوفة
- **الشدة:** High · **الفئة:** الأمان/البيانات/الأسرار · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/src/media_dpapi.rs:43-114` (وخاصة 54-64، 92-113)؛ سلسلة التحميل `media_resolve.rs:26-77, 209-256`؛ البطاقة المحلية `media_legacy_keys.rs:1-3`
- **الوصف (تفاصيل H):** ‏`CryptProtectData`/`CryptUnprotectData` بعلم `1` فقط (`CRYPTPROTECT_UI_FORBIDDEN`) وentropy ‏`null` في الاتجاهين وبلا `LOCAL_MACHINE` → scope ضمني ‏CurrentUser (مقصود لبيانات المستخدم لكن نقل الإعدادات لمستخدم/حاسب آخر يجعل البلوب غير قابل للفك). فشل **الحفظ** يُنشر خطأ بصواب، لكن فشل **التحميل** صامت: `unprotect` يرجع `None` فيسقط لاحقًا لحقول نصية صريحة في `settings.json` ثم لملف `keys.json` النصي القديم — وحذف المفاتيح من الواجهة يزيل مفاتيح `settings.json` فقط ولا يلمس `keys.json` فتُبعث المفاتيح الملغاة عند التحميل التالي. ونفس وصف `"IGDB_SECRET"` يُستعمل لمفتاح SGDB أيضًا ولا يُتحقق من الوصف عند الفك.
- **سيناريو الإعادة:** نسخ ‏`settings.json` لحاسب آخر → المفاتيح «تختفي» بصمت (سلوك ظاهر كلا شيء) أو تُستخدم نسخة نصية قديمة؛ مستخدم يدوّر مفتاحه بمسحه من الواجهة → يعود من `keys.json` غير الممسوح.
- **الدليل:**
```rust
CryptProtectData(&input, description.as_ptr(), std::ptr::null(), // entropy: null
    std::ptr::null_mut(), std::ptr::null_mut(), 1, &mut output)   // 1 = UI_FORBIDDEN only
```
```rust
if ok == 0 || output.pb_data.is_null() {
    return None;
}
```
- **الإصلاح المقترح:** فك تشفير فاشل = تحذير مرئي (حالة مفتاح «تالف/منقول») لا صمت؛ ومسح المفاتيح يمسح `keys.json` أيضًا أو يرفض العمل طالما بقي؛ وentropy مستقل لكل مفتاح؛ ووثّق/اختبر سيناريو عدم قابلية النقل.
- **اختبار مقترح:** ضع بلوب DPAPI من مستخدم آخر → الواجهة تُبلّغ بفشل فك صريح؛ وامسح من الواجهة مع وجود `keys.json` → التحميل التالي لا يعيد المفتاح.

### BUG-090 — كتابات `settings.json`/`features.json` غير ذرّية متعددة الكتّاب بلا أقفال؛ والملف التالف يُمسح لحفظ تالٍ فيضيع كل شيء بما فيه DPAPI
- **الشدة:** Critical · **الفئة:** البيانات/فقدان البيانات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/src/launcher_settings.rs:66-145`؛ `features.rs:81-95`؛ كتّاب آخرون: `media_resolve.rs:16-21, 79-81`، `guard_commands.rs:101-113`، `library_commands.rs:218-224` (pins/hidden/history/overrides)
- **الوصف:** كل الكتّاب يعملون قراءة-تعديل-كتابة غير مقفلة على نفس الملفات عبر أوامر `spawn_blocking` متزامنة: ‏`fs::read … unwrap_or_else(|| JSON فارغ) … fs::write` ‏(قطع مباشر، بلا tmp/rename/fsync، بلا قفل). JSON تالف/غير كائن → يُعامل كـ`{}` فالحفظ التالي يدمر كل المفاتيح السابقة بما فيها بلوبات DPAPI (نفس الملف). التحميل على أي خطأ يرجع افتراضيات — بما فيها إعادة تفعيل hotkey/tray/playtime (BUG-097). و`FeaturesConfig::save_to` يعيد كتابة الحقول المعروفة فقط فيُسقط مفاتيح مستقبلية. كاتبان متزامنان (settings + credentials) → المسرى الأخير يفقد تحديث الأول بصمت.
- **سيناريو الإعادة:** انقطاع طاقة/انهيار منتصف `fs::write` → ملف مبتور → تحميل افتراضيات (تفعيلات خطرة مدمجة افتراضيًا) → حفظ لاحق يدهس المحتوى القابل للاسترداد نهائيًا. وعلى يد المستخدم: حفظا إعدادات ومفاتيح متزامنان → أحد التحديثين يضيع.
- **الدليل:**
```rust
let mut value = fs::read_to_string(&path).ok()
    .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
    .filter(Value::is_object).unwrap_or_else(|| Value::Object(Map::new()));
… fs::write(path, json)
```
- **الإصلاح المقترح:** طبقة تخزين واحدة بكتابات ذرية (tmp فريد+rename+fsync) وقفل لكل ملف؛ وعند فساد المحتوى احفظ نسخة `.corrupt-*.bak` وارفض الدهس حتى ينجح النسخ الاحتياطي (سلوك C# المرجعي الموثق في PARITY #40 كفجوة مقبولة — هنا يُرفع لخطورة الفقد).
- **اختبار مقترح:** اقتل الكتابة في منتصفها → الملف السابق سليم؛ وكاتبان متزامنان → كل التحديثين باقيان؛ وملف تالف → نسخة احتياطية منشأة ورفض دهس.

### BUG-091 — تصعيد ذاتي للأعلام: أي سكربت واجهة يفعّل `guard_controls` الذي يقيّدها، وبوابة Guard غير متسقة بين الأوامر
- **الشدة:** Medium · **الفئة:** الأمان/التحكم بالوصول · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/src/settings_commands.rs:18-26`؛ `guard_commands.rs:16-52, 75-77`؛ `tray_hotkey.rs:158-160`
- **الوصف:** ‏`set_features` تقبل أي `FeaturesConfig` — بما فيه `guard_controls:true` — بلا تحقق، ثم تُستخدم الأوامر المقيدة بذلك العلم نفسه. والبوابة أصلًا غير متسقة: ‏`guard_restore_offender/guard_protect_app` يفحصان العلم، بينما ‏`guard_start/guard_stop/guard_dry_run/guard_metrics/set_guard_profile` لا تفحص؛ و«إيقاف Guard» من الصينية يرسل `Request::Off` عبر الـ agent دون أي فحص. (الخدمة خلف الـ agent تطبق تحققها الخاص؛ البند يخص طبقة الواجهة الموثقة كحارس.)
- **الدليل:**
```rust
pub async fn set_features(features: FeaturesConfig) -> Result<(), String> {
    … features.save_to(&FeaturesConfig::default_path()) }
```
- **الإصلاح المقترح:** لا تقبل الواجهة رفع أعلام مميزة؛ تحقق أعلام من ملف يحرره المستخدم فقط/من استيراد موثق؛ ووحّد بوابة كل أوامر Guard التعديلية.
- **اختبار مقترح:** استدعاء `set_features{guard_controls:true}` عبر الواجهة → يجب ألا يُفعّل القدرات وحده.

### BUG-092 — Playtime (حكم Z — الأداء): خيط لكل إطلاق واستطلاع لقطة عمليات كاملة كل ثانية ثم 5 ثوانٍ إلى الأبد
- **الشدة:** Medium · **الفئة:** الأداء/الموارد · **الحالة:** مؤكد (الآلية) / مشتبه (المقدار — بلا مقياس)
- **المكان:** `crates/launcher-ui/src/playtime.rs:39-55, 75-105` (افتراضي true: `features.rs:25-52`)
- **الوصف:** كل إطلاق يفرخ خيطًا: ‏30 محاولة كل 1s ثم ‏`while running { sleep 5s }` لقطات `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)` كاملة مع تخصيص نص لكل مدخل؛ `OpenProcess+QueryFullProcessImageNameW` فقط عند مطابقة اسم الـ exe (سليم). بلا dedup/إلغاء: إطلاقات متكررة = متتبعات متزامنة متعددة كلٌّ يستعلم للأبد طالما اللعبة شغالة. البفر الثابت 1024‏u16 ‏(110) يجعل مسارًا طويلًا «غير شغال» (خروج مبكر/أبدًا لم يُرَ). فشل اللقطة ⇒ false ⇒ احتساب خروج مبكر. وإعادة تشغيل عملية داخل stub تُحسب فترة الغياب وقت لعب. **المقابض تُغلق بصواب في كل المسارات** (§6).
- **الدليل:**
```rust
std::thread::spawn(move || {
    for _ in 0..30 { if is_target_running(…) { seen = true; break; } sleep(1s); }
    while is_target_running(…) { sleep(5s); } … })
```
- **الإصلاح المقترح:** متتبع مركزي واحد بمقارنة هوية (pid+start_time) على لقطة واحدة مشتركة لكل الأهداف، مع إلغاء عند الخروج.
- **اختبار مقترح:** عدة إطلاقات لنفس اللعبة → متتبع واحد؛ وقياس CPU مع 2000 عملية قائمة.

### BUG-093 — دمج Playtime: سباق tmp ثابت الاسم بين الخيوط (فقد تحديثات) + ملف تالف يُصفَّر فيُدهس كل التاريخ
- **الشدة:** Medium · **الفئة:** البيانات/التزامن · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/src/playtime.rs:61-70, 145-173`
- **الوصف:** كل خيوط التتبع تكتب لنفس `{path}.tmp` الثابت: قراءة-دمج-كتابة متزامنة تتقاطع فيضيع تحديث أو يفشل rename. ملف `_playtime.json` مفرغ/غير مقروء → `{}` ثم دهس يفقد التاريخ كله. ونداء الصوت عند الخروج فقط من يرى الفشل.
- **الدليل:**
```rust
let existing = fs::read_to_string(path).unwrap_or_else(|_| "{}".to_owned());
…
let tmp = PathBuf::from(format!("{}.tmp", path.display()));
fs::write(&tmp, updated)?; fs::rename(&tmp, path)?
```
- **الإصلاح المقترح:** tmp فريد لكل كاتب + قفل ملف؛ وعند فساد المحتوى احتياط أولًا وارفض التصفير (نفس دواء BUG-090).
- **اختبار مقترح:** كاتبان متزامنان بقيم مختلفة → مجموع التحديثين محفوظ؛ وملف تالف → نسخة احتياطية لا تصفير.

### BUG-094 — الصوت: قناة غير محدودة وحلقات/أحواض بلا سقف من أي سكربت واجهة (DoS محلي)
- **الشدة:** Medium · **الفئة:** الموارد/الأداء · **الحالة:** مؤكد (الآلية)
- **المكان:** `crates/launcher-ui/src/audio.rs:73-84, 201-213`؛ `audio_worker.rs:103-138, 181-191`؛ `sound_commands.rs:60-65`
- **الوصف:** القناة ‏unbounded ‏`mpsc`، و`audio_loop_start(loop_id, event)` يقبل أي `loop_id`؛ العامل يمسك ‏HashMap حلقات و`Vec<Sink>` ويضبط حجم كل حلقة عند كل تكرار ≤20ms. لا سقف لعدد الحلقات ولا تحقق هوية. كل ‏Play ينسخ بايتات WAV كاملة (`.to_vec()`). طابور أحادي لا يسقط أبدًا وخيط العامل حي لكل عمر العملية بالتصميم. إسبام JS بمعرّفات حلقات مميزة = نمو ذاكرة وCPU وحلقات لا تتوقف.
- **الدليل:**
```rust
let (sender, receiver) = mpsc::channel::<AudioMessage>(); // unbounded
```
- **الإصلاح المقترح:** قناة محدودة بسقوط موثق عند الامتلاء؛ وسقف حلقات/أحواض نشطة؛ وقائمة سماح بمعرّفات الحلقات من الواجهة.
- **اختبار مقترح:** إغراق 10000 loop_start → السقف يرفض بصوت واضح ولا تنمو الذاكرة بلا حد.

### BUG-095 — الصوت: انتظار fade يُسقَط عند تزامن ثانٍ، وفشلا decoder/sink صامتان (ناجح ظاهريًا بلا صوت)
- **الشدة:** Medium · **الفئة:** التزامن/الأخطاء · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/src/audio_worker.rs:110-159, 181-206`؛ `audio.rs:140-178`
- **الوصف:** ‏`existing.done = done.or(existing.done.take())` — fade ثانٍ لنفس الـ loop يُسقط `DoneSender` الأول دون إرسال، فالمنتظر الأول `await_fade_ack` يتجاوز مهلته 1500ms رغم نجاح الـ fade ثم يصدر إيقافًا فوريًا زائدًا. وبشكل مستقل، فشل ‏`Sink::try_new`/`Decoder::new` يُبتلع بـ nested `if let Ok` فترد StartLoop/Play بــ Ok ولا شيء يُسمَع.
- **الدليل:**
```rust
} else if let Some(existing) = fading.get_mut(&id) {
    existing.done = done.or(existing.done.take()); // new Some ⇒ old DoneSender dropped unsent
```
- **الإصلاح المقترح:** صف منتظرين لكل loop أو أكمل المنتظر القديم بنجاح عند الاستبدال؛ واجعل فشل الجهاز/المفكك خطأ مردودًا (أو على الأقل حدثًا مسجلًا واحدًا).
- **اختبار مقترح:** fadeان متزامنان لنفس الحلقة → كلاهما يُقرّ ضمن المهلة بلا إيقاف زائد؛ وجهاز وهمي غائب → خطأ لا نجاح.

### BUG-096 — تهيئة عامل الصوت قد تعلق للأبد (recv بلا مهلة) وفشلها الأول يُخزَّن للأبد في OnceLock
- **الشدة:** Medium · **الفئة:** التعليق/الموارد · **الحالة:** مؤكد (المسار) / مشتبه (الوقوع)
- **المكان:** `crates/launcher-ui/src/audio.rs:201-213`
- **الوصف:** ‏`audio_worker::spawn_worker(...)` ثم `ready_receiver.recv()` بلا timeout داخل `get_or_init`: عامل يتعثر قبل إرسال الجاهزية يحجب كل مستدعي صوت لعمر العملية. وفشل التهيئة (جهاز غائب لحظيًا) يُكاش للأبد — الصوت «ميت» حتى إعادة التشغيل دون محاولة ثانية.
- **الدليل:**
```rust
static AUDIO_QUEUE: OnceLock<Result<AudioSender, String>> = OnceLock::new();
… audio_worker::spawn_worker(receiver, ready_sender, initial_mix);
match ready_receiver.recv() { … }  // no timeout
```
- **الإصلاح المقترح:** ‏`recv_timeout` معلن ومسار خطأ قابل لإعادة المحاولة لاحقًا (لا تثبيت الفشل للأبد).
- **اختبار مقترح:** عامل لا يرسل جاهزية قط → الاستدعاء يعود بخطأ ضمن المهلة؛ وجهاز يعود لاحقًا → الصوت يعمل دون إعادة تشغيل.

### BUG-097 — الاختصار العالمي (حكم Z): مفعّل افتراضيًا، وفشل التسجيل صامت، وتخصيص عشوائي يمكنه تسجيل مفتاح عارٍ يخطف الكتابة في كل النظام
- **الشدة:** Medium · **الفئة:** منطق/تجربة · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/src/tray_hotkey.rs:40-43, 75-112`؛ الافتراضيات `features.rs:25-52`؛ المرجع `docs/PARITY_REPORT.md:13-22`
- **الوصف:** ‏`playtime_lastplayed/hotkey_search/tray_single_instance` كلها true عند غياب/فساد المفتاح — بما في ذلك ‏**ملف features تالف** (BUG-090 يرد افتراضات). السقوط ‏`Ctrl+Alt+R`. نتائج `RegisterHotKey` مهملة: تطبيق آخر يملك التركيبة → اختصار ميت بصمت. و`parse_hotkey` قد يرجع معدِّلات 0: تخصيص `"R"` أو `"Space"` يسجل مفتاحًا عامًا عاريًا يخطف ذلك الحرف/المسافة من كل التطبيقات. مواصفات غير مدعومة (F-keys/Win) → None صامت. وبلا `MOD_NOREPEAT` → سبام تكرار مفاتيح. (مقابل افتراضيات المحاذاة الأصلية: هذا تغيير مقصود موثق في PARITY لكن آليات الصمت والعارية عيوب منفصلة.)
- **الدليل:**
```rust
let _ = RegisterHotKey(Some(hwnd), HOTKEY_ID, mods, vk);  // result discarded
```
- **الإصلاح المقترح:** ارفض معدِّلات فارغة صراحة؛ وسجّل/اعرض فشل التسجيل (وسبب الاصطدام)؛ وأضف `MOD_NOREPEAT`.
- **اختبار مقترح:** تخصيص `"R"` → رفض؛ واختصار محجوز بتطبيق آخر → إشعار مرئي.

### BUG-098 — سباقات tray/single-instance: الـ mutex فقط عند تفعيل العلم، واحتكار الاسم بصمت، وخيط/نافذة لا تدمر عند الخروج الطبيعي
- **الشدة:** Medium · **الفئة:** التزامن/الموارد · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/src/tray_hotkey.rs:34-91, 117-133`؛ `main.rs:47-55`؛ `agent_bridge.rs:209-220`
- **الوصف:** قفل المنع المتعدد يُكتسب **فقط** إن كان ‏`tray_single_instance` مفعّلًا — بإيقافه تعمل نسختان تتسابقان على صف الاختصار وكل كتابات الملفات (BUG-090) بصمت. فحص `GetLastError` بعد نجاح `CreateMutexW` هش، وأي عملية نفس-الجلسة تسبق احتكار الاسم تجعل التطبيق يخرج بصمت بلا سجل (41-55). ونتيجة `RegisterClassW` مهملة، وخيط الصينية والنافذة لا تُدمران في مسار الخروج الطبيعي (‏`app.exit(0)` من `wnd_proc` يتسابق مع التنظيف اللاحق الذي يصبح غير قابل للوصول)، ونتيجة `APP_HANDLE.set` مهملة.
- **الدليل:**
```rust
std::thread::spawn(move || unsafe { … RegisterClassW(&wc); let Ok(hwnd) = CreateWindowExW(…)
    while GetMessageW(…) { DispatchMessageW(&msg); } … });
```
- **الإصلاح المقترح:** قفل منع دائم مستقل عن علم الصينية؛ وسجّل سبب الخروج المنفرد؛ ومسار تنظيف وحيد (إزالة اختصار+أيقونة) قبل أي exit.
- **اختبار مقترح:** نسختان مع العلم مطفأ → منع فعلي أو تحذير صريح؛ وخروج طبيعي → لا نافذة/خيط باقٍ.

### BUG-099 — الصوت النصي: أيتام عملية PowerShell عند خطأ كتابة، وقفل يُمسك أثناء استطلاع 2s، وتشخيصات مخفية
- **الشدة:** Low · **الفئة:** الموارد/الأخطاء · **الحالة:** مؤكد (الآلية) / مشتبه (مدة اليتيم)
- **المكان:** `crates/launcher-ui/src/voice_commands.rs:20-27, 55-68, 80-105`
- **الوصف:** عند خطأ كتابة stdin يرجع الكود مبكرًا بعد أخذ الـ `Child` — وإسقاطه لا يقتله (يتيم مجزئ/ميكروفون حتى ينتشر إغلاق الأنبوب). و`stop` يمسك mutex العملية عبر حلقة `try_wait`‏ 2s فيحجب `start`. و`powershell.exe` عارٍ عبر PATH. والعبارات تُرمَّز JSON بأمان (لا حقن سكربت — النص ثابت) لكن القائمة غير محدودة الطول، وstderr مُصفّر ففشل التعرف غير مرئي، و`stop` يرجع `Ok(None)` بصمت.
- **الدليل:**
```rust
stdin.write_all(b"\n").map_err(|e| e.to_string())?; // on error, Child dropped — not killed
```
- **الإصلاح المقترح:** اقتل/انتظر الطفل في مسار الخطأ قبل الإرجاع؛ وحرر القفل قبل الاستطلاع (أو استخدم محاولة واحدة بلا حلقة مقفلة)؛ ومسار PowerShell مطلق أو موثق.
- **اختبار مقترح:** فشل كتابة مُحقن → لا عملية يتيمة باقية؛ واستطلاع إيقاف لا يحجب start ‏>100ms.

### BUG-100 — استخراج الأيقونات: قراءة ملف بلا سقف وكاش لا يُخلى أبدًا (نمو ذاكرة)
- **الشدة:** Low · **الفئة:** الموارد · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/src/icon_commands.rs:16-50`
- **الوصف:** ‏`fs::read(path)` لأي ملف صورة بلا حد، وكل مسار مميز (بما فيه الفاشلات) يُكاش للأبد كسلسلة base64 — نمو ذاكرة بلا حد وإهمال (لا LRU/إبطال). وقفل الكاش المسموم يُتجاوز بصمت (`if let Ok`) فيُعاد الاستخراج. **مُتحقق سليم:** مقابض GDI/DC/HICON/البيت ماب تُدمَّر في المسارات الطبيعية والأبعاد محدودة ≤512 (§6).
- **الدليل:**
```rust
if let Ok(bytes) = std::fs::read(path) { return Some((mime, bytes)); } // no size cap
…
icons.insert(key, icon.clone()); // HashMap<String, Option<String>>, never evicted
```
- **الإصلاح المقترح:** سقف حجم (مثلًا 5MiB) قبل القراءة وكاش محدود الحجم مع إخلاء LRU.
- **اختبار مقترح:** ملف صورة 100MB → يُرفض بسقف؛ وآلاف المسارات → حجم الكاش محدود.

### BUG-101 — تسرّب مقبض سجل في مسار خطأ `--install` (HKEY لا يُغلق عند فشل set_value)
- **الشدة:** Low · **الفئة:** إدارة الموارد · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/src/shell_cli.rs:125-141`
- **الوصف:** ‏`set_value(key, None, MENU_TEXT)?` ‏— الـ `?` يتخطى `RegCloseKey` تحتها عند الفشل، فيتسرّب الـ HKEY. العملية قصيرة العمر (exit مبكر) فيستردها نظام التشغيل عند الخروج فيخف الأثر. المفاتيح HKCU فقط والقوالب تقتبس الـ exe/`%1` (لا يمكن لاحتواء مسار على `"` في Windows).
- **الدليل:**
```rust
let key = create_key(subkey)?;
set_value(key, None, MENU_TEXT)?;      // '?' skips RegCloseKey below
set_value(key, Some("Icon"), &exe_text)?;
RegCloseKey(key);
```
- **الإصلاح المقترح:** RAII للمقابض (النمط موجود في `discovery/registry.rs`) أو إغلاق صريح قبل كل `?`.
- **اختبار مقترح:** قسر فشل set_value → لا مقبض متسرب (عدّادات مقابض قبل/بعد).

### BUG-102 — منطق صغير متناثر: panic محتمل في ‏parse_hex، وهروب ناقص في بحث IGDB، وسباق throttle، وسلوك بحث غريب عند إيقاف العلم
- **الشدة:** Low · **الفئة:** منطق · **الحالة:** مؤكد (البنية) / مشتبه (بعض الآثار)
- **المكان:** `p8_features.rs:27-35`؛ `media_search.rs:88-89`؛ `sound_commands.rs:36-48, 91-104`؛ `settings_commands.rs:68-72` + `p8_features.rs:57-64`؛ `features.rs:65-75`
- **الوصف:** (أ) ‏`parse_hex_rgb` يرفض `len != 6` بايت ثم يقطع `[0..2][2..4][4..6]` — سلسلة 6 بايتات بأحرف متعددة البايت تقطع داخل حرف ⇒ panic في خيط `get_accent_for_game` (يعود خطأ أمر، العملية تنجو). (ب) استعلام بحث IGDB في ‏`media_search.rs` يهرّب `"` فقط لا `\` — ‏`…\"` قد يكسر سلسلة ‏DSL المقتبسة (نقطة بحث للقراءة فقط؛ جانب الخادم في الـ crate يهرّب الاثنين بصواب، §5). (ج) خنق الصوت load→store ‏Relaxed غير ذري فنداءان متزامنان يجتازان معًا، ويُحمَّل الإعداد/المظهر من القرص **قبل** فحص الخنق عند كل حدث hover. (د) ‏`search_games` مع ‏`hotkey_search=false` يرجع **كل** الألعاب مهما كان الاستعلام. (هـ) ‏`RADIAL_LAUNCHER_DATA_DIR` يبدّل دليل البيانات، وغياب `APPDATA` يسقط لـ `"."` (كتابة في مجلد العمل الحالي).
- **الدليل:**
```rust
if len != 6 { return None }
&s[0..2], &s[2..4], &s[4..6]   // byte-indexed slicing on possibly-multibyte input
```
- **الإصلاح المقترح:** تحقق ASCII-hex قبل التقطيع أو اقطع بالحروف؛ وهرّب `\` أيضًا (ينسجم مع الـ crate)؛ وatomic swap للخنق مع فحصه قبل تحميل القرص؛ واصطلح دلالة علم البحث؛ وعامل غياب APPDATA كخطأ لا كـ cwd.
- **اختبار مقترح:** سلسلة hex بـ `é` لا panic؛ واستعلام بـ `\"` مُهرَّب؛ وgovernor خنق متزامن يحترم الفاصل.

### BUG-103 — CSP الواجهة: ‏`default-src 'unsafe-inline'` ومصادر https مفتوحة، ولا CSP احتياطي في أي وثيقة HTML
- **الشدة:** Medium · **الفئة:** الأمان/احتواء XSS · **الحالة:** مؤكد (النص) — الاستغلال مشروط بوجود مغرق حقن
- **المكان:** `crates/launcher-ui/tauri.conf.json:30`؛ الغياب في `ui/index.html:3-10` و`ui/hero.html:3-7`
- **الوصف:** لا `script-src` صريح فـ`'unsafe-inline'` من `default-src` يحكم السكربتات. و`img-src/media-src/connect-src https:` بلا قيد مضيف تسمح لأي مضيف https تختاره ميتاداتا مسمومة. لا `trusted-types` ولا `base-uri` ولا `form-action`. ولا وثيقة تحمل CSP ‏`<meta>` احتياطيًا — الاعتماد كليًا على حقن Tauri بالـ subframe الخاص بـ hero (إن اختلف سلوكه عبر إصدارات WebView2/Tauri فلا احتواء في الوثيقة نفسها).
- **الدليل:**
```
"csp": "default-src 'self' 'unsafe-inline' asset:; img-src 'self' https: data: blob: asset: http://asset.localhost; media-src 'self' https: blob: asset: http://asset.localhost; frame-src 'self' https://www.youtube.com https://www.youtube-nocookie.com blob:; connect-src 'self' https:;"
```
- **الإصلاح المقترح:** ‏`script-src 'self'` صريح بلا inline (انقل السكربتات المضادة لملفات)، وقصر الميديا/الاتصال على مضيفي المزودين، و`<meta CSP>` احتياطي في الوثيقتين.
- **اختبار مقترح:** حقن `<script>` مصنّع في hero → يجب ألّا ينفذ؛ وطلب اتصال لمضيف غريب → يُمنع.

### BUG-104 — تعريض Tauri العالمي والجسر بلا قائمة أوامر مقيدة
- **الشدة:** Medium · **الفئة:** الأمان/أسطح الأوامر · **الحالة:** مؤكد (النمط)
- **المكان:** `crates/launcher-ui/tauri.conf.json:10` ‏(`"withGlobalTauri": true`)؛ `capabilities/default.json:6-8` ‏(`core:default`)؛ `ui/hero_adapter.js:45-48`
- **الوصف:** ‏`RadialBridge.invoke(cmd, args)` واجهة JS بلا أي allowlist. نفس الواجهة تستدعي في أماكن أخرى ‏`launch_game` و`set_media_credentials` و`export/import_settings` و`guard_stop` و`open_game_location` و`hide_game`. أي تنفيذ سكربت في النافذة الرئيسية (أعلى قيمة لـ XSS) يستطيع استدعاء أي أمر مسجل. النفاذ الفعلي للأوامر هو في حدود Rust/Tauri (BUG-087/088/091) — لكن لا طبقة دفاع في الـ UI إطلاقًا.
- **الدليل:**
```js
async invoke(cmd, args) {
  if (!invoke) return null;
  return invoke(cmd, args || {});
}
```
- **الإصلاح المقترح:** allowlist صريحة في الـ bridge لكل نافذة (hero بلا أي invoke أصلًا) وcapabilities أدق لكل نافذة، واشترط تحقق خادمي على كل أمر مميز.
- **اختبار مقترح:** استدعاء أمر غير مدرج من hero frame → مرفوض.

### BUG-105 — ‏iframe الـ hero بلا `sandbox` وبنفس الأصل: اختراقه يصعد لكامل الوالد والجسر
- **الشدة:** Low · **الفئة:** الأمان · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/ui/index.html:100`؛ الاستدعاء المباشر `ui/hero_adapter.js:12-13, 41-42`
- **الوصف:** ‏`<iframe id="heroFrame" src="./hero.html" allowfullscreen>` بلا sandbox والأصل واحد، والوالد يستدعي `frame.contentWindow.updateHero/stopVideo` مباشرة. اختراق سكربت hero (عبر مسارات HLS/YouTube أدناه) له وصول للأصل إلى DOM الوالد و`window.RadialBridge` — مقايضة تصميمية لعقد الاستدعاء المباشر لكن بلا أي قيد.
- **الدليل:**
```html
<iframe id="heroFrame" src="./hero.html" title="Game artwork and trailer" allowfullscreen></iframe>
```
- **الإصلاح المقترح:** إن أمكن، انتقل لرسائل `postMessage` بنطاق أضيق مع تحقق مصدر صارم بدل الاستدعاء المباشر؛ وإلا وثّق أن hero منطقة ثقة كاملة.
- **اختبار مقترح:** سكربت داخل hero لا يستطيع الوصول لـ `RadialBridge.invoke` (إن طُبّق النطاق).

### BUG-106 — ‏`toMediaUrl` يمرّر روابط ‏data/blob/asset/https كما هي إلى Img/SVG/CSS — بلا أي تحقق مخطط/مضيف
- **الشدة:** Medium · **الفئة:** الأمان/الخصوصية · **الحالة:** مؤكد (الكود) / مشتبه (الأثر — لا XSS مؤكد في سياقات الصور الحديثة)
- **المكان:** `crates/launcher-ui/ui/modules/theme.js:76-80`؛ المصارف `hero.html:1014, 1090`، `wheel-render.js:176, 183, 202`، `hero-media.js:73, 89`
- **الوصف:** قيم من الـ resolver (مزودات/Proxy/JSON محلي) تُرجع بلا تغيير لأي بادئة `https?:|data:|blob:|asset:`. ‏`data:image/svg+xml` و`data:text/html` تُقبل كصور/خلفيات. المتصفحات الحديثة لا تنفذ سكربت SVG-كصورة ولا CSS-background فلا XSS مؤكد، لكن روابط https/data اعتباطية تتيح جلب تتبع وحمولات data ضخمة واستهلاك فك صور. (‏`javascript:` لا يمر بهذا الاختبار ويسقط لـ `convertFileSrc` — الفرع الأسلم.)
- **الدليل:**
```js
export function toMediaUrl(value) {
  const path = String(value || "");
  if (!path || /^(?:https?:|data:|blob:|asset:)/i.test(path)) return path;
  return window.RadialBridge.convertFileSrc(path);
}
```
- **الإصلاح المقترح:** ‏allowlist مخططات صور (`https` لمضيفي مزودين + مسارات محلية) ورفض `data:text/html`/`blob:` من الميتاداتا البعيدة وسقوف حجم لـ data URLs.
- **اختبار مقترح:** قيمة `data:text/html,...` لا تصل أبدًا لمصرف صورة.

### BUG-107 — مغرق HTML هش بتهرب ناقص: أيقونة احتياطية بـ quote فقط، وأرقام/PID خام في قوالب innerHTML
- **الشدة:** Low · **الفئة:** الأمان/XSS كامن · **الحالة:** مؤكد (النمط) / مشتبه (الاستغلال — يتطلب type confusion خلفي)
- **المكان:** `ui/modules/hero-media.js:105`؛ `ui/modules/modals.js:18-22` (أحجام الصوت الخام)؛ `ui/modules/guard-panel.js:203-205` ‏(pid خام)
- **الوصف:** (أ) `heroFallback.innerHTML` يهرب `"` فقط لا `&< >` — داخل سمة مقتبسة فلا خروج مباشر مؤكد لكنه قالب هش على بعد سياق واحد من حقن. (ب) خمسة أحجام صوت تُستيفأ خامًا في `value="…"` داخل `modalBody.innerHTML` (الحقول المجاورة مهربة بصواب). (ج) `pid` في صفوف telemetry يُستيفأ خامًا (`exe` مهرب). مع Rust structs مترازة الأنواع غير قابل للإثارة عبر بيانات طبيعية؛ يصير حقنًا إن عادت الواجهة الخلفية نصوصًا يومًا.
- **الدليل:**
```js
heroFallback.innerHTML = `<img src="${icon.replace(/"/g, "&quot;")}" alt="" ... />`;
...
`<tr><td>${escapeHtml(p.exe)}</td><td>${p.pid}</td>...`
```
- **الإصلاح المقترح:** وحّد تهريب السمات/النصوص (`escapeHtml` الموجود) لكل الاستيفاءات أو ابنِ عبر DOM APIs.
- **اختبار مقترح:** قيم فيها `"><script>` في أي من المواضع الثلاثة تُعرَض كنص لا تنفذ.

### BUG-108 — معرّفات YouTube غير مُعقّمة قبل بناء روابط iframe/المصغرات
- **الشدة:** Medium · **الفئة:** الأمان · **الحالة:** مؤكد من الكود (الأثر محصور بمضيفي YouTube الثابتين)
- **المكان:** `crates/launcher-ui/ui/hero.html:932, 964, 1046-1057`
- **الوصف:** ‏`extractYtId` يرجع الإدخال الخام عند عدم التطابق (`return m ? m[1] : s`)، والحقيقيون بعد الأول يُمرَّرون بلا استخراج أصلًا (`insertYouTubePlayer(currentVideoIds[i])`). النتيجة تُلصق بلا `encodeURIComponent` في مسار embed ومصغرات `img.youtube.com/vi/…` — ‏`?&#/..` تضيف باراميترات/مسارات غير متوقعة داخل المضيف الثابت. الإسناد عبر خاصية `.src` يمنع الخروج إلى أصل آخر.
- **الدليل:**
```js
ytIframe.src = `https://www.youtube-nocookie.com/embed/${videoId}?autoplay=1&...&enablejsapi=1&origin=${encodeURIComponent(location.origin)}`;
```
- **الإصلاح المقترح:** تحقق `[A-Za-z0-9_-]{11}` صارم على كل معرّف وإلا ارفض/تخطَّ، و`encodeURIComponent` دفاعيًا.
- **اختبار مقترح:** معرّف بـ `?autoplay=0&x=` → embed لا يحمل باراميتريه ولا `..`.

### BUG-109 — تحقق أصل رسائل YouTube بـ substring، وأوامر مبثوثة بـ `'*'`
- **الشدة:** Low · **الفئة:** الأمان · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/ui/hero.html:600-606, 865-867, 911-917`
- **الوصف:** القبول بـ `origin.includes('youtube.com')` يقبل `https://youtube.com.evil.com` و`https://evilyoutube.com`. رسائل مزوّرة مقبولة (onStateChange/onError/infoDelivery) تقود حالة المشغل وتخطي-للتالي. والأوامر الصادرة (`command`/handshake) تذهب بـ targetOrigin ‏`'*'` — الحمولات بلا أسرار فالحدّ من الأثر.
- **الدليل:**
```js
if (!origin.includes('youtube.com') && !origin.includes('youtube-nocookie.com')) return;
...
ytIframe.contentWindow.postMessage(JSON.stringify({...}), '*');
```
- **الإصلاح المقترح:** مطابقة أصل تامة لمضيفي YouTube المعروفين وtargetOrigin صريح للـ iframe الحالي.
- **اختبار مقترح:** رسالة من `youtube.com.evil.example` → تُرفض.

### BUG-110 — مكتبة HLS مُورّدة (vendored) ‏1.5.8 بلا سلامة تحقق تُمرَّر لها روابط فيديو خام
- **الشدة:** Info · **الفئة:** سطح هجوم مكتبة · **الحالة:** مؤكد (التوصيل) — لم تُقيَّم ثغرة
- **المكان:** `crates/launcher-ui/ui/hls.min.js` ‏(412,468 حرفًا، سطر واحد، إصدار 1.5.8 بالفحص النصي)؛ التحميل `ui/hero.html:386, 1134-1140`؛ التمرير الخام `ui/modules/hero-media.js:117`
- **الوصف:** أي رابط يحوي substring ‏`.m3u8` (من `media.VideoUrl` بلا `toMediaUrl) يُسلَّم لمحلّل HLS المُورَّد ويُجلب (CSP يسمح بأي https). المحلل جزء من سطح الهجوم لروابط مسمومة؛ بلا ادعاء CVE ولا تقييم قدم هنا. لا integrity metadata على وسم السكربت.
- **الدليل:**
```js
if (currentVideoUrl.includes('.m3u8') && Hls.isSupported()) {
  hls = new Hls({ autoStartLoad: true });
  hls.loadSource(currentVideoUrl);
```
- **الإصلاح المقترح:** حدّث/وثّق إصدار HLS دوريًا، وقيّد القبول بمخطط https ولمضيفي فيديو متوقعين، وأضف SRI إن تغيّر نطاق الخدمة.
- **اختبار مقترح:** رابط `.m3u8` من مضيف غريب → يُرفض قبل التحميل (إن طُبّق التقييد).

### BUG-111 — عقد إشعار fullscreen للوالد ميت في Tauri: الوظيفة تستهدف واجهة WebView2 القديمة (`window.chrome.webview`)
- **الشدة:** Medium · **الفئة:** منطق/عقد الواجهة · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/ui/hero.html:526-531, 820-823, 1170`؛ المستمع `ui/hero_adapter.js:51-56`
- **الوصف:** ‏`postToHost` ينادي `window.chrome.webview.postMessage` غير الموجودة في Tauri، والوالد ينتظر أحداث DOM ‏`message` بينما hero لا يستدعي `window.parent.postMessage` أصلًا. دخول/خروج ملء الشاشة لا يبدل صنف الوالد الذي يفترض أن يكتم أصوات العجلة — بقية عقد مضيف قديمة من هجرة C#.
- **الدليل:**
```js
function postToHost(msg) {
  try {
    if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage)
      window.chrome.webview.postMessage(msg);
  } catch { }
}
```
- **الإصلاح المقترح:** استخدم `window.parent.postMessage(msg, location.origin)` في hero ونظّف مسار chrome الميت.
- **اختبار مقترح:** ادخل ملء الشاشة في Tauri → صنف الوالد يتبدل عند الدخول والخروج.

### BUG-112 — ‏`stopVideo` لا يلغي تحديث ‏hero معلقًا (50ms) فتُبعث الوسائط بعد الإيقاف؛ ولا يصفّر حالة scrub/seek
- **الشدة:** Medium · **الفئة:** منطق/سباقات · **الحالة:** مؤكد (المنطق) / مشتبه (التوقيت الظاهر)
- **المكان:** `crates/launcher-ui/ui/hero.html:582, 657-731, 989-1001, 1134-1140, 1166-1178`؛ النداءات `navigation.js:41` و`app.js:150`
- **الوصف:** ‏`updateHero` يؤجل العمل ‏50ms بـ `heroUpdateTimer`، و`stopVideo` لا يمسح المؤقت أبدًا: هوفر ثم إطلاق قبل ‏50ms → المؤقت يطلق ويسند `video.src`/ينشئ ‏Hls جديدًا ويعيد تحميل الملصق بعد إيقاف صريح، متسابقًا إغلاق النافذة المؤجل 130ms. ولا `stopVideo` ولا جسم التحديث المؤجل يصفّران `scrubbing/volDragging` أو مؤقت seek المُدمج — ‏pendingSeek قديم يُطبَّق على الفيديو الجديد، وشريط التقدم قد يتجمد حتى pointer-up.
- **الدليل:**
```js
window.stopVideo = function() {
  if (document.fullscreenElement) { document.exitFullscreen().catch(() => { }); }
  postToHost({ type: 'fullscreen', value: false });
  clearYouTubePlayer();
  if (hls) { hls.destroy(); hls = null; }
  video.pause();
  applyPlayState(false);
};
```
- **الإصلاح المقترح:** امسح `heroUpdateTimer` وseek timer وأعد ضبط أعلام السحب في `stopVideo` وببداية كل تحديث مؤجل.
- **اختبار مقترح:** updateHero ثم stopVideo خلال <50ms → لا `video.src` جديد ولا HLS بعد الإيقاف.

### BUG-113 — حالة hero متسربة: حمولة معلقة تُعاد بلا نهاية، وأيقونة غياب-لعبة قديمة، وحقول accent/playtime ميتة، وإيقاف مبكر يُسقَط
- **الشدة:** Low · **الفئة:** منطق/عقد · **الحالة:** مؤكد (الغياب) / مشتبه (الزناد — إعادة تحميل الإطار)
- **المكان:** `ui/hero_adapter.js:5-17, 19-44`؛ `ui/modules/hero-media.js:92-121`؛ `ui/modules/wheel-render.js:49-56`؛ `hero.html:1002-1040`
- **الوصف:** (أ) `pendingHeroPayload` لا يُمسح أبدًا ويُعاد تسليمه عند أي ‏load للإطار — إعادة تحميل خارجية تُحيي آخر لعبة حتى بعد `stopVideo`. و`stopVideo` قبل تعريفها في hero تُسقَط بصمت (بلا نظير معلق). (ب) مسار «لا لعبة» يستدعي `updateHero(null)` فيوقف الفيديو فقط ولا يمس الاحتياطي — أيقونة اللعبة السابقة قد تبقى ظاهرة. (ج) hero يقرأ `data.accent/playtime` والمستدعي الوحيد لا يرسلهما أبدًا (ميزتان ميتتان)، ويستدري `data` بلا حارس null على الحمولة.
- **الدليل:**
```js
frame.addEventListener("load", () => {
  if (pendingHeroPayload) deliverHero(pendingHeroPayload);
});
```
- **الإصلاح المقترح:** امسح المعلقة عند `stopVideo` وسلّمها مرة واحدة لهدف طازج فقط؛ وصفّر الاحتياطي في مسار اللا-لعبة؛ وأرسل accent/playtime أو احذف توقعاتهما.
- **اختبار مقترح:** stopVideo ثم frame reload → لا بعث؛ وانتقال للعبة ثم لا-لعبة → لا أيقونة قديمة.

### BUG-114 — ‏`pollGamepad` ‏setInterval بلا مسكة ولا إلغاء، واستطلاعات متداخلة بلا حارس in-flight
- **الشدة:** Medium · **الفئة:** الموارد/السباقات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/ui/app.js:225-237, 281`
- **الوصف:** ‏`setInterval(pollGamepad, 120)` — المقبض مهمل، لا `clearInterval` في ‏`ui/` كلها. كل tick يبدأ invoke async بلا in-flight guard: بطء خلفي >120ms يسمح بتداخل واكتمالات خارج الترتيب تفسد اكتشاف الحواف ضد ‏`lastGamepadButtons` (إطلاق مزدوج/ضائع). وسلاسل else-if تُسقط حواف أزرار متزامنة. وإطفاء Xbox من الإعدادات لا يوقف الإيقاظات — الدالة ترجع مبكرًا للأبد. وإن فشل `initialize()` قبل 281 لا يبدأ الاستطلاع إطلاقًا رغم التفعيل.
- **الدليل:**
```js
setInterval(pollGamepad, 120);
...
const buttons = await invoke("poll_gamepad", {});
if (buttons === null || buttons === state.lastGamepadButtons) return;
const pressed = buttons & ~state.lastGamepadButtons;
```
- **الإصلاح المقترح:** امسك المقبض وامسحه مع الإطفاء؛ وأضف علم in-flight واجمع الحواف من كل البتات قبل تحديث الحالة.
- **اختبار مقترح:** backend أبطأ من 120ms → لا حواف مزدوجة؛ وإطفاء الميزة → لا استطلاعات.

### BUG-115 — ‏`launchGame` بلا حارس إعادة دخول؛ الزر يُعاد تسميته ولا يُعطَّل أبدًا
- **الشدة:** Medium · **الفئة:** منطق/سباقات · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/ui/modules/navigation.js:38-61`؛ مدمجًا مع BUG-118 (Enter)
- **الوصف:** نقرة مزدوجة سريعة، تكرار Enter، نقر شريحة/مركز، حواف gamepad (BUG-114) — كلٌّ يدخل متزامنًا؛ لا علم `launching` و`button.disabled` لا يُضبط أبدًا (بعكس ‏`rescanLibrary`). كل نجاح يجدول إغلاق نافذة بعد 130ms، وفشل إغلاقه يُبتلع تاركًا الزر عالقًا على «Launching…»، وإطلاق فاشل ثانٍ قد يدَهس وصف ناجح.
- **الدليل:**
```js
export async function launchGame(game) {
  if (!game) return;
  sfx("game_launch");
  window.RadialBridge.stopVideo();
  const button = document.getElementById("playBtn");
  button.textContent = "Launching…";
```
- **الإصلاح المقترح:** علم إعادة دخول واحد (أو Promise وحيد مشترك) يُضبط قبل النداء ويُحرَّر في finally، مع disabled فعلي للزر.
- **اختبار مقترح:** نقر مزدوج + Enter متزامن → نداء خلفي واحد فقط.

### BUG-116 — دوران العجلة يكتب فوق اختيار المستخدم الوسيط، وعلمه قد يُدهس بسبام قبل ضبطه أو يعلق للأبد عند تعليق إقرار صوتي
- **الشدة:** Medium · **الفئة:** منطق/سباقات الحالة · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/ui/modules/navigation.js:98-124, 156-193`؛ مع ‏BUG-095
- **الوصف:** ‏`surpriseMe` تنتظر نداء الخلفية قبل أن يضبط `animateWheel` علم ‏`spinInProgress` فتفعيلان سريعان يصلان الخلفية كلاهما. وأثناء الدوران (ثوانٍ) لا شيء يمنع نقرات/أسهم/تتقليبًا؛ وعند إطلاق المؤقت يُسنَد `state.selected = target` بلا شرط ويرندر فتضيع اختيارات المستخدم الوسيطة. وإن لم يستقر `audio_loop_fade_stop` أبدًا فالـ await لا يرجع وحلم ‏`spinInProgress` لا يُصفَّر في الـ finally — كل الدورانات التالية ترجع صامتة.
- **الدليل:**
```js
return new Promise((resolve) => setTimeout(async () => {
  ...
  await stopNamedLoopAndWait("wheel");
  ...
  state.selected = target;
  state.hoveredIndex = null;
  renderWheel(wheelHandlers());
```
- **الإصلاح المقترح:** اضبط علم الدوران قبل نداء الخلفية؛ واجعل الإكمال مشروطًا بعدم تغيّر سياق الاختيار (أو احترم اختيار المستخدم)؛ وضمن تصفير العلم في finally حتى عند تعليق الإقرار.
- **اختبار مقترح:** غيّر الاختيار أثناء الدوران → اختيارك يبقى؛ وإقرار صوتي معلق → الدوران التالي يعمل.

### BUG-117 — تحديث لوحة Guard بلا تسلسل: ردود قديمة تدَهس التبويب الظاهر، وحلقة مسح مشتركة تتسابق
- **الشدة:** Medium · **الفئة:** سباقات الحالة · **الحالة:** مؤكد (غياب أي رمز حداثة)
- **المكان:** `crates/launcher-ui/ui/modules/guard-panel.js:60-98, 132`؛ الزنادات `app.js:125-131`
- **الوصف:** نقرات Refresh سريعة/تغيير بروفايل/تبديل تبويبات تطلق invokes متوازية؛ كلٌّ يلتقط تبويبه ويكتب العناصر المشتركة نفسها بلا فحص حداثة، فتظهر بيانات تبويب قديم فوق تبويب أحدث. وDry-Run متداخل يتسابق على حلقة الصوت الوحيدة: ‏finally الأول يوقف الحلقة بينما الثاني في الطيران.
- **الدليل:**
```js
try {
  response = await invoke(cmd, args);
} finally {
  if (tab === "dryrun") stopNamedLoop("guard_scan", true);
}
out.textContent = JSON.stringify(response, null, 2);
```
- **الإصلاح المقترح:** رمز طلب رتيب يرفض كتابة الردود المتقادمة، وتتبع ملكية حلقة الصوت بعداد مراجع.
- **اختبار مقترح:** ردان بترتيب معكوس مقصود → العرض يحمل الأحدث فقط.

### BUG-118 — معالجات لوحة مفاتيح: Enter/Space تُطلَق مرتين مع الأزرار المركزة، وبحث/Tab async بلا catch فيخطفان الحالة أو يرفضا بلا معالجة، وkeyup الصوت يتجاهل سياق النماذج
- **الشدة:** Medium · **الفئة:** منطق/الواجهة · **الحالة:** مؤكد من الكود
- **المكان:** `crates/launcher-ui/ui/app.js:113-119, 162-199, 208-223`
- **الوصف:** (أ) المعالج العام يستثني حقول النماذج لكن لا الأزرار، وفرعا Enter/Space بلا ‏`preventDefault` (المركز وحده محمي بـ 113-119): زر Play مركز + Enter = معالج النافذة ‏ PLUS التفعيل الأصلي للزر → إطلاقان متزامنان (يضاعف BUG-115)؛ وSpace على Surprise-Me مرتين قبل ضبط العلم (BUG-116). (ب) فرع بحث `/` ينتظر `search_games` بلا try/catch ثم يستبدل `visibleGames` ويصفّر الصفحة بلا شرط — تنقّل أثناء الانتظار يُخطف، والرفض يصبح unhandled rejection؛ و`Tab` يستدعي `cycleCollection` بلا `.catch`. (ج) ‏keyup ‏`V` (إيقاف الصوت) بلا حارس نماذج/مودال على عكس keydown — تحرير V أثناء الكتابة يوقف التعرف وقد يبدّل الانتقاء خلف المودال.
- **الدليل:**
```js
else if (event.key === "Enter") launchSelected();
else if (event.key === " " || event.key.toLowerCase() === "s") surpriseMe();
```
- **الإصلاح المقترح:** ‏`preventDefault` للأزرار في الفرعين واستبعاد عناصر تفاعلية؛ وtry/catch وفاحص سياق للبحث؛ ونفس حارس السياق في keyup.
- **اختبار مقترح:** زر مركز + Enter → إطلاق واحد؛ وبحث بطيء مع تنقّل → النتيجة المتقادمة لا تُطبَّق.

### BUG-119 — إعادة بناء DOM العجلة كاملة عند كل اكتمال أيقونة/وسائط متزامن؛ وهوفير franchise قد يعلق
- **الشدة:** Low · **الفئة:** الأداء/الحالة · **الحالة:** مؤكد (الاضطراب) / مشتبه (تعليق الهوفير)
- **المكان:** `ui/modules/wheel-render.js:31-37, 60-71, 241-261, 272-283`؛ `ui/modules/wheel-franchise.js:16-22, 68-83`؛ `ui/modules/hero-media.js:141-144`
- **الوصف:** كل أيقونة تكتمل للصفحة الحالية تسبب `renderWheel` كاملًا (عقد وقصاصات ومستمعون من جديد)؛ ثماني أيقونات متسلسلة = حتى ثماني إعادة بناءات تحت المؤشر. عقدة franchise.popout مدمرة لا تتلقى mouseleave أبدًا و`hoveredFranchise` لا يُمسح بالرندر فتفاصيل طفل قد تبقى مثبتة. وفحوص backdrop ونداءات accent لكل هوفير بلا إلغاء/إزالة تكرار.
- **الإصلاح المقترح:** حدّث عقدة الشريحة نفسها بدل الرندر الكامل؛ وامسح حالة الهوفير عند إعادة البناء.
- **اختبار مقترح:** ثماني أيقونات متتابعة → رندر واحد مجمّع؛ وترك هوفير أثناء إعادة بناء → لا تفاصيل عالقة.

### BUG-120 — استدعاءات نار-وانسَ بلا معالجة رفض، وتفكيك نتيجة null، وهشاشة ترتيب تحميل الجسر
- **الشدة:** Low · **الفئة:** منطق/أخطاء · **الحالة:** مؤكد من الكود
- **المكان:** `ui/hero_adapter.js:45-48`؛ `ui/modules/state.js:67-74`؛ `ui/app.js:41-50, 104, 110, 147, 151, 171`؛ `ui/modules/theme.js:79`
- **الوصف:** عند غياب `__TAURI__` يحل الجسر ‏null؛ معالج اختبار الاتصال يفك `result.igdbMessage` (يُلتقط كفشل عام مضلل). استدعاءات تحكم النافذة (minimize/close) بلا `.catch` → unhandled rejections. و`state.invoke` يفترض وجود ‏`RadialBridge`، و`theme.js:79` يرمي متزامنًا إن فشل سكربت المحول الكلاسيكي المحمَّل قبل الموديول.
- **الإصلاح المقترح:** حوّل null الصريح لخطأ مسمى واحد يُعالج مركزيًا؛ وأضف `.catch` لاستدعاءات النافذة؛ وحارس وجود للجسر عند كل نقطة استخدام.
- **اختبار مقترح:** تشغيل بلا Tauri (متصفح خام) → رسالة «غير متاح» واحدة لا انهيارات متسلسلة.

### BUG-121 — كاشات جلسة الواجهة وسلاسل التاريخ تنمو رتيبًا بلا إخلاء، وفشل يُكاش سالبًا للأبد
- **الشدة:** Medium · **الفئة:** الموارد/الذاكرة · **الحالة:** مؤكد من الكود
- **المكان:** `ui/modules/state.js:7, 11-16, 32`؛ الكتّاب `hero-media.js:136`، `wheel-render.js:33, 64, 173-176`، `app.js:257`؛ الحذف الوحيد ‏`modals.js:150, 184`
- **الوصف:** ‏`mediaCache` يستلم كل لعبة + بلوب الوسائط المبدئي كاملًا (`Object.assign`)؛ ‏`iconCache` ‏data URL لكل exe عُرض أبدًا؛ ‏`localArtCache` و`preloadedHeroes` لكل لعبة رُندرت؛ ‏`wheelHistory` يدفع لقطات بمراجع مصفوفات سابقة عند كل دخول عجلة تركيبية (G/T/W بلا guard تكرار — G المتكرر يدفع Random على نفسه) بلا سقف ولا إزالة تكرار. والفشل يُكاش سالبًا دائمًا (`iconCache[key]=""`) فيمنع المحاولة لاحقًا. النمو = حجم المكتبة × مدى التصفح لعمر العملية.
- **الدليل:**
```js
mediaCache: {},
localArtCache: {},
iconCache: {},
pendingIcons: new Set(),
```
- **الإصلاح المقترح:** أسقف/‏LRU للكاشات ومحو عند إعادة المسح؛ وكاش سالب بـ TTL قصير؛ وسقف لتاريخ العجلات مع دمج المتتاليات المتماثلة.
- **اختبار مقترح:** تصفح مكتبة كبيرة ثم قياس ذاكرة heap للكاشات — يجب أن تستقر عند السقف المعلن.

### BUG-122 — إتاحة: أهداف تفاعلية دون 40px المقاسة بكثير (38px نوافذ، ~26px تحكم hero، 18px شرائح franchise)
- **الشدة:** Medium · **الفئة:** الإتاحة (a11y) · **الحالة:** مؤكد (قياسات CSS)
- **المكان:** `ui/styles.css:171, 373-393, 454-468`؛ `ui/hero.html:234-273, 326-335`؛ `ui/modules/wheel-franchise.js:57`
- **الوصف:** الادعاء الموثق ‏≥40px لا يتحقق: أزرار النافذة 38×38، حقول الإعدادات وزر التحديث 39px، صفوف الإعدادات 36px مع checkbox ‏16px، أزرار القائمة ~36px بالحساب، وعند ≤760px تنزل لـ 36-38px. مشغل الـ hero: أزرار ~26×26 (أيقونة 18 + padding ‏4)، مسار التقدم 6px (10 hover)، مسار الصوت 6px. شرائح franchise ‏`r="9"` أي قطر 18px. ملاحظة عدالة: 26px يجتاز حد WCAG 2.5.8 AA ‏(24px) — الفشل هنا ضد ادعاء المنتج نفسه لا ضد AA بالضرورة.
- **الدليل:**
```css
.window-extra { width: 38px; height: 38px; ... }
...
.ctrl-btn svg { width: 18px; height: 18px; ... }
```
- **الإصلاح المقترح:** ارفع الأهداف لـ ≥40px فعلية (أو صحّح الادعاء الموثق) مع إبقاء البصريات.
- **اختبار مقترح:** قياس bounding-box لكل عنصر تفاعلي في المقاسات الثلاثة ≥ الهدف المعلن.

### BUG-123 — إتاحة: تحكمات pointer-only (شرائح/شرائح-فرعية/أشرطة hero) وبلا برامج تشغيل لوحة مفاتيح، ونوافذ بلا إدارة تركيز
- **الشدة:** Medium · **الفئة:** الإتاحة (a11y) · **الحالة:** مؤكد من الكود
- **المكان:** `ui/modules/wheel-render.js:241-268`؛ `ui/modules/wheel-franchise.js:68-83`؛ `ui/hero.html:45, 409-440, 692-766`؛ `ui/modules/modals.js:62, 87-91`
- **الوصف:** شرائح العجلة وشرائح franchise ‏`<g>` SVG بمستمعي ماوس فقط — لا ‏tabindex/role/تسمية/مفتاح، والـ SVG ‏`role="group"` فقط. أشرطة hero ‏`<div>` pointer فقط بلا ‏`role=slider`/`aria-valuenow`/تنقل لوحة، وزر التشغيل ‏`<div>`. وhero بلا قاعدة `:focus-visible` أصلًا. والنوافذ تعلن ‏`role=dialog aria-modal` لكن لا ‏`.focus(` في أي JS — Tab يمشي خلف التراكب للواجهة الخلفية. (مخفف: أسهم عامة للشرائح موجودة، لكن أطفال franchise وأشرطة hero بلا مكافئ لوحة.)
- **الدليل:**
```js
group.addEventListener("mouseenter", () => applyHover(i));
...
<div class="play-overlay-btn" id="playOverlayBtn" title="Play/Pause">
```
- **الإصلاح المقترح:** قابلية تركيز وتشغيل بالمفاتيح للشرائح/الأطفال والأشرطة (أسهم + ‏aria)؛ وحبس تركيز/استعادة عند فتح/إغلاق النوافذ؛ و`:focus-visible` في hero.
- **اختبار مقترح:** تنقّل لوحة كامل (فتح شريحة فرعية، scrub، volume، إغلاق نافذة) بلا ماوس؛ وقارئ شاشة يعلن القيم.

### BUG-124 — إتاحة منخفضة مجمّعة: دلالات tablist/قائمة ناقصة، وتباين وضع cinematic، ونصوص صغيرة، وبلا تقليل حركة في hero
- **الشدة:** Low · **الفئة:** الإتاحة (a11y) · **الحالة:** مؤكد (القيم)
- **المكان:** `ui/index.html:22-46, 96, 114, 156`؛ `ui/modules/modals.js:207-221`؛ `ui/styles.css:14, 212-214, 337, 443, 466, 477`؛ `ui/modules/theme.js:9`؛ `ui/hero.html:45, 176`
- **الوصف:** (أ) زرّا إجراءات غير-تبويب داخل ‏`role=tablist`؛ التبويبات بلا ‏`id/aria-controls` واللوحات بلا ‏`role=tabpanel`. وقائمة السياق ‏`role=menu` بأزرار بلا ‏`menuitem` ولا أسهم/تركيز — ماوس فقط. (ب) وضع cinematic يعتم الشريط العلوي كله بمعامل ‏`1-dimAlpha` ‏(حتى 0.15) حتى hover فقط — تركيز لوحة المفاتيح داخله لا يُعتم-عكسًا فيقرأ بتباين كسري. (محايدًا: تباينات النص العام المقاسة **تجتاز** ~7.1:1 و12.5:1.) (ج) نصوص 7-9px ووصف مقصوص دائمًا بلا توسيع. (د) الـ shell يحترم ‏`prefers-reduced-motion` لكن hero (الأكثر حركة) بلا أي استعلام.
- **الدليل:**
```css
.cinematic-mode .topbar { opacity: calc(1 - var(--theme-dim-alpha, .75)); ... }
...
<button class="nav-tab nav-action" type="button" data-nav-action="collections" title="Cycle collections (Tab)">
```
- **الإصلاح المقترح:** دلالات tablist سليمة أو إزالتها؛ وأزرار قائمة بأسهم؛ وفك تعتيم عند `:focus-within`؛ وأحجام نص أدنى؛ واستعلام تقليل حركة في hero.
- **اختبار مقترح:** فحص axe/قارئkey: بنية صحيحة، وتركيز مرئي كامل التباين في cinematic، ولا حركة مع التقليل.

### BUG-125 — المثبّت (Inno) يشغّل ‏`powershell.exe` غير المؤهل بالمسار مع `-ExecutionPolicy Bypass`
- **الشدة:** High · **الفئة:** الأمان/تصعيد صلاحيات · **الحالة:** مشتبه فيه (يحتاج تشغيل) — الكود مؤكد
- **المكان:** `installer/RadialSetup.iss:86-88`
- **الوصف:** ‏Setup مرفوع UAC لكن `powershell.exe` بلا مسار مطلق. بحث ‏CreateProcess لاسم غير مؤهل يفحص مجلد التطبيق/الحالي قبل ‏System32 (رهن SafeDllSearchMode). ‏`powershell.exe` مزروع بجانب ‏Setup مُنزَّل (في مجلد Downloads قابل للكتابة من مستخدم عادي/برمجية نفس-المستخدم) سيعمل مرفوعًا بدل باورشل النظام — تصعيد عادي→مسؤول مشروط بتشغيل الضحية للـ Setup.
- **الدليل:**
```pascal
if not Exec('powershell.exe',
    '-NoProfile -ExecutionPolicy Bypass -File "' + ScriptPath + '" ' + Params,
    '', SW_SHOWNORMAL, ewWaitUntilTerminated, ResultCode) then
```
- **الإصلاح المقترح:** مسار مطلق ‏`{sys}\WindowsPowerShell\v1.0\powershell.exe` (واختبر على أنظمة بـ WOW64/Arm64)، وقلّل الحاجة لـ Bypass بسياسة موقعة/محدودة النطاق إن أمكن.
- **اختبار مقترح:** ضع ‏powershell.exe وهميًا بجانب Setup في مجلد مستخدم → يجب أن يُتجاهَل.

### BUG-126 — ‏Inno ينسخ الثنائيات فوق خدمة ووكيل وواجهة شغّالين قبل إيقافهم الرشيد أصلًا
- **الشدة:** High · **الفئة:** المثبّت/الاتساق · **الحالة:** مؤكد (الترتيب) / مشتبه (الخلاصة على جهاز حي)
- **المكان:** `installer/RadialSetup.iss:43, 49-56, 94-102` مقابل منطق الإيقاف التمهيدي في `installer/install.ps1:83-118`
- **الوصف:** مرحلة ‏`[Files]` تنسخ الثنائيات والسكربتات **قبل** أن تستدعي ‏`ssPostInstall` ‏سيناريو التثبيت — فيتجاوز مسار Inno منطق ‏install.ps1 المصمم (إيقاف agent ← ‏`guard-cli off` ‏← ‏`sc stop` ← النسخ الآمن). ‏`CloseApplications=yes` لا يوقف خدمة LocalSystem ولا الـ agent ولا ‏`launcher-ui.exe`. ترقية بـ Guard نشط قد تواجه انتهاكات مشاركة، أو ثنائيات مختلطة إصدارات على القرص، أو Setup ينهار بعد الكتابة جزئيًا بينما رسالته ‏(105-107) تدّعي أن التثبيت السابق «بقي دون مساس حيث أمكن» — غير دقيقة للملفات المنسوخة من Inno. و`install.ps1:116` نفسه ينسخ ‏`launcher-ui.exe` بلا إيقاف واجهة شغالة.
- **الدليل:**
```ini
Source: "{#StageDir}\guard-service.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\guard-agent.exe"; DestDir: "{app}"; Flags: ignoreversion
; …
Source: "install.ps1"; DestDir: "{app}"; DestName: "RadialGuard.Install.ps1"; Flags: ignoreversion
```
```pascal
if CurStep = ssPostInstall then
    Code := RunPowerShellScript(Script, '-SourceDir "' + ExpandConstant('{app}') + '"');
```
- **الإصلاح المقترح:** أوقف الخدمة/الـ agent/الواجهة (ورفض إن بقي journal) في خطوة ‏pre-install قبل أي نسخ، وانسخ من ‏staging فقط بعد الإيقاف — أو دع ‏install.ps1 يملك النسخ كله كما صُمم واجعل Inno مركّبًا/مُمرّرًا فقط.
- **اختبار مقترح:** ترقية حيّة مع Guard مفعّل وجلسة نشطة → لا نسخ فوق ثنائي شغال ولا خلط إصدارات؛ وSetup مُجهَض منتصفًا → الحالة السابقة سليمة أو مُسترجعة.

### BUG-127 — فشل منتصف التثبيت قد يترك خدمة مختلطة الإصدار شغالة، و`config.json` يُكتب قبل التحقق من تحميل Hive المستخدم
- **الشدة:** Medium · **الفئة:** المثبّت/الاتساق · **الحالة:** مؤكد (المسارات) / مشتبه (الأثر)
- **المكان:** `installer/install.ps1:30-36, 72-79, 136-151, 178-196`
- **الوصف:** (أ) أي فشل بعد نسخ الثنائيات وقبل بدء الخدمة (ACL، فحص الـ hive، ‏`sc create/config`) يعيد مصيدة ‏trap تشغيل الخدمة على ثنائيات/تسجيل محدثين جزئيًا؛ وفشل بعد ‏`sc start` نفسه يترك الخدمة الجديدة شغالة بينما يُجهض Inno ‏(108). (ب) ‏`config.json` بالـ SID المحلَّل يُكتب عند :145 **قبل** فحص «hive المستخدم محمّل» عند :149-151 الذي يرمي. و`-UserSid` يُتحقق شكليًا فقط (SID معروف كـ SYSTEM يجتاز) والحلّ يثق في ‏`Win32_ComputerSystem.UserName` الذي قد لا يكون المستخدم التفاعلي تحت اعتماد مسؤول مختلف/تبديل مستخدم سريع — الخدمة قد تُعاد بconfig يسمّي مستخدمًا خاطئًا/غير قابل للتحميل.
- **الدليل:**
```powershell
trap {
    if ($existingServiceWasRunning) {
        try { & sc.exe start $svcName 2>&1 | Out-Null } catch { }
    }
    if ($existingAgentWasRunning -and (Test-Path -LiteralPath $agentExe)) {
        try { Start-Process -FilePath $agentExe … } catch { }
```
- **الإصلاح المقترح:** تحقق من الـ hive والـ SID قبل كتابة الـ config؛ ولا تعد تشغيل خدمة بثنائيات مختلطة — إما تكتمل الترقية ذريًا أو تبقَى القديمة كاملة؛ وتحقق أن الـ SID يخص جلسة تفاعلية قائمة.
- **اختبار مقترح:** حقن فشل عند كل نقطة ترقيم في التثبيت → الحالة النهائية إما القديمة كاملة أو الجديدة كاملة، لا مختلطة.

### BUG-128 — إزالة مرفوضة (بسبب journal) تقتل الـ agent أولًا ولا تعيد تشغيله أبدًا
- **الشدة:** Medium · **الفئة:** المثبّت/الإزالة · **الحالة:** مؤكد من الكود
- **المكان:** `installer/uninstall.ps1:55-69` (مقابل إعادة التشغيل اليدوية في `scripts/elevated/verify-all.ps1:113-121`)
- **الوصف:** ‏`Stop-InstalledAgent` يعمل **قبل** رفضي ‏`guard-cli off`/فحص الـ journal ‏(58-69) وبلا ‏trap/finally لإعادة التشغيل. إزالة رُفضت بصواب («rollback journal remains») تترك الخدمة شغالة لكن بلا الـ agent داخل الجلسة حتى تسجيل دخول تالٍ — بينما هو الوحيد الذي يزوّد استثناءات الصوت/الأمامية التي لا يراها session-0، فيتدهور Guard النشط بالضبط أثناء انتظار rollback.
- **الدليل:**
```powershell
Stop-InstalledAgent
…
    & $cliExe off
  if ($LASTEXITCODE -ne 0) { throw "Refusing uninstall: guard-cli off failed …" }
Assert-NoJournal
```
- **الإصلاح المقترح:** أخّر إيقاف الـ agent حتى تجاوز بوابات الرفض، أو أعد تشغيله في ‏finally عند أي رفض/فشل.
- **اختبار مقترح:** journal مفتوح → إزالة مرفوضة → الـ agent ما زال شغالًا بعدها.

### BUG-129 — أعطال إزالة بعد حذف الخدمة تُلجم كل إعادة محاولة، والسكربت يحذف مجلد Inno نفسه بما فيه الـ uninstaller الجاري
- **الشدة:** Medium · **الفئة:** المثبّت/الإزالة · **الحالة:** مؤكد من الكود
- **المكان:** `installer/uninstall.ps1:89-125`؛ `installer/RadialSetup.iss:121-129`
- **الوصف:** حذف الخدمة ‏(89-93) يسبق تحليل الـ config وتنظيف Run ‏(99-119) وحذف الدليل ‏(122-125). ‏`config.json` تالف يرمي عند كل محاولة ⇒ جمـود دائم والخدمة محذوفة أصلًا؛ وغيابه يتخطى التنظيف كليًا بينما تُحذف الملفات. ثم تدّعي Inno زورًا ‏(127-128) أن «الخدمة وبياناتها بقيت محفوظة». والأسوأ: السكربت يحذف `{app}` ‏تكراريًا — نفس دليل إزالة Inno الجاري بما فيه ‏`unins*.exe` وربما نسخته من السكربت ذاته: ملف مقفل (‏`launcher-ui.exe` شغال لا يوقفه السكربت أبدًا) يُجهض الحذف منتصفًا، وعند المحاولة التالية يتخطى ‏`RadialSetup.iss:121` السكربت المفقود بصمت.
- **الدليل:**
```powershell
    } catch {
        throw "Refusing uninstall: could not remove the installed agent's logon entry: $($_.Exception.Message)"
    }
…
if (Test-Path -LiteralPath $installDir) {
    Remove-Item -LiteralPath $installDir -Recurse -Force -ErrorAction Stop
```
- **الإصلاح المقترح:** رتّب التنظيف الآمن للفشل (config/keys قبل حذف الخدمة أو اجعل كل خطوة idempotent وقابلة لإعادة الدخول)؛ ولا تحذف دليل Inno الجاري من داخله — اتركه له؛ وأوقف الواجهة قبل الحذف؛ وطابِق رسالة Inno مع الحقيقة.
- **اختبار مقترح:** config.json تالف → الإزالة تستمر/تُسترجع؛ وواجهة شغالة → إزالة نظيفة في محاولة واحدة.

### BUG-130 — سباق زرع مسبق في ‏`%ProgramData%\RadialGuard`: الملفات الموجودة لا تُعاد تقسيتها أبدًا و`install_dir` بلا ACL
- **الشدة:** Medium · **الفئة:** المثبّت/ACL · **الحالة:** مشتبه فيه (يحتاج مستخدمًا محليًا يسابق أول تثبيت)
- **المكان:** `installer/install.ps1:110, 120-124, 135-145`
- **الوصف:** ‏`New-Item -Force` يتبنى دليلًا مزروعًا مسبقًا (مستخدمون عاديون قد ينشئون أدلّة تحت ‏`%ProgramData%`). يُستبدل ACL الدليل فقط ‏(136، والمالك يُتحقق :137-138)؛ الملفات/الأدلة الفرعية المسبقة الزرع تبقي ACLs المهاجم، ورابط رمزي مزروع عند ‏`config.json` سيتبعه ‏`[IO.File]::WriteAllText` ‏(:145) كمسؤول. ملفات مزروعة ‏`profiles/journal/tuning_gate.json` يثق بها بعدها خدمة LocalSystem. وباستهلال: السكربت لا يضبط/يتحقق قط من ACL ‏`$installDir` ‏(%ProgramFiles%\RadialGuard، :110) — آمن بالافتراضي الرسمي، غير آمن بدليل مسبق رخو/مخصص. (**مُتحقق:** ACL الدليل نفسه صحيح — inheritance معطّل، SYSTEM+Admins Full، Users ‏ReadAndExecute فقط، مالك SYSTEM ومتحقق منه؛ §6.)
- **الدليل:**
```powershell
New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
$acl = Get-Acl $dataDir
$acl.SetAccessRuleProtection($true, $false)
```
- **الإصلاح المقترح:** ارفض/أزل المحتوى المسبق غير المتوقع قبل التقسية، وأعد تقسية الملفات المعروفة، واكشف الروابط الرمزية، واضبط ACL دليل التثبيت كذلك.
- **اختبار مقترح:** ازرع config برابط رمزي/ACL رخو قبل أول تثبيت → يجب الرفض أو التقسية الآمنة الموثقة.

### BUG-131 — ‏Proxy Worker: محلّل مفتوح بلا مصادقة ينفق حصة مالكه ‏API وبـ CORS شامل
- **الشدة:** Medium · **الفئة:** الأمان/التكلفة · **الحالة:** مؤكد من الكود (التصميم)
- **المكان:** `proxy/worker.js:36-43, 85-100, 350-356`
- **الوصف:** أي عارف برابط الـ Worker ينادي ‏`GET /resolve` للأبد: بلا توكن/تحقق أصل، وكل رد يحمل ‏`Access-Control-Allow-Origin: "*"` فأي موقع ينفق الحصة من متصفحات زواره. طلب واحد يتفرع لستة بحثات IGDB + ستة ‏SteamGridDB ‏(+ جلبان لكل نتيجة) ببيانات بيئة المالك. استنزاف حصة/كلفة مؤكد التصميم. (**مُتحقق مقابلًا:** لا SSRF — كل الروابط العليا مثبّتة بالكود، والأسرار من `env` ولا تُردد، وأجسام أخطاء العليا لا تُمرَّر.)
- **الدليل:**
```js
    if (request.method !== "GET" || url.pathname !== "/resolve") {
      return json({ error: "not found" }, 404);
    }
    const ip = request.headers.get("CF-Connecting-IP") || "unknown";
```
- **الإصلاح المقترح:** توكن عميل (أو على الأقل Origin/Referer/مفتاح خفيف) وحصص يومية لكل مفتاح؛ وقصر CORS على أصول التطبيق أو إزالته.
- **اختبار مقترح:** طلب بلا اعتماد → 401/403؛ وطلب من أصل غريب عبر متصفح → لا إنفاق.

### BUG-132 — محدّد معدل الـ Worker: read-modify-write غير ذري عبر Cache API وبلكل PoP على حدة
- **الشدة:** Low · **الفئة:** منطق/حدود المعدل · **الحالة:** مؤكد من الكود
- **المكان:** `proxy/worker.js:319-333`
- **الوصف:** طلبات متوازية تقرأ العداد نفسه فتجتاز كلها؛ الزيادات ‏fire-and-forget عبر `waitUntil`؛ والدلاء لكل colo فتدوير مواقع Edge/عناوين يصفّر ميزانية 60/10min — المحدّد لا يحدّ فعليًا خطر BUG-131.
- **الدليل:**
```js
  const hit = await cache.match(key);
  let count = 0;
  if (hit) { count = parseInt(await hit.text(), 10) || 0; }
  count++;
  ctx.waitUntil(cache.put(key, response.clone()));
  return count > RATE_LIMIT;
```
- **الإصلاح المقترح:** تخزين ذري حقيقي (KV/Durable Object) أو على الأقل قبول موثق أن الحدّ استشاري.
- **اختبار مقترح:** 100 طلب متوازٍ من نفس الـ IP → على الأكثر الحدّ يمر.

### BUG-133 — مفتاح كاش الـ Worker يتجاهل قائمة المرشحين (تسميم 24h) وتوكن OAuth يُخزَّن بسماحية `public`
- **الشدة:** Low · **الفئة:** سلامة البيانات · **الحالة:** مؤكد (الكود) / مشتبه (انكشاف التوكن)
- **المكان:** `proxy/worker.js:48-67, 217, 238-242`
- **الوصف:** (أ) أول نادٍ لاسمٍ ما يفوز بمدخل الكاش 24h حتى لو جاءت المطابقة من قائمة مرشحين مختلفة — مهاجم يسمم وسائط عنوان شعبي لكل المستخدمين 24h. (ب) رد توكن Twitch OAuth يُخزَّن في `caches.default` بترويسة ‏`Cache-Control: public` تحت مفتاح يحوي الـ client ID. التوكن لا يُعاد للعملاء أبدًا (متحقق) فالانكشاف مشتبه (دلالات كاش مشترك) لكن تخزين bearer في كاش عام خطر غير لازم.
- **الدليل:**
```js
    const cacheKey = new Request(
      url.origin + "/resolve?name=" + encodeURIComponent(normalize(rawName)) +
      "&v=2", { method: "GET" });
…
    const tokenResponse = new Response(JSON.stringify(data), {
      headers: { "Cache-Control": "public, max-age=" + ttl },
```
- **الإصلاح المقترح:** مفتاح يشمل بصمة المرشحين؛ ولا تخزّن توكنات في كاش عام (أو ‏`private, no-store`).
- **اختبار مقترح:** نفس الاسم بقائمتين مختلفتين → مدخلان منفصلان؛ وفحص ترويسات رد التوكن.

### BUG-134 — سكربتات تحقق مرفوعة بمسارات ‏%TEMP% ثابتة متوقعة للتنزيل/الحذف/النسخ الاحتياطي
- **الشدة:** Low · **الفئة:** الأمان/TOCTOU سكربتات · **الحالة:** مؤكد (النمط) / مشتبه (الاستغلال)
- **المكان:** `installer/verify-m1.ps1:5-8, 129-151`؛ `installer/verify-m3.ps1:31-33`؛ `scripts/elevated/p2-verify-idle-telemetry.ps1:20, 75-81` (مقابل الصواب في `verify-m3_5-p0.ps1:69`)
- **الوصف:** أسماء ثابتة في ‏`%TEMP%` تتيح لعملية نفس-المستخدم متوسطة التكامل زرع رابط/ملف فيحذف تشغيل مرفوع ‏(`Remove-Item -Force`) أو يدهس (`BITS`/`curl -o`) هدف الرابط. سكربتات ‏-m3_5 الأحدث تستعمل جذور نسخ احتياطي بـ GUID بصواب — الأقدم لا. سياق اختبار يحدّ الشدة.
- **الدليل:**
```powershell
    [string]$TemporaryDownloadPath = (Join-Path $env:TEMP 'radialguard_m1_bits_test.bin')
…
$bitsJob = Start-BitsTransfer -Source 'https://speed.cloudflare.com/__down?bytes=25000000' -Destination $TemporaryDownloadPath …
```
- **الإصلاح المقترح:** ‏GUID/أسماء عشوائية +‏ `create_new` حيث أمكن (النمط موجود بالفعل في m3_5).
- **اختبار مقترح:** زرع symlink مرفوض/لا يُتبَع في كل تشغيل مرفوع.

### BUG-135 — سكربتات التحقق المرفوعة تنفذ كودًا وثنائيات من مستودع قابل للكتابة بمستخدم عادي (Desktop)
- **الشدة:** Low · **الفئة:** الأمان/سير عمل المطور · **الحالة:** مؤكد من الكود
- **المكان:** `scripts/admin/elevated-install.ps1:24-30`؛ `scripts/admin/live-ab.ps1:89-91`؛ `scripts/elevated/p2-verify-idle-telemetry.ps1:80`
- **الوصف:** هذا الـ checkout تحت بروفايل مستخدم على سطح المكتب. أي عملية متوسطة التكامل بنفس المستخدم تعدّل `installer\install.ps1` أو ‏`scripts\user\*.ps1` (تُشغَّل مرفوعة عبر live-ab) أو ‏`target\release\guard-service.exe` (يُنسخ فوق الخدمة المثبتة بـ p2 بلا فحص هاش) تحصل على تنفيذ مسؤول عند تشغيل المالك لسكربتات «التحقق الحي». متأصل في بيئة التطوير لا في مسار ‏Setup المشحون، لكن السكربتات تُقدَّم كأدوات سلامة.
- **الدليل:**
```powershell
    $installer = Join-Path $RepoRoot 'installer\install.ps1'
    $sourceDir = Join-Path $RepoRoot 'target\release'
    & $installer -SourceDir $sourceDir
```
- **الإصلاح المقترح:** تحقق هاش للثنائيات قبل النسخ المرفوع، ووثّق أن الـ checkout منطقة ثقة مسؤول، وفضّل التشغيل من نسخة مُتحقق منها.
- **اختبار مقترح:** تعديل ‎target\release\guard-service.exe‎ بعد البناء → p2 يرفض النسخ بهاش غير متوقع.

### BUG-136 — فجوات ‏`.gitignore` حول ملفات أسرار مستقبلية (Wrangler/مفاتيح/سجلات) وإعادة شمول واسعة لـ settings تحت crates
- **الشدة:** Low · **الفئة:** الأسرار/الإعداد · **الحالة:** مؤكد (الأنماط) — لا ملف حاليًا متتبع/موجود من هذه الأنواع
- **المكان:** `.gitignore:13-21`
- **الوصف:** ‏`!crates/**/settings.json` يُعيد شمول أي settings تحت ‏`crates\` (حاليًا لا شيء متتبع هناك؛ ‏`.vscode/settings.json` المتتبع محتواه حميد). والأنماط المفقودة: ‏`.dev.vars`/`.wrangler/` الخاصة بـ Wrangler (المكان الموثق للأسرار المحلية للـ proxy — ‏`.env` العارية لا تطابق ‏`.dev.vars`)، و`*.pem/*.key/*.p12`، وعمومًا `*.log`. ملف أسرار Wrangler محلي سيظهر كملف غير متتبع عادي على بعد ‏`git add .` واحد من الإفشاء.
- **الدليل:**
```
*Secrets.rs
!*Secrets.example.rs
keys.json
*.pfx
.env
settings.json
!crates/**/settings.json
!.vscode/settings.json
```
- **الإصلاح المقترح:** أضف ‏`.dev.vars*` و`.wrangler/` و`*.pem/*.key/*.p12` ‏(وأبقِ `*.pfx`)؛ وقلّص إعادة الشمول لملفات معروفة بالاسم.
- **اختبار مقترح:** ‏`git check-ignore` على عينة من كل نمط جديد.

### BUG-137 — ‏`install.ps1` يبدأ الـ agent مرفوعًا بهوية المثبّت بدل ربط Run-key الصحيح بجلسة المستخدم
- **الشدة:** Low · **الفئة:** المثبّت/الهوية · **الحالة:** مؤكد (الكود) / مشتبه (الأثر)
- **المكان:** `installer/install.ps1:198-200` (المقابل الصحيح: تسجيل Run ‏:147-154) ومسار trap ‏:78
- **الوصف:** مسارا النجاح والفشل يطلقان ‏`guard-agent.exe` من توكن المسؤول، بينما مفتاح Run يطلقه بجلسة المستخدم التفاعلي بصواب. إن رُفع Setup بحساب مسؤول مختلف عن المستخدم المسجَّل يعمل الـ agent بحساب/جلسة خاطئة وقد يحتكر ‏agent-pipe أمام agent المستخدم الحقيقي.
- **الدليل:**
```powershell
$svc = Get-Service $svcName
Start-Process -FilePath $agentExe -WorkingDirectory $installDir -WindowStyle Hidden
```
- **الإصلاح المقترح:** لا تبدأ الـ agent من المثبّت المرفوع؛ اعتمد على ‏Run key أو أطلقه بجلسة المستخدم المحلَّلة (إنشاء عملية مجدولة/مهمة عند الطلب).
- **اختبار مقترح:** تثبيت بمسؤول مختلف عن المستخدم المسجل → لا agent بهوية المسؤول.

### BUG-138 — اقتباس هش على مسارات مضمونة المسافة (`Program Files`) وحقن أحادي الاقتباس في سكربتات مساعدة
- **الشدة:** Low · **الفئة:** المثبّت/الحقن · **الحالة:** مشتبه فيه (يعتمد على إعادة اقتباس PS 5.1)
- **المكان:** `installer/install.ps1:178-183`؛ `scripts/admin/live-ab.ps1:76-77`؛ `scripts/user/adaptive-scenarios.ps1:109-139, 152-225`
- **الوصف:** ‏`$installDir` يحوي مسافة دائمًا؛ الصحة تعتمد على إعادة اقتباس Windows PowerShell 5.1 للحجج الأصلية بشرائح مضمّنة (منطقة هشة معروفة — وُجدت ‏`$PSNativeCommandArgumentPassing` لسبب). واستيفاءات أحادية الاقتباس بلا هروب في بناء أوامر ‏live-ab (ينكسر/يحقن إن حوى مسار المستودع `'`) وفي سكربتات محمّلات مُولّدة داخل adaptive-scenarios ‏(`$wav/$url/$bytesFile/$ReadyFile`). لا دليل فشل على المسار الافتراضي الحالي.
- **الدليل:**
```powershell
$binPath = "`"$(Join-Path $installDir 'guard-service.exe')`""
    $out = sc.exe create $svcName binPath= $binPath start= delayed-auto DisplayName= "Radial Guard Service" 2>&1
```
- **الإصلاح المقترح:** مرّر الحجج كمصفوفات/‏`--%` موثق، وهرّب المفردات (`''` مضاعفة) أو ابنِ عبر متغيرات بيئة مؤقتة.
- **اختبار مقترح:** تثبيت من مسار فيه مسافة وفاصلة عليا → تسجيل خدمة صحيح بلا تشظي حجج.

### BUG-139 — ‏`calibrate-tuning.ps1` بلا ‏`#Requires -RunAsAdministrator` وبلا تحقق ACL لدليل البوابة وكتابة tmp متوقعة الاسم
- **الشدة:** Low · **الفئة:** الأمان/السكربتات · **الحالة:** مؤكد من الكود
- **المكان:** `scripts/admin/calibrate-tuning.ps1:18-22, 65-73`
- **الوصف:** بخلاف أشقائه المسؤولين، الرفع مؤكد نثريًا فقط. تشغيل غير مرفوع يفشل بصمت-آمن على الدليل الحقيقي المقسى، لكن `-DataDir` مخصصًا يكتب ‏`tuning_gate.json` الأمنية-الحساسة في أي مكان يختاره المشغل بـ ACLs افتراضية وبلا فحص أن الدليل ما زال مقسى/مالكه كما يجب، وباسم tmp متوقع. (ومثله: ‏`set-candidate.ps1:114-120` يستعيد قيم registry من حقول JSON بحالة — آمن فقط لأن ذلك الدليل admin/SYSTEM الكتابة في الحالة المثبتة.)
- **الدليل:**
```powershell
param(
    [Parameter(Mandatory = $true)][string]$ReportPath,
    [string]$DataDir = (Join-Path $env:ProgramData 'RadialGuard'),
…
New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
$temp = "$gatePath.tmp"
[System.IO.File]::WriteAllText($temp, $json, [System.Text.UTF8Encoding]::new($false))
```
- **الإصلاح المقترح:** أضف ‏`#Requires -RunAsAdministrator`‏، وتحقق من ACL الدليل/مالكه قبل الكتابة، وtmp فريد ذري.
- **اختبار مقترح:** تشغيل غير مرفوع → توقف فوري برسالة واضحة؛ ودليل واسع ACL → رفض.

### BUG-140 — اعتماديات مكررة/قديمة المظهر وقفل ملف غير مطبق في بناء الإصدار؛ بلا أي ادعاء CVE
- **الشدة:** Low · **الفئة:** الاعتماديات/البناء · **الحالة:** مؤكد (الإصدارات) — حالة الثغرات **غير مُقيَّمة** (لا `cargo audit`)
- **المكان:** `crates/media/Cargo.toml:7-11` ‏(`ureq = "2"`)؛ `build.ps1:7-9` ‏(`cargo build --workspace --release` بلا ‏`--locked`)؛ `Cargo.lock` ‏(483 حزمة)
- **الوصف:** أجيال مكررة غالبًا عابرة عبر Tauri: ‏`windows 0.54.0+0.57.0` بجانب direct ‏`0.62.2`؛ ‏`windows-sys 0.45/0.52/0.61.2`؛ ‏`base64 0.21.7/0.22.1/0.23.1`؛ ‏`bitflags 1.3.2+2.13.2`؛ ‏`indexmap 1.9.3+2.14.2`؛ ‏`hashbrown` مزدوج؛ ‏`getrandom 0.2.17+0.3.4+0.4.3`؛ ‏`rand 0.8.8`؛ ‏`jiff 0.2.46+1.1.0` (تحقق حي عبر `cargo tree -d` في هذا الفحص). مباشرات متأخرة كبرى: ‏`ureq 2.12.1` ‏(HTTP الوسائط — انظر BUG-059)، ‏`rodio 0.19.0`، ‏`ferrisetw 1.2.0`، ‏`windows-service 0.8.1`. المانيفيستات نطاقات رخوة (`"2"`, `"0.62"`, `"1.0"`) بلا MSRV، و`build.ps1` بلا `--locked` فيمكنه إعادة حلّ ‏`Cargo.lock` بصمت عند بناء إصدار. و`build.ps1:29-32` يثق في `$env:INNO_ISCC`/PATH لــ ‏ISCC.exe (سياق جهاز تطوير). **لا توجد أي دلالة CVE هنا — شُغّلت `cargo tree` فقط.**
- **الدليل:**
```toml
[dependencies]
radial-core = { path = "../core" }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
ureq = "2"
```
```powershell
cargo build --workspace --release
```
- **الإصلاح المقترح:** شغّل `cargo audit`/`cargo deny` في CI والبناء المحلي وسجّل النتيجة؛ وابنِ الإصدارات بـ `--locked`، وتتبع ازدواج windows/base64 لخفض السطح والصيانة.
- **اختبار مقترح:** ‏`cargo audit` نظيف موثق، وبناء بـ `--locked` لا يعدّل lockfile.

### BUG-141 — ‏`Invoke-Expression` لسلاسل أوامر المشغل وأمثلة ‏ExecutionPolicy Bypass المنمقة وSetup غير موقّع
- **الشدة:** Info · **الفئة:** تصميم سكربتات · **الحالة:** مؤكد (النمط)
- **المكان:** `scripts/user/adaptive-tuning-ab.ps1:63, 69`؛ `scripts/user/adaptive-calibrate.ps1:47, 85`؛ ‏`installer/RadialSetup.iss:13` (لا توقيع)
- **الوصف:** سكربتات معايرة مستخدم تنفذ أي سلسلة ‏`-EnableCommand/-GuardOnCommand` يمررها المتصل — سلوك معايرة مقصود وفي سلسلة live-ab تُبنى داخليًا ‏(:76-77). الخطر فقط إن غذّى غلاف أعلى-امتياز مدخلات غير موثوقة بهذه الباراميترات، ومن الأمثلة المنسوخة ‏`powershell -ExecutionPolicy Bypass -File …` في ترويسات كثيرة. الـ Bypass بنطاق عملية، وSetup غير موقّع صراحة، فسـلامة السكربتات تعتمد كليًا على ACLs ‏Program Files (التي، بافتراضي المسار الرسمي، سليمة — BUG-130 للم exceptions).
- **الدليل:**
```powershell
        if ($arm -eq 'on') { Invoke-Expression $EnableCommand } else { Invoke-Expression $DisableCommand }
```
- **الإصلاح المقترح:** استقبل أوامر مفككة (اسم سكربت + باراميترات مقيدة) بدل سلاسل تُقيَّم؛ ووثّق صراحة أين تُسمح Bypass ولماذا.
- **اختبار مقترح:** تمرير سلسلة بحمولة نقطية (`; evil`) → تُرفض كقيمة خارج قاموس الأوامر.

### BUG-142 — مصيدة قابلية بناء من clone جديدة: ‏`Secrets.rs` غير المتتبع بلا خطوة نسخ آلية
- **الشدة:** Info · **الفئة:** البناء/الأسرار · **الحالة:** مؤكد من الكود
- **المكان:** `crates/media/src/lib.rs:8-22` ‏(`#[path = "Secrets.rs"]`)؛ `.gitignore:14-15`
- **الوصف:** كل ثابتات الأسرار فارغة (أطوال 0 — فُحص) والملف غير المتتبع/المُتجاهل ‏(`*Secrets.rs`, ‏example مستثناة — متحقق عبر `git check-ignore`/`git ls-files`) فالسلوك آمن افتراضيًا. لكن بلا build script ينسخ المثال، الـ clone النظيف يفشل في الترجمة حتى ينسخ مطور ‏`Secrets.example.rs` يدويًا (موثق في `docs/SECRETS.md` — مصيدة قابلية نقل). وتجاوزات البيئة «لا تُفرِغ أبدًا» اعتمادًا ‏(`lib.rs:32-46`) فمفتاح env قديم لا يُزال لإفراغ دون العمل بمسار الـ default.
- **الإصلاح المقترح:** ‏`build.rs` ينشئ نسخة فارغة عند الغياب أو يضمّن المثال كسقوط؛ ووثّق خطوة الـ clone الواحدة في README البناء.
- **اختبار مقترح:** clone نظيف في مجلد مؤقت → `cargo check -p radial-media` ينجح بلا نسخ يدوي.

---

## 4. البنود المشتبه فيها من مراجعة سابقة (أ–ح): الحكم بالأدلة

| # | الحكم | البند(البنود) | خلاصة الدليل |
|---|---|---|---|
| أ ‏`rollback.rs` بلا retry والـ watchdog أعمى | **مؤكد مع تحفظ** | BUG-001، BUG-005 | الـ `take()` والخروج المبكر مؤكدان حربًا؛ لكن إعادة المحاولة موجودة عبر `Recover`/`Off`/`GameStarted`/إقلاع (قرص). الفراغ الحقيقي: لا شيء دوري يعيد المحاولة من تلقاء نفسه |
| ب ‏`main.rs` ترتيب الإيقاف بلا StopPending | **مرفوض جزئيًا / مؤكد جزئيًا** | BUG-002 | ‏StopPending **يوجد** أصلًا (main.rs:203-211) بخلاف الفرضية — لكنه بعد joins غير محدودة وبلا تقدم checkpoint، وفشل تبليغه يتخطى الـ rollback. مهلة SCM الفعلية: يحتاج تشغيلًا |
| ج ‏`recover_open_journal` والـ .bak | **مؤكد** | BUG-003 | الملف التالف يبقى، والـ .bak لا يُقرأ أبدًا في أي مسار، ولا يُحذف أبدًا، وقديم/جزئي ممكن. (‏`profiles.json.bak` مختلف: يُقرأ احتياطيًا لكن قد يقدم، BUG-014) |
| د ‏`session.rs` ‏`let _ = persist_journal` عند Restored | **مؤكد** | BUG-004 | المواضع الأربعة كلها مهملة الخطأ. الأثر غالبًا قابل للشفاء الذاتي (استرجاعات idempotent) فالشدة Low — لكن التباعد الصامت حقيقي |
| هـ ‏pipe_server: علم Off المشترك + مهلة الخمول | **التلوث مرفوض / بقية الأعراض مؤكدة** | BUG-006، BUG-011 | لا «تسميم علم» (مسح تحت نفس القفل + GameStarted المنزلق يستهلك العلم ويلغي نفسه). المؤكد: Off ينتظر خلف actuators بطيئة، وخمول 10s ‏→ BAD_REQUEST وقطع لعميل دائم، وعكسُه trickle يصفّر المهلة للأبد |
| و ‏`verify_client_exe` وTOCTOU | **مؤكد كآلية / مستغلاله منخفضة جدًا** | BUG-012 | المقبض يثبّت العملية عند الفحص فلا انزلاق بعده؛ النافذة الوحيدة PID→مقبض وتتطلب процесс داخل install_dir أصلًا. **اكتشاف إضافي من هذا الفحص:** `install_dir:""` صراحة يفتح الفحص للكل |
| ز ‏tray/hotkey/playtime افتراضيًا | **مؤكد** | BUG-097، BUG-092، BUG-098، BUG-090 | الثلاثة true عند الغياب **والفساد**. اختصارات شائعة: ‏Ctrl+Alt+R افتراضيًا (اصطدامات صامتة) وbare-key ممكن بتخصيص. Playtime: خيط لكل إطلاق + snapshot كل ثانية — **الكميات مثبتة بالآلية لا بقياس** |
| ح ‏DPAPI | **مؤكد بجوهره** | BUG-089، BUG-090 | entropy ‏null، ‏scope ‏CurrentUser ضمني (flags=1، بلا LOCAL_MACHINE)، فشل التحميل صامت مع سقوط لنصي/قديم وإحياء محذوف. **لكن** فشل الحفظ يُنشر خطأ بصواب (ليس صامتًا في الاتجاهين) |

تفاصيل كل حكم في بندِه المرجعي أعلاه بأدلته النصية.

---

## 5. نقاط قوة مُتحقق منها فعليًا (حتى لا يُعاد فحصها)

في خدمة Guard:
- **ترتيب journal-before-mutation سليم لكل الـ actuators** ‏(كتالوج وتكيفي بما فيه TcpAck allowlist وقراءة CoreParking قبل الكتابة) — `push_and_sync` في session.rs و`journal_and_apply` في adaptive_actuate.rs:133-148.
- **إعادة ترتيب LIFO عند فشل جزئي صحيحة حسابيًا** ‏(`journal.rs:121-124` يعكس المتبقي لترتيب التطبيق فالمحاولة التالية LIFO مجددًا) — العيب في التوقيت (BUG-001) لا في الحساب.
- **الهوية عند suspend/resume مُتحقق منها بـ PID+start_time** ‏(`suspend.rs:28-32, 68-74`): PID أُعيد استخدامه لا يُلمس أبدًا. و`resume` الغائب يرجع Ok بصواب والaccess-denied يبقي الخانة لإعادة المحاولة.
- **تعقيم الكتالوج يمنع تحويل الخدمة العامة لبدائية تعديل SCM/HKLM ‏عامة** ‏(`config.rs:158-187`): خدمات وسياسات registry غير المدمجة تُحذف.
- **إغلاق المقابض في كل مسارات الخطأ** في النسخ الثلاث ‏`verify_client_exe` وكل مستخدمي `HandleGuard/ScmGuard` (فحص شامل).
- **SDDL الأنابيب متقن**: ‏SYSTEM/Admins ‏GA + SID مستخدم صريح بلا ‏`FILE_CREATE_PIPE_INSTANCE` ‏(تاج الملقّط!) وبلا ‏WRITE_DAC/OWNER (`ipc/pipe_server.rs:41-63`) — وتحقق تجريبي حي موثق في PENDING_APPROVALS. وفشل إقلاع بـ ACL دليل غير آمن = fail-closed («REFUSING TO START»).
- **إغلاق profiles fail-closed**: ‏profiles غير مقروء بلا backup صالح ⇒ رفض GameStarted بلا أي تعديل نظام (مغطى باختبار حي في المجموعة).

في IPC/core/agent:
- **تأطير القراءة آمن قبل التخصيص** (رفض طول 0/‏>64KiB قبل التخصيص) و`read_request_frame` يرفض ‏`pid` أعلى مستوى وحقولًا مجهولة بصرامة لكل نوع.
- **لا انعكاس ترتيب أقفال** وُجد بين مسارات tray/detector (tray-state←status بثبات)؛ والإرسالات البطيئة عامة ليست تحت قفل الحالة.
- **أسبقية deny-list على الكتالوج والبروفايل** منطبقة في المسارات الاسمية المفحوصة بـ policy.rs.

في discovery/media:
- **لا حلقة symlink لا نهائية** (عمق FolderScan محدود بـ 2 — BUG-081 للكلفة لا للتعليق).
- **التحقق TLS مفعّل** في ureq (rustls+webpki) ولا معطّل في أي كود؛ وBearer لا يُمرَّر عبر redirects؛ وعناوين الألعاب في روابط البحث تُرمَّز ‏`url_encode`، وهروب IGDB في الـ crate سليم (`\` ثم `"`)، وبحث Proxy يستعمل الترميز أيضًا.

في launcher-ui:
- **سقوط الحفظ في DPAPI يُنشر** (BUG-089 للتحميل فقط الصامت)؛ و**لا unwrap إنتاجي** في مسارات غير الاختبارات (عدا ‏`main.rs:116` إقلاعي وتقطيع BUG-102)؛ و**مقابض playtime تُغلق في كل المسارات**؛ و**GDI/أيقونات تُحرَّر** في المسارات الطبيعية؛ و**get_local_game_art** يجرّد فواصل-path فلا traversal عبر `".."`.
- **لا XSS مؤكد عبر عناوين/أوصاف ألعاب عادية حاليًا**: المسارات الغالبة تستعمل ‏`textContent`/`escapeHtml` (أمثلة موثقة في فحص JS) — بنود الواجهة كامنة/بنية لا استغلالًا قائمًا.

في المثبّت/السكربتات:
- **ACL ‏`%ProgramData%\RadialGuard` نفسه صحيح** (وراثة معطلة، SYSTEM+Admins كامل، Users ‏ReadAndExecute فقط، مالك SYSTEM مُتحقق) — النقص في المحتوى المسبق (BUG-130) لا الدليل.
- **لا ‏SSRF في الـ worker** (روابط عليا مثبّتة بالكود وإدخال المستخدم مقتصر على مقطع ‏path مُرمَّز) و**لا أسرار مطبوعة في ردوده** ولا أسرار مُضمّنة في سكربتات/أدوات/مثبّت (فحص شامل؛ كل hits مُعرّفات أو أسماء env).
- **سلامة journal في المسار السعيد للمثبّت**: الرفض عند وجود journal قبل/بعد الإيقاف/قبل التطهير سليم — العيوب في المحيط (BUG-126…129) لا في هذا الفحص.
- **لا تنفيذ من دليل ‏staging في وقت التشغيل**: Inno يضمّن الثنائيات وقت الترجمة والسكربتات تُشغَّل فقط من ‏`{app}` (مع تحفظات BUG-125/126).

---

## 6. الأسرار وتاريخ git (بلا قيم — نوع ومكان وطول فقط)

- **الشجرة الحالية:** ‏`crates/media/src/Secrets.rs` موجود محليًا، **غير متتبع** (`git ls-files` فارغ له، و`git check-ignore` يطابقه ‏`.gitignore:14`)، وكل قيمه الثلاث **سلاسل فارغة الطول 0** (فُحص بالطول فقط). المثال المتتبع فارغ أيضًا.
- **أسماء ملفات الأسرار عبر التاريخ:** فقط ‏`Secrets.example.*` و`.vscode/settings.json` (حاليا) و تاريخيًا ملفات C# التجريبية. ‏`Secrets.rs`/`keys.json`/`.env` **لم تتتبع أبدًا**.
- **تصنيف كامل للمضافات التاريخية (‏`git log --all -p`، 193 commit، مصنّف حسب الطول/النوع بلا قيم):** لم تُحدَّد أي قيمة اعتماد حقيقية في HEAD ولا في التاريخ القابل للوصول بهذه الطرق. ‏hits ‏`apiKey/client_secret/password` كلها مُعرّفات متغيرات أو أسماء env أو أطوال placeholder. كلمات `password` كانت وسوم HTML (`type=password`) أو قيمة JSON ‏null. أنماط كاملة (`passwd`, مفاتيح AWS/GitHub ‏`ghp_`/`sk-`…) بلا hits موجبة.
- **حدود يجب التصريح بها:** هذه الطريقة النصّية لا تكشف أسرارًا مُقسّمة/مُبهمة/مُرمّزة؛ وأرشيف ‏`csharp-final` المذكور في `AGENTS.md` **غير موجود في هذا الـ clone** (لا tags؛ ‏`origin/main` فقط) فتاريخ C# قبل ‏`fcf18c0` هو فقط ما بين يدي الفحص عبر أسلاف main.

---

## 7. جدول التغطية (كل ملف مصدر ← مقروء كاملًا / جزئيًا / غير مقروء)

> «كاملًا» = قُرئ كل سطر من الملف في هذا الفحص (بما فيه ملفات الاختبارات المدرجة في النطاق).
> المجموع: 257 ملفًا مصدرًا بـ ‏`*.rs/*.js/*.html/*.css/*.ps1/*.iss/*.toml` تحت ‏`crates,installer,scripts,tools,proxy,assets` (باستثناء vendored أدناه).

**مقروء كاملًا — خدمة Guard ‏(74):** ‏`actuators/{mod,power,process,qos,registry,services}.rs`، ‏`actuators/process/{suspend}.rs`، ‏`actuators/process_tests.rs`، ‏`actuators/services/{config,query,mutation}.rs`، ‏`actuators/services/mutation/{tests,update_check}.rs`، ‏`adaptive/{baseline,candidates,constants,controller,degrade`s مواضع,exclusions,experiment,flows,ladder,memory,mod,report,signals,tuning}.rs` ‏(بما فيها ‏`controller/{degrade,experiment,support,tuning}.rs`)، اختبارات adaptive الخمسة، ‏`agent_context.rs`، ‏`config.rs`، ‏`config_tests.rs`، ‏`engine.rs`، ‏`engine/{adaptive_actuate,adaptive_engine,apply_guard,formatting,recovery,rollback,rollback_triggers,session,status}.rs`، اختبارات المحرك الأربعة، ‏`event_hub.rs`، ‏`events_pipe.rs`، ‏`kernel_process/{lifecycle,mod,payload,session}.rs`، ‏`main.rs`، ‏`paths.rs`، ‏`paths/security.rs`، ‏`pipe_server.rs`، ‏`session_feed.rs`، ‏`session_feed_tests.rs`، ‏`telemetry.rs`، ‏`telemetry/{lifecycle,probes,process_probe,rates,sampler,session}.rs`.

**مقروء كاملًا — agent/cli/ipc/core ‏(57):** كل ‏`crates/guard-agent/src/**` ‏(20 ملفًا بما فيها الاختبارات)، ‏`crates/guard-cli/src/main.rs`، كل ‏`crates/ipc/src/**` ‏(8) + ‏`crates/ipc/tests/pipe_server_test.rs`، كل ‏`crates/core/src/**` ‏(25 بما فيها ‏guard/naming) + ‏`crates/core/tests/{fixtures_test,models_fixture_test}.rs`.

**مقروء كاملًا — discovery/media ‏(42):** كل ‏`crates/discovery/src/**` ‏(20 بما فيها ‏bin + اختبارات) + ‏`tests/fixtures_test.rs`+`Cargo.toml`؛ كل ‏`crates/media/src/**` بما فيها المصادر الستة ‏(`steam,proxy,igdb,sgdb,wikipedia,local` + ‏`igdb_mapper,mod`) والكاش والوقت ونماذج والـ resolver، واختبارات الوسائط (`media_pipeline_test` + `support/mod`)، وكل ‏`Cargo.toml`.

**مقروء كاملًا — launcher-ui ‏(Rust) ‏(34):** كل ‏`crates/launcher-ui/src/*.rs` ‏(30: أوامر Tauri والأصوات وplaytime وtray_hotkey والإعدادات واللانشر والمكتبة والوسائط وDPAPI والقشرة والصينية) + ‏`build.rs` (3 أسطر) + ‏`Cargo.toml` + ‏`tauri.conf.json` + ‏`capabilities/default.json`.

**مقروء كاملًا — واجهة JS/HTML/CSS ‏(17):** ‏`ui/{app.js,hero_adapter.js,index.html,styles.css}`، ‏`ui/modules/{collections,guard-panel,hero-media,modals,navigation,state,synthetic-wheels,theme,wheel-franchise,wheel-render}.js`، ‏`ui/hero.html` ‏(قُرئ كاملًا على أربع دفعات 1-1181).

**مقروء كاملًا — مثبّت/سكربتات/أدوات/Proxy/إعداد ‏(45):** ‏`installer/{RadialSetup.iss,install.ps1,uninstall.ps1,verify-m1,verify-m2,verify-m3,verify-m3_5-p0,verify-m3_5-p04,verify-m3_5-tray-p0}` ‏(9)؛ ‏`build.ps1`؛ ‏`scripts/**` ‏(20: ‏admin ‏6 ‏+ ‏elevated ‏4 ‏+ ‏user ‏10)؛ ‏`tools/{check-line-limits,clean-build,gen-codemap,make-icon}.ps1`؛ ‏`proxy/worker.js`؛ ‏`Cargo.toml` كلها ‏(14 بما فيها spikes)؛ ‏`.gitignore`؛ ‏`.cargo/config.toml`؛ ‏`.vscode/settings.json`؛ ‏`guard-service/tests/fixtures/kernel_process_{start,stop}.json`.

**مقروء جزئيًا:**
- `ui/hls.min.js` — فُحص هيكليًا (إصدار 1.5.8، حجم 412,468، مواضع التحميل/التمرير) لا دلاليًا سطرًا سطرًا (سطر واحد مُصغّر 412KB).
- `Cargo.lock` (4,551 سطرًا، 483 حزمة) — فُكّك كاملًا برمجيًا (كل اسم/إصدار + `cargo tree -d` للازدواج) لا قُرئ نصيًا سطرًا سطرًا.
- `crates/media/src/Secrets.rs` — بُنيته وأطوال قيمه فقط (0/0/0) دون قيم (وهي فارغة أصلًا).
- `assets/data/{battlenet_products,name_filters,tunnel_processes}.json` و`assets/name_filters.json` — استُهلكت عبر كودها واختباراتها؛ لم تُقرأ حرفيًا كاملة.
- ملفات سياق إضافية قُرئت للتحقق المتقاطع (لا تُحتسب تغطية): ‏`docs` الست الحاكمة كلها، ‏`features.rs` لأجل BUG-054، و`media_resolve.rs` لأجل سياق الـ proxy.

**غير مقروء:**
- `spikes/spike01-service/src/main.rs`، `spikes/spike05-etw/src/main.rs`، `spikes/spike06-suspend/src/main.rs`، `spikes/spike07-pipe/src/main.rs` — خارج أعضاء الـ workspace وخارج نطاق الطلب (أ–ز)؛ قُرئت ‏`Cargo.toml` الخاصة بها وملفات ‏`spikes/scripts/*.ps1` و`spikes/results/*` **لم تُقرأ**.
- `assets/app.ico` (ثنائي) — لم يُفحص.
- أي ملف تحت `target/` أو `dist/` أو `artifacts/` (مخرجات بناء/اختبارات، مُتجاهلة بـ git).

---

## 8. ما لم يُتحقق منه ويحتاج فحصًا حيًا على Windows

1. **‏Setup.exe حيًا (BUG-125/126/127/129/130):** ترقية بـ Guard معطّل/مفعّل، إجهاض منتصف التثبيت، إزالة بـ journal مفتوح وبـ ‏`config.json` تالف، وزرع مسبق في ‏`%ProgramData%`. وأيضًا: هل ينجح اقتباس ‏PS لباورشل في مسارات ‏Program Files؟ (BUG-138)
2. **إيقاف خدمة أثناء جلسة نشطة (BUG-002/007):** زمن وصول ‏StopPending الحقيقي لـ SCM، وسلوك عند مهلة SCM ‏30s الافتراضية للقتل، وعند Shutdown مع مهلة أضيق. وهل يعلق ‏`WBEM_INFINITE` فعلًا مع ‏Winmgmt معيق؟
3. **تقييد شبكة أثناء لعبة حقيقية:** فعالية QoS ‏ActiveStore وتجربة casualty الـ causal experiment كاملة على شبكة حية (المتحكّم يُختبَر محاكاةً فقط)؛ وتعليق متصفح شبكي مثبت ‏NetworkService حيًّا.
4. **النقر عبر Tauri فوق لعبة:** ‏`launch_game` الفعلي على أهداف حقيقية (`.lnk`، ‏`steam://`، ‏shell:AppsFolder)، وإغلاق الواجهة بمهلة 3s، وحواف gamepad/الاختصارات الحية.
5. **DPAPI على ملف حقيقي:** فك بلوب من C# المؤرشف الفعلي (الشكل متطابق بالبناء والاختبار المحلي، لا ببلوب حي)، ونقل ‏settings.json بين مستخدمين.
6. **أجهزة صوت غائبة/متغيرة:** سلوك عامل الصوت عند غياب جهاز الإخراج أصلًا، وتغير الجهاز أثناء التشغيل (BUG-095/096).
7. **حجم أثر بعض البنود:** استهلاك CPU فعلي لمسح playtime مع آلاف العمليات (BUG-092)، ومقدار تشوه معدلات telemetry تحت فقدان حزم (BUG-015)، واستغلال ‏pipe trickle ‏(BUG-018/011).
8. **إقلاع الخدمة بـ ACL/بروفايل حي:** افتراضيات فحص الأمان على ‏%ProgramData% حقيقية مُعدّة بملفات مزروعة (BUG-014/130).

---

## 9. أولويات الإصلاح المقترحة (ترتيب + جهد تقديري)

**P0 — استرجاع/بيانات (أسبوع عمل تقريبي):**
1. BUG-001 ‏(watchdog retry) — **متوسط**: إعادة قراءة journal الدوري/عدم `take()` قبل النجاح.
2. BUG-002 ‏(StopPending أولًا + rollback غير مشروط) — **صغير-متوسط**: إعادة ترتيب + ‏checkpoint ‏متقدم.
3. BUG-003 ‏(استخدام .bak فعليًا أو حذف آليته المضللة + تحذير صريح) — **متوسط**.
4. BUG-090 ‏(تخزين ذري مقفل موحد للواجهة) — **كبير**: طبقة واحدة لكل الملفات.
5. BUG-126 ‏(إيقاف قبل النسخ في Inno) — **متوسط** (+ اختبار ترقية حي بـ approval).

**P1 — أمان سطح الواجهة وpipe:**
6. BUG-087/088/091/104/103 ‏(تأصيل أهداف launch، قيود مسارات، بوابات موحدة، CSP) — **متوسط-كبير** مجتمعة.
7. BUG-089 ‏(DPAPI مرئي الفشل + مسح keys.json) — **صغير-متوسط**.
8. BUG-012 ‏(رفض install_dir فارغ + allowlist أسماء) — **صغير**.
9. BUG-125 ‏(مسار باورشل مطلق) — **صغير جدًا**.
10. BUG-057/058/060/061/062 ‏(ذرية الكاش، مهلات النقل، تصنيف HTTP، توكن IGDB) — **متوسط** مجتمعة.

**P2 — موثوقية Guard التشغيلية:**
11. BUG-007 ‏(مهلة WMI) + BUG-006 ‏(قفل أدق) — **متوسط**.
12. BUG-008/010/005/004 ‏(حالات الاستعادة والتقارير) — **صغير-متوسط** لكلٍّ.
13. BUG-023/024/025/018/019/021 ‏(agent: retry/إعادة اشتراك/مهلات/قفل منع) — **متوسط**.

**P3 — جودة/أداء/إتاحة (مجمّعة لا فردية):**
14. منطق discovery ‏(BUG-064…074) ودقة الفلاتر — **متوسط**.
15. صوت الواجهة ‏(BUG-094/095/096) — **متوسط**.
16. إتاحة الواجهة ‏(BUG-122/123/124) وعقد hero ‏(111/112/113) — **متوسط**.
17. اختبارات ‏(BUG-085/086/055 + تغطية مسارات BUG-001/002/003) — **متوسط** مستمر.
18. اعتماديات: ‏`cargo audit` في CI + ‏`--locked` ‏(BUG-140) — **صغير** للتبني، **متوسط** لمعالجة النتائج.

---

## 10. التسليم

- هذا التقرير هو الملف الوحيد المضاف على الفرع ‏`audit/full-bug-report` (إضافةً للكومت الواحد الخاص به).
- **لم يُدمج أي PR ولم يُعدَّل أي كود.** فتح الـ PR والكومت موثقان في وصف الـ PR وذيل هذا الملف بعد التنفيذ.
- بيئة التشغيل: Windows + ‏Rust 1.100 — شُغّلت ‏fmt/clippy/tests/line-limits فعليًا بنجاح (§1)؛ ‏`cargo audit/deny` و`gh` غير متاحين وصُرّح بذلك.

- **الـ PR:** https://github.com/Basem321/Game_Launcher123/pull/3 — بعنوان `audit: full bug report`،
  قاعدة `main`، رأس `audit/full-bug-report`، **مفتوح وغير مدمج** بانتظار قرار المالك.
  فُتح عبر GitHub API لأن ‏`gh` غير متاح في بيئة الفحص.
- **الكومت:** كومت واحد على الفرع يضيف هذا الملف فقط (2245+ سطرًا)؛ لا حذف ولا تعديل لأي سطر آخر.

---

## 11. ملحق الإصلاح والتحقق (Remediation Traceability) — فرع `fix/verified-audit-remediation`

> أُضيف هذا الملحق في مهمة الإصلاح. خط الأساس عند بدء الإصلاح: ‏`main` عند `d9cf3ac`
> (مطابق لكومت التدقيق — لم تتغير main بينهما، فكل أرقام الأسطر تحققت من الكود الحالي).
> **تنبيه BUG-155:** إحالة ‏BUG-155 الواردة في §1 من نسخة التدقيق الأصلية خطأ توثيقي
> (المقصود BUG-140). الفهرس الكامل BUG-001…BUG-142 مكتمل (142 عنوانًا، 142 صف فهرس — عُدّا آليًا).
> الدفعات: A ‏`d414111` · B ‏`08bdf1e` · C ‏`7e9d8e5` · D ‏`7108d9b` · E ‏`5117694` · F ‏`9d0f7b7` · تدقيق ثانٍ ‏`6b74a9f`.
> الحالات: FIXED=أُصلح مع اختبار انحدار · QUALIFIED=أُصلح جزئيًا/موثق بتحفظ · NOT_A_BUG=سلوك مقصود موثق · RUNTIME=يحتاج تحققًا حيًا على Windows.

| ID | Sev | الحالة | الإصلاح / الاختبار | النهائي |
|---|---|---|---|---|
| BUG-001 | Critical | FIXED | watchdog disk-retry بفاصل 30s ‏(`rollback.rs`)؛ اختبار `watchdog_retries_failed_disk_rollback_after_interval` | FIXED |
| BUG-002 | High | FIXED (أثر SCM: RUNTIME) | StopPending قبل أي join + checkpoints + فشل التبليغ لا يتخطى rollback + joins محدودة ‏(`main.rs`) | FIXED* |
| BUG-003 | High | FIXED | استرجاع .bak متحقق + حفظ تالف ذري + عدم دهس سليم + تنظيف .bak بعد نجاح؛ اختبارات corrupt-matrix | FIXED |
| BUG-004 | Low | FIXED | أخطاء persist تُبلَّغ (Restored×4)؛ تنظيف adaptive لا يسقط إلا بعد حفظ؛ revert عند فشل حفظ البروفايل؛ .bak غير قاتل | FIXED |
| BUG-005 | Low | FIXED | Off يرد ROLLBACK_PENDING إن بقي journal | FIXED |
| BUG-006 | Medium | QUALIFIED | فحص Off قبل أول فعل؛ تأخير القفل أثناء actuators قائم بتصميم (Status بـ try_lock) — باقٍ موثق | QUALIFIED |
| BUG-007 | High | FIXED (الزناد: RUNTIME) | `Next(5000)` حتى 30s بدل WBEM_INFINITE؛ خرائط الأدلة معلنة | FIXED* |
| BUG-008 | Medium | FIXED | الاسترجاع قبل نسيان حالة المتحكّم + معرفة من الـ journal؛ قابل لإعادة المحاولة | FIXED |
| BUG-009 | Low | FIXED | التعداد Result مع retry-على-نمو؛ planner يفشل مغلقًا عبر `service_dependent_errors` | FIXED |
| BUG-010 | Medium | FIXED | لا سقوط لاستشعار session-0؛ `session_context_known=false` يمنع التعليق (throttle فقط) | FIXED |
| BUG-011 | Low | FIXED | مهلة خمول = إغلاق هادئ بلا إطار خطأ زائف | FIXED |
| BUG-012 | Low | FIXED | رفض install_dir فارغ/جذر عند التحميل والتحقق؛ allowlist أسماء ثنائيات (main/events)؛ اختبار pure | FIXED |
| BUG-013 | Low | FIXED | تصفير `tried` بعد هدوء مستدام (RESTORE_STABLE_MS) في degrade | FIXED |
| BUG-014 | Low | FIXED | فحص ACL يشمل tuning_gate/adaptive/.bak×3 | FIXED |
| BUG-015 | Low | FIXED | معدلات تقسّم على الثواني الفعلية (windows زمنية)؛ اختبار فاصل 4s | FIXED |
| BUG-016 | Low | FIXED | poison-recovery في ETW callbacks + كل أقفال guard-service (تدقيق ثانٍ) | FIXED |
| BUG-017 | Low | FIXED | `LoadLibraryW(ntdll)` مرة واحدة عبر OnceLock | FIXED |
| BUG-018 | Medium | FIXED | خيط لكل عميل في agent pipe (16 instance) + joins عند الإيقاف | FIXED |
| BUG-019 | Medium | FIXED (الزناد: RUNTIME) | انتظار إكمال الإلغاء بلا حد (ipc pipe_stream + connect + agent/launcher clients) قبل تحرير البفر/المقبض | FIXED* |
| BUG-020 | Medium | FIXED | RAII PipeGuard في accept loop (disconnect+close في Drop) | FIXED |
| BUG-021 | Medium | FIXED | فشل CreateMutex = رفض إقلاع؛ المقبض محفوظ لعمر العملية (كان يُسقط فورًا!) | FIXED |
| BUG-022 | Low | FIXED | إغلاق مقبض pipe عند فشل إنشاء الحدث في ServicePipe::open | FIXED |
| BUG-023 | Medium | FIXED | Deactivate retry بـ backoff (نفس بنية Activate) + runner_actions | FIXED |
| BUG-024 | Medium | FIXED | المشترك ينتظر-ينام عند التعطيل ويعيد الاتصال + ResetProcesses يمسح الخريطة | FIXED |
| BUG-025 | Medium | FIXED | PeekNamedPipe polling ‏100ms + sleep عند فشل الكتابة | FIXED |
| BUG-026 | Medium | FIXED | هوية (pid,exe)؛ PendingSwap (إيقاف قديم ثم تفعيل جديد)؛ نفس exe/pid جديد = تتبع بلا تبديل؛ اختباران جدد | FIXED |
| BUG-027 | Medium | FIXED | ‏`active_audio_pids()->Option`؛ الفشل يتخطى التقرير؛ active عالق محدود بـ 30s | FIXED |
| BUG-028 | Medium | FIXED | تطبيع معجمي (نقاط/مكررات/بادئات جهاز) + توثيق حد الروابط/8.3؛ اختبارات | FIXED |
| BUG-029 | Low | FIXED | مطابقة صيغة 8.3 ‏`svchos~1`؛ البادئات العريضة باقية كقصد موثق؛ اختبار | FIXED |
| BUG-030 | Low | FIXED | تطبيع مفاتيح dependents داخل المخطط؛ registry بلا بوابة = حد ثقة إداري موثق (sanitize_catalog) | FIXED |
| BUG-031 | Low | FIXED | basename للـ exe المخطط؛ منع اجتماع suspend+throttle؛ تحذير رفع kbps | FIXED |
| BUG-032 | Low | FIXED | وراثة متعدية بدورة-آمنة + clamp ‏3600s (core resolve + agent with_delays)؛ اختبار ثلاثي | FIXED |
| BUG-033 | Medium | FIXED | حد عمق VDF ‏64 + تخطي رموز شرطية والشرطية-بين-مفتاح/قيمة؛ اختبار عمق 500 | FIXED |
| BUG-034 | Low | FIXED | سقف 512 حرف في Clean/Normalize (أسماء حقيقية أقل بكثير) | FIXED |
| BUG-035 | Low | FIXED | قراءة مقيدة 16MiB لكل محمّلات agent الخمسة | FIXED |
| BUG-036 | Low | FIXED | poison-recovery في tray/detector/foreground locks | FIXED |
| BUG-037 | Low | FIXED | الحارس يرفض PIDs منظومة/مكررة و`.`/`..`/wildcards؛ encode-after-cap باقٍ موثقًا (قراءة آمنة) | FIXED |
| BUG-038 | Low | FIXED | `is_valid_sid` صارم قبل بناء SDDL؛ اختبار حقن | FIXED |
| BUG-039 | Low | NOT_A_BUG | ‏first-instance الأول + SDDL بلا append كافيان عمليًا (فحص حي موثق سابقًا)؛ لا تغيير | NOT_A_BUG |
| BUG-040 | Low | FIXED (جزئيًا) | أفعال قائمة الصينية على خيوط عاملة؛ تحديث الحالة قبل القائمة بقي متزامنًا (Status سريع عادة) | QUALIFIED |
| BUG-041 | Low | FIXED | البروفايل الحي من status في actions وtoggle_guard | FIXED |
| BUG-042 | Low | FIXED | إغلاق القديم عند الاستبدال؛ try_wait حارس قبل taskkill | FIXED |
| BUG-043 | Low | FIXED | ‏launcher-ui.exe فقط داخل install dir أو بجانب الـ agent؛ اختبار | FIXED |
| BUG-044 | Low | FIXED | وسائط صارمة؛ status-json exit 1 على Error؛ overlapped بمهلة 10s؛ اختبار أرجument | FIXED |
| BUG-045 | Low | FIXED | إغلاق UI بعد Ack فقط؛ أعطال إقلاع تُسجَّل في status | FIXED |
| BUG-046 | Low | FIXED | خريطة DOS بـ TTL ‏60s + تحديث عند miss + كل الأهداف | FIXED |
| BUG-047 | Low | FIXED | كاش (mtime,len)؛ BOM؛ تشخيص schema؛ قمع URL معمم | FIXED |
| BUG-048 | Low | FIXED | RelationIndex (مجلدات/أبناء) + سقف فحوص Toolhelp ‏8/تقييم | FIXED |
| BUG-049 | Low | FIXED | ‏AppID رقمي موحد (0480 محظور فعليًا)؛ اختبار | FIXED |
| BUG-050 | Low | FIXED | حراس finite وm>0 وdurations؛ لقطات مفاتيح الفرز مرة واحدة | FIXED |
| BUG-051 | Low | FIXED | accent null=افتراضي؛ فلترة extra لكل المفاتيح المعروفة | FIXED |
| BUG-052 | Low | FIXED | عام-كلي فقط مرفوض + split_whitespace؛ اختبار مختلط | FIXED |
| BUG-053 | Low | FIXED | المحمي لا يُعدّ للمستهلك الوحيد؛ NaN=unknown مصرّح | FIXED |
| BUG-054 | Low | FIXED | alias ‏UseTauriLauncher في agent reader | FIXED |
| BUG-055 | Info | FIXED | قفل تسلسلي باختبار env | FIXED |
| BUG-056 | High | FIXED | لا كاش لنجاح بلا صورة/فيديو؛ on_credentials_changed ينقّي البلاسي-هولدرز القديمة | FIXED |
| BUG-057 | High | FIXED | كتابات وسائط ذرية (tmp فريد+fsync+rename) لكل ملفات الكاش | FIXED |
| BUG-058 | Medium | FIXED | tmp فريد + sync_all قبل rename + backup عند تلف الموجود | FIXED |
| BUG-059 | Medium | FIXED | Agent مشترك بمهلات connect/read/write/overall؛ إعادة توجيه باقية موثقة | FIXED |
| BUG-060 | Medium | FIXED | أخطاء جسم تُرجع Err (لا body فارغ)؛ سقف 20MB الميت موثق بلا ادعاء تطبيق | FIXED |
| BUG-061 | Medium | FIXED | 400 عابر؛ InvalidKey ممنوع للمصادر بلا مفاتيح؛ إزالة الشرط الدائري؛ Retry-After في IGDB | FIXED |
| BUG-062 | Medium | FIXED | ربط توكن (id+secret)؛ تجديد موحد override/مرشح ويُبقى لللاحقين؛ تقليم طوابع؛ انتهاء بلا تخزين متفائل؛ اختبار تدوير+Retry-After | FIXED |
| BUG-063 | Medium | FIXED | لا روابط مختلقة كصور مثبتة (hero=header الحقيقي، المختلق مرشح فقط، بلا logo مختلق)؛ NotFound بالمعروف يسقط للبحث؛ 0480 رقميًا محظور | FIXED |
| BUG-064 | Medium | FIXED | علامات تُسجَّل للمنجب فقط؛ اختبار ghost | FIXED |
| BUG-065 | Low | FIXED | مقارنة مسارات مطبعة + جدول أسماء لكل المحفوظين؛ اختبار ثالث | FIXED |
| BUG-066 | Medium | FIXED | ‏`contained_join` في Steam/Epic/GOG/Xbox (رفض مطلق/خارجي) | FIXED |
| BUG-067 | Medium | FIXED | percent-encode لكل معرّفات المتاجر + فحوص وجود (Epic/GOG) ورقمية GOG/id | FIXED |
| BUG-068 | Medium | FIXED | .url ‏steam-rungameid فقط؛ .lnk ‏exe فقط؛ حارس windows مطبّع الشرطات | FIXED |
| BUG-069 | Medium | FIXED (الزناد: RUNTIME) | ShellLink يتابع على MTA بلا CoUninitialize خاطئة؛ UNC بلا probe | FIXED* |
| BUG-070 | Medium | FIXED | إلغاء تعاوني لكل مزود + علم لكل provider؛ حفظ عند empty-return؛ مطابقة مصدر بلا حالة | FIXED |
| BUG-071 | Medium | FIXED | مطابقة B deterministic (exact>طول>uid) + تسجيل seen بالمجلدات | FIXED |
| BUG-072 | Medium | FIXED | ناشر/استبعاد بحدود كلمات؛ أيقونة مقتبسة بفاصلة + توسيع %VAR%؛ اختبارات | FIXED |
| BUG-073 | Medium | FIXED | ‏is_file في exe_files؛ ميتاداتا مرة واحدة؛ helper بالرموز (ShipRepair ينجو، prereq-setup يُرفض) | FIXED |
| BUG-074 | Medium | FIXED | base ‏proxy ‏http(s) فقط؛ ‏merge يرفض مخططات غير http(s)/data:image؛ IGDB image_id مقيدة الحروف | FIXED |
| BUG-075 | Low | FIXED | override ‏SGDB رقمي فقط؛ مساحة i64 + clamp مقاسات | FIXED |
| BUG-076 | Low | FIXED | سقوف مرشحين ‏20 (IGDB/SGDB/Proxy) | FIXED |
| BUG-077 | Low | FIXED | أول فشل يُذكَّر والبقية تُجرَّب (Steam/IGDB/SGDB/Wikipedia) | FIXED |
| BUG-078 | Low | FIXED | طوابع مستقبلية >5د تُتجاهل؛ مجهول=Network؛ تقليم عند الحفظ؛ مفاتيح lowercase موحدة | FIXED |
| BUG-079 | Low | FIXED | إزاحات ±HH:MM مطبقة؛ مدى حقول؛ كسور بالأحرف بلا panic بايتات | FIXED |
| BUG-080 | Low | FIXED | عنوان أول مصدر؛ مسارات محلية ولون مهيمن؛ تجاوز Steam يدمج لا يمسح؛ 480 رقمي | FIXED |
| BUG-081 | Low | FIXED | كاش known-folders مرة واحدة؛ ميتاداتا مرة؛ junctions موثقة (عمق محدود أصلًا) | FIXED |
| BUG-082 | Low | FIXED | BOM يُقبل؛ تالف يُحفظ .bak قبل الدهس؛ سجل معقّم+تدوير 1MiB | FIXED |
| BUG-083 | Low | FIXED | stateflags تالف=رفض؛ Proton عارية؛ مصدر Manual يُفرض من المزود لا الملف | FIXED |
| BUG-084 | Info | FIXED | الترتيب وُحّد للعقد الموثق Steam→Proxy→IGDB→SGDB→Wiki→Local | FIXED |
| BUG-085 | Medium | QUALIFIED | المحاكي يسجّل ترويسات/أجسام/غير مطابق + مساعدات تأكيد؛ الافتراضي 404 بقي مقصودًا للمرشحين غير المتوقعين (عدم إفشال الاختبارات القائمة) | QUALIFIED |
| BUG-086 | Medium | QUALIFIED | الاختبارات بقيت بيئية جزئيًا (known folders)؛ التغطية للمزودات ما زالت محدودة — موثق لا مُصلح بالكامل | QUALIFIED |
| BUG-087 | High | FIXED (تصحيح مراجعة PR #4) | **ربط بسجل موثوق:** الواجهة ترسل `unique_id` فقط عمليًا؛ الخادم يعيد اشتقاق الهدف/الأرجومنت/working-dir من سجل backend (كاش `library.json` + سجل يدوي `games.json` + إعدادات Game Groups + اكتشاف حي عند الغياب) ويتحقق من الأنواع والاحتواء. أي `.exe` موجود بلا سجل مطابق يُرفض. اختبارات `trusted_launch_tests` (10) تغطي: رفض مسار اعتباطي، اكتشاف/يدوي/Steam/متاجر، working-dir خبيث وtraversal، توافق الأرجومنت. `open_game_location` رُبط بالسجل نفسه (أُزيل سماح أي exe/lnk) | FIXED |
| BUG-088 | High | FIXED | ‏open location مربوط بسجل اللعبة الموثوق (تصحيح PR #4: أُزيل سماح أي exe/lnk اعتباطي)؛ load_sub_wheel محصور بالقواعد؛ export/import بملفات .json داخل data/Documents/Desktop | FIXED |
| BUG-089 | High | QUALIFIED | فشل فكّ مصرّح في الحالة + منع سقوط نصي/قديم + مسح keys.json عند التنظيف؛ entropy/scope باقيان للتوافق مع البلوبات المخزنة (تغييرهما يُبطل مفاتيح قائمة) | QUALIFIED |
| BUG-090 | Critical | FIXED | ‏json_store موحد (قفل عملية+ملف جانبي LockFileEx، tmp فريد+fsync+MoveFileEx، تالف يُحفظ ويُرفض دهسه) لكل الكتّاب؛ اختبارات تزامن/تلف/إلغاء | FIXED |
| BUG-091 | Medium | FIXED | الواجهة لا ترفع guard_controls (تبقى من القرص)؛ set_guard_profile مقيد؛ اختبار | FIXED |
| BUG-092 | Medium | FIXED | dedupe لكل (لعبة,exe) + بفر مسار 4096؛ الكلفة البنيوية باقية بتصميم التتبع | FIXED |
| BUG-093 | Medium | FIXED | ‏update_json_object المقفل بدل tmp ثابت؛ تالف محفوظ | FIXED |
| BUG-094 | Medium | FIXED | سقوف حلقات 16 وأحواض 32 في العامل | FIXED |
| BUG-095 | Medium | FIXED | المنتظر القديم يُكمَل لا يُسقَط؛ أخطاء decode/sink تُسجَّل | FIXED |
| BUG-096 | Medium | FIXED | ‏recv_timeout ‏5s + إعادة محاولة بعد 30s (لا تثبيت OnceLock للأبد) | FIXED |
| BUG-097 | Medium | FIXED | رفض مفاتيح عارية؛ MOD_NOREPEAT؛ فشل التسجيل يُسجَّل؛ اختبار bare-key | FIXED |
| BUG-098 | Medium | FIXED | رسالة عند النسخة الثانية؛ تسجيل صنف مفحوص؛ خروج بعد تنظيف الصينية؛ APP_HANDLE.set مقصود best-effort | FIXED |
| BUG-099 | Low | FIXED | قتل الطفل في كل مسار خطأ؛ مسار PowerShell مطلق؛ القفل لا يُمسك أثناء الاستطلاع أصلًا (تحقق) | FIXED |
| BUG-100 | Low | FIXED | سقف قراءة 10MiB + كاش 256 مدخلة | FIXED |
| BUG-101 | Low | FIXED | ‏RegKey RAII يغلق في كل المسارات | FIXED |
| BUG-102 | Low | FIXED عدا فرع واحد NOT_A_BUG | hex ASCII gate؛ هروب IGDB كامل؛ throttle بـ CAS؛ فرع `search_games` بلا تفعيل: سلوك أساس مثبت باختبار قائم فبقي بلا تغيير (موثق) | QUALIFIED |
| BUG-103 | Medium | FIXED | CSP: سكربتات `self`+هاش hero، ممنوعات object/base/form؛ بقايا style unsafe-inline موثقة (سمات style مولّدة) | FIXED |
| BUG-104 | Medium | FIXED (تصحيح مراجعة PR #4) | **إنفاذ backend حقيقي:** `build.rs` يمرر `AppManifest::commands(APP_COMMANDS)` (قائمة موحدة في `command_manifest.rs`) فيولّد tauri-build أذونات `allow-<command>` ويضمّن app ACL manifest؛ قدرة `main` تمنح الأذونات الخمسين فقط **وبلا أي `core:*`** (أُزيل `core:default`). عند وجود app ACL يرفض runtime ‏Tauri أي invoke غير محلول للقدرة قبل تشغيل المعالج — حتى عبر `__TAURI_INTERNALS__` مباشرة. اختبارات `command_manifest_tests`: حل ACL الفعلي = الأوامر الخمسون حرفيًا، لا أوامر plugin، لا نوافذ أخرى، ورفض أوامر مختلقة/غير مسجلة | FIXED |
| BUG-105 | Low | NOT_A_BUG | ‏sandbox مع allow-scripts+allow-same-origin لا يعزل أصلًا؛ العقد المباشر نفسه هو الثقة — التحقق من مصدر الرسائل أُضيف كتخفيف | NOT_A_BUG |
| BUG-106 | Medium | FIXED | ‏toMediaUrl: http(s) + data:image فقط؛ الباقي مرفوض | FIXED |
| BUG-107 | Low | FIXED | escapeHtml كامل للأيقونة؛ clamp01+escape للأحجام؛ pid رقمي في الجدول | FIXED |
| BUG-108 | Medium | FIXED | معرّفات 11 حرفًا فقط + encodeURIComponent + رفض غير المطابق | FIXED |
| BUG-109 | Low | FIXED | مطابقة hostname تامة للرسائل الواردة؛ ‏targetOrigin صريح للصادرة | FIXED |
| BUG-110 | Info | QUALIFIED | HLS 1.5.8 المورّد بلا تغيير إصدار (لا شبكة تحديث هنا)؛ التمرير ما زال عبر CSP المشدّد | QUALIFIED |
| BUG-111 | Medium | FIXED | ‏postToHost إلى parent.postMessage + تحقق source في المحول | FIXED |
| BUG-112 | Medium | FIXED | stopVideo يلغي مؤقتات التحديث/seek ويصفّر scrub/vol؛ والتحديث الجديد يصفّرها أيضًا | FIXED |
| BUG-113 | Low | FIXED | ‏pending يُمسح عند stop ويُكبح عند load؛ احتياطي اللا-لعبة يُفرَّغ؛ accent يُرسَل فعلًا (playtime بقي بلا إرسال — يعرضه الوالد أصلًا) | FIXED |
| BUG-114 | Medium | FIXED | ‏in-flight guard + كل الحواف + handle محفوظ ويُمسح عند إطفاء الميزة ( extracted gamepad.js) | FIXED |
| BUG-115 | Medium | FIXED | ‏single-flight + disabled أثناء الإطلاق + finally | FIXED |
| BUG-116 | Medium | FIXED | الملكية قبل نداء الخلفية + عدم دهس اختيار المستخدم + استخراج spin.js | FIXED |
| BUG-117 | Medium | FIXED | تسلسل seq يرفض الردود المتقادمة؛ إيقاف حلقة المسح آمن عند تبديل التبويب | FIXED |
| BUG-118 | Medium | FIXED | حارس زرّات Enter/Space؛ بحث متسلسل بـ try/catch؛ Tab بـ catch؛ keyup بحارس سياق | FIXED |
| BUG-119 | Low | FIXED | دمج رندرات بإطار واحد (wheel_icons.js)؛ مسح franchise منتهي الصلاحية | FIXED |
| BUG-120 | Low | FIXED | الجسر يرفض بوضوح عند الغياب؛ نداءات النافذة بـ catch | FIXED |
| BUG-121 | Medium | FIXED | سقوف FIFO ‏300 للكاشات و50 للتاريخ عبر trimSessionCaches | FIXED |
| BUG-122 | Medium | FIXED | أهداف ≥40px مقاسة (نوافذ44/حالة44/ctrl40/أشرطة بحشوة+chip‏40px) | FIXED |
| BUG-123 | Medium | FIXED | شرائح/فرانشايز أزرار لوحة؛ أشرطة slider بلوحة؛ حبس تركيز النوافذ واستعادته | FIXED |
| BUG-124 | Low | FIXED | nav بلا tablist مكسور (aria-current)؛ menuitem roles؛ cinematic ‏focus-within؛ نصوص ≥10-11px؛ reduced-motion في hero | FIXED |
| BUG-125 | High | FIXED (الزناد: RUNTIME) | مسار PowerShell مطلق من {sys} في Setup — الكود مُصلح أيًا كان ترتيب بحث Windows | FIXED* |
| BUG-126 | High | FIXED (التحقق الحي: RUNTIME) | staging في {tmp} + install.ps1 يوقف قبل أي نسخ ‏{app} + moves مرحلية؛ لم يُشغَّل Setup حيًا في هذه البيئة | FIXED* |
| BUG-127 | Medium | FIXED | SID معروف مرفوض؛ config بعد تحقق hive؛ trap لا يعيد لثنائيات نصف-مستبدلة | FIXED |
| BUG-128 | Medium | FIXED | الترتيب: off ← journal ← إيقاف agent؛ الرفض يترك agent شغالًا | FIXED |
| BUG-129 | Medium | FIXED | SID بأفضل جهد أولًا؛ حذف ملفات معروفة لا الدليل؛ Inno يملك unins/الدليل؛ رسالة Inno صادقة | FIXED |
| BUG-130 | Medium | FIXED (الاستغلال: RUNTIME) | رفض reparse على الجذر والملفات المعروفة؛ إعادة تقسية كل ملف معروف؛ تقسية install dir | FIXED* |
| BUG-131 | Medium | FIXED | بوابة توكن اختيارية بالطرفين + إزالة CORS الشامل؛ بلا توكن يبقى افتراضيًا مفتوحًا بمعدل — موثق | FIXED |
| BUG-132 | Low | QUALIFIED | حدّ Cache-API لكل-PoP موثق في الكود؛ الحل الصارم (KV/DO) خارج نطاق بدون binding — التوكن هو الضابط | QUALIFIED |
| BUG-133 | Low | FIXED | مفتاح كاش يشمل بصمة المرشحين (v3)؛ توكن OAuth ‏private/no-store | FIXED |
| BUG-134 | Low | FIXED | أسماء TEMP بـ GUID في m1/m3/p2 | FIXED |
| BUG-135 | Low | QUALIFIED | تحقق هاش SHA256 للثنائي المنسوخ في p2 + تحذير موثق بسير العمل | QUALIFIED |
| BUG-136 | Low | FIXED | أنماط سرية مضافة (.dev.vars/.wrangler/مفاتيح/سجلات) | FIXED |
| BUG-137 | Low | FIXED | بدء agent عبر ShellExecute بالجلسة التفاعلية بدل توكن المرفوع | FIXED |
| BUG-138 | Low | FIXED | sc بوسائط خام ProcessStartInfo؛ هروب اقتباس مفرد live-ab + سيناريوهات | FIXED |
| BUG-139 | Low | FIXED | ‏#Requires admin + رفض ACL واسع للمستخدمين + tmp بـ GUID | FIXED |
| BUG-140 | Low | QUALIFIED | ‏--locked في build.ps1؛ ‏cargo audit/deny غير متاحين في البيئة (لم يُدَّعَ مرور) والازدواج موثق | QUALIFIED |
| BUG-141 | Info | NOT_A_BUG | ‏Invoke-Expression لأوامر المشغل نفسه في سكربتات معايرة المشغل — المشغل هو صاحب الامتياز؛ لا غلاف غير موثوق يغذيها | NOT_A_BUG |
| BUG-142 | Info | FIXED | ‏media/build.rs يكتب placeholder فارغًا عند الغياب فقط — clone نظيفة تُبنى | FIXED |

### ملخص العدّ النهائي

- **FIXED (كليًا):** 129 بندًا (122 + 7 موسومة FIXED* إصلاحها كودي منجز ويحتاج تأكيد حي) ·
  **QUALIFIED (إصلاح جزئي/موثق بتحفظ):** 10 (006، 040، 085، 086، 089، 102، 110، 132، 135، 140) ·
  **NOT_A_BUG:** 3 (039، 105، 141) · **وسوم تحقق حي إضافية:** 7 بنود FIXED* (002، 007، 019، 069، 125، 126، 130) — إصلاحاتها الكودية منجزة والباقي تأكيد تشغيلي على VM.
- لا يوجد بند محذوف بصمت: كل BUG-001…142 له صف أعلاه.
- **أوامر التحقق الفعلية (هذه البيئة، Windows + Rust 1.100):**
  `cargo fmt --all -- --check` ناجح · `cargo check --workspace --all-targets` ناجح ·
  `cargo clippy --workspace --all-targets -- -D warnings` ناجح (0) ·
  `cargo test --workspace --release` ناجح (الكل، صفر فشل — العدد ‏293 باحتساب suites كما تخرجها cargo) ·
  `tools/check-line-limits.ps1` ناجح ·
  `node --check` لكل ملفات واجهة JS (عدا hls المُصغّر) ناجح ·
  فحص AST لكل ‏32 ملف PowerShell ناجح ·
  `cargo audit`/`cargo deny`: **غير متاحين** (`no such command`) — لم يُدَّعَ أي مرور.
### 12.5 عيب CSP عند الإقلاع (بلاغ مستخدم — مودال إعدادات فارغ فوق التطبيق)

- **العَرَض:** عند فتح ‏`GameLauncher-Test.exe` (بناء 9864c90) ظهر مودال بعنوان "Settings" الافتراضي وجسم فارغ فور الإقلاع.
- **السبب الجذري (من لوجات WebView2 الفعلية عبر CDP):** ‏CSP الدفعة B وضع ‏`sha256-…` داخل `style-src` بجانب `'unsafe-inline'` — وChromium يتجاهل `'unsafe-inline'` عند وجود hash أو nonce، فحُظرت كل سمات `style=` بما فيها `display:none` على `#modalOverlay` و`#itemMenu` ولوحة Guard وعناصر hero الثابتة. الـoverlay (CSS ‏`display:grid` افتراضيًا) ظهر فارغًا فوق الواجهة من أول إطار. كما كان `connect-src` بلا `http://ipc.localhost` أصلًا منذ الـbaseline فكل invoke كان يسقط لاحتياطي postMessage مع انتهاكات CSP.
- **الإصلاح:** ‏`style-src 'self' 'unsafe-inline'` (إزالة الـhash؛ ‏`script-src` ما زال مقفلًا بهاش hero)، وإضافة `http://ipc.localhost` إلى `connect-src` (متطلب Tauri الموثق)، ونقل حالات الإخفاء الثابتة في `hero.html` الخمس من سمات `style=` إلى قواعد CSS (الـJS يبدّلها أصلًا عبر CSSOM فلا سلوك يتغير). أُضيف اختبار انحدار `csp_allows_inline_styles_and_tauri_ipc_origin` يمنع عودة hash+unsafe-inline معًا ويشترط أصل IPC.
- **التحقق الحي (CDP على WebView2، ‏Node client):** ‏`overlayDisplay=none` عند الإقلاع · فتح الإعدادات يعطي عنوان "Launcher Settings" وجسم 5018 حرفًا · ‏`get_features`/`get_launcher_settings` ناجحان بلا fallback · أمر ‏`plugin:fs|…` مرفوض بـACL · إطلاق مسار اعتباطي مرفوض بربط السجل · **صفر انتهاكات CSP وصفر أخطاء كونسول** (كانت 5+ انتهاكات). أُعيد بناء ‏`GameLauncher-Test.exe` من نفس الفرع بعد الإصلاح.
- **درس إجرائي:** فحوص العملية الحية السابقة اكتفت بعنوان النافذة؛ التحقق البصري/الكونسول كان سيلتقط هذا فورًا. ‏BUG-103 يبقى FIXED مع هذا التصحيح (تقييد script-src/object/base كما هو؛ حماية style-elements بالهاش استُبدلت بضرورة تشغيلية موثقة أعلاه).

### 12.6 ملاحظات واجهة (بلاغ مستخدم): مصدر ظاهر، سكرول التفاصيل، وانتقال hero

- **إزالة شريط المصدر:** حُذف الـpill العلوي ‏"All Games · ‎<source>‎ · N games" من تبويب اللانشر (HTML + إسنادات `metaEl`) وحُذف chip المصدر (Steam/FolderScan/Registry) من صف الإحصاءات — Genre/Playtime/Last-played باقية كما هي.
- **إلغاء سكرول كارت التفاصيل:** ‏`.game-card` في تبويب اللانشر صارت ‏`overflow:hidden` بلا شريط تمرير (كلاس `details-locked` يُبدَّل مع التبويبات؛ تبويب Guard يحتفظ بسلوكه)، مع Flex column يجعل الـartwork-box يمتص أي نقص ارتفاع بدل قصّ المحتوى. تحقق حي: ‏Play Game داخل حدود الكارت (594 < 644) و‏panel بلا أي overflow فعلي — الزيادة الشكلية في `scrollHeight` مصدرها خط ::after الزخرفي المدوّر الخارج أصلًا عن الكارت.
- **سباق انتقال hero (العنوان للعبة والفيديو للعبة سابقة):** البيانات نفسها سليمة (الـbackend والكاش يرجعان ميديا Fart Together الصحيحة 5208630 — تُحقق منهما حيًا عبر CDP)؛ النافذة المرئية كانت بين تحديث العنوان الفوري وتحول البوستر/الفيديو بعد debounce وتحميل HLS. أُصلحت في `hero.html`: مسح فوري للبوستر والشعار عند كل `updateHero`، ‏generation guard يمنع اكتمال بوستر/HLS من payload سابق من الظهور تحت العنوان الحالي (بما فيه مسار ‏`stopVideo`)، وحارس هوية AppID في `mediaFor` كطبقة إضافية ضد مدخلات كاش مختلطة. أُعيد حساب هاش سكربت hero في CSP تبعًا لذلك.
- **تحقق حي (CDP، ماوس حقيقي عبر Input.dispatchMouseEvent):** بعد مسح Nightreign→Fart متكرر استقر الـiframe على بوستر/فيديو Fart نفسه (5208630) تحت عنوان Fart، و‏stats بلا أي اسم مصدر، والإعدادات تفتح كاملة، وصفر أخطاء كونسول.

- **حدود صريحة:** لم يُشغَّل ‏Setup.exe فعليًا ولم تُجرَّب ترقية/إزالة حية، ولم يُختبر تعليق WMI حي،
  ولم تُقاس أزمنة SCM تحت التعليق — وُسمت بالنجمة (*) أعلاه وتحتاج بيئة VM للتأكيد النهائي.
  لم تُمسّ بيانات مستخدم حقيقية ولا سجل نظام فعلي أثناء الاختبارات (أدلة مؤقتة تحت artifacts فقط).
  (تصحيحات لاحقة موثقة في §12.5 و§12.6: عيب CSP عند الإقلاع، وإزالة شريط المصدر/إلغاء سكرول كارت التفاصيل وسباق انتقال hero.)

---

## 12. تصحيح مراجعة PR #4 — إنفاذ Tauri الفعلي وربط الإطلاق بسجلات موثوقة

> طلب المراجع المستقل: إغلاق ثغرة `__TAURI_INTERNALS__.invoke` (BUG-104) وربط `launch_game` بسجل لعبة موثوق بدل قبول أي `.exe` موجود (BUG-087)، مع مراجعة كل الأوامر المسجلة. نُفّذ على نفس الفرع دون تغيير `main` ودون دمج PR #4.

### 12.1 Tauri v2 command restrictions (BUG-104)

- **المصدر الوحيد للقائمة:** `crates/launcher-ui/src/command_manifest.rs` (`APP_COMMANDS`، 50 أمرًا) — يُضمّن في `build.rs` عبر `include!` ويُمرَّر إلى `tauri_build::AppManifest::commands(...)` عبر `Attributes::app_manifest`. الناتج: أذونات autogenerated بصيغة `allow-<slug>` + app ACL manifest مضمّن (`__app-acl__` في `gen/schemas/acl-manifests.json`).
- **القدرة:** `capabilities/default.json` — نافذة `main` فقط، الأذونات الخمسون `allow-*` فقط، **أُزيل `core:default` كليًا** (الواجهة لا تستخدم أي أمر core plugin؛ التحكم بالنافذة أمر مخصص `window_control`، و`convertFileSrc` ليس أمر IPC).
- **سلوك runtime مؤكد من كود Tauri 2.13 المثبت محليًا:** ‏`Webview::on_message` يرفض الأمر عندما يوجد app ACL manifest ولا تحلّ القدرة الأمر (`resolve_access` = None) قبل الوصول للمعالج (`has_app_acl_manifest` gate). إذن تجاوز قائمة JS عبر `__TAURI_INTERNALS__.invoke` المباشر يُرفض في الخلفية.
- **اختبارات (`command_manifest_tests`، 4):** حلّ القدرة الفعلي عبر `tauri::utils::acl::resolved::Resolved::resolve` (نفس كود `RuntimeAuthority`) يساوي `APP_COMMANDS` حرفيًا؛ لا مفاتيح `plugin:*`؛ الرفض لأي نافذة غير `main`؛ رفض `evil_command` والأوامر غير المسجلة (`open_game_location_sync`…) وأوامر `plugin:core|…`؛ تطابق `generate_handler!` وقائمة `hero_adapter.js` مع القائمة الموحدة (القائمة في JS مرآة ملاءمة فقط، ليست حد الإنفاذ).

### 12.2 Game launching bound to trusted records (BUG-087)

- `launch_game_sync` يتجاهل كل حقول الواجهة عدا `unique_id` (و`steam_app_id` كمفتاح بحث احتياطي). السجل الموثوق يُجلب من: كاش `library.json` (يكتبته الاكتشاف)، سجل `games.json` اليدوي الصريح (نفس ملف ManualProvider)، إعدادات `Documents\Game Groups\**\radial.json` وعجلة هدف الإقلاع (تُعاد قراءتها backend)، وعند الغياب من جميعها مسح اكتشاف حي واحد (Steam/Epic/Ubisoft/GOG/Battle.net/Xbox/FolderScan/Registry/Lnk/Manual).
- من السجل فقط: الهدف (exe/lnk داخل مجلد اللعبة المسجل أو URI متجر من allowlist الأشكال، مع بحث exe داخل مجلد مسجل — ‏`find_executable` محصور بالمجلد)، الأرجومنت (من السجل؛ تُرفض الحروف التحكمية والطول >8192)، وworking-dir (مرشحات من السجل فقط وتُقبل فقط إن كانت داخل جذور السجل، وإلا fallback لمجلد exe/التثبيت). مسار `.exe` اعتباطي موجود على القرص **لا يُطلق** دون سجل مطابق؛ `steam://rungameid/` يُبنى من AppID السجل نفسه (480 محظور).
- `open_game_location` أُعيد ربطه: المسار من سجل اللعبة (`exe_path`/`launch_target` ثم `install_dir`)، وحقول الواجهة تصلح فقط لمطابقة مساواة دقيقة مع سجل مخزن (أُزيل `open_location_allowed` الذي كان يسمح بأي exe/lnk في أي مكان).
- **اختبارات (`trusted_launch_tests`، 10):** رفض مسار اعتباطي بلا سجل؛ اكتشاف حقيقي من سجل؛ يدوي عبر shortcut وملف `games.json` (مع فرض Source=Manual)؛ كاش `library.json`؛ بروتوكولات Steam/Epic/GOG/Ubisoft/EA/Battle.net/Xbox؛ working-dir خبيث لا يُستخدم؛ traversal خارج مجلد التثبيت يُرفض؛ هدف مجلد يُبحث فقط داخله؛ أرجومنت فاسدة تُرفض والأرجومنت المشروعة محفوظة.

### 12.3 مراجعة كل الأوامر المسجلة (تصنيف الامتياز)

| المجموعة | الأوامر | الحد backend |
|---|---|---|
| إطلاق/عمليات ملفات | `launch_game`, `open_game_location` | ربط بسجل موثوق (§12.2) |
| قراءة أيقونة | `get_game_icon` | **جديد:** تُحصر المسارات بجذور موثوقة (مجلدات سجلات + ‏data dir + ‏Game Groups؛ كاش 60s) — كانت تقرأ أي مسار صورة/تستخرج أيقونة أي exe |
| تصدير/استيراد | `export_settings`, `import_settings` | ‏.json فقط داخل data/Documents/Desktop (BUG-088، كما هو) |
| بيانات اعتماد | `set_media_credentials`, `get_media_credential_status`, `test_media_connections` | كتابة مفاتيح مشفرة DPAPI؛ متاحة أصلًا من واجهة الإعدادات للنافذة الرئيسية — لا مسار أعمق |
| تحكم Guard | `guard_start`, `guard_protect_app`, `guard_restore_offender`, `guard_stop`, `set_guard_profile` | ‏restore/protect/set_profile خلف `guard_controls` (BUG-091)؛ **جديد:** `guard_start`/`guard_protect_app` يختزلان الـ exe_hint إلى basename ‏`.exe` عادي (لا مسارات) |
| إعدادات/حالة | `set_features`, `set_launcher_settings`, `toggle_pin`, `hide_game`, `save_game_override`, `play_sound`/audio loops, `window_control`, `spin_wheel`, `poll_gamepad`, voice | عمليات على بيانات التطبيق نفسه أو نافذة المستدعي؛ `save_game_override` يتحقق من provider ومطابق رقمي؛ `window_control` يعمل على نافذة الاستدعاء المحقونة من Tauri لا label يختاره JS |
| قراءة فقط | ‏`discover_games`, `search_games`, `load_*_wheel`, media reads, `guard_status/dry_run/metrics`, `get_*` | ‏`load_sub_wheel` محصور بقواعد العجلات (BUG-088)؛ الباقي لا يكتب ولا يُطلق |

دوال مساعدة تحمل `#[tauri::command]` لكنها **غير مسجلة** في `generate_handler!` وغير موجودة في `APP_COMMANDS` (مثل `open_game_location_sync`، `save_game_override_sync`) — غير قابلة للاستدعاء والاختبار يثبت رفضها عبر ACL.

### 12.4 التحقق الفعلي لهذا التصحيح

- ‏`cargo fmt --all -- --check` ناجح · `cargo clippy --workspace --all-targets -- -D warnings` ناجح (0) ·
  `cargo test --workspace` (debug) و`--release` ناجحان: **323 اختبارًا** بصيغة cargo (140 guard-service + 55 launcher-ui + الباقي)، صفر فشل ·
  `tools/check-line-limits.ps1` ناجح (بعد استخراج حلقة تطبيق خطة الجلسة إلى `session_apply.rs` — إصلاح تجاوز 299 سطرًا كان في `engine/session.rs` عند 309) ·
  `node --check` على 15 ملف JS ناجح · بصمات CSP في `tauri.conf.json` مطابقة لسكريبت/ستايل ‏`hero.html` الحاليين (sha256 مُعاد حسابها) ·
  `gen/schemas/acl-manifests.json` يحتوي `__app-acl__` و`capabilities.json` يحمل 50 إذنًا بلا `core:default`.
- **حدود صريحة:** الاختبارات تثبت حلّ ACL عبر كود Tauri نفسه (`Resolved::resolve`) وتطابق الإعدادات، لكنها لا تشغّل WebView2 حيًا (لا بيئة GUI في هذه الجلسة) — يُنصح بتجربة إطلاق لعبة Steam ويدوية فعليًا على VM، وبتجربة استدعاء `__TAURI_INTERNALS__.invoke('plugin:core|…')` من devtools للتأكد من رسالة الرفض. لم تُشغَّل أي لعبة حقيقية أثناء الاختبارات (ملفات exe فارغة مؤقتة فقط).

---

## 13. تحقق إضافة محرك مسارات الشبكة (Network Path) — 2026-12-19

> النطاق: فرع `feature/user-mode-network-path-engine` (الأساس `cdb9144`)؛ لم يُمس `main` ولا PRات #4/#5/#6. مراجعة قراءة + بوابات آلية؛ لا تشغيل حي مرتفع الصلاحية.

### 13.1 النتيجة

- لا عيب أمني مؤكد في النطاق الجديد بعد 5 دورات مراجعة/إصلاح.
- 13 أمر Tauri جديدة متزامنة حرفيًا بين `main.rs` و`command_manifest.rs` و`capabilities/default.json` و`hero_adapter.js` (اختبار `command_manifest_tests` يحرس التطابق).
- العلم `network_path_engine` opt-in افتراضيًا `false`؛ يقيّد حفظ الملف/السر وتطبيق المسار وبدء المحاكي، بينما تبقى الحالة/التشخيص/المحوّلات/إيقاف المحاكي/استرجاع المسارات غير مقيّدة.
- لا التقاط حزم أو اعتراض أو WinDivert/Wintun/TAP/Npcap/WFP/تعريفات/حقن/Hooking؛ الـ relay على loopback فقط؛ النظير البعيد المخصص يُرفض بـ `RemoteModeDisabled`؛ FEC معطّل.
- المسار: مضيف فقط `/32` أو `/128`؛ المعاينة قراءة فقط؛ التطبيق يتطلب رمز تأكيد غير منتهٍ + elevation + كتابة journal بـ fsync قبل `CreateIpForwardEntry2`؛ الاسترجاع يحذف فقط صفًا مطابقًا تمامًا `MIB_IPPROTO_NETMGMT` + `NlroManual`، و`RouteNotFound` يمسح سجل الغائب وأي خطأ آخر يُبقيه.
- أسرار SOCKS5 في `network_path_secrets.json` فقط بصيغة DPAPI `dpapi:v1:`؛ لا تُسجل ولا تعاد في التشخيص.

### 13.2 ملاحظات مُصلحة أثناء المراجعة

- إضافة `is_empty()` لـ `ReplaySessions` و`ProbeBook` (Clippy `len_without_is_empty`).
- تسمية `SequenceManager::next_sequence` بدل `next` وتحديث مواضع الاستدعاء.
- تبسيط فحص `Option` في محاكي النظير بـ `?`.
- إصلاح مخزن/journal المعيار داخل `examples/benchmarks.rs` ليثبت بين العمليات (عيب في المعيار فقط؛ المنتج يستخدم `FileJournalStore` مع fsync).
- منع إعادة إنشاء عناصر تحكم لوحة Network عند التحديث (`netpathControls`) حتى لا يُفقد إدخال المستخدم قيد التعديل.

### 13.3 البوابات المنفذة (2026-12-19)

| البوابة | النتيجة |
|---|---|
| `cargo fmt --all -- --check` | ناجح (0) |
| `cargo clippy --workspace --all-targets -- -D warnings` | ناجح (0 تحذيرات) |
| `cargo test --workspace --release` | ناجح: **486 اختبارًا، 0 فشل** |
| اختبارات `radial-network-path` | 56 وحدة + 2 تكامل = 58 ناجحة |
| `node --test tools/test-*.mjs` | 15 ملفًا ناجحًا (منها 4 عقود جديدة للوحة Network) |
| `tools/check-line-limits.ps1` | ناجح (كل ملفات Rust/JS ≤ 299 سطرًا) |
| `cargo audit` | 0 ثغرة؛ تحذير `chrono` غير المصان (لا ترقية إصلاحية) |
| `cargo deny check` | advisories/bans/licenses/sources ناجحة (تحذير ازدواج `zerocopy` فقط) |
| `build.ps1` | بناء release + `dist\stage\` و`dist\Setup.exe` (8.15 MiB) |

### 13.4 قياسات (release، loopback/قراءة فقط)

`cargo run -p radial-network-path --release --example benchmarks` على AMD Ryzen 5 7535HS / Windows 11 10.0.26300 / rustc 1.100.0:

- ختم 1200 بايت: متوسط 6.79 µs/عملية · p95 8.3 · p99 9.7 (20,000)
- فتح 1200 بايت: متوسط 6.56 µs/عملية · p95 7.6 · p99 8.8 (20,000)
- نافذة replay: متوسط 0.0271 µs/عملية (200 دفعة × 1000)
- محاكاة single-best / duplication / adaptive: 113.95 / 129.45 / 107.71 µs/سيناريو (120 لكل منها، حتمية)
- relay مباشر loopback RTT (256 بايت): متوسط 3095.75 µs · p95 3234.2 (300) — يهيمن عليه tick العامل 1ms وليس قياس إنترنت
- معاينة/تطبيق/استرجاع مسار في الذاكرة: 2.72 µs/دورة (2,000)
- تعداد المحوّلات قراءة فقط: 4233.03 µs/نداء (60؛ 8 محوّلات، 1 شبيه نفق)

التفاصيل الكاملة في `docs/NETWORK_PATH_ENGINE_REPORT.md`.

### 13.5 حدود صريحة

- لم يُشغَّل إنشاء/حذف مسار حقيقي بصلاحية مسؤول، ولا حركة لعبة/نفق حي، ولا نظير بعيد/توقيع/تشفير إنتاجي؛ يلزم موافقة منفصلة واختبار VM معزول.
- لا يوجد محرر كامل للملفات/الأسرار في الواجهة؛ الأوامر المخزنة موجودة للاختبار أو أداة خارجية.
- لا ادعاء تحسين زمن إنترنت أو توافق مكافح غش أو التقاط شفاف.

---

## 14. تبسيط تجربة «Lower the Ping!» (2026-12-19)

> النطاق: فرع `feature/user-mode-network-path-engine`؛ لم يُمس `main` أو PRات أخرى. لا تشغيل حي مرتفع الصلاحية ولا لعبة حقيقية ولا مقارنة إنترنت.

### 14.1 ما تم تنفيذه

- **مفتاح واحد في العرض الرئيسي:** `#lowerPingRow` / `#lowerPingToggle` في Launcher (`role="switch"`، `aria-checked`، Enter/Space أصلي، تركيز مرئي، أصوات `toggle_on`/`toggle_off` وخطأ) مع نص ظاهر صادق: «ميزة تجريبية؛ تشغّل حاليًا محاكاة وتشخيصًا محليين آمنين فقط؛ لا تمرّر حركة اللعبة ولا تضمن خفض ping». حالات OFF/ON/degraded تصف السلوك الفعلي؛ لا ادعاء تحسين ping مُثبت.
- **Advanced مطوي افتراضيًا:** لوحات Guard وNetwork Path والخيارات التقنية (`network_path_engine`، إشعارات Game Guard) داخل `#advancedOverlay` (`role="dialog"`، Escape/فخ تركيز/إرجاع تركيز). التطبيق يعمل دون فتحه، وأزرار الاستعادة (`Stop simulation`، `Restore all owned routes`، `Stop Guard`) غير مقيّدة. إعدادات Settings لم تعد تعرض الخيارات التقنية لكنها تحفظ كل الإعدادات/الأعلام.
- **استمرارية الإعدادات:** `LowerPingEnabled` (bool، افتراضي `false`) في `settings.json` عبر `read_bool`/`update_json_object`؛ الملفات القديمة/المفقودة تقرأ false، المفاتيح المجهولة و`GameGuardEnabled` تُحفظ، والملفات التالفة تُرفض كما هي؛ IPC/UI `lowerPingEnabled`. الكتابات صارت محدودة الحقول (`settings_fields.rs`: `save_fields`/`save_fields_to` تُدرج الحقول المسمّاة فقط ثم تعيد التحميل والتحقق) وكل عملية متعاونة تقرأ أو تكتب `settings.json`/`features.json` (في العملية أو في عمليات نظام منفصلة) تأخذ `settings_tx::lock_settings_transaction()`: قفل Windows المسمّى `Local\RadialLauncher.SettingsTx.<sha256(المجلد القانوني بأحرف صغيرة)>` (`CreateMutexW` + `WaitForSingleObject` بمهلة 10 ثوانٍ؛ يُقبل `WAIT_ABANDONED`؛ تحرير RAII عبر `ReleaseMutex`/`CloseHandle`؛ نظام التشغيل يحرره عند موت العملية فلا ملف قفل قديم) ثم قفل العملية الداخلي `SETTINGS_TRANSACTION_LOCK`؛ ترتيب الأقفال: القفل عبر العمليات → قفل المعاملة داخل العملية → قفل إعداد الوسائط (بيانات الاعتماد فقط) → قفل `json_store` للمسار → قفل `{path}.lock` الجانبي، دون عكس؛ المسارات المكافئة تشترك بالقفل والمجلدات المستقلة معزولة. الواجهة ترسل `changed: [fields]` وتدمج الحقول المُعادة فقط بدل نشر كائن كامل من لقطة قديمة.
- **سلوك المفتاح (معاملة آمنة):** ON وOFF يمرّان عبر أمر خلفي واحد `set_lower_ping_enabled` (`lower_ping_commands.rs`، مربوط في `main.rs` و`command_manifest.rs` و`capabilities/default.json` و`ui/hero_adapter.js`). ON يقرأ الحالة الموثوقة، يحفظ فقط `LowerPingEnabled=true` ويتحقق، ثم يحفظ فقط `network_path_engine=true` مع الحفاظ على بقية الإعدادات/الأعلام/المفاتيح المجهولة ويتحقق؛ إذا فشل الحفظ الثاني يُعاد فقط `LowerPingEnabled` لقيمته السابقة ويُتحقق منها، مع تمييز فشل التراجع عن الفشل الأصلي؛ وإذا فشل الحفظ الأول فشلًا غامضًا (طُبّق ثم أُعيد خطأ) تُقرأ الحالة الموثوقة ويُعاد فقط ذلك الحقل إذا تغيّر. OFF يحفظ فقط `false` ويتحقق ثم يوقف المحاكاة عبر مساعد الإيقاف المتزامن غير المقيّد؛ لا يغيّر بقية الأعلام/Guard/المسارات. الواجهة لا تحدّث الحالة المعروضة إلا بعد تأكيد الخلفية، وتعيد قراءة الحالة الموثوقة بعد أي فشل، وتُظهر حالة degraded/غير متسقة عند فشل التراجع/الاسترداد. لا يستدعي المفتاح أي أوامر مسارات/ملفات تعريف/أسرار/Guard أو رفع صلاحية. الضمان عبر الملفين هو تعويض أفضل-جهد متسلسل عبر العمليات وليس ذرّية كاملة على القرص: انهيار بين الملفين يترك حالة degraded قابلة للاكتشاف (ON لا يُعرض إلا إذا كان العلمان مفعّلين) ويستعيدها OFF ثم ON (أو ON لاحق يكمل الحقلين تحت القفل) دون فقد بيانات؛ المحررات الخارجية غير المتعاونة لا تأخذ القفل المسمّى لكن كل قراءة-تعديل-كتابة لكل ملف ما زالت تحت قفل `json_store` الجانبي. قفل النسخة الواحدة للواجهة (`Local\RadialLauncherUiMutex`) لا يُعتمد عليه للأمان لأنه مشروط بعلم ميزة وغير مرتبط بمجلد البيانات ولا يغطي أعلام CLI المبكرة/المساعدات. اختبارات العمليات المنفصلة الحقيقية (A–I) في `lower_ping_cross_process_*` ونُفّذت على Windows.
- **مساعدات ما بعد الإطلاق (مستقلة):** `library_launch.rs` يحافظ على حل السجلات الموثوقة و`ShellExecuteW` حرفيًا، وينادي `launch_helpers::spawn_post_launch_helpers` بعد النجاح فقط. الخيط المنفصل يعود فورًا إذا كان العلمان مطفأين؛ وإلا: إرسال `Request::GameStarted` **فقط عند `game_guard_enabled`** (مرة واحدة، الملف الشخصي من `load_guard_profile_sync()`، basename `.exe` أو تخطٍ عند الفراغ) — `lower_ping_enabled` لا يفعّل Guard أبدًا؛ وبشكل مستقل، محاكاة loopback حتمية بمعاملات ثابتة (seed `1`، `SingleBest`) عند `lower_ping_enabled` مع بوابة `network_path_engine` عبر `start_reference_simulation_sync`. فشل أحدهما لا يمنع الآخر؛ الأخطاء تُسجّل بـ `eprintln!` غير سري ولا تفشل/تحجب الإطلاق؛ لا مسارات/ملفات تعريف/أسرار/محوّلات/شبكة نظام/حالة Guard تتغير؛ لا Hook لخروج اللعبة فتبقى المحاكاة حتى الإيقاف أو إعادة التشغيل.
- **حدود صريحة محفوظة:** لا WinDivert/Wintun/TAP/Npcap/WFP/تعريفات/حقن/Hooking/اعتراض؛ relay على loopback فقط؛ النظير البعيد المخصص `RemoteModeDisabled`؛ FEC معطّل؛ تطبيق مسار المضيف `/32`/`/128` يتطلب رمز معاينة غير منتهٍ + elevation + journal بـ fsync قبل `CreateIpForwardEntry2`؛ الاسترجاع صريح ومطابقة تامة؛ لا DNS/جدار ناري/مسار افتراضي/محوّل/بروكسي نظام؛ لا ادعاء تحسين ping مضمون، والمحاكاة المحلية ليست تمريرًا لحركة اللعبة.

### 14.2 البوابات (2026-12-19)

| البوابة | النتيجة |
|---|---|
| `cargo fmt --all -- --check` | ناجح (exit 0) |
| `cargo clippy --workspace --all-targets -- -D warnings` | ناجح (exit 0، 0 تحذيرات) |
| `cargo test --workspace --release` | ناجح: **535 اختبارًا، 0 فشل، 0 متجاهل** (منها جدول حقيقة مساعدات ما بعد الإطلاق، اختبارات معاملة Lower the Ping! بحقن الأخطاء/التراجع/إعادة التشغيل/الملفات التالفة، 10 اختبارات خيوط حتمية، و10 اختبارات عبر عمليات OS منفصلة: A–I + مدخل عامل الطفل؛ انظر 14.5) |
| `node --test tools/test-*.mjs` | 16 ملفًا / 110 اختبارات ناجحة (منها `test-lower-ping.mjs`) |
| `tools/check-line-limits.ps1` | ناجح (كل ملفات Rust/JS غير المستوردة ≤ 299 سطرًا) |
| `tools/gen-codemap.ps1` | ناجح (إعادة توليد `docs/CODEMAP.md`) |
| `git diff --check` | ناجح (exit 0) |
| `cargo audit` | 0 ثغرات؛ تحذير `chrono` غير المصان المسموح فقط (exit 0) — آخر تشغيل في جولة التثبيت السابقة؛ لم تُعَد في جولة القفل عبر العمليات (لا تغييرات تبعيات) |
| `cargo deny check` | advisories/bans/licenses/sources ناجحة (exit 0) — آخر تشغيل في جولة التثبيت السابقة؛ لم تُعَد في جولة القفل عبر العمليات |
| `build.ps1` | ناجح: `dist\stage\` + `dist\Setup.exe` (8.16 MB) — آخر تشغيل في جولة التثبيت السابقة؛ لم تُعَد في جولة القفل عبر العمليات |

### 14.3 غير منفذ (يتطلب موافقة منفصلة)

لم يُجرَ فحص تفاعلي فعلي لواجهة WebView2 (المفتاح/Advanced)، ولا إطلاق لعبة حقيقية لاختبار تشغيل المساعدات تلقائيًا، ولا إنشاء/حذف مسار حقيقي بصلاحية مسؤول، ولا حركة relay/SOCKS5/لعبة حية، ولا اختبار لعبة محمية بمكافح غش، ولا مقارنة زمن إنترنت. السجلات في `docs/BUILD_REPORTS/PENDING_APPROVALS.md`. في جولة التدقيق النهائية لم يُجرَ الفحص التفاعلي ولا اختبار الإطلاق المتحكم بسبب انخفاض الذاكرة الحرة (0.84 GB من 7.32 GB مع 6 عمليات msedgewebview2 قائمة) وعدم وجود علم سطر أوامر آمن/بلا واجهة لاختبار الإطلاق؛ الاختبارات الثابتة/الآلية لا تُعدّ فحصًا تفاعليًا. في جولة القفل عبر العمليات نُفّذت اختبارات عمليات OS منفصلة حقيقية A–I على Windows بنجاح (5 مرات متتالية + ضمن الجناح الكامل)، وبقي الفحص التفاعلي واختبار الإطلاق المتحكم غير منفذين لنفس أسباب الذاكرة/غياب علم آمن.

### 14.4 عيوب مؤكدة أُصلحت في جولة التثبيت (2026-12-19)

1. **Guard activation bug:** كان `launch_helpers.rs` يرسل `GameStarted` عند `lower_ping_enabled || game_guard_enabled`، فيمكن لمفتاح Lower the Ping! تفعيل دورة حياة Guard بينما Game Guard مطفأ. أُصلح ليصبح `game_guard_enabled` فقط، مع جدول حقيقة كامل واختبارات استقلالية/أخطاء متبادلة.
2. **UX غير صادق:** النصوص السابقة أوحت بتشغيل تلقائي/تسريع فعلي. أُصلحت النصوص الثابتة وحالات ON/OFF/degraded لتوضح أن التنفيذ الحالي محاكاة وتشخيص محليان فقط ولا يمرّر حركة اللعبة ولا يضمن خفض ping.
3. **معاملة غير مربوطة:** أمر `set_lower_ping_enabled` كان موجودًا لكنه غير مسجّل في `main.rs`/ACL/allowlist، والواجهة كانت تكتب `set_launcher_settings` ثم `set_features` منفصلين فقد تترك حالة متناقضة. أُضيف الربط الكامل في الطبقات الأربع واستُخدم الأمر من `lower-ping.js` مع اختبارات حقن أخطاء/تراجع/إعادة تشغيل/ملفات تالفة.

### 14.5 تدقيق التزامن النهائي (2026-12-19)

1. **قفل منفصل لكل أمر:** `set_lower_ping_enabled` كان يستخدم `TRANSACTION_LOCK` خاصًا به بينما `set_launcher_settings` و`set_features` و`set_media_credentials_sync` تستخدم أقفال `json_store` لكل ملف فقط → أُضيف قفل مشترك `settings_tx::lock_settings_transaction()` لكل الكتّاب داخل العملية مع ترتيب أقفال موثّق (معاملة الإعدادات → قفل إعداد الوسائط → قفل `json_store` للمسار → قفل `{path}.lock` الجانبي) دون عكس.
2. **كتابة كائن كامل من لقطة قديمة:** كانت الحفظ الكامل تستبدل الملف بكائن الواجهة القديم فيضيع تحديث متزامن أو يُعيد قيمة قديمة أثناء التراجع → الكتابات صارت محدودة الحقول (`settings_fields.rs`) والتراجع يعيد فقط `LowerPingEnabled`، والواجهة ترسل `changed` وتدمج الحقول المُعادة فقط.
3. **فشل الكتابة الأولى الغامض:** إن طُبّقت الكتابة ثم أُعيد خطأ تُقرأ الحالة الموثوقة ويُعاد فقط `LowerPingEnabled` إذا تغيّر، دون كتابة أي أعلام features.
4. **مسارات التصدير/الاستيراد:** `export_settings`/`import_settings` ترفضان المسارات التي تستهدف ملفات بيانات المحرك المحجوزة، ورسائل أخطاء المخزن لا تكشف مسارات أو مفاتيح.
5. **اختبارات التزامن (خيوط):** 10 اختبارات حتمية (حواجز/قنوات/مخازن محقونة، ملفات حقيقية، دورات متعددة) تغطي: ON متوازٍ مع تحديث علم/إعداد غير ذي صلة، ON/OFF متوازيان، تحديثان مستقلان، فشل كتابة features مع تعديل متزامن، فشل التراجع ثم الاسترداد، إعادة التشغيل بعد ON جزئي، قراءة/إعادة تحميل متداخلة، والحفاظ على المفاتيح المجهولة. نُفّذت 3 مرات متتالية بلا فشل.
6. **ثغرة العملية الوحيدة (قفل داخل العملية فقط):** كان `settings_tx` قفلًا داخل العملية فقط، فأمكن لعمليتين مستقلتين (أو نافذتين/أدوات) تداخل معاملة الملفين. أُضيف قفل Windows المسمّى عبر العمليات (انظر 14.1) واستُخدم في كل الكتّاب/القارّين المتعاونين مع ترتيب أقفال موثّق ومهلة 10 ثوانٍ و`WAIT_ABANDONED`؛ تحقّق الاستثمار الأولي أن قفل النسخة الواحدة `Local\RadialLauncherUiMutex` غير كافٍ (مشروط بعلم، بعد أعلام CLI المبكرة، غير مرتبط بمجلد البيانات، ولا يغطي المساعدات). أُضيفت اختبارات عمليات OS منفصلة حقيقية A–I: ON ضد OFF، ON ضد تحديث علم/إعداد غير ذي صلة، تراجع مع حقن فشل وكتابة متزامنة، 3 عمليات مستقلة، إنهاء عملية مالكة للقفل (`WAIT_ABANDONED`) واسترداد حالة ON الجزئية، مهلة انتظار محدودة، مجلدات بيانات منفصلة، مسارات مكافئة، وإعادة تشغيل/استرداد. نُفّذت المجموعة 5 مرات متتالية + ضمن جناح العمل الكامل بلا فشل (535 اختبارًا، 0 فشل).







