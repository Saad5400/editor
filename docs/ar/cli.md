# editor-cli {#editor-cli}

يشغّل `editor-cli` المحرر على الخلفية لديك، طلبًا واحدًا لكل عملية: لقطة (snapshot) (أو مدخل آخر) على
الدخل القياسي، والجواب على الخرج القياسي. استخدمه لإنشاء ملفات PDF و Word، أو لقراءة نص المستند و HTML
الخاص به وحقوله، أو لتشغيل أمر على مستند محفوظ، أو لإنشاء نسخة منقّحة، دون تشغيل
[الخادم](collaboration.md). أي لغة تستطيع تشغيل عملية تستطيع استخدامه.

```bash
cargo build --release -p ed-bind-cli                 # target/release/editor-cli
editor-cli [--profile <name>] <verb> [--fonts <dir>] [--want a,b] < input > output
```

- **رموز الخروج**: `0` أجاب؛ `2` رُفض المدخل (طلبك خاطئ)؛ `1` أي شيء آخر. السبب سطر واحد على
  الخطأ القياسي.
- **`--fonts <dir>`**: ملفات الخطوط، وهي نفسها التي يأخذها المتصفح. يحتاجها كل ما يخطّط المستند
  (PDF و Word و `places`).
- تنتقل اللقطات بترميز base64 داخل JSON: `{"snapshot": "<base64>", …}`.
- نسخة الإصدار ملف تنفيذي ثابت لـ Linux (`x86_64-unknown-linux-musl`): انسخه إلى أي صورة.

## الأفعال {#verbs}

| الفعل (verb) | المدخل | الجواب |
| --- | --- | --- |
| `read --want …` | بايتات اللقطة كما هي | `{…wanted}` |
| `print pdf` / `print docx` | `{"snapshot", …options}` | الملف |
| `run` | `{"snapshot", "command", "args", "actor", "suggest"}` | اللقطة بعد الأمر |
| `outsider` | `{"snapshot", "values"}` | اللقطة التي تُسلَّم لشخص من خارج مؤسستك |
| `replace-blocks` | `{"snapshot", "from", "blocks": [name, …]}` | `{"snapshot", …wanted}`: الكتل المسمّاة مأخوذة من `from` (لقطة أخرى) |
| `import` | مستند محرر آخر، حين يقرؤه ملف التعريف | `{"snapshot", "left_out", …wanted}` |

يسمّي **`--want`** ما يُطلب في الجواب: `text`، `html`، `places` (مواضع الحقول في صفحات PDF، بالنقاط)،
أو أي سؤال تجيب عنه إضافة (`fields`، `images`، `clauses`، `blocks`، `comments`، …)، كلٌّ بسجلاته.

### read {#read}

```bash
editor-cli read --want text,fields < contract.snapshot
# {"text": "Service agreement\n…", "fields": [{"id": "buyer", "name": "Buyer", …}]}
```

### print {#print}

الخيارات هي خيارات `POST …/pdf` على الخادم ([Word و PDF](files.md#making-a-pdf-or-word-file)):
`pictures`، `clean`، `as_before`، `values`، `appendix`، `title`، `author`، `cover`، `backdrop`.

```bash
jq -n --arg s "$(base64 -w0 contract.snapshot)" '{snapshot: $s, clean: true, title: "Lease"}' \
  | editor-cli print pdf --fonts ./fonts > lease.pdf
```

### run {#run}

يشغّل أمرًا واحدًا من أوامر إضافة على المستند، باسم الكاتب `actor` المعطى (رقم يدل على الكاتب، ويُحفظ
مع ما يكتبه؛ و `suggest: true` يسجّله اقتراحًا)، ويجيب باللقطة الجديدة. الأوامر هي نفسها أوامر
`view.run` ([الأوامر](commands.md)).

```bash
jq -n --arg s "$(base64 -w0 doc.snapshot)" \
  '{snapshot: $s, command: "set-field", args: {id: "buyer", value: "Acme Ltd"}, actor: 7, suggest: false}' \
  | editor-cli run > answer.json
```

### outsider {#outsider}

ينشئ النسخة التي تعطيها لشخص يجب ألا يرى عملكم الداخلي: تُعبّأ الحقول من `values` (باسم الحقل:
نص، أو `null` لتفريغه)، وتُستبعد الاقتراحات المفتوحة، وتُحذف البنود المتروكة، ويُزال كل تعليق ونطاق،
ويُمحى النص المحذوف نهائيًّا. وهو يفشل بأمان: إن كان شيء من ذلك سيبقى، يُرفض الطلب بدل أن يُجاب.

### replace-blocks {#replace-blocks}

يكتب الكتل المسمّاة (بـ `ref` أو بالمعرّف) من `from` إلى `snapshot`، تغييرًا واحدًا باسم كاتب التطبيق
نفسه: الكتلة الموجودة في الاثنين تأخذ محتوى `from`، والموجودة في `from` وحده تُضاف، والموجودة في
`snapshot` وحده تُحذف. لا يتغير شيء آخر، فتبقى التعليقات والاقتراحات في المواضع الأخرى. والكتلة
المسمّاة غير الموجودة في أيٍّ منهما تُرفض.

## ملفات التعريف {#profiles}

**ملف التعريف (profile)** هو ما يضيفه تطبيق واحد إلى البرنامج العام: إضافاته، وصيغة محرر آخر يقرؤها
ويكتبها، وما تُعبّأ به نسخة الأطراف الخارجية (`Profile` في `bindings/cli/src/profile.rs`). اختر واحدًا
لكل طلب بـ `--profile <name>`:

- **`standard`** (الافتراضي): كل الإضافات العامة، واللقطات فقط. لا `import`.
- **`clm`** (فقط في بناء مع `--features clm`): JSON محرر CLM السابق (Tiptap).
  يقرؤه `import` إلى لقطة، مع `left_out` يعدّ ما لم يجد له مكانًا؛
  و `--want old` يكتبه مرة أخرى؛ و `replace-blocks` يقبل أيضًا `old` (ذلك الـ JSON) بدل `from`؛
  ويمكن أن تكون قيم `outsider` أيضًا `{"value", "reference_id"}`.

لإضافة ملف تعريف لمنتجك، نفّذ `Profile` بجانب الملفات الأخرى واختره خلف ميزة cargo، كما في `clm`.

القرارات والاختبارات: [ADR 0075](en/adr/0075-the-application-runs-the-editor-as-a-program.html).
