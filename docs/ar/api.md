# واجهة JavaScript البرمجية {#javascript-api}

جانب المتصفح وحدات ES عادية في `shell/`. استورد ما تحتاجه، ولا حاجة إلى أداة تجميع (bundler).

| الوحدة | ما تصدّره |
| --- | --- |
| `element.js` | العنصر `<ed-editor>` (`EdEditor`) |
| `mount.js` | `mount(host, options)`، `PROFILES` |
| `editor.js` | `EditorView` (ما يعيده `mount` باسم `view`)، `DRAGGED`، `WORDS` |
| `toolbar.js` | `toolbar(view, host, options)`، `ITEMS`، `STANDARD`، `WORDS`، `KEYS` |
| `menus.js` | `menus(view, options)`، `ENTRIES`، `PICKED`، `SLASH`، `CONTEXT`، `BLOCK`، `TABLE`، `PICTURE`، `ROW_GRIP`، `COLUMN_GRIP`، `TABLE_GRIP`، `CELL_GRIP`، `LINE_COLORS`، `CELL_FILLS`، `WORDS` |
| `find.js` | `finder(view, { lang, words, replace })` → `{ element, open, close, destroy }` |
| `ruler.js` | `ruler(view, host, { lang, unit: 'cm' \| 'in', words })` → `{ element, refresh, destroy }` |
| `spell.js` | `speller(view, options)` → `{ check, known, suggest, ignore, wordAt, show, shown, destroy }` |
| `sync.js` | `join(url, doc, pass)`: الاتصال بغرفة على الخادم (يستدعيه `mount` نيابةً عنك) |
| `peers.js` | `peers(options)`: الكتابة المشتركة بلا خادم، إذ تتخاطب الصفحات فيما بينها ويمنح التطبيقُ إحداها حق القيادة (lease) ويحتفظ بالحفظ (ADR 0082؛ يستدعيه `mount` نيابةً عنك مع `options.peers`) |

الاصطلاحات: الأطوال بوحدة 1/64 من النقطة، والألوان `0xRRGGBBAA`، ومواضع النص بوحدات UTF-16، والصفحات
تُعدّ من 0. والسجلات التي تصف موضعًا تحمل `page, x, y, width, height`.

تسرد هذه الصفحة الواجهة العامة. لكل دالة تعليق توثيقي في `shell/editor.js` فيه التفاصيل. الأسماء غير
المذكورة هنا داخلية وقد تتغير.

## `<ed-editor>` {#ed-editor}

| السمة (attribute) | المعنى |
| --- | --- |
| `fonts` | مصفوفة JSON، كما في `fonts` لـ `mount` |
| `toolbar` | إظهار شريط الأدوات؛ والقيمة تسرد أسماء العناصر (`"bold italic \| undo redo"`) |
| `toolbar-rows` | `one` أو `wrap` أو `scroll` |
| `menus` | شريط التحديد، وقائمة `/`، وقائمة النقر الأيمن، ومقابض الكتل والجداول |
| `ruler` | مسطرة فوق الصفحات؛ `ruler="in"` للبوصات |
| `spelling` | التدقيق الإملائي (قاموسان عربي وإنجليزي) |
| `find` | `off` يزيل شريط البحث المدمج (Ctrl/⌘+F، Ctrl/⌘+H) |
| `lang` | `en` أو `ar`: كلمات المحرر نفسه |
| `server`، `doc`، `who`، `pass` أو `pass-url` | مستند مشترك (راجع [الكتابة المشتركة](collaboration.md)) |
| `seat` | الدور في مستند بلا خادم (`reader` للعرض فقط) |
| `profile`، `without` | ميزات أقل: اسم ملف تعريف، أو أسماء إضافات تفصل بينها مسافات |
| `reading` | `auto` أو `true`: عمود قراءة واحد على الشاشات الصغيرة |
| `zoom`، `placeholder`، `hint`، `grips-in-cells` | كما في خيارات `mount` |

