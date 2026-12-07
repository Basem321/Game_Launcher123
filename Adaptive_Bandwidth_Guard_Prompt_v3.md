# برومبت التنفيذ (v3): نظام Guard واحد ثابت وذكي يكتشف ويوقف أي process بتسحب النت وترفع الـ ping

انسخ كل اللي تحت للـ AI المنفّذ وهو شغال جوه نسخة محلية من `Basem321/Game_Launcher123`. ده امتداد للـ Guard الحالي، مش بديل ليه.

**الفرق عن v1 وv2:** v3 بياخد من v2 الحمايات والتشخيصات (منع الـ drivers، منع تعديل أولوية اللعبة، فصل التدفقات، تشخيص المسار والـ DNS، اختبارات rollback أوسع). وبيستبدل قسم `session_tuning` الخطر بـ**"مرشّحات تحسين معطّلة افتراضيًا"** ما تتفعّلش إلا لو القياس على جهاز المالك أثبت تحسّنها، وبيشيل اللي مش ممكن ينفّذ بأمان.

---

## 0) الهدف

أثناء جلسة لعب نشطة، الـ service:

1. يكتشف **أي process** (مش من قايمة ثابتة) بتستهلك bandwidth بشكل يرفع الـ ping.
2. يثبت إنها السبب **بتجربة مباشرة** (يحدها ويقيس).
3. يوقف تأثيرها (throttle ثم تعليق مؤقت) ويرجّعها بعد الجلسة.
4. يطبّق تحسينات شبكة وسيطة **فقط لو** القياس أثبت إنها بتفرق على الجهاز ده.
5. كل ده من غير ما يلمس process اللعبة أو الـ anti-cheat، ومن غير kernel driver مخصص.

**نظام واحد ثابت:** مفيش modes ولا إعدادات حساسية. القيم الثابتة في `adaptive/constants.rs` مع تعليق لكل قيمة بيشير لتشغيلة القياس اللي طلّعتها. المستخدم بيتحكم في حاجتين بس: **"ما تلمسش البرنامج ده أبدًا"** و**"رجّعه"**.

الذكاء في: (أ) ما يتصرفش إلا لو الـ ping ساء فعلًا مقابل baseline، (ب) يثبت السببية بتجربة ويرجّع البريء فورًا، (ج) يتعلم من الجلسات السابقة، (د) يشرح كل قرار للمستخدم.

---

## 1) قواعد غير قابلة للتفاوض

