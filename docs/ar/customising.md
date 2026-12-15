# التخصيص {#customising}

كل ما في هذه الصفحة JavaScript وCSS فقط: لا Rust ولا إعادة بناء. لإضافة أنواع جديدة من المحتوى
أو أوامر جديدة إلى المحرك نفسه، راجع [كتابة إضافة](plugins.md). الألوان والمقاسات في صفحة
[السمات](theming.md).

## شريط الأدوات {#the-toolbar}

```html
<ed-editor toolbar></ed-editor>                                        <!-- المجموعة المعتادة -->
<ed-editor toolbar="bold italic underline | bullets numbers | undo redo"></ed-editor>
```

أو بجانب عرض (view) ركّبته بنفسك:

```js
import { toolbar, STANDARD } from '/shell/toolbar.js';

const bar = toolbar(view, document.getElementById('bar'), {
    items: [...STANDARD, '|', myItem],   // أسماء، أو '|' لفاصل، أو كائنات عناصر
    lang: 'en',
    words: { bold: 'Strong' },           // غيّر اسم أي عنصر
    rows: 'one',                         // 'one' | 'wrap' | 'scroll'
});
bar.refresh();                           // بعد أن تتغير حالتك أنت
bar.destroy();
```

العناصر المضمّنة (`ITEMS` في `shell/toolbar.js`): `undo` `redo` `painter` `block` `font` `size`
`line` `zoom` `find` `count` `bold` `italic` `underline` `strike` `code` `superscript`
`subscript` `color` `highlight` `link` `clear` `align-start` `align-center` `align-end`
`align-justify` `rtl` `ltr` `bullets` `numbers` `legal` `checks` `indent` `outdent` `quote`
`rule` `note` `notes-place` `page-break` `table` `picture` `symbols` `contents`.

`rows: 'one'` يُبقي الشريط صفًّا واحدًا مهما كان العرض، وينقل ما لا يتسع خلف زر «المزيد».
وعلى العنصر: `toolbar-rows="one"`. خاصيّتا العنصر `tools` و`toolWords` تقابلان الخيارين
`items` و`words`.

### عنصرك الخاص {#your-own-item}

العنصر كائن. يستدعي شريط الأدوات `on` و`can` بعد كل تغيير، ويمرّر لهما `view.look()`:

```js
const signatureLine = {
    name: 'signature-line',
    label: 'Signature line',                       // نص الزر وتلميحه
    icon: '<svg viewBox="0 0 16 16"><path d="M2 12h12"/></svg>', // اختياري، ويُنظَّف
    keys: 'Mod+Shift+L',                           // يظهر في التلميح فقط
    run: (view) => view.together(() => {
        view.run('insert-rule');
        view.run('insert-text', { text: 'Signature: ' });
    }),
    can: (view) => view.can('insert-rule'),        // يصبح باهتًا حين تكون false
    on: (look) => false,                           // يُبرَز حين تكون true
};
```

- `options: [[value, label], …]` يجعله قائمة منسدلة؛ وعندها تُرجع `on(look)` القيمة المعروضة،
  وتستلم `run(view, value)` القيمة المختارة.
- `input: 'color'` يجعله منتقي ألوان؛ وتستلم `run(view, color)` القيمة `0xRRGGBBAA` أو `null`.
- `look` هو `{ canUndo, canRedo, props, mixed, attrs, seen }`: `props` خصائص النص عند
  المؤشر (`bold` و`size` و`color` و`link`…)، و`attrs` خصائص الكتلة (`align` و`level` و`list`…)،
  و`mixed` الخصائص التي يحملها جزء من التحديد فقط، و`seen` كيف يظهر النص فعلًا
  (`{ bold, italic, underline, strike }`؛ فالعنوان يظهر عريضًا حتى لو لم يقل نصه ذلك).
  أبرِز الأزرار بحسب `seen`.

