# الكتابة المشتركة {#collaboration}

ليكتب عدة أشخاص مستندًا واحدًا، شغّل خادم المحرر. يحفظ الخادم المستندات، ويرتّب تعديلات الجميع
في تسلسل واحد، ويفرض دور كل مستخدم، وينتج ملفات PDF وWord. ويبقى تطبيقك هو من يقرر من يفتح
ماذا: فهو يوقّع **تصاريح** (passes) قصيرة العمر.

```
 browser ──wss──▶ server :8090  (rooms; one per document)
 your back end ──http──▶ server :8091  (ask, run, files, versions; private)
 server ──POST──▶ your back end  (optional: "documents changed")
```

لا حاجة إلى خادم لمستخدم واحد: احفظ `view.snapshot()` بنفسك، أو استعمل
[`editor-cli`](cli.md) على خادمك الخلفي لإنتاج الملفات.

## 1. شغّل الخادم {#1-run-the-server}

```bash
cargo build --release -p ed-clm-server
ed-clm-server <rooms address> <documents dir> <secret file | --open> \
              [<application address> [<fonts dir> [<notify URL>]]]

# للتجربة: يدخل الجميع، بلا تصاريح
ed-clm-server 127.0.0.1:8090 /tmp/docs --open 127.0.0.1:8091 fixtures/fonts
```

| الوسيط | معناه |
| --- | --- |
| rooms address | حيث تتصل المتصفحات عبر WebSocket؛ ضعه خلف وكيل TLS لديك |
| documents dir | مجلد لكل مستند؛ انسخه احتياطيًّا كملفات |
| secret file | 32 بايتًا على الأقل، لا يشاركه إلا تطبيقك. لتغييره ضع السر الجديد في السطر 1 والقديم في السطر 2، ثم احذف السطر 2 بعد انتهاء صلاحية التصاريح القديمة |
| application address | واجهة HTTP لخادمك الخلفي؛ أبقها خاصة |
| fonts dir | ملفات الخطوط؛ لازمة لمخرجات PDF وWord. استعمل **الملفات نفسها** التي يتلقاها المتصفح |
| notify URL | يرسل الخادم إليه بطلب POST الجسم `{"documents": [{"doc", "seq"}]}` حين تتغير المستندات |

تُطابَق ملفات الخطوط في مجلد الخطوط باسم العائلة مع تجاهل حالة الأحرف والمسافات والشرطات
(`Readex Pro` ← `readexpro.ttf`). ملفات اختيارية هناك: `fallbacks.txt` (ترتيب الخطوط البديلة،
عائلة في كل سطر)، و`weights.txt` (`readexpro = 300 600` للخطوط المتغيرة)، و`stand-ins.txt`
(`Arial = liberationsans` للخطوط التي لا تملكها).

تحمل الإشعارات الترويسة `x-editor-signature`: وهي HMAC-SHA256 لجسم الطلب بالسر، بالنظام
الست عشري. يُعاد إرسال الإشعار الفاشل مرتين.

### داخل حاوية {#as-a-container}

ملف `Dockerfile` في المستودع يبني صورة فيها الخادم والواجهة (shell) والقواميس. تستمع على 8090
(الغرف) و8091 (التطبيق)، وتقرأ `EDITOR_DOCUMENTS` و`EDITOR_SECRET_FILE` و`EDITOR_FONTS`.

- **نسخة تشغيل واحدة.** الغرفة (room) تعيش في عملية واحدة. انشر بطريقة *recreate*، لا بتحديث
  متدرّج؛ ستعيد المتصفحات الاتصال وترسل تعديلاتها من جديد.
- **وحدة تخزين** (volume) لمجلد المستندات.
- **خدمتان.** المنفذ 8090 خلف بوابة الدخول لديك مع ترقيات WebSocket ومهلة قراءة طويلة
  (ساعة)؛ والمنفذ 8091 داخل العنقود فقط.
- **الفحص الصحي:** `GET /v1/docs` على 8091 بتصريح مالك لـ `*`؛ وفحص TCP للمنفذ 8090.
- الغرفة الخالية تُغلَق خلال دقيقتين. الرسائل التي تتجاوز 8 MB تنهي الاتصال؛ والاتصال الذي
  يُغرق الخادم يُبطَّأ ولا يُقطَع.

## 2. التصاريح {#2-passes}

التصريح خمسة أسطر (`v1`، واسم المستند، وهوية المستخدم، ومقعده، ووقت الانتهاء بثواني Unix)،
مرمّزة بـ base64url بلا حشو، ثم نقطة، ثم HMAC-SHA256 للأسطر الخمسة بالسر، بالنظام الست عشري:

```php
function editor_pass(string $secret, string $doc, string $who, string $seat, int $expires): string
{
    $words = implode("\n", ['v1', $doc, $who, $seat, $expires]);
    return rtrim(strtr(base64_encode($words), '+/', '-_'), '=').'.'.hash_hmac('sha256', $words, $secret);
}
```

```js
// Node
const words = ['v1', doc, who, seat, expires].join('\n');
const pass = Buffer.from(words).toString('base64url') + '.' +
    crypto.createHmac('sha256', secret).update(words).digest('hex');
```

