# الحقول والبنود واللغات {#fields-clauses-and-languages}

ثلاث إضافات اختيارية تحوّل المحرر إلى أداة للقوالب والنماذج والعقود. أسقطها بـ
`without: ['field', 'clause']` (أو بـ [ملف تعريف](customising.md#an-editor-that-offers-less))
إن كانت مستنداتك لا تحتاجها.

## الحقول {#fields}

الحقل (field) مربع في النص يملؤه أحدهم: اسم، أو تاريخ، أو اختيار، أو توقيع.

```js
view.run('insert-field', { id: 'buyer', name: 'Buyer', type: 'text', party: 'buyer', width: 150 * 64, height: 18 * 64 });
view.run('set-field', { id: 'buyer', value: 'Acme Ltd' });
view.ask('fields');                    // كل الحقول: id، name، type، value، party، filled، …
view.ask('fields', { waiting: true }); // الحقول التي لم تُملأ بعد وتلزم قبل التوقيع
```

- **الأنواع** (`type`): `text`، و`date`، و`signature`، و`initials`، و`stamp`، و`attachment`،
  و`choice`، و`single`، و`multi`. التوقيعات والأحرف الأولى والأختام تُملأ بعنوان صورة؛
  والتواريخ بالصيغة `YYYY-MM-DD`؛ وحقول الاختيار بواحد من خياراتها `choices` (مفصولة بـ `|`).
- **`party`** يحدد من يملأ الحقل. المستخدم الذي مقعده `party:<name>` يملأ حقول ذلك الطرف
  ولا شيء غيرها، في المتصفح وعلى الخادم ([ADR 0022](en/adr/0022-parties-fill-their-own-fields.html)).
- **`data`** لك: يخزّنه المحرر ولا يقرؤه أبدًا.
- **العائم**: الحقل الذي له `x` و`y` يطفو فوق الصفحة بدل أن يقف في سطر، كمربع توقيع في
  الهامش. يسحب المستخدمون الحقول إلى الأسطر ومنها، وتغيّر الزوايا حجمها.
- **المظهر**: `tint` و`ink` يلوّنان الحقل (`0xRRGGBBAA`)، و`set-field-looks` يضبط تنسيق نصه.
  ملف PDF من نوع `clean` يُسقط الألوان ([Word وPDF](files.md)).
- **التثبيت**: `settle-fields` (حسب `party`) يجمّد ما وقّعه طرف؛ فلا يستطيع مقعده تغييره بعد ذلك.

في المتصفح تُستدعى `view.onField = (field) => …` عند النقر على حقل: افتح نافذتك الخاصة لملئه.
وتتيح لك `view.onFieldOver` و`view.holdField(id)` و`view.boxOf(field)` وضع عناصر واجهة بجانبه.
الحقول المسحوبة من قائمة جانبية مشروحة في [التخصيص](customising.md#things-dragged-in-from-your-ui).

لملء الحقول في ملف واحد فقط دون تغيير المستند، مرّر `values` إلى طلب PDF أو إلى
`editor-cli print` ([Word وPDF](files.md#making-a-pdf-or-word-file)).

## البنود {#clauses}

البند (clause) قسم مرقّم له عنوان ومتن، قد يؤخذ من مكتبة بنود، وقد يكون مما يقبله القارئ أو
يتركه.

```js
view.run('insert-clause', { id: 'term', numbered: true, optional: true, group: 'termination', variant: 'short' });
view.run('set-clause', { id: 'term', accepted: false });     // مُستبعَد: يظهر مشطوبًا
view.ask('clauses');                                         // id، title، text، group، variant، …
view.run('set-clause-wording', { id: 'term', text: 'Either party may end this agreement…' });
view.putClauseWording(html, { id: 'term', variant: 'long' }); // صياغة أخرى، مع التنسيق
view.clauseHtml('term');                                      // المتن كما هو الآن
```

- تُرقَّم البنود مع عناوين المستند وقوائمه؛ و`numbered: false` يستثني بندًا من الترقيم.
- البند المستبعَد يظهر مشطوبًا على الصفحات، ويُحذف من ملف `clean`.
- `explanation` يحمل كلامًا للقارئ ليس جزءًا من النص.
- `view.fold(id)` يطوي البند إلى عنوانه في عرض هذا المستخدم وحده؛ و`view.fold(id, false)`
  يفتحه، و`view.folded()` يسرد المطويّ منها، و`onChange` يتلقى `foldsChanged`. أما الملفات
  والمستخدمون الآخرون فيرونه كاملًا دائمًا ([ADR 0064](en/adr/0064-a-clause-folded-in-one-view.html)).
  لتبدأ البنود الاختيارية التي لم يُحسم أمرها مطويّة:

  ```js
  for (const clause of view.ask('clauses')) {
      if (clause.optional && clause.accepted === undefined) view.fold(clause.id);
  }
  ```
- `unwrap-clause` يعيده كتلًا عادية؛ و`remove-clause` يحذفه مع محتواه.

## لغات متجاورة {#side-by-side-languages}

تضع الإضافة `languages` لغتين أو ثلاثًا في أعمدة متوازية، صفّ لكل فقرة، كما تُكتب العقود
ثنائية اللغة ([ADR 0067](en/adr/0067-language-columns.html)).

```js
view.run('split-languages', { languages: 'ar en', divider: true }); // المستند كله
view.run('split-languages', { languages: 'ar en', from: 'p1', to: 'p9', pair: true });
const { table } = view.ask('languages')[0]; // سجلّ لكل خلية: table، cell، lang، text، …
view.run('set-row-show', { table, show: 'ar' });   // لغة واحدة، و'all' فوق بعضها، وnull متجاورة
view.run('set-languages', { table, languages: 'ar en fr', gap: 'lg', widths: 'even' });
```

`set-row-show` مع `cell` يغيّر صفًّا واحدًا فقط.

`pair: true` يقرن المقاطع المتتالية المكتوبة بلغات مختلفة، ويُبقي الأسماء الأجنبية القصيرة مع
اللغة الرئيسية. حذف لغة عبر `set-languages` يحذف نص عمودها: إن لم يكن فارغًا فاستأذن المستخدم
أولًا.

## القوالب والفراغات {#templates-and-blanks}

- `view.stops([{ ref, from, to }, …])` يأخذ المستخدم بمفتاح Tab عبر أماكن يملؤها، كفراغات
  القالب.
- `ref` الخاص بالكتلة (`set-ref`) يسمّيها لتطبيقك: `view.ask('blocks', { ref })`،
  و`view.replaceWith(html, ref)`، و`view.revealBlock(ref)`.
- `PUT /v1/docs/<doc>` `{"copy_of": "<template>"}` ينشئ على الخادم مستندًا جديدًا من قالب.
