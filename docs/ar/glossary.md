# المسرد {#glossary}

يستخدم الكود وسجلّات القرار (decision records) كلمات بسيطة خاصة بها، غالبًا بدل المصطلح التقني
المعتاد. يربط هذا الجدول بينهما، لتقرأ الكود وتبحث بالاسم الصحيح.

| في الكود | المصطلح المعتاد | ملاحظات |
| --- | --- | --- |
| **actor** | معرّف العميل (client id, site id) | من كتب العنصر؛ نصف كل معرّف `(actor, counter)` |
| **amend** | الإلحاق بآخر خطوة تراجع (append to last undo step) | `view.amend(fn)` |
| **answer**، **ask**، **question** | استعلام (query) | `view.ask(name)`؛ وتسجّله الإضافة عبر `Registrar::answer` |
| **Applied** | نتيجة الأمر (command result) | `Yes` أو `NotApplicable` |
| **asides** | موضع الحواشي (footnote placement) | كتل توضع أسفل الصفحة التي فيها الإشارة إليها |
| **attr** | سمة العقدة (node attribute) | تخص الكتلة: `align`، `level` |
| **Au** | وحدة الطول (length unit) | 1/64 نقطة، عدد صحيح |
| **before** (hook) | معترِض الأوامر (command interceptor) | إضافة تتصرف قبل أمر إضافة أخرى |
| **bring** | إدراج HTML (insert HTML) | `view.bring(html)` |
| **carried**، **carries** | محتوى الحافظة (clipboard payload) | ما تكتبه الكتلة أو الكائن ليعيد اللصقُ إنشاءه |
| **chip** | زر مضمَّن (inline button) | زر صغير بجانب الكتلة (`view.chips`) |
| **clean** | النسخة النهائية (final copy) | ملف دون ألوان الحقول، ولا البنود المستبعدة، ولا الاقتراحات المفتوحة |
| **display list** | قائمة العرض (render list) | ما ترسمه صفحة واحدة: الحروف المرسومة، والخطوط، والصور، والمربعات |
| **dress** | ألوان الحقول المحلية (local field colours) | ألوان تظهر في عرض واحد فقط |
| **ends** | الترويسة والتذييل (headers and footers) | `ask('ends')` |
| **fold** | طيّ (collapse) | بند يظهر بعنوانه فقط، في عرض واحد |
| **forced** | تجاوز وضع القراءة فقط (bypass read-only) | `view.forced(fn)`، `run(…, { force: true })` |
| **furniture** | زخرفة الصفحة (page decoration) | ما يُرسم على كل صفحة خارج مجرى النص (أرقام الصفحات) |
| **grip** | مقبض السحب (drag handle) | بجانب الكتلة، أو على صف الجدول أو عموده |
| **head**، **foot** | الترويسة، التذييل (header, footer) | `add-page-head`، `add-page-foot` |
| **keep_quiet**، **quiet**، `without` | إيقاف الإضافات (disable plugins) | `engine.keep_quiet('table image')`، `mount({ without })` |
| **labels** | ترقيم القوائم (list numbering) | ما تُرقَّم به عناصر القوائم والبنود |
| **lays_over** | طبقة التظليل (highlight layer) | لون يُرسم خلف النص على صفحات الجميع |
| **look**، **looks** | التنسيق، علامات التنسيق (formatting, marks) | `view.look()`؛ و"set-looks" يضبط خصائص النص |
| **normaliser** | مرحلة التسوية (normalisation pass) | تعمل بعد كل تغيير لتُبقي المستند صالحًا |
| **old** | JSON القديم (legacy JSON) | صيغة محرر CLM السابق (Tiptap)؛ في ملف تعريف CLM فقط |
| **outsider** | نسخة منقّحة (redacted copy) | النسخة التي تُعطى لشخص من خارج مساحة العمل (`editor-cli outsider`) |
| **party** | دور الموقّع (signer role) | `party:<name>` يملأ حقول ذلك الطرف فقط |
| **pass** | رمز الوصول (access token) | يوقّعه تطبيقك، ويتحقق منه الخادم |
| **picked** | التحديد (selection) | `view.picked()`، `pickedText()` |
| **policy** | سياسة الوصول (access policy) | ما يحق للمقعد فعله؛ يُتحقَّق منه في كل عملية |
| **product** | إعداد بناء جاهز (build preset) | قائمة إضافات، ومعها مستند فارغ وسياسة (`products/clm`) |
| **profile** | ملف تعريف الميزات (feature preset) | `text`، `plain`، `pages`: إضافات موقوفة في محرر واحد؛ وفي `editor-cli` هي إضافات المنتج (`--profile clm`) |
| **prop** | خاصية النص، علامة تنسيق (text property, mark) | تخص مقطعًا من النص: `bold`، `size`، `link` |
| **prose** | المستند بوصفه مجرى (document as flow) | المستند مقروءًا فقراتٍ، لكاتبي Word وHTML |
| **range** | تعليق توضيحي (annotation) | يقع فوق النص دون أن يغيّره: التعليقات، والمراسي |
| **ref** | اسم الكتلة (block name) | اسم يعطيه تطبيقك للكتلة (`set-ref`) |
| **room** | (1) جلسة المستند (document session)، (2) مساحة محجوزة (reserved space) | (1) غرفة واحدة لكل مستند على الخادم؛ (2) مساحة تحجزها إضافة على كل صفحة |
| **seat** | الدور (role) | `owner`، `editor`، `suggester`، `commenter`، `reader`، `party:<name>` |
| **seen** | النمط المحسوب (computed style) | كيف يظهر النص فعلًا، من الكتلة والنص معًا |
| **seq** | رقم المراجعة (revision number) | يزداد مع كل تغيير مؤكَّد |
| **sequencer** | خادم الترتيب (ordering server) | يضع معاملات الجميع في ترتيب واحد |
| **sheet** | إعداد الصفحة (page setup) | حجم الصفحة، والهوامش، والاتجاه |
| **snapshot** | المستند المسلسَل (serialised document) | `view.snapshot()`: بايتات المستند |
| **stand-in**، **standIn** | معاينة مضمَّنة (inline preview) | كلمات أخرى تظهر مكان النص، في عرض واحد |
| **stands** | كتل مثبَّتة بالصفحة (page-anchored blocks) | أجزاء توضع على كل صفحة ويمكن تحريرها (الترويسات، والتذييلات) |
| **stops** | محطات التنقل في النموذج (tab stops through a form) | أماكن ينتقل بينها المستخدم بمفتاح Tab (`view.stops`) |
| **suggestion** | تغيير متتبَّع (tracked change) | ينتظر `accept-suggestion` أو `reject-suggestion` |
| **together** | دفعة، معاملة (batch, transaction) | `view.together(fn)`: خطوة تراجع واحدة |
| **told**، `Told` | سجل الإجابة (answer record) | سجل واحد من إجابة سؤال؛ و`at` يضيف موضعه في الصفحة |
| **Tx** | باني المعاملة (transaction builder) | ما يغيّر الأمرُ المستندَ من خلاله |
| **wire** | البروتوكول (protocol) | البايتات بين الواجهة (shell) والمحرك (`shell/wire.js`) |
| **World** | بيئة اختبار (test fixture) | مستند ومحرر وصفحات بخطوط حقيقية، في الاختبارات |
| **writers** | المؤلفون (authors) | كل من في المستند شيء من كتابته، حسب `actor` |
