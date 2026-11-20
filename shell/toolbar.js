// A toolbar ready to use: `toolbar(view, host)` puts buttons over the editor that run its commands,
// light up with what the caret's place has, and grey out where they would do nothing.
//
//   const bar = toolbar(view, document.getElementById('bar'));
//   const bar = toolbar(view, host, { items: ['bold', 'italic', '|', 'undo', 'redo'], lang: 'en' });
//   const bar = toolbar(view, host, { items: [...STANDARD, '|', { name: 'stamp', label: 'ختم',
//       run: (view) => view.run('insert-field', {...}) }] });
//
// `items` are names of the ready ones (`ITEMS`), `'|'` for a gap, or items of your own:
// `{ name, label, title?, keys?, icon?, run(view, value), on?(look), can?(view), options?, input? }` — with
// `options` (`[[value, words], …]`) it is a list to choose from and `on` answers the value shown;
// with `input: 'color'` a colour to choose. `words` replaces any of the words shown, by item name.
// The look is the page's to give: the bar's colours are the CSS variables `--ed-bar-*`.
// `rows` says what becomes of items the width has no room for: `'wrap'` puts them in further
// rows, `'one'` keeps one row and puts them behind a button at its end (⋯) that opens a small
// box holding them, `'scroll'` keeps one row that is drawn through sideways; said nothing, it is
// rows on a wide screen and the row drawn through on one as narrow as a telephone's.
//
// `keys` (as `Mod+B`) are shown in the item's tip (`tip.js`); `icon` is an SVG of the application's,
// as text, drawn in place of the item's words.
//
// Answers `{ element, refresh(), destroy() }`.

import { tip } from './tip.js';

const NS = 'http://www.w3.org/2000/svg';

// Each drawing is the `d` of one path on a 16 by 16 square.
const lines = (rows) => rows.map(([x, y, w]) => `M${x} ${y}h${w}`).join('');
export const DRAWN = {
    'align-start': lines([[2, 3, 12], [2, 6.5, 7], [2, 10, 12], [2, 13.5, 7]]),
    'align-center': lines([[2, 3, 12], [4.5, 6.5, 7], [2, 10, 12], [4.5, 13.5, 7]]),
    'align-end': lines([[2, 3, 12], [7, 6.5, 7], [2, 10, 12], [7, 13.5, 7]]),
    'align-justify': lines([[2, 3, 12], [2, 6.5, 12], [2, 10, 12], [2, 13.5, 12]]),
    bullets: `${lines([[6, 4, 8], [6, 8, 8], [6, 12, 8]])}M2.5 4h.01M2.5 8h.01M2.5 12h.01`,
    numbers: `${lines([[6, 4, 8], [6, 8, 8], [6, 12, 8]])}M2 3l1-.6v3.2M1.8 10.6c.3-.6 1.6-.6 1.6.2 0 .7-1.6 1.2-1.6 2.2h1.8`,
    indent: `${lines([[2, 3, 12], [7, 6.5, 7], [7, 10, 7], [2, 13.5, 12]])}M2 6.5l2.5 1.75L2 10`,
    outdent: `${lines([[2, 3, 12], [7, 6.5, 7], [7, 10, 7], [2, 13.5, 12]])}M4.5 6.5L2 8.25 4.5 10`,
    quote: 'M3 4v8M6 5h7M6 8h7M6 11h4',
    checks: 'M2 2.5h4v4H2zM2 9.5h4v4H2zM8.5 4.5h5.5M8.5 11.5h5.5M2.8 11.4l1 1 1.6-2',
    rule: 'M2 8h12',
    find: 'M7 2.5a4.5 4.5 0 1 0 0 9a4.5 4.5 0 0 0 0-9M10.3 10.3L14 14',
    clear: 'M4 3h8M8 3l-2 10M3 13h5M10.5 9.5l4 4M14.5 9.5l-4 4',
    'page-break': 'M3 2v3.5h10V2M3 14v-3.5h10V14M1.5 8h2M5 8h2M9 8h2M12.5 8h2',
    contents: 'M2 3.5h7M2 8h5M2 12.5h7M11 3.5h.01M13.5 3.5h.01M9.5 8h.01M12 8h.01M13.9 8h.01M11 12.5h.01M13.5 12.5h.01',
    painter: 'M3 2.5h8v3H3zM11 4h2.5v4H8v2M7 10h2v4H7z',
    table: 'M2 3h12v10H2zM2 6.5h12M2 10h12M6 3v10M10 3v10',
    link: 'M7 9a3 3 0 0 0 4.2 0l2-2A3 3 0 0 0 9 2.8l-.8.8M9 7a3 3 0 0 0-4.2 0l-2 2A3 3 0 0 0 7 13.2l.8-.8',
    picture: 'M2 3h12v10H2zM2 11l3.5-3.5 3 3 2-2L14 12M10.5 6h.01',
    undo: 'M6 4L3 7l3 3M3 7h6a4 4 0 0 1 0 8H7',
    redo: 'M10 4l3 3-3 3M13 7H7a4 4 0 0 0 0 8h2',
    rtl: 'M9 3v10M12 3v10M12 3H8a2.5 2.5 0 0 0 0 5h1M5 10l-2 1.75L5 13.5',
    ltr: 'M7 3v10M10 3v10M10 3H6a2.5 2.5 0 0 0 0 5h1M12 10l2 1.75-2 1.75',
    clear: 'M3 13h10M5 3h7M8.5 3L6 11M12.5 8.5l-3 3M9.5 8.5l3 3',
};

const mark = (prop) => (look) => (look.seen && prop in look.seen ? look.seen[prop] === true : look.props[prop] === true && !look.mixed.includes(prop));
const attr = (name, value) => (look) => look.attrs[name] === value;
const command = (name, args = {}) => ({ command: [name, args], run: (view) => view.run(name, args) });
const given = (name, key = 'value', none = '') => (view, value) => view.run(name, value === none ? {} : { [key]: value });
/**
 * An application's icon, given as the text of an SVG, as an element of `page`: without scripts,
 * what an event runs or anything fetched. Null where the text is no SVG.
 */
export function iconOf(page, text) {
    const parsed = new DOMParser().parseFromString(String(text), 'image/svg+xml').documentElement;
    if (!parsed || parsed.localName !== 'svg' || parsed.namespaceURI !== NS) {
        return null;
    }
    for (const one of [parsed, ...parsed.querySelectorAll('*')]) {
        if (['script', 'foreignObject', 'iframe', 'use', 'image'].includes(one.localName)) {
            one.remove();
            continue;
        }
        for (const { name, value } of [...one.attributes]) {
            if (/^on/i.test(name) || /^\s*(javascript|data):/i.test(value) || /href$/i.test(name)) {
                one.removeAttribute(name);
            }
        }
    }
    const drawing = page.importNode(parsed, true);
    drawing.setAttribute('aria-hidden', 'true');
    drawing.classList.add('ed-icon');
    return drawing;
}

