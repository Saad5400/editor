# السمات {#theming}

ما يقع **على** الصفحة (النص والجداول وألوان الصفحة نفسها) جزء من المستند وخطوطه. أما كل ما ترسمه
الواجهة (shell) **حولها** (شريط الأدوات، والقوائم، والمقابض، والتلميحات، وألوان المؤشر والتحديد) فيأخذ
ألوانه ومقاساته وخطوطه من خصائص CSS المخصّصة (custom properties). اضبطها على أي عنصر يحتوي المحرر.

## شريط أدوات داكن في ستة أسطر {#a-dark-toolbar-in-six-lines}

```css
ed-editor {
    --ed-bar-back: #1f2329;  --ed-bar-ink: #e9ecef;  --ed-bar-line: #343a40;
    --ed-bar-hover: #2b3036; --ed-bar-on: #364fc7;   --ed-bar-on-line: #4c6ef5;
    --ed-list-back: #1f2329; --ed-list-ink: #e9ecef; --ed-list-on: #2b3036;
    --ed-tip-back: #000;     --ed-tip-ink: #fff;
}
```

في [ساحة التجربة](playground/index.html) مفتاح لتبديل السمة يضبط هذه القيم، لتراها حيّة.

## المتغيرات {#the-variables}

القيم الافتراضية بين قوسين حين تكون مقاسات ثابتة؛ أما الألوان فافتراضيها سمة رمادية فاتحة.