### شريط أدواتك من الصفر {#your-own-toolbar-from-scratch}

لا تحتاج إلى شريط أدوات الواجهة (shell) أصلًا. أي واجهة تستطيع التحكم بالمحرر بأربعة استدعاءات:

```js
const button = document.querySelector('#bold');
button.onclick = () => view.run('toggle-bold');
view.onChange(() => {
    const look = view.look();
    button.classList.toggle('on', look.seen.bold === true);
    button.disabled = !view.can('toggle-bold');
});
```

الملف `shell/index.html` في المستودع شريط أدوات أكبر مصنوع يدويًا، يمكنك النسخ منه.

## القوائم {#menus}

```html
<ed-editor menus></ed-editor>
```

```js
import { menus, SLASH, CONTEXT } from '/shell/menus.js';

const menu = menus(view, {
    picked: ['bold', 'italic', 'link'],        // الشريط الصغير فوق النص المحدد
    slash: [...SLASH, '|', myItem],             // القائمة عند '/' وعند '+' بجانب الكتلة
    context: [...CONTEXT],                      // النقر بالزر الأيمن
    plus: false,                                // بلا '+' بجانب الكتل
    greyed: true,                               // اعرض المدخلات غير المتاحة باهتة بدل إخفائها
});
menu.destroy();
```

الأجزاء وقيمها الافتراضية: `picked` (`PICKED`)، و`slash` (`SLASH`)، و`block` (`BLOCK`، المقبض
بجانب الكتلة)، و`context` (`CONTEXT`)، و`table` (`TABLE`، شريط عند الجدول الذي فيه المؤشر)،
و`picture` (`PICTURE`)، و`grips: { row, column, table, cell }` (`ROW_GRIP` و`COLUMN_GRIP`
و`TABLE_GRIP` و`CELL_GRIP`). القيمة `false` تُطفئ الجزء.

المُدخل اسمٌ من `ENTRIES`، أو اسم عنصر من شريط الأدوات، أو `'|'`، أو `{ heading: 'Insert' }`، أو
كائن `{ name, label, run(view), can?(view), icon?, keys?, items? }`. الخاصية `items` تفتح قائمة فرعية؛
و`panel(view, { rect, anchor, close, dir })` بدل `run` تفتح لوحة من صنعك (منتقي ألوان مثلًا)
في مكان المُدخل.

كل قائمة تحمل `data-list` (`context` و`slash` و`plus` و`block` و`row-grip`…) و`data-depth`
لتستعملهما في CSS.

## المفاتيح {#keys}

`view.onKey = (event) => true` يستلم المفتاح قبل المحرر؛ أرجِع `true` إن عالجته:

```js
view.onKey = (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key === 's') {
        save(view.snapshot());
        return true;
    }
    return false;
};
```

