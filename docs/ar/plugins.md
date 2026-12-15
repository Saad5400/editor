# كتابة إضافة {#writing-a-plugin}

كل ما يقدر عليه المحرر هو إضافة (plugin). لتضيف نوعًا من الكتل، أو نمطًا للنص، أو أمرًا، أو
سؤالًا، تكتب حزمة Rust صغيرة (crate) وتبني المحرر بها. تبني هذه الصفحة إضافة من الصفر: فقرة
**تنبيه** (callout)، وهي مربع ملوّن بشريط على جانبه، وعلامة تنسيق **مصطلح** (term) تُظهر
المصطلحات المعرَّفة بخط عريض وأزرق، مع أمر لكل منهما وسؤال يسرد فقرات التنبيه.

إن كنت تحتاج فقط إلى أزرار أو عناصر قوائم جديدة تجمع أوامر موجودة، فلا حاجة إلى إضافة:
انظر [التخصيص](customising.md).

## كيف تعمل الإضافات {#how-plugins-work}

- الإضافة حزمة تعتمد على `ed-api` (وعلى إضافة أخرى إن استعملت أسماءها). تنفّذ `Plugin`
  وتسجّل ما تأتي به عبر `Registrar`.
- كل شيء معروف **باسمه**: العقد، والسمات، والخصائص، والأوامر، والأسئلة. إذا سجّلت إضافتان
  الاسم نفسه فشل بناء السجلّ.
- **المنتج** (product) هو قائمة الإضافات التي يُبنى بها محرر واحد (`products/clm` هو الافتراضي).
  الإضافات تُترجَم مع المحرر، ولا تُحمَّل أثناء التشغيل، لذا يطبّق كل متصفح والخادم و
  CLI القواعد نفسها.
- شيفرة الإضافة نفسها تعمل في المتصفح (wasm) وعلى الخادم مباشرة. لهذا يجب أن تكون حتمية:
  لا ساعة، ولا عشوائية، ولا أعداد عشرية، ولا اعتماد على ترتيب المرور في `HashMap`.

## الإضافة كاملة {#the-plugin-whole}

`Cargo.toml`:

```toml
[package]
name = "my-plugin-callout"
version = "0.1.0"
edition = "2024"

[dependencies]
ed-api = { git = "https://github.com/Saad5400/editor" }
ed-plugin-paragraph = { git = "https://github.com/Saad5400/editor" }
```

`src/lib.rs` (تُرجِم على `main` وقت كتابة هذه الصفحة):

```rust
use std::sync::Arc;

use ed_api::display::Color;
use ed_api::model::AttrValue;
use ed_api::{
    Applied, Args, AttrSpec, CommandError, Name, Plugin, PropSpec, RegisterError, Registrar, Scope, Told,
    Tx, ValueType, attr_key, prop_key, text_nodes,
};
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "callout";
pub const CALLOUT: &str = "callout";
pub const TERM: &str = "term";
/// يجعل فقرة المؤشر فقرة تنبيه، أو يعيدها فقرة عادية.
pub const TOGGLE_CALLOUT: &str = "toggle-callout";
/// يعلّم الكلمات المحدّدة مصطلحًا معرَّفًا، أو يزيل العلامة.
pub const TOGGLE_TERM: &str = "toggle-term";
/// كل فقرات التنبيه: `text`، وموضعها على الصفحات.
pub const CALLOUTS: &str = "callouts";

pub struct Callout;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Callout)
}

fn is_callout(node: &ed_api::model::Node) -> bool {
    node.attr(attr_key(&Name::new(CALLOUT))) == Some(&AttrValue::Bool(true))
}

fn toggle_callout(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    let Some(node) = tx.head().and_then(|(id, _)| tx.doc().node(id)) else {
        return Ok(Applied::NotApplicable);
    };
    let value = (!is_callout(&node)).then_some(AttrValue::Bool(true));
    tx.set_attr(node.id(), attr_key(&Name::new(CALLOUT)), value)?;
    Ok(Applied::Yes)
}

fn toggle_term(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    let spans: Vec<_> = tx.spans().into_iter().filter(|(_, from, to)| to > from).collect();
    if spans.is_empty() {
        return Ok(Applied::NotApplicable);
    }
    let key = prop_key(&Name::new(TERM), true);
    for (node, from, to) in spans {
        tx.set_props(node, from, to, vec![(key, Some(AttrValue::Bool(true)))])?;
    }
    Ok(Applied::Yes)
}

fn callouts(doc: &ed_api::model::Document, _: &Args) -> Vec<Told> {
    text_nodes(doc)
        .into_iter()
        .filter(|id| doc.node(*id).is_some_and(|node| node.is_live() && is_callout(&node)))
        .map(|id| {
            let text = doc.text(id).unwrap_or_default();
            Told { at: Some((id, 0)), ..Told::from(Args::new().with("text", AttrValue::Str(Arc::from(text))))}
        })
        .collect()
}

impl Plugin for Callout {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(paragraph::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let on = Scope::Only(vec![Name::new(paragraph::NODE)]);
        r.attr(AttrSpec { name: Name::new(CALLOUT), value: ValueType::Bool, on })?;
        r.prop(PropSpec { name: Name::new(TERM), value: ValueType::Bool, inherits: true, on: Scope::Everywhere })?;
        r.block_style(|node, style| {
            if is_callout(node) {
                style.fill = Some(Color(0xFFF4_E5FF));
                style.barred = Some((Color(0xF08C_00FF), ed_api::base::Au(0)));
            }
        });
        r.text_style(|props, style| {
            if props.get(prop_key(&Name::new(TERM), true)) == Some(&AttrValue::Bool(true)) {
                style.bold = true;
                style.color = Color(0x1C7E_D6FF);
            }
        });
        r.command(&Name::new(TOGGLE_CALLOUT), |tx, _| toggle_callout(tx))?;
        r.command(&Name::new(TOGGLE_TERM), |tx, _| toggle_term(tx))?;
        r.answer(&Name::new(CALLOUTS), callouts)?;
        Ok(())
    }
}
```