| الجزء | المتغيرات |
| --- | --- |
| شريط الأدوات والأشرطة الصغيرة | `--ed-bar-back`، `--ed-bar-ink`، `--ed-bar-line`، `--ed-bar-hover`، `--ed-bar-on` (زر مُبرَز)، `--ed-bar-on-line`، `--ed-bar-field` (القوائم المنسدلة)، `--ed-bar-focus`، `--ed-bar-size` (مقاس الزر)، `--ed-bar-round`، `--ed-bar-gap`، `--ed-bar-pad`، `--ed-bar-font` |
| الأشرطة العائمة والنوافذ المنبثقة | `--ed-float-back`، `--ed-float-pad` (3px 4px)، `--ed-float-radius` (8px)، `--ed-float-shadow` |
| القوائم واللوائح | `--ed-list-back`، `--ed-list-ink`، `--ed-list-line`، `--ed-list-on` (المُدخل المُبرَز)، `--ed-list-hover`، `--ed-list-shadow`، `--ed-list-font`، `--ed-list-radius` (8px)، `--ed-list-width` (190px حدًّا أدنى)، `--ed-list-pad` (4px)، `--ed-list-gap` (8px)، `--ed-list-item-height`، `--ed-list-item-pad` (6px 10px)، `--ed-list-item-radius` (6px)، `--ed-list-icon-size` (16px)، `--ed-list-icon`، `--ed-list-keys` |
| عناوين القوائم | `--ed-list-heading-pad`، `--ed-list-heading-font`، `--ed-list-heading-ink`، `--ed-list-heading-case` |
| مقابض الجداول | `--ed-table-grip`، `--ed-table-grip-ink`، `--ed-table-grip-on`، `--ed-table-grip-on-ink`، `--ed-table-grip-size` (10px)، `--ed-table-grip-length` (من 0.05 إلى 1 من الصف أو العمود)، `--ed-table-grip-radius` (4px)، `--ed-table-grip-icon-size` (0px: بلا نقاط)، `--ed-table-corner-size`، `--ed-table-cell-grip-size` (12px)، `--ed-table-add`، `--ed-table-add-font`، `--ed-table-add-size` (12px)، `--ed-table-pick` (إطار الخلايا المحددة) |
| مقبض الكتلة و`+` | `--ed-grip-gap` (6px)، `--ed-grip-width` (14px)، `--ed-grip-height` (18px)، `--ed-grip-back`، `--ed-grip-ink`، `--ed-grip-hover`، `--ed-grip-radius` (3px)، `--ed-grip-rest` (الشفافية في السكون، 0.55)، `--ed-plus-width` (16px)، `--ed-plus-height` (18px)، `--ed-plus-ink`، `--ed-plus-font` |
| ما يقف عليه المقبض و`+` | `--ed-block-handle-back`، `--ed-block-handle-border` (قيمة `border` كاملة)، `--ed-block-handle-radius` (6px)، `--ed-block-handle-shadow` |
| الكتلة المسحوبة | `--ed-carry-ghost-back`، `--ed-carry-ghost-border`، `--ed-carry-ghost-radius`، `--ed-carry-ghost-shadow`، `--ed-carry-ghost-opacity` |
| الصفحات | `--ed-page-radius`، `--ed-page-shadow` (على الشاشة فقط) |
| المؤشر والتحديد | `--ed-caret` (أسود)، `--ed-selection`، `--ed-selection-text`، `--ed-cells-picked` |
| التدقيق الإملائي | `--ed-spell-color` (أحمر) |
| التلميحات | `--ed-tip-back`، `--ed-tip-ink`، `--ed-tip-line`، `--ed-tip-radius` (6px)، `--ed-tip-shadow`، `--ed-tip-font`، `--ed-tip-keys` |
| البحث والاستبدال | `--ed-find-back`، `--ed-find-ink`، `--ed-find-line`، `--ed-find-accent`، `--ed-find-accent-ink`، `--ed-find-hover`، `--ed-find-radius` (10px)، `--ed-find-shadow`، `--ed-find-font`، `--ed-find-pad` (8px)، `--ed-find-gap` (6px)، `--ed-find-item-height` (28px)، `--ed-find-item-radius` (6px)، `--ed-find-field-width` (190px) |
| المسطرة | `--ed-ruler-back`، `--ed-ruler-ink`، `--ed-ruler-accent`، `--ed-ruler-margin`، `--ed-ruler-font` |
| الحقول وأطر الصور | `--ed-field-over`، `--ed-field-frame` (أقواس الزوايا)، `--ed-frame-line`، `--ed-field-carried`، `--ed-field-carried-opacity`، `--ed-drop-chip`، `--ed-drop-chip-line`، `--ed-drop-caret` |
| الشارات بجانب الكتل | `--ed-chip-size` (22px)، `--ed-chip-gap` (8px)، `--ed-chip-back`، `--ed-chip-ink`، `--ed-chip-hover`، `--ed-chip-radius`، `--ed-chip-shadow`، `--ed-chip-icon-size` (12px) |
| كلمات تُعرض في مكانها (`view.standIn`) | `--ed-stand-in-ink`، `--ed-stand-in-back`، `--ed-stand-in-struck-ink`، `--ed-stand-in-struck-back` |

## الأصناف والأجزاء {#classes-and-parts}

حين لا يكفي متغير، نسّق العناصر مباشرة:

- `.ed-host` منطقة التمرير، و`.ed-page` كل صفحة.
- `.ed-bar` شريط الأدوات؛ وكل زر يحمل `data-item="<name>"`.
- `.ed-list` قائمة، تحمل `data-list` (`context` و`slash` و`plus` و`block` و`row-grip`
  و`column-grip` و`table-grip` و`cell-grip`) و`data-depth`؛ والصنف `ed-list-<kind>` أيضًا.
- `.ed-tip` تلميح، و`.ed-cells-picked` إطار الخلايا المحددة،
  و`.ed-at-table` شريط الجدول.
- مقبض الكتلة و`+` الخاص به وخلفيتهما تحمل `part="grip"` و`part="plus"`
  و`part="block-handle"`.

يضيف شريط الأدوات والقوائم وسم `<style>` خاصًّا بهما مرة واحدة إلى المستند (أو إلى جذر الظل
(shadow root) الذي هما فيه)، فيعملان داخل shadow DOM أيضًا.
