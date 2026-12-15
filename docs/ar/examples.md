# الأمثلة {#examples}

كل مثال صفحة HTML صغيرة واحدة. افتحها ثم اقرأ مصدرها: كل ما تفعله موجود في ذلك الملف وحده
(إضافة إلى `examples/fonts.js`، قائمة الخطوط المشتركة بينها). تحمّل الأمثلة المحرك المبني نفسه الذي
تحمّله [ساحة التجربة](playground/index.html).

| المثال | ما يعرضه |
| --- | --- |
| [تضمين بأقل قدر](examples/minimal.html) | `mount()` على `div`، وثلاثة أزرار HTML عادية تشغّل `run` و`look` و`count` |
| [عناصر خاصة في شريط الأدوات](examples/toolbar-item.html) | شريط الأدوات الجاهز مع زر، ومفتاح إبراز (`on`)، وقائمة منسدلة من صنعك |
| [الصفحات وPDF](examples/pages.html) | مقاس الصفحة، والاتجاه، والهوامش، وأرقام الصفحات، وترويسة، ومصغّرات، وعمود القراءة، والطلب الذي يحوّله `editor-cli` إلى PDF |
| [ملفات Word](examples/word.html) | فتح ملف `.docx` مستندًا جديدًا بإعدادات صفحاته؛ والحفظ بصيغة HTML ونص |
| [أمر من صنعك](examples/custom-command.html) | عدة أوامر في خطوة تراجع واحدة، على شريط الأدوات، وفي قائمة `/`، وعلى مفتاح |

النوع الجديد من المحتوى (عقدة، أو علامة تنسيق، أو أمر يشغّله المحرك) يحتاج إلى Rust: راجع
[كتابة إضافة](plugins.md).

<iframe src="examples/minimal.html" title="تضمين بأقل قدر" style="width: 100%; height: 420px; border: 1px solid #dee2e6; border-radius: 6px"></iframe>

لتشغيل الأمثلة محليًا: `cargo xtask site`، ثم قدّم `target/site` بأي خادم ملفات ثابتة
(`python3 -m http.server -d target/site 8000`) وافتح <http://localhost:8000/examples.html>.