**الخصائص** (تُضبط قبل إضافة العنصر، أو بعدها مباشرة): `sheet`، `snapshot`، `against`، `upload`،
`resolve`، `keeps`، `names`، `words`، `askLink`، `tools`، `toolWords`، `menuOptions`، `findOptions`،
`spellOptions`. **بعد `ready`**: `view`، `link`، `seat`، `bar`، `menus`، `finder`، `ruler`، `spelling`.

**الأحداث** (`event.detail`): `ready` `{ view, link, seat }` · `change` (مثل `onChange`) · `field`
(نُقر حقل) · `fieldover` · `focused` `{ focused }` · `zoom` `{ zoom }` · `people` · `put`
· `chip` · `state` `{ state, reason }` · `seat` `{ seat }` · `failed` `{ reason }`.

## خيارات mount {#mount-options}

`mount(host, options)`: يجب أن يكون لـ `host` ارتفاع. تُحلّ إلى `{ view, engine, link, seat }`، ويكون
`link` و `seat` `null` بلا خادم.

| الخيار | المعنى |
| --- | --- |
| `fonts` | `[{ family, url, bold?, italic?, fallback?, weight?, boldWeight? }]` |
| `loadFonts` | `'all'` يحمّل كل الخطوط عند البدء؛ وإلا فالخطوط الاحتياطية أولًا والباقي عند الاستخدام |
| `server`، `doc`، `pass`، `who`، `names` | غرفة مشتركة؛ يمكن أن يكون `pass` دالة (يُسأل مرة أخرى عند إعادة الاتصال)؛ و `names(who)` يعطي الاسم الظاهر على المؤشر |
| `snapshot`، `seat` | فتح هذه البايتات، بهذا الدور، بلا خادم |
| `against` | مع `snapshot`: عرضه مقارنًا بهذه اللقطة الأقدم |
| `lang`، `words` | كلمات المحرر نفسه (`en` أو `ar`) وما يحل محلها |
| `profile`، `without` | `text`، `plain`، `pages`، أو أسماء إضافات لإيقافها |
| `placeholder`، `hint` | نص رمادي في مستند فارغ، وفي فقرة فارغة |
| `reading` | `true` أو `'auto'` (حين يقل العرض عن 640 px): عمود قراءة واحد |
| `upload(file)` | يحفظ ملف صورة ويُحلّ إلى رابطها؛ ومن دونه تُضمَّن الصور الصغيرة |
| `keeps(url)`، `resolve(url)` | أي روابط الصور لك أصلًا؛ ومن أين تُجلب صورة يذكرها المستند |
| `sheet` | الصفحة الافتراضية `{ width, height, rtl, … }` بالنقاط، حين لا يحدد المستند صفحة |
| `zoom`، `gaps` | التكبير الأولي؛ و `{ top, between, side }` المسافة حول الصفحات بالـ px |
| `cover`، `backdrop` | صورة قبل الصفحة الأولى؛ وصورة خلف كل صفحة (ورق رسمي) |
| `dropFloats`، `droppable` | الصور المُفلتة تطفو؛ والأوامر التي يجوز أن يشغّلها السحب والإفلات |
| `caretHidden`، `gripsInCells` | إخفاء المؤشر؛ وإظهار مقابض الكتل داخل خلايا الجداول |
| `onSeat(seat)` | يُستدعى حين يعطي الخادم هذا المستخدم دورًا آخر |

## العرض (view) {#the-view}

### الأوامر والأسئلة والحالة {#commands-questions-and-state}