/** The keys that do what a ready item does. */
export const KEYS = {
    bold: 'Mod+B',
    italic: 'Mod+I',
    underline: 'Mod+U',
    strike: 'Mod+Shift+S',
    code: 'Mod+E',
    undo: 'Mod+Z',
    redo: 'Mod+Shift+Z',
    bullets: 'Mod+Shift+8',
    numbers: 'Mod+Shift+7',
    quote: 'Mod+Shift+B',
};
const SIZES = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48];

/** The colour a look holds (red, green, blue, how solid) as `#rrggbb`. */
const hex = (color) => `#${(color >>> 8).toString(16).padStart(6, '0')}`;
/** A family's name as the engine tells families apart: its letters and digits, in small letters. */
const family = (name) => [...String(name).toLowerCase()].filter((sign) => /[\p{L}\p{N}]/u.test(sign)).join('');

const solid = (text) => Number.parseInt(text.slice(1), 16) * 256 + 255;

/** A step of a block's indent, in 1/64 point, and how many a block takes at most. */
const STEP = 24 * 64;
const DEEPEST = 8;
const inset = (look) => Math.round((look.attrs['indent-start'] ?? 0) / STEP);
const inward = (view, by) => {
    if (view.can(by > 0 ? 'indent-list' : 'outdent-list')) {
        return view.run(by > 0 ? 'indent-list' : 'outdent-list');
    }
    const steps = Math.min(Math.max(inset(view.look()) + by, 0), DEEPEST);
    return view.run('set-indent', { 'indent-start': steps > 0 ? steps * STEP : null });
};

/** The ready colours of text, and of what lies behind it. */
const INKS = ['#000000', '#434343', '#666666', '#999999', '#b7b7b7', '#ffffff', '#980000', '#ff0000', '#ff9900', '#bf9000', '#38761d', '#00a36c', '#0b5394', '#1155cc', '#4a86e8', '#351c75', '#9900ff', '#c2185b'];
const MARKERS = ['#ffff00', '#fff2cc', '#ffe599', '#f9cb9c', '#f4cccc', '#ea9999', '#d9ead3', '#b6d7a8', '#d0e0e3', '#a2c4c9', '#cfe2f3', '#9fc5e8', '#d9d2e9', '#b4a7d6', '#ead1dc', '#d5a6bd', '#efefef', '#cccccc'];

/**
 * The signs a contract's writer reaches for and no key types; `signs` in the options puts others in
 * their place. Only signs the fonts that come with the editor can draw.
 */
export const SIGNS = ['§', '¶', '©', '®', '™', '°', '±', '×', '÷', '≤', '≥', '≠', '½', '¼', '¾', '€', '£', '$', '¥', '﷼', '٪', '‰', '•', '…', '–', '—', '«', '»', '“', '”', '‘', '’', '←', '→', '↑', '↓', 'ﷺ', '﷽', '،', '؛', '؟'];