ما يفعله كل جزء:

- **`attr`** يضيف سمة للكتلة (هنا للفقرات فقط). **`prop`** يضيف خاصية للنص؛
  و`inherits: true` تعني أن النص المكتوب بجانبه يحملها معه، كالخط العريض.
- **`block_style`** و**`text_style`** يحددان الشكل. يستدعي التخطيط (layout) دوال الأنماط في كل
  إضافة لكل كتلة ولكل مقطع من النص، والكلمة الأخيرة للإضافات المتأخرة.
- **`command`** دالة تعمل على معاملة (transaction) `Tx`. تقرأ المستند (`tx.doc()`)، أو المؤشر
  (`tx.head()`)، أو التحديد (`tx.spans()`)، وتغيّره عبر `tx`، وتجيب بـ
  `Applied::Yes` أو `Applied::NotApplicable`. كل ما تفعله معاملة واحدة: خطوة تراجع واحدة،
  تُرسَل إلى الخادم مرة واحدة، وتُرفَض كلها إن كان دور المستخدم لا يسمح بجزء منها.
- **`answer`** سؤال. السجلّ `Told` الذي فيه `at` يضيف إليه التخطيط `page` و`x` و`y` و`width`
  و`height`، ليضع المتصفح أشياء بجانبه.

مثال حقيقي لكل منها: `plugins/rule` (90 سطرًا، الأصغر)، و`plugins/marks` (خصائص النص)،
و`plugins/table` (تخطيط خاص به)، و`plugins/field` (كائنات داخل السطر)،
و`plugins/comment` (نطاقات فوق النص).

## ابنِ محررًا بها {#build-an-editor-with-it}

أنشئ حزمة منتج تسرد إضافاتك بجانب الإضافات القياسية، وحزمة wasm تصدّره:

```rust
// my-editor-wasm/src/lib.rs   (crate-type = ["cdylib", "rlib"])
use std::sync::Arc;

use ed_api::Plugin;

pub fn plugins() -> Vec<Arc<dyn Plugin>> {
    let mut all = ed_product_clm::plugins();
    all.push(my_plugin_callout::plugin());
    all
}

ed_bind_wasm::export!(plugins, ed_product_clm::blank, ed_product_clm::blank_by, ed_product_clm::seated);
```

الوسائط الأربعة هي: قائمة الإضافات، ومستند فارغ، ومستند فارغ بدأه كاتب معيّن، وسياسة الوصول
لاسم دور. هنا أعدنا استعمال الثلاثة الأخيرة من المنتج الافتراضي؛ اكتب `seated` خاصًّا بك لتعرّف
أدوارًا أخرى (انظر `products/clm/src/lib.rs`). اعتمد على
`wasm-bindgen = "=0.2.130"` (النسخة التي بُنيت بها الواجهة (shell)).

ابنِه للمتصفح. الملف `shell/mount.js` يستورد `./pkg/ed_clm_wasm.js`، فأبقِ اسم الملف
هذا كما هو:

```bash
cargo build --release --target wasm32-unknown-unknown -p my-editor-wasm
wasm-bindgen --target web --out-dir shell/pkg --out-name ed_clm_wasm \
    target/wasm32-unknown-unknown/release/my_editor_wasm.wasm
wasm-opt -Oz shell/pkg/ed_clm_wasm_bg.wasm -o shell/pkg/ed_clm_wasm_bg.wasm   # اختياري، −20 %
```

ثم استعملها كأي ميزة مدمجة:

```js
view.run('toggle-callout');
view.ask('callouts');                          // [{ text, page, x, y, width, height }]
toolbar(view, bar, { items: [...STANDARD, '|', {
    name: 'term', label: 'Term', run: (v) => v.run('toggle-term'), can: (v) => v.can('toggle-term'),
}] });
```

إن كنت تشغّل الخادم أو `editor-cli` أيضًا، فابنِهما من قائمة الإضافات نفسها، وإلا فسيرفضان ما
تكتبه إضافتك (أو يرسمانه خطأً).