| العضو | ما يفعله |
| --- | --- |
| `run(name, args?, { still?, force? })` | تشغيل أمر؛ `true` إن غيّر شيئًا. `still` يُبقي موضع التمرير؛ و `force` يشغّله حتى في وضع القراءة فقط |
| `can(name, args?)` | هل سيفعل `run` شيئًا هنا، لهذا المستخدم |
| `ask(name, args?)` | سؤال؛ مصفوفة سجلات |
| `look()` | `{ canUndo, canRedo, props, mixed, attrs, seen }` عند المؤشر |
| `undo()`، `redo()` | |
| `together(fn)` | كل ما يشغّله `fn` خطوة تراجع واحدة |
| `amend(fn)` | ضم ما يفعله `fn` إلى آخر خطوة تراجع |
| `forced(fn)` | تشغيل `fn` متجاهلًا `setEditable(false)` |
| `onChange(fn)` | `fn({ docChanged, selectionChanged, foldsChanged, pages, caret })` بعد كل تغيير؛ يعيد دالة لإلغاء الاشتراك |
| `state` | `{ pages, caret, complete }` |
| `whenComplete()` | وعد (promise): اكتمل تخطيط كل الصفحات |
| `setEditable(on)`، `editable` | عرض للقراءة فقط، أيًّا كان الدور |
| `focus()`، `destroy()` | |

### إدخال المحتوى وإخراجه {#content-in-and-out}

| العضو | ما يفعله |
| --- | --- |
| `snapshot()` | المستند بايتاتٍ |
| `html()`، `text({ between? })` | تصدير بصيغة HTML، أو نصًّا عاديًّا |
| `htmlOf(ref, through?)` | كتلة واحدة (أو سلسلة كتل) بصيغة HTML |
| `bring(html, { after?, ref? })` | إدراج HTML عند المؤشر، أو بعد الكتلة `after` (مرجع، أو معرّف، أو `true` للنهاية) |
| `replaceWith(html, ref, through?)` | استبدال كتلة (أو سلسلة كتل) بـ HTML؛ خطوة تراجع واحدة |
| `bringWord(file, { sheet?, left? })` | قراءة ملف `.docx`؛ و `sheet: true` يأخذ أيضًا إعداد صفحاته وترويسته وتذييله |
| `insertPicture(file, floats?)` | إدراج ملف صورة عند المؤشر |
| `count()` | `{ words, characters, spaced, pages, picked }` |
| `contents()` | إدراج جدول محتويات عند المؤشر أو تحديثه |
| `asIfAnswered(taken)` | لقطة بكل الاقتراحات المفتوحة مقبولةً (`true`) أو مرفوضة |
| `old()` | ملف تعريف CLM فقط: المستند بصيغة JSON محرر CLM السابق |

### التحديد والمواضع {#selection-and-places}

| العضو | ما يفعله |
| --- | --- |
| `picked()` | طرفا التحديد |
| `pickedText()` | `{ text, from: { id, offset }, to }` |
| `where()` | المؤشر: `{ id, ref, offset }` |
| `before()` | نص كتلة المؤشر حتى المؤشر |
| `linkAround()` | الرابط عند المؤشر: `{ address, text, id, from, to }` |
| `stops(places)`، `nextStop(by)` | التنقل بالمستخدم بين مواضع يعبّئها بـ Tab، مثل فراغات القوالب |
| `pickField(id)`، `fieldPicked()`، `holdField(id)` | تحديد حقل؛ الحقل المحدد؛ إبقاء إطاره ظاهرًا |
| `pictureHeld()`، `movePicture(image, { at?, float? })` | الصورة المحددة؛ نقلها أو جعلها تطفو |
| `describePicture(index)`، `cropPicture(index)` | طلب نص بديل؛ قص الصورة (تمر النتيجة عبر `upload`) |
| `putAt(page, x, y, { name, args, float })` | تشغيل أمر إدراج عند نقطة في صفحة |
| `copyLooks()`، `dropLooks()` | ناسخ التنسيق |
| `say(words)` | إعلان نص لقارئات الشاشة |

### الصفحات والتخطيط والأبعاد {#pages-layout-and-geometry}