/** The ready items by name. */
export const ITEMS = {
    undo: { draw: 'undo', run: (view) => view.undo(), can: (view, look) => look.canUndo },
    redo: { draw: 'redo', run: (view) => view.redo(), can: (view, look) => look.canRedo },
    block: {
        options: [0, 1, 2, 3, 4, 5, 6].map((level) => [String(level), `level-${level}`]),
        on: (look) => String(look.attrs.level ?? 0),
        run: (view, value) => view.run('set-heading', { level: Number(value) }),
    },
    // The families the page gave the editor (`fonts` in the options, else `view.families`). It
    // shows the family of the caret's text: the one the text names, or the first of the page's,
    // which text that names none is set in.
    font: {
        options: [],
        on: (look, view, families = []) => (look.mixed.includes('font') ? null : (look.props.font ?? families[0] ?? '')),
        // `Readex Pro` and `readexpro` are one family, as the engine tells families apart.
        same: (one, other) => family(one) === family(other),
        run: given('set-font'),
    },
    size: {
        options: [['', 'size'], ...SIZES.map((size) => [String(size * 64), String(size)])],
        // The size the text says, or the one its block gives it; one the list has not is shown as it is.
        on: (look) => (look.mixed.includes('size') ? null : String(look.props.size ?? look.size ?? '')),
        shows: (value) => String(Math.round((Number(value) / 64) * 10) / 10),
        run: (view, value) => view.run('set-size', value ? { value: Number(value) } : {}),
    },
    bold: { glyph: 'B', style: 'font-weight:700', on: mark('bold'), ...command('toggle-bold') },
    italic: { glyph: 'I', style: 'font-style:italic;font-family:serif', on: mark('italic'), ...command('toggle-italic') },
    underline: { glyph: 'U', style: 'text-decoration:underline', on: mark('underline'), ...command('toggle-underline') },
    strike: { glyph: 'S', style: 'text-decoration:line-through', on: mark('strike'), ...command('toggle-strike') },
    code: { glyph: '</>', style: 'font-family:monospace;font-size:11px', on: mark('code'), ...command('toggle-code') },
    superscript: {
        glyph: 'x²',
        on: (look) => look.props.raise === 'super',
        run: (view) => view.run('set-raise', view.look().props.raise === 'super' ? {} : { value: 'super' }),
    },
    subscript: {
        glyph: 'x₂',
        on: (look) => look.props.raise === 'sub',
        run: (view) => view.run('set-raise', view.look().props.raise === 'sub' ? {} : { value: 'sub' }),
    },
    color: {
        input: 'color',
        glyph: 'A',
        on: (look) => look.props.color ?? null,
        run: (view, value) => view.run('set-color', value === null ? {} : { value }),
    },
    highlight: {
        input: 'color',
        glyph: '▮',
        on: (look) => look.props.highlight ?? null,
        run: (view, value) => view.run('set-highlight', value === null ? {} : { value }),
    },
    link: { draw: 'link', on: (look) => typeof look.props.link === 'string', run: (view) => view.editLink() },
    'align-start': { draw: 'align-start', flips: true, on: attr('align', 'start'), ...command('set-align', { value: 'start' }) },
    'align-center': { draw: 'align-center', on: attr('align', 'center'), ...command('set-align', { value: 'center' }) },
    'align-end': { draw: 'align-end', flips: true, on: attr('align', 'end'), ...command('set-align', { value: 'end' }) },
    'align-justify': { draw: 'align-justify', on: attr('align', 'justify'), ...command('set-align', { value: 'justify' }) },
    rtl: { draw: 'rtl', on: attr('dir', 'rtl'), ...command('set-direction', { value: 'rtl' }) },
    ltr: { draw: 'ltr', on: attr('dir', 'ltr'), ...command('set-direction', { value: 'ltr' }) },
    bullets: { draw: 'bullets', on: attr('list', 'bullet'), ...command('toggle-list', { kind: 'bullet' }) },
    numbers: { draw: 'numbers', on: attr('list', 'decimal'), ...command('toggle-list', { kind: 'decimal' }) },
    legal: { glyph: '1.1', on: attr('list', 'legal'), ...command('toggle-list', { kind: 'legal' }) },
    // Things to tick: a box before each item, ticked by a press on it.
    checks: { draw: 'checks', on: attr('list', 'check'), ...command('toggle-list', { kind: 'check' }) },
    // An item of a list goes a level deeper or back; any other block stands further in or out.
    indent: { draw: 'indent', flips: true, run: (view) => inward(view, 1), can: (view, look) => view.can('indent-list') || inset(look) < DEEPEST },
    outdent: { draw: 'outdent', flips: true, run: (view) => inward(view, -1), can: (view, look) => view.can('outdent-list') || inset(look) > 0 },
    // How tall the lines of the caret's block are, as a share of the size of their text.
    line: {
        options: [['', 'line'], ['1000', '1'], ['1150', '1.15'], ['1500', '1.5'], ['2000', '2'], ['2500', '2.5'], ['3000', '3']],
        on: (look) => String(look.attrs['line-of-size'] ?? ''),
        shows: (value) => String(Math.round(Number(value) / 10) / 100),
        run: (view, value) => view.run('set-line-height', value ? { 'of-size': Number(value) } : {}),
    },
    // The caret's block starts a page of its own, or no longer does.
    'page-break': {
        draw: 'page-break',
        on: attr('page-break-before', true),
        run: (view) => view.run('set-keep', { 'page-break-before': view.look().attrs['page-break-before'] !== true }),
        can: (view) => view.can('set-keep', { 'page-break-before': true }),
    },
    quote: { draw: 'quote', flips: true, on: attr('quote', true), ...command('toggle-quote') },
    rule: { draw: 'rule', ...command('insert-rule') },
    note: { glyph: 'x¹', run: (view) => view.run('insert-note'), can: (view) => view.can('insert-note') },
    // The notes stand at the foot of the page their number is on, or all at the document's end.
    'notes-place': {
        glyph: 'x₁',
        run: (view) => view.run('set-notes-place', { value: 'foot' })?.changed || view.run('set-notes-place', {}),
        can: (view) => view.can('set-notes-place', { value: 'foot' }) || view.can('set-notes-place', {}),
    },
    // The bar to look for words opens with its line to replace by, as its label says, and the
    // keys go to its box (`away`): what is typed next is looked for, not written into the document.
    find: { draw: 'find', away: true, reads: true, run: (view) => view.onFind?.(true), can: (view) => Boolean(view.onFind) },
    clear: { draw: 'clear', run: (view) => view.run('set-looks', {}), can: (view) => view.can('set-looks', {}) },
    painter: {
        draw: 'painter',
        on: (look, view) => Boolean(view.brush),
        run: (view) => (view.brush ? view.dropLooks() : view.copyLooks()),
        can: (view) => view.can('set-looks', {}),
    },
    // A list of the document's titles with their pages, at the caret; again, it is brought up to date.
    contents: { draw: 'contents', run: (view) => view.contents(), can: (view) => view.can('split-block') && (view.ask('titles') ?? []).length > 0 },
    // A sign no key types, chosen from a small box under the button.
    symbols: { glyph: 'Ω', style: 'font-family:serif', symbols: true, can: (view) => view.can('insert-text', { text: '§' }) },
    // How much the document holds, in a small box under the button.
    count: {
        glyph: '123',
        style: 'font-size:11px',
        reads: true,
        says: (view, say) => {
            const { words, characters, spaced, pages, picked } = view.count();
            const lines = [[say('count-words'), words], [say('count-characters'), characters], [say('count-spaced'), spaced], [say('count-pages'), pages]];
            return picked ? [...lines, [say('count-picked'), picked.words]] : lines;
        },
    },
    // A table of as many rows and columns as are chosen from a small grid under the button.
    // (From a list of things to put in, where there is no grid, it is three by three.)
    table: { draw: 'table', grid: [6, 8], ...command('insert-table', { rows: 3, cols: 3 }) },
    // How large the pages are shown.
    // The list shows how large the pages are now, whatever made them so — the list, the window's
    // width, the wheel: a size it has not is shown as its percentage.
    zoom: {
        options: [['fit', 'zoom-fit'], ['page', 'zoom-page'], ['0.5', '50%'], ['0.75', '75%'], ['1', '100%'], ['1.25', '125%'], ['1.5', '150%'], ['2', '200%']],
        reads: true,
        on: (look, view) => String(Math.round(view.zoom * 100) / 100),
        shows: (value) => `${Math.round(Number(value) * 100)}%`,
        run: (view, value) => (value === 'fit' ? view.fitWidth() : value === 'page' ? view.fitPage() : value && view.setZoom(Number(value))),
    },
    picture: { draw: 'picture', file: 'image/*', run: (view, file) => view.insertPicture(file) },
};

/** What a bar holds when nothing is said. */
export const STANDARD = [
    'undo', 'redo', 'painter', '|', 'block', 'font', 'size', '|', 'bold', 'italic', 'underline', 'strike', 'color', 'highlight', 'link', 'clear',
    '|', 'align-start', 'align-center', 'align-end', 'align-justify', 'line', 'rtl', 'ltr',
    '|', 'bullets', 'numbers', 'checks', 'outdent', 'indent', 'quote', '|', 'table', 'picture', 'rule', 'page-break', 'symbols', 'contents', '|', 'find', 'count', 'zoom',
];