اختصارات المحرر المضمّنة مسرودة في [الواجهة البرمجية: المفاتيح](api.md#keyboard).

## الكلمات واللغات {#words-and-languages}

كلمات المحرر نفسه (التلميحات والقوائم ونوافذ الحوار) متاحة بالإنجليزية والعربية. تُقرأ `lang`
(`en` أو `ar`) من الخيار `lang`، أو من أقرب سمة `lang` في الصفحة. **أي قيمة أخرى تعود إلى
العربية**، فلأي لغة أخرى مرّر `lang: 'en'` مع كلماتك أنت:

```js
import { WORDS as BAR } from '/shell/toolbar.js';
import { WORDS as MENU } from '/shell/menus.js';
import { WORDS as VIEW } from '/shell/editor.js';

const fr = { bold: 'Gras', italic: 'Italique', undo: 'Annuler' /* … */ };
await mount(host, { lang: 'en', words: { copy: 'Copier', paste: 'Coller' } });
toolbar(view, bar, { lang: 'en', words: fr, dir: 'ltr' });
menus(view, { lang: 'en', words: fr });
```

`Object.keys(BAR.en)` (ومثله `MENU.en` و`VIEW.en` و`WORDS.en` في `find.js` و`ruler.js`) يسرد
كل مفتاح يحتاج إلى ترجمة. يُقرأ شريط الأدوات والقوائم من اليمين إلى اليسار حين تكون `lang` هي `ar`،
و`dir` يتجاوز ذلك.

التلميحات: اضبط `view.tooltips` قبل إنشاء الأشرطة. إن لم تضبطها رسم المحرر تلميحاته بنفسه
(`.ed-tip`)؛ والقيمة `false` تستعمل `title` الخاص بالمتصفح؛ والدالة `(element, words, keys)`
تترك لتطبيقك عرضها (وتُستدعى ثانيةً بـ `(element, null)` لإخفائها).

## محرر يقدّم أقل {#an-editor-that-offers-less}

**ملف التعريف (profile)** يُطفئ إضافات (plugins) لمحرر واحد. فلا تعمل أوامرها، ولا تستطيع الكتابة
أو اللصق إنشاء محتواها، ويُدخل ملف Word ذلك المحتوى فقرات عادية. أما المستند الذي يحوي هذا المحتوى
من قبل فيبقى يعرضه.

```js
await mount(host, { profile: 'text' });   // نص، وعناوين، وقوائم، واقتباسات، وروابط
await mount(host, { profile: 'plain' });  // فقرات بتنسيق فقط
await mount(host, { profile: 'pages' });  // لا كتابة؛ ضع الحقول واملأها على صفحات ثابتة
await mount(host, { without: ['table', 'image', 'comment'] });
```

أسماء الإضافات: `table` و`image` و`field` و`clause` و`rule` و`comment` و`suggest` و`note`
و`heading` و`list` و`quote` و`marks` و`paste` و`editing` و`paragraph`. اضبط `hint` أو
`placeholder` لعرض نص مساعد رمادي في فقرة فارغة أو مستند فارغ.

## أشياء تُسحب من واجهتك {#things-dragged-in-from-your-ui}

يمكن سحب قائمة بجانب الصفحات (حقول، بنود، مقتطفات) وإفلاتها عليها. الإفلات يشغّل أمرًا في
موضع وقوعه:

```js
import { DRAGGED } from '/shell/editor.js';

chip.draggable = true;
chip.addEventListener('dragstart', (event) => {
    event.dataTransfer.setData(DRAGGED, JSON.stringify({
        name: 'insert-field',
        args: { name: 'Buyer', type: 'text', width: 150 * 64, height: 18 * 64 },
        float: 'auto',
    }));
});
```

لا يُشغَّل من الإفلات إلا الأوامر التي تُدرج شيئًا (`insert-field` و`insert-image`
و`insert-clause` و`insert-table` و`insert-rule`)؛ و`mount(host, { droppable: [...] })` يسمح
بغيرها. و`view.putAt(page, x, y, { name, args, float })` يفعل الشيء نفسه من الكود.

## مقابضك وفقاعاتك ولوحاتك {#your-own-handles-bubbles-and-panels}

تكشف الواجهة (shell) المواضع التي تستعملها، فتستطيع رسم واجهتك الخاصة فوق الصفحات:

- `view.boxOf(record)` يحوّل أي سجل فيه `page, x, y, width, height` إلى بكسلات النافذة.
- `view.picked()` و`view.where()` و`view.pickedText()` و`view.before()` تصف التحديد.
- `view.onBlockHandle = (info) => …` يضع مقبضك مكان المقبض الذي بجانب الكتل؛
  و`view.carryBlock(event, block)` يسحب كتلة من مقبضك.
- `view.onLinkBox` و`view.askLink` و`view.onField` و`view.onComment` و`view.onChip` تسلّم
  التفاعلات المقابلة لتطبيقك.

[مرجع الواجهة البرمجية](api.md) يسردها كلها.