## ما يمكن للإضافة تسجيله {#what-a-plugin-can-register}

| لكي | دالة `Registrar` | انظر |
| --- | --- | --- |
| تضيف نوعًا من العقد (node) | `node` (المحتوى والمجموعات) | `plugins/heading` |
| تخطّط عقدة | `text_layout` للنص في أسطر، و`layout` لما سواه | `plugins/paragraph`، `plugins/table` |
| تضيف سمة لكتلة أو خاصية لنص | `attr`، `prop` | `plugins/paragraph`، `plugins/marks` |
| تحدد شكلها | `block_style`، `text_style`، `node_text_style` | `plugins/marks` |
| تضيف أمرًا | `command` | كل الإضافات |
| تعمل قبل أمر إضافة أخرى | `before` (أول من يجيب بـ `Yes` يفوز) | `plugins/list`: Tab، و`1.` + مسافة |
| تجيب عن سؤال | `answer` | `plugins/field` |
| تُبقي المستند سليمًا بعد أي تغيير | `normaliser`؛ و`filter` يرفض تغييرًا | `plugins/table`، `plugins/document` |
| ترقّم الأشياء | `labels` | `plugins/list`، `plugins/clause` |
| ترسم على كل صفحة، أو تحجز فيها مساحة | `furniture`، `room`، `stands`، `sheet` | `plugins/document` |
| تربط شيئًا بالنص | `range`؛ و`lays_over` لتلوينه | `plugins/comment` |
| تتيح لمستخدم واحد طيّ محتوى | `folds` | `plugins/clause` |
| تغذّي مخرجات Word وPDF | `grid`، `page_ends`، `title`، `leads` | `plugins/table`، `plugins/heading` |
| تنسخ وتلصق كما هي | `carries` | `plugins/clause`، `plugins/field` |
| تحفظ حالة بجانب المستند | `state` | `tools/testkit` |

تعليق التوثيق على كل دالة في `crates/api/src/registry.rs` يذكر بالضبط ما تَعِد به.

## قواعد تلتزم بها الإضافة {#rules-a-plugin-lives-by}

- **الأسماء هي الواجهة.** صدّرها ثوابت، ووثّق وسائط كل أمر في تعليق توثيق فوق ثابته:
  صفحة [الأوامر](commands.md) تحيل القرّاء إلى هناك.
- **أجب من المستند وحده.** المدخل نفسه يعطي المخرج نفسه، في المتصفح وعلى الخادم.
- **لا تثق أبدًا بالقيم المخزّنة.** قد يكون برنامج آخر أو نسخة أخرى كتب أي شيء في سمة:
  قيّد القيمة، وتحقق منها، واستعمل بديلًا (انظر كيف يقرأ `plugins/table` العرض).
- **لا انهيار (panic).** `unwrap` و`expect` والفهرسة والحساب غير المتحقَّق منه أخطاء فحص
  خارج الاختبارات. أرجِع `NotApplicable` أو خطأً بدلًا منها.
- **اختبر القصة.** في `products/clm/tests/pages.rs` يوجد `World` (مستند ومحرر وصفحات
  بخطوط حقيقية) لتكتب اختبار الميزة قصةً: افعل، انظر، تراجع. ثم اكسر شيفرتك مرة وشاهد
  الاختبار يفشل.

## إضافة إضافة إلى هذا المستودع {#adding-a-plugin-to-this-repository}

1. `plugins/<name>/` فيه `Cargo.toml` (انسخه من `plugins/rule`) و`src/lib.rs`.
2. أضفها إلى `members` و`[workspace.dependencies]` في ملف `Cargo.toml` الجذري.
3. أضفها إلى `LAYERS` في `tools/xtask/src/main.rs` مع ما يجوز لها الاعتماد عليه.
4. أضفها إلى `plugins()` في `products/clm/src/lib.rs`. الترتيب مهم: دوال الأنماط المتأخرة
   تفوز، وخطافات `before` المتقدمة تعمل أولًا.
5. اكتب اختبارها، وسجلّ قرار (ADR) إن كانت تحسم أمرًا، وأعد توليد قائمة الأوامر:
   `cargo run -q -p ed-product-clm --example commands > docs/commands.md`.

## جانب المتصفح ليس إضافة {#the-browser-side-is-not-a-plugin}

تغيير سلوك المحرر في المتصفح (الرسم، والمفاتيح، والفأرة) من شأن الواجهة (shell):
`shell/editor.js` و`shell/mount.js`. هما وحدتان عاديتان: عدّل وأعد التحميل. أما ما يغيّر
**المستند** فمكانه إضافة، ليتفق الخادم وكل صفحة أخرى.

سجلّ السؤال عن كائن داخل السطر يستعمل `Told { object: true, at: Some((node, offset)), .. }`؛
وموضع نصّي عند الإزاحة نفسها يستعمل `object: false`؛ والسجلّ عن عقدة كاملة يستعمل `of`.
ويحسب المتصفح الصفحة والإحداثيات من ذلك.
