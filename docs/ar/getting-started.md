# البدء {#getting-started}

تضع هذه الصفحة المحرر على صفحة ويب، ومعه شريط الأدوات (toolbar)، في نحو خمس دقائق. لا تحتاج إلى
خادم ولا إلى أداة تجميع (bundler).

## 1. احصل على الملفات {#1-get-the-files}

لا توجد حزمة npm بعد. ابنِ المحرك من المستودع:

```bash
git clone https://github.com/Saad5400/editor && cd editor
cargo install wasm-bindgen-cli --version 0.2.130   # مرة واحدة؛ يجب أن تطابق Cargo.toml
cargo xtask web                                    # يبني shell/pkg و shell/spell-pkg
```

يثبّت Rust نفسه من `rust-toolchain.toml` عند أول أمر `cargo`. أو تجاوز البناء وانسخ `shell/` من
[موقع التوثيق](https://saad5400.github.io/editor/)، فهو يقدّم نسخة مبنية جاهزة.

قدّم هذه المجلدات من موقعك، بعضها بجانب بعض:

| المجلد | المحتوى | متى تحتاجه |
| --- | --- | --- |
| `shell/` | وحدات JavaScript و`shell/pkg/` (المحرك، نحو 4 MB، و1.4 MB بعد الضغط بـ gzip) | دائمًا |
| خطوطك | ملفات `.ttf`/`.otf` التي تُكتب بها الصفحات | دائمًا |
| `shell/spell-pkg/`، `dictionaries/` | التدقيق الإملائي (القاموس العربي 7 MB) | مع `spelling` فقط |

قدّم ملفات `.wasm` بالنوع `application/wasm`. يكفي أي خادم ملفات ثابتة:
تشغيل `python3 -m http.server 8000` من جذر المستودع يكفي للتجربة.

## 2. ضعه على صفحة {#2-put-it-on-a-page}

أسرع طريقة هي العنصر `<ed-editor>`. يعمل في HTML العادي وفي Vue وReact وSvelte وفي أي شيء آخر
يعرض HTML.

```html
<!doctype html>
<html lang="en">
<body style="margin: 0">
    <script type="module" src="/shell/element.js"></script>
    <ed-editor toolbar menus style="height: 100vh"
        fonts='[{"family": "Crimson Text", "url": "/fonts/CrimsonText-Regular.ttf"},
                {"family": "Amiri", "url": "/fonts/Amiri-Regular.ttf"}]'></ed-editor>
</body>
</html>
```

يجب أن يكون للعنصر ارتفاع، لأنه يُمرَّر من داخله. تحدد السمة `lang` على الصفحة (أو على العنصر) لغة
كلمات المحرر نفسه: `en` أو `ar`. ويحدد اتجاه الصفحة الجهة التي تبدأ منها الورقة: ضع `dir="rtl"` على
الصفحة للمستندات العربية.

## 3. تحدّث إليه {#3-talk-to-it}

انتظر الحدث `ready`، ثم استخدم الكائن `view`:

```js
const editor = document.querySelector('ed-editor');
editor.addEventListener('ready', ({ detail: { view } }) => {
    view.bring('<h1>Service agreement</h1><p>This agreement is made between…</p>');
    view.run('toggle-bold');                      // أمر
    console.log(view.ask('blocks'));              // سؤال
    view.onChange(({ docChanged }) => docChanged && save(view.snapshot()));
});
```

- `view.run(name, args)` يغيّر المستند. كل تغيير خطوة تراجع واحدة.
- `view.ask(name, args)` يقرأ المستند ويجيب بمصفوفة من السجلات.
- `view.onChange(fn)` يُستدعى بعد كل تغيير، ويعيد دالة توقف الاستماع.

كل الأوامر (commands) والأسئلة (`ask`) مذكورة في [الأوامر](commands.md)، وواجهة JavaScript كاملة في
[مرجع الواجهة البرمجية](api.md).

## 4. الحفظ والفتح {#4-save-and-load}

دون خادم، يعيش المستند في الصفحة. احفظه بايتات وافتحه لاحقًا:

```js
const bytes = view.snapshot();                  // Uint8Array: خزّنه في أي مكان
editor.snapshot = bytes;                        // اضبطه قبل إضافة العنصر إلى الصفحة
```

ومفيد أيضًا: `view.html()` (HTML مع التنسيق)، و`view.text()` (نص خام)، و`await view.bringWord(file)`
لقراءة ملف `.docx`. يصنع الخادم أو [`editor-cli`](cli.md) ملفات PDF وWord؛ انظر
[Word وPDF](files.md).

لكي يكتب عدة أشخاص المستند نفسه، أضف خادمًا: انظر [الكتابة المشتركة](collaboration.md).

## دون العنصر {#without-the-element}

`mount()` هي الشيء نفسه في صورة دالة، حين تريد أن تضع كل جزء بنفسك:

```js
import { mount } from '/shell/mount.js';
import { toolbar } from '/shell/toolbar.js';

const host = document.getElementById('pages');    // يجب أن يكون له ارتفاع
const { view } = await mount(host, {
    fonts: [{ family: 'Crimson Text', url: '/fonts/CrimsonText-Regular.ttf' }],
    lang: 'en',
    placeholder: 'Start writing…',
});
toolbar(view, document.getElementById('bar'), { lang: 'en' });
```

الملف `shell/plain.html` في المستودع هو أصغر صفحة تعمل، و`shell/demo.html` هو الواجهة كاملة.

## الخطوط {#fonts}

يقيس المحرك النص بنفسه، لذا يحتاج إلى ملفات الخطوط، لا إلى أسماء خطوط CSS.

- أعطِ مدخلًا واحدًا لكل ملف: `{ family, url, bold?, italic?, fallback?, weight?, boldWeight? }`.
- الخطوط المعلَّمة بـ `fallback: true` (أو أول عائلة إن لم توجد) تُحمَّل فورًا، وتُستخدم للحروف التي
  لا يملكها خط ما. أما بقية العائلات فتُحمَّل حين يستخدمها المستند أول مرة
  (`loadFonts: 'all'` يحمّل كل شيء من البداية).
- العائلة التي ليس لها إلا ملف عادي تُظهر الغامق والمائل مع ذلك: يرسمها المحرك أثقل أو مائلة،
  بالشكل نفسه على الشاشة وفي PDF.
- الخط المتغير ملف واحد: حدّد أي وزن هو العادي وأيها الغامق،
  `{ family: 'Readex Pro', url, weight: 300, boldWeight: 600 }`.
- إن كان خادم أو `editor-cli` يصنع ملفات PDF للمستندات نفسها، فأعطه **ملفات الخطوط نفسها**،
  وإلا انكسرت الأسطر في مواضع مختلفة.

## القراءة فقط، والهواتف، وخيارات أخرى {#read-only-phones-and-other-options}

```js
view.setEditable(false);                 // للقراءة فقط، مهما كان دور المستخدم
await mount(host, { reading: 'auto' });  // الشاشات الضيقة تحصل على عمود قراءة واحد
await mount(host, { profile: 'text' });  // ميزات أقل: لا جداول ولا صور ولا حقول…
```

بقية خيارات `mount` (رفع الصور، وصفحة الغلاف، والتكبير، وحجم الصفحة) موجودة في
[مرجع الواجهة البرمجية](api.md#mount-options).
