// Menus on the pages, ready to use: `menus(view)` gives the editor
//
//   - a small bar over text picked with the mouse (`picked`: names of toolbar items),
//   - a list at a `/` typed where a block starts, narrowed by what is typed after it (`slash`),
//   - the same list at a `+` beside the block under the mouse (`plus`),
//   - a list at the other button of the mouse (`context`),
//   - a small bar at the picture last pressed on (`picture`: names of `PICTURE`, or items of
//     the application's own as the toolbar takes them): float it or put it back in its line,
//     keep it as it is, say what it shows, cut it to a part of itself, take it out,
//   - a small bar at the table the caret is in (`table`: names of `TABLE`, or items of the
//     application's own): a row above or below, a column before or after, the row or the column
//     taken out, cells made one and one made cells again, the first row made titles, the table
//     taken out — what the list at the other button of the mouse does there, by the same words.
//
//   const menu = menus(view);
//   const menu = menus(view, { picked: ['bold', 'italic', 'link'], context: false, lang: 'en',
//       slash: [...SLASH, { name: 'party', label: 'حقل اسم الطرف', run: (view) => view.run('insert-field', {...}) }] });
//
// An entry of a list is the name of a ready one (`ENTRIES`, or any item of the toolbar that is a
// plain button), `'|'` for a line between two groups, or one of the application's own:
// `{ name, label, run(view), can?(view) }`. `false` for a part leaves it out; `words` replaces
// any of the words shown, by name. The look is CSS variables: the bar's are the toolbar's
// (`--ed-bar-*`), the list's `--ed-list-back`, `--ed-list-ink`, `--ed-list-line`,
// `--ed-list-on`, `--ed-list-shadow`, `--ed-list-font`.
//
// Answers `{ close(), destroy() }`.

import { DRAWN, iconOf, ITEMS, KEYS as BAR_KEYS, spoken, toolbar, WORDS as BAR_WORDS } from './toolbar.js';
import { keysOf, tip } from './tip.js';
import { Request } from './wire.js';