| العضو | ما يفعله |
| --- | --- |
| `boxOf(record)` | مربع السجل بوحدات بكسل النافذة `{ left, top, width, height }` |
| `spot({ page, x, y })` | نقطة في صفحة داخل منطقة التمرير |
| `pageTop(page)`، `pageSize(page)`، `leftOf(page)` | موضع الصفحة بالـ px |
| `pageWidth`، `pageHeight` | مقاس الورقة الأولى |
| `sheetNow(page?)`، `pagesNow({ made? })` | الورقة المستخدمة؛ إعداد كل صفحة |
| `pageSetup(settings, { apply?, page? })` | مقاس الصفحة، والهوامش، والترقيم؛ `apply`: `document`، `section`، `from`، `page` |
| `setZoom(z)`، `zoom`، `fitWidth()`، `fitPage()` | |
| `zoomTo(record, { around? })` | عرض مربع (حقل يُعبَّأ على الهاتف) بعرض النافذة، فوق لوحة المفاتيح؛ يعيد دالة للرجوع |
| `setReading(on)`، `reading` | تخطيط القراءة بعمود واحد |
| `printedPlace({ image } \| { field }, canvas?, width?)` | موضع صورة طافية أو حقل في الصفحة المطبوعة، حتى في تخطيط القراءة؛ ويرسم تلك الصفحة مع تمييزه |
| `setGaps({ top, between, side })` | |
| `revealPage(page)`، `revealBlock(ref)` | التمرير إليه |
| `thumbnail(page, canvas, width?)` | رسم صورة مصغّرة للصفحة |
| `blockPositions(kind?)`، `fieldPositions()` | قوائم مواضع سريعة بلا نص |
| `cellsOn(page)`، `gridsOn(page)` | خلايا الجداول وخطوط الشبكة في الصفحة، لمقابضك الخاصة |
| `setCover(url)`، `setBackdrop(url)` | |
| `families`، `fontsLoaded()`، `started` | الخطوط المعطاة، والخطوط المحمّلة، وتوقيتات البدء |

### يظهر في هذا العرض فقط {#shown-in-this-view-only}

هذه تغيّر ما يراه هذا المستخدم. لا يُكتب شيء في المستند ولا يُرسل إلى الآخرين.

| العضو | ما يفعله |
| --- | --- |
| `mark(group, [{ ref, from, to, color }])` | تلوين نص (نتائج بحث، ملاحظات الذكاء الاصطناعي)؛ و `onMark(group, stretch)` يلتقط النقرات |
| `standIn([{ ref, from, to, words, ink?, back?, struck? }])` | عرض كلمات أخرى مكان النص (صياغة مقترحة) |
| `chips([{ ref, icon, label }])` | أزرار صغيرة عند بدايات الكتل؛ و `onChip(chip)` يلتقط النقرات |
| `fold(id, on?, { whole? })`، `folded()`، `foldedWhole()` | طيّ بند إلى عنوانه |
| `keepRoomAfter(ref, length)`، `roomsAfter()` | حجز مساحة تحت كتلة لواجهتك الخاصة |
| `showComment(id, color?)` | تمييز نص تعليق واحد أو مرساة واحدة |
| `dress({ [fieldId]: { tint, ink } })` | تلوين الحقول |
| `fade(boxes)` | عرض مربعات باهتة |
| `showLooks(on)` | في المقارنة، تضمين التغييرات التي تمس التنسيق وحده |

### البحث والاستبدال {#find-and-replace}

`find(words, { exactCase?, wholeWords? })` يميّز كل تطابق ويعيد عددها؛
`pickFound(i)`، و `replaceFound(words, i?)` (الكل حين يُحذف `i`، في خطوة تراجع واحدة)،
و `foundOnward()`. المطابقة العربية تتجاهل الحركات وتعدّ كل أشكال الألف حرفًا واحدًا.

### الاقتراحات والأشخاص والنسخ المحفوظة {#suggestions-people-and-versions}

