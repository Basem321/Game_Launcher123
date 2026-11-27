# Radial Launcher + Game Guard: الخطة النهائية (Master Plan)

> **للـ AI اللي بيقرأ الملف ده:** ده المرجع الرسمي للمشروع. اقرأه كله قبل أي تنفيذ. الصاحب (Basem) بيتكلم عربي مصري مع مصطلحات تقنية بالإنجليزي. الاستخدام **شخصي** (هو وأصحابه)، مش للنشر العام.
> كل حاجة مكتوب جنبها **[VERIFY]** معناها مش متأكد منها ولازم تتجرب فعلًا قبل ما تتعامل معاها كحقيقة. ما تكتبش "خلص" غير بدليل (build + test + قياس).

---

## 1) الهدف

برنامج واحد (تثبيت واحد وواجهة واحدة) بيجمع حاجتين:

1. **Radial Launcher:** لانشر ألعاب بعجلة دائرية (Radial Wheel)، فيه discovery لـ 10 providers وmedia pipeline وMascot.
2. **Game Guard:** أثناء اللعب بيوقف أو يعمل throttle لأي حاجة بتسحب bandwidth وتعلّي الـ ping (Windows Update, Delivery Optimization, BITS, OneDrive, updaters...) من غير ما يلمس اللعبة ولا الـ anti-cheat ولا Discord، وبيرجّع كل حاجة بعد اللعب.

**الهدف الأعلى:** استهلاك رام أثناء اللعب **أقل من ~15 MB إجمالًا** (كل العمليات الدايمة)، والـ ping ينزل فعليًا (يتقاس A/B).

## 2) القرارات المحسومة