- أسماء المستندات: أحرف وأرقام و`-` و`_`؛ 64 حرفًا على الأكثر.
- `who`: معرّفك الخاص للمستخدم. وهو أيضًا ما تحوّله `names(who)` إلى اسم معروض.
- المقاعد (seats): `owner` (كل شيء، ويمكنه نسخ المستندات وحذفها)، و`editor`، و`suggester`
  (تصبح تعديلاته اقتراحات)، و`commenter` (تعليقاته فقط)، و`reader`، و`party:<name>` (يملأ فقط
  الحقول التي `party` فيها هو `<name>`).
- اجعل التصاريح قصيرة (دقائق). تطلب الصفحة تصريحًا جديدًا عند كل إعادة اتصال.

لسحب الوصول من شخص موجود في غرفة، انظر `POST …/restrict` أدناه. للغرف التي قد يتغير الوصول
إليها، وقّع التصريح وسطره الأول `v2:<epoch>`، حيث تأتي `epoch` من `GET /v1/docs/<doc>`؛
كل `restrict` يرفع قيمة epoch، فتتوقف التصاريح الأقدم عن العمل في الاتصالات الجديدة.

## 3. الصفحة {#3-the-page}

```js
const { view, link, seat } = await mount(host, {
    server: 'wss://editor.example.com',
    doc: 'contract-7',
    pass: () => fetch('/editor-pass/contract-7').then((r) => r.text()),
    who: 'u-123',
    names: (who) => users[who]?.name ?? who,
    fonts,
});
link.onState = (state) => banner(state);     // 'live' | 'away' | 'refused'
```

أو `<ed-editor server="wss://…" doc="contract-7" pass-url="/editor-pass/contract-7" who="u-123">`.
يُنشأ المستند الجديد عند أول دخول إلى غرفته. `seat` هو الدور الذي أعطاه الخادم: لا تُظهر شريط
الأدوات لـ `reader`. ويبدأ `suggester` في وضع الاقتراح.

## 4. واجهة HTTP {#4-the-http-api}

على عنوان التطبيق، مع `Authorization: Bearer <pass>`. الأخطاء بالشكل `{"error": "…"}`
مع 400 أو 401 أو 404 أو 422.

| الطلب | ما يفعله |
| --- | --- |
| `POST /v1/docs/<doc>/ask` `{"question", "args"}` | `{"records": […]}`: أي سؤال (`fields`، `blocks`، `comments`، `suggestions`، …) |
| `POST /v1/docs/<doc>/run` `{"command", "args"}` | معاملة واحدة بمقعد التصريح، يراها الجميع فورًا؛ `{"changed": true}` |
| `GET` أو `POST /v1/docs/<doc>/pdf`، `/docx`، `/html`، `/text` | المستند ملفًّا؛ انظر [Word وPDF](files.md) للخيارات |
| `GET /v1/docs/<doc>/places` | موضع كل حقل على صفحات PDF، بالنقاط |
| `GET /v1/docs/<doc>/snapshot` | `{"snapshot": base64}` |
| `PUT /v1/docs/<doc>` `{"snapshot": base64}` | ينشئ مستندًا من لقطة |
| `PUT /v1/docs/<doc>` `{"copy_of": "<other>"}` | ينشئ مستندًا نسخةً من آخر (عقد من قالب) |
| `GET /v1/docs/<doc>` | `{stored, seq, people, writers, epoch}`؛ و`writers` تربط أرقام `actor` بقيم `who` |
| `GET /v1/docs` | كل المستندات المخزّنة (تصريح مالك لـ `*`) |
| `DELETE /v1/docs/<doc>` | يحذفه، متى خلت غرفته |
| `GET` / `POST /v1/docs/<doc>/versions` `{"name"}` | يسرد النسخ المحفوظة؛ يحفظ نسخة |
| `POST /v1/docs/<doc>/restore` `{"seq": 7}` | يجعل المستند كما كان في تلك النسخة |
| `POST /v1/docs/<doc>/seats` `{"seat", "who"?}` | يغيّر مقعد مستخدم (أو الجميع) مباشرة |
| `POST /v1/docs/<doc>/restrict` `{"who"?, "access": "reader" \| "remove"}` | يخفّض صلاحية ألسنة المستخدم المفتوحة أو يغلقها؛ ويُبطل التصاريح الأقدم |

لتسجيل توقيع: وقّع تصريحًا لـ `party:<name>`، ثم نفّذ `run` للأمر `set-field` مع `id` الحقل
وعنوان صورة التوقيع في `value`. هذا المقعد لا يستطيع تغيير أي شيء آخر.

## ملف تعريف CLM {#clm-profile}

يضيف بناء CLM نقطتين لصيغة JSON التي كان يستعملها محرره السابق: `PUT /v1/docs/<doc>`
`{"import": …}` (ينشئ منها؛ ويجيب بما أُسقط) و`GET /v1/docs/<doc>/old` (يكتبها). والأمر
`ed-clm-migrate <file> <documents dir> [fonts]` ينقل المستندات المخزّنة إلى الخادم مرة واحدة.
لا تحتاج التطبيقات الأخرى إلى شيء من هذا.