/** A colour as a small square, drawn as the text of an SVG; `null` for none, a square struck through. */
function swatch(color) {
    const inside = color ? `fill="${color}"` : 'fill="#fff"';
    const struck = color ? '' : '<path d="M3 13L13 3" stroke="#e03131" stroke-width="1.5"/>';
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="2" y="2" width="12" height="12" rx="3" ${inside} stroke="#adb5bd"/>${struck}</svg>`;
}

const title = (level) => ({ can: ['set-heading', { level }], run: (view) => view.run('set-heading', { level }) });
const does = (name, args = {}) => ({ can: [name, args], run: (view) => view.run(name, args) });

/** The ready entries of a list, beside the toolbar's buttons. */
export const ENTRIES = {
    paragraph: title(0),
    'title-1': title(1),
    'title-2': title(2),
    'title-3': title(3),
    copy: { needs: 'picked', run: (view) => view.toClipboard() },
    // What is picked may have gone while the clipboard was written: then nothing is erased.
    cut: { needs: 'picked', run: (view) => view.toClipboard().then(() => view.picked() && view.run('delete-backward')) },
    paste: { run: (view) => view.fromClipboard() },
    'block-up': does('move-block-up'),
    'block-down': does('move-block-down'),
    'add-row': does('add-row'),
    'add-row-above': does('add-row', { before: true }),
    'add-column': does('add-column'),
    'add-column-before': does('add-column', { before: true }),
    'row-up': does('move-row', { before: true }),
    'row-down': does('move-row'),
    'column-back': does('move-column', { before: true }),
    'column-on': does('move-column'),
    'duplicate-row': does('duplicate-row'),
    'duplicate-column': does('duplicate-column'),
    'title-row': does('set-table-titles', { row: true }),
    'title-column': does('set-table-titles', { column: true }),
    'delete-row': does('delete-row'),
    'delete-column': does('delete-column'),
    'merge-cells': does('merge-cells'),
    'split-cell': does('split-cell'),
    'delete-table': does('delete-table'),
    'paste-plain': { run: (view) => view.fromClipboard({ plain: true }) },
    'table-lock': { can: (view) => view.can('set-table-lock', { value: true }), run: (view) => view.run('set-table-lock', { value: true }) },
    'cell-top': { ...does('set-cell-align'), draw: 'M2 2.5h12M8 13V5.5M5.5 8L8 5.5 10.5 8' },
    'cell-middle': { ...does('set-cell-align', { value: 'middle' }), draw: 'M2 8h12M8 2v4M6.5 4.5L8 6l1.5-1.5M8 14v-4M6.5 11.5L8 10l1.5 1.5' },
    'cell-bottom': { ...does('set-cell-align', { value: 'bottom' }), draw: 'M2 13.5h12M8 3v7.5M5.5 8L8 10.5 10.5 8' },
    'cell-fill-none': { ...does('set-cell-fill'), icon: swatch(null) },
    'clear-cells': { ...does('clear-cells'), draw: 'M3 13h10M5 3h7M8.5 3L6 11M12.5 8.5l-3 3M9.5 8.5l3 3' },
};

/** The colours a table's lines may be drawn in, by name; each is an entry `table-line-<name>`. */
export const LINE_COLORS = { black: '#000000', grey: '#adb5bd', blue: '#1c7ed6', green: '#2f9e44', red: '#e03131' };
for (const [name, color] of Object.entries(LINE_COLORS)) {
    const value = (parseInt(color.slice(1), 16) * 256 + 255) >>> 0;
    ENTRIES[`table-line-${name}`] = { ...does('set-table-lines', { color: value }), icon: swatch(color) };
}
ENTRIES['table-line'] = { items: Object.keys(LINE_COLORS).map((name) => `table-line-${name}`), draw: 'M2 3h12v10H2zM2 8h12M8 3v10' };

/** The colours a cell may have behind it, by name; each is an entry `cell-fill-<name>`. */
export const CELL_FILLS = { grey: '#f1f3f5', blue: '#e7f0ff', green: '#e6f6ea', yellow: '#fff8db', red: '#fde8e8', orange: '#fff0e0', purple: '#f1ebff' };
for (const [name, color] of Object.entries(CELL_FILLS)) {
    ENTRIES[`cell-fill-${name}`] = { ...does('set-cell-fill', { value: (parseInt(color.slice(1), 16) * 256 + 255) >>> 0 }), icon: swatch(color) };
}
ENTRIES['cell-fill'] = { items: ['cell-fill-none', '|', ...Object.keys(CELL_FILLS).map((name) => `cell-fill-${name}`)], draw: 'M3 9l5-5 5 5-5 5zM8 4V1.5M13.5 12a1 1 0 0 0 2 0c0-1-1-2-1-2s-1 1-1 2' };
ENTRIES['cell-align'] = { items: ['cell-top', 'cell-middle', 'cell-bottom'], draw: 'M2 2.5h12M2 13.5h12M8 5v6M6 7l2-2 2 2M6 9l2 2 2-2' };
ENTRIES['table-menu'] = {
    items: [
        'add-row-above', 'add-row', 'add-column-before', 'add-column', '|',
        'row-up', 'row-down', 'column-back', 'column-on', 'duplicate-row', 'duplicate-column', '|',
        'cell-fill', 'cell-align', 'clear-cells', 'table-line', '|',
        'delete-row', 'delete-column', '|',
        'merge-cells', 'split-cell', 'title-row', 'title-column', 'delete-table',
    ],
    draw: 'M2 3h12v10H2zM2 6.5h12M2 10h12M6 3v10M10 3v10',
};

/** The keys that do what a ready entry does, as `Mod+X` says them. */
export const KEYS = { ...BAR_KEYS, cut: 'Mod+X', copy: 'Mod+C', paste: 'Mod+V', 'paste-plain': 'Mod+Shift+V' };

/** What stands in the bar over picked text, the list at a `/` and the list at the other button. */
export const PICKED = ['bold', 'italic', 'underline', 'strike', 'link', 'color', 'highlight'];
export const SLASH = ['paragraph', 'title-1', 'title-2', 'title-3', '|', 'bullets', 'numbers', 'checks', 'quote', '|', 'table', 'rule', 'picture', 'note'];
export const PICTURE = ['picture-float', 'picture-wrap', 'picture-lock', 'picture-alt', 'picture-crop', '|', 'picture-start', 'picture-center', 'picture-end', '|', 'picture-remove'];
export const TABLE = ['add-row-above', 'add-row', 'add-column-before', 'add-column', '|', 'delete-row', 'delete-column', '|', 'merge-cells', 'split-cell', 'title-row', '|', 'delete-table'];
export const ROW_GRIP = ['add-row-above', 'add-row', '|', 'row-up', 'row-down', 'duplicate-row', '|', 'cell-fill', 'cell-align', 'clear-cells', '|', 'title-row', '|', 'delete-row'];
export const COLUMN_GRIP = ['add-column-before', 'add-column', '|', 'column-back', 'column-on', 'duplicate-column', '|', 'cell-fill', 'cell-align', 'clear-cells', '|', 'title-column', '|', 'delete-column'];
export const TABLE_GRIP = ['title-row', 'title-column', '|', 'cell-fill', 'cell-align', 'clear-cells', 'table-line', '|', 'table-lock', '|', 'delete-table'];
export const CELL_GRIP = ['cell-fill', 'cell-align', 'clear-cells', '|', 'merge-cells', 'split-cell'];
export const BLOCK = ['block-up', 'block-down', '|', 'paragraph', 'title-1', 'title-2', 'title-3', 'bullets', 'numbers', 'checks', 'quote', '|', 'block-remove'];
export const CONTEXT = ['cut', 'copy', 'paste', 'paste-plain', '|', 'table-menu'];

export const WORDS = {
    ar: {
        paragraph: 'نص عادي',
        'title-1': 'عنوان رئيسي',
        'title-2': 'عنوان فرعي',
        'title-3': 'عنوان أصغر',
        copy: 'نسخ',
        cut: 'قص',
        paste: 'لصق',
        'block-up': 'نقل الفقرة إلى أعلى',
        'block-down': 'نقل الفقرة إلى أسفل',
        'block-remove': 'حذف الفقرة',
        'add-row': 'صف جديد تحت هذا الصف',
        'add-row-above': 'صف جديد فوق هذا الصف',
        'add-column': 'عمود جديد بعد هذا العمود',
        'add-column-before': 'عمود جديد قبل هذا العمود',
        'row-up': 'نقل الصف إلى أعلى',
        'row-down': 'نقل الصف إلى أسفل',
        'column-back': 'نقل العمود قبل العمود السابق',
        'column-on': 'نقل العمود بعد العمود التالي',
        'duplicate-row': 'صف آخر مثل هذا الصف',
        'duplicate-column': 'عمود آخر مثل هذا العمود',
        'title-row': 'جعل الصف الأول صف عناوين',
        'title-column': 'جعل العمود الأول عمود عناوين',
        'delete-row': 'حذف الصف',
        'delete-column': 'حذف العمود',
        'merge-cells': 'دمج الخلايا المحددة',
        'split-cell': 'فك دمج الخلية',
        'delete-table': 'حذف الجدول',
        'spell-ignore': 'تجاهل هذه الكلمة',
        'paste-plain': 'لصق النص بدون تنسيق',
        'table-menu': 'الجدول',
        'cell-fill': 'لون خلفية الخلية',
        'cell-fill-none': 'بدون لون',
        'cell-fill-grey': 'رمادي فاتح',
        'cell-fill-blue': 'أزرق فاتح',
        'cell-fill-green': 'أخضر فاتح',
        'cell-fill-yellow': 'أصفر فاتح',
        'cell-fill-red': 'أحمر فاتح',
        'cell-fill-orange': 'برتقالي فاتح',
        'cell-fill-purple': 'بنفسجي فاتح',
        'cell-align': 'موضع النص داخل الخلية',
        'cell-top': 'أعلى الخلية',
        'cell-middle': 'وسط الخلية',
        'cell-bottom': 'أسفل الخلية',
        'table-lock': 'تثبيت حجم الجدول',
        'clear-cells': 'مسح محتوى الخلايا',
        'table-line': 'لون حدود الجدول',
        'table-line-black': 'أسود',
        'table-line-grey': 'رمادي',
        'table-line-blue': 'أزرق',
        'table-line-green': 'أخضر',
        'table-line-red': 'أحمر',
        'grip-row': 'خيارات الصف',
        'grip-column': 'خيارات العمود',
        'grip-table': 'خيارات الجدول',
        'grip-cell': 'خيارات الخلية',
        'add-row-end': 'إضافة صف في آخر الجدول',
        'add-column-end': 'إضافة عمود في آخر الجدول',
        'picture-float': 'صورة حرة فوق النص، أو داخل السطر',
        'picture-wrap': 'التفاف النص حول الصورة الحرة',
        'picture-lock': 'تثبيت حجم الصورة ومكانها',
        'picture-alt': 'وصف الصورة بالكلمات',
        'picture-crop': 'قص جزء من الصورة',
        'picture-remove': 'حذف الصورة',
        'picture-start': 'الصورة في بداية السطر',
        'picture-center': 'الصورة في وسط السطر',
        'picture-end': 'الصورة في نهاية السطر',
        list: 'قائمة الإدراج',
        none: 'لا شيء بهذا الاسم',
    },
    en: {
        paragraph: 'Paragraph',
        'title-1': 'Title',
        'title-2': 'Subtitle',
        'title-3': 'Smaller title',
        copy: 'Copy',
        cut: 'Cut',
        paste: 'Paste',
        'block-up': 'Move the block up',
        'block-down': 'Move the block down',
        'block-remove': 'Delete the block',
        'add-row': 'Row below',
        'add-row-above': 'Row above',
        'add-column': 'Column after',
        'add-column-before': 'Column before',
        'row-up': 'Move the row up',
        'row-down': 'Move the row down',
        'column-back': 'Move the column before the one before it',
        'column-on': 'Move the column after the one after it',
        'duplicate-row': 'Another row like this one',
        'duplicate-column': 'Another column like this one',
        'title-row': 'Make the first row a row of titles',
        'title-column': 'Make the first column a column of titles',
        'delete-row': 'Delete row',
        'delete-column': 'Delete column',
        'merge-cells': 'Merge the picked cells',
        'split-cell': 'Unmerge the cell',
        'delete-table': 'Delete table',
        'spell-ignore': 'Ignore this word',
        'paste-plain': 'Paste without formatting',
        'table-menu': 'Table',
        'cell-fill': 'Cell background colour',
        'cell-fill-none': 'No colour',
        'cell-fill-grey': 'Light grey',
        'cell-fill-blue': 'Light blue',
        'cell-fill-green': 'Light green',
        'cell-fill-yellow': 'Light yellow',
        'cell-fill-red': 'Light red',
        'cell-fill-orange': 'Light orange',
        'cell-fill-purple': 'Light purple',
        'cell-align': 'Where text stands in the cell',
        'cell-top': 'Top of the cell',
        'cell-middle': 'Middle of the cell',
        'cell-bottom': 'Bottom of the cell',
        'table-lock': 'Keep the table\'s sizes',
        'clear-cells': 'Clear the cells\' contents',
        'table-line': 'Table border colour',
        'table-line-black': 'Black',
        'table-line-grey': 'Grey',
        'table-line-blue': 'Blue',
        'table-line-green': 'Green',
        'table-line-red': 'Red',
        'grip-row': 'Row options',
        'grip-column': 'Column options',
        'grip-table': 'Table options',
        'grip-cell': 'Cell options',
        'add-row-end': 'Add a row at the end of the table',
        'add-column-end': 'Add a column at the end of the table',
        'picture-float': 'Float over the text, or back in the line',
        'picture-wrap': 'Text goes round the floating picture',
        'picture-lock': 'Keep the picture\'s size and place',
        'picture-alt': 'Describe the picture in words',
        'picture-crop': 'Cut the picture to a part of it',
        'picture-remove': 'Delete the picture',
        'picture-start': 'Picture at the start of the line',
        'picture-center': 'Picture in the middle of the line',
        'picture-end': 'Picture at the end of the line',
        list: 'Things to put in',
        none: 'Nothing by that name',
    },
};

/** The grey behind a cell of titles, as the table's plugin gives it. */
const TITLES = 0xf5f5f5ff;

/** What each button of a table's bar is drawn as: a row or a column with a sign beside it. */
const TABLE_DRAWN = {
    'add-row-above': 'M2 9h12v4.5H2zM8 2v5M5.5 4.5h5',
    'add-row': 'M2 2.5h12V7H2zM8 9v5M5.5 11.5h5',
    'add-column-before': 'M9 2h4.5v12H9zM4.5 5.5v5M2 8h5',
    'add-column': 'M2.5 2H7v12H2.5zM11.5 5.5v5M9 8h5',
    'delete-row': 'M2 5h12v6H2zM6.5 6.5l3 3M9.5 6.5l-3 3',
    'delete-column': 'M5 2h6v12H5zM6.5 6.5l3 3M9.5 6.5l-3 3',
    'merge-cells': 'M2 3.5h12v9H2zM3.5 8H7M5.5 6.5L7 8 5.5 9.5M12.5 8H9M10.5 6.5L9 8l1.5 1.5',
    'split-cell': 'M2 3.5h12v9H2zM8 3.5v9M6.5 8h-3M5 6.5L3.5 8 5 9.5M9.5 8h3M11 6.5L12.5 8 11 9.5',
    'title-row': 'M2 3h12v10H2zM2 6.5h12M6 6.5V13M10 6.5V13M4 4.75h8',
    'delete-table': 'M3 4.5h10M6.5 4.5v-2h3v2M4.5 4.5l.7 9h5.6l.7-9',
};

const STYLE = `
.ed-over{position:absolute;z-index:5}
.ed-table-grips{position:absolute;inset:0 auto auto 0;width:0;height:0;z-index:3}
.ed-table-grips>button{position:absolute;box-sizing:border-box;margin:0;padding:0;border:0;cursor:pointer;
background:var(--ed-table-grip,rgb(0 0 0 / .1));border-radius:var(--ed-table-grip-radius,4px);color:var(--ed-table-grip-ink,#495057)}
.ed-table-grips>button:hover,.ed-table-grips>button:focus-visible{background:var(--ed-table-grip-on,#1c7ed6);color:var(--ed-table-grip-on-ink,#fff)}
.ed-table-grips>button{display:flex;align-items:center;justify-content:center;overflow:hidden}
.ed-table-grips>button svg{width:var(--ed-table-grip-icon-size,0px);height:var(--ed-table-grip-icon-size,0px);flex:none;fill:none;stroke:currentColor;stroke-width:2.4;stroke-linecap:round}
.ed-table-grips>.ed-grip-column svg{transform:rotate(90deg)}
.ed-table-grips>.ed-grip-cell{border-radius:50%;background:var(--ed-table-grip-on,#1c7ed6);opacity:.75}
.ed-table-grips>.ed-add-row,.ed-table-grips>.ed-add-column{font:var(--ed-table-add-font,12px/1 system-ui,sans-serif);opacity:0;background:var(--ed-table-add,rgb(0 0 0 / .06))}
.ed-table-grips>.ed-add-row:hover,.ed-table-grips>.ed-add-column:hover,.ed-table-grips>.ed-add-row:focus-visible,.ed-table-grips>.ed-add-column:focus-visible{opacity:1}
.ed-table-grips>.ed-cells-picked{position:absolute;box-sizing:border-box;border:2px solid var(--ed-table-pick,#1c7ed6);border-radius:2px;pointer-events:none}
.ed-over.ed-at-table{z-index:4}
.ed-at-table.ed-from-right svg.ed-turns{transform:scaleX(-1)}
.ed-at-table.ed-upright .ed-bar{flex-direction:column}
.ed-at-table.ed-upright .ed-bar .ed-gap{width:auto;height:1px;align-self:stretch;margin:4px 3px}
.ed-over .ed-bar{border:1px solid var(--ed-bar-line,#d0d4d9);border-radius:var(--ed-float-radius,8px);flex-wrap:nowrap;
box-shadow:var(--ed-float-shadow,var(--ed-list-shadow,0 4px 14px rgb(0 0 0 / .16)));padding:var(--ed-float-pad,3px 4px);background:var(--ed-float-back,var(--ed-bar-back,#f6f7f8))}
.ed-list{min-width:var(--ed-list-width,190px);max-height:280px;overflow-y:auto;padding:var(--ed-list-pad,4px);border-radius:var(--ed-list-radius,8px);box-sizing:border-box;
background:var(--ed-list-back,#fff);color:var(--ed-list-ink,#1f2329);border:1px solid var(--ed-list-line,#d0d4d9);
box-shadow:var(--ed-list-shadow,0 4px 14px rgb(0 0 0 / .16));font:var(--ed-list-font,13px system-ui,sans-serif)}
.ed-list button{display:flex;align-items:center;gap:var(--ed-list-gap,8px);width:100%;min-height:var(--ed-list-item-height,auto);box-sizing:border-box;padding:var(--ed-list-item-pad,6px 10px);border:0;border-radius:var(--ed-list-item-radius,6px);background:none;color:inherit;
font:inherit;text-align:start;cursor:pointer;white-space:nowrap}
.ed-list .ed-list-words{flex:1}
.ed-list .ed-list-icon{display:inline-flex;align-items:center;justify-content:center;width:var(--ed-list-icon-size,16px);height:var(--ed-list-icon-size,16px);flex:none;color:var(--ed-list-icon,currentColor)}
.ed-list .ed-list-icon svg{width:100%;height:100%}
.ed-list .ed-list-icon svg:not(.ed-icon){fill:none;stroke:currentColor;stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round}
.ed-list kbd{font:inherit;font-size:.9em;color:var(--ed-list-keys,#868e96);margin-inline-start:16px}
.ed-list .ed-list-more{color:var(--ed-list-keys,#868e96)}
.ed-list[dir="rtl"] .ed-list-more{transform:scaleX(-1)}
.ed-list button[aria-expanded="true"]{background:var(--ed-list-on,#e6edff)}
.ed-list button[aria-selected="true"]{background:var(--ed-list-on,#e6edff)}
.ed-list button:disabled{opacity:.4;cursor:default}
.ed-list hr{border:0;border-top:1px solid var(--ed-list-line,#d0d4d9);margin:4px 2px}
.ed-list button:hover:not(:disabled){background:var(--ed-list-hover,var(--ed-list-on,#e6edff))}
.ed-list .ed-list-heading{padding:var(--ed-list-heading-pad,8px 10px 4px);font:var(--ed-list-heading-font,600 11px system-ui,sans-serif);color:var(--ed-list-heading-ink,#868e96);text-transform:var(--ed-list-heading-case,none)}
.ed-list p{margin:0;padding:var(--ed-list-item-pad,6px 10px);opacity:.6}
`;

function styled(root) {
    const home = root instanceof ShadowRoot ? root : root.head;
    if (!home.querySelector('style[data-ed-menus]')) {
        const style = (root.ownerDocument ?? root).createElement('style');
        style.dataset.edMenus = '';
        style.textContent = STYLE;
        home.append(style);
    }
}

export function menus(view, options = {}) {
    const page = view.host.ownerDocument;
    const lang = spoken(view.host, options.lang);
    const words = { ...(BAR_WORDS[lang] ?? BAR_WORDS.ar), ...(WORDS[lang] ?? WORDS.ar), ...options.words };
    const dir = options.dir ?? (lang === 'ar' ? 'rtl' : 'ltr');
    // The lists at the mouse and at the grips show what cannot be done there grey, where asked; else they leave it out.
    const greyed = options.greyed === true;
    styled(view.host.getRootNode());
    const undo = [];
    const listen = (target, name, heard, how) => {
        target.addEventListener(name, heard, how);
        undo.push(() => target.removeEventListener(name, heard, how));
    };
    // An entry as the list shows it: its words, its picture and keys, what it does or the entries
    // it opens, whether it may be done now.
    const entry = (given) => {
        if (given === '|') {
            return given;
        }
        // Words over a group of entries, that nothing is done by.
        if (given && typeof given === 'object' && given.heading !== undefined && !given.run && !given.items) {
            return { heading: String(given.heading), can: () => true };
        }
        const known = typeof given === 'string' ? { name: given, ...(ENTRIES[given] ?? ITEMS[given]) } : given;
        const items = known.items ? known.items.map(entry) : null;
        if (!known.run && !items && !known.panel) {
            throw new Error(`the menus know no entry named ${known.name}`);
        }
        const can = () => {
            if (items) {
                return items.some((one) => one !== '|' && one.heading === undefined && one.can());
            }
            if (view.editable === false) {
                return known.name === 'copy' && view.picked() !== null;
            }
            if (known.needs === 'picked') {
                return view.picked() !== null;
            }
            const command = known.can ?? known.command;
            return typeof command === 'function' ? command(view) : command ? view.can(...command) : true;
        };
        const label = known.label ?? words[known.name] ?? known.name;
        return { name: known.name, label, icon: known.icon, draw: known.draw, keys: keysOf(known.keys ?? KEYS[known.name]), file: known.file, run: known.run, panel: known.panel, can, items };
    };

    const drawing = (path) => {
        const svg = page.createElementNS('http://www.w3.org/2000/svg', 'svg');
        svg.setAttribute('viewBox', '0 0 16 16');
        svg.setAttribute('aria-hidden', 'true');
        const line = page.createElementNS('http://www.w3.org/2000/svg', 'path');
        line.setAttribute('d', DRAWN[path] ?? path);
        svg.append(line);
        return svg;
    };

    // What stands over the pages keeps its presses to itself: the pages under it put no caret.
    const shield = (box) => {
        for (const name of ['pointerdown', 'mousedown', 'contextmenu', 'dblclick']) {
            box.addEventListener(name, (event) => {
                event.stopPropagation();
                if (name === 'contextmenu') {
                    event.preventDefault();
                }
            });
        }
    };

    // --- The list: at a `/`, at the `+` beside a block, at the other button of the mouse. ---
    // `list` is the list opened and, under `levels`, it and the lists its entries opened, each beside the last.
    let list = null;
    const close = () => {
        for (const level of list?.levels ?? []) {
            level.box.remove();
        }
        list = null;
    };
    const top = () => list.levels.at(-1);
    let busy = false;
    // Where an application's panel stands: an element over the pages at the entry that opened it.
    let anchor = null;
    const choose = (found, button) => {
        if (found.items) {
            unfold(list.levels.find((level) => level.shown.includes(found)), found, true);
            return;
        }
        const before = list?.before;
        const rect = button?.getBoundingClientRect() ?? null;
        close();
        if (found.panel) {
            if (!found.can()) {
                return;
            }
            anchor?.remove();
            anchor = page.createElement('div');
            anchor.className = 'ed-panel-anchor';
            const pages = view.pages.getBoundingClientRect();
            if (rect) {
                Object.assign(anchor.style, { position: 'absolute', left: `${rect.left - pages.left}px`, top: `${rect.top - pages.top}px`, width: `${rect.width}px`, height: `${rect.height}px`, pointerEvents: 'none' });
            }
            view.pages.append(anchor);
            const done = () => {
                anchor?.remove();
                anchor = null;
                view.focus();
            };
            found.panel(view, { rect, anchor, close: done, dir });
            return;
        }
        // What could be done when the list opened may not be now.
        if (!found.can()) {
            return;
        }
        busy = true;
        before?.();
        busy = false;
        if (found.file) {
            const input = page.createElement('input');
            input.type = 'file';
            input.accept = found.file;
            input.addEventListener('change', () => input.files[0] && found.run(view, input.files[0]));
            input.click();
        } else {
            Promise.resolve(found.run(view)).catch(() => {});
        }
        view.focus();
    };
    const mark = (level, at) => {
        level.at = at;
        level.buttons.forEach((button, index) => button.setAttribute('aria-selected', String(index === at)));
        level.buttons[at]?.scrollIntoView({ block: 'nearest' });
    };
    // Lists opened from a level's entries go; the level is the last again.
    const fold = (level) => {
        while (list && list.levels.at(-1) !== level && list.levels.length > 1) {
            const gone = list.levels.pop();
            gone.box.remove();
            gone.from?.setAttribute('aria-expanded', 'false');
        }
    };
    /** A box of entries, as a list shows them; `hides` leaves out those that cannot be done. */
    const filled = (entries, hides, from, depth) => {
        const box = page.createElement('div');
        box.className = from ? `ed-over ed-list ed-list-${from}` : 'ed-over ed-list';
        // What opened it, for the page's CSS: `context`, `slash`, `plus`, `block`, `row-grip`, ….
        box.dataset.list = from;
        box.dataset.depth = String(depth);
        box.setAttribute('part', from ? `list ${from}-list` : 'list');
        box.dir = dir;
        box.setAttribute('role', 'menu');
        box.setAttribute('aria-label', words.list);
        shield(box);
        const level = { box, buttons: [], shown: [], at: -1, from: null };
        const pictured = entries.some((found) => found !== '|' && (found.icon || found.draw));
        let lined = true;
        for (const found of entries) {
            if (found === '|') {
                if (!lined) {
                    box.append(page.createElement('hr'));
                    lined = true;
                }
                continue;
            }
            if (found.heading !== undefined) {
                const heading = page.createElement('div');
                heading.className = 'ed-list-heading';
                heading.setAttribute('role', 'presentation');
                heading.textContent = found.heading;
                box.append(heading);
                lined = false;
                continue;
            }
            const may = found.can();
            // A list at the mouse shows only what can be done there; a list of things to put in
            // shows them all, the ones that cannot be put here grey.
            if (!may && hides) {
                continue;
            }
            const button = page.createElement('button');
            button.type = 'button';
            button.dataset.entry = found.name;
            button.setAttribute('role', 'menuitem');
            if (pictured) {
                const picture = page.createElement('span');
                picture.className = 'ed-list-icon';
                const drawn = found.icon ? iconOf(page, found.icon) : found.draw ? drawing(found.draw) : null;
                if (drawn) {
                    picture.append(drawn);
                }
                button.append(picture);
            }
            const said = page.createElement('span');
            said.className = 'ed-list-words';
            said.textContent = found.label;
            button.append(said);
            if (found.keys) {
                const keys = page.createElement('kbd');
                keys.textContent = found.keys;
                button.append(keys);
            }
            if (found.panel) {
                button.setAttribute('aria-haspopup', 'dialog');
            }
            if (found.items) {
                button.setAttribute('aria-haspopup', 'menu');
                button.setAttribute('aria-expanded', 'false');
                const more = page.createElement('span');
                more.className = 'ed-list-more';
                more.textContent = '›';
                button.append(more);
            }
            button.disabled = !may;
            button.addEventListener('pointerdown', (event) => event.preventDefault());
            button.addEventListener('click', () => choose(found, button));
            button.addEventListener('pointerenter', () => {
                if (!button.disabled && list) {
                    fold(level);
                    mark(level, level.buttons.indexOf(button));
                    if (found.items) {
                        unfold(level, found, false);
                    }
                }
            });
            box.append(button);
            if (may) {
                level.buttons.push(button);
                level.shown.push(found);
            }
            lined = false;
        }
        if (box.lastElementChild?.tagName === 'HR') {
            box.lastElementChild.remove();
        }
        if (!box.childElementCount) {
            const none = page.createElement('p');
            none.textContent = words.none;
            box.append(none);
        }
        return level;
    };
    // What the window shows of the pages, in their pixels: from its top to its bottom.
    const seenOf = () => {
        const [pages, host] = [view.pages.getBoundingClientRect(), view.host.getBoundingClientRect()];
        return [Math.max(host.top, 0) - pages.top + 4, Math.min(host.bottom, page.defaultView.innerHeight) - pages.top - 4];
    };
    /** Open the entries of `found`, of a list's `level`, beside its entry; with `keyed`, the keys go into it. */
    const unfold = (level, found, keyed) => {
        if (!level) {
            return;
        }
        fold(level);
        const button = level.buttons[level.shown.indexOf(found)];
        if (!button || button.getAttribute('aria-expanded') === 'true') {
            if (keyed && list.levels.at(-1) !== level) {
                mark(top(), 0);
            }
            return;
        }
        const next = filled(found.items, list.hides, list.from, list.levels.length);
        next.from = button;
        button.setAttribute('aria-expanded', 'true');
        view.pages.append(next.box);
        list.levels.push(next);
        // Beside its entry, on the side the lists read toward; on the other where the pages have no room there.
        const pages = view.pages.getBoundingClientRect();
        const at = button.getBoundingClientRect();
        const wide = next.box.offsetWidth;
        const after = dir === 'rtl' ? at.left - pages.left - wide + 2 : at.right - pages.left - 2;
        const before = dir === 'rtl' ? at.right - pages.left - 2 : at.left - pages.left - wide + 2;
        const fits = (left) => left >= 4 && left + wide <= view.pages.clientWidth - 4;
        next.box.style.left = `${fits(after) ? after : fits(before) ? before : Math.max(4, view.pages.clientWidth - wide - 4)}px`;
        const seen = seenOf();
        next.box.style.maxHeight = `${Math.max(seen[1] - seen[0], 80)}px`;
        const tall = next.box.offsetHeight;
        next.box.style.top = `${Math.max(Math.min(at.top - pages.top - 5, seen[1] - tall), seen[0])}px`;
        if (keyed) {
            mark(next, 0);
        }
    };
    /** Show `entries` at a place of `view.pages`; `before` is done before the one chosen. */
    const open = (entries, spot, { before = null, hides = false, from = '' } = {}) => {
        close();
        const level = filled(entries, hides, from, 0);
        const box = level.box;
        view.pages.append(box);
        // Kept inside the pages: turned to the other side of its place where it would run out.
        const wide = view.pages.clientWidth;
        const left = dir === 'rtl' ? spot.left - box.offsetWidth : spot.left;
        box.style.left = `${Math.min(Math.max(left, 4), Math.max(wide - box.offsetWidth - 4, 4))}px`;
        // And inside what the window shows of them: over its place where there is no room under
        // it, and no taller than the window, with the rest scrolled to.
        const seen = seenOf();
        box.style.maxHeight = `${Math.max(seen[1] - seen[0], 80)}px`;
        box.style.overflowY = 'auto';
        const tall = box.offsetHeight;
        const over = (spot.over ?? spot.top - 24) - tall - 4;
        const down = spot.top + tall <= seen[1] ? spot.top : over >= seen[0] ? over : Math.max(seen[0], seen[1] - tall);
        box.style.top = `${down}px`;
        list = { box, levels: [level], before, hides, from };
        if (level.buttons.length) {
            mark(level, 0);
        }
    };
    view.onKey = (event) => {
        if (!list && event.key === 'Escape' && (over || at_picture)) {
            hushed = true;
            view.pictured = null;
            lift();
            leave();
            return true;
        }
        if (!list) {
            return false;
        }
        const level = top();
        const [inward, outward] = dir === 'rtl' ? ['ArrowLeft', 'ArrowRight'] : ['ArrowRight', 'ArrowLeft'];
        if (event.key === 'Escape' || (event.key === outward && list.levels.length > 1)) {
            if (list.levels.length > 1) {
                fold(list.levels.at(-2));
                return true;
            }
            close();
            dismissed = view.before();
            return true;
        }
        if (!level.buttons.length) {
            return false;
        }
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            const step = event.key === 'ArrowDown' ? 1 : -1;
            mark(level, (level.at + step + level.buttons.length) % level.buttons.length);
            return true;
        }
        const found = level.shown[level.at];
        if (event.key === inward && found?.items) {
            unfold(level, found, true);
            return true;
        }
        if (event.key === 'Enter' || event.key === 'Tab') {
            if (found) {
                choose(found, level.buttons[level.at]);
            }
            return true;
        }
        return false;
    };
    // A list the mouse opened is about a place the window showed: scrolled away from, it closes.
    listen(view.host, 'scroll', () => list && !slashed && close());
    // A press anywhere else closes the list — also from inside a part of the page with a root of its own.
    listen(page, 'pointerdown', (event) => list && !list.levels.some((level) => event.composedPath().includes(level.box)) && close(), true);

    // --- A `/` where a block starts: the list of things to put in, narrowed by what follows. ---
    const slash = options.slash === false ? null : (options.slash ?? SLASH).map(entry);
    let dismissed = null;
    let slashed = false;
    const narrowed = (query) => {
        const wanted = query.toLowerCase();
        const fits = (found) => found.label.toLowerCase().includes(wanted) || found.name.toLowerCase().includes(wanted);
        // What the lists inside hold is looked for too, and shown as one list.
        const leaves = (entries) => entries.flatMap((found) => (found === '|' || found.heading !== undefined ? [] : found.items ? leaves(found.items) : [found]));
        return leaves(slash).filter(fits);
    };
    const typed = () => {
        if (!slash || busy || view.editable === false) {
            return;
        }
        const before = view.before();
        const caret = view.state.caret;
        const asked = /^\/(\S{0,30})$/.exec(before);
        if (!asked || !caret || before === dismissed) {
            if (slashed) {
                close();
                slashed = false;
            }
            dismissed = asked ? dismissed : null;
            return;
        }
        const found = asked[1] ? narrowed(asked[1]) : slash;
        // What was typed to ask goes before the thing asked for comes: a sign at a time, whatever
        // a sign is made of.
        const erase = () => {
            for (let n = [...before].length; n > 0 && view.before() !== ''; n -= 1) {
                view.run('delete-backward');
            }
        };
        const spot = view.spot({ page: caret.page, x: caret.x, y: caret.y + caret.height });
        const over = view.spot({ page: caret.page, x: caret.x, y: caret.y }).top;
        open(found, { left: spot.left, top: spot.top + 4, over }, { before: erase, from: 'slash' });
        slashed = true;
    };

    // --- A `+` beside the block under the mouse: the same list, for that block. ---
    if (slash && options.plus !== false) {
        view.onPlus = (block) => {
            const spot = view.spot({ page: block.page, x: block.x, y: block.y });
            const place = new Request().click(block.page, block.x + 1, block.y + 1, false);
            view.send(place);
            open(slash, { left: spot.left, top: spot.top + 22 }, { from: 'plus' });
            slashed = false;
        };
    }

    // --- A press on the grip beside a block: what can be done with that block. ---
    if (options.block !== false) {
        let held = null;
        const remove = {
            name: 'block-remove',
            command: () => held !== null && view.can('remove-block', { ref: held }),
            run: () => view.run('remove-block', { ref: held }),
        };
        const about = (options.block ?? BLOCK).map((given) => entry(given === 'block-remove' ? remove : given));
        view.onGrip = (block) => {
            held = block.id;
            const spot = view.spot({ page: block.page, x: block.x, y: block.y });
            view.send(new Request().click(block.page, block.x + 1, block.y + 1, false));
            open(about, { left: spot.left, top: spot.top + 22 }, { from: 'block' });
            slashed = false;
        };
    }

    // --- The other button of the mouse: what can be done where it was pressed. ---
    const context = options.context === false ? null : (options.context ?? CONTEXT).map(entry);
    if (context) {
        listen(view.pages, 'contextmenu', (event) => {
            event.preventDefault();
            const at = view.place(event);
            // Pressed outside what is picked, it puts the caret there first: what the list does is
            // done where the press was.
            const ends = view.picked();
            const within = () => {
                const [a, b] = ends;
                const first = a.page < b.page || (a.page === b.page && a.y <= b.y) ? a : b;
                const last = first === a ? b : a;
                const from = [first.page, first.y];
                const to = [last.page, last.y + last.height];
                const after = at.page > from[0] || (at.page === from[0] && at.y >= from[1]);
                const before = at.page < to[0] || (at.page === to[0] && at.y <= to[1]);
                return after && before;
            };
            if (!ends || !within()) {
                view.send(new Request().click(at.page, at.x, at.y, false));
            }
            // On a word no dictionary knows, the words it may have been meant to be come first:
            // one chosen takes its place. Then, to leave the word alone from now on.
            const slip = view.editable !== false && view.spelling?.shown !== false && (!ends || !within()) ? view.spelling?.wordAt(at.page, at.x, at.y) : null;
            const set_right = slip
                ? [
                      ...slip.suggestions.map((word) => ({ name: `spell:${word}`, label: word, run: () => view.run('insert-text', { text: word }), can: () => true })),
                      { name: 'spell-ignore', label: words['spell-ignore'], run: () => view.spelling?.ignore(slip.word), can: () => true },
                      '|',
                  ]
                : [];
            const spot = view.spot(at);
            open([...set_right, ...context], { left: spot.left, top: spot.top }, { hides: !greyed, from: 'context' });
            slashed = false;
            // The keys stay the pages': the arrows walk the list, a letter is written.
            view.focus();
        });
    }

    // --- A small bar over text picked with the mouse. ---
    const picked = options.picked === false ? null : (options.picked ?? PICKED);
    let over = null;
    let held = false;
    // Escape sends the bar away until something else is picked.
    let hushed = false;
    const lift = () => {
        over?.bar.destroy();
        over?.box.remove();
        over = null;
    };
    // --- A small bar at the picture last pressed on. ---
    const pictures = options.picture === false ? null : (options.picture ?? PICTURE);
    const about = (does) => () => {
        const found = view.pictureHeld();
        return found ? does(found) : false;
    };
    const PICTURES = {
        'picture-float': {
            draw: 'M3 3h7v5H3zM12 6v7H5',
            on: about((found) => found.floats === true),
            can: about((found) => !found.locked),
            run: about(({ index, floats }) => view.run('set-image-place', floats ? { index } : { index, x: 0, y: 0 })),
        },
        // The text of its block goes round a picture that floats, or lies under it.
        'picture-wrap': {
            draw: 'M2 3h12M2 13h12M9.5 6.5h4.5M9.5 9.5h4.5M2.5 6h5v4h-5z',
            on: about((found) => found.wraps === true),
            can: about((found) => found.floats === true && !found.locked),
            run: about(({ index, wraps }) => view.run('set-image-wrap', { index, value: !wraps })),
        },
        'picture-lock': {
            draw: 'M4.5 7.5h7v6h-7zM6 7.5V5.5a2 2 0 0 1 4 0v2',
            on: about((found) => found.locked === true),
            run: about(({ index, locked }) => view.run('set-image-lock', { index, value: !locked })),
        },
        'picture-alt': {
            glyph: 'Aa',
            on: about((found) => Boolean(found.alt)),
            run: about(({ index }) => view.describePicture(index)),
        },
        'picture-crop': {
            draw: 'M4.5 1.5v10h10M1.5 4.5h10v10',
            can: about((found) => !found.locked && found.width !== undefined),
            run: about(({ index }) => view.cropPicture(index)),
        },
        // A picture in its line stands where its line's text does: at the start, in the middle, at the end.
        ...Object.fromEntries(['start', 'center', 'end'].map((side) => [`picture-${side}`, {
            draw: `align-${side}`,
            flips: side !== 'center',
            on: about((found) => !found.floats && (view.look().attrs.align ?? 'start') === side),
            can: about((found) => !found.floats && !found.locked),
            run: about((found) => {
                const k = 64;
                view.send(new Request().click(found.page, found.x + k, found.y + found.height / 2, false).run('set-align', side === 'start' ? {} : { value: side }));
            }),
        }])),
        'picture-remove': {
            draw: 'M3 4.5h10M6.5 4.5v-2h3v2M4.5 4.5l.7 9h5.6l.7-9',
            run: about(({ index }) => {
                view.run('remove-image', { index });
                view.pictured = null;
            }),
        },
    };
    let at_picture = null;
    const leave = () => {
        at_picture?.bar.destroy();
        at_picture?.box.remove();
        at_picture = null;
    };
    const beside = () => {
        const found = pictures && !view.touching && view.editable !== false && !list ? view.pictureHeld() : null;
        if (!found || found.page === undefined) {
            leave();
            return false;
        }
        if (!at_picture) {
            const box = page.createElement('div');
            box.className = 'ed-over ed-float ed-at-picture';
            shield(box);
            view.pages.append(box);
            const items = pictures.map((given) => (typeof given === 'string' && PICTURES[given] ? { name: given, ...PICTURES[given] } : given));
            at_picture = { box, bar: toolbar(view, box, { items, lang, dir, words }) };
        }
        const spot = view.spot(found);
        const wide = view.pages.clientWidth;
        const { offsetWidth, offsetHeight } = at_picture.box;
        at_picture.box.style.left = `${Math.min(Math.max(spot.left, 4), Math.max(wide - offsetWidth - 4, 4))}px`;
        // Over the picture; under it where there is no room above.
        const above = spot.top - offsetHeight - 8;
        at_picture.box.style.top = `${above >= 0 ? above : spot.top + found.height * (view.scale / 64) + 8}px`;
        return true;
    };

    // --- A small bar at the table the caret is in. ---
    const tables = options.table === false ? null : (options.table ?? TABLE);
    /**
     * The table the caret is in, as its cells on the caret's page tell it: the box around them,
     * whether its columns run from the right, and whether its first row is one of titles.
     */
    const tabled = () => {
        const caret = view.state.caret;
        if (!tables || !caret || view.touching || view.editable === false || !view.can('delete-table')) {
            return null;
        }
        // The caret's cell is the one it stands in — the smallest, where a table is in a cell.
        const [x, y] = [caret.x, caret.y + caret.height / 2];
        const far = (cell) => Math.max(cell.x - x, x - cell.x - cell.width, 0) + Math.max(cell.y - y, y - cell.y - cell.height, 0);
        const cells = view.cellsOn(caret.page);
        const [own] = [...cells].sort((a, b) => far(a) - far(b) || a.width * a.height - b.width * b.height);
        if (!own) {
            return null;
        }
        const rest = cells.filter((cell) => cell.table === own.table);
        const left = Math.min(...rest.map((cell) => cell.x));
        const top = Math.min(...rest.map((cell) => cell.y));
        const beside = rest.find((cell) => cell.row === own.row && cell.col > own.col) ?? rest.find((cell) => cell.row === own.row && cell.col < own.col);
        return {
            page: caret.page,
            x: left,
            y: top,
            width: Math.max(...rest.map((cell) => cell.x + cell.width)) - left,
            height: Math.max(...rest.map((cell) => cell.y + cell.height)) - top,
            fromRight: beside ? beside.x < own.x === beside.col > own.col : dir === 'rtl',
            titled: rest.some((cell) => cell.row === 0 && cell.fill === TITLES),
        };
    };
    const TABLES = Object.fromEntries(Object.entries(TABLE_DRAWN).map(([name, draw]) => [name, { draw, command: ENTRIES[name].can, run: ENTRIES[name].run }]));
    // The first row is made titles, or plain again where it is titles already.
    Object.assign(TABLES['title-row'], {
        on: () => tabled()?.titled === true,
        can: () => view.can('set-table-titles', { row: tabled()?.titled !== true }),
        run: () => view.run('set-table-titles', { row: tabled()?.titled !== true }),
    });
    // Room left beside the table for its grips and its signs that add a row or a column.
    const gapNow = () => (options.grips === false ? 0 : Math.max(...gripSizes().slice(0, 2)) + 6);
    let at_table = null;
    const untable = () => {
        at_table?.bar.destroy();
        at_table?.box.remove();
        at_table = null;
    };
    const table = () => {
        const found = tabled();
        if (!found) {
            untable();
            return;
        }
        if (!at_table) {
            const box = page.createElement('div');
            box.className = 'ed-over ed-float ed-at-table';
            shield(box);
            view.pages.append(box);
            const items = tables.map((given) => (typeof given === 'string' && TABLES[given] ? { name: given, ...TABLES[given] } : given));
            at_table = { box, bar: toolbar(view, box, { items, lang, dir, words }) };
            // A column comes before another on the side the table starts at: its sign turns with the table.
            for (const drawing of box.querySelectorAll('[data-item^="add-column"] svg')) {
                drawing.classList.add('ed-turns');
            }
        }
        const box = at_table.box;
        const gap = gapNow();
        box.classList.toggle('ed-from-right', found.fromRight);
        box.classList.remove('ed-upright');
        const k = view.scale / 64;
        const spot = view.spot(found);
        let { offsetWidth, offsetHeight } = box;
        // What of the pages the window shows, in the pages' own pixels.
        const [seen, all] = [view.host.getBoundingClientRect(), view.pages.getBoundingClientRect()];
        const top = seen.top - all.top + (view.covered?.() ?? 0);
        const bottom = Math.min(seen.top - all.top + view.host.clientHeight, view.pages.clientHeight);
        const left = Math.max(seen.left - all.left, 0) + 4;
        const right = () => Math.min(seen.left - all.left + view.host.clientWidth, view.pages.clientWidth) - offsetWidth - 4;
        const put = (x, y) => {
            box.style.left = `${Math.min(Math.max(x, left), Math.max(right(), left))}px`;
            box.style.top = `${Math.max(y, 0)}px`;
        };
        // Whether a line of text of the table's page reaches into the band from `from` to `to`, outside the table.
        const end = found.y + found.height;
        const texted = (from, to) => [from, (from + to) / 2, to].some((y) => {
            const line = view.aim(found.page, found.x + found.width / 2, y);
            return line && line.page === found.page && (line.y + line.height <= found.y + 64 || line.y >= end - 64) && line.y < to && line.y + line.height > from;
        });
        const need = (offsetHeight + 8 + gap) / k;
        const roomAbove = !texted(found.y - need, found.y - 1);
        const roomUnder = !texted(end + 1, end + need);
        const above = spot.top - offsetHeight - 6 - gap;
        const under = spot.top + found.height * k + 6 + gap;
        const from = found.fromRight ? spot.left + found.width * k - offsetWidth : spot.left;
        // Over the table's top edge, or under its last row, where no line of text is there and the window shows it.
        if (roomAbove && above >= top) {
            put(from, above);
            return;
        }
        if (roomUnder && under + offsetHeight <= bottom) {
            put(from, under);
            return;
        }
        // Text stands close around it: upright in the margin at the side the table ends at, beside the rows shown.
        box.classList.add('ed-upright');
        ({ offsetWidth, offsetHeight } = box);
        const pageLeft = view.leftOf(found.page);
        const outside = found.fromRight ? spot.left - pageLeft : pageLeft + view.pageSize(found.page).width - spot.left - found.width * k;
        const x = found.fromRight ? spot.left - offsetWidth - 4 - gap : spot.left + found.width * k + 4 + gap;
        if (outside >= offsetWidth + 8 + gap && x >= left - 4 && x <= right() + 4) {
            box.style.left = `${x}px`;
            box.style.top = `${Math.max(Math.min(Math.max(spot.top, top + 4), bottom - 4 - offsetHeight), top + 4, 0)}px`;
            return;
        }
        // A margin too narrow for it: over the table's top edge, under it, or at the window's edge further from the caret.
        box.classList.remove('ed-upright');
        ({ offsetWidth, offsetHeight } = box);
        const caret = view.spot(view.state.caret).top;
        const edge = caret - top < bottom - caret ? bottom - offsetHeight - 4 : top + 4;
        put(from, above >= top ? above : under + offsetHeight <= bottom ? under : edge);
    };
    if (tables) {
        // The window shows another part of the table: the bar stays where it can be seen.
        let moving = 0;
        listen(view.host, 'scroll', () => {
            if (at_table && !moving) {
                moving = requestAnimationFrame(() => {
                    moving = 0;
                    table();
                });
            }
        });
        undo.push(() => cancelAnimationFrame(moving));
    }

    // --- Grips at the table under the mouse, or the caret's: a row's, a column's, the table's and
    // a cell's, each opening a list of what can be done to it, and signs that add a row or a column at the end. ---
    const gripped = options.grips === false ? null : { row: ROW_GRIP, column: COLUMN_GRIP, table: TABLE_GRIP, cell: CELL_GRIP, ...options.grips };
    let grips = null;
    let hovered = null;
    const ungrip = () => {
        grips?.box.remove();
        grips = null;
    };
    /** The table a place of a page is in or near, as its cells on that page tell it, with its rows and columns. */
    const tableAt = (page_, x, y, near) => {
        const cells = view.cellsOn(page_);
        const within = (cell, pad) => x >= cell.x - pad && x <= cell.x + cell.width + pad && y >= cell.y - pad && y <= cell.y + cell.height + pad;
        const own = cells.filter((cell) => within(cell, 0)).sort((a, b) => a.width * a.height - b.width * b.height)[0]
            ?? cells.filter((cell) => within(cell, near)).sort((a, b) => a.width * a.height - b.width * b.height)[0];
        if (!own) {
            return null;
        }
        const rest = cells.filter((cell) => cell.table === own.table);
        const left = Math.min(...rest.map((cell) => cell.x));
        const top_ = Math.min(...rest.map((cell) => cell.y));
        const right = Math.max(...rest.map((cell) => cell.x + cell.width));
        const bottom = Math.max(...rest.map((cell) => cell.y + cell.height));
        const beside = rest.find((cell) => cell.row === own.row && cell.col !== own.col);
        const fromRight = beside ? beside.x < own.x === beside.col > own.col : dir === 'rtl';
        // Each row and column by its unmerged cells: where it starts and how far it runs.
        const lines = (key, at, size) => {
            const found = new Map();
            for (const cell of rest) {
                const was = found.get(cell[key]);
                if (!was || cell[size] < was[1]) {
                    found.set(cell[key], [cell[at], cell[size], cell]);
                }
            }
            return [...found.entries()].sort((a, b) => a[0] - b[0]).map(([index, [from, length, cell]]) => ({ index, from, length, cell }));
        };
        return { page: page_, table: own.table, cell: own, cells: rest, left, top: top_, right, bottom, fromRight, rows: lines('row', 'y', 'height'), cols: lines('col', 'x', 'width') };
    };
    const gripSizes = () => {
        const said = getComputedStyle(view.pages);
        const length = (name, otherwise) => parseFloat(said.getPropertyValue(name)) || otherwise;
        const size = length('--ed-table-grip-size', 10);
        // How much of its row or column a grip runs along, and how large the table's grip at its corner is.
        const part = Math.min(Math.max(length('--ed-table-grip-length', 1), 0.05), 1);
        return [size, length('--ed-table-add-size', 12), length('--ed-table-cell-grip-size', 12), part, length('--ed-table-corner-size', size)];
    };
    const into = (found, cell) => view.send(new Request().click(found.page, cell.x + cell.width / 2, cell.y + Math.min(cell.height / 2, 6 * 64), false));
    const button = (className, label, run) => {
        const one = page.createElement('button');
        one.type = 'button';
        one.className = className;
        tip(view, one, label);
        if (/^ed-grip-(row|column|table)$/.test(className)) {
            one.append(drawing('M6 4h.01M10 4h.01M6 8h.01M10 8h.01M6 12h.01M10 12h.01'));
        }
        one.addEventListener('pointerdown', (event) => event.preventDefault());
        one.addEventListener('click', (event) => {
            event.stopPropagation();
            run(one.getBoundingClientRect());
        });
        return one;
    };
    const menuAt = (at, entries, from) => {
        const pages = view.pages.getBoundingClientRect();
        open(entries.map(entry), { left: (dir === 'rtl' ? at.right : at.left) - pages.left, top: at.bottom - pages.top + 4 }, { hides: !greyed, from });
        slashed = false;
        view.focus();
    };
    // The cells picked, as one box over the table, where more than one is.
    const pickedBox = (found) => {
        const ends = view.picked();
        if (!ends) {
            return null;
        }
        const of = (end) => found.cells.find((cell) => end.page === found.page && end.x >= cell.x && end.x <= cell.x + cell.width && end.y >= cell.y && end.y < cell.y + cell.height);
        const [a, b] = ends.map(of);
        if (!a || !b || a === b) {
            return null;
        }
        const [rows, cols] = [[Math.min(a.row, b.row), Math.max(a.row, b.row)], [Math.min(a.col, b.col), Math.max(a.col, b.col)]];
        const inside = found.cells.filter((cell) => cell.row >= rows[0] && cell.row <= rows[1] && cell.col >= cols[0] && cell.col <= cols[1]);
        const left = Math.min(...inside.map((cell) => cell.x));
        const top_ = Math.min(...inside.map((cell) => cell.y));
        return { left, top: top_, width: Math.max(...inside.map((cell) => cell.x + cell.width)) - left, height: Math.max(...inside.map((cell) => cell.y + cell.height)) - top_ };
    };
    const grip = () => {
        const caret = view.state.caret;
        const found = !gripped || view.touching || view.editable === false ? null
            : (hovered && tableAt(hovered.page, hovered.x, hovered.y, 18 * 64)) ?? (caret && view.can('delete-table') ? tableAt(caret.page, caret.x, caret.y + caret.height / 2, 0) : null);
        if (!found) {
            ungrip();
            return;
        }
        if (!grips) {
            const box = page.createElement('div');
            box.className = 'ed-table-grips';
            shield(box);
            view.pages.append(box);
            grips = { box };
        }
        const box = grips.box;
        const k = view.scale / 64;
        const spot = view.spot({ page: found.page, x: found.left, y: found.top });
        const [wide, tall] = [(found.right - found.left) * k, (found.bottom - found.top) * k];
        const start = found.fromRight ? spot.left + wide : spot.left;
        const out = (by) => (found.fromRight ? start + by : start - by);
        // The row and the column under the mouse, or the caret's.
        const place = hovered && hovered.page === found.page ? hovered : view.state.caret;
        const py = place ? place.y + (place.height ?? 0) / 2 : found.top;
        const px = place ? place.x : found.left;
        const row = found.rows.find((one) => py >= one.from && py < one.from + one.length) ?? found.rows[0];
        const col = found.cols.find((one) => px >= one.from && px <= one.from + one.length) ?? found.cols[0];
        const own = caret && found.cells.find((cell) => caret.page === found.page && caret.x >= cell.x && caret.x <= cell.x + cell.width && caret.y >= cell.y && caret.y < cell.y + cell.height);
        const picked = pickedBox(found);
        // Made again only where something it shows has changed: a button under the mouse stays the one it is.
        const key = JSON.stringify([found.page, found.left, found.top, found.right, found.bottom, row.index, col.index, own?.row, own?.col, picked, view.scale, spot, found.cells.length]);
        if (grips.key === key) {
            return;
        }
        grips.key = key;
        box.replaceChildren();
        // How thick the grips and the signs are, and the cell's grip, as the page's CSS says.
        const [size, add, dot, part, corner] = gripSizes();
        const along = (length) => Math.max(part < 1 ? length * part : length - 4, 6);
        const inset = (length) => (length - along(length)) / 2;
        const put = (one, left, top_, width, height) => {
            Object.assign(one.style, { left: `${left}px`, top: `${top_}px`, width: `${width}px`, height: `${height}px` });
            box.append(one);
        };
        const say = (name) => words[name] ?? name;
        if (gripped.row) {
            const one = button('ed-grip-row', say('grip-row'), (pressed) => {
                into(found, row.cell);
                view.run('pick-row');
                menuAt(pressed, gripped.row, 'row-grip');
            });
            put(one, found.fromRight ? out(4) : out(size + 4), spot.top + (row.from - found.top) * k + inset(row.length * k), size, along(row.length * k));
        }
        if (gripped.column) {
            const one = button('ed-grip-column', say('grip-column'), (pressed) => {
                into(found, col.cell);
                view.run('pick-column');
                menuAt(pressed, gripped.column, 'column-grip');
            });
            put(one, view.spot({ page: found.page, x: col.from, y: 0 }).left + inset(col.length * k), spot.top - size - 4, along(col.length * k), size);
        }
        if (gripped.table) {
            const one = button('ed-grip-table', say('grip-table'), (pressed) => {
                into(found, found.rows[0].cell);
                view.run('pick-table');
                menuAt(pressed, gripped.table, 'table-grip');
            });
            put(one, found.fromRight ? out(4 + (size - corner) / 2) : out(size + 4 - (size - corner) / 2), spot.top - size - 4 + (size - corner) / 2, corner, corner);
        }
        // The cell the caret is in has a grip at its corner on the side the table ends at.
        if (gripped.cell && own) {
            const one = button('ed-grip-cell', say('grip-cell'), (pressed) => menuAt(pressed, gripped.cell, 'cell-grip'));
            const corner = view.spot({ page: found.page, x: found.fromRight ? own.x : own.x + own.width, y: own.y });
            put(one, corner.left - dot / 2, corner.top - dot / 2, dot, dot);
        }
        {
            const last = found.rows.at(-1);
            const one = button('ed-add-row', say('add-row-end'), () => {
                into(found, last.cell);
                view.run('add-row');
                view.focus();
            });
            one.textContent = '+';
            put(one, spot.left, spot.top + tall + 3, wide, add);
        }
        {
            const last = found.cols.at(-1);
            const one = button('ed-add-column', say('add-column-end'), () => {
                into(found, last.cell);
                view.run('add-column');
                view.focus();
            });
            one.textContent = '+';
            put(one, found.fromRight ? spot.left - add - 3 : spot.left + wide + 3, spot.top, add, tall);
        }
        if (picked) {
            const outline = page.createElement('div');
            outline.className = 'ed-cells-picked';
            const at = view.spot({ page: found.page, x: picked.left, y: picked.top });
            put(outline, at.left - 1, at.top - 1, picked.width * k + 2, picked.height * k + 2);
        }
    };
    if (gripped) {
        let waiting = 0;
        listen(view.pages, 'pointermove', (event) => {
            if (event.pointerType !== 'mouse' || waiting) {
                return;
            }
            waiting = requestAnimationFrame(() => {
                waiting = 0;
                const at = view.place(event);
                const was = hovered && tableAt(hovered.page, hovered.x, hovered.y, 18 * 64)?.table;
                hovered = tableAt(at.page, at.x, at.y, 18 * 64) ? at : null;
                if (was !== (hovered && tableAt(hovered.page, hovered.x, hovered.y, 18 * 64)?.table) || hovered) {
                    grip();
                }
            });
        });
        listen(view.pages, 'pointerleave', () => {
            hovered = null;
            grip();
        });
        listen(view.host, 'scroll', () => grips && grip());
        undo.push(() => cancelAnimationFrame(waiting));
    }

    const float = () => {
        // A picture that was pressed on has its own bar, and the text's stays away.
        // And while words are looked for, what is picked is a place found, not text to give looks to.
        const found = picked && !held && !beside() && !view.touching && view.editable !== false && !list && !view.sought && !hushed && !view.fieldPicked?.() && !view.caretHidden ? view.picked() : null;
        if (!found) {
            lift();
            return;
        }
        if (!over) {
            const box = page.createElement('div');
            box.className = 'ed-over ed-float';
            shield(box);
            view.pages.append(box);
            over = { box, bar: toolbar(view, box, { items: picked, lang, dir, words: options.words }) };
        }
        const [a, b] = found;
        const first = a.page < b.page || (a.page === b.page && a.y <= b.y);
        const [upper, lower] = first ? [a, b] : [b, a];
        const k = view.scale / 64;
        const { offsetWidth, offsetHeight } = over.box;
        // What of the pages the window shows, in the pages' own pixels.
        const [seen, all] = [view.host.getBoundingClientRect(), view.pages.getBoundingClientRect()];
        const top = seen.top - all.top + (view.covered?.() ?? 0);
        const bottom = Math.min(seen.top - all.top + view.host.clientHeight, view.pages.clientHeight);
        // Under the last line of what is picked, where neither that line nor the one above it is
        // covered; over the first line where the window has no room below; and never out of sight.
        const under = view.spot(lower).top + lower.height * k + 8;
        const above = view.spot(upper).top - offsetHeight - 8;
        const below = under + offsetHeight + 4 <= bottom;
        const down = below ? under : above >= top + 4 ? above : Math.min(Math.max(under, top + 4), bottom - offsetHeight - 4);
        const middle = view.spot(below ? lower : upper).left;
        const left = Math.max(seen.left - all.left, 0) + 4;
        const right = Math.min(seen.left - all.left + view.host.clientWidth, view.pages.clientWidth) - offsetWidth - 4;
        over.box.style.left = `${Math.min(Math.max(middle - offsetWidth / 2, left), Math.max(right, left))}px`;
        over.box.style.top = `${Math.max(down, 0)}px`;
    };
    if (picked || pictures) {
        // While the button is down the text is still being picked: the bar waits for it to lift.
        listen(view.pages, 'pointerdown', () => {
            held = true;
            lift();
            leave();
        });
        listen(page, 'pointerup', () => {
            if (held) {
                held = false;
                float();
            }
        });
    }
    const stop = view.onChange((change) => {
        // A list opened by the mouse is about what was there when it opened: anything that changes
        // meanwhile — a key, another's writing — closes it. Pages made in the background change nothing.
        if (list && !slashed && !busy && (change.docChanged || change.selectionChanged)) {
            close();
        }
        if (change.selectionChanged) {
            hushed = false;
        }
        typed();
        float();
        table();
        grip();
    });
    return {
        close,
        destroy() {
            stop();
            close();
            lift();
            leave();
            untable();
            ungrip();
            anchor?.remove();
            for (const one of undo) {
                one();
            }
            if (view.onKey) {
                view.onKey = null;
            }
            view.onPlus = null;
            view.onGrip = null;
        },
    };
}