| العضو | ما يفعله |
| --- | --- |
| `suggest(on, who)`، `suggesting` | وضع الاقتراح (التغييرات المتعقَّبة) |
| `people()` | `[{ name, color, who }]` في الغرفة؛ و `onPeople(people)` عند التغيّر |
| `compare(snapshot)` | عرض الفروق عن نسخة أخرى على الصفحات، حتى نسخة لا تشترك معه في أي تاريخ (تُطابق بكلماتها)؛ و `compare(null)` ينهيها |
| `differences()` | الفروق، كلٌّ بصفحته وموضعه و `actor`؛ وبين مستندين لا صلة بينهما يكون الحقل المتغيّر `object`، والكتلة الموجودة في مكان آخر `moved` |
| `restorePreview(snapshot, { within? })` | ما سيغيّره الاسترجاع، مع `hash` |
| `restoreTo(snapshot, { expect?, within? })` | الرجوع إلى نسخة، في خطوة تراجع واحدة؛ ويُرفض إن تغيّر المستند منذ `expect`. `within: { clause: 'pay' }` (إعداد كتلة واحد وقيمته) يسترجع الكتل التي تحمله فقط |
| `link.versions()`، `link.saveVersion(name)`، `link.version(seq)` | النسخ المحفوظة على الخادم |
| `link.onState = (state) => …` | `live`، `away`، `refused`؛ و `link.close()` |

### خطافات تعيّنها {#hooks-you-assign}

اضبط هذه على دالة لتتولى أنت تفاعلًا ما.

| الخطاف (hook) | يُستدعى مع |
| --- | --- |
| `onKey(event)` | كل مفتاح أولًا؛ أعد `true` لمنع المحرر من معالجته |
| `onField(field)`، `onFieldOver(field)`، `fieldCursor(field)` | نقر حقل، والمرور فوقه؛ والمؤشر فوقه |
| `onLink(address)` | Ctrl/⌘+نقر على رابط |
| `askLink(now, at)` | Ctrl/⌘+K: أعد العنوان الجديد (`''` يزيله، و `null` يلغي) |
| `onLinkBox(info)` | استبدال النافذة المنبثقة الظاهرة عند الرابط |
| `onComment(comments)` | نقرة على نص عليه تعليق |
| `onPut({ name, changed, id })` | أُدرج شيء أُفلت من واجهتك |
| `onFocus(focused)`، `onZoom(zoom)` | |
| `onBlockHandle(info)` | رسم مقبض الكتلة بنفسك؛ وأيضًا `blockHandleOf(block)`، `carryBlock(event, block, { press })` |
| `onPlus(block)` | زر `+` بجانب الكتلة |
| `onFind(replacing)`، `onFindNext(back)`، `covered()` | شريط بحث خاص بك (استخدم `find="off"`) |
| `tooltips` | `false`، أو `(element, words, keys)` لتعرض التلميحات بنفسك |

## لوحة المفاتيح {#keyboard}

إضافة إلى المعتاد (غامق، مائل، تسطير، تراجع، إعادة، تحديد الكل):

| المفاتيح | ما تفعله |
| --- | --- |
| Ctrl/⌘+Alt+1…6، +0 | مستوى العنوان، فقرة |
| Ctrl/⌘+Shift+7، +8، +B، +S | قائمة مرقّمة، قائمة نقطية، اقتباس، يتوسطه خط |
| Ctrl/⌘+Shift+L، E، R، J | محاذاة إلى البداية، توسيط، إلى النهاية، ضبط |
| Ctrl/⌘+E، Ctrl/⌘+.، Ctrl/⌘+, | شيفرة، نص علوي، نص سفلي |
| Ctrl/⌘+K | رابط |
| Ctrl/⌘+Enter | فاصل صفحة |
| Ctrl/⌘+F، Ctrl/⌘+H، F3 | بحث، استبدال، التالي |
| Ctrl/⌘+Shift+V | لصق بلا تنسيق |
| Alt+Shift+↑/↓ | نقل الكتلة |
| Tab، Shift+Tab | إزاحة؛ الخلية التالية في الجدول |
| Ctrl/⌘ مع +، −، 0 | التكبير |
| Escape ثم Tab | مغادرة المحرر إلى بقية الصفحة |

اختصارات بالكتابة: `- ` و `1. ` و `# ` و `> ` و `[] ` في بداية الفقرة؛ و `---` لخط فاصل؛
و `**bold**`، `*italic*`، `~~strike~~`، `` `code` ``؛ ورابط URL تليه مسافة يصير رابطًا.