1. **ما تقتلش أي process أبدًا** (لا `TerminateProcess` ولا إيقاف خدمة بالقوة). الإجراءات المسموحة: throttle للـ upload (NetQoS)، وتعليق مؤقت (`NtSuspendProcess`) بحماية `start_time`، ووسم DSCP عبر NetQoS، وتغييرات الـ registry/power المسموحة فقط من القسم 6.0 وبعد اجتياز بوابة القياس.
2. **ما تفتحش handle على process اللعبة ولا على أي process محمي بـ anti-cheat.** ممنوع تعديل `SetPriorityClass` أو `SetProcessAffinityMask` أو أي نوع من الأولويات للعبة. `OpenProcess` بيرجّع `ACCESS_DENIED` = تخطّى العملية ولا تحاول ثاني.
3. **ممنوع تثبيت أو تحميل أي kernel driver مخصص** (NDIS filter أو WFP callout أو غيره). الاعتماد على واجهات ويندوز القياسية فقط (NetQoS عبر WMI، ETW، registry، `powercfg`).
4. **الـ deny list الحالية في `ProtectedList` تغلب أي حاجة.** النظام الجديد يضيف حمايات، ما يشيلش واحدة.
5. **القرار والتنفيذ جوه الـ service فقط.** الـ agent والـ UI ما يبعتوش أسماء عمليات للتنفيذ. الرسائل الجديدة المسموحة فقط: `ProtectApp{exe}` (اسم ملف، بنفس قواعد `validate()`) و`RestoreOffender{id}` (id من الـ service). كل رسالة جديدة تتضاف في whitelist الـ agent بشكل صريح.
6. **fail-safe:** أي خطأ، أو مقياس غير موثوق، أو process ما قدرتش تتحقق من هويتها (`start_time` + مسار) = ما تلمسهاش.
7. **كل تعديل يتسجّل في الـ journal قبل التنفيذ**، والـ rollback LIFO، وأي فشل أثناء التنفيذ = رجوع فوري (نمط `apply_with_immediate_rollback`).
8. **أنواع journal الجديدة بتوافق خلفي:** أي `JournalChange` جديد بحقول `#[serde(default)]`، والـ journal القديم لازم يفضل يتقرا.
9. **مفاتيح الـ registry وأسماء الإعدادات المسموحة hardcoded في الكود** (allowlist زي `sanitize_catalog`)، ومش بتتقرا من الـ catalog أبدًا.
10. **ما تغيّرش schema ملفات `%APPDATA%\RadialLauncher`.** أي ملف جديد في `%ProgramData%\RadialGuard\` (ACL محمي) أو حقول اختيارية في `guard.json`.
11. **ملفات الـ Rust أقل من 300 سطر.**
12. **لا فحوص حية بصلاحيات admin أو على ألعاب فيها anti-cheat بدون موافقة.** اكتب السكربتات وسجّلها في `docs/BUILD_REPORTS/PENDING_APPROVALS.md`.
13. **ما تدّعيش تحسّن بدون أرقام.** وما تفعّلش أي تحسين افتراضيًا قبل ما القياس يثبته (القسم 8).
14. **المفاتيح والأسرار:** ما تكتب أي مفتاح في أي ملف أو تقرير.

---

## 2) اقرأ ده الأول

1. `AGENTS.md` و`README.md` و`RADIAL_GUARD_MASTER_PLAN.md` و`docs/GUARD_DESIGN.md` و`docs/Game_Launcher123_Status_Report.md`.
2. `docs/BUILD_REPORTS/PENDING_APPROVALS.md` و`LIVE_CHECKLIST.md` و`docs/SPIKE_REPORTS/M1.md` و`M3.md`.
3. الكود: `crates/guard-service/src/{telemetry*,engine/*,actuators/*,kernel_process/*,event_hub.rs,pipe_server.rs}`، و`crates/core/src/guard/{protected,policy,catalog,profile,journal}.rs`، و`crates/ipc/src/*`، و`crates/guard-agent/src/{agent_pipe_server,detector/*}`، و`crates/launcher-ui/{src/guard_commands.rs,ui/modules}`.

اعمل baseline وسجّل النتايج قبل أي تعديل:

```
dotnet build -c Release
dotnet test -c Release
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
powershell -File tools/check-line-limits.ps1
```

لو `cargo fmt --check` فاشل، اعمل `cargo fmt --all` في commit منفصل **قبل** أي شغل.

---

## 3) المعمارية (`crates/guard-service/src/adaptive/`)

| الملف | المسؤولية |
|---|---|
| `constants.rs` | القيم الثابتة مع مصدر القياس لكل قيمة |
| `signals.rs` | RTT وbytes لكل process/flow والـ foreground والصوت ومسار الشبكة |
| `baseline.rs` | الـ baseline والـ degradation |
| `candidates.rs` | ترتيب المرشحين بعد الاستثناءات |
| `exclusions.rs` | قواعد "ما تلمسوش" (القسم 5) |
| `flows.rs` | فصل تدفقات اللعبة (UDP) عن اللانشر (TCP) |
| `tuning.rs` | مرشّحات التحسين الوقائية (القسم 6.0) وبوابة القياس |
| `ladder.rs` | سلم الإجراءات وشروط الانتقال |
| `experiment.rs` | تجربة السببية |
| `memory.rs` | التعلّم من الجلسات السابقة |
| `controller.rs` | state machine الرئيسي |
| `report.rs` | سجل القرارات للـ UI |

كل ملف أقل من 300 سطر. الـ controller و`tuning` بيشتغلوا **فقط أثناء جلسة نشطة** (بوابة `set_session_active`). خارج الجلسة: صفر CPU وصفر ping وصفر ETW.

---

## 4) الإشارات

### 4.1 الـ RTT
- **أكتر من هدف واحد:** الـ default gateway (مشاكل Wi-Fi/LAN) وهدف إنترنت (bufferbloat في الـ upstream). الـ gateway لوحده غالبًا ما يكشفش ازدحام الـ ISP.
- لو اتحدد remote endpoint رئيسي للعبة من ETW (أعلى UDP flow) استخدمه كهدف تالت **لو ICMP ينفع عليه**.
- الهدف الإنترنت قابل للضبط من الـ installer (default `1.1.1.1`)، مش hardcoded.
- قياس كل ثانية، والـ median لآخر 5 قياسات.

### 4.2 الـ baseline
- **قبل الجلسة:** آخر 30 ثانية idle قبل `GameStarted`، أو آخر baseline محفوظ. مش من داخل الجلسة (القاعدة القديمة بتخفي الـ bufferbloat المستمر).
- لو مفيش baseline موثوق: **ما تتصرفش** وسجّل السبب.

### 4.3 الـ bytes والـ flows
- من ETW `Microsoft-Windows-Kernel-Network`. **أضف أحداث UDPv6 (`58`/`59`)** لو ناقصة `[VERIFY]`، وتأكد إن QUIC على IPv6 بيتحسب.
- استثني loopback والـ LAN الخاص (RFC1918/ULA) لو الأحداث بتفرّق.
- لكل PID: `tx_bps` و`rx_bps` على نافذة 3 ثواني ومتوسط 10 ثواني.
- **فصل التدفقات (`flows.rs`):** داخل شجرة اللعبة، ميّز UDP عالي التردد (اللعب) عن TCP/HTTPS (اللانشر وتحديثات الخلفية). لو اللانشر بيحمّل أثناء اللعب، يتعامل كمرشح لـ throttle خفيف **على TCP فقط** بسياسة NetQoS فيها `IPProtocolMatchCondition=TCP` مع مطابقة التطبيق، ومن غير ما تأثر على UDP اللعبة.
- اربط كل PID بـ `(exe, start_time, image_path Win32)` من الـ kernel_process hub (مسار NT لازم يتحول لـ Win32 زي `nt_path.rs`).

### 4.4 السياق وثبات الشبكة
- **الـ foreground owner PID** (`GetForegroundWindow` + `GetWindowThreadProcessId`) بدون handle على أي process.
- **الـ audio sessions النشطة** (Core Audio `IAudioSessionManager2`): بتحمي Discord وTeams وZoom وOBS وParsec والمكالمات.
- **VPN/tunnel adapters:** حدّد الـ processes اللي بتملك الـ tunnel (القسم 5).
- **تشخيص تبديل المسار (Multi-Interface Guard):** راقب الـ active default route والـ `InterfaceMetric`. لو المستخدم موصل Ethernet وWi-Fi/Hotspot مع بعض، سجّل أي تبديل مفاجئ في المسار الافتراضي أو ارتفاع ping الـ gateway كسبب تشخيصي في `report.rs` (**من غير تغيير أي إعداد**).
- **تشخيص DNS:** قس زمن استعلام DNS مرة واحدة عند بدء الجلسة. لو بطيء جدًا مقارنة بـ baseline، سجّل تنبيه فقط. **ممنوع تغيير إعدادات DNS.**

---

## 5) الاستثناءات: ما تتلمسش أبدًا (`exclusions.rs`)

طبقة فوق `ProtectedList`. أي process تتطابق مع أي قاعدة بتتحذف من المرشحين قبل أي قياس:

1. **كل ما في `ProtectedList`** (anti-cheat، النظام، الـ game tree، `user_protected`).
2. **عملية اللعبة نفسها: ممنوع لمسها أو فتح handle عليها.** الـ launcher الأب: throttle خفيف على TCP فقط لو ثبت إنه المذنب، ولا يتعلّق أبدًا.
3. **أي process بتملك VPN/proxy/tunnel** (WireGuard وOpenVPN وWARP وNordVPN وProtonVPN وTailscale وZeroTier وv2ray/xray وClash وNetMod وShadowsocks وSing-box وما شابه). **أهم استثناء**: ترافيك اللعبة غالبًا بيمر عليها فتظهر كأعلى مستهلك وتعليقها يقطع اللعبة. القايمة في `assets/data/tunnel_processes.json`، ومعاها كشف عام لأي process بتملك adapter من نوع tunnel/TAP/Wintun.
4. **أي process عندها audio session نشطة.**
5. **الـ foreground owner** إلا لو مش اللعبة وثبتت السببية عليه بعد ما انتقل للـ background.
6. **خدمات النظام و`svchost`/`services`/`System`:** بتتعامل بإيقاف الخدمة بالاسم من الـ catalog، مش بتعليق الـ process.
7. **أي process خارج جلسة الـ console للمستخدم المسموح.**
8. **أي process ما قدرتش تتحقق من هويتها** (مسار فاضي، `start_time` غير متاح، `ACCESS_DENIED`).
9. **أدوات الأمان والـ shell:** `explorer` و`MsMpEng` و`SecurityHealth*` والـ EDR.
10. **Chromium/Firefox:** ممنوع تعليق الـ browser الرئيسية والـ GPU/renderer. المسموح فقط الـ network service process (`--utility-sub-type=network.mojom.NetworkService`) أو اللي بتملك الـ bytes، بعد التحقق من الـ command line **بدون handle على العملية** (مثلًا WMI `Win32_Process.CommandLine`). لو غير قادر تحدد: تخطّى المتصفح كله.

اختبار وحدة لكل قاعدة، وquery واحد `why_excluded(pid) -> Option<Reason>` للـ UI.

---

## 6) محرك القرار

### 6.0 تحسينات الجلسة الوقائية (`tuning.rs`) — **مرشّحات معطّلة افتراضيًا خلف بوابة القياس**

**المبدأ:** ما فيش تحسين بيتطبق افتراضيًا. كل مرشّح له `enabled_by_measurement: bool` في ملف `%ProgramData%\RadialGuard\tuning_gate.json` بيتكتب **فقط** بواسطة سكربت المعايرة (القسم 8) بعد تشغيلات A/B موثقة على الجهاز ده. المرشّح بيتفعّل لو الفرق في p95 أو p99 للـ RTT أو الـ jitter تحسّن بوضوح ومتكرر عبر عدة تشغيلات، وإلا يفضل معطّل. كل مرشّح بيتسجّل في الـ journal قبل التطبيق وبيرجع في نهاية الجلسة.

**المرشّحات المسموحة (كلها اختيارية بحسب القياس):**

1. **DSCP لحزم اللعبة (46) وللمذنب (8):**
   - عبر **NetQoS WMI بـ `PolicyStore=ActiveStore` فقط** (زي `qos.rs`)، مؤقت وبيروح بعد restart.
   - **ممنوع** السياسات الدائمة تحت `HKLM\SOFTWARE\Policies\Microsoft\Windows\QoS`.
   - الفايدة المتوقعة أوضح على Wi-Fi (WMM)، وأغلب الـ ISPs بتتجاهل الوسم، وعلى جهاز خارج domain ممكن الوسم ما يتطبقش بدون ضبط إضافي (`Do not use NLA`) `[VERIFY]`. ما تغيّرش إعدادات تانية عشان تطبقه، لو ما اشتغلش اعتبره "غير فعال" في بوابة القياس.
   - مسار اللعبة من الـ library أو من ETW `image_path` (بدون handle على اللعبة).
2. **`TcpAckFrequency = 1` على الـ interface النشطة:** مرشّح اختياري، أثره على TCP فقط (مش على UDP)، وعادةً صغير. يتفعّل لو القياس أثبته. يتسجل بقيمة أصلية، ويرجع.
3. **Core Parking (`CPMINCORES`):** مرشّح اختياري، **على AC فقط**، عبر `powercfg` على الـ scheme النشط وقت بداية الجلسة. لو المستخدم غيّر الـ scheme أثناء الجلسة، ما ترجّعش على scheme تاني (سجّل ورجع على نفس الـ scheme الأصلي فقط لو لسه موجود).

**اللي اتشال بالكامل (ما تنفّذوش):**
- تعديل `TCPNoDelay` على الـ interface (مش بيأثر على sockets التطبيقات، وألعاب المنافسة غالبًا UDP).
- تعطيل EEE أو توفير الطاقة في كارت الشبكة أثناء الجلسة: مفاتيح الـ adapter غالبًا ما بتتطبقش بدون إعادة تشغيل الـ adapter `[VERIFY]`، وده بيقطع الاتصال. لو المالك عايزه، يتعمل **مرة واحدة من الـ installer بموافقة صريحة ومن غير تغيير لكل جلسة**، وسجّل ده كسؤال في `PENDING_APPROVALS.md`.
- أي `Restart-NetAdapter` أو reset للـ link.
- أي تعديل لأولوية اللعبة أو affinity بتاعتها.

### 6.1 الشرط للتحرك التكيفي
تتحرك **فقط لو** كل ده متحقق:
- فيه جلسة نشطة والاستثناءات اتطبقت.
- الـ RTT (median) تعدّى baseline بفارق أكبر من **العتبة** لمدة أكبر من **المهلة** (ثابتتين في `constants.rs`، تتعايرا بالقياس).
- فيه مرشح فوق حد أدنى مطلق للـ bytes.

### 6.2 اختيار المرشح
رتّب المرشحين المسموحين بـ score = وزن لـ `tx_bps` (الـ bufferbloat غالبًا من الـ upload) + وزن لـ `rx_bps` + وزن للتعلّم من `memory.rs` (مذنب سابق أعلى، بريء سابق أقل أو مستبعد) + وزن لتزامن الـ spike مع بداية نشاطه. اكتب الصيغة في `constants.rs` وبرّرها.

### 6.3 تجربة السببية
لكل مرشح بالترتيب:

1. قس `before` (median RTT).
2. **المرحلة 1:** throttle للـ upload بسياسة NetQoS (وبوسم DSCP 8 لو بوابة القياس فعّلت DSCP، ولو TCP فقط للـ launcher).
3. استنى نافذة قياس ثابتة (كفاية إن الـ queue يفضى) وقس `after`.
4. **قرّر:**
   - تحسّن كافٍ وقارب الـ baseline: ثبّت، سجّل "مذنب مؤكد" في `memory`، واعرضه في الـ UI.
   - لم يتحسّن وهو أساسًا تحميل (rx): **المرحلة 2: تعليق مؤقت** للـ process المسؤولة عن الـ bytes (حسب القسم 5 بند 10)، وكرر القياس.
   - لا مرحلة تحسّنت: **رجّع كل شيء للمرشح ده فورًا**، سجّل "بريء" (مع انتهاء صلاحية)، وجرّب اللي بعده.
5. **سقف:** حد أقصى للمرشحين المجرَّبين لكل حادثة، وللإجراءات النشطة معًا، وcooldown بين التجارب. لو فشلت كل التجارب: **ما تعمل حاجة** وسجّل "السبب خارج الجهاز (ISP أو Wi-Fi)".

### 6.4 الرجوع
- **تلقائي:** لما الـ RTT يرجع طبيعي لفترة ثابتة ومفيش مرشح فوق الحد: رجّع بالترتيب العكسي تدريجيًا. لو الـ RTT ساء بعد الرجوع، رجّع الإجراء (hysteresis ضد الذبذبة).
- **نهاية الجلسة:** rollback LIFO بالـ journal (سياسات QoS وقيم الـ registry وإعدادات `powercfg` وكل العمليات المعلّقة)، بدون استثناء، وبعد crash محاكى كمان.
- **"رجّعه":** `RestoreOffender{id}` يرجّع فورًا ويسجّل "رفض المستخدم".
- **"ما تلمسوش أبدًا":** `ProtectApp{exe}` يضيف لـ `user_protected` بشكل دائم.

### 6.5 الأخطاء
- أي خطأ أثناء تجربة أو تحسين = رجوع فوري.
- لو الـ ETW أو الـ ping وقف: أوقف الـ controller وسيب الإجراءات الأساسية (الخدمات والـ catalog).
- لو الـ service اتعمله restart: الـ journal هو المصدر والـ rollback مضمون.

---

## 7) الذاكرة والشفافية

- `adaptive_memory.json` في `%ProgramData%\RadialGuard\` بحد أقصى لعدد الإدخالات (مثلًا 200): لكل `exe` (اسم الملف + hash المسار، من غير مسارات شخصية) عدد مرات الإدانة والبراءة وآخر مرة، ومدة صلاحية للبراءة. ملف تالف = ابدأ فاضي مع log (تحسين مش أمان).
- **سجل القرارات** (يتبعت مع `Status`): الوقت، الـ exe، الإجراء، الـ ping قبل/بعد، الـ bytes، السبب، والتحسينات النشطة للجلسة (لو أي مرشّح اتفعّل بالقياس).
- UI (خلف `features.guard_controls`): قايمة الإجراءات النشطة مع "رجّعه" و"ما تلمسوش أبدًا"، ورسالة لو السبب خارج الجهاز (ازدحام ISP أو تذبذب Wi-Fi).
- **إشعار** (tray toast) عند أول تعليق في الجلسة: "اتوقف X مؤقتًا لتحسين الـ ping".

---

## 8) القياس والمعايرة (إلزامي)

القيم الثابتة (العتبة، المهلة، حدود الـ bytes، نافذة القياس، نسبة التحسّن، قيم الـ throttle) **ما تتخمنش**. اعمل سكربتات قياس في `scripts/user/` (وسجّل اللي محتاج admin في `PENDING_APPROVALS.md`):

1. **حمل صناعي:** upload وdownload مستمرين، كل واحد لوحده وبالاتنين.
2. **قياس الـ RTT** للأهداف الثلاثة، مع/من غير الحمل، ومع/من غير الـ controller. اطلع median وp95 وp99 وعدد الـ spikes وزمن الاستجابة.
3. **A/B لكل مرشّح تحسين (القسم 6.0):** عدة تشغيلات (مش واحدة) لكل حالة، بالترتيب العشوائي، ومقارنة p95/p99/jitter. النتيجة بتتكتب في `tuning_gate.json` فقط من السكربت.
4. **سيناريوهات إلزامية:**
   - بريء: حمل من برنامج لا علاقة له بالـ ping (لازم يبرّأه ويرجّعه).
   - مذنب upload (مزامنة سحابية): throttle (مع DSCP 8 لو مفعّل بالقياس) يكفي.
   - مذنب download (تورنت/متصفح): تعليق الـ network process.
   - اللانشر بيحمّل TCP أثناء UDP اللعبة: throttle على TCP فقط وUDP اللعبة سليمة.
   - VPN شغال والحمل كله منه: **ما يتحركش**.
   - مكالمة صوت بالتوازي: **ما يتحركش** على برنامجها.
   - المصدر خارج الجهاز (ازدحام ISP): ما يعمل حاجة ويسجّل السبب.
   - **rollback شامل** بعد الجلسة وبعد crash محاكى: QoS وregistry و`powercfg` يرجعوا 100% لقيمهم الأصلية.
5. **تقرير** `docs/BUILD_REPORTS/ADAPTIVE_CALIBRATION.md` بالأرقام، وكل ثابت في `constants.rs` يشير للتشغيلة اللي طلّعته.
6. ما تشغّلش أي حاجة على ألعاب فيها kernel anti-cheat (Vanguard/EAC/BattlEye) بدون موافقة.

---

## 9) الاختبارات المطلوبة

**وحدات (Rust):**
- `exclusions`: كل قاعدة بحالة إيجابية وسلبية، وأي process ما اتحققتش هويتها تتحذف.
- `flows`: فصل UDP/TCP، وأن سياسة الـ launcher بتبقى TCP فقط.
- `tuning`: بوابة القياس (معطّل افتراضيًا، يتفعّل فقط بملف البوابة)، والـ journal والـ rollback لكل مرشّح، وعدم أي `OpenProcess` على اللعبة، وأن مفاتيح الـ registry خارج الـ allowlist بتترفض.
- `baseline`، `candidates`، `experiment`، `ladder`، `memory`، `controller` (بمحاكيات قابلة للحقن من غير Windows APIs).
- IPC: `ProtectApp` و`RestoreOffender` يتحققوا (طول، أحرف، لا `pid`) وموجودين في whitelist الـ agent بالظبط.
- journal: الأنواع الجديدة بتتقرا مع journals قديمة (توافق خلفي).

**تكامل:** جلسة محاكاة: ping يسوء → مرشح بريء → مرشح مذنب → تثبيت → رجوع عند نهاية الجلسة، والـ journal فاضي وكل الإعدادات رجعت لأصلها.

**أمان (property test):** أي process في الـ deny list أو الـ VPN list أو اللعبة نفسها ما تظهرش أبدًا كمرشح حتى لو بتستهلك 100%.

---

## 10) قرارات للمالك (سجّلها في `PENDING_APPROVALS.md`، ما تقررهاش)

| السؤال | الافتراضي الآمن |
|---|---|
| تعليق الـ network process للمتصفح | مقبول للـ network process فقط، مش للمتصفح كله |
| الإنهاء (kill) | **لأ** |
| تفعيل تحسينات `tuning` (DSCP / `TcpAckFrequency` / Core Parking) | معطّلة، وتتفعّل فقط بنتيجة القياس على الجهاز |
| تعطيل EEE في كارت الشبكة | لأ، وإن أراده المالك يتعمل مرة واحدة من الـ installer بموافقته |
| إشعار أول تعليق | تفعيل |
| هدف الـ ping الخارجي | `1.1.1.1` قابل للتغيير في الـ installer |
| `adaptive_memory.json` | مفعّل بحد أقصى للحجم |

---

## 11) التوثيق

1. `docs/GUARD_DESIGN.md`: قسم للنظام الـ adaptive: الإشارات، الاستثناءات، السلم، تجربة السببية، بوابة القياس للتحسينات، وحدود الضمان (ما يحلش مشاكل خارج الجهاز، ولا يثبّت drivers، ولا يفتح handles على ألعاب محمية).
2. `RADIAL_GUARD_MASTER_PLAN.md` و`AGENTS.md` و`README.md`: أضف الميزة وقواعدها.
3. `docs/Game_Launcher123_Status_Report.md`: بنود جديدة (`A-01` وما بعده) بحالتها ودليلها (commit واسم اختبار وأمر) وقسم الفحوص الحية المعلّقة.
4. `docs/CODEMAP.md`: أعد توليده (`tools/gen-codemap.ps1`).

---

## 12) معيار الانتهاء

- الأوامر الكاملة في القسم 2 خضراء، وعدد الاختبارات زاد، ومفيش ملف فوق 300 سطر.
- كل قاعدة استثناء ليها اختبار، وكل رقم في `constants.rs` ليه مصدر قياس.
- مفيش مسار في الكود يقتل process، أو يلمس process محمية، أو يفتح handle على اللعبة، أو يثبّت driver، أو يعمل reset لكارت الشبكة.
- مفيش تحسين شبكة/نظام مفعّل افتراضيًا بدون نتيجة قياس.
- الـ journal فاضي بعد أي جلسة (نجاح أو فشل أو crash محاكى).
- الـ UI بيعرض كل إجراء بسببه ويسمح بالرجوع و"ما تلمسوش".
- تقرير المعايرة موجود، والفحوص الحية المعلّقة مسجّلة بسكربتات جاهزة.

## 13) صيغة التقرير النهائي

1. ملخص: اللي اتبنى، واللي اتجرّب فعلًا (بأمر ومخرجات)، واللي اتفترض.
2. جدول: `البند — الملف — الاختبار — الحالة`.
3. نتايج الأوامر الكاملة قبل وبعد.
4. أرقام المعايرة الفعلية (قبل/بعد) لكل سيناريو، ونتيجة بوابة كل مرشّح تحسين.
5. أسئلة المالك والفحوص المعلّقة.
6. أي حاجة فاجأتك أو غيّرت قرار تصميم، وبدليل.

ابدأ بالقسم 2، وبعدها بالترتيب: `exclusions.rs` ثم `baseline.rs` ثم `flows.rs` ثم `experiment.rs` ثم `tuning.rs` (بوابة القياس قبل أي مرشّح).