/** The words shown, in the two languages the editor speaks; `words` in the options replace any. */
export const WORDS = {
    ar: {
        bar: 'أدوات التنسيق',
        undo: 'تراجع',
        redo: 'إعادة',
        block: 'نوع الفقرة',
        'level-0': 'نص عادي',
        'level-1': 'عنوان رئيسي',
        'level-2': 'عنوان فرعي',
        'level-3': 'عنوان أصغر',
        'level-4': 'عنوان صغير',
        'level-5': 'عنوان من المستوى الخامس',
        'level-6': 'عنوان من المستوى السادس',
        font: 'نوع الخط',
        size: 'حجم الخط',
        bold: 'خط عريض',
        italic: 'خط مائل',
        underline: 'خط تحت النص',
        strike: 'خط يشطب النص',
        code: 'نص بخط الكود',
        superscript: 'نص مرتفع صغير',
        subscript: 'نص منخفض صغير',
        color: 'لون النص',
        highlight: 'لون التظليل',
        none: 'بلا لون',
        link: 'رابط',
        'align-start': 'محاذاة لبداية السطر',
        'align-center': 'توسيط',
        'align-end': 'محاذاة لنهاية السطر',
        'align-justify': 'ضبط السطور من الطرفين',
        rtl: 'فقرة من اليمين إلى اليسار',
        ltr: 'فقرة من اليسار إلى اليمين',
        bullets: 'قائمة نقطية',
        numbers: 'قائمة مرقمة',
        legal: 'ترقيم البنود 1.1',
        indent: 'مستوى أعمق',
        outdent: 'مستوى أعلى',
        quote: 'اقتباس',
        rule: 'خط فاصل عبر الصفحة',
        note: 'إدراج حاشية',
        'notes-place': 'الحواشي أسفل صفحتها، أو كلها في آخر المستند',
        find: 'بحث واستبدال في المستند',
        clear: 'مسح تنسيق النص المحدد',
        contents: 'إدراج فهرس المحتويات أو تحديثه',
        symbols: 'إدراج رمز خاص',
        'table-size': 'اختر عدد الصفوف والأعمدة',
        zoom: 'حجم العرض',
        'zoom-fit': 'ملء عرض النافذة',
        'zoom-page': 'إظهار الصفحة كاملة',
        checks: 'قائمة مهام بمربعات اختيار',
        'color-auto': 'اللون التلقائي',
        'color-none': 'بدون تظليل',
        'color-more': 'ألوان أخرى…',
        line: 'تباعد الأسطر',
        'page-break': 'بدء الفقرة في صفحة جديدة',
        painter: 'نسخ التنسيق إلى نص آخر',
        count: 'عدد الكلمات والأحرف والصفحات',
        'count-words': 'الكلمات',
        'count-characters': 'الأحرف بدون مسافات',
        'count-spaced': 'الأحرف مع المسافات',
        'count-pages': 'الصفحات',
        'count-picked': 'كلمات النص المحدد',
        table: 'إدراج جدول',
        picture: 'إدراج صورة',
        more: 'باقي أدوات التنسيق',
    },
    en: {
        bar: 'Formatting',
        undo: 'Undo',
        redo: 'Redo',
        block: 'Kind of paragraph',
        'level-0': 'Paragraph',
        'level-1': 'Title',
        'level-2': 'Subtitle',
        'level-3': 'Smaller title',
        'level-4': 'Small title',
        'level-5': 'Title of level five',
        'level-6': 'Title of level six',
        font: 'Font',
        size: 'Size',
        bold: 'Bold',
        italic: 'Italic',
        underline: 'Underline',
        strike: 'Strike through',
        code: 'Code',
        superscript: 'Small and raised',
        subscript: 'Small and lowered',
        color: 'Text colour',
        highlight: 'Highlight',
        none: 'No colour',
        link: 'Link',
        'align-start': 'Lines at the start',
        'align-center': 'Lines in the middle',
        'align-end': 'Lines at the end',
        'align-justify': 'Lines from edge to edge',
        rtl: 'Paragraph from the right',
        ltr: 'Paragraph from the left',
        bullets: 'List of dots',
        numbers: 'Numbered list',
        legal: 'Clause numbers 1.1',
        indent: 'A level deeper',
        outdent: 'A level higher',
        quote: 'Quote',
        rule: 'Line across the page',
        note: 'Insert a note',
        'notes-place': 'Notes at the foot of their page, or all at the document\'s end',
        find: 'Find and replace in the document',
        clear: 'Clear the formatting of the picked text',
        contents: 'Insert the table of contents, or bring it up to date',
        symbols: 'Insert a special character',
        'table-size': 'Choose rows and columns',
        zoom: 'Zoom',
        'zoom-fit': 'Fit the window',
        'zoom-page': 'Fit the whole page',
        checks: 'List of things to tick',
        'color-auto': 'Automatic',
        'color-none': 'No highlight',
        'color-more': 'More colours…',
        line: 'Line spacing',
        'page-break': 'Start the paragraph on a new page',
        painter: 'Copy formatting to other text',
        count: 'Words, characters and pages',
        'count-words': 'Words',
        'count-characters': 'Characters without spaces',
        'count-spaced': 'Characters with spaces',
        'count-pages': 'Pages',
        'count-picked': 'Words in the picked text',
        table: 'Table',
        picture: 'Picture',
        more: 'More formatting tools',
    },
};