| القرار | الاختيار |
|---|---|
| اللغة | **Rust** لكل حاجة بالتدريج (اللانشر C# الحالي يفضل شغال لحد ما يتبدل) |
| الـ UI | **Tauri 2** (WebView2)، بنعيد استخدام `hero.html` والـ Mascot (Three.js) بدل إعادة كتابتهم |
| الجمهور | شخصي، يعني من غير installer موقّع ولا proxy للمفاتيح. `install.ps1` كفاية |
| أولوية الرام | الواجهة بتقفل بالكامل أول ما اللعبة تبدأ. اللي بيفضل شغال بس `guard-service` + `agent` |
| الصلاحيات | الـ UI والـ agent **non-admin**. الـ service فقط هي SYSTEM |
| Kernel drivers / WinDivert | **خارج الخطة الافتراضية** (خطر مع Vanguard/EAC). opt-in بعدين وبعد اختبار |
| المفاتيح (IGDB/SGDB) | تفضل في الكود في `Secrets.rs` خارج Git. القديمة اعتبرها متسرّبة (ولّد جديدة). **ما تكتبهاش في أي برومبت أو تقرير أو commit** |

## 3) العمليات (Process Model)

| Process | بتشتغل إمتى | وظيفتها | رام مستهدف |
|---|---|---|---|
| `guard-service` | دايمًا، SYSTEM، delayed-auto start | تنفيذ الإيقاف/الإرجاع، journal، ETW، QoS | 2–6 MB |
| `agent` | دايمًا، user session | tray + hotkey عام + اكتشاف + تشغيل الـ UI عند الطلب | 3–6 MB |
| `launcher-ui` (Tauri) | بس وهو مفتوح | العجلة + Hero + Mascot | 80–250 MB وبتتحرر لما يتقفل |

```
┌─────────────────────┐   spawn/exit    ┌──────────────────────────┐
│ launcher-ui (Tauri) │◄───────────────►│ agent (tray, hotkey)     │
│ non-admin, on demand│                 │ non-admin, always on     │
└─────────────────────┘                 └────────────┬─────────────┘
                                                     │ Named Pipe (JSON)
                                                     ▼
                                        ┌──────────────────────────┐
                                        │ guard-service (SYSTEM)   │
                                        │ catalog + deny list +    │
                                        │ journal + actuators + ETW│
                                        └──────────────────────────┘
```

**قاعدة التصميم:** الـ UI ما بيكلمش الـ service مباشرة. بيكلم الـ agent، والـ agent هو الوحيد اللي عنده pipe client. وبكده سطح الهجوم على الـ service أصغر.

## 4) هيكل الـ Workspace

```
radial/
├─ Cargo.toml                 # workspace
├─ AGENTS.md                  # قواعد للـ AI (تحدّث)
├─ docs/
│  ├─ ARCHITECTURE.md
│  ├─ CODEMAP.md              # مولّد بـ tools/gen-codemap
│  ├─ GUARD_DESIGN.md
│  └─ SPIKE_REPORTS/
├─ crates/
│  ├─ core/            # منطق نقي بدون Windows: models, naming, parsing, wheel,
│  │                   # SpinSequence, guard policy, protected list, scoring
│  ├─ discovery/       # الـ 10 providers + dedup
│  ├─ media/           # resolver + sources + success/failure caches
│  ├─ ipc/             # types البروتوكول المشتركة (serde)
│  ├─ guard-service/   # Windows service + actuators + journal + ETW
│  ├─ agent/           # tray + hotkey + detector + supervisor
│  └─ launcher-ui/     # Tauri 2 (src-tauri + assets/web)
├─ assets/web/         # hero.html, hls.min.js, mascot/ (محلي، من غير CDN)
├─ tests/fixtures/     # JSON مشترك بين C# وRust للمقارنة
├─ tools/
└─ installer/install.ps1, uninstall.ps1
```

**قواعد الكود:** ملف أقل من ~300 سطر. `core` ما يعتمدش على Windows ولا على أي UI. الـ actuators (خدمات/registry/QoS) في `guard-service` بس. لا frameworks تقيلة. لا مسارات شخصية ولا أسماء ألعاب hardcoded.

**ملفات المستخدم:** schema ملفات `%APPDATA%\RadialLauncher` **ما يتغيرش** (عشان نقدر نرجع للـ C# في أي لحظة). ملفات الـ Guard الجديدة (`guard.json`) إضافة فقط.

## 5) Tech Stack

| المجال | Crate | ملاحظة |
|---|---|---|
| Win32 / Registry / Firewall COM / XInput | `windows` | |
| Windows Service | `windows-service` | بدون tokio في الـ service |
| ETW | `ferrisetw` | [VERIFY] الصيانة والإصدار الحالي |
| IPC | Named Pipe عبر `windows` + `serde_json` | framing بطول 4-byte |
| HTTP | `ureq` | blocking، أخف من reqwest |
| Config | `serde`, `serde_json` | JSON لتوافق باقي ملفات الإعدادات (بدون toml) |
| Tray / Hotkey | `tray-icon`, `global-hotkey` | |
| الصوت | `rodio` أو `kira` | بدل NAudio، من الـ UI process مش من الـ WebView |
| UI | `tauri` v2 | WebView2 |
| الاختبار | `cargo test`, fixtures مشتركة | |

Release profile لكل الـ crates الصغيرة (service, agent): `opt-level="s"`, `lto=true`, `codegen-units=1`, `panic="abort"`, `strip=true`.
تأكد من إصدارات الـ crates وتراخيصها وقت التنفيذ (ابحث، ما تفترضش).

## 6) تصميم الـ Guard

### 6.1 الاكتشاف (Detector في الـ agent)

بالترتيب من الأدق للأضعف:

1. **اللانشر بيبلّغ** `GameStarted{pid, exe}`. الأدق (هو اللي شغّل اللعبة).
2. **ألعاب مفتوحة من برا اللانشر:** نجمع إشارات ونحط درجة:

| الإشارة | الوزن |
|---|---|
| الـ exe في قايمة الألعاب المكتشفة (من `discovery`) | +3 |
| anti-cheat process ظهر (قايمة في `ProtectedList`) | +3 |
| fullscreen عبر `SHQueryUserNotificationState == QUNS_RUNNING_D3D_FULL_SCREEN` | +2 |
| الـ process محمّلة `d3d11/d3d12/vulkan-1` | +1 |
| GPU usage ثابت وعالي [VERIFY] | +1 |
| المستخدم أضاف الـ exe يدويًا | +5 |

التفعيل بدرجة **≥ 4** (يعني إشارتين مختلفتين على الأقل، فالفيديو في المتصفح ما يفعّلش الـ Guard).
3. **Debounce:** تأخير 5–10 ثواني قبل التفعيل، و30 ثانية بعد قفل اللعبة قبل الرجوع (لو Alt+F4 وفتح تاني).
4. اكتشاف الـ process بـ ETW process-start أو WMI event، **من غير polling**.

### 6.2 الكتالوج (الأهداف المسموح بيها فقط)

**المبدأ: allowlist للأهداف، مش "قفل كل حاجة ما عدا المحمي".** أي حاجة برا الكتالوج مستحيل الـ service تلمسها.

يتخزن في `%ProgramData%\RadialGuard\catalog.json` بصلاحيات **كتابة لـ Administrators/SYSTEM بس** (المستخدم العادي ما يقدرش يعدّله).

| النوع | الأهداف | الإجراء |
|---|---|---|
| خدمات | `DoSvc`, `BITS`, `wuauserv`, `UsoSvc`, `InstallService` | start=disabled مؤقتًا + stop، والرجوع للنوع الأصلي (auto / delayed-auto / demand) |
| سياسة DO | `DODownloadMode=0`, `DOMaxUploadBandwidth` | registry policy، وبترجع للقيمة الأصلية أو تتمسح لو ما كانتش موجودة [VERIFY] |
| تطبيقات خلفية | OneDrive, Dropbox, Google Drive, updaters (Edge/Google/Adobe...) | `NtSuspendProcess` (مش kill)، ويتكمل بعد اللعب |
| Launchers | Steam, Epic, EA, Ubisoft, Battle.net, Riot Client | **throttle فقط**، ما يتعلقوش ولا يتقفلوا (اللعبة ممكن تحتاجهم) |
| أي process تانية | بتظهر في telemetry كمستهلك كبير | throttle فقط وبموافقة المستخدم المسبقة (dry-run + whitelist شخصية) |

الـ throttle: **NetQoS `ActiveStore` عبر WMI** (اتثبّت في M0، راجع القسم 11). سياسة الـ registry/GPO **ما اشتغلتش** على Windows 11 Home.

### 6.3 Deny List (hardcoded في `core/guard/protected.rs`، مش config)

- **Anti-cheat:** `EasyAntiCheat*`, `EasyAntiCheat_EOS*`, `BEService`, `BEDaisy`, `vgc`, `vgk`, `FACEIT*`, `faceitservice`, `EAAntiCheat*`, `GameGuard`, `npggsvc*`, `XIGNCODE*`, `Javelin*`, `ESEA*`, `Ricochet*` (راجع القايمة وكمّلها بالبحث).
- اللعبة نفسها **وشجرة الـ child processes بتاعتها** (بنتتبع parent/child).
- Discord وأي voice chat، وVPN وبرامج الـ ping boosters.
- عمليات النظام الحرجة (`csrss`, `lsass`, `wininit`, `services`, `svchost` ما عدا الخدمات اللي بالاسم في الكتالوج...).
- أي خدمة شغالة ليها dependents نشطين (نلغي إيقافها).
- أي exe جوا فولدر لعبة معروف أو فولدر anti-cheat.
- **الـ service ما تفتحش handle على process اللعبة نهائيًا، ولا injection، ولا hook، ولا driver.**
- أي تعارض بين الكتالوج والـ Deny List: **الـ Deny List بتكسب دايمًا**.

### 6.4 State Journal (أهم جزء للأمان)

مسار: `%ProgramData%\RadialGuard\journal.json`. بيتكتب **قبل** أي تعديل مع `fsync`. مثال:

```json
{
  "schema": 1,
  "session_id": "uuid",
  "started_utc": "2026-11-27T20:10:00Z",
  "game": { "pid": 4120, "exe": "game.exe" },
  "changes": [
    { "type": "service", "name": "DoSvc", "original_start": "demand", "was_running": true },
    { "type": "registry", "key": "HKLM\\...\\DeliveryOptimization", "value": "DODownloadMode", "original": null },
    { "type": "process_suspended", "pid": 5100, "exe": "OneDrive.exe", "start_time": "..." },
    { "type": "qos_policy", "name": "RG_Throttle_Steam" }
  ]
}
```

**الرجوع (rollback) يحصل في أي من:** خروج اللعبة (+30s)، الـ service بدأت ولقت journal مفتوح، الـ agent انقطع ومفيش لعبة شغالة، أمر `off` يدوي، shutdown. عند استئناف process: نتأكد إن الـ pid لسه نفس الـ process (باستخدام start_time) قبل الـ resume.
**Recovery:** الـ service مسجلة بـ failure actions (restart) عشان لو ماتت ترجع وتنظّف.

### 6.5 بروتوكول الـ IPC (`crates/ipc`)

Named Pipe: `\\.\pipe\RadialGuard`. Framing: 4 bytes length (u32 LE) + JSON UTF-8. حد أقصى للرسالة 64 KB.

**الأمان:**
- الـ pipe DACL: SYSTEM + Administrators + المستخدم المثبّت (SID بيتسجل وقت `install.ps1`) فقط. [VERIFY]
- الـ service بتتحقق من هوية العميل (`GetNamedPipeClientProcessId` + مسار الـ exe جوا فولدر التثبيت) قبل ما تنفذ.
- **العميل ما يبعتش أبدًا اسم خدمة ولا مسار ولا أمر**. بس `profile_id` و`pid` و`exe` للعبة. الـ service بتقرر الباقي من الكتالوج بتاعها. ده بيمنع تحويل الـ pipe لأداة privilege escalation.

رسائل (client → service):

```json
{ "v":1, "type":"GameStarted", "pid":4120, "exe":"game.exe", "profile":"balanced" }
{ "v":1, "type":"GameStopped", "pid":4120 }
{ "v":1, "type":"Off" }
{ "v":1, "type":"Status" }
{ "v":1, "type":"DryRun", "profile":"balanced" }
{ "v":1, "type":"AddUserProtected", "exe":"mytool.exe" }
{ "v":1, "type":"AddUserThrottle", "exe":"foo.exe", "kbps":256 }
```
ردود/أحداث (service → client): `Ack`, `Status{active, changes[], rollback_pending}`, `DryRunReport{would_touch[]}`, `Error{code,msg}`, `Metrics{per_process_bps[], ping_ms}`.

قواعد: `AddUserProtected` مسموح دايمًا (بيزوّد حماية). `AddUserThrottle` للعمليات فقط (throttle مش suspend ولا قفل)، ولا يقبل أي حاجة في الـ Deny List.

### 6.6 Telemetry

- **ETW** (`Microsoft-Windows-Kernel-Network`, GUID `{7DD42A49-5329-4832-8DFD-43D979153A88}` [VERIFY]) لاستهلاك النت per-process، وغالبًا محتاج صلاحيات عالية فمكانه الـ service.
- **Ping monitor:** ICMP كل ثانية لـ IP ثابت (راوتر/DNS) وسيرفر اللعبة لو معروف.
- **Bufferbloat test:** تحميل + ping في نفس الوقت، ويقول للمستخدم هل المشكلة من الجهاز ولا من الراوتر (ينصح بـ SQM/QoS على الراوتر).
- **اقتراحات:** لو الـ ping ارتفع وفي process سحبت نت في نفس الوقت، يقترح إضافتها للـ throttle.

### 6.7 Profiles (`guard.json` في `%APPDATA%\RadialLauncher`، للمستخدم)

```json
{
  "profiles": {
    "balanced": {
      "services": ["DoSvc", "BITS", "UsoSvc", "wuauserv"],
      "suspend_apps": ["OneDrive.exe", "Dropbox.exe"],
      "throttle_apps": [{ "exe": "steamwebhelper.exe", "kbps": 256 }],
      "restore_delay_s": 30,
      "detect_delay_s": 8
    },
    "aggressive": {
      "inherits": "balanced",
      "services": ["DoSvc", "BITS", "UsoSvc", "wuauserv", "InstallService"]
    }
  }
}
```
ملاحظة: ملف المستخدم ده **ممكن يختار** من الكتالوج فقط. أي اسم برا الكتالوج بيتتجاهل بتحذير.

## 7) الـ UI (Tauri 2)

- بيعيد استخدام `assets/web/hero.html` و`hls.min.js` والـ Mascot (Three.js 0.186.1 محلي).
- **عقد الرسائل بين الـ UI وhero.html ما يتغيرش.** بنضيف adapter رفيع في الـ JS يحوّل Tauri IPC لنفس شكل الرسائل القديم.
- العجلة (Radial Wheel) والـ discovery والـ media بيشتغلوا في Rust backend عبر `core/discovery/media` crates.
- **الـ Mascot على Tauri:** الـ overlay الشفاف فوق العجلة لازم يتجرب فعليًا (نافذة شفافة منفصلة أو canvas في نفس الصفحة) [VERIFY]. الـ Spin **ما يتأخرش أبدًا**: لو الـ mascot مش جاهز يلف عادي (NullMascotStage).
- الرام: مقبول يوصل لـ 250 MB وقت الواجهة المفتوحة، وبيتحرر بالكامل عند قفل الـ UI.
- الـ Mascot polish (crossfade، موقع الخطوات، hit-stop، timeline في character.json، تقسيم الملف) **مؤجل لـ M6**، وبعد ما الـ Guard يستقر.

## 7.5) مواصفات التصميم البصري (UI Design Spec)

> **المصدر:** screenshot للـ UI الحالي للبرنامج (القسم 7.5.0) + اللون `#A855F7` المحدد من Basem. الجداول في الأقسام (ب) لـ (و) تحت كانت **اقتراحات (PROPOSAL)** اتكتبت قبل ما الـ screenshot يتشاف. **لو أي قيمة فيها اتعارضت مع 7.5.0، يبقى 7.5.0 هو اللي يكسب.** والمصدر النهائي لكل قيمة هو الكود الحالي (UITheme.cs فيه مقاسات وإعدادات العجلة بس، والألوان لازم الـ agent يدوّر عليها بنفسه، مثلًا hex أو Color literals، ما يفترضش مكانها)، مش تقدير العين.

### 7.5.0) الحالة الحالية المرصودة (من screenshot حقيقي للبرنامج)

> **تنبيه:** الألوان دي **تقدير بالعين** من صورة (مش مقاسة بـ color picker). الـ agent ما يخترعش قيم: يستخرج القيم الفعلية من الكود الحالي (يدوّر على مكان الألوان الفعلي) ويولّد منها `assets/web/theme.css`، ويستخدم الجدول ده كمرجع للمقارنة فقط.

**اللي ظاهر في الشاشة:**
- خلفية fullscreen للعبة المحددة (Muck في الصورة)، من غير blur، مع تعتيم متدرّج أثقل على الحافة اليسرى والسفلية وأخف ناحية اليمين.
- عجلة **8 شرائح**، حجمها تقريبًا 660px على شاشة 1920x1080 (تقدير)، موضعها يسار-وسط.
- **الشريحة العادية:** أزرق-رمادي غامق جدًا (مش بنفسجي)، وأيقونة اللعبة في النص بحوالي 70px، وفواصل رمادية-بنفسجية خفيفة بين الشرائح.
- **الشريحة المحددة:** بتتملي بلقطة من اللعبة نفسها + لوجو اللعبة (من SteamGridDB) فوقها.
- **المركز:** قرص داكن جدًا بحلقة معدنية دافئة (برونزي/رمادي)، وفيه **نجمة رباعية كريمية/ذهبية فاتحة، مش بنفسجية** (ده بيصحّح وصف قديم قال إنها بنفسجية).
- حلقة خارجية رفيعة رمادية-زرقاء حوالين العجلة.
- نقطتا الصفحات تحتها: النشطة بنفسجية، والتانية رمادية.
- سطر تلميح صغير: `Tab = collections · Scroll = pages · S = spin · Right-click = pin · Esc`.
- زر **Surprise Me:** pill بخلفية بنفسجية داكنة جدًا وحدود بنفسجية وأيقونة نرد ونص أبيض.
- زر إغلاق دايري أعلى اليمين (نفس لون الشرائح + حدود رفيعة + X أبيض).
- **كارت Hero (الشارة / العنوان Serif / الـ trailer / الوصف) مش ظاهر في الـ screenshot ده.** ما نعدّلش تصميمه ولا نفترض شكله لحد ما نعرف إمتى بيظهر.

**قيم مرصودة (تقدير، للمقارنة فقط):**

| Token | القيمة التقريبية | الاستخدام |
|---|---|---|
| `--wheel-slice` | `#1A2234` | شريحة عادية |
| `--wheel-ring` | `#3B4560` | الحلقة الخارجية والفواصل |
| `--wheel-hub` | `#0D0A1E` | قرص المركز |
| `--wheel-hub-rim` | `#6E5A62` | حلقة المركز المعدنية |
| `--star` | `#E8D9C5` | النجمة الرباعية |
| `--accent` | `#A855F7` | النقطة النشطة وحدود Surprise Me (محدد من Basem) |
| `--btn-fill` | `#1E1033` | خلفية Surprise Me |
| `--text-hint` | `rgba(220,224,235,.8)` | نص التلميح |
| `--close-fill` | `#1A2234` | زر الإغلاق |

**الاستنتاج للتصميم:** الهوية الحالية = **أزرق ليلي غامق للعجلة + بنفسجي كـ accent فقط (زر، نقاط) + نجمة كريمية**. القيم `--surface` و`--bg` و`--border` في الجدول القديم (ب) كانت بنفسجية، فتتغير لتماشي الأزرق الليلي ده. أي شاشة Guard جديدة تتبع نفس الهوية.

**مكان الـ Guard في الشاشة دي:**
- **شريحة الحالة:** pill صغيرة (نقطة + كلمة Guard) جنب زر الإغلاق أعلى اليمين، بنفس لون الشرائح والحدود. أخضر = جاهز، كهرماني = مشكلة، رمادي = مقفول.
- **تبويب Guard في Settings:** الشاشة دي مفيهاش مدخل Settings ظاهر. الـ agent يشوف الكود الحالي ويعرف Settings بتتفتح منين، ولا يفترض.

### أ) مبدأ التصميم
داكن سينمائي، نيون بنفسجي، وخلفية fullscreen للعبة المحددة (**بدون blur**) مع overlay تدرّج داكن عشان النص يتقري. العجلة يسار، كارت Hero يمين.

### ب) Design Tokens (CSS variables في `assets/web/theme.css`، كلها قابلة للاستبدال بثيمات JSON)

| Token | القيمة | الاستخدام | الحالة |
|---|---|---|---|
| `--accent` | `#A855F7` | العناصر النشطة، الـ glow، المركز | **من المرجع** |
| `--accent-soft` | `#C084FC` | hover، أيقونات ثانوية | PROPOSAL |
| `--accent-glow` | `rgba(168,85,247,.45)` | box-shadow/drop-shadow للنيون | PROPOSAL |
| `--bg` | `#0B0714` | أعمق خلفية (تحت صورة اللعبة) | PROPOSAL |
| `--surface` | `#140E22` | الكروت والـ panels | PROPOSAL |
| `--surface-2` | `#1C1430` | عناصر مرفوعة، inputs | PROPOSAL |
| `--border` | `rgba(168,85,247,.25)` | حدود الكروت | PROPOSAL |
| `--text` | `#F5F3FF` | النص الأساسي | PROPOSAL |
| `--text-muted` | `#A59BBF` | النص الثانوي | PROPOSAL |
| `--success` | `#34D399` | Guard شغال/جاهز | PROPOSAL |
| `--warning` | `#FBBF24` | rollback معلّق، تحذير | PROPOSAL |
| `--danger` | `#F87171` | أخطاء | PROPOSAL |
| `--overlay` | `linear-gradient(90deg, rgba(11,7,20,.92) 0%, rgba(11,7,20,.55) 45%, rgba(11,7,20,.85) 100%)` | فوق خلفية اللعبة | PROPOSAL (يتظبط بالعين) |

**Accent لكل لعبة (الدفعة 1):** `--accent` بيتبدل بلون مستخرج من صورة اللعبة. شروط: يتأكد إن contrast النص فوقه >= 4.5:1، ولو فشل يرجع لـ `#A855F7`. الـ glow يتحسب منه تلقائيًا.

### ج) الخطوط (تتجمع محليًا، من غير CDN)
- **عنوان Hero:** خط Serif (المرجع بيقول Serif). اقتراح: `Fraunces` أو `Playfair Display` (ترخيص OFL، [VERIFY] قبل التضمين).
- **الواجهة:** Sans حديث، اقتراح `Inter` (OFL).
- Fallback: `Georgia, serif` و`system-ui, sans-serif`.

### د) العجلة (Radial Wheel)
- موضعها النص الأيسر، وكل شريحة لعبة بصورتها (أيقونة/غلاف).
- المركز: **نجمة رباعية** (لونها الحالي كريمي/ذهبي فاتح مش بنفسجي، راجع 7.5.0).
- حالات الشريحة: عادية (surface + border)، hover (تكبير 1.04 + glow)، محددة (حدود `--accent` + glow قوي + تكبير 1.08).
- الحركة: انتقال 160–220ms ease-out، والـ Spin يلف بـ easing بطيء في الآخر (النتيجة مرتبطة بـ `SpinSequence`).
- احترام `prefers-reduced-motion`: تعطيل النبض والـ glow المتحرك.

### هـ) كارت Hero (يمين، HTML/CSS جوه WebView)
ترتيب العناصر: **شارة التصنيف** (pill بحدود `--accent`) ثم **العنوان Serif كبير** ثم **مشغل الـ trailer** (حدود `--border`، زوايا 14px، تشغيل صامت تلقائي) ثم **الوصف** (`--text-muted`) ثم زر **Play** (خلفية `--accent`، نص أبيض، glow). الكارت نفسه: `--surface` بشفافية 70% مع حدود `--border` وزوايا 18px، من غير blur للخلفية.

### و) شاشات الـ Guard (ما اتصممتش قبل كده، ودي المقترحة)

**مبدأ:** مفيش UI دايم أثناء اللعب. الـ UI بيتفتح عند الطلب بس، وأثناء اللعب الوجود الوحيد هو أيقونة الـ tray.

1. **أيقونة الـ tray (agent):** رمادي = Guard متوقف، بنفسجي = شغال، كهرماني = rollback معلّق أو خطأ. القايمة: Status / On-Off / Open Launcher / Dry-run.
2. **شريحة حالة في الـ Launcher:** نقطة صغيرة (`--success` لو الـ service جاهزة، `--warning` لو في مشكلة) + نص "Guard ready".
3. **تبويب Guard في Settings** (بنفس شكل باقي الـ Settings): مفتاح التشغيل (افتراضيًا **مقفول**)، اختيار الـ profile، قايمة "اللي هيتلمس" (dry-run) بأيقونات، قايمة الحماية (read-only + زر Add protected)، وسجل آخر جلسة (إيه اتغيّر وإمتى رجع).
4. **Dry-run dialog:** أول تفعيل يعرض قايمة الخدمات والتطبيقات اللي هتتأثر + زر Confirm. بنفس تصميم الكروت.
5. **شاشة Telemetry (M3):** رسم ping (خط `--accent`) + جدول استهلاك per-process (أعمدة أفقية) + زر "Bufferbloat test" + اقتراحات قابلة للقبول/الرفض. من غير مكتبات تقيلة (SVG/canvas بسيط).

### ز) إتاحة الاستخدام
تباين النص >= 4.5:1، أحجام الأهداف القابلة للضغط >= 40px، تنقل بالكيبورد والدراع (XInput) مع حلقة focus واضحة بـ `--accent`.

### ح) طريقة الاعتماد (عشان نتفادى تخمين الألوان)
1. الـ agent يبني `preview.html` فيه كل الـ tokens والمكونات (عجلة + Hero + Guard panel) بالقيم المقترحة.
2. Basem يقارنها بـ UI UX.jpeg ويكتب التعديلات (مثلًا "البنفسجي أغمق"، "الخلفية أفتح").
3. تتثبّت القيم في `theme.css` وتتحدث الجدول ده، وبعدها بس يتبني باقي الـ UI.

## 8) مراحل التنفيذ

كل مرحلة: commit لكل خطوة، build + test بعدها، الاختبارات ما تنقصش، تقرير بيفرّق بين (اتبنى / اتجرّب فعلًا / اتفترض)، وبعدها **تقف للمراجعة**.

| # | المرحلة | معيار القبول |
|---|---|---|
| M0 | Spikes (Guard) | كل بند موثق "اتجرّب فعلًا" أو "فشل" بأرقام |
| M1 | Guard MVP (CLI) | A/B ping، ورجوع كامل بعد kill للـ service |
| M2 | Agent + Detector + ربط اللانشر C# | اللانشر يقفل الـ UI عند اللعب، والرام الإجمالي < 15 MB |
| M3 | Telemetry + bufferbloat | يحدد المتسبب الصح في سيناريو تحميل مصطنع |
| M4 | Port `core` + `discovery` لـ Rust | نفس fixtures تعدّي على C# وRust بنفس النتيجة |
| M5 | Port `media` | نفس نتايج TLauncher / Yharnam Together والكاش بنفس الصيغ |
| M6 | Tauri UI + Mascot | الـ Spin ما يتأخرش، والرام ضمن الهدف |
| M7 | باقي الميزات (الدفعة 1 و2) | كلها بمفاتيح تشغيل |

### قواعد مشتركة لكل البرومبتات (تتحط في أول كل برومبت)

```text
اقرأ AGENTS.md و docs/ARCHITECTURE.md و docs/CODEMAP.md الأول، وكمان RADIAL_GUARD_MASTER_PLAN.md.
القواعد: commit لكل خطوة. build + test بعدها. عدد الاختبارات ما ينقصش. ما يتغيرش أي سلوك موجود غير المطلوب.
ما نغيّرش schema ملفات %APPDATA%\RadialLauncher ولا عقد C# <-> hero.html.
ملف أقل من ~300 سطر. لا frameworks تقيلة. الـ UI والـ agent بدون admin.
لا مسارات شخصية ولا أسماء ألعاب hardcoded. ما تكتبش أي مفتاح API في أي ملف أو تقرير أو commit.
في التقرير فرّق بوضوح: اتبنى / اتجرّب فعلًا / اتفترض. اقف عند نقاط المراجعة.
```

---

### M0: Spikes (من غير كود إنتاج)

```text
[القواعد المشتركة]

المهمة: Spikes في مجلد spikes/ منفصل (مش في crates/). مفيش كود إنتاج.

1) windows-service: سجّل service بسيطة (delayed-auto) تقبل stop، واقفلها وارجّعها من sc.exe. قِس الرام وهي idle (Working Set و Private Bytes).
2) إيقاف وإرجاع DoSvc: اقرأ start type الأصلي (auto/delayed-auto/demand) من registry (Start + DelayedAutostart)، اضبط disabled وstop، وبعدين ارجّعه بالظبط عبر sc.exe config. اثبت إن ويندوز ما بيشغّلها تاني وهي disabled.
3) سياسة Delivery Optimization (DODownloadMode, DOMaxUploadBandwidth) بالـ registry: هل بتتطبق فورًا؟ وإزاي بتتشال؟
4) QoS throttle لـ exe معين عبر registry policy: هل بتتطبق من غير gpupdate؟ قِس بتحميل ملف كبير (قبل/بعد).
5) ETW عبر ferrisetw: اقرأ bytes per process من Microsoft-Windows-Kernel-Network. اكتب هل محتاج admin، وشغّال إزاي.
6) NtSuspendProcess / NtResumeProcess على OneDrive (لو شغال) أو process تجريبية: اتأكد من الإرجاع.
7) Named Pipe بـ DACL محدد: اتأكد إن user عادي بيتصل، وإن user تاني ما يتصلش. اتأكد من GetNamedPipeClientProcessId.
8) مع VALORANT (Vanguard) شغالة: شغّل service الـ spike (من غير أي لمس للعبة) وشوف هل Vanguard بيرفض أو يطلّع تحذير. سجّل النتيجة بصراحة.

اكتب docs/SPIKE_REPORTS/M0.md: لكل بند (اتجرّب فعلًا / فشل / اتفترض) + الأرقام الحقيقية + أي مفاجآت.
اقف بعد التقرير للمراجعة.
```

### M1: Guard MVP

```text
[القواعد المشتركة]

المهمة: crates/core/guard + crates/guard-service + crates/ipc + CLI صغير (crates/guard-cli) بالأوامر: on, off, status, dry-run.

1) core/guard (نقي، بدون Windows): CatalogEntry, Profile, Policy (يقرر المستهدفات من profile + catalog - deny list), ProtectedList (hardcoded حسب خطة 6.3), Journal types + منطق rollback.
   اختبارات: الـ Deny List بتكسب دايمًا؛ أي اسم برا الكتالوج بيتتجاهل؛ خدمة ليها dependents شغالة بتتشال من القايمة.
2) guard-service: Windows service بدون tokio. Actuators: services (بالـ start type الأصلي)، registry policy (DO)، suspend/resume للتطبيقات (مع start_time check).
3) الـ journal قبل أي تعديل مع fsync، وrollback عند start الـ service لو لقى journal مفتوح.
4) install.ps1 / uninstall.ps1 (elevated): بيسجل الخدمة (delayed-auto + failure actions)، وبيعمل %ProgramData%\RadialGuard بـ ACL (كتابة للـ admin/SYSTEM بس)، وبينسخ الـ binaries لـ Program Files.
5) IPC: Named Pipe + ACL + client verification (خطة 6.5). العميل ما يبعتش أسماء خدمات.

معيار القبول (لازم يتقاس ويتسجل):
- A/B: ping لـ IP ثابت أثناء تحميل ملف كبير + Windows Update نشط، قبل وبعد on.
- kill -9 للـ service أثناء on ثم تشغيلها: كل حاجة ترجع لحالتها الأصلية بالظبط (قارن start types).
- الرام idle للـ service مع الرقم الحقيقي.
اقف للمراجعة.
```

### M2: Agent + Detector + ربط اللانشر C#

```text
[القواعد المشتركة]

المهمة: crates/agent (tray + global hotkey + detector + pipe client + supervisor) وربطه باللانشر C# الحالي من غير كسر أي حاجة.

1) Detector حسب جدول الدرجات في الخطة 6.1 (≥ 4)، بـ ETW/WMI process-start (من غير polling)، مع debounce 8s قبل التفعيل و30s قبل الرجوع. مصدر قايمة الألعاب: ملف discovery الحالي (read-only)، من غير تغيير schema.
2) اللانشر C#: عميل pipe صغير (ملف واحد) يبعت GameStarted/GameStopped. عند GameStarted: dispose للـ WebView2 والـ Mascot والاختفاء للـ tray (أو إغلاق تام). الميزة وراها مفتاح في Settings، افتراضيها مقفول.
3) tray: ON/OFF/Status/Open Launcher. و hotkey عام لفتح اللانشر.
4) dry-run: أول مرة تفعيل، اعرض للمستخدم القايمة اللي هتتلمس.

معيار القبول:
- الرام الإجمالي (service + agent) أثناء لعبة فعلية < 15 MB (قيس Private Working Set لكل process وسجّل الأرقام).
- الاختبارات ما تنقصش، ولا سلوك قديم اتغير والمفتاح مقفول.
- تجربة VALORANT: ما يحصلش رفض أو تحذير، والـ Guard ما يفتحش handle على أي process لعبة.
اقف للمراجعة.
```

### M3: Telemetry + Bufferbloat

```text
[القواعد المشتركة]

المهمة: ETW per-process bandwidth + ping monitor + bufferbloat test + اقتراحات، وكله في guard-service مع عرض بسيط في الـ tray (قائمة نصية)، من غير UI تقيل.
1) Metrics من ETW كل ثانية (مع حد أقصى لاستهلاك CPU/رام وتسجيله).
2) Ping monitor ICMP.
3) Bufferbloat: تحميل + ping في نفس الوقت، تقرير: المشكلة من الجهاز (process معروفة) ولا من الراوتر (ارتفاع مع تحميل واحد فقط).
4) اقتراحات: لو ping ارتفع مع سحب process معينة، اقترح throttle (بموافقة المستخدم، مش تلقائي).
معيار القبول: سيناريو مصطنع (تحميل من process معروفة) يطلّع المتسبب الصح. قِس overhead الـ telemetry.
اقف للمراجعة.
```

### M4: Port `core` + `discovery` لـ Rust

```text
[القواعد المشتركة]

المهمة: نقل core (Models, Naming, Parsing, Wheel, SpinSequence) و discovery (الـ 10 providers + dedup) لـ Rust بنفس السلوك بالظبط.
1) الأول: استخرج fixtures JSON من اختبارات C# الحالية (tests/fixtures/) تغطي naming, parsing (vdf, manifests), dedup priority (Steam > Epic > GOG > Xbox > EA > Ubisoft > Battle.net > Registry > FolderScan > Manual)، و AppID 480 = غير موثوق، و emulator/crack detection.
2) انقل لـ Rust crate-by-crate، وكل crate يعدّي نفس fixtures.
3) نفس schema ملفات library.json والـ settings (الاسم الفعلي من الكود، مش من الخطة) (قراءة وكتابة متوافقة مع اللانشر C#).
معيار القبول: نفس fixtures تعدّي على C# وRust بنفس النتيجة، وعدد الاختبارات الإجمالي ما ينقصش. قارن Discovery على جهازي الحقيقي (Muck, VALORANT, Roblox, Bloodborne, Yharnam Together, TLauncher) بنفس القايمة.
اقف للمراجعة.
```

### M5: Port `media`

```text
[القواعد المشتركة]

المهمة: نقل media pipeline لـ Rust: سلسلة المصادر (Steam بدون مفتاح > Proxy اختياري > IGDB > SteamGridDB > Wikipedia > Local fallback)، NameCandidateGenerator, TitleSanity, كاش النجاح (30 يوم، <=20MB للملف) وكاش الفشل (not-found 7 أيام، شبكة/429 24 ساعة، ويتمسح عند تغيير المفاتيح/Rescan/Fix match)، IGDB: 4 طلبات/ثانية + backoff. استخدم ureq.
1) نفس صيغ الكاش على القرص (القراءة والكتابة متوافقة مع C#).
2) المفاتيح من Secrets.rs (خارج Git). لا تكتبها في أي ملف يتـ commit ولا تقرير.
3) حالات معروفة لازم تتأكد منها: TLauncher يجرّب "Minecraft" من الأقواس، و Yharnam Together يجرّب "Bloodborne".
معيار القبول: نفس النتايج على قايمة ألعابي الحقيقية، و git clone نضيف يبني ويختبر.
اقف للمراجعة.
```

### M6: Tauri UI + Mascot

```text
[القواعد المشتركة]

المهمة: launcher-ui على Tauri 2 يعيد استخدام assets/web/hero.html و hls.min.js والـ Mascot، بدون تغيير عقد الرسائل (adapter رفيع في JS).
0) التصميم: التزم بـ Section 7.5.0 في RADIAL_GUARD_MASTER_PLAN.md. استخرج الألوان والخطوط والمقاسات الفعلية من الكود الحالي (UITheme.cs مقاسات فقط، فدوّر على الألوان الفعلية)، مش من تقدير الـ screenshot وولّد منها assets/web/theme.css. بعدين ابني preview.html فيه العجلة الحالية + شريحة Guard + تبويب Guard، وقف لـ Basem يقارنها بالتطبيق الشغال قبل ما تكمّل. أي قيمة في الخطة معلّمة PROPOSAL أو "تقدير" تتجاهلها لو الكود الحالي بيقول غير كده. لا تغيّر أي سلوك موجود ولا شكل أي شاشة موجودة.
1) أول: spike صغير: نافذة Tauri شفافة للـ Mascot فوق العجلة، click-through، قياس الرام والـ FPS والإقلاع. سجّل الأرقام ولا تفترض.
2) العجلة والـ Hero و Spin ("Surprise me") شغالين. الـ Spin ما يتأخرش أبدًا: لو الـ Mascot مش جاهز، يلف عادي (NullMascotStage).
3) الـ UI يقفل بالكامل عند GameStarted ويتحرر كل الرام.
4) الـ Mascot polish (كل البنود): crossfade 0.15-0.25s بدل stopAllAction، الـ wait يفضل Idle loop، سرعة المشي من المسافة (دورات كاملة + ease)، smoothing للـ yaw، timeline في character.json بحد timeScale 0.8-1.25، hit-stop وارتداد عند الـ impact، عد فريمات صحيح بدل سقف 60 بالوقت، شيل toDataURL من حلقة الرسم، الأصوات أحداث دلالية فقط (أسماء الملفات في sounds.json)، سلسلة الغضب <= 4s، تقسيم الملف لوحدات <300 سطر، و preview.html للضبط.
معيار القبول: زيادة الرام المؤقتة للـ Mascot <~250 MiB وتتحرر بعد المشهد (قيس). الاختبارات ما تنقصش.
اقف للمراجعة.
```

### M7: باقي الميزات

```text
[القواعد المشتركة]

المهمة: الدفعة 1 والدفعة 2 من الميزات، كل واحدة بمفتاح تشغيل/إيقاف في Settings:
- Accent color لكل لعبة، وقت اللعب + آخر تشغيل، Pin + مجموعات تلقائية + ترتيب بآخر تشغيل، صور لكل الشرائح، زر Spin.
- Hotkey عام + بحث سريع، tray + single instance، شاشة ترحيب أول مرة، دعم الدراع (XInput)، ثيمات JSON، Cinematic mode، تصدير/استيراد الإعدادات.
نفّذهم واحدة واحدة مع اختبارات لكل واحدة. اقف بعد كل ميزتين للمراجعة.
```

---

## 9) الحاجات اللي لازم تتأكد منها (Open Verification List)

- QoS throttle: registry فشل، و`ActiveStore` اشتغل (القسم 11). **[تم في M0]**
- ETW للـ network: محتاج Admin/SYSTEM، واتثبّت (القسم 11). **[تم في M0 وM3]**
- Vanguard وغيره: مفيش رفض لما الـ service شغالة (مفيش لمس للعبة) **[مفتوح، ما اتجرّبش]**
- DACL للـ pipe يشتغل مع SID المستخدم **[تم في M0، والتدقيق الأمني الكامل في M3.5]**
- WebView2 شفاف + click-through للـ Mascot في Tauri **[M6]**
- أرقام الرام (تقديرات في الخطة، مش مقاسة) **[كل مرحلة]**
- HLS trailers: يشتغلوا في Tauri/WebView2 من غير مكتبات إضافية **[M6]**
- تراخيص الأصول: RobotExpressive (Quaternius) CC0 مؤكد. أي أصل تاني يتراجع ترخيصه. شخصيات الأنمي محمية حتى لو الموديل مرخّص (مشكلة بس لو هيتوزع).

## 10) قواعد ما تتكسرش أبدًا

1. الـ service ما بتلمسش أي حاجة برا الكتالوج.
2. الـ Deny List بتكسب على أي config أو طلب.
3. العميل ما يبعتش أسماء خدمات أو مسارات، بس `profile` و`pid` و`exe`.
4. ما نفتحش handle على process اللعبة ولا نعمل injection ولا drivers.
5. Journal قبل أي تعديل، ورجوع تلقائي في أي failure.
6. suspend بدل kill. Launchers: throttle فقط.
7. الـ Spin ما يتأخرش. الميزات الجديدة وراها مفتاح، وافتراضيها مقفول.
8. لا تقل "خلص" بدون دليل.

## 11) نتائج M0–M3 المثبتة بالقياس (تتغلب على أي افتراض قديم في الخطة)

> مصدر الحقيقة: تقارير M0–M3 على جهاز Basem (Windows 11 Home). أي حاجة هنا اتجرّبت فعلًا، إلا اللي معلّم [مفتوح].

- **QoS:** سياسة الـ registry (`HKLM\...\Policies\...\QoS`) **ما اشتغلتش** على Windows 11 Home حتى مع `gpupdate`. الصح هو **NetQoS `ActiveStore` عبر WMI** (`MSFT_NetQosPolicySettingData`): بيتطبق فورًا ومش بيفضل بعد reboot. بيحدّ الـ **outbound** مباشرة، وتأثيره على الـ inbound غير مباشر (0.55x عند 200 Kbps)، يعني **مش كافي لتقييد تحميل ضخم**.
- **DoSvc:** تغيير الـ start type مرفوض (`Access denied`) حتى كـ Admin، وM1 لقى نفس المشكلة كـ LocalSystem. يتعامل معاها بسياسة registry فقط، ومحدش يفترض إنها بتتوقف عبر SCM. (على جهاز Basem هي أصلًا Disabled.)
- **BITS / UsoSvc / wuauserv:** disable + stop + restore عبر SCM بيشتغل، بشرط الحفاظ على `DelayedAutostart` عند الإرجاع.
- **سياسة Delivery Optimization:** `DODownloadMode` بيتغير فورًا. **[مفتوح]** تأثيرها على job تحميل نشط ما اتقاسش. و`DOMaxUploadBandwidth=0` غالبًا معناها "ديناميكي/من غير حد" (مش throttle)، يتأكد من وثائق مايكروسوفت.
- **ETW:** يحتاج Admin/SYSTEM. لازم تنضيف أي session قديمة عند البدء. الـ PID الحقيقي من **payload `"PID"`** مش من header الحدث (الـ header بيدّي PID 4).
- **Named Pipe:** `NULL DACL` = مفتوح للكل. لازم SDDL صريح، وده اتطبق.
- **WMI process events:** `Win32_ProcessStartTrace` غالبًا محتاج Admin. **[مفتوح]** هل بيشتغل في agent عادي؟
- **الرام (Private Working Set هو معيار الميزانية، زي عمود Memory في Task Manager):** service idle 0.85 MB، ومع telemetry 1.39 MB، وagent 1.64 MB. الـ Total Working Set أكبر (service 7.3 MB وagent 14.4 MB)، ويتسجل جنبه للشفافية.
- **Vanguard/VALORANT: [مفتوح، ما اتجرّبش].** ما حدّش يدّعي إن الـ Guard "آمن مع Vanguard" قبل اختبار فعلي.