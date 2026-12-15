# الصفحات والتخطيط {#pages-and-layout}

يرتّب المحرك صفحات حقيقية. تشرح هذه الصفحة الأوامر التي تشكّلها: مقاس الصفحة وهوامشها، والأقسام،
والترويسة والتذييل، وأرقام الصفحات، والأعمدة، والحواشي، وجدول المحتويات. الأطوال بوحدة 1/64 من النقطة.

## المقاس والهوامش والأقسام {#size-margins-and-sections}

```js
const A4 = { 'page-width': 595 * 64, 'page-height': 842 * 64 };
view.pageSetup(A4);                                                    // كل الصفحات
view.pageSetup({ 'margin-top': 36 * 64 }, { apply: 'from' });          // من صفحة المؤشر فما بعدها
view.pageSetup({ 'page-width': 842 * 64, 'page-height': 595 * 64 }, { apply: 'page', page: 1 }); // الصفحة الثانية فقط
view.run('insert-section');                                            // صفحة وقسم جديدان عند المؤشر
view.run('remove-section', { id });                                    // ادمجه مع ما قبله
```

الإعدادات: `page-width` و`page-height` و`margin-top` و`margin-bottom` و`margin-start`
و`margin-end` و`page-dir` (صفحات `rtl` تبدأ من اليمين). مقاسات شائعة بالنقاط: A4 595×842،
وLetter 612×792، وLegal 612×1008، وA3 842×1191، وA5 420×595. الوضع الأفقي عرضه أكبر من طوله.

`apply` إما `document` (الافتراضي)، أو `section` (القسم الذي فيه `page`)، أو `from` (الصفحة `page`
وما بعدها)، أو `page` (تلك الصفحة وحدها). كما في أقسام Word، يبدأ القسم في صفحة جديدة ولا يذكر إلا
ما يغيّره ([ADR 0068](en/adr/0068-sections-pages-of-other-sizes.html)). تشغّل `pageSetup` الأمر
`set-section`، ويمكنك تشغيله بنفسك أيضًا.

`view.ask('pages')` يخبرك بمقاس كل صفحة وهوامشها واتجاهها وقسمها ورقمها؛
و`view.ask('sections')` بكل قسم مع الإعدادات التي يضبطها هو بنفسه.

## أرقام الصفحات {#page-numbers}

```js
view.pageSetup({ 'page-numbers': 'foot-center', 'page-number-start': 1, 'page-number-digits': 'roman' }, { apply: 'section' });
view.pageSetup({ 'page-number-text': 'Page {page} of {pages}' });
```

المواضع: `head-start` و`head-center` و`head-end` و`foot-start` و`foot-center` و`foot-end`
و`none`. الأرقام: `latin` و`arabic` (١٢٣) و`roman` و`roman-upper`.

## الترويسة والتذييل {#headers-and-footers}

الترويسة والتذييل كتل تستطيع الكتابة فيها، مع التنسيق والجداول والصور
([ADR 0019](en/adr/0019-heads-and-feet-of-pages.html)، [ADR 0077](en/adr/0077-heads-and-feet-of-sections-and-even-pages.html)).

```js
view.run('add-page-head', { text: 'Every page' });                 // ترويسة المستند
view.run('add-page-head', { text: 'Cover', first: true });         // ترويسة خاصة بالصفحة الأولى
view.run('set-page', { 'even-pages': true });                      // للصفحات الزوجية ترويستها وتذييلها…
view.run('add-page-foot', { text: 'Even {page}', even: true });    // …وهذا تذييلها
view.run('add-page-head', { section: id, text: 'Part two' });      // ترويسة خاصة بقسم
view.run('remove-page-head', { section: id });                     // عودة إلى ترويسة القسم السابق
view.run('set-page-head', { section: id, 'skip-first': true });    // بلا ترويسة في صفحته الأولى
```

بلا `section` يخص الأمرُ المستندَ نفسه. يعرض كل قسم ترويسة القسم السابق وتذييله إلى أن تكون له
ترويسته وتذييله. يسردها `ask('ends')`. ملفات Word تحفظ كل هذا في الاتجاهين.

## الأعمدة {#columns}

```js
view.run('set-page', { 'page-columns': 2, 'page-column-gap': 18 * 64 }); // حتى 4؛ و1 لعمود واحد
```

## الفواصل وإبقاء الأجزاء معًا {#breaks-and-keeping-together}

- `set-keep` مع `page-break-before`، وعنصر شريط الأدوات `page-break` (Ctrl/⌘+Enter)، يبدآن
  الكتلة في صفحة جديدة.
- يبقى العنوان مع الفقرة التي تليه؛ ويبقى سطران من الفقرة معًا في أعلى الصفحة وأسفلها (منع الأسطر
  الأرملة واليتيمة). و`set-page` مع `{ 'page-ends': 'loose' }` يُطفئ ذلك في المستندات التي يجب أن
  تحفظ ترقيم صفحاتها كما كان في مكان آخر.
- صفوف رأس الجدول (`set-table-header`) تتكرر في أعلى كل صفحة يمتد إليها الجدول.

## الحواشي {#footnotes}

```js
view.run('insert-note', { text: 'Signed in two copies.' }); // رقم عند المؤشر، والنص في نهاية المستند
view.run('set-notes-place', { value: 'foot' });               // بل في أسفل كل صفحة
view.ask('notes');                                            // المعرّف، والرقم، والنص، والموضع
```

الحواشي السفلية والختامية في Word تدخل حواشيَ.

## جدول المحتويات والمخطط التفصيلي {#table-of-contents-and-outline}

`view.contents()` يُدرج جدول محتويات عند المؤشر (أو يحدّثه): سطر لكل عنوان مع نقاط إرشادية وأرقام
الصفحات. و`view.ask('titles')` يعطيك المخطط التفصيلي (outline): المستوى والنص والرقم والصفحة والموضع،
لتعرضه في لوحة جانبية.

## الغلاف والورق الرسمي {#cover-and-letterhead}

`mount(host, { cover, backdrop })` يعرض صورة صفحةً قبل الأولى، وصورة خلف كل صفحة، على الشاشة
فقط. وطلب PDF يأخذ الشيء نفسه باسمي `cover` و`backdrop` ([Word وPDF](files.md)). أما الورق الرسمي
(letterhead) في ملف Word فيدخل صورًا خلف النص في الترويسة.

## على الشاشة {#on-screen}

`view.setZoom(z)` و`view.fitWidth()` و`view.fitPage()` و`view.setGaps({ top, between, side })`،
و`view.thumbnail(page, canvas, width)` لشريط مصغّرات الصفحات، و`view.setReading(true)` لتخطيط
القراءة ذي العمود الواحد على الهواتف. تبديله، أو تدوير الهاتف، يُبقي النص المحدد والفقرة التي في
أعلى النافذة. في تخطيط القراءة تقف الصورة أو الحقل العائم بعد كلمات فقرته؛ وإذا ضُغط أو أُطيل الضغط
عليه عرض صورة صغيرة لصفحته المطبوعة وعليها موضعه (`view.printedPlace`). لا شيء من هذا يغيّر
المستند أو ملفاته.