const STYLE = `
.ed-bar{display:flex;flex-wrap:wrap;align-items:center;gap:var(--ed-bar-gap,2px);padding:var(--ed-bar-pad,6px 8px);
background:var(--ed-bar-back,#f6f7f8);border-bottom:1px solid var(--ed-bar-line,#d0d4d9);color:var(--ed-bar-ink,#1f2329);
font:var(--ed-bar-font,13px system-ui,sans-serif);box-sizing:border-box}
.ed-bar *{box-sizing:border-box}
.ed-bar button,.ed-bar select,.ed-bar label{height:var(--ed-bar-size,30px);border:1px solid transparent;
border-radius:var(--ed-bar-round,6px);background:none;color:inherit;font:inherit;cursor:pointer;margin:0}
.ed-bar button,.ed-bar label{min-width:var(--ed-bar-size,30px);padding:0 6px;display:inline-flex;align-items:center;justify-content:center}
.ed-bar select{padding:0 4px;border-color:var(--ed-bar-line,#d0d4d9);background:var(--ed-bar-field,#fff);max-width:150px}
.ed-bar button:hover:not(:disabled),.ed-bar label:hover{background:var(--ed-bar-hover,#e6e9ed)}
.ed-bar button[aria-pressed="true"]{background:var(--ed-bar-on,#dbe7ff);border-color:var(--ed-bar-on-line,#7da2e8)}
.ed-bar :disabled{opacity:.4;cursor:default}
.ed-bar :focus-visible{outline:2px solid var(--ed-bar-focus,#3b74e0);outline-offset:1px}
.ed-bar svg{width:16px;height:16px}
.ed-bar svg:not(.ed-icon){fill:none;stroke:currentColor;stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round}
.ed-bar[dir="rtl"] svg.ed-flips{transform:scaleX(-1)}
.ed-bar .ed-gap{width:1px;align-self:stretch;margin:3px 4px;background:var(--ed-bar-line,#d0d4d9)}
.ed-bar{position:relative}
.ed-bar.ed-bar-row{flex-wrap:nowrap;overflow-x:auto;overflow-y:hidden;scrollbar-width:none;overscroll-behavior-x:contain}
.ed-bar.ed-bar-row::-webkit-scrollbar{display:none}
.ed-bar.ed-bar-row>*{flex:none}
.ed-bar.ed-bar-row .ed-bar-says,.ed-bar.ed-bar-fold .ed-bar-says{position:fixed}
.ed-bar.ed-bar-fold{flex-wrap:nowrap;overflow:hidden}
.ed-bar.ed-bar-fold>*{flex:none}
.ed-bar-more{position:fixed;z-index:6;display:none;flex-wrap:wrap;align-items:center;gap:var(--ed-bar-gap,2px);
max-width:min(330px,calc(100vw - 8px));padding:6px 8px;border:1px solid var(--ed-bar-line,#d0d4d9);border-radius:var(--ed-float-radius,8px);
background:var(--ed-bar-back,#f6f7f8);box-shadow:var(--ed-float-shadow,0 4px 14px rgb(0 0 0 / .16))}
.ed-bar-more.ed-open{display:flex}
.ed-bar-more>.ed-gap:first-child,.ed-bar-more>.ed-gap:last-child{display:none}
.ed-bar-says{position:absolute;z-index:6;display:grid;gap:4px;min-width:190px;padding:8px 10px;border:1px solid var(--ed-bar-line,#d0d4d9);
border-radius:var(--ed-float-radius,8px);background:var(--ed-bar-back,#fff);color:var(--ed-bar-ink,#212529);box-shadow:var(--ed-float-shadow,0 4px 14px rgb(0 0 0 / .16));font-size:13px}
.ed-bar-says div{display:flex;justify-content:space-between;gap:16px}
.ed-bar-signs{display:grid;grid-template-columns:repeat(9,1fr);gap:2px;min-width:0;width:270px}
.ed-bar-signs button{min-width:0;width:100%;height:28px;padding:0;font-size:15px}
.ed-bar-sizes{min-width:0;width:max-content}
.ed-bar-sizes .ed-bar-cells{display:grid;gap:3px;direction:inherit}
.ed-bar-sizes .ed-bar-cells button{min-width:0;width:18px;height:18px;padding:0;border:1px solid var(--ed-bar-line,#d0d4d9);border-radius:2px;background:transparent}
.ed-bar-sizes .ed-bar-cells button.ed-lit{background:var(--ed-bar-on,#dbe7ff);border-color:var(--ed-bar-on-line,#7da2e8)}
.ed-bar-sizes p{margin:6px 0 0;text-align:center;font-size:12px;opacity:.8}
.ed-bar-colors{min-width:0;width:172px}
.ed-bar-colors>button{width:100%;height:28px;border:1px solid var(--ed-bar-line,#d0d4d9);border-radius:6px;background:transparent;color:inherit;font:inherit;cursor:pointer}
.ed-bar-colors .ed-bar-grid{display:grid;grid-template-columns:repeat(6,1fr);gap:4px}
.ed-bar-colors .ed-bar-grid button{width:100%;min-width:0;height:22px;padding:0;border:1px solid rgb(0 0 0 / .18);border-radius:4px;cursor:pointer}
.ed-bar-colors .ed-bar-grid button:hover{outline:2px solid var(--ed-bar-on-line,#7da2e8)}
.ed-bar label{position:relative;flex-direction:column;gap:1px;line-height:1}
.ed-bar label i{display:block;width:14px;height:3px;border-radius:1px;background:var(--ed-shown,transparent);
outline:1px solid var(--ed-bar-line,#d0d4d9)}
.ed-bar label{cursor:pointer}
.ed-bar label input{position:absolute;inset:0;width:100%;height:100%;opacity:0;pointer-events:none;padding:0;border:0}
`;

function styled(root) {
    const home = root instanceof ShadowRoot ? root : root.head;
    if (!home.querySelector('style[data-ed-bar]')) {
        const style = (root.ownerDocument ?? root).createElement('style');
        style.dataset.edBar = '';
        style.textContent = STYLE;
        home.append(style);
    }
}

/**
 * The language a bar speaks, of the two it has words in: what is said (`ar-SA` is Arabic, `en-US`
 * English), or what the page around an element speaks; Arabic where neither says.
 */
export function spoken(host, said = null) {
    const named = (said ?? host.closest('[lang]')?.lang ?? '').toLowerCase();
    return named.startsWith('en') ? 'en' : 'ar';
}

export function toolbar(view, host, options = {}) {
    const page = host.ownerDocument;
    const lang = spoken(host, options.lang);
    const words = { ...(WORDS[lang] ?? WORDS.ar), ...options.words };
    const say = (name) => words[name] ?? name;
    styled(host.getRootNode());
    const bar = page.createElement('div');
    bar.className = 'ed-bar';
    bar.dir = options.dir ?? (lang === 'ar' ? 'rtl' : 'ltr');
    bar.setAttribute('role', 'toolbar');
    bar.setAttribute('aria-label', say('bar'));
    const shown = [];
    // The families a list of fonts offers: those the options say, else those the page gave the editor.
    const families = options.fonts ?? view.families ?? [];
    // A box stands under its button, from the button's own edge, and inside the bar's width.
    const under = (box, element) => {
        // In a bar of one row, which is drawn through sideways, a box stands by the window: it
        // is not cut off where the bar ends. So it is in a bar that keeps what has no room behind
        // a button, and for an item that stands in that button's box.
        if (bar.classList.contains('ed-bar-row') || bar.classList.contains('ed-bar-fold')) {
            const at = element.getBoundingClientRect();
            const room = bar.ownerDocument.defaultView.innerWidth;
            box.style.top = `${at.bottom + 4}px`;
            box.style.insetInlineStart = 'auto';
            box.style.left = `${Math.min(Math.max(bar.dir === 'rtl' ? at.right - box.offsetWidth : at.left, 4), Math.max(room - box.offsetWidth - 4, 4))}px`;
            return;
        }
        box.style.left = '';
        box.style.top = `${element.offsetTop + element.offsetHeight + 4}px`;
        const from = bar.dir === 'rtl' ? bar.offsetWidth - element.offsetLeft - element.offsetWidth : element.offsetLeft;
        box.style.insetInlineStart = `${Math.min(Math.max(from, 0), Math.max(bar.clientWidth - box.offsetWidth - 4, 0))}px`;
    };
    // A small box under a button that only tells something: gone at the next press anywhere.
    let telling = null;
    const tell = (item, element) => {
        const was = telling?.item;
        telling?.box.remove();
        telling = null;
        if (was === item) {
            return;
        }
        const box = page.createElement('div');
        box.className = 'ed-bar-says';
        box.setAttribute('role', 'status');
        for (const [name, value] of item.says(view, say)) {
            const line = page.createElement('div');
            const [label, number] = [page.createElement('span'), page.createElement('b')];
            label.textContent = name;
            number.textContent = new Intl.NumberFormat(lang === 'ar' ? 'ar-SA-u-nu-latn' : 'en').format(value);
            line.append(label, number);
            box.append(line);
        }
        element.after(box);
        under(box, element);
        telling = { item, box };
        const away = (event) => {
            if (!box.contains(event.target) && event.target.closest?.('[data-item]') !== element) {
                page.removeEventListener('pointerdown', away, true);
                if (telling?.box === box) {
                    box.remove();
                    telling = null;
                }
            }
        };
        page.addEventListener('pointerdown', away, true);
    };
    // The ready colours under a colour's button: none, the ready ones, and any other.
    const swatches = (item, element, input) => {
        const was = telling?.item;
        telling?.box.remove();
        telling = null;
        if (was === item) {
            return;
        }
        const box = page.createElement('div');
        box.className = 'ed-bar-says ed-bar-colors';
        const plain = page.createElement('button');
        plain.type = 'button';
        plain.dataset.color = 'none';
        plain.textContent = say(item.name === 'highlight' ? 'color-none' : 'color-auto');
        const more = page.createElement('button');
        more.type = 'button';
        more.dataset.color = 'more';
        more.textContent = say('color-more');
        const grid = page.createElement('div');
        grid.className = 'ed-bar-grid';
        for (const color of item.name === 'highlight' ? MARKERS : INKS) {
            const one = page.createElement('button');
            one.type = 'button';
            one.dataset.color = color;
            tip(view, one, color);
            one.style.background = color;
            grid.append(one);
        }
        box.append(plain, grid, more);
        const shut = () => {
            if (telling?.box === box) {
                box.remove();
                telling = null;
            }
        };
        box.addEventListener('mousedown', (event) => event.preventDefault());
        box.addEventListener('click', (event) => {
            const chosen = event.target.closest('button')?.dataset.color;
            if (!chosen) {
                return;
            }
            shut();
            if (chosen === 'more') {
                input.click();
            } else {
                done(item, chosen === 'none' ? null : solid(chosen));
            }
        });
        element.after(box);
        under(box, element);
        telling = { item, box };
        const away = (event) => {
            if (!box.contains(event.target) && event.target.closest?.('[data-item]') !== element) {
                page.removeEventListener('pointerdown', away, true);
                shut();
            }
        };
        page.addEventListener('pointerdown', away, true);
    };
    // A grid of cells under the table's button: the one pressed says how many rows and columns.
    const sized = (item, element) => {
        const was = telling?.item;
        telling?.box.remove();
        telling = null;
        if (was === item) {
            return;
        }
        const [rows, cols] = item.grid;
        const box = page.createElement('div');
        box.className = 'ed-bar-says ed-bar-sizes';
        const cells = page.createElement('div');
        cells.className = 'ed-bar-cells';
        cells.style.gridTemplateColumns = `repeat(${cols}, 1fr)`;
        const said = page.createElement('p');
        said.textContent = say('table-size');
        const light = (row, col) => {
            for (const cell of cells.children) {
                cell.classList.toggle('ed-lit', Number(cell.dataset.row) <= row && Number(cell.dataset.col) <= col);
            }
            // Rows, then columns, in that order whichever way the page reads.
            said.textContent = row ? `\u2066${row} × ${col}\u2069` : say('table-size');
        };
        for (let row = 1; row <= rows; row += 1) {
            for (let col = 1; col <= cols; col += 1) {
                const cell = page.createElement('button');
                cell.type = 'button';
                cell.dataset.row = String(row);
                cell.dataset.col = String(col);
                cell.setAttribute('aria-label', `${row} × ${col}`);
                cell.addEventListener('pointerenter', () => light(row, col));
                cell.addEventListener('focus', () => light(row, col));
                cells.append(cell);
            }
        }
        box.append(cells, said);
        box.addEventListener('mousedown', (event) => event.preventDefault());
        box.addEventListener('pointerleave', () => light(0, 0));
        box.addEventListener('click', (event) => {
            const cell = event.target.closest('button');
            if (cell) {
                box.remove();
                telling = null;
                view.run('insert-table', { rows: Number(cell.dataset.row), cols: Number(cell.dataset.col) });
                view.focus();
            }
        });
        element.after(box);
        under(box, element);
        telling = { item, box };
        const away = (event) => {
            if (!box.contains(event.target) && event.target.closest?.('[data-item]') !== element) {
                page.removeEventListener('pointerdown', away, true);
                if (telling?.box === box) {
                    box.remove();
                    telling = null;
                }
            }
        };
        page.addEventListener('pointerdown', away, true);
    };
    // The signs no key types, under their button: a press puts one in at the caret.
    const signs = (item, element) => {
        const was = telling?.item;
        telling?.box.remove();
        telling = null;
        if (was === item) {
            return;
        }
        const box = page.createElement('div');
        box.className = 'ed-bar-says ed-bar-signs';
        for (const sign of options.signs ?? SIGNS) {
            const one = page.createElement('button');
            one.type = 'button';
            one.textContent = sign;
            one.dataset.sign = sign;
            box.append(one);
        }
        box.addEventListener('mousedown', (event) => event.preventDefault());
        box.addEventListener('click', (event) => {
            const sign = event.target.closest('button')?.dataset.sign;
            if (sign) {
                view.run('insert-text', { text: sign });
                view.focus();
            }
        });
        element.after(box);
        under(box, element);
        telling = { item, box };
        const away = (event) => {
            if (!box.contains(event.target) && event.target.closest?.('[data-item]') !== element) {
                page.removeEventListener('pointerdown', away, true);
                if (telling?.box === box) {
                    box.remove();
                    telling = null;
                }
            }
        };
        page.addEventListener('pointerdown', away, true);
    };
    const done = (item, value, element) => {
        if (item.grid) {
            sized(item, element);
        } else if (item.symbols) {
            signs(item, element);
        } else if (item.says) {
            tell(item, element);
        } else {
            item.run(view, value);
        }
        if (!item.away) {
            view.focus();
        } else {
            // The keys went elsewhere: the box the item stood in is in nobody's way.
            shut();
        }
    };
    const face = (item, into) => {
        const given = item.icon ? iconOf(page, item.icon) : null;
        if (given) {
            into.append(given);
        } else if (item.draw) {
            const drawing = page.createElementNS(NS, 'svg');
            drawing.setAttribute('viewBox', '0 0 16 16');
            drawing.setAttribute('aria-hidden', 'true');
            if (item.flips) {
                drawing.classList.add('ed-flips');
            }
            const path = page.createElementNS(NS, 'path');
            path.setAttribute('d', DRAWN[item.draw] ?? item.draw);
            drawing.append(path);
            into.append(drawing);
        } else {
            const glyph = page.createElement('span');
            glyph.textContent = item.glyph ?? item.label ?? say(item.name);
            glyph.style.cssText = item.style ?? '';
            into.append(glyph);
        }
    };
    const named = (item, element) => {
        tip(view, element, item.title ?? item.label ?? say(item.name), item.keys ?? KEYS[item.name]);
        element.dataset.item = item.name;
    };
    for (const entry of options.items ?? STANDARD) {
        if (entry === '|') {
            const gap = page.createElement('span');
            gap.className = 'ed-gap';
            gap.setAttribute('role', 'separator');
            bar.append(gap);
            continue;
        }
        const item = typeof entry === 'string' ? { name: entry, ...ITEMS[entry] } : entry;
        if (!item.run && !item.says && !item.symbols && !item.grid) {
            throw new Error(`the toolbar knows no item named ${item.name}`);
        }
        let element;
        if (item.options) {
            element = page.createElement('select');
            const list = item.name === 'font' ? families.map((name) => [name, name]) : item.options;
            const first = item.name === 'font' && families.length === 0 ? [['', say('font')]] : [];
            for (const [value, name] of [...first, ...list]) {
                const option = page.createElement('option');
                option.value = value;
                option.textContent = say(name);
                element.append(option);
            }
            // A value the list has not is shown all the same, by an entry kept for that alone.
            const spare = page.createElement('option');
            spare.hidden = true;
            spare.dataset.spare = '';
            element.append(spare);
            element.addEventListener('change', () => {
                done(item, element.value);
                // What was chosen may not be what is so now: fitted to the window, a percentage.
                refresh();
            });
        } else if (item.input === 'color') {
            element = page.createElement('label');
            face(item, element);
            const strip = page.createElement('i');
            const input = page.createElement('input');
            input.type = 'color';
            input.tabIndex = -1;
            input.addEventListener('change', () => done(item, solid(input.value)));
            // The other button of the mouse takes the colour off; Delete does from the keys.
            element.addEventListener('contextmenu', (event) => {
                event.preventDefault();
                done(item, null);
            });
            element.append(strip, input);
            element.tabIndex = 0;
            // A press shows ready colours to choose from, none at their head and any other at their foot.
            const choose = () => {
                if (element.getAttribute('aria-disabled') === 'true') {
                    return;
                }
                swatches(item, element, input);
            };
            element.addEventListener('click', (event) => {
                // The press that asks the browser for any colour is the browser's own.
                if (event.target === input) {
                    return;
                }
                event.preventDefault();
                choose();
            });
            element.addEventListener('mousedown', (event) => event.preventDefault());
            element.addEventListener('keydown', (event) => {
                if (event.key === 'Enter' || event.key === ' ') {
                    event.preventDefault();
                    choose();
                } else if (event.key === 'Delete' || event.key === 'Backspace') {
                    done(item, null);
                }
            });
        } else {
            element = page.createElement('button');
            element.type = 'button';
            face(item, element);
            if (item.file) {
                const input = page.createElement('input');
                input.type = 'file';
                input.accept = item.file;
                input.hidden = true;
                input.addEventListener('change', (event) => {
                    // The box's own event is no news of the document: it goes no further.
                    event.stopPropagation();
                    const [file] = input.files;
                    input.value = '';
                    if (file) {
                        done(item, file);
                    }
                });
                element.append(input);
                element.addEventListener('click', (event) => event.target !== input && input.click());
            } else {
                element.addEventListener('click', () => done(item, undefined, element));
            }
            // A button must not take the keyboard away from the page.
            element.addEventListener('mousedown', (event) => event.preventDefault());
        }
        named(item, element);
        bar.append(element);
        shown.push({ item, element });
    }
    // What the bar's width has no room for, where the bar is kept to one row (`rows: 'one'`):
    // a button at the bar's end, and under it a box that holds those items — the very ones, in
    // their order, so that each does and shows there what it does and shows in the bar.
    const pieces = [...bar.children];
    let more = null;
    // The box stands under its button, its far edge under the button's, and inside the window.
    const stand = () => {
        const at = more.button.getBoundingClientRect();
        const room = page.defaultView.innerWidth;
        const wide = more.panel.offsetWidth;
        more.panel.style.top = `${at.bottom + 4}px`;
        more.panel.style.left = `${Math.min(Math.max(bar.dir === 'rtl' ? at.left : at.right - wide, 4), Math.max(room - wide - 4, 4))}px`;
    };
    const outside = (event) => {
        const path = event.composedPath();
        if (!path.includes(more.panel) && !path.includes(more.button)) {
            shut();
        }
    };
    // Escape closes the box wherever the keys are; from inside it they go back to its button.
    const escape = (event) => {
        if (event.key === 'Escape') {
            const within = more.panel.contains(bar.getRootNode().activeElement);
            shut();
            if (within) {
                more.button.focus();
            }
        }
    };
    const follow = (event) => !more.panel.contains(event.target) && stand();
    function shut() {
        if (!more?.open) {
            return;
        }
        more.open = false;
        more.panel.classList.remove('ed-open');
        more.button.setAttribute('aria-expanded', 'false');
        more.button.setAttribute('aria-pressed', 'false');
        page.removeEventListener('pointerdown', outside, true);
        page.removeEventListener('keydown', escape, true);
        page.defaultView.removeEventListener('scroll', follow, true);
        rove();
    }
    const unfold = () => {
        more.open = true;
        more.panel.classList.add('ed-open');
        more.button.setAttribute('aria-expanded', 'true');
        more.button.setAttribute('aria-pressed', 'true');
        stand();
        page.addEventListener('pointerdown', outside, true);
        page.addEventListener('keydown', escape, true);
        // The bar may be carried along as something around it is scrolled: the box goes with its button.
        page.defaultView.addEventListener('scroll', follow, true);
        rove();
    };
    if (options.rows === 'one') {
        const button = page.createElement('button');
        button.type = 'button';
        button.dataset.more = '';
        button.textContent = '⋯';
        tip(view, button, say('more'));
        button.setAttribute('aria-haspopup', 'true');
        button.setAttribute('aria-expanded', 'false');
        button.style.display = 'none';
        const panel = page.createElement('div');
        panel.className = 'ed-bar-more';
        panel.setAttribute('role', 'group');
        panel.setAttribute('aria-label', say('more'));
        // As a button of the bar, a press in the box leaves the keys where they are.
        panel.addEventListener('mousedown', (event) => event.target.tagName !== 'SELECT' && event.preventDefault());
        button.addEventListener('mousedown', (event) => event.preventDefault());
        more = { button, panel, open: false };
        button.addEventListener('click', (event) => {
            if (more.open) {
                shut();
                return;
            }
            unfold();
            // Opened from the keys, the keys go on into it.
            if (event.detail === 0) {
                stops().find((element) => panel.contains(element))?.focus();
            }
        });
        bar.append(button, panel);
    }
    // Each piece goes back into the bar, and from the bar's end as many go behind the button as
    // must for the rest and the button to have room.
    const fit = () => {
        if (!more) {
            return;
        }
        const held = bar.getRootNode().activeElement;
        telling?.box.remove();
        telling = null;
        for (const piece of pieces) {
            bar.insertBefore(piece, more.button);
        }
        more.button.style.display = 'none';
        // A bar that is not shown has no width to measure by.
        if (bar.clientWidth > 0 && bar.scrollWidth > bar.clientWidth) {
            more.button.style.display = '';
            let at = pieces.length;
            const gap = () => pieces[at - 1].classList.contains('ed-gap');
            while (at > 0 && (bar.scrollWidth > bar.clientWidth || gap())) {
                at -= 1;
                more.panel.prepend(pieces[at]);
            }
        }
        if (!more.panel.querySelector('[data-item]')) {
            shut();
        } else if (more.open) {
            stand();
        }
        if (held && held !== page.body && bar.contains(held) && held.isConnected) {
            held.focus();
        }
        rove();
    };
    // The bar is one stop of the Tab key: the arrows walk it, as a toolbar's keys do everywhere,
    // Home and End go to its ends, and Tab comes back to the item that was left. What stands
    // behind the button for the rest is walked after that button, while its box is open.
    let stop_at = null;
    const live = (element) => !element.disabled && element.getAttribute('aria-disabled') !== 'true';
    function stops() {
        const items = shown.map(({ element }) => element).filter(live);
        if (!more || more.button.style.display === 'none') {
            return items;
        }
        const behind = (element) => more.panel.contains(element);
        return [...items.filter((element) => !behind(element)), more.button, ...(more.open ? items.filter(behind) : [])];
    }
    function rove(to) {
        stop_at = to ?? stop_at;
        const open = stops();
        const held = open.includes(stop_at) ? stop_at : open[0];
        for (const element of [...shown.map((one) => one.element), ...(more ? [more.button] : [])]) {
            element.tabIndex = element === held ? 0 : -1;
        }
    }
    bar.addEventListener('focusin', (event) => {
        const item = event.target.closest('[data-item],[data-more]');
        if (item && bar.contains(item)) {
            rove(item);
        }
    });
    bar.addEventListener('keydown', (event) => {
        // The arrow down opens the box of the rest from its button, as it opens a list.
        if (more && event.target === more.button && event.key === 'ArrowDown' && !more.open) {
            event.preventDefault();
            unfold();
            stops().find((element) => more.panel.contains(element))?.focus();
            return;
        }
        const step = { ArrowRight: bar.dir === 'rtl' ? -1 : 1, ArrowLeft: bar.dir === 'rtl' ? 1 : -1 }[event.key];
        const edge = { Home: 0, End: -1 }[event.key];
        // A list of choices keeps its own arrows: only the sideways ones leave it.
        if ((!step && edge === undefined) || (event.target.tagName === 'SELECT' && edge !== undefined)) {
            return;
        }
        const all = stops();
        const at = all.indexOf(event.target.closest('[data-item],[data-more]'));
        if (at >= 0) {
            event.preventDefault();
            const to = edge === undefined ? all[(at + step + all.length) % all.length] : all.at(edge);
            to.focus();
        }
    });
    const refresh = () => {
        const look = view.look();
        const writes = view.editable !== false;
        for (const { item, element } of shown) {
            // What only tells is there for a reader too.
            const may = (writes || item.reads === true) && (item.can ? item.can(view, look) : item.command ? view.can(...item.command) : true);
            const on = item.on ? item.on(look, view, families) : undefined;
            if (element.tagName === 'SELECT') {
                element.disabled = !may;
                const wanted = on ?? '';
                const spare = element.querySelector('option[data-spare]');
                const listed = [...element.options].find((option) => option !== spare && (option.value === wanted || (wanted !== '' && item.same?.(option.value, wanted))));
                if (listed) {
                    element.value = listed.value;
                } else if (wanted !== '' && spare) {
                    spare.value = wanted;
                    spare.textContent = item.shows ? item.shows(wanted) : wanted;
                    element.value = wanted;
                } else {
                    element.selectedIndex = -1;
                }
            } else if (item.input === 'color') {
                element.style.setProperty('--ed-shown', on === null || on === undefined ? 'transparent' : hex(on));
                element.querySelector('input').disabled = !may;
                element.toggleAttribute('aria-disabled', !may);
                if (on !== null && on !== undefined) {
                    element.querySelector('input').value = hex(on);
                }
            } else {
                element.disabled = !may;
                if (item.on) {
                    element.setAttribute('aria-pressed', String(on === true));
                }
            }
        }
        rove();
    };
    // Many changes in one turn of the page are shown once.
    let waiting = 0;
    const stop = view.onChange(() => {
        if (!waiting) {
            waiting = requestAnimationFrame(() => {
                waiting = 0;
                refresh();
            });
        }
    });
    host.append(bar);
    refresh();
    // On a narrow screen — a telephone — the bar is one row, drawn through sideways, and not a
    // third of the screen in rows: `rows: 'wrap'` keeps it in rows, `rows: 'scroll'` in that one
    // row always. `rows: 'one'` is one row at any width with the rest behind a button: a finger
    // draws a row through sideways without thinking, a mouse does not.
    const narrow = () => {
        // Once it is one row it stays so until there is clearly room for rows: a host that is
        // as wide as what it holds would else turn it back and forth.
        const was = bar.classList.contains('ed-bar-row');
        const room = bar.parentElement?.clientWidth || bar.clientWidth;
        const folds = options.rows === 'one';
        const one = options.rows === 'scroll' || (!folds && options.rows !== 'wrap' && room > 0 && room < (was ? 700 : 640));
        bar.classList.toggle('ed-bar-row', one);
        bar.classList.toggle('ed-bar-fold', folds);
        fit();
    };
    // A box under a button stands by the window in a bar of one row: drawn through sideways,
    // the bar leaves it behind, so it goes.
    bar.addEventListener('scroll', () => {
        for (const box of bar.querySelectorAll('.ed-bar-says')) {
            box.remove();
        }
    });
    // Only another width is looked at, a frame later: the bar's own height changes with its rows.
    let wide = '';
    const watched =
        typeof ResizeObserver === 'function'
            ? new ResizeObserver(() => {
                  const now = `${bar.parentElement?.clientWidth ?? 0} ${bar.clientWidth}`;
                  if (now !== wide) {
                      wide = now;
                      requestAnimationFrame(narrow);
                  }
              })
            : null;
    watched?.observe(bar);
    if (bar.parentElement) {
        watched?.observe(bar.parentElement);
    }
    narrow();
    return {
        element: bar,
        refresh,
        destroy() {
            stop();
            shut();
            watched?.disconnect();
            cancelAnimationFrame(waiting);
            bar.remove();
        },
    };
}
