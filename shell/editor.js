// The editor in a web page: pages drawn on canvases, the keyboard and the mouse handed to the engine.
// The engine decides everything; this file draws what it says and tells it what the user did.

import { MAC, keyRequest, shortcutKey } from './keyboard.js';
import { brought } from './clip.js';
import { fineStroke, glyphOrigin, magnified, pageContext } from './image-sampling.js';
import { crop } from './crop.js';
import { tip } from './tip.js';
import { iconOf } from './toolbar.js';
import { read as readWord } from './docx.js';
import { MOTION, PICK, Request, answers, blockPositions, ends, list, look, names, others, outlines, overlay, reply, rooms } from './wire.js';

const AU = 64;
// How thick a table's lines are, how near the mouse takes hold of one (in dots), and the least a
// column (wide) and a row (tall) are made by its line, in points.
const RULE = 48;
const EDGE_NEAR = 6;
const COLUMN_LEAST = 20;
const ROW_LEAST = 12;
// The keys that move the caret: what they come to is said to a reader of screens.
const WALKS = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown'];
const GAP = 16;
/** How near its corner, in pixels, a field's box is taken hold of to change its size. */
const GRIP = 8;
/** How long a finger is held in place, in milliseconds, before the word under it is picked. */
const HOLD = 500;
/** The kinds of picture a document may hold. */
const PICTURES = /^image\/(png|jpeg|gif|webp)$/;
/** A Word file, by its name. */
const WORD = /\.docx$/i;
/** The largest file kept in the document itself, in bytes: as its address it is a third longer. */
const KEPT_INSIDE = 2_900_000;
/** The least and the most a field's box is drawn to by its corner, across and down, in 1/64 point. */
// The least a field is drawn to by its corner, as the old page had it: 120 by 60 pixels for a signature or a stamp, 64 by 28 for initials, 100 wide for the rest.
const FIELD_LEAST = { signature: [90 * 64, 45 * 64], stamp: [90 * 64, 45 * 64], initials: [48 * 64, 21 * 64], words: [75 * 64, 12 * 64] };
const FIELD_MOST = [600 * 64, 450 * 64];
/** No picture is put in wider than this, in points. */
const WIDEST = 420;
/** How wide the grip beside a block is, in pixels (`.ed-grip`). */
const GRIP_WIDE = 14;
/** How much thicker a font drawn heavier is, as a part of its size, and how far a slanted one leans for each unit it rises. */
const HEAVIER = 1 / 28;
const SLANT = 0.2;

/** The looks of text one command sets together (`set-looks`). */
const LOOKS = ['bold', 'italic', 'underline', 'strike', 'code', 'raise', 'font', 'size', 'color', 'highlight'];

/** The words the view shows itself; `words` in the options replace any. */
export const WORDS = {
    ar: { copy: 'نسخ', cut: 'قص', paste: 'لصق', all: 'تحديد الكل', link: 'عنوان الرابط', ok: 'موافق', remove: 'إزالة', cancel: 'إلغاء', alt: 'وصف ما تعرضه الصورة بالكلمات', grip: 'اسحب لنقل الفقرة', gripMenu: 'اسحب لنقل الفقرة، أو اضغط لعرض ما يمكن فعله بها', plus: 'إدراج عنصر هنا', change: 'تغيير الرابط', text: 'نص المستند. للخروج من المحرر اضغط Escape ثم Tab', blank: 'فارغ', heading: 'عنوان:', item: 'بند:', printed: 'في الصفحة {page} عند الطباعة' },
    en: { copy: 'Copy', cut: 'Cut', paste: 'Paste', all: 'Select all', link: 'Link address', ok: 'OK', remove: 'Remove', cancel: 'Cancel', alt: 'What the picture shows, in words', grip: 'Drag to move the block', gripMenu: 'Drag to move the block, or press for what can be done with it', plus: 'Put something in here', change: 'Change the link', text: 'Document text. To leave the editor press Escape, then Tab', blank: 'blank', heading: 'Heading:', item: 'List item:', printed: 'On page {page} when printed' },
};

/** How the engine colours what is picked, and the caret, as the display list says them. */
const PICKED_INK = 'rgb(51 144 255 / 0.333)';
const CELLS_INK = 'rgb(51 144 255 / 0.337)';
const CARET_INK = 'rgb(0 0 0)';

const A4 = { width: 595, height: 842, top: 72, bottom: 72, start: 72, end: 72, rtl: false };

const STYLE = `
.ed-host { position: relative; overflow: auto; background: #e8eaed; outline: none; touch-action: pan-x pan-y; }
.ed-pages { position: relative; margin: 0 auto; cursor: text; }
.ed-page { position: absolute; left: 0; background: #fff; border-radius: var(--ed-page-radius, 0); box-shadow: var(--ed-page-shadow, 0 1px 4px rgb(0 0 0 / 0.25)); cursor: inherit; }
.ed-page canvas { border-radius: inherit; position: absolute; inset: 0; width: 100%; height: 100%; }
.ed-host.ed-reading { background: #fff; }
.ed-reading .ed-page { box-shadow: none; border-radius: 0; }
.ed-grip { position: absolute; box-sizing: border-box; width: var(--ed-grip-width, 14px); height: var(--ed-grip-height, 18px); border-radius: var(--ed-grip-radius, 3px); cursor: grab; z-index: 2;
  background: var(--ed-grip-back, radial-gradient(circle, var(--ed-grip-ink, #868e96) 1.2px, transparent 1.6px) 0 0 / 7px 6px); opacity: var(--ed-grip-rest, 0.55); touch-action: none; }
.ed-grip:hover { opacity: 1; background-color: var(--ed-grip-hover, rgb(0 0 0 / 0.06)); }
.ed-plus { position: absolute; box-sizing: border-box; width: var(--ed-plus-width, 16px); height: var(--ed-plus-height, 18px); display: flex; align-items: center; justify-content: center; padding: 0; border: 0; border-radius: var(--ed-grip-radius, 3px); background: none;
  color: var(--ed-plus-ink, #6b7280); font: var(--ed-plus-font, 16px/18px system-ui, sans-serif); cursor: pointer; opacity: var(--ed-grip-rest, 0.55); z-index: 2; }
.ed-plus:hover { opacity: 1; background-color: var(--ed-grip-hover, rgb(0 0 0 / 0.06)); }
.ed-chip { position: absolute; box-sizing: border-box; display: inline-grid; place-items: center; width: var(--ed-chip-size, 22px); height: var(--ed-chip-size, 22px); padding: 0; border: 0; z-index: 3; cursor: pointer;
  border-radius: var(--ed-chip-radius, 999px); background: var(--ed-chip-back, #f8f9fa); color: var(--ed-chip-ink, #e03131); box-shadow: var(--ed-chip-shadow, 0 1px 3px rgb(16 24 40 / 0.12)); }
.ed-chip:hover { background: var(--ed-chip-hover, #f1f3f5); }
.ed-chip .ed-icon { width: var(--ed-chip-icon-size, 12px); height: var(--ed-chip-icon-size, 12px); }
.ed-block-handle { position: absolute; box-sizing: border-box; pointer-events: none; z-index: 1;
  background: var(--ed-block-handle-back, transparent); border: var(--ed-block-handle-border, 0 solid transparent); border-radius: var(--ed-block-handle-radius, 6px);
  box-shadow: var(--ed-block-handle-shadow, none); }
.ed-frame, .ed-field { position: absolute; box-sizing: border-box; border-radius: 4px; pointer-events: none; z-index: 2; }
.ed-frame, .ed-field:not(.ed-still) { box-shadow: inset 0 0 0 1px var(--ed-frame-line, rgb(28 126 214 / 0.45)); }
.ed-frame.ed-kept { box-shadow: none; border: 1px dashed var(--ed-field-frame, #1c7ed6); }
.ed-field.ed-hover { background: var(--ed-field-over, rgb(0 0 0 / 0.05)); }
:is(.ed-frame, .ed-field) i { position: absolute; width: 18px; height: 18px; pointer-events: auto; touch-action: none; }
.ed-field.ed-small i { width: 14px; height: 14px; }
:is(.ed-frame, .ed-field) i::before { content: ''; position: absolute; box-sizing: border-box; width: 10px; height: 10px; border: 0 solid var(--ed-field-frame, #1c7ed6);
  filter: drop-shadow(0 0 1px rgb(255 255 255 / 0.85)); }
.ed-field.ed-small i::before { width: 7px; height: 7px; }
:is(.ed-frame, .ed-field) i[data-at='nw'] { left: 0; top: 0; transform: translate(-50%, -50%); cursor: nwse-resize; }
:is(.ed-frame, .ed-field) i[data-at='ne'] { right: 0; top: 0; transform: translate(50%, -50%); cursor: nesw-resize; }
:is(.ed-frame, .ed-field) i[data-at='sw'] { left: 0; bottom: 0; transform: translate(-50%, 50%); cursor: nesw-resize; }
:is(.ed-frame, .ed-field) i[data-at='se'] { right: 0; bottom: 0; transform: translate(50%, 50%); cursor: nwse-resize; }
:is(.ed-frame, .ed-field) i[data-at='nw']::before { left: calc(50% - 2px); top: calc(50% - 2px); border-top-width: 2px; border-left-width: 2px; border-top-left-radius: 4px; }
:is(.ed-frame, .ed-field) i[data-at='ne']::before { right: calc(50% - 2px); top: calc(50% - 2px); border-top-width: 2px; border-right-width: 2px; border-top-right-radius: 4px; }
:is(.ed-frame, .ed-field) i[data-at='sw']::before { left: calc(50% - 2px); bottom: calc(50% - 2px); border-bottom-width: 2px; border-left-width: 2px; border-bottom-left-radius: 4px; }
:is(.ed-frame, .ed-field) i[data-at='se']::before { right: calc(50% - 2px); bottom: calc(50% - 2px); border-bottom-width: 2px; border-right-width: 2px; border-bottom-right-radius: 4px; }
.ed-frame.ed-kept i, .ed-field.ed-still i { display: none; }
.ed-printed { position: absolute; z-index: 4; display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 6px; border-radius: 8px;
  background: #fff; box-shadow: 0 2px 10px rgb(0 0 0 / 0.2); font: 12px system-ui, sans-serif; color: #333; cursor: pointer; }
.ed-printed canvas { border: 1px solid #ddd; }
.ed-carried { position: absolute; box-sizing: border-box; border-radius: 3px; background: var(--ed-field-carried, transparent);
  border: 1px solid var(--ed-field-frame, #1c7ed6); opacity: var(--ed-field-carried-opacity, 0.6); pointer-events: none; z-index: 3; overflow: hidden; }
.ed-drop-chip { position: absolute; box-sizing: border-box; border: 1px solid var(--ed-drop-chip-line, rgb(74 114 187 / 0.4)); border-radius: 4px;
  background: var(--ed-drop-chip, rgb(74 114 187 / 0.12)); pointer-events: none; z-index: 3; }
.ed-drop-caret { position: absolute; width: 2px; margin-left: -1px; background: var(--ed-drop-caret, #1c7ed6); pointer-events: none; z-index: 3; }
.ed-drop { position: absolute; height: 2px; background: #1c7ed6; pointer-events: none; z-index: 2; }
.ed-carry-ghost { position: absolute; box-sizing: border-box; pointer-events: none; z-index: 3; opacity: var(--ed-carry-ghost-opacity, 0.5); overflow: hidden;
  background: var(--ed-carry-ghost-back, rgb(28 126 214 / 0.08)); border: var(--ed-carry-ghost-border, 1px dashed #1c7ed6); border-radius: var(--ed-carry-ghost-radius, 4px);
  box-shadow: var(--ed-carry-ghost-shadow, 0 4px 14px rgb(0 0 0 / 0.12)); }
.ed-menu { position: absolute; z-index: 4; display: flex; gap: 2px; padding: 3px; border-radius: 8px; background: #212529;
  box-shadow: 0 2px 8px rgb(0 0 0 / 0.3); touch-action: none; white-space: nowrap; }
.ed-menu button { border: 0; border-radius: 6px; padding: 8px 12px; background: transparent; color: #fff; font: inherit; font-size: 14px; }
.ed-menu button:active { background: rgb(255 255 255 / 0.2); }
.ed-ask { position: absolute; z-index: 5; display: flex; gap: 4px; padding: 6px; border-radius: 8px; background: #fff;
  box-shadow: 0 2px 12px rgb(0 0 0 / 0.25); font: 14px system-ui, sans-serif; }
.ed-ask input { width: 220px; padding: 5px 8px; border: 1px solid #ced4da; border-radius: 6px; font: inherit; }
.ed-ask button { padding: 5px 10px; border: 0; border-radius: 6px; background: #212529; color: #fff; font: inherit; cursor: pointer; }
.ed-ask button[data-does='remove'] { background: #f1f3f5; color: #c92a2a; }
.ed-linked { align-items: center; }
.ed-linked a { max-width: 260px; padding: 0 6px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: #1155cc; }
.ed-linked button[data-does='change'] { background: #f1f3f5; color: #212529; }
.ed-ghost { position: absolute; border: 1px dashed #1c7ed6; background: rgb(28 126 214 / 0.08); pointer-events: none; box-sizing: border-box; }
.ed-front { pointer-events: none; }
.ed-front.ed-blink { animation: ed-blink 1.06s steps(1) infinite; }
@keyframes ed-blink { 50% { visibility: hidden; } }
.ed-handle { position: absolute; width: 44px; height: 44px; margin-left: -6px; touch-action: none; cursor: grab; z-index: 3; }
.ed-handle::before { content: ''; position: absolute; left: 6px; top: 0; width: 22px; height: 22px;
  border-radius: 0 50% 50% 50%; background: #1c7ed6; }
.ed-handle.ed-left { margin-left: -38px; }
.ed-handle.ed-left::before { left: 16px; border-radius: 50% 0 50% 50%; }
.ed-said { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
.ed-input { position: absolute; width: 1px; height: 1em; padding: 0; border: 0; outline: none; opacity: 0;
  resize: none; overflow: hidden; white-space: pre; pointer-events: none; }
`;

function styleOnce(doc) {
    if (!doc.getElementById('ed-style')) {
        const style = doc.createElement('style');
        style.id = 'ed-style';
        style.textContent = STYLE;
        doc.head.append(style);
    }
}

/** A name nobody has: a field put in without one is given it. */
/**
 * A line of plain words as HTML: its signs made looks — `**bold**`, `__bold__`, `*italic*`,
 * `_italic_`, `~~struck~~`, `` `code` `` where the signs hug words and start one — and the
 * addresses in it made links. Says with it whether anything was made of the words.
 */
function looked(line) {
    const safe = (text) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
    let made = false;
    // Addresses and words written as code are taken out of the line first, as they were
    // written: signs inside them stay signs, and what stands round an address — a pointed
    // bracket, a quote — is no part of it.
    const kept = [];
    const aside = (html) => {
        kept.push(html);
        made = true;
        return `\u0000${kept.length - 1}\u0000`;
    };
    let rest = String(line).replace(/\u0000/g, '');
    rest = rest.replace(/(^|[\s(\[])`(?=\S)([^`\n]*?\S)`(?=$|[\s.,;:!?)\]])/g, (all, before, words) => `${before}${aside(`<code>${safe(words)}</code>`)}`);
    rest = rest.replace(/\bhttps?:\/\/[^\s<>"']*[^\s<>"'.,;:!?)\]]/g, (address) => aside(`<a href="${safe(address)}">${safe(address)}</a>`));
    let html = safe(rest);
    for (const [sign, tag] of [['\\*\\*', 'b'], ['__', 'b'], ['~~', 's'], ['\\*', 'i'], ['_', 'i']]) {
        const pair = new RegExp(`(^|[\\s(\\[])${sign}(?=\\S)([^\\n]*?\\S)${sign}(?=$|[\\s.,;:!?)\\]])`, 'g');
        html = html.replace(pair, (all, before, words) => {
            // Words that hold the sign themselves are left as they were written.
            if (new RegExp(sign).test(words)) {
                return all;
            }
            made = true;
            return `${before}<${tag}>${words}</${tag}>`;
        });
    }
    return [html.replace(/\u0000(\d+)\u0000/g, (_, at) => kept[Number(at)]), made];
}

/**
 * Plain words that came without looks, as the HTML of what they say they are: lines that each
 * start as an item of a list does — `1.`, `2)`, or `-`, `*`, `•` — are that list; in one line,
 * signs around words are looks and addresses are links. Null for words that say none of that,
 * and for what HTML would not keep as it was written: a line with a tab or two spaces together
 * in it, a space at its end, an empty line between two.
 */
export function listed(words) {
    const lines = String(words).replace(/\r/g, '').split('\n').filter((line) => line.trim() !== '');
    const each = (sign) => lines.map((line) => sign.exec(line)?.[1]);
    // Numbers that count from one, each one more than the last: any others — a year, a list
    // that starts at five — are words, kept as they were written.
    const counts = lines.map((line) => Number(/^\s*(\d{1,4})[.)]\s/.exec(line)?.[1]));
    const counted = counts.every((count, at) => count === at + 1);
    const numbered = counted ? each(/^\s*\d{1,4}[.)]\s+(.*)$/) : [undefined];
    const pointed = each(/^\s*[-*•–]\s+(.*)$/);
    const items = lines.length < 2 ? null : numbered.every((item) => item !== undefined) ? ['ol', numbered] : pointed.every((item) => item !== undefined) ? ['ul', pointed] : null;
    if (items) {
        return `<${items[0]}>${items[1].map((item) => `<li>${looked(item)[0]}</li>`).join('')}</${items[0]}>`;
    }
    // Lines that HTML would not keep as they were written — a tab or two spaces together in
    // them, a space at an end of one, an empty line between two — go in as words.
    const all = String(words).replace(/\r/g, '');
    if (/\t| {2}|\n\n|(^|\n) | (\n|$)/.test(all)) {
        return null;
    }
    const every = all.split('\n').map((line) => looked(line));
    return every.some(([, made]) => made) ? every.map(([html]) => `<p>${html}</p>`).join('') : null;
}

function fresh() {
    if (globalThis.crypto?.randomUUID) {
        return globalThis.crypto.randomUUID();
    }
    // On a page not served safely the browser gives no such name; one is made of what it does give.
    const part = () => Math.floor((1 + Math.random()) * 0x10000).toString(16).slice(1);
    return `${part()}${part()}-${part()}-4${part().slice(1)}-a${part().slice(1)}-${part()}${part()}${part()}`;
}

/**
 * The kind of thing an application lets its user drag onto the pages: on `dragstart` it says
 * `event.dataTransfer.setData(DRAGGED, JSON.stringify({ name, args, float }))` — a command, what it
 * is run with, and for a field whether it floats where it is dropped.
 */
export const DRAGGED = 'application/x-ed-command';

export class EditorView {
    /**
     * @param host an element with a height of its own; it becomes the scrolling window onto the pages.
     * @param engine an `Engine` from the wasm package, opened on a document and given its fonts.
     * @param options `sheet` in points, `zoom` (1 shows a point as 1/72 inch).
     */
    constructor(host, engine, options = {}) {
        this.host = host;
        this.engine = engine;
        // A sheet that is not told its side starts where the page around the editor does: at the
        // right in an Arabic page. A document that says its own side has the last word.
        const fromRight = host.ownerDocument.defaultView?.getComputedStyle(host).direction === 'rtl';
        this.sheet = { ...A4, rtl: fromRight, ...options.sheet };
        // Where a picture the document names is really had from, if the page that hosts the editor
        // knows better: the pages of a contract that is a PDF are named `/pdf-page/3` in the document.
        this.resolve = options.resolve ?? ((src) => src);
        // Where the application keeps a picture the user brings: handed the file, it answers the
        // address the document is to name it by. Without it a small picture is kept in the document.
        this.upload = options.upload ?? null;
        // Which addresses of pictures are the application's own: the page's site, unless it says.
        this.keeps = options.keeps ?? ((src) => !src.startsWith('data:') && new URL(src, location.href).origin === location.origin);
        // The words on the menu a finger gets beside what it picked.
        // The words the view itself shows, in the language its page is in (`lang` in the options
        // says otherwise): Arabic unless the page says English.
        const said = (options.lang ?? host.closest?.('[lang]')?.lang ?? host.ownerDocument.documentElement.lang ?? 'ar').toLowerCase();
        this.words = { ...(said.startsWith('en') ? WORDS.en : WORDS.ar), ...options.words };
        this.asking = null;
        // The seat the user holds, as the server named it; '' where everyone does everything.
        this.seat = options.seat ?? '';
        this.editable = true;
        if (this.seat === 'reader') {
            this.engine.show_caret(false);
        }
        this.tour = null;
        this.marks = new Map();
        this.awaited = [];
        // Words shown in grey where a document has nothing in it yet.
        this.placeholder = options.placeholder ?? '';
        // Words shown in the empty paragraph the caret stands in: what can be done there.
        this.hint = options.hint ?? '';
        // The commands a thing dragged onto the pages may run: those that put something in.
        this.droppable = options.droppable ?? ['insert-field', 'insert-image', 'insert-clause', 'insert-table', 'insert-rule'];
        // The plugins kept quiet in this editor, by name: what is pasted is made fit for it.
        this.without = options.without ?? [];
        // A picture's file dropped on a page floats where it fell, where otherwise it stands in the line there.
        this.dropFloats = options.dropFloats === true;
        this.menu = null;
        this.scale = (96 / 72) * (options.zoom ?? 1);
        // The sheet the pages are printed on where the document asks for none, and whether the
        // document is shown to be read on a small screen instead: one column as wide as the window.
        this.printSheet = { ...A4, rtl: fromRight, ...options.sheet };
        this.reading = false;
        this.readingWidth = 0;
        this.fonts = new Map();
        this.images = new Map();
        this.shown = new Map();
        this.state = { pages: 0, caret: null, complete: false };
        this.listeners = new Set();
        // The others writing this document, by their number: the name and colour each is shown in.
        this.others = new Map();
        this.othersStamp = 0;
        // What the application shows with its documents and is no part of them: a cover before the
        // first page, a picture behind every page.
        this.cover = options.cover || null;
        this.backdrop = options.backdrop || null;
        this.coverSheet = null;
        // A field's box held by the mouse, and the box that shows where it would stand.
        this.grab = null;
        this.ghost = null;
        // Whether the caret is drawn: an application's own box may hold the user's attention.
        this.hideCaret = options.caretHidden === true;
        // Boxes shown faint — what is being carried — and how strong they still are.
        this.faded = null;
        this.fadedTo = 0.4;
        // Whether a block in a table's cell has a grip and a sign beside it.
        this.gripsInCells = options.gripsInCells === true;
        // The room above the first page, between pages, and at their sides when fitted to the window.
        this.gaps = { top: GAP, between: GAP, side: GAP };
        for (const side of ['top', 'between', 'side']) {
            if (Number.isFinite(options.gaps?.[side]) && options.gaps[side] >= 0) {
                this.gaps[side] = options.gaps[side];
            }
        }
        // The picture last pressed on: its number among the document's and where it is had from;
        // and the frame that stands round it.
        this.pictured = null;
        this.frame = null;
        // The looks taken from text to give to the text picked next.
        this.brush = null;
        // Picked text the mouse took hold of, and the line that shows where it would go.
        this.lifted = null;
        this.dropLine = null;
        this.cells = null;
        // The fields as `ask('fields')` told them, until something changes; the one under the mouse,
        // the one the application keeps open beside it (`holdField`), and the frames round them.
        this.known = null;
        this.fieldOver = null;
        this.fieldOpen = null;
        this.fieldFrames = new Map();
        this.holding = null;
        // The two handles at the ends of what a finger picked, and the one a finger holds.
        this.touching = false;
        this.handles = [];
        this.handle = null;
        // Where a finger came down, until it moves, is held, or lifts: lifted there, it was a tap.
        this.tap = null;
        // The grip beside the block under the mouse, the block it stands by, and the block being
        // carried by it with where it would go.
        this.grip = null;
        this.gripped = null;
        this.carried = null;
        this.dropLine = null;
        this.blocks = null;
        this.dragging = false;
        this.composing = false;
        // How many UTF-16 units of the text being composed stand in the document.
        this.composed = 0;
        // Where the caret stood when composing began: the text since then has a line under it.
        this.under = null;
        this.settled = true;

        styleOnce(host.ownerDocument);
        host.classList.add('ed-host');
        this.pages = host.ownerDocument.createElement('div');
        this.pages.className = 'ed-pages';
        this.input = host.ownerDocument.createElement('textarea');
        this.input.className = 'ed-input';
        this.input.setAttribute('autocapitalize', 'off');
        this.input.setAttribute('autocorrect', 'off');
        this.input.setAttribute('spellcheck', 'false');
        // For those who do not see the pages: the field that takes the keys says what it is.
        this.input.setAttribute('role', 'textbox');
        this.input.setAttribute('aria-multiline', 'true');
        this.input.setAttribute('aria-label', this.words.text);
        this.pages.append(this.input);
        // What the caret came to is said here to a reader of screens, which reads no drawn page.
        this.said = host.ownerDocument.createElement('div');
        this.said.className = 'ed-said';
        this.said.setAttribute('aria-live', 'assertive');
        this.said.setAttribute('aria-atomic', 'true');
        this.pages.append(this.said);
        host.append(this.pages);

        host.addEventListener('scroll', () => this.draw());
        // Two fingers drawn apart or together show the pages larger or smaller.
        const fingers = new Map();
        let pinch = null;
        const apart = () => {
            const [a, b] = [...fingers.values()];
            return Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
        };
        host.addEventListener('touchstart', (event) => {
            for (const touch of event.changedTouches) {
                fingers.set(touch.identifier, touch);
            }
            if (fingers.size === 2) {
                pinch = { apart: apart(), zoom: this.zoom };
                this.dragging = false;
                this.cancelGrab();
            }
        });
        host.addEventListener(
            'touchmove',
            (event) => {
                for (const touch of event.changedTouches) {
                    fingers.set(touch.identifier, touch);
                }
                if (pinch && fingers.size === 2) {
                    event.preventDefault();
                    this.setZoom(pinch.zoom * (apart() / pinch.apart));
                }
            },
            { passive: false },
        );
        const lifted = (event) => {
            for (const touch of event.changedTouches) {
                fingers.delete(touch.identifier);
            }
            if (fingers.size < 2) {
                pinch = null;
            }
        };
        host.addEventListener('touchend', lifted);
        host.addEventListener('touchcancel', lifted);
        // The wheel with the command key shows the pages larger or smaller, as it does a web page.
        host.addEventListener(
            'wheel',
            (event) => {
                if (MAC ? event.metaKey : event.ctrlKey) {
                    event.preventDefault();
                    // The place under the pointer stays under the pointer while the pages grow or shrink.
                    const before = this.pages.getBoundingClientRect();
                    const [across, down] = [(event.clientX - before.left) / before.width, event.clientY - before.top];
                    const was = this.scale;
                    this.setZoom(this.zoom * (event.deltaY < 0 ? 1.1 : 1 / 1.1));
                    const after = this.pages.getBoundingClientRect();
                    this.host.scrollLeft += after.left + across * after.width - event.clientX;
                    this.host.scrollTop += after.top + (down * this.scale) / was - event.clientY;
                    this.draw();
                }
            },
            { passive: false },
        );
        this.resizes = new ResizeObserver(() => {
            // A window that changed its width — a telephone turned on its side — is read at the new width.
            if (this.reading && Math.abs(this.host.clientWidth - this.readingWidth) > 1) {
                this.setReading(true);
                return;
            }
            this.draw();
        });
        this.resizes.observe(host);
        this.pages.addEventListener('pointerdown', (event) => this.pointerDown(event));
        // A press beside the pages — on the room around them — leaves the keyboard with the text.
        host.addEventListener('pointerdown', (event) => {
            if (event.target === host || event.target === this.pages) {
                event.preventDefault();
                this.focus();
            }
        });
        this.pages.addEventListener('pointermove', (event) => this.pointerMove(event));
        for (const over of ['pointerup', 'pointercancel', 'pointerleave']) {
            this.pages.addEventListener(over, () => clearTimeout(this.holding));
        }
        // The mouse gone from the pages leaves no field framed for it.
        this.pages.addEventListener('pointerleave', () => {
            if (this.fieldOver) {
                this.fieldOver = null;
                this.placeFields();
                this.onFieldOver(null);
            }
        });
        // A touch the browser takes over to scroll is no tap.
        this.pages.addEventListener('pointercancel', () => {
            this.cancelGrab();
            this.dragging = false;
            this.tap = null;
            this.lifted = null;
            this.showDrop(null);
        });
        this.pages.addEventListener('pointermove', (event) => {
            if (event.pointerType === 'touch' && Math.hypot(event.movementX, event.movementY) > 2) {
                clearTimeout(this.holding);
                this.tap = null;
            }
        });
        this.pages.addEventListener('pointerup', (event) => {
            this.dragging = false;
            if (this.tap) {
                const { page, x, y, extend } = this.tap;
                this.tap = null;
                this.click(page, x, y, extend);
            }
            if (this.grab) {
                this.drop(event);
            }
            if (this.lifted) {
                const { moved, page, x, y } = this.lifted;
                this.lifted = null;
                this.showDrop(null);
                this.pages.style.cursor = '';
                if (moved) {
                    const to = this.place(event);
                    this.movePicked(to.page, to.x, to.y, MAC ? event.altKey : event.ctrlKey);
                } else {
                    this.click(page, x, y, false);
                }
            }
            // A click that left the caret in text that leads somewhere offers to go there, or to
            // change where it leads.
            if (!event.target.closest?.('.ed-ask')) {
                this.linkBox(event.pointerType === 'mouse' && !this.picked() && this.editable ? (this.look().props.link ?? null) : null);
            }
            // The looks taken from other text go to the text the mouse just picked, once.
            if (this.brush && this.picked()) {
                const looks = this.brush;
                this.dropLooks();
                this.run('set-looks', looks);
            }
        });
        this.input.addEventListener('keydown', (event) => this.keyDown(event));
        this.input.addEventListener('input', () => this.typed());
        // Text being composed — a word spelt out, an accent waiting for its letter — stands in the
        // document while it changes: each change takes the place of what was composed so far.
        this.input.addEventListener('compositionstart', () => {
            this.composing = true;
            this.composed = 0;
        });
        this.input.addEventListener('compositionupdate', (event) => this.compose(event.data));
        this.input.addEventListener('compositionend', (event) => {
            this.compose(event.data);
            this.composing = false;
            this.composed = 0;
            this.under = null;
            this.draw();
            // Some browsers say once more, after the end, that the field changed: that is not typing.
            this.input.value = '';
            this.settled = false;
            setTimeout(() => (this.settled = true), 0);
        });
        this.input.addEventListener('copy', (event) => this.copy(event, false));
        this.input.addEventListener('cut', (event) => this.copy(event, true));
        this.input.addEventListener('paste', (event) => this.paste(event));
        // A picture's file dropped on a page is put in where it was dropped; so is what the
        // application lets its user drag from a list of its own (`DRAGGED`), and while that is
        // drawn over the pages a line shows where it would go.
        this.pages.addEventListener('dragover', (event) => {
            const kinds = [...(event.dataTransfer?.types ?? [])];
            if (kinds.includes('Files')) {
                event.preventDefault();
            } else if (kinds.includes(DRAGGED) && this.editable) {
                event.preventDefault();
                const { page, x, y } = this.place(event);
                this.showDrop(this.overWords(page, x, y));
            }
        });
        this.pages.addEventListener('dragleave', (event) => {
            if (!this.pages.contains(event.relatedTarget)) {
                this.showDrop(null);
            }
        });
        this.pages.addEventListener('drop', (event) => {
            this.showDrop(null);
            const carried = event.dataTransfer?.getData(DRAGGED);
            if (carried && this.editable) {
                event.preventDefault();
                const { page, x, y } = this.place(event);
                try {
                    // With the shift key held, a thing that would stand in the line floats, and the other way round.
                    const asked = JSON.parse(carried);
                    // Only what puts something in: a drag from elsewhere runs no other command.
                    if (this.droppable.includes(asked.name)) {
                        const before = asked.name === 'insert-field' ? new Set((this.ask('fields') ?? []).map((field) => field.id)) : null;
                        // `float: 'auto'`: on a line's words it stands there, off them it floats; a field of words stands in the line anywhere in a block's box, as the old page put it.
                        const drawn = ['signature', 'initials', 'stamp'].includes(asked.args?.type);
                        const off = drawn ? !this.overWords(page, x, y) : !this.inBlock(page, x, y) && !this.overWords(page, x, y);
                        const float = asked.float === 'auto' ? event.shiftKey || off : Boolean(asked.float) !== event.shiftKey;
                        const put = this.putAt(page, x, y, { name: asked.name, args: asked.args ?? {}, float });
                        // Whoever let it be dragged is told what came of it: the field it made, by its id.
                        const made = before && (this.ask('fields') ?? []).find((field) => !before.has(field.id));
                        this.onPut({ name: asked.name, changed: Boolean(put?.changed), id: made?.id ?? null });
                        this.focus();
                    }
                } catch {
                    // What is no command of ours is not for these pages.
                }
                return;
            }
            const files = [...(event.dataTransfer?.files ?? [])];
            const dropped = files.find((file) => PICTURES.test(file.type)) ?? files.find((file) => WORD.test(file.name));
            if (dropped) {
                event.preventDefault();
                const { page, x, y } = this.place(event);
                this.send(new Request().click(page, x, y, false));
                // A Word file dropped on a page is put in where it was dropped, as a picture is.
                if (PICTURES.test(dropped.type)) {
                    this.insertPicture(dropped, this.dropFloats ? { page, x, y } : null);
                } else {
                    this.bringWord(dropped);
                }
            }
        });
        this.input.addEventListener('focus', () => {
            this.draw();
            this.onFocus?.(true);
        });
        this.input.addEventListener('blur', () => {
            this.draw();
            this.onFocus?.(false);
        });

        const points = Object.fromEntries(
            Object.entries(this.sheet).map(([key, value]) => [key, key === 'rtl' ? value : Math.round(value * AU)]),
        );
        this.send(new Request().sheet(points));
    }

    /**
     * Called after every change with `{docChanged, selectionChanged, foldsChanged, pages, caret,
     * results}`; `foldsChanged` says that the clauses folded in this view are others than before.
     */
    onChange(listener) {
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
    }

    /**
     * What happens when the user clicks a field's box: replace it to let them fill it. It is handed
     * the field as `ask('fields')` tells it — its `id`, `type`, `party`, `value`, and where it stands.
     */
    onField() {}

    /** The pointer over a field, where the application wants another than the usual one — `not-allowed` over a field another fills, say. */
    fieldCursor() {
        return null;
    }

    /** What happens when the mouse comes over a field's box, or leaves the fields (`null`): to tell what the field is for, say. */
    onFieldOver() {}

    /** The field whose box holds a place of a page, if one does: places in 1/64 point. */
    fieldAt(page, x, y) {
        const within = (box) => x >= box.x && x <= box.x + box.width && y >= box.y && y <= box.y + box.height;
        // A field whose words flow over several lines stands on each of them (`lines`).
        const further = (field) =>
            (field.lines ?? '').split(';').filter(Boolean).map((line) => {
                const [left, top, width, height] = line.split(' ').map(Number);
                return { x: left, y: top, width, height };
            });
        const inside = (field) => field.page === page && (within(field) || further(field).some(within));
        // The last drawn lies on top: a field that floats over one in the line is the one clicked.
        return this.fieldsKnown().filter(inside).pop() ?? null;
    }

    /**
     * The colour a CSS variable of the page says, as the canvas paints it; null where it says none.
     * Share values between sheets of the same draw. A theme can change between draws in one frame.
     */
    cssColor(name) {
        this.inks ??= { said: new Map(), style: getComputedStyle(this.host) };
        if (!this.inks.said.has(name)) {
            const said = this.inks.style.getPropertyValue(name).trim();
            let ink = null;
            if (said) {
                this.painter ??= this.host.ownerDocument.createElement('canvas').getContext('2d');
                this.painter.fillStyle = '#000';
                this.painter.fillStyle = said;
                ink = this.painter.fillStyle;
            }
            this.inks.said.set(name, ink);
        }
        return this.inks.said.get(name);
    }

    /**
     * Whether the caret is drawn and the bar over picked text is offered: false while the
     * application's own box holds the user — an answer about what is picked, say. What is picked
     * stays picked and stays shown.
     */
    get caretHidden() {
        return this.hideCaret === true;
    }

    set caretHidden(on) {
        this.hideCaret = on === true;
        for (const entry of this.shown?.values() ?? []) {
            entry.drawn = null;
        }
        this.draw();
        this.told();
    }

    /** Every field as `ask('fields')` tells it, kept until something changes. */
    fieldsKnown() {
        this.known ??= this.ask('fields', { revision: true }) ?? [];
        return this.known;
    }

    /** Field ids and geometry with their revision, without copying values or settings. */
    fieldPositions() {
        if (this.known) return this.known;
        this.fieldGeometry ??= this.ask('fields', { geometry: true, revision: true }) ?? [];
        return this.fieldGeometry;
    }

    /** The field that alone is picked, as `ask('fields')` tells it: null where anything else is picked, or nothing. */
    fieldPicked() {
        const ends = this.picked();
        const id = ends ? this.look().props.field : null;
        if (!id) {
            return null;
        }
        const [a, b] = ends;
        const one = a.page === b.page && a.y === b.y;
        const field = this.fieldsKnown().find((known) => known.id === id) ?? null;
        // A field is one character: both ends stand at its sides, no further apart than it is wide.
        return field && one && Math.abs(a.x - b.x) <= field.width + AU ? field : null;
    }

    /**
     * Keep the frame round a field while the application shows something of its own beside it —
     * the corners to draw it larger by stay; `null` lets it go. The mouse over another field frames
     * that one too.
     */
    holdField(id) {
        this.fieldOpen = id ?? null;
        this.placeFields();
        this.placePrinted();
    }

    /**
     * Show boxes of the pages faint — each `{ page, x, y, width, height }` as `ask` tells them, a
     * field's or a block's frames — at `view.fadedTo` of their strength (0.4): what is being carried
     * elsewhere. `null` shows them as they are. The view does it itself while a field or a block is carried.
     */
    fade(boxes) {
        this.faded = boxes ? [boxes].flat().filter((box) => box && Number.isInteger(box.page)) : null;
        this.draw();
    }

    /** Pick a field whole, in its line or floating, as a press on one in its line does: for a copy, a cut, or a key. False for one that is not there. */
    pickField(id) {
        if (!this.fieldsKnown().some((known) => known.id === id)) {
            return false;
        }
        this.send(new Request().run('pick-field', { id }));
        return this.fieldPicked()?.id === id;
    }

    /**
     * Round the field under the mouse and the one held open: a darker ground under the one the
     * mouse is over and, where the document may be written, a bracket at each corner to draw the
     * box larger or smaller by. A field whose words flow with its line has no corners.
     */
    placeFields() {
        const wanted = new Map();
        const moving = this.grab?.field && !this.grab.picture && this.grab.moved;
        if (!moving) {
            for (const id of [this.fieldOpen, this.fieldOver]) {
                const field = id ? this.fieldsKnown().find((known) => known.id === id) : null;
                if (field && field.page !== undefined && field.page < this.state.pages) {
                    wanted.set(id, field);
                }
            }
        }
        for (const [id, frame] of this.fieldFrames) {
            if (!wanted.has(id)) {
                frame.remove();
                this.fieldFrames.delete(id);
            }
        }
        const k = this.scale / AU;
        for (const [id, field] of wanted) {
            let frame = this.fieldFrames.get(id);
            if (!frame) {
                frame = this.host.ownerDocument.createElement('div');
                frame.className = 'ed-field';
                frame.dataset.field = id;
                for (const at of ['nw', 'ne', 'sw', 'se']) {
                    const corner = this.host.ownerDocument.createElement('i');
                    corner.dataset.at = at;
                    corner.addEventListener('pointerdown', (event) => this.cornerDown(event, id, at));
                    frame.append(corner);
                }
                this.fieldFrames.set(id, frame);
                this.pages.append(frame);
            }
            const spot = this.spot(field);
            frame.classList.toggle('ed-hover', id === this.fieldOver);
            frame.style.background = id === this.fieldOver ? this.fieldOverGround(field) : '';
            frame.style.mixBlendMode = frame.style.background ? 'multiply' : '';
            frame.classList.toggle('ed-small', !field.floats);
            frame.classList.toggle('ed-still', Boolean(field.flows) || !this.editable || (!field.floats && this.without.includes('editing')));
            Object.assign(frame.style, { left: `${spot.left}px`, top: `${spot.top}px`, width: `${field.width * k}px`, height: `${field.height * k}px` });
        }
    }

    /**
     * Under the mouse a field of a colour of its own is drawn a little deeper in that colour, as the old page drew 15 parts
     * in a hundred of it where it drew 10: what multiplies its ground to that. Empty for a field of the usual colours.
     */
    fieldOverGround(field) {
        const tint = this.dressed?.looks.get(field.id)?.tint ?? field.tint;
        const alpha = Number.isInteger(tint) ? (tint & 255) / 255 : 0;
        if (alpha === 0 || getComputedStyle(this.host).getPropertyValue('--ed-field-over').trim()) {
            return '';
        }
        // The colour as the paper shows it: a clear tint is the paper, never black.
        const parts = [24, 16, 8].map((shift) => 255 - (255 - ((tint >>> shift) & 255)) * alpha);
        const deeper = parts.map((part) => Math.round(Math.min(255, Math.max(0, (255 - 1.5 * (255 - part)) / Math.max(part, 1)) * 255)));
        return `rgb(${deeper.join(' ')})`;
    }

    /** The boxes of a page's fields are drawn with round corners: `view.fieldRadius` in 1/64 point, three points unless set. */
    roundFields(fields, items) {
        const boxes = fields.filter((field) => !field.flows);
        const radius = this.fieldRadius ?? 3 * AU;
        const near = (a, b) => Math.abs(a - b) <= AU;
        for (const item of items) {
            if (item.fill) {
                item.round = boxes.some((box) => near(item.x, box.x) && near(item.y, box.y) && near(item.width, box.width) && near(item.height, box.height)) ? radius : 0;
            }
        }
    }

    /**
     * Give fields looks of this view's own, written nowhere: `{ [id]: { tint, ink } }`, each colour
     * as red, green, blue and opacity in one whole number, as `set-field` takes them — what a page
     * that only shows a document colours its fields by; `view.dress()` takes them away.
     */
    dress(looks = {}) {
        const kept = Object.entries(looks ?? {}).filter(([, look]) => look && (Number.isInteger(look.tint) || Number.isInteger(look.ink)));
        this.dressed = kept.length ? { looks: new Map(kept), stamp: JSON.stringify(kept) } : null;
        this.draw();
    }

    /** The colours `dress` gave, laid over what the page draws of each field: its box, and its words. */
    dressFields(fields, items) {
        const css = (color) => `rgb(${(color >>> 24) & 255} ${(color >>> 16) & 255} ${(color >>> 8) & 255} / ${(color & 255) / 255})`;
        const near = (a, b) => Math.abs(a - b) <= AU;
        const boxes = this.dressed ? fields.filter((field) => this.dressed.looks.has(field.id)) : [];
        const parts = boxes.map((field) => {
            const lines = (field.lines ?? '').split(';').filter(Boolean).map((line) => line.split(' ').map(Number));
            const rects = [[field.x, field.y, field.width, field.height], ...lines];
            return { look: this.dressed.looks.get(field.id), rects };
        });
        for (const item of items) {
            if (item.image !== undefined) {
                continue;
            }
            const color = item.fill ? 'fill' : 'color';
            item.undressed ??= item[color];
            item[color] = item.undressed;
            for (const { look, rects } of parts) {
                if (item.fill && Number.isInteger(look.tint) && rects.some(([x, y, w, h]) => near(item.x, x) && near(item.y, y) && near(item.width, w) && near(item.height, h))) {
                    item.fill = css(look.tint);
                } else if (!item.fill && Number.isInteger(look.ink) && rects.some(([x, y, w, h]) => this.runWithin(item, x, y, w, h))) {
                    item.color = css(look.ink);
                }
            }
        }
    }

    /** Whether every glyph of a run of letters stands inside a box: the words a field shows, not those beside it. */
    runWithin(item, x, y, w, h) {
        if (item.y < y || item.y > y + h || !item.count) {
            return false;
        }
        for (let n = 0; n < item.count; n += 1) {
            const at = item.x + item.at[n * 3 + 1];
            if (at < x - AU || at > x + w + AU) {
                return false;
            }
        }
        return true;
    }

    /** A corner of a field's frame pressed: the box is drawn larger or smaller by it, the corner across from it staying. */
    cornerDown(event, id, at) {
        const field = this.fieldsKnown().find((known) => known.id === id);
        if (!field || event.button !== 0 || !this.editable) {
            return;
        }
        event.preventDefault();
        event.stopPropagation();
        this.focus();
        const sides = [at.includes('w') ? -1 : 1, at.includes('n') ? -1 : 1];
        // Its box as the document has it now, not as it was last told.
        const now = (this.ask('fields') ?? []).find((known) => known.id === id);
        this.grab = { field: now && Number.isFinite(now.x) ? { ...field, ...now } : field, corner: true, sides, from: [event.clientX, event.clientY], moved: false, page: field.page };
        this.pages.setPointerCapture(event.pointerId);
    }

    /**
     * Draw a small picture of a page into a canvas of the caller's — for a strip of pages beside the
     * document — `width` CSS pixels wide, without the caret or anyone's marks. `false` for a page
     * that is not made yet. Draw it again when the page's digest (`engine.digests`) changes.
     */
    thumbnail(page, canvas, width = 120) {
        if (page < 0 || page >= this.state.pages) {
            return false;
        }
        const ratio = window.devicePixelRatio || 1;
        const sheet = this.sheetOf(page);
        const height = (width * sheet.height) / sheet.width;
        canvas.width = Math.round(width * ratio);
        canvas.height = Math.round(height * ratio);
        canvas.style.width = `${width}px`;
        canvas.style.height = `${height}px`;
        const context = pageContext(canvas);
        context.setTransform(1, 0, 0, 1, 0, 0);
        context.fillStyle = '#fff';
        context.fillRect(0, 0, canvas.width, canvas.height);
        const paper = this.backdrop ? this.picture(this.backdrop) : null;
        if (paper?.ready) {
            context.drawImage(paper.element, 0, 0, canvas.width, canvas.height);
        }
        this.paint(context, list(this.engine.page(page)), canvas.width / (sheet.width * AU));
        return true;
    }

    /** Go to a page: its top at the top of the window. */
    revealPage(page) {
        const to = Math.min(Math.max(0, page), Math.max(0, this.state.pages - 1));
        this.host.scrollTop = this.top(to) - this.gap;
        this.draw();
    }

    /** What happens when the user follows a link; replace it to do something else. */
    onLink(address) {
        window.open(address, '_blank', 'noopener');
    }

    focus() {
        // While the user is asked for words in a box of the editor's, the keyboard is the box's.
        if (this.asking?.isConnected) {
            return;
        }
        this.input.focus({ preventScroll: true });
    }

    /**
     * Whether a command would do something if it were run now — it has something to do where the
     * caret is, and the user may: what a toolbar greys its button by. Nothing is changed.
     */
    can(name, args = {}) {
        return this.engine.can(new Request().named(name, args).encode());
    }

    /**
     * Let the user write, or only read: with `false` nothing they do changes the document, as in a
     * reader's seat; with `true` they are back in the seat they hold. What the application runs
     * itself (`run`) is refused the same way while it is off, unless it says `force`.
     */
    setEditable(on) {
        this.engine.reseat(on ? this.seat : 'reader');
        this.editable = on;
        // A document that is only read shows no caret waiting to be written at.
        this.engine.show_caret(on && this.seat !== 'reader');
        this.draw();
        // Nothing of the document changed, but what a toolbar shows did.
        const told = { ...this.state, docChanged: false, selectionChanged: false, results: [] };
        for (const listener of this.listeners) {
            listener(told);
        }
    }

    /** Show the pages as wide as the window is, less a little room at their sides. */
    fitWidth() {
        const room = this.host.clientWidth - 2 * (this.reading ? 0 : this.gaps.side);
        this.setZoom((room / this.pageWidth) * this.zoom);
    }

    /** Show the pages so small, or so large, that a whole page is in the window, with a little room around it. */
    fitPage() {
        const across = (this.host.clientWidth - 2 * (this.reading ? 0 : this.gaps.side)) / this.pageWidth;
        const tallest = this.sheets ? Math.max(...this.sheets.map((one) => one.height)) * this.scale : this.pageHeight;
        const down = (this.host.clientHeight - 2 * this.gap) / tallest;
        this.setZoom(Math.min(across, down) * this.zoom);
    }

    /**
     * Run a command of a plugin by its name. With `still` the window stays where it is scrolled to,
     * where otherwise it follows the caret. With `force` the command runs in the seat the user
     * holds though the view was set to be read only (`setEditable(false)`): what an application
     * writes into a document its user may only look at.
     */
    run(name, args = {}, { still = false, force = false } = {}) {
        // What is typed after a command is a step of its own to take back.
        this.breakNext = true;
        const ran = () => this.send(new Request().run(name, args), !still).results[0];
        return force ? this.forced(ran) : ran();
    }

    /**
     * Do `work` as the application: what it writes holds though the view was set to be read
     * only (`setEditable(false)`) — `view.forced(() => view.bring(html, { after: 'terms' }))`,
     * for what an assistant writes while the user may only look. Answers what `work` does.
     */
    forced(work) {
        const locked = !this.editable;
        if (locked) {
            this.engine.reseat(this.seat);
        }
        try {
            return work();
        } finally {
            if (locked) {
                this.engine.reseat('reader');
            }
        }
    }

    /**
     * Lead the user through places to fill, as a template's blanks: each `{ ref, from, to }` — a
     * block by its name or `id` and a stretch of its text in UTF-16 units. The first is picked now;
     * the Tab key picks the next and with shift the one before, and what was typed over one moves
     * the places after it in its block along. Over after the last, at Escape, at a press on the
     * pages, or when called with no places. Says whether a place was picked.
     */
    stops(places = []) {
        this.tour = places.length ? { places: places.map((place) => ({ ...place })), at: -1, length: 0 } : null;
        return this.nextStop(1);
    }

    /** The place after the one the user is led to, or with `-1` the one before. */
    nextStop(by = 1) {
        const tour = this.tour;
        if (!tour) {
            return false;
        }
        const length = (ref) => this.ask('blocks', { ref })?.[0]?.text.length;
        const now = tour.places[tour.at];
        if (now) {
            const was = now.to;
            const grown = (length(now.ref) ?? tour.length) - tour.length;
            now.to = Math.max(now.from, was + grown);
            for (const later of tour.places) {
                if (later !== now && later.ref === now.ref && later.from >= was) {
                    later.from += now.to - was;
                    later.to += now.to - was;
                }
            }
        }
        tour.at += by;
        const next = tour.places[tour.at];
        const whole = next && length(next.ref);
        if (whole === undefined || whole === null) {
            this.tour = null;
            return false;
        }
        tour.length = whole;
        this.run('pick-block', { ref: next.ref, from: next.from, to: next.to });
        return true;
    }

    /**
     * The document as it would read with every open suggestion taken — or, with `false`, with
     * every one left — as bytes for `mount(host, { snapshot, seat: 'reader' })`: a look at the
     * outcome before anything is answered. This document is not changed.
     */
    asIfAnswered(taken = true) {
        return this.engine.constructor.answered(this.engine.snapshot(), taken);
    }

    /**
     * The whole document as it stands now, as bytes: what `mount` takes as `snapshot` to show it
     * again. For an editor with no server behind it, whose application keeps the document itself.
     */
    snapshot() {
        return this.engine.snapshot();
    }

    /** The id, kind, UTF-16 textLength, start caret and frames of each text block. */
    blockPositions(endsOf = '') {
        return blockPositions(this.engine.block_positions(endsOf));
    }

    /**
     * Ask a plugin about the document, which changes nothing: `ask('fields')` gives every field,
     * `ask('fields', { waiting: true })` those still to be filled before signing. A record about an
     * object whose page is made says where it stands: `page`, and `x`, `y`, `width`, `height` in 1/64
     * point from the sheet's top left corner. Null for a question nobody answers. Each record of
     * `ask('clauses')` says besides whether the clause is `folded` in this view. A record about
     * the start of a block of text — each of `ask('blocks')` — says the box of each part of the
     * block on every page made: `frames`, `[{ page, x, y, width, height }]`.
     */
    ask(name, args = {}) {
        if (name === 'pages') {
            return this.pagesNow(args);
        }
        const told = answers(this.engine.ask(new Request().named(name, args).encode()));
        for (const record of told ?? []) {
            if (typeof record.frames === 'string') {
                record.frames = record.frames.split(';').map((part) => {
                    const [page, x, y, width, height] = part.split(' ').map(Number);
                    return { page, x, y, width, height };
                });
            }
        }
        if (name === 'clauses' && told) {
            const folded = new Set(this.folded());
            const whole = new Set(this.foldedWhole());
            for (const clause of told) {
                clause.folded = folded.has(clause.id);
                clause.foldedWhole = whole.has(clause.id);
            }
        }
        return told;
    }

    /**
     * Fold a clause down to its title in this view, or with `false` show it whole again: the
     * body takes no room on the pages, the title is set fainter, and the caret passes over what
     * is folded. It is this view's alone — the document, what everyone else sees, `html()`,
     * `text()` and every file made of the document stay whole. What the user does to a folded
     * body — erasing into it, writing over it, a command about it — opens it first, and so does
     * going to words a search found in it; what others write in it leaves it folded. A clause
     * is named by its `id`; one whose title is hidden cannot be folded. True where that changed
     * something. `onChange` says `foldsChanged` whenever the folded clauses are others. With
     * `{ whole: true }` the title goes too: none of the clause takes room on this view's pages
     * (`ask('clauses')` says `foldedWhole`); `fold(id, false)` shows it again.
     */
    fold(id, on = true, { whole = false } = {}) {
        return this.send(new Request().fold(String(id), on !== false, whole === true)).foldsChanged;
    }

    /** The ids of the clauses folded whole in this view, title and all. */
    foldedWhole() {
        return names(this.engine.folded_whole());
    }

    /** The ids of the clauses folded in this view. */
    folded() {
        return names(this.engine.folded());
    }

    /**
     * Keep room after a block — named as `ask('blocks')` names it, or by its own id — in this view
     * alone: `length` in 1/64 point, 0 or nothing for none. What stands after it stands that much
     * lower, so that the application can show something of its own under it (its box is
     * `ask('blocks')`'s `frames`). Nothing in the document changes and nobody else is told. True
     * where that changed something.
     */
    keepRoomAfter(ref, length = 0) {
        const [block] = this.ask('blocks', { ref: String(ref) }) ?? [];
        if (!block) {
            return false;
        }
        const before = JSON.stringify(this.roomsAfter());
        this.send(new Request().roomAfter(String(block.id), Number(length) || 0));
        this.cells = null;
        this.blocks = null;
        this.draw();
        return JSON.stringify(this.roomsAfter()) !== before;
    }

    /** The room this view keeps after blocks: `{ id: length }`, in 1/64 point. */
    roomsAfter() {
        return rooms(this.engine.rooms_after());
    }

    /**
     * Lay colours over stretches of text for the application — what a note is about, what a search
     * found — as one group under a name, in place of what the group showed before; no stretches show
     * the group no longer. Each stretch: `{ ref, from, to, color }` — the name the application knows
     * the block by, where the stretch starts and ends in it in UTF-16 units (the whole block when left
     * out), and a colour of four bytes (red, green, blue, how solid). Says how many are shown. Nothing
     * of it is stored or seen by anyone else.
     */
    mark(group, stretches = []) {
        const request = new Request().str(group).word(stretches.length);
        for (const { ref, from = 0, to = 0xffffffff, color = 0xffe06699 } of stretches) {
            request.str(ref).word(from).word(to).word(color);
        }
        const shown = this.engine.mark(request.encode());
        // Kept, so that a press on one of them can be told (`onMark`).
        if (stretches.length > 0) {
            this.marks.set(group, stretches.map((stretch) => ({ ...stretch })));
        } else {
            this.marks.delete(group);
        }
        this.draw();
        return shown;
    }

    /**
     * Show other words in place of stretches of blocks in this view alone — what a reviewer
     * proposed, say — in place of those shown before; none shows the text as it is. Each stretch:
     * `{ ref, from, to, words, ink, back, struck }` — the block (its name or id), where the
     * stretch starts and ends in UTF-16 units (the same to put words in and take nothing out), the
     * words, their ink and the colour behind them (four bytes, or a CSS colour; left out, the
     * page's `--ed-stand-in-ink` and `--ed-stand-in-back`, or `--ed-stand-in-struck-ink` and
     * `--ed-stand-in-struck-back` for words struck through, else the text's own), and whether they
     * are struck through. The document is not changed and nobody else sees it; the caret counts
     * the document's own characters. Optional marks are disjoint spans of the proposed words,
     * in order: { from, to, color, group } in UTF-16 units, reported through onMark on click.
     * Says how many are shown.
     */
    standIn(stretches = []) {
        this.inks = null;
        const color = (value, name) => rgba(value ?? this.cssColor(name));
        const request = new Request().word(stretches.length);
        const targets = [];
        for (const { ref, from = 0, to = from, words = '', ink, back, struck = false, marks = [] } of stretches) {
            const kind = struck ? '--ed-stand-in-struck' : '--ed-stand-in';
            request
                .str(String(ref))
                .word(Math.max(0, Number(from) || 0))
                .word(Math.max(0, Number(to) || 0))
                .str(String(words))
                .word(color(ink, `${kind}-ink`))
                .word(color(back, `${kind}-back`))
                .word((struck ? 1 : 0) | (marks.length ? 2 : 0));
            if (marks.length) {
                const encoder = new TextEncoder();
                let end = 0;
                let bytes = 0;
                request.word(marks.length);
                for (const mark of marks) {
                    const boundary = (at) => Number.isInteger(at) && at >= 0 && at <= words.length &&
                        !(words.charCodeAt(at - 1) >= 0xd800 && words.charCodeAt(at - 1) <= 0xdbff &&
                          words.charCodeAt(at) >= 0xdc00 && words.charCodeAt(at) <= 0xdfff);
                    if (!boundary(mark.from) || !boundary(mark.to) || mark.from < end || mark.from >= mark.to) {
                        throw new RangeError('Preview marks must be ordered, non-overlapping spans of the proposed words');
                    }
                    bytes += encoder.encode(words.slice(end, mark.from)).length;
                    request.word(bytes);
                    bytes += encoder.encode(words.slice(mark.from, mark.to)).length;
                    end = mark.to;
                    request.word(bytes).word(rgba(mark.color)).word(targets.push(mark));
                }
            }
        }
        const shown = this.engine.stand_in(request.encode());
        this.previewTargets = targets;
        this.standIns = stretches.map((stretch) => ({ ...stretch }));
        this.cells = null;
        this.blocks = null;
        this.send(new Request().layout(8));
        this.draw();
        return shown;
    }

    /**
     * Small buttons of the application's at the start of blocks, outside their first line — a
     * pencil where a reviewer proposed other words, say — in place of those shown before. Each:
     * `{ ref, icon, label }` — the block (its name or id), the text of an SVG drawn in it
     * (sanitised) and what a reader of screens and a tip say — with anything else of yours kept on
     * it. A press calls `view.onChip(chip)` with the chip as given. Says how many are shown: a chip
     * whose block is not on a page made is not.
     */
    chips(list = []) {
        for (const one of this.chipList ?? []) {
            one.element.remove();
        }
        const page = this.host.ownerDocument;
        this.chipList = list.map((chip) => {
            const element = page.createElement('button');
            element.type = 'button';
            element.className = 'ed-chip';
            element.setAttribute('part', 'chip');
            if (chip.label) {
                element.setAttribute('aria-label', String(chip.label));
                tip(this, element, String(chip.label));
            }
            const drawing = chip.icon ? iconOf(page, /\sxmlns=/.test(chip.icon) ? chip.icon : String(chip.icon).replace(/^\s*<svg\b/, '<svg xmlns="http://www.w3.org/2000/svg"')) : null;
            if (drawing) {
                element.append(drawing);
            }
            element.addEventListener('pointerdown', (event) => {
                event.preventDefault();
                event.stopPropagation();
            });
            element.addEventListener('click', (event) => {
                event.stopPropagation();
                this.onChip?.({ ...chip });
            });
            return { chip, element };
        });
        this.chipsFor = null;
        this.placeChips();
        return this.chipList.filter((one) => one.element.isConnected).length;
    }

    /** Each chip beside its block's first line, outside where the line starts; again when the pages change. */
    placeChips() {
        if (!this.chipList?.length) {
            return;
        }
        this.blocks ??= new Map();
        if (this.chipsFor === this.blocks && this.chipsAt === this.scale && this.chipsPages === this.state.pages) {
            return;
        }
        [this.chipsFor, this.chipsAt, this.chipsPages] = [this.blocks, this.scale, this.state.pages];
        const k = this.scale / AU;
        for (const { chip, element } of this.chipList) {
            const block = (this.ask('blocks', { ref: String(chip.ref) }) ?? [])[0];
            const frame = block?.frames?.find((one) => one.page === block.page) ?? block;
            if (!block || !Number.isInteger(block.page) || block.page >= this.state.pages || !frame) {
                element.remove();
                continue;
            }
            if (!element.isConnected) {
                this.pages.append(element);
            }
            const fromRight = block.dir === 'rtl' || (block.dir !== 'ltr' && block.x > (this.sheetOf(block.page).width * AU) / 2);
            const [wide, tall] = [element.offsetWidth || 22, element.offsetHeight || 22];
            const gap = parseFloat(getComputedStyle(element).getPropertyValue('--ed-chip-gap')) || 8;
            const edge = (fromRight ? Math.max(frame.x + (frame.width ?? 0), block.x) : Math.min(frame.x, block.x)) * k;
            const line = (this.aim(block.page, block.x, block.y + AU)?.height ?? frame.height ?? 0) * k;
            element.style.left = `${this.leftOf(block.page) + (fromRight ? edge + gap : edge - gap - wide)}px`;
            element.style.top = `${this.top(block.page) + block.y * k + (line - tall) / 2}px`;
        }
    }

    /**
     * Where the caret stands: `{ id, ref, offset }` — its block's id, the name the application
     * gave the block if it gave one, and how far into the block's text, in UTF-16 units. Null
     * where there is no caret.
     */
    where() {
        const { attrs, at } = this.look();
        return at ? { id: at.id, ref: attrs.ref ?? null, offset: at.offset } : null;
    }

    /**
     * What is picked, for an application that notes or asks about it: `{ text, from, to }` —
     * its words, and its two ends in reading order, each `{ id, offset }`: a block's id and how
     * far into the block's text, in UTF-16 units. Null where nothing is picked. Also in a
     * document that is only read.
     */
    pickedText() {
        const text = this.engine.picked_text();
        const [stays, staysAt, moves, movesAt] = this.engine.picked_ends().split(' ');
        if (!text || !moves) {
            return null;
        }
        const order = (this.ask('blocks') ?? []).map((block) => block.id);
        const ends = [{ id: stays, offset: Number(staysAt) }, { id: moves, offset: Number(movesAt) }];
        ends.sort((one, other) => order.indexOf(one.id) - order.indexOf(other.id) || one.offset - other.offset);
        return { text, from: ends[0], to: ends[1] };
    }

    /**
     * What happens when the user presses on words a comment or an anchor is about: replace it to
     * open the comment or the anchor's thread beside the pages. It is handed them as
     * `ask('comments')` and `ask('anchors')` tell them, the one made last first — answers to a
     * comment are not among them, nor anchors whose words are gone.
     */
    onComment() {}

    /** The comments and anchors about the words the caret stands in or at an end of, the last made first. */
    commentsAt() {
        const at = this.where();
        const comments = [...(this.ask('comments') ?? []), ...(this.ask('anchors') ?? [])].filter(
            (comment) => !comment.re && comment.block !== undefined,
        );
        if (!at || comments.length === 0) {
            return [];
        }
        const order = new Map((this.ask('blocks') ?? []).map((block, index) => [block.id, index]));
        const here = order.get(at.id);
        const holds = (comment) => {
            const [first, last] = [order.get(comment.block), order.get(comment['to-block'])];
            if (here === undefined || first === undefined || last === undefined || here < first || here > last) {
                return false;
            }
            return (here > first || at.offset >= comment.from) && (here < last || at.offset <= comment.to);
        };
        return comments.filter(holds).reverse();
    }

    /**
     * Lay a colour of the application's own over the words one comment is about — the comment
     * whose card the pointer is over, or the one picked — in place of the one shown so before;
     * with no id, over none. An anchor is named by its thread. `color` as `mark` takes it. Says
     * whether the comment stands on words.
     */
    showComment(id, color = 0xffd43baa) {
        const told = id ? [...(this.ask('comments', { id }) ?? []), ...(this.ask('anchors', { thread: id }) ?? [])] : [];
        const comment = told.find((found) => found.id === id || found.thread === id);
        if (!comment || comment.block === undefined) {
            this.mark('comment-shown');
            return false;
        }
        const blocks = (this.ask('blocks') ?? []).map((block) => block.id);
        const [first, last] = [blocks.indexOf(comment.block), blocks.indexOf(comment['to-block'])];
        const stretches = [];
        for (let at = first; at >= 0 && at <= last; at += 1) {
            stretches.push({ ref: blocks[at], from: at === first ? comment.from : 0, to: at === last ? comment.to : 0xffffffff, color });
        }
        this.mark('comment-shown', stretches);
        return stretches.length > 0;
    }

    /**
     * What happens when the user presses on text the application laid a colour over (`mark`):
     * replace it to show the note, the finding or the search row the stretch stands for. It is
     * handed the group's name and the stretch as it was given — `{ ref, from, to, color }` with
     * whatever else the application put in it.
     */
    onMark() {}

    /** The stretches the application marked that the caret stands in, each with its group. */
    marksAt() {
        // The engine keeps each stretch on its text while everyone edits: it says which they are.
        const found = [];
        for (const [group, stretches] of this.marks) {
            for (const index of this.engine.marked_at(group)) {
                found.push({ group, stretch: stretches[index] });
            }
        }
        return found;
    }

    /**
     * Look for words in all the text and colour every place they stand at; says how many were
     * found (five thousand at most). `find('')` takes the colour away. `exactCase`: capitals are
     * other letters than small ones; `wholeWords`: only what starts and ends a word. Arabic is
     * read over its short vowels, and every shape of alef is an alef. What is found is nobody
     * else's to see, and stays on its words while the text changes; after a change that may have
     * made or broken a place, look again.
     */
    find(words, { exactCase = false, wholeWords = false, color = 0xffd43b66 } = {}) {
        this.sought = words ? { words, exactCase, wholeWords, color } : null;
        const flags = (exactCase ? 1 : 0) | (wholeWords ? 2 : 0);
        const count = this.engine.find(new Request().str(words).word(flags).word(color).encode());
        this.draw();
        return count;
    }

    /** Pick the words of one place the last `find` found, counted from none, and show them. */
    pickFound(index) {
        return this.send(new Request().found(index), true).results[0]?.selected === true;
    }

    /**
     * Put other words in place of one found place, or — without a number — of every one, last to
     * first, as one step to undo. Says how many were put. Needs the `find` that found them.
     */
    replaceFound(words, index = null) {
        if (!this.sought?.words) {
            return 0;
        }
        let done = 0;
        if (index !== null) {
            done = this.send(new Request().replaced(index, words), true).results[0]?.changed ? 1 : 0;
        } else {
            // All of them in one request, last to first: the pages are made and drawn once.
            const count = this.find(this.sought.words, this.sought);
            const request = new Request();
            for (let at = count - 1; at >= 0; at -= 1) {
                request.replaced(at, words);
            }
            if (count) {
                this.together(() => {
                    done = this.send(request).results.filter((result) => result.changed).length;
                });
            }
        }
        this.find(this.sought.words, this.sought);
        return done;
    }

    /** Which place found comes first after the words `replaceFound` last put in: where a bar goes on to. */
    foundOnward() {
        return this.engine.found_onward();
    }

    /** Scroll to the block the application knows by a name. `false` if there is none on the pages made. */
    revealBlock(ref) {
        const [found] = this.ask('blocks', { ref }) ?? [];
        if (!found || found.page === undefined) {
            return false;
        }
        this.reveal(found);
        return true;
    }

    /** What a toolbar shows: `{canUndo, canRedo, props, mixed, attrs}` at the caret or of the picked text. */
    look() {
        return look(this.engine.look());
    }

    undo() {
        const answer = this.send(new Request().undo(), true);
        clearTimeout(this.contentsDue);
        return answer;
    }

    redo() {
        const answer = this.send(new Request().redo(), true);
        clearTimeout(this.contentsDue);
        return answer;
    }

    /** Commits from the server, as byte arrays. */
    receive(commits) {
        return this.send(new Request().receive(commits), false, { commits: true });
    }

    /**
     * Show where another user is: `selection` as their editor's `engine.selection()` gave it, under
     * their name, in a colour of four bytes (red, green, blue, how solid). Nothing for a selection
     * shows them no longer.
     */
    showOther(who, selection, name = '', color = 0x1c7ed6ff, id = null) {
        const key = BigInt(who);
        const shown = selection.length > 0 && this.engine.show_other(key, selection, color);
        if (shown) {
            this.others.set(key, { name, color, id });
        } else {
            this.engine.show_other(key, new Uint8Array(), 0);
            this.others.delete(key);
        }
        this.othersStamp += 1;
        this.draw();
        // Whoever keeps a list of who is here is told when someone comes, goes or is named anew.
        const here = JSON.stringify(this.people());
        if (here !== this.peopleTold) {
            this.peopleTold = here;
            this.onPeople(this.people());
        }
    }

    /**
     * The others who are in the document now, as far as they have shown where they are: `[{ name,
     * color, who }]`, the colour as their caret's (`#rrggbb`), `who` as their pass said, in the order of their names. The user
     * themself is not among them.
     */
    people() {
        const hex = (color) => `#${(color >>> 8).toString(16).padStart(6, '0')}`;
        const found = [...this.others.values()].map((other) => ({ name: other.name, color: hex(other.color), who: other.id }));
        return found.sort((a, b) => a.name.localeCompare(b.name));
    }

    /** Called after something dragged from the application's own list was dropped on a page: `{ name, changed, id }`, `id` the field it made. */
    onPut() {}

    /** Called with `people()` whenever who is in the document changes. */
    onPeople() {}

    /** Write each other's name over their caret on a page. */
    nameOthers(context, page, k, ratio) {
        if (this.others.size === 0) {
            return;
        }
        // Painting leaves the canvas turned for the last glyph: names are written in plain pixels.
        context.setTransform(1, 0, 0, 1, 0, 0);
        context.font = `${11 * ratio}px sans-serif`;
        context.textBaseline = 'bottom';
        // From the flag's left edge, also in a page that reads from the right.
        context.textAlign = 'left';
        for (const other of others(this.engine.others(page))) {
            const known = this.others.get(other.who);
            if (!known || !known.name) {
                continue;
            }
            const color = `#${(known.color >>> 8).toString(16).padStart(6, '0')}`;
            const [x, y] = [other.x * k, other.y * k];
            const wide = context.measureText(known.name).width + 6 * ratio;
            context.fillStyle = color;
            context.fillRect(x, y - 13 * ratio, wide, 13 * ratio);
            context.fillStyle = '#fff';
            context.fillText(known.name, x + 3 * ratio, y);
        }
    }

    /**
     * Show how the document differs from an earlier version of itself — its snapshot, as
     * `link.version(seq)` gives it — and tell it: what was written since is laid over in green, what
     * only changed its look in yellow, a block that changed or moved in blue, and a red stroke stands
     * where something was taken out. Gives a record for each: `{ what, text, page, x, y, … }` with
     * `what` one of `inserted`, `deleted`, `restyled`, `changed`, `moved`; `object` for a field or
     * picture whose settings changed, with what it says (`field`, `field-party`, …), `keys` naming
     * those that changed and `was-<key>` for what each said then; `settings` for the document or a
     * table, with `keys`; `row` or `column` with `how` (`inserted`, `deleted`). A changed or moved
     * block says its own settings too (`clause`, …). Nothing for a snapshot shows the differences
     * no longer. Null for a snapshot that cannot be read.
     */
    compare(snapshot = null) {
        const differs = answers(this.engine.compare(snapshot ?? new Uint8Array()));
        for (const entry of this.shown.values()) {
            entry.drawn = '';
        }
        this.draw();
        return differs;
    }

    /**
     * How the document differs from the earlier version the page was opened against (`mount` with
     * `against`), as `compare` tells it: what was taken out is told where it stands struck through.
     * Nothing for a page opened on one document alone.
     */
    differences() {
        return answers(this.engine.differences());
    }

    /** Whether what only changed its look is shown and told by `compare` and `differences`; on at first. */
    showLooks(on) {
        this.engine.show_looks(on === true);
        for (const entry of this.shown.values()) {
            entry.drawn = '';
        }
        this.draw();
    }

    /**
     * From now on what the user writes is a suggestion, under the name given: it is in the text, in
     * green, and what it would take out stays, in red, until someone who may accepts or rejects it
     * (`run('accept-suggestion', { id })`, `run('reject-suggestion', { id })`; with no id, all of
     * them). `ask('suggestions')` lists the open ones: `{ id, who, inserted, deleted, page, x, y, … }`.
     * With `on` false the user writes as before.
     */
    suggest(on, who = this.suggester ?? '') {
        this.suggests = on === true;
        this.suggester = String(who ?? '');
        return this.send(new Request().suggesting(this.suggests, this.suggester));
    }

    /** Whether what the user writes is a suggestion: `view.suggesting = true` is `suggest(true)` under the name given last. */
    get suggesting() {
        return this.suggests === true;
    }

    set suggesting(on) {
        this.suggest(on === true);
    }

    /**
     * Make the document read again as an earlier version did: one change, undone by one step.
     * `{ changed: false }` when it already reads so; `{ refused }`, with why, when it may not be
     * done here — or, with `expect`, when the document no longer has that `visibleHash()`. With
     * `within`, one setting's name and value (`{ clause: 'pay' }`), only the document's own blocks
     * that say it go back: where the first of them stands, or where they stood, and nothing else.
     */
    restoreTo(snapshot, { expect, within } = {}) {
        if (expect !== undefined && expect !== this.visibleHash()) {
            return { refused: 'changed since' };
        }
        return this.send(new Request().restoreTo(snapshot, within && Object.entries(within)[0]), true).results[0];
    }

    /**
     * What `restoreTo(snapshot)` would change, as `compare` tells it, before anything is done:
     * `inserted` comes back, `deleted` goes. `hash` is the `visibleHash()` it was read at, the
     * `expect` for `restoreTo`. Null for a snapshot that cannot be read. `within` as for `restoreTo`.
     */
    restorePreview(snapshot, { within } = {}) {
        const [name, value] = (within && Object.entries(within)[0]) ?? ['', ''];
        const differences = answers(this.engine.restore_preview(snapshot, name, String(value)));
        return differences && { differences, hash: this.visibleHash() };
    }

    /** What a reader sees of the document, as a hash: equal for two that read the same under the same ids. */
    visibleHash() {
        return this.engine.visible_hash();
    }

    /** The server's whole document, after too long away to be told what was missed. */
    startAgain(snapshot, seq, acked) {
        return this.send(new Request().startAgain(snapshot, seq, acked));
    }

    /** Send a request built by the caller: several records in one call. */
    send(request, follow = false, { commits = false } = {}) {
        const answer = reply(this.engine.dispatch(request.encode()));
        const were = this.state;
        // One bounded step can reuse the untouched tail immediately. Avoid
        // shortening the scroll range and repainting twice for a local edit.
        if (answer.docChanged && !answer.complete && !answer.gaveUp && were?.complete && answer.pages < were.pages) {
            const step = reply(this.engine.dispatch(new Request().layout(1).encode()));
            answer.pages = step.pages;
            answer.complete = step.complete;
            answer.gaveUp = step.gaveUp;
        }
        this.state = { pages: answer.pages, caret: answer.caret, complete: answer.complete };
        if (answer.docChanged && !commits && !this.freshening) {
            this.keepContents();
        }
        // A matching server acknowledgement leaves the displayed document untouched.
        const confirmed = commits && !answer.docChanged && !answer.foldsChanged && !answer.selectionChanged
            && were?.complete && answer.complete && were.pages === answer.pages && !answer.results[0]?.refused;
        if (!confirmed) {
            this.cells = null;
            this.blocks = null;
            this.pics = null;
            this.boxes = null;
            this.known = null;
            this.fieldGeometry = null;
        }
        // The document may ask for a sheet of its own: the pages are as large as the engine says.
        this.sheet.width = answer.sheet.width / AU;
        this.sheet.height = answer.sheet.height / AU;
        this.onSheets(answer.sections);
        this.size();
        if (follow && answer.caret) {
            this.reveal(answer.caret);
        }
        this.draw();
        if (!answer.complete && !answer.gaveUp) {
            this.later();
        } else if (this.awaited.length > 0) {
            // Every page is made: whoever waited for that is told.
            for (const told of this.awaited.splice(0)) {
                told(answer.complete);
            }
        }
        // Whoever listens is told of what was asked for, and of pages that the layout going on
        // by itself added or finished: how many there are is theirs to show.
        const grew = were && (were.pages !== answer.pages || were.complete !== answer.complete);
        if (!request.empty || grew) {
            for (const listener of this.listeners) {
                listener(answer);
            }
        }
        return answer;
    }

    /** Make the pages not made yet, a few at a time, between the user's own doings. */
    later() {
        if (this.waiting) {
            return;
        }
        this.waiting = setTimeout(() => {
            this.waiting = null;
            this.send(new Request().layout(8));
        }, 0);
    }

    /**
     * Resolves once every page is made — with `true`, or `false` where the layout gave up on a
     * document it cannot set: after it `state.pages` is the whole count, and every question is
     * answered with places.
     */
    whenComplete() {
        if (this.state.complete) {
            return Promise.resolve(true);
        }
        return new Promise((told) => {
            this.awaited.push(told);
            this.later();
        });
    }

    /** How large the pages are shown: 1 is their true size. */
    get zoom() {
        return this.scale / (96 / 72);
    }

    /**
     * Show the pages larger or smaller, between a quarter and four times their true size. What stood
     * at the top of the window stays there.
     */
    setZoom(zoom) {
        const next = (96 / 72) * Math.min(4, Math.max(0.25, Number(zoom) || 1));
        if (next === this.scale) {
            return;
        }
        // The page at the top of the window and how far down it the window starts, in points.
        const page = this.sheets ? this.pageAt(this.host.scrollTop) : Math.max(0, Math.floor((this.host.scrollTop - this.topGap - this.lead) / (this.pageHeight + this.gap)));
        const down = (this.host.scrollTop - this.top(page)) / this.scale;
        this.scale = next;
        this.size();
        this.host.scrollTop = Math.max(0, this.top(page) + down * next);
        this.draw();
        // What a toolbar shows of the size changed, though nothing of the document did.
        this.told();
        this.onZoom(this.zoom);
    }

    /** What happens when the pages are shown at another size: handed the size, 1 for their true one. */
    onZoom() {}

    /** Shows a box `ask` gave (a field to fill on a phone) across the window and above the keyboard, the document untouched; answers how to go back. */
    zoomTo(record, { around = 48 * AU } = {}) {
        const before = { zoom: this.zoom, top: this.host.scrollTop, left: this.host.scrollLeft };
        this.setZoom(Math.max(this.zoom, Math.min(4, this.host.clientWidth / (((record.width + 2 * around) / AU) * (96 / 72)))));
        const centre = () => {
            const box = this.boxOf(record);
            const host = this.host.getBoundingClientRect();
            const seen = window.visualViewport;
            const [top, bottom] = [Math.max(host.top, seen?.offsetTop ?? 0), Math.min(host.bottom, seen ? seen.offsetTop + seen.height : host.bottom)];
            if (box) {
                this.host.scrollLeft += box.left + box.width / 2 - (host.left + this.host.clientWidth / 2);
                this.host.scrollTop += box.top + box.height / 2 - (top + (bottom - top) / 3);
                this.draw();
            }
        };
        centre();
        window.visualViewport?.addEventListener('resize', centre);
        return () => {
            window.visualViewport?.removeEventListener('resize', centre);
            this.setZoom(before.zoom);
            this.host.scrollTop = before.top;
            this.host.scrollLeft = before.left;
            this.draw();
        };
    }

    /** The room between two pages: none where the document is read as one column. */
    get gap() {
        return this.reading ? 0 : this.gaps.between;
    }

    /** The room above the first page: a reading column's own margin where the document is read as one column. */
    get topGap() {
        return this.reading ? 12 * this.scale : this.gaps.top;
    }

    /**
     * Set the room around the pages, in the window's pixels: `top` above the first page, `between`
     * two pages and under the last, `side` at their sides when they are fitted to the window. Each
     * left out stays as it was (16 at first; `gaps` of the options).
     */
    setGaps(gaps = {}) {
        for (const side of ['top', 'between', 'side']) {
            if (Number.isFinite(gaps[side]) && gaps[side] >= 0) {
                this.gaps[side] = gaps[side];
            }
        }
        this.draw();
    }

    /**
     * Show the document to be read on a small screen, as a telephone's own writing programs do: one
     * column as wide as the window, in letters of their true size, without the sheet's margins, the
     * head and the foot of pages; what floats on the printed page — a field put beside the text —
     * stands in its line, where it belongs in the reading. Nothing in the document changes, and
     * everyone else sees it as they chose to. With `false` the pages are shown as they are printed.
     * The caret stays where it stood in the window if it was in it, else the line at the window's top.
     */
    setReading(on, kept = this.inView()) {
        this.reading = on === true;
        this.host.classList.toggle('ed-reading', this.reading);
        let sheet = this.printSheet;
        if (this.reading) {
            this.scale = 96 / 72;
            this.readingWidth = this.host.clientWidth;
            const width = Math.max(160, Math.floor(this.readingWidth / this.scale));
            // Pages a few screens long, with nothing between them and no margin at their ends: they read as one.
            const height = Math.max(600, Math.floor((this.host.clientHeight / this.scale) * 3));
            sheet = { width, height, top: 0, bottom: 0, start: 14, end: 14, rtl: this.printSheet.rtl };
        }
        const lengths = Object.fromEntries(
            ['width', 'height', 'top', 'bottom', 'start', 'end'].map((side) => [side, Math.round(sheet[side] * AU)]),
        );
        for (const entry of this.shown.values()) {
            entry.drawn = '';
        }
        const answer = this.send(new Request().reading(this.reading, { ...lengths, rtl: sheet.rtl === true }));
        this.showAgain(kept);
        return answer;
    }

    /**
     * Where a picture (`{ image }`, its number among `ask('images')`) or a field (`{ field }`, its
     * id) stands on the printed page — `{ page, x, y, width, height }` as `ask` tells them — also
     * while the document is read as one column. With `canvas` that page is drawn into it `width`
     * pixels wide, as `thumbnail` draws one, the thing marked on it. Null for one not on a page.
     */
    printedPlace({ image, field } = {}, canvas = null, width = 120) {
        const find = () => (field !== undefined ? (this.ask('fields') ?? []).find((one) => one.id === field) : (this.ask('images') ?? [])[image]);
        const [was, kept] = [this.reading, this.reading ? this.inView() : null];
        this.flipping = was;
        if (was) {
            this.setReading(false, null);
        }
        try {
            let found = find();
            while (found && found.page === undefined && !this.state.complete) {
                if (this.send(new Request().layout(8)).gaveUp) {
                    break;
                }
                found = find();
            }
            const placed = found?.page === undefined ? null : { page: found.page, x: found.x, y: found.y, width: found.width, height: found.height };
            if (placed && canvas && this.thumbnail(placed.page, canvas, width)) {
                const context = canvas.getContext('2d');
                context.setTransform(1, 0, 0, 1, 0, 0);
                const k = canvas.width / (this.sheetOf(placed.page).width * AU);
                context.fillStyle = 'rgb(232 89 12 / 0.25)';
                context.strokeStyle = '#e8590c';
                context.lineWidth = Math.max(1, canvas.width / width) * 2;
                context.fillRect(placed.x * k, placed.y * k, placed.width * k, placed.height * k);
                context.strokeRect(placed.x * k, placed.y * k, placed.width * k, placed.height * k);
            }
            return placed;
        } finally {
            if (was) {
                this.setReading(true, kept);
                this.flipping = false;
            }
        }
    }

    /** In the column to read, a picture or a field that floats on the printed page shows, once pressed or held, a small picture of that page with it marked; a press on that lets it go. */
    placePrinted() {
        if (this.flipping) {
            return;
        }
        const picture = this.reading && this.pictured && !this.grab ? this.pictureHeld() : null;
        const field = this.reading && !this.grab && !picture ? (this.fieldOpen ? this.fieldsKnown().find((known) => known.id === this.fieldOpen) : this.fieldPicked()) : null;
        const wanted = picture?.floats ? { image: picture.index } : field?.floats ? { field: field.id } : null;
        const key = wanted && JSON.stringify(wanted);
        if (key !== this.printedFor) {
            this.printedFor = key;
            this.printed?.remove();
            this.printed = null;
            // Laid out as printed and back once the press is done with, not while it is.
            setTimeout(() => wanted && this.printedFor === key && this.showPrinted(wanted), 0);
        }
        const found = this.printed && (picture ?? field);
        if (found?.page !== undefined) {
            // Beside it where there is room, else under it: a finger's menu stands above what it picked and a page's own menu under it.
            const spot = this.spot(found);
            const [wide, high, card] = [found.width * (this.scale / AU), found.height * (this.scale / AU), this.printed.offsetWidth];
            const [from, to] = [this.host.scrollLeft, this.host.scrollLeft + this.host.clientWidth];
            const left = spot.left - card - 8 >= from + 4 ? spot.left - card - 8 : spot.left + wide + 8 + card <= to - 4 ? spot.left + wide + 8 : null;
            Object.assign(this.printed.style, left === null ? { left: `${spot.left}px`, top: `${spot.top + high + 24}px` } : { left: `${left}px`, top: `${spot.top}px` });
        }
    }

    /** The card `placePrinted` shows. */
    showPrinted(wanted) {
        const card = this.host.ownerDocument.createElement('div');
        card.className = 'ed-printed';
        const canvas = this.host.ownerDocument.createElement('canvas');
        const told = this.host.ownerDocument.createElement('span');
        card.append(canvas, told);
        const placed = this.printedPlace(wanted, canvas, 120);
        if (!placed || this.printedFor !== JSON.stringify(wanted)) {
            return;
        }
        told.textContent = this.words.printed.replace('{page}', String(placed.page + 1));
        card.title = told.textContent;
        card.addEventListener('pointerdown', (event) => {
            event.preventDefault();
            event.stopPropagation();
            card.remove();
            this.printed = null;
        });
        this.printed = card;
        this.pages.append(card);
        this.draw();
    }

    /** What the window shows, to show again once the pages are laid out anew: the caret where it is in the window, else the line at its top. */
    inView() {
        if (!this.state) {
            return null;
        }
        const k = this.scale / AU;
        const [from, to] = [this.host.scrollTop, this.host.scrollTop + this.host.clientHeight];
        const caret = this.state.caret;
        if (caret) {
            const at = this.top(caret.page) + caret.y * k;
            if (at >= from && at + caret.height * k <= to) {
                return { caret: true, down: at - from };
            }
        }
        const after = (place) => this.top(place.page) + (place.y + place.height) * k > from;
        for (const page of [this.pageAt(from), this.pageAt(from) + 1]) {
            const block = (this.ask('blocks', { 'on-page': page }) ?? []).find((one) => (one.frames ?? []).some((frame) => frame.page === page && after(frame)));
            if (block) {
                const at = (offset) => this.ask('blocks', { ref: block.id, offset })?.[0];
                let [low, high] = [0, block.text.length];
                while (low < high) {
                    const middle = (low + high) >> 1;
                    const place = at(middle);
                    if (place?.page !== undefined && after(place)) {
                        high = middle;
                    } else {
                        low = middle + 1;
                    }
                }
                const place = at(low);
                return place?.page === undefined ? null : { id: block.id, offset: low, down: this.top(place.page) + place.y * k - from };
            }
        }
        return null;
    }

    /** Scroll so that what `inView` kept stands where it stood in the window, laying out the pages up to it first. */
    showAgain(kept) {
        if (!kept) {
            return;
        }
        const placed = () => (kept.caret ? this.state.caret : this.ask('blocks', { ref: kept.id, offset: kept.offset })?.[0]);
        const down = (place) => this.top(place.page) + (place.y * this.scale) / AU - kept.down;
        let place = placed();
        // The pages under it are made too, or the window could not scroll as far.
        while (!this.state.complete && (place?.page === undefined || this.top(this.state.pages) < down(place) + this.host.clientHeight)) {
            if (this.send(new Request().layout(8)).gaveUp) {
                break;
            }
            place = placed();
        }
        if (place?.page !== undefined) {
            this.host.scrollTop = Math.max(0, down(place));
            this.draw();
        }
    }

    /** How far down the first page starts because a cover stands before it. */
    get lead() {
        return this.cover ? this.pageHeight + this.gap : 0;
    }

    /**
     * A picture shown as a sheet of its own before the first page — the cover the application keeps
     * for its documents — or nothing for none. It is no part of the document.
     */
    setCover(src) {
        this.cover = src || null;
        this.draw();
    }

    /**
     * A picture drawn behind every page, over the whole sheet — the paper the application's documents
     * are written on — or nothing for none. It is no part of the document.
     */
    setBackdrop(src) {
        this.backdrop = src || null;
        for (const entry of this.shown.values()) {
            entry.drawn = '';
        }
        this.draw();
    }

    /** Show the cover's sheet, or take it away. */
    placeCover() {
        if (!this.cover) {
            this.coverSheet?.remove();
            this.coverSheet = null;
            return;
        }
        if (!this.coverSheet) {
            this.coverSheet = this.host.ownerDocument.createElement('div');
            this.coverSheet.className = 'ed-page ed-cover';
            this.coverSheet.append(this.host.ownerDocument.createElement('img'));
            this.pages.append(this.coverSheet);
        }
        const [picture] = this.coverSheet.children;
        const address = this.resolve(this.cover);
        if (picture.getAttribute('src') !== address) {
            picture.setAttribute('src', address);
        }
        picture.style.cssText = 'width:100%;height:100%;object-fit:cover;display:block';
        this.coverSheet.style.top = `${this.topGap}px`;
        this.coverSheet.style.width = `${this.pageWidth}px`;
        this.coverSheet.style.height = `${this.pageHeight}px`;
    }

    /** As wide as the widest page, in the window's pixels: pages narrower than it stand in its middle. */
    get pageWidth() {
        return (this.sheets ? this.widest : this.sheet.width) * this.scale;
    }

    /** As tall as a page of the document's own sheet, in the window's pixels. */
    get pageHeight() {
        return this.sheet.height * this.scale;
    }

    /**
     * Learn each page's sheet where the document has sections, whose pages may be of other sizes
     * (ADR 0068); where it has none every page is on the document's own.
     */
    onSheets(sections) {
        if (!sections) {
            this.sheets = null;
            return;
        }
        const told = JSON.parse(this.engine.page_sheets());
        this.sheets = told.map((one) => ({ ...one, width: one.width / AU, height: one.height / AU }));
        this.widest = this.sheets.length ? Math.max(...this.sheets.map((one) => one.width)) : this.sheet.width;
        // How far down each page starts, in points, the gaps left out.
        this.downs = [0];
        for (const one of this.sheets) {
            this.downs.push(this.downs[this.downs.length - 1] + one.height);
        }
    }

    /** The sheet a page is on, in points: its section's, or the document's own. */
    sheetOf(page) {
        return this.sheets?.[page] ?? this.sheet;
    }

    /** How wide and how tall a page is shown, in the window's pixels. */
    pageSize(page) {
        const sheet = this.sheetOf(page);
        return { width: sheet.width * this.scale, height: sheet.height * this.scale };
    }

    /** How far a page stands from the left edge of the widest, in the window's pixels. */
    leftOf(page) {
        return (this.pageWidth - this.sheetOf(page).width * this.scale) / 2;
    }

    top(page) {
        const start = this.topGap + this.lead;
        if (!this.sheets) {
            return start + page * (this.pageHeight + this.gap);
        }
        const made = Math.min(Math.max(page, 0), this.sheets.length);
        const beyond = Math.max(page - made, 0) * (this.pageHeight + this.gap);
        return start + this.downs[made] * this.scale + made * this.gap + beyond;
    }

    /** Where a page starts down the pages, in the window's pixels: what an application scrolls to. */
    pageTop(page) {
        return this.top(page);
    }

    /**
     * The page a height of the scrolled area is at, in the window's pixels: the last whose top, less
     * the gap above it, is no lower. Between `0` and the last page.
     */
    pageAt(y) {
        const last = Math.max(this.state.pages - 1, 0);
        if (!this.sheets) {
            const step = this.pageHeight + this.gap;
            return Math.min(Math.max(Math.floor((y - this.topGap - this.lead + this.gap) / step), 0), last);
        }
        let [low, high] = [0, last];
        while (low < high) {
            const middle = Math.ceil((low + high) / 2);
            if (this.top(middle) - this.gap <= y) {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        return low;
    }

    /** Scroll so that the caret is in the window. */
    reveal(caret) {
        const k = this.scale / AU;
        const top = this.top(caret.page) + caret.y * k;
        const bottom = top + caret.height * k;
        const margin = 24;
        // What lies over the top of the window — a bar that looks for words — hides what is
        // under it: the caret is shown below that.
        const above = margin + (this.covered?.() ?? 0);
        if (top - above < this.host.scrollTop) {
            this.host.scrollTop = Math.max(0, top - above);
        } else if (bottom + margin > this.host.scrollTop + this.host.clientHeight) {
            this.host.scrollTop = bottom + margin - this.host.clientHeight;
        }
    }

    /** Give the scrolled area the size of all the pages. */
    size() {
        this.pages.style.width = `${this.pageWidth}px`;
        // While pages are made again after a change there are fewer of them for a moment: the
        // area keeps its height till all are there, so a window near the end is not pulled up.
        const tall = this.top(this.state.pages);
        this.tall = this.state.complete ? tall : Math.max(tall, this.tall ?? 0);
        this.pages.style.height = `${this.tall}px`;
    }

    /** Show the pages in the window, and only those. */
    draw() {
        this.inks = null;
        const { pages } = this.state;
        this.size();
        const step = this.pageHeight + this.gap;
        const from = this.host.scrollTop - this.lead;
        const first = this.sheets ? this.pageAt(this.host.scrollTop) : Math.max(0, Math.floor((from - this.topGap) / step));
        const last = this.sheets ? this.pageAt(this.host.scrollTop + this.host.clientHeight) : Math.min(pages - 1, Math.floor((from + this.host.clientHeight) / step));
        this.placeCover();
        for (const [page, entry] of this.shown) {
            if (page < first || page > last) {
                entry.main.width = entry.front.width = 0;
                entry.element.remove();
                this.shown.delete(page);
            }
        }
        for (let page = first; page <= last; page += 1) {
            this.drawPage(page);
        }
        this.placeInput();
        this.placeHandles();
        this.placeFrame();
        this.placeFields();
        this.placeChips();
        this.placePrinted();
    }

    /**
     * The picture last pressed on has a frame round it, with a handle at each corner to draw it
     * larger or smaller by, as a field's (one kept as it is: none).
     */
    placeFrame() {
        const found = this.pictured && this.editable && !this.grab ? this.pictureHeld() : null;
        // Where the text is not written, a page kept as it is (a PDF's) is no thing to pick.
        if (!found || found.page === undefined || (found.locked && this.without.includes('editing'))) {
            this.frame?.remove();
            this.frame = null;
            return;
        }
        if (!this.frame) {
            this.frame = this.host.ownerDocument.createElement('div');
            this.frame.className = 'ed-frame';
            for (const at of ['nw', 'ne', 'sw', 'se']) {
                const handle = this.host.ownerDocument.createElement('i');
                handle.dataset.at = at;
                handle.addEventListener('pointerdown', (event) => {
                    const held = this.pictureHeld();
                    if (!held || held.locked) {
                        return;
                    }
                    event.preventDefault();
                    event.stopPropagation();
                    const sides = [at.includes('w') ? -1 : 1, at.includes('n') ? -1 : 1];
                    this.grab = { field: held, picture: true, corner: true, sides, index: held.index, from: [event.clientX, event.clientY], moved: false, page: held.page };
                    handle.setPointerCapture(event.pointerId);
                });
                this.frame.append(handle);
            }
            this.pages.append(this.frame);
        }
        const spot = this.spot(found);
        const k = this.scale / AU;
        this.frame.classList.toggle('ed-kept', found.locked === true);
        this.frame.classList.toggle('ed-floats', found.floats === true);
        Object.assign(this.frame.style, { left: `${spot.left}px`, top: `${spot.top}px`, width: `${found.width * k}px`, height: `${found.height * k}px` });
    }

    /**
     * What is picked by a finger has a handle at each end, hanging under the line: a finger takes hold
     * of one and draws that end to where it wants it. A mouse needs none and is shown none.
     */
    placeHandles() {
        const found = this.touching ? ends(this.engine.ends()) : null;
        if (!found) {
            // A handle drawn across the other end leaves nothing picked for a moment: the finger
            // still holds it, and it stays until the finger lets go.
            if (this.handle) {
                return;
            }
            for (const handle of this.handles) {
                handle.remove();
            }
            this.handles = [];
            this.menu?.remove();
            if (this.touchTold) {
                this.touchTold = null;
                this.onTouchMenu?.(null);
            }
            return;
        }
        const doc = this.host.ownerDocument;
        const k = this.scale / AU;
        // Each hangs under its end and away from the other, so that two near ends can both be held.
        const [kept, moving] = found;
        const sameLine = kept.page === moving.page && kept.y === moving.y;
        const keptFirst = sameLine ? kept.x <= moving.x : kept.page < moving.page || (kept.page === moving.page && kept.y < moving.y);
        found.forEach((end, which) => {
            let handle = this.handles[which];
            if (!handle) {
                handle = doc.createElement('div');
                handle.className = 'ed-handle';
                handle.dataset.end = which === 0 ? 'kept' : 'moving';
                handle.addEventListener('pointerdown', (event) => this.handleDown(event, which));
                handle.addEventListener('pointermove', (event) => this.handleMove(event));
                for (const over of ['pointerup', 'pointercancel']) {
                    handle.addEventListener(over, () => {
                        this.handle = null;
                        this.placeHandles();
                    });
                }
                this.handles[which] = handle;
                this.pages.append(handle);
            }
            handle.dataset.end = which === 0 ? 'kept' : 'moving';
            handle.classList.toggle('ed-left', (which === 0) === keptFirst);
            handle.style.left = `${this.leftOf(end.page) + end.x * k}px`;
            handle.style.top = `${this.top(end.page) + (end.y + end.height) * k}px`;
        });
        this.placeMenu(found);
    }

    /** What the finger's menu does: `copy`, `cut`, `paste` or `all` (pick everything). */
    touchDo(name) {
        const does = {
            copy: () => this.toClipboard(),
            cut: async () => {
                await this.toClipboard();
                this.send(new Request().run('delete-backward'), true);
            },
            paste: () => this.fromClipboard(),
            all: () => this.send(new Request().press(MOTION.docStart, false).press(MOTION.docEnd, true)),
        };
        return does[name]?.();
    }

    /**
     * Beside what a finger picked stands a small menu, above its first line: copy, cut, paste, and
     * pick everything. A finger has no keys for these. Its words are the application's to say
     * (`options.words`); the clipboard is the browser's, which may ask the user before it is read.
     */
    placeMenu(found) {
        // An application that draws the menu itself is told where the picked text's first line stands.
        if (this.onTouchMenu) {
            const upper = found[0].page < found[1].page || (found[0].page === found[1].page && found[0].y <= found[1].y) ? found[0] : found[1];
            const said = `${upper.page}:${upper.x}:${upper.y}:${upper.height}`;
            if (said !== this.touchTold) {
                this.touchTold = said;
                this.onTouchMenu({ page: upper.page, x: upper.x, y: upper.y, height: upper.height });
            }
            return;
        }
        if (!this.menu) {
            const doc = this.host.ownerDocument;
            this.menu = doc.createElement('div');
            this.menu.className = 'ed-menu';
            for (const name of ['copy', 'cut', 'paste', 'all']) {
                const run = () => this.touchDo(name);
                const button = doc.createElement('button');
                button.type = 'button';
                button.dataset.does = name;
                button.textContent = this.words[name];
                // The finger's press must not put the caret elsewhere or take the keyboard away.
                button.addEventListener('pointerdown', (event) => {
                    event.preventDefault();
                    event.stopPropagation();
                });
                // It does its work as the finger lifts: a browser tells no click of a press so kept.
                button.addEventListener('pointerup', (event) => {
                    event.stopPropagation();
                    Promise.resolve(run()).catch(() => {});
                });
                this.menu.append(button);
            }
        }
        const k = this.scale / AU;
        const upper = found[0].page < found[1].page || (found[0].page === found[1].page && found[0].y <= found[1].y) ? found[0] : found[1];
        // Put again where it already stands, it would lose the press a finger has begun on it.
        if (this.menu.parentNode !== this.pages) {
            this.pages.append(this.menu);
        }
        const left = Math.min(Math.max(this.leftOf(upper.page) + upper.x * k - this.menu.offsetWidth / 2, 4), this.pageWidth - this.menu.offsetWidth - 4);
        this.menu.style.left = `${left}px`;
        this.menu.style.top = `${Math.max(this.top(upper.page) + upper.y * k - this.menu.offsetHeight - 8, 0)}px`;
    }

    /** Put what is picked on the clipboard, as words and — where the browser takes it — with its looks. */
    async toClipboard() {
        const [text, html] = [this.engine.picked_text(), this.engine.picked_html()];
        try {
            const kinds = { 'text/plain': new Blob([text], { type: 'text/plain' }), 'text/html': new Blob([html], { type: 'text/html' }) };
            await navigator.clipboard.write([new ClipboardItem(kinds)]);
        } catch {
            await navigator.clipboard.writeText(text);
        }
    }

    /** Put what the clipboard holds in at the caret: with its looks where it has them, else — or `plain` — its words. */
    async fromClipboard({ plain = false } = {}) {
        try {
            for (const item of plain ? [] : await navigator.clipboard.read()) {
                if (item.types.includes('text/html')) {
                    const html = await (await item.getType('text/html')).text();
                    if (this.bring(html)) {
                        return;
                    }
                }
            }
        } catch {
            // A browser that hands over words only.
        }
        this.insert(await navigator.clipboard.readText());
    }

    /** A finger takes hold of a handle: the end it stands at is the one that moves from now on. */
    handleDown(event, which) {
        event.preventDefault();
        event.stopPropagation();
        clearTimeout(this.holding);
        const found = ends(this.engine.ends());
        if (!found) {
            return;
        }
        const end = found[which];
        // The finger is under the line; what it points at is the middle of the line above it.
        const box = this.pages.getBoundingClientRect();
        const k = this.scale / AU;
        const at = [box.left + this.leftOf(end.page) + end.x * k, box.top + this.top(end.page) + (end.y + end.height / 2) * k];
        this.handle = { dx: event.clientX - at[0], dy: event.clientY - at[1] };
        event.currentTarget.setPointerCapture(event.pointerId);
        if (which === 0) {
            this.send(new Request().turn());
        }
    }

    handleMove(event) {
        if (!this.handle) {
            return;
        }
        event.preventDefault();
        this.handle.at = { clientX: event.clientX - this.handle.dx, clientY: event.clientY - this.handle.dy };
        this.handle.finger = event.clientY;
        this.aimHandle();
        this.creep();
    }

    aimHandle() {
        const { page, x, y } = this.place(this.handle.at);
        this.send(new Request().click(page, x, y, true));
    }

    /**
     * A handle held near the window's upper or lower edge: the window scrolls under the finger for as
     * long as it is held there, and the end follows, so more can be picked than the window shows.
     */
    creep() {
        if (this.creeping) {
            return;
        }
        const step = () => {
            this.creeping = 0;
            if (!this.handle?.at) {
                return;
            }
            const box = this.host.getBoundingClientRect();
            const near = 48;
            const way = this.handle.finger > box.bottom - near ? 1 : this.handle.finger < box.top + near ? -1 : 0;
            if (way === 0) {
                return;
            }
            const before = this.host.scrollTop;
            this.host.scrollTop = before + way * 10;
            if (this.host.scrollTop !== before) {
                this.aimHandle();
            }
            this.creeping = requestAnimationFrame(step);
        };
        this.creeping = requestAnimationFrame(step);
    }

    entry(page) {
        let entry = this.shown.get(page);
        if (!entry) {
            const doc = this.host.ownerDocument;
            const element = doc.createElement('div');
            element.className = 'ed-page';
            element.dataset.page = String(page);
            const main = doc.createElement('canvas');
            const front = doc.createElement('canvas');
            // What the pages show is told by the field that takes the keys, not by their pictures.
            main.setAttribute('aria-hidden', 'true');
            front.setAttribute('aria-hidden', 'true');
            front.className = 'ed-front';
            element.append(main, front);
            this.pages.append(element);
            entry = { element, main, front, drawn: '', digest: '', items: [] };
            this.shown.set(page, entry);
        }
        const { width, height } = this.pageSize(page);
        entry.element.style.top = `${this.top(page)}px`;
        entry.element.style.left = `${this.leftOf(page)}px`;
        entry.element.style.width = `${width}px`;
        entry.element.style.height = `${height}px`;
        return entry;
    }

    // Keep at least two samples per point at normal zoom on standard-density monitors.
    // Cap the extra work at 2x per axis. A high-DPI screen already supplies those samples.
    pageRatio(page) {
        const density = Math.max(window.devicePixelRatio || 1, Math.min(2, 2 / this.scale));
        // A 400% A4 page at 2x otherwise allocates over 400 MB for its two layers.
        const { width, height } = this.pageSize(page);
        return Math.min(density, Math.sqrt(16_000_000 / (width * height)), 8192 / Math.max(width, height));
    }

    drawPage(page) {
        const entry = this.entry(page);
        const ratio = this.pageRatio(page);
        const size = this.pageSize(page);
        const width = Math.round(size.width * ratio);
        const height = Math.round(size.height * ratio);
        const digest = signature(this.engine.digests(page, 1));
        const marks = this.engine.overlay(page);
        // Drawn again only when what the page shows, its marks, the others' names or its size differ.
        const paper = this.backdrop ? this.picture(this.backdrop) : null;
        // Text being composed has a line under it, from where composing began to the caret, while
        // both stand on one line.
        const { caret } = this.state;
        const under = this.under;
        const lined = under && caret && under.page === page && caret.page === page && under.y === caret.y && under.x !== caret.x;
        // Words that say what to write, in grey, while the document has nothing in it.
        const empty = page === 0 && this.placeholder && caret?.page === 0 && this.engine.is_empty() ? this.placeholder : '';
        // Or, in any empty paragraph the caret stands in, what can be done there.
        const here = !empty && this.hint && caret?.page === page && this.focused && this.editable && this.engine.at_empty() ? this.hint : '';
        const hint = empty || here;
        const hinted = hint ? `${hint}@${caret.x},${caret.y}` : '';
        // A field picked whole is framed, not coloured as picked text; what is carried is shown faint where it was.
        const whole = this.pictured && this.editable ? this.pictureHeld() : this.fieldPicked();
        const faded = (this.faded ?? []).filter((box) => box.page === page);
        // The colour of what is picked and of the caret, where the page's CSS says them.
        const [pickedInk, caretInk] = [this.cssColor('--ed-selection'), this.cssColor('--ed-caret')];
        // Cells picked whole may have a colour of their own; else as picked text.
        const selectedText = this.cssColor('--ed-selection-text');
        const cellsInk = this.cssColor('--ed-cells-picked') || pickedInk || PICKED_INK;
        const stamp = `${this.scale} ${pickedInk} ${selectedText} ${caretInk} ${cellsInk} ${width}x${height} ${digest} ${signature(marks)} ${this.focused} ${this.othersStamp} ${this.backdrop} ${paper?.ready} ${lined ? `${under.x}-${caret.x}` : ''} ${hinted} ${whole?.id ?? whole?.index ?? ''} ${JSON.stringify(faded)} ${this.dressed?.stamp ?? ''}`;
        if (entry.drawn === stamp) {
            return;
        }
        entry.drawn = stamp;
        if (entry.digest !== digest) {
            entry.digest = digest;
            entry.items = list(this.engine.page(page));
        }
        const { behind, front } = overlay(marks);
        // Cell and text backgrounds belong to the document. Paint the local selection above
        // them, never behind them. Remote marks still use their own colours and ordering.
        const selection = [], cells = [], underlay = [];
        for (const item of behind) {
            if (item.fill === PICKED_INK) {
                if (!whole) selection.push({ ...item, fill: pickedInk || PICKED_INK });
            } else if (item.fill === CELLS_INK) {
                cells.push({ ...item, fill: cellsInk });
            } else {
                underlay.push(item);
            }
        }
        if (caretInk) {
            for (const item of front) {
                if (item.fill === CARET_INK) {
                    item.fill = caretInk;
                }
            }
        }
        const { items } = entry;
        for (const canvas of [entry.main, entry.front]) {
            if (canvas.width !== width || canvas.height !== height) {
                canvas.width = width;
                canvas.height = height;
            }
        }
        const k = (this.scale * ratio) / AU;
        const main = pageContext(entry.main);
        main.setTransform(1, 0, 0, 1, 0, 0);
        main.fillStyle = '#fff';
        main.fillRect(0, 0, width, height);
        if (paper?.ready) {
            main.drawImage(paper.element, 0, 0, width, height);
        }
        this.paint(main, underlay, k);
        // During repagination only this sheet is needed. Do not copy every
        // field's settings and image data for an intermediate drawing.
        const known = this.state.complete || this.known
            ? this.fieldPositions()
            : this.ask('fields', { 'on-page': page, geometry: true }) ?? [];
        const fields = known.filter((field) => field.page === page);
        this.roundFields(fields, items);
        this.dressFields(fields, items);
        this.paint(main, items, k);
        this.paint(main, cells, k);
        this.paint(main, selection, k);
        if (selection.length && selectedText) {
            // Clip at the real selection edges, including partial ligatures and mixed-direction runs.
            main.save();
            main.setTransform(k, 0, 0, k, 0, 0);
            main.beginPath();
            for (const box of selection) {
                main.rect(box.x, box.y, box.width, box.height);
            }
            main.clip();
            this.paint(main, items, k, selectedText);
            this.paint(main, items.filter(item => item.image !== undefined), k);
            main.restore();
        }
        if (faded.length) {
            main.setTransform(1, 0, 0, 1, 0, 0);
            main.fillStyle = `rgb(255 255 255 / ${1 - this.fadedTo})`;
            for (const box of faded) {
                main.fillRect(box.x * k, box.y * k, box.width * k, box.height * k);
            }
        }
        this.nameOthers(main, page, k, ratio);
        if (hint) {
            main.setTransform(1, 0, 0, 1, 0, 0);
            main.fillStyle = '#adb5bd';
            main.font = `${caret.height * k * 0.72}px system-ui, sans-serif`;
            main.textBaseline = 'alphabetic';
            // From the caret on: to the left of it on a sheet that starts at the right.
            const fromRight = caret.x * k > width / 2;
            main.textAlign = fromRight ? 'right' : 'left';
            main.direction = fromRight ? 'rtl' : 'ltr';
            main.fillText(hint, caret.x * k, (caret.y + caret.height * 0.78) * k);
        }
        if (lined) {
            const thick = Math.max(1, Math.round(ratio));
            main.setTransform(1, 0, 0, 1, 0, 0);
            main.fillStyle = '#212529';
            main.fillRect(Math.min(under.x, caret.x) * k, Math.round((caret.y + caret.height) * k) - thick, Math.abs(caret.x - under.x) * k, thick);
        }
        const top = entry.front.getContext('2d');
        top.setTransform(1, 0, 0, 1, 0, 0);
        top.clearRect(0, 0, width, height);
        if (this.focused && !this.caretHidden && !whole) {
            this.paint(top, front, k);
        }
        // Start the blink over, so that a caret that just moved is seen.
        entry.front.classList.remove('ed-blink');
        void entry.front.offsetWidth;
        entry.front.classList.add('ed-blink');
    }

    get focused() {
        return this.host.ownerDocument.activeElement === this.input;
    }

    /** `k`: canvas pixels per 1/64 point. */
    paint(context, items, k, textInk = null) {
        for (const item of items) {
            if (textInk && (item.fill || item.image !== undefined)) {
                continue;
            }
            if (item.image !== undefined) {
                const picture = this.picture(item.image);
                context.setTransform(k, 0, 0, k, 0, 0);
                if (picture.ready) {
                    // A picture keeps its own shape inside its box, in its middle, as the PDF draws it.
                    const [iw, ih] = [picture.element.naturalWidth || item.width, picture.element.naturalHeight || item.height];
                    const fit = Math.min(item.width / iw, item.height / ih);
                    const [w, h] = [iw * fit, ih * fit];
                    const x = item.x + (item.width - w) / 2;
                    const y = item.y + (item.height - h) / 2;
                    if (!magnified(context, picture.element, x * k, y * k, w * k, h * k)) {
                        context.imageSmoothingQuality = 'high';
                        context.drawImage(picture.element, x, y, w, h);
                    }
                } else {
                    // Until it arrives, or if it never does, its place is shown.
                    context.fillStyle = '#eef0f2';
                    context.fillRect(item.x, item.y, item.width, item.height);
                }
                continue;
            }
            context.fillStyle = textInk ?? item.fill ?? item.color;
            if (item.fill && item.round && context.roundRect) {
                context.setTransform(k, 0, 0, k, 0, 0);
                context.beginPath();
                context.roundRect(item.x, item.y, item.width, item.height, Math.min(item.round, item.height / 2, item.width / 2));
                context.fill();
                continue;
            }
            if (item.fill) {
                context.setTransform(k, 0, 0, k, 0, 0);
                context.fillRect(item.x, item.y, item.width, item.height);
                continue;
            }
            const font = this.font(item);
            const size = (k * item.size) / font.unitsPerEm;
            // A family with no bold or italic file is drawn from the file it has, as a browser
            // does: heavier is a line around each glyph, slanted is the run leaning about its
            // baseline. The PDF writer does the same with the same numbers.
            const lean = font.slanted ? SLANT : 0;
            if (font.heavy) {
                context.strokeStyle = textInk ?? item.color;
                context.lineJoin = 'round';
                context.lineWidth = font.unitsPerEm * HEAVIER;
            }
            for (let n = 0; n < item.count; n += 1) {
                const path = font.paths.get(item.ids[n * 3]);
                const x = k * (item.x + item.at[n * 3 + 1] - lean * item.at[n * 3 + 2]);
                const y = k * (item.y + item.at[n * 3 + 2]);
                if (font.heavy && fineStroke(context, path, font.bounds.get(item.ids[n * 3]), size, lean, x, y)) continue;
                context.setTransform(size, 0, lean * size, -size, glyphOrigin(x), y);
                context.fill(path);
                if (font.heavy) {
                    context.stroke(path);
                }
            }
        }
    }

    /** A picture by where it is fetched from, fetched once; the pages are drawn again when it arrives. */
    picture(src) {
        let picture = this.images.get(src);
        if (!picture) {
            picture = { element: new Image(), ready: false };
            this.images.set(src, picture);
            // Only from the web, from the server this page came from, or a picture written into the
            // document itself that is only a picture, as the engine also insists.
            const inside = /^data:image\/(png|jpeg|gif|webp);base64,[A-Za-z0-9+/=]+$/i;
            if (/^(https?:\/\/|\/(?!\/))/i.test(src) || inside.test(src)) {
                picture.element.onload = () => {
                    picture.ready = true;
                    for (const entry of this.shown.values()) {
                        entry.drawn = '';
                    }
                    this.draw();
                };
                picture.element.src = this.resolve(src);
            }
        }
        return picture;
    }

    /** The shapes of a run's glyphs, asked of the engine once per glyph. */
    font(item) {
        let font = this.fonts.get(item.font.key);
        if (!font) {
            font = { unitsPerEm: 1000, paths: new Map(), heavy: false, slanted: false };
            this.fonts.set(item.font.key, font);
            // What is added when it is drawn: 1 heavier, 2 slanted.
            const asked = new Request();
            item.font.words.forEach((word) => asked.word(word));
            const look = this.engine.font_look?.(asked.encode()) ?? 0;
            font.heavy = (look & 1) !== 0;
            if (font.heavy) font.bounds = new Map();
            font.slanted = (look & 2) !== 0;
        }
        const missing = new Set();
        for (let n = 0; n < item.count; n += 1) {
            if (!font.paths.has(item.ids[n * 3])) {
                missing.add(item.ids[n * 3]);
            }
        }
        if (missing.size > 0) {
            const request = new Request();
            item.font.words.forEach((word) => request.word(word));
            missing.forEach((id) => request.word(id));
            font.unitsPerEm = outlines(this.engine.outlines(request.encode()), missing, font.paths, font.bounds);
        }
        return font;
    }

    /** Keep the unseen text field at the caret: the browser opens keyboards and word lists beside it. */
    placeInput() {
        const { caret } = this.state;
        if (!caret) {
            return;
        }
        const k = this.scale / AU;
        this.input.style.left = `${this.leftOf(caret.page) + caret.x * k}px`;
        this.input.style.top = `${this.top(caret.page) + caret.y * k}px`;
        this.input.style.fontSize = `${caret.height * k}px`;
    }

    /**
     * Do several things as one step to take back: everything `work` runs — commands, whatever it
     * calls of this view — is undone by one press, and done again by one. Answers what `work` did.
     */
    /**
     * Do `work` as part of the step taken last, so that one step takes both back: what an
     * application adds to what was just done, such as the colour of a field the user put in.
     */
    amend(work) {
        const mark = Math.max(this.engine.steps() - 1, 0);
        try {
            return work();
        } finally {
            this.engine.join_since(mark);
        }
    }

    together(work) {
        const mark = this.engine.steps();
        try {
            return work();
        } finally {
            this.engine.join_since(mark);
        }
    }

    /**
     * Put something in at a place of a page: the caret goes there and the command `name` is run with
     * `args`. A field (`insert-field`) is given a name of its own where it has none, and with
     * `float` it floats with its corner at the place, where otherwise it stands in the line. What a
     * drop of `DRAGGED` does; for an application that takes drags another way, the same by hand.
     */
    putAt(page, x, y, { name, args = {}, float = false }) {
        this.send(new Request().click(page, x, y, false));
        const field = name === 'insert-field';
        const given = field && !args.id ? { ...args, id: fresh() } : args;
        if (!field || !float) {
            return this.run(name, given, { still: true });
        }
        // It is put in at the corner of its block, seen there, and taken the rest of the way: one
        // step to take back.
        return this.together(() => {
            const done = this.run(name, { ...given, x: 0, y: 0 }, { still: true });
            const where = () => (this.ask('fields') ?? []).find((other) => other.id === given.id);
            const first = where();
            if (first && first.page === page) {
                // Its box stands centred on the place, wholly on its sheet.
                const keep = (value, most) => Math.min(Math.max(value, 0), Math.max(most, 0));
                const sheet = this.sheetOf(page);
                this.shift(given.id, keep(x - first.width / 2, sheet.width * AU - first.width), keep(y - first.height / 2, sheet.height * AU - first.height));
            }
            return done;
        });
    }

    /** The whole document as HTML — its looks, titles, lists, tables — as it reads now. */
    html() {
        return this.engine.html();
    }

    /** The whole document as the editor CLM used before stored one: `{ type: 'doc', attrs, content }`. */
    old() {
        return JSON.parse(this.engine.old_json());
    }

    /**
     * The whole document as words alone: a block a line, a table's row a line with tabs between
     * its cells. With `between`, that stands between two lines in place of the line's end — a
     * line broken inside a block is two lines too.
     */
    text({ between = '\n' } = {}) {
        const words = this.engine.text();
        return between === '\n' ? words : words.split('\n').join(between);
    }

    /**
     * The two ends of what is picked, each `{ page, x, y, height }` in 1/64 point — the end that
     * stays first, then the one that moves — or null where nothing is: what a menu over picked text
     * is placed by.
     */
    picked() {
        return ends(this.engine.ends());
    }

    /**
     * Where a place of a page stands inside `view.pages`, in its pixels: `{ left, top }` for
     * something an application puts over the pages (as a child of `view.pages`, placed absolutely).
     */
    spot({ page, x, y }) {
        const k = this.scale / AU;
        return { left: this.leftOf(page) + x * k, top: this.top(page) + y * k };
    }

    /**
     * Where what a record of `ask` tells of stands in the window: `{ left, top, width, height }`
     * in the window's pixels, from the record's `page`, `x`, `y`, `width`, `height` — a field's
     * box, a picture's, a cell's; a block's record is the start of its first line, with no width.
     * `null` for a record whose page is not made. What an application anchors its own boxes to.
     */
    boxOf(record) {
        if (!record || !Number.isInteger(record.page) || record.page < 0 || record.page >= this.state.pages) {
            return null;
        }
        const k = this.scale / AU;
        const pages = this.pages.getBoundingClientRect();
        const { left, top } = this.spot(record);
        return { left: pages.left + left, top: pages.top + top, width: (record.width ?? 0) * k, height: (record.height ?? 0) * k };
    }

    /** Where on which page a pointer is, in 1/64 point. */
    place(event) {
        const box = this.pages.getBoundingClientRect();
        const y = event.clientY - box.top - this.lead;
        const page = this.pageAt(y + this.lead);
        const k = AU / this.scale;
        return {
            page,
            x: Math.round((event.clientX - box.left - this.leftOf(page)) * k),
            y: Math.round((y + this.lead - this.top(page)) * k),
        };
    }

    /** How many clicks in a row this one makes: soon after the last and in the same place. */
    clicks(event) {
        const last = this.lastClick;
        const again =
            last &&
            event.timeStamp - last.time < 500 &&
            Math.abs(event.clientX - last.x) < 5 &&
            Math.abs(event.clientY - last.y) < 5;
        // A fourth click and those after it are a third: the block stays picked.
        const count = again ? Math.min(last.count + 1, 3) : 1;
        this.lastClick = { time: event.timeStamp, x: event.clientX, y: event.clientY, count };
        return count;
    }

    pointerDown(event) {
        this.linkBox(null);
        this.tour = null;
        this.pressed = [event.clientX, event.clientY];
        if (event.button !== 0) {
            return;
        }
        // Handles are for fingers: shown after a touch, gone again when a mouse takes over.
        this.touching = event.pointerType === 'touch';
        event.preventDefault();
        this.focus();
        const { page, x, y } = this.place(event);
        // A field's box is taken hold of: by its corner to make it larger or smaller, and one that
        // floats anywhere else to move it. Let go where it was taken, it was only clicked.
        // The edge between two columns of a table is taken hold of to make the column wider or narrower.
        const edge = this.edgeAt(page, x, y);
        if (edge) {
            this.grab = { edge, from: [event.clientX, event.clientY], moved: false, page };
            this.pages.style.cursor = edge.row ? 'row-resize' : 'col-resize';
            this.pages.setPointerCapture(event.pointerId);
            return;
        }
        const near = (GRIP * AU) / this.scale;
        const atCorner = (box) => x > box.x + box.width - near && y > box.y + box.height - near;
        // A picture in its line is taken hold of by its lower corner to make it larger or smaller.
        const inside = (box) => box.page === page && x >= box.x && x <= box.x + box.width && y >= box.y && y <= box.y + box.height;
        // The pictures of the page pressed on, each with its number among the document's; the one
        // pressed on is the one a menu about pictures is about, until something else is pressed.
        const pictures = this.imagesOn(page);
        const pressed = pictures.find(inside);
        this.pictured = pressed ? { index: pressed.index, src: pressed.src ?? null } : null;
        if (pressed && !event.shiftKey) {
            this.clicked = null;
            if (!pressed.locked && this.editable) {
                const corner = atCorner(pressed) && x > pressed.x + pressed.width * 0.7 && y > pressed.y + pressed.height * 0.7;
                const inline = !corner && !this.without.includes('editing');
                if (corner || inline || pressed.floats) {
                    const start = this.boxOf(pressed);
                    this.grab = { field: pressed, picture: true, index: pressed.index, corner, inline, page,
                        from: [event.clientX, event.clientY], at: [start.left, start.top],
                        hold: [x - pressed.x, y - pressed.y], moved: false };
                    this.pages.setPointerCapture(event.pointerId);
                    return;
                }
            }
            if (!pressed.floats) {
                this.pickPicture(pressed);
                return;
            }
        }
        const held = this.fieldAt(page, x, y);
        // A field whose words flow with its line has no box to take by a corner.
        const corner = held && !held.flows && atCorner(held) && x > held.x + held.width * 0.7 && y > held.y + held.height * 0.7;
        // Where the document may be written, a field in its line is taken hold of too: drawn along
        // the text it goes where it is let go, drawn off the text it floats there.
        const movable = held && !held.floats && this.editable && !this.without.includes('editing') && !event.shiftKey;
        if (held && (corner || held.floats || movable)) {
            const start = this.boxOf(held);
            const at = start ? [start.left, start.top] : [event.clientX, event.clientY];
            // Carried, a field that floats goes into a line let go on its words, as one in its line does.
            const carries = !corner && (!held.floats || (this.editable && !this.without.includes('editing')));
            this.grab = { field: held, corner, sides: [1, 1], inline: carries, from: [event.clientX, event.clientY], at, hold: [x - held.x, y - held.y], moved: false, page };
            this.pages.setPointerCapture(event.pointerId);
            return;
        }
        // A press on the box before a thing to tick ticks it, or unticks it.
        const box = this.editable ? this.boxAt(page, x, y) : null;
        if (box) {
            this.together(() => {
                this.send(new Request().click(page, box.x, box.y + box.height / 2, false));
                this.run('toggle-check');
            });
            return;
        }
        // A second click in the same place picks the word, a third the whole block.
        const clicks = this.clicks(event);
        if (clicks >= 2 && !event.shiftKey) {
            this.send(new Request().pick(page, x, y, clicks === 2 ? PICK.word : PICK.block));
            // Held after a second click and drawn on, the mouse picks word by word.
            if (clicks === 2 && event.pointerType !== 'touch') {
                this.dragging = 'words';
                this.pages.setPointerCapture(event.pointerId);
            }
            return;
        }
        if (event.pointerType === 'touch') {
            // A finger held where it came down picks the word under it; one lifted where it came
            // down puts the caret there; one that moves scrolls, and what is picked stays picked.
            clearTimeout(this.holding);
            this.tap = { page, x, y, extend: event.shiftKey };
            this.holding = setTimeout(() => {
                this.tap = null;
                this.send(new Request().pick(page, x, y, PICK.word));
            }, HOLD);
            return;
        }
        // A press on picked text takes hold of it: drawn elsewhere it goes there (with the command
        // key, a copy of it); let go where it was pressed, the caret goes there as after any click.
        if (!event.shiftKey && this.editable && !this.without.includes('editing') && this.aim(page, x, y)?.inside) {
            this.lifted = { from: [event.clientX, event.clientY], moved: false, page, x, y };
            this.pages.setPointerCapture(event.pointerId);
            return;
        }
        this.dragging = true;
        this.pages.setPointerCapture(event.pointerId);
        this.click(page, x, y, event.shiftKey);
        // A click with the command key on text that leads somewhere goes there.
        const address = (MAC ? event.metaKey : event.ctrlKey) ? this.look().props.link : null;
        if (address && /^(https?:\/\/|mailto:)/i.test(address)) {
            this.dragging = false;
            this.onLink(address);
        }
    }

    /** The erase key where nothing is written: the field that was clicked last goes, or the one picked. */
    eraseField(request) {
        const id = this.clicked;
        this.clicked = null;
        return request.run('remove-field', id ? { id } : {});
    }

    /** Whether a place of a page lies in the box of a block's lines. */
    inBlock(page, x, y) {
        return (this.ask('blocks') ?? []).some((block) => (block.frames ?? []).some((frame) => frame.page === page && x >= frame.x && x <= frame.x + frame.width && y >= frame.y && y <= frame.y + frame.height));
    }

    /** Whether the field clicked last floats: a click on one leaves the caret in the text, and the erase keys take the field. */
    floatClicked() {
        const id = this.clicked;
        return Boolean(id && this.editable && this.fieldsKnown().find((known) => known.id === id)?.floats);
    }

    /** Put the caret at a place of a page, and tell the application if a field's box is there. */
    click(page, x, y, extend) {
        const field = this.fieldAt(page, x, y);
        if (field && !extend) {
            // A field in its line is picked whole, as a picture is, where the document may be written; one that floats leaves the caret where it was.
            if (!field.floats && this.editable) {
                this.pickField(field.id);
            }
        } else {
            this.send(new Request().click(page, x, y, extend));
        }
        // The field last clicked: what the erase key takes away where nothing is written.
        this.clicked = field?.id ?? null;
        if (field) {
            this.dragging = false;
            this.onField(field);
        }
        // A press on text the application marked: told, the mark laid last first.
        const target = !extend && this.previewTargets?.length
            ? this.engine.preview_target(page, Math.round(x), Math.round(y))
            : 0;
        if (target) {
            const mark = this.previewTargets[target - 1];
            this.onMark(mark.group, mark);
        } else if (!extend && this.marks.size > 0) {
            for (const { group, stretch } of this.marksAt().reverse()) {
                this.onMark(group, stretch);
            }
        }
        // A press on words a comment is about: told with the comments there, the last made first.
        if (!extend && this.onComment !== EditorView.prototype.onComment) {
            const there = this.commentsAt();
            if (there.length > 0) {
                this.onComment(there);
            }
        }
    }

    /** The things to tick that start on a page, as the engine tells them, until something changes. */
    boxesOn(page) {
        this.boxes ??= new Map();
        if (!this.boxes.has(page)) {
            this.boxes.set(page, (this.ask('checks', { 'on-page': page }) ?? []).filter((item) => item.page === page));
        }
        return this.boxes.get(page);
    }

    /**
     * The thing to tick whose box a place of a page is on, if it is on one: the box stands before
     * the item's first line, at the side its lines start at.
     */
    boxAt(page, x, y) {
        const reach = 24 * AU;
        return (
            this.boxesOn(page).find((item) => {
                const across = x - item.x;
                if (y < item.y || y > item.y + item.height || Math.abs(across) > reach || Math.abs(across) < 2 * AU) {
                    return false;
                }
                // The item's words lie on one side of where they start; the box on the other. A
                // caret asked for well inside the words stands away from their start.
                const middle = Math.round(item.y + item.height / 2);
                const words = (side) => (this.aim(page, Math.round(item.x + side * 3 * reach), middle)?.x ?? item.x) !== item.x;
                const [left, right] = [words(-1), words(1)];
                return left === right || (across < 0 ? right : left);
            }) ?? null
        );
    }

    /** The pictures of a page, each with its number among the document's, until something changes. */
    imagesOn(page) {
        this.pics ??= new Map();
        if (!this.pics.has(page)) {
            this.pics.set(page, this.ask('images', { 'on-page': page }) ?? []);
        }
        return this.pics.get(page);
    }

    /** The cells of tables that start on a page, as the engine tells them, until something changes. */
    cellsOn(page) {
        this.cells ??= new Map();
        if (!this.cells.has(page)) {
            this.cells.set(page, (this.ask('cells', { 'on-page': page }) ?? []).filter((cell) => cell.page === page));
        }
        return this.cells.get(page);
    }

    /**
     * The tables ruled on a page, as they are drawn, until something changes: each with its box, the
     * place of each line across (`tops`, the last under its last row), the number of the row between
     * two of them (`rows`), the upright lines of each of those rows (`edges`), all in 1/64 point of the
     * page, and the number of the table among the cells' (`table`).
     */
    gridsOn(page) {
        const cells = this.cellsOn(page);
        if (cells.grids) {
            return cells.grids;
        }
        const told = this.engine.grids?.(page);
        const words = told ? new Int32Array(told.buffer, told.byteOffset, told.byteLength >> 2) : [0];
        const grids = [];
        let at = 1;
        const take = (count) => Array.from(words.slice(at, (at += count)));
        for (let left = words[0]; left > 0; left -= 1) {
            const [x, y, width, height, lines] = take(5);
            const tops = take(lines).map((top) => y + top);
            const rows = take(lines - 1);
            const edges = rows.map(() => take(take(1)[0]).map((edge) => x + edge + RULE / 2));
            const inside = (cell) => cell.x >= x - AU && cell.x <= x + width && cell.y >= y && cell.y <= y + height;
            const first = cells.find(inside);
            // Bilingual columns use grid geometry, without interactive table borders.
            if (!first?.parallel) grids.push({ page, x, y, width, height, tops, rows, edges, table: first?.table ?? null });
        }
        cells.grids = grids;
        return grids;
    }

    /**
     * The line of a table near a place of a page, as drawn, if there is one: a line down that ends a
     * column, with the cell whose column it ends (`cell`), the cell after it (`next`) and whether the
     * column grows as the line goes right (`grows`); or a line across under a row (`row`), with a cell
     * of that row and how tall the row is from line to line (`tall`). The nearest within six dots.
     */
    edgeAt(page, x, y) {
        const near = (EDGE_NEAR * AU) / this.scale;
        const cells = this.cellsOn(page);
        let best = null;
        for (const grid of this.gridsOn(page)) {
            const mine = cells.filter((cell) => cell.table === grid.table);
            const [top, bottom] = [grid.tops[0], grid.tops.at(-1)];
            // A table that keeps its sizes has no line to take hold of.
            if (!mine.length || mine.some((cell) => cell.locked) || x < grid.x - near || x > grid.x + grid.width + near || y < top - near || y > bottom + near) {
                continue;
            }
            // Columns run from the left unless the second stands left of the first.
            const first = mine.find((cell) => cell.col === 0);
            const second = first && mine.find((cell) => cell.row === first.row && cell.col === 1);
            const fromRight = second ? second.x < first.x : this.sheet.rtl === true;
            const end = (cell) => (fromRight ? cell.x : cell.x + cell.width);
            const start = (cell) => (fromRight ? cell.x + cell.width : cell.x);
            grid.rows.forEach((row, band) => {
                if (y < grid.tops[band] - near || y > grid.tops[band + 1] + near) {
                    return;
                }
                for (const line of grid.edges[band]) {
                    const off = Math.abs(x - line);
                    if (off > near || (best && best.off <= off)) {
                        continue;
                    }
                    // The narrowest cell of the row that ends at the line, else of any row of the table.
                    const ending = (cell) => Math.abs(end(cell) - line) <= RULE + AU;
                    const narrow = (a, b) => (!a || b.width < a.width ? b : a);
                    const cell = mine.filter((other) => other.row === row && ending(other)).reduce(narrow, null) ?? mine.filter(ending).reduce(narrow, null);
                    if (cell) {
                        const next = mine.find((other) => other.row === cell.row && Math.abs(start(other) - end(cell)) <= RULE + AU);
                        best = { off, cell, next: next ?? null, grows: fromRight ? -1 : 1, at: line, grid };
                    }
                }
            });
            if (x < grid.x - near || x > grid.x + grid.width + near) {
                continue;
            }
            grid.tops.slice(1).forEach((line, band) => {
                const off = Math.abs(y - (line + RULE / 2));
                const row = grid.rows[band];
                const cell = mine.find((other) => other.row === row);
                if (off <= near && cell && !(best && best.off <= off)) {
                    best = { off, cell, row: true, at: line + RULE / 2, tall: line - grid.tops[band], grid };
                }
            });
        }
        return best;
    }

    /**
     * A line of a table held by the mouse: the column or row is made as wide or tall as the mouse
     * says, at once, the pages following as it goes; all of it is one step to take back.
     */
    resizeEdge(event) {
        const { edge, page, from } = this.grab;
        const k = AU / this.scale;
        const [across, down] = [(event.clientX - from[0]) * k, (event.clientY - from[1]) * k];
        const { cell, next } = edge;
        let sizes;
        if (edge.row) {
            sizes = [Math.round(Math.max(ROW_LEAST * AU, edge.tall + down))];
        } else {
            const least = COLUMN_LEAST * AU;
            const most = next ? next.width - least : Infinity;
            const by = Math.round(Math.min(Math.max(edge.grows * across, least - cell.width), most));
            sizes = [Math.round(cell.width + by), next ? Math.round(next.width - by) : null];
        }
        if (this.grab.sizes?.join() === sizes.join()) {
            return;
        }
        this.grab.sizes = sizes;
        // The caret goes into the table once, where it was taken hold of; the row or column is
        // told by its number.
        const into = this.grab.mark === undefined ? new Request().click(page, cell.x + cell.width / 2, cell.y + cell.height / 2, false) : new Request();
        this.grab.mark ??= this.engine.steps();
        if (edge.row) {
            this.send(into.run('set-row-height', { height: sizes[0], row: cell.row }));
        } else {
            if (next) {
                into.run('set-column-width', { width: sizes[1], col: next.col });
            }
            this.send(into.run('set-column-width', { width: sizes[0], col: cell.col }));
        }
        this.engine.join_since(this.grab.mark);
    }

    /** Where what the mouse holds would now stand on its page, in 1/64 point. */
    grabbed(event) {
        const { field, corner, from } = this.grab;
        const k = AU / this.scale;
        const [across, down] = [(event.clientX - from[0]) * k, (event.clientY - from[1]) * k];
        const least = 10 * AU;
        if (corner && this.grab.picture) {
            // A picture keeps its shape as its corner is drawn, and is never smaller than thirty
            // points across; with the shift key it is drawn to any shape. The corner across from
            // the one that is held stays where it is.
            const [sx, sy] = this.grab.sides ?? [1, 1];
            const width = Math.max(30 * AU, field.width + sx * across);
            const height = event.shiftKey ? Math.max(least, field.height + sy * down) : (width * field.height) / field.width;
            return { x: sx < 0 ? field.x + field.width - width : field.x, y: sy < 0 ? field.y + field.height - height : field.y, width, height, across, down };
        }
        if (corner) {
            // A field is no narrower than a few letters and no larger than a good part of a page.
            // Only words and what is drawn — a signature, initials, a stamp — are made taller;
            // a stamp and initials keep their shape.
            // The corner across from the one held stays where it is.
            const drawn = ['signature', 'initials', 'stamp'].includes(field.type);
            const [sx, sy] = this.grab.sides ?? [1, 1];
            const least = FIELD_LEAST[field.type] ?? FIELD_LEAST.words;
            let width = Math.min(FIELD_MOST[0], Math.max(least[0], field.width + sx * across));
            let height = field.type === 'text' || drawn ? Math.min(FIELD_MOST[1], Math.max(least[1], field.height + sy * down)) : field.height;
            if (field.type === 'stamp' || field.type === 'initials') {
                // At its least it is as small as the old page let it be either way, its shape given up there.
                height = Math.min(FIELD_MOST[1], (width * field.height) / field.width);
                width = Math.max(least[0], (height * field.width) / field.height);
                height = Math.max(least[1], height);
            }
            const x = sx < 0 ? field.x + field.width - width : field.x;
            const y = sy < 0 ? field.y + field.height - height : field.y;
            return { x, y, width, height, across: x - field.x, down: y - field.y };
        }
        return { x: field.x + across, y: field.y + down, width: field.width, height: field.height, across, down };
    }

    /** Show where the field held would stand, as a box of broken lines over its page. */
    showGrab(event) {
        const entry = this.shown.get(this.grab.page);
        if (!entry) {
            return;
        }
        this.ghost ??= this.host.ownerDocument.createElement('div');
        this.ghost.className = 'ed-ghost';
        const box = this.grabbed(event);
        const k = this.scale / AU;
        const px = (value) => `${value * k}px`;
        this.ghost.style.cssText = `left:${px(box.x)};top:${px(box.y)};width:${px(box.width)};height:${px(box.height)}`;
        entry.element.append(this.ghost);
    }

    cancelGrab() {
        if (!this.grab) return;
        this.grab = null;
        this.pages.style.cursor = '';
        this.ghost?.remove();
        this.carriedBox?.remove();
        this.carriedBox = null;
        this.showDrop(null);
        this.fade(null);
        this.placeFields();
        this.placeFrame();
    }

    pickPicture(image) {
        this.run('pick-block', { ref: image.block, from: image.offset, to: image.offset + 1 }, { still: true });
    }

    /** The mouse let go of a field's box: where it took it, a click; elsewhere, it is moved or made another size. */
    drop(event) {
        if (this.grab.edge) {
            cancelAnimationFrame(this.resizing ?? 0);
            this.resizing = null;
            if (this.grab.moved) {
                this.resizeEdge(event);
            }
            this.grab = null;
            this.pages.style.cursor = '';
            return;
        }
        const { field, corner, moved, page, picture, index, inline } = this.grab;
        const landing = inline && moved ? this.landing(event) : null;
        const box = inline ? null : this.grabbed(event);
        this.grab = null;
        if (this.faded) {
            this.fade(null);
        }
        this.ghost?.remove();
        this.carriedBox?.remove();
        this.carriedBox = null;
        if (inline) {
            this.showDrop(null);
            this.pages.style.cursor = '';
            if (picture) {
                if (!moved) this.pickPicture(field);
                else if (landing) this.movePicture(field, landing);
                this.placeFrame();
            } else if (!moved) {
                this.click(page, field.x + 1, field.y + 1, false);
            } else if (landing) {
                this.moveField(field, landing);
            }
            this.placeFields();
            return;
        }
        if (picture) {
            if (corner && moved) {
                // As a field's: the corner across from the one drawn stays where it is.
                this.together(() => {
                    this.run('set-image-size', { index, width: Math.round(box.width), height: Math.round(box.height) }, { still: true });
                    if (field.floats) this.shiftPicture(index, { x: box.x, y: box.y });
                });
            } else if (moved) {
                this.together(() => this.shiftPicture(index, { x: field.x + box.across, y: field.y + box.down }));
            } else {
                this.pickPicture(field);
            }
            this.placeFrame();
            return;
        }
        if (!moved) {
            this.click(page, field.x + 1, field.y + 1, false);
            return;
        }
        const whole = (value) => Math.round(value);
        if (corner && field.floats) {
            // The corner across from the one drawn stays where it is, whichever side the block's lines start at.
            this.together(() => {
                this.run('set-field', { id: field.id, width: whole(box.width), height: whole(box.height), manual: true }, { still: true });
                this.shift(field.id, box.x, box.y);
            });
            return;
        }
        if (corner) {
            this.run('set-field', { id: field.id, width: whole(box.width), height: whole(box.height), manual: true }, { still: true });
            return;
        }
        this.shift(field.id, box.x, box.y);
    }

    /**
     * Where a field in its line carried by the mouse would go: `{ at }`, the caret's place, where the
     * mouse is over words of a line; `{ float }`, its box's corner, where it is off the text — beside
     * a line's words, between blocks, in a margin. `null` where it would stay where it is.
     */
    landing(event) {
        const { field, hold } = this.grab;
        const { page, x, y } = this.place(event);
        // What floats stays on its sheet: no part of it is carried off the paper.
        const [wide, tall] = [this.sheetOf(page).width * AU, this.sheetOf(page).height * AU];
        const clamp = (value, most) => Math.round(Math.min(Math.max(value, 0), Math.max(most, 0)));
        const corner = { page, x: clamp(x - hold[0], wide - field.width), y: clamp(y - hold[1], tall - field.height) };
        // With the shift key it floats wherever it is let go; with the command key it goes into the nearest line.
        const forced = MAC ? event.metaKey : event.ctrlKey;
        const to = event.shiftKey ? null : forced ? this.aim(page, x, y) : this.overWords(page, x, y, field.id);
        if (!to) {
            return { float: corner };
        }
        const own = !field.floats && to.page === field.page && to.x >= field.x - AU && to.x <= field.x + field.width + AU && to.y < field.y + field.height && to.y + to.height > field.y;
        return own ? null : { at: to };
    }

    /**
     * Where a caret would stand at a place of a page, where the place is over a line's words — or
     * over a field in a line other than `except` —; `null` off the text: beside a line's words,
     * between blocks, in a margin.
     */
    overWords(page, x, y, except = null) {
        const to = this.aim(page, x, y);
        const near = 12 * AU;
        const beside = this.fieldAt(page, x, y);
        const along = beside && beside.id !== except && !beside.floats;
        const band = to && to.page === page && y >= to.y - near / 2 && y <= to.y + to.height + near / 2;
        // Inside a line's words the carets a little to each side stand apart, on that line, around the place.
        const [before, after] = [this.aim(page, x - 4 * near, y), this.aim(page, x + 4 * near, y)];
        const within = before && after && before.y === to?.y && after.y === to?.y && before.x !== after.x && x >= Math.min(before.x, after.x) - near && x <= Math.max(before.x, after.x) + near;
        return band && (along || within || Math.abs(to.x - x) <= 2 * near) ? to : null;
    }

    /** Show where a field in its line carried by the mouse would go: its box, faded, under the mouse, and the caret's place where it would stand in a line. */
    showCarried(event) {
        const { field, from, at } = this.grab;
        const landing = this.landing(event);
        this.showDrop(landing?.at ?? null, landing?.at ? field : null);
        this.pages.style.cursor = 'grabbing';
        if (!this.carriedBox) {
            this.carriedBox = this.host.ownerDocument.createElement('div');
            this.carriedBox.className = 'ed-carried';
            this.carriedBox.append(this.pageCopy(field) ?? '');
            this.pages.append(this.carriedBox);
        }
        const k = this.scale / AU;
        const { page, x, y } = this.place(event);
        const box = this.pages.getBoundingClientRect();
        // Off the text it is shown where it would float: on its sheet, never in the room between pages.
        const spot = landing?.float ? this.spot(landing.float) : null;
        Object.assign(this.carriedBox.style, {
            left: `${spot ? spot.left : event.clientX - box.left - (from[0] - at[0])}px`,
            top: `${spot ? spot.top : event.clientY - box.top - (from[1] - at[1])}px`,
            width: `${field.width * k}px`,
            height: `${field.height * k}px`,
        });
        this.carriedBox.dataset.page = String(page);
        this.carriedBox.dataset.lands = landing?.at ? 'line' : landing ? `float ${x} ${y}` : 'stays';
    }

    /** Near the window's upper or lower edge the pages scroll under a carried field, faster nearer it. */
    rollField(event) {
        const { clientX, clientY, shiftKey, ctrlKey, metaKey } = event;
        this.grab.pointer = { clientX, clientY, shiftKey, ctrlKey, metaKey };
        if (this.fieldScroll) {
            return;
        }
        const roll = () => {
            this.fieldScroll = 0;
            const held = this.grab?.inline && this.grab.moved ? this.grab.pointer : null;
            if (!held) {
                return;
            }
            const box = this.host.getBoundingClientRect();
            const near = 40;
            const past = held.clientY < box.top + near ? held.clientY - box.top - near : held.clientY > box.bottom - near ? held.clientY - box.bottom + near : 0;
            if (past === 0) {
                return;
            }
            const before = this.host.scrollTop;
            this.host.scrollTop = before + Math.sign(past) * Math.min(40, 4 + Math.abs(past) / 2);
            if (this.host.scrollTop !== before) {
                this.showCarried(held);
            }
            this.fieldScroll ||= requestAnimationFrame(roll);
        };
        this.fieldScroll = requestAnimationFrame(roll);
    }

    /** Put the caret at a drop location. Never synthesize a click on the source object:
     * a visual neighbour is not necessarily the next character in mixed-direction text. */
    aimDrop(landing) {
        const target = landing.at ?? this.aim(landing.float.page, landing.float.x, landing.float.y);
        if (!target) return false;
        this.send(new Request().click(target.page, target.x, Math.round(target.y + target.height / 2), false));
        return !!this.where();
    }

    moveField(field, landing) {
        const { float } = landing;
        this.together(() => {
            if (field.floats && float?.page === field.page) {
                this.shift(field.id, float.x, float.y);
                return;
            }
            if (!this.aimDrop(landing)) return;
            const size = float && !field.floats && !field.flows
                ? { width: Math.round(field.width), height: Math.round(field['said-height'] ?? field.height) } : {};
            const place = float ? { x: 0, y: 0, 'page-relative': false } : { x: null, y: null };
            const moved = this.run('set-field', { id: field.id, 'at-caret': true, ...place, ...size }, { still: true });
            if (float && moved?.changed) this.shift(field.id, float.x, float.y);
        });
    }

    shiftPicture(index, to) {
        const read = () => this.ask('images')?.[index];
        const was = read();
        if (!was?.floats || was.locked) return;
        const sheet = this.sheetOf(was.page);
        const clamp = (value, max) => Math.round(Math.min(Math.max(value, 0), Math.max(max, 0)));
        const dx = clamp(to.x, sheet.width * AU - was.width) - was.x;
        const dy = clamp(to.y, sheet.height * AU - was.height) - was.y;
        if (!dx && !dy) return;
        const move = side => this.run('set-image-place', { index, x: was.across + side * dx, y: was.down + dy }, { still: true });
        move(1);
        if ((read()?.x - was.x) * dx < 0) move(-1);
    }

    /** Move within a line, into another block or into free space. Keep the same source,
     * dimensions, wrapping and description, even when several images share a URL. */
    movePicture(image, { at, float }) {
        if (!this.editable || image.locked || this.without.includes('editing')) return;
        const current = this.pictureHeld();
        if (!current || current.block !== image.block || current.offset !== image.offset) return;
        this.together(() => {
            const relocate = at || (float && float.page !== image.page);
            if (relocate && !this.aimDrop({ at, float })) return;
            let index = image.index;
            if (relocate || image.floats !== !!float) {
                const place = float ? { x: 0, y: 0 } : {};
                const done = this.run('set-image-place', { index, 'at-caret': !!relocate, ...place }, { still: true });
                if (!done?.changed) return;
                if (relocate) {
                    const cursor = this.where();
                    index = this.ask('images').findIndex(item => item.block === cursor?.id && item.offset + 1 === cursor.offset);
                    if (index < 0) return;
                }
            }
            this.pictured = { index, src: image.src ?? null };
            if (float) this.shiftPicture(index, float);
            const held = this.pictureHeld();
            if (held) this.pickPicture(held);
        });
    }

    /** The field under the mouse, framed (`placeFields`); on a corner of its frame, still that field. */
    hoverField(event, page, x, y) {
        const corner = event.target?.closest?.('.ed-field');
        const id = corner ? corner.dataset.field : (this.fieldAt(page, x, y)?.id ?? null);
        if (id !== this.fieldOver) {
            this.fieldOver = id;
            this.placeFields();
            this.onFieldOver(id ? (this.fieldsKnown().find((known) => known.id === id) ?? null) : null);
        }
        return corner ? null : (this.fieldsKnown().find((known) => known.id === id) ?? null);
    }

    /** Put a field that floats with its box's corner at a place of its page, in 1/64 point. */
    shift(id, x, y) {
        const where = () => (this.ask('fields') ?? []).find((other) => other.id === id);
        const was = where();
        // A place not known is no place to put it: the field stays.
        if (!was?.floats || !Number.isFinite(x) || !Number.isFinite(y)) {
            return;
        }
        const [across, down] = [Math.round(x - was.x), Math.round(y - was.y)];
        if (across === 0 && down === 0) {
            return;
        }
        const to = (side) => ({ id, x: Math.round(was.across + side * across), y: Math.round(was.down + down) });
        // The caret may be on another page. The pointer sets the viewport for a drop.
        this.run('set-field', to(1), { still: true });
        // In a block that reads from the right, further across is further left: if the box went the
        // other way, it is put the way the mouse went.
        const now = where();
        if (now && across !== 0 && (now.x - was.x) * across < 0) {
            this.run('set-field', to(-1), { still: true });
        }
    }

    pointerMove(event) {
        if (this.lifted) {
            const [dx, dy] = [event.clientX - this.lifted.from[0], event.clientY - this.lifted.from[1]];
            this.lifted.moved ||= Math.hypot(dx, dy) > 4;
            if (this.lifted.moved) {
                this.lastClick = null;
                // A line where the text would go, and a pointer that says whether it moves or is copied.
                const { page, x, y } = this.place(event);
                const to = this.aim(page, x, y);
                this.pages.style.cursor = !to || to.inside ? 'no-drop' : (MAC ? event.altKey : event.ctrlKey) ? 'copy' : 'move';
                this.showDrop(to && !to.inside ? to : null);
            }
            return;
        }
        if (this.grab) {
            const [dx, dy] = [event.clientX - this.grab.from[0], event.clientY - this.grab.from[1]];
            const was = this.grab.moved;
            this.grab.moved ||= Math.hypot(dx, dy) > 3;
            if (this.grab.moved && this.grab.edge) {
                // Once a frame: the pages are made again for the size the mouse says.
                this.resizeAt = event;
                this.resizing ??= requestAnimationFrame(() => {
                    this.resizing = null;
                    if (this.grab?.edge) {
                        this.resizeEdge(this.resizeAt);
                    }
                });
            } else if (this.grab.moved && this.grab.inline) {
                this.showCarried(event);
                this.rollField(event);
            } else if (this.grab.moved) {
                this.showGrab(event);
            }
            if (this.grab.moved && !was) {
                this.placeFields();
                if (this.grab.field && (!this.grab.picture || this.grab.inline)) {
                    this.fade(this.grab.field);
                }
            }
            return;
        }
        if (!this.dragging && event.buttons === 0) {
            // Over the edge of a column the pointer says the edge can be moved.
            const { page, x, y } = this.place(event);
            const edge = this.edgeAt(page, x, y);
            if (!this.brush) {
                // Over a table's edge the pointer says the edge can be moved; over a picture, that
                // it is a thing to take hold of and no text.
                const over = edge ? null : this.imagesOn(page).find((image) => image.page === page && x >= image.x && x <= image.x + image.width && y >= image.y && y <= image.y + image.height);
                // Over text that leads somewhere the pointer is a hand, and the address is told.
                const leads = edge || over ? '' : this.engine.link_at(page, Math.round(x), Math.round(y));
                // Over a field the pointer is a hand: a press opens it; one that floats is moved anywhere.
                const field = edge ? null : this.hoverField(event, page, x, y);
                const fieldCursor = field ? (this.fieldCursor(field) ?? (this.editable && (field.floats || !this.without.includes('editing')) ? 'grab' : 'pointer')) : '';
                this.pages.style.cursor = edge ? (edge.row ? 'row-resize' : 'col-resize') : field ? fieldCursor : over ? (this.editable && !over.locked ? 'grab' : 'default') : leads ? 'pointer' : '';
                if (this.pages.title !== leads) {
                    this.pages.title = leads;
                }
            }
            // Beside the block under a mouse stands a grip to take it by and move it — not while
            // the mouse is on a table's edge, which the grip would lie over.
            if (event.pointerType === 'mouse' && !this.carried) {
                // A document that is only read has no block to take hold of.
                this.showGrip(edge || !this.editable ? null : this.blockAt(page, x, y));
            }
        }
        if (!this.dragging) {
            return;
        }
        // A hand that trembles a dot or two between two clicks is still clicking.
        if (!this.pressed || Math.hypot(event.clientX - this.pressed[0], event.clientY - this.pressed[1]) > 4) {
            this.lastClick = null;
        }
        this.pointer = { clientX: event.clientX, clientY: event.clientY };
        const { page, x, y } = this.place(event);
        this.send(this.dragging === 'words' ? new Request().pick(page, x, y, PICK.more) : new Request().click(page, x, y, true));
        this.drift();
    }

    /**
     * While text is being picked with the mouse held near the window's upper or lower edge — or
     * past it — the pages scroll under it and what is picked follows, faster the further out.
     */
    drift() {
        if (this.drifting) {
            return;
        }
        const step = () => {
            this.drifting = 0;
            if (!this.dragging || !this.pointer) {
                return;
            }
            const box = this.host.getBoundingClientRect();
            const [top, bottom] = [Math.max(box.top, 0), Math.min(box.bottom, this.host.ownerDocument.defaultView.innerHeight)];
            const near = 28;
            const past = this.pointer.clientY > bottom - near ? this.pointer.clientY - (bottom - near) : this.pointer.clientY < top + near ? this.pointer.clientY - (top + near) : 0;
            if (past === 0) {
                return;
            }
            const before = this.host.scrollTop;
            this.host.scrollTop = before + Math.sign(past) * Math.min(40, 6 + Math.abs(past) / 3);
            if (this.host.scrollTop !== before) {
                const { page, x, y } = this.place(this.pointer);
                this.send(this.dragging === 'words' ? new Request().pick(page, x, y, PICK.more) : new Request().click(page, x, y, true));
            }
            this.drifting = requestAnimationFrame(step);
        };
        this.drifting = requestAnimationFrame(step);
    }

    /**
     * The blocks of text on a page with where each starts and its number among all the blocks, as
     * the engine tells them, until something changes. A page at a time: in a document of a
     * thousand pages the mouse asks about the page it is over, not about them all.
     */
    blocksOn(page) {
        this.blocks ??= new Map();
        if (!this.blocks.has(page)) {
            this.blocks.set(page, (this.ask('blocks', { 'on-page': page }) ?? []).filter((block) => block.page === page));
        }
        return this.blocks.get(page);
    }

    /** The block a place of a page is in: the last that starts above it, the nearest across. */
    blockAt(page, x, y) {
        const above = this.blocksOn(page).filter((block) => block.y <= y);
        const lowest = Math.max(...above.map((block) => block.y));
        const level = above.filter((block) => block.y === lowest);
        return level.sort((a, b) => Math.abs(a.x - x) - Math.abs(b.x - x))[0] ?? null;
    }

    /**
     * Put the grip beside a block — on the side its lines start at — or take it away. Taken by the
     * grip, the block is carried to where another stands: a line shows where it would go.
     */
    showGrip(block) {
        // An application that draws the handle itself is told of the block it stands by, and nothing is drawn here.
        if (this.onBlockHandle) {
            const said = block ? `${block.page}:${block.id}:${block.y}` : null;
            if (said !== this.handleSaid) {
                this.handleSaid = said;
                this.onBlockHandle(block ? this.blockHandleOf(block) : null);
            }
            return;
        }
        if (!block) {
            this.grip?.remove();
            this.plus?.remove();
            this.handle?.remove();
            return;
        }
        if (!this.grip) {
            this.grip = this.host.ownerDocument.createElement('div');
            this.grip.className = 'ed-grip';
            this.grip.setAttribute('part', 'grip');
            this.grip.addEventListener('pointerdown', (event) => {
                event.preventDefault();
                event.stopPropagation();
                // Only the first button takes the block, and only where the user may write.
                if (event.button !== 0 || !this.editable) {
                    return;
                }
                this.carried = { block: this.gripped, to: null, after: false, from: [event.clientX, event.clientY], moved: false };
                this.grip.setPointerCapture(event.pointerId);
            });
            this.grip.addEventListener('pointermove', (event) => this.carry(event));
            for (const over of ['pointerup', 'pointercancel']) {
                this.grip.addEventListener(over, () => this.dropBlock(over === 'pointerup'));
            }
        }
        this.gripped = block;
        const says = this.onGrip ? this.words.gripMenu : this.words.grip;
        tip(this, this.grip, says);
        const k = this.scale / AU;
        const fromRight = block.x > (this.sheetOf(block.page).width * AU) / 2;
        // A block in a table's cell has none, unless the application asks for them there.
        const celled = !this.gripsInCells && this.cellsOn(block.page).some((cell) => block.x >= cell.x && block.x <= cell.x + cell.width && block.y >= cell.y && block.y < cell.y + cell.height);
        // Beside a thing to tick the grip stands further out: its box is pressed, not the grip.
        const boxed = this.boxesOn(block.page).some((item) => item.x === block.x && item.y === block.y) ? 22 : 0;
        // As large as the page's CSS makes them.
        if (!this.grip.isConnected) {
            this.pages.append(this.grip);
        }
        const [gripWide, gripTall] = [this.grip.offsetWidth || GRIP_WIDE, this.grip.offsetHeight || 18];
        // It stands in the page's margin, never off the page: where the margin is too narrow for
        // it — pages shown small — it comes nearer the text, and with no room at all it is not shown.
        // Beyond the block's whole box, its number or sign with it, by `--ed-grip-gap`.
        const frame = block.frames?.find((one) => one.page === block.page);
        const edge = frame ? (fromRight ? Math.max(frame.x + frame.width, block.x) : Math.min(frame.x, block.x)) * k : block.x * k;
        const gap = parseFloat(getComputedStyle(this.grip).getPropertyValue('--ed-grip-gap')) || 6;
        const room = fromRight ? this.pageSize(block.page).width - edge : edge;
        if (celled || room < gripWide + 2 + boxed) {
            this.grip.remove();
            this.plus?.remove();
            this.handle?.remove();
            return;
        }
        const gripAt = edge + (fromRight ? Math.min(gap + boxed, room - gripWide - 1) : -Math.min(gripWide + gap + boxed, room - 1));
        // Beside the block's first line, in its middle.
        const line = (this.aim(block.page, block.x, block.y + AU)?.height ?? 0) * k;
        const top = this.top(block.page) + block.y * k + Math.max((line - gripTall) / 2, 0);
        this.grip.style.left = `${this.leftOf(block.page) + gripAt}px`;
        this.grip.style.top = `${top}px`;
        // Where the application has something to offer for a block, a sign beside the grip asks for it.
        // The sign stands beyond the grip, and only where the margin has room for both.
        if (this.onPlus && !this.plus) {
            this.plus = this.host.ownerDocument.createElement('button');
            this.plus.type = 'button';
            this.plus.className = 'ed-plus';
            this.plus.setAttribute('part', 'plus');
            tip(this, this.plus, this.words.plus);
            this.plus.textContent = '+';
            this.plus.addEventListener('pointerdown', (event) => {
                event.preventDefault();
                event.stopPropagation();
            });
            this.plus.addEventListener('click', (event) => {
                event.stopPropagation();
                this.onPlus?.(this.gripped);
            });
        }
        if (this.plus && !this.plus.isConnected) {
            this.pages.append(this.plus);
        }
        const [plusWide, plusTall] = [this.plus?.offsetWidth || 16, this.plus?.offsetHeight || 18];
        const plusAt = fromRight ? gripAt + gripWide + 2 : gripAt - plusWide - 2;
        const fits = plusAt >= 1 && plusAt + plusWide <= this.pageSize(block.page).width - 1;
        if (!this.onPlus || !fits) {
            this.plus?.remove();
        } else {
            this.plus.style.left = `${this.leftOf(block.page) + plusAt}px`;
            this.plus.style.top = `${top + (gripTall - plusTall) / 2}px`;
        }
        // What the grip and the sign stand on together: drawn as the page's CSS says, nothing by itself.
        this.handle ??= Object.assign(this.host.ownerDocument.createElement('div'), { className: 'ed-block-handle' });
        this.handle.setAttribute('part', 'block-handle');
        const shown = this.plus?.isConnected;
        const ends = shown ? [Math.min(gripAt, plusAt), Math.max(gripAt + gripWide, plusAt + plusWide)] : [gripAt, gripAt + gripWide];
        const tall = Math.max(gripTall, shown ? plusTall : 0);
        Object.assign(this.handle.style, { left: `${this.leftOf(block.page) + ends[0] - 3}px`, width: `${ends[1] - ends[0] + 6}px`, top: `${top + (gripTall - tall) / 2 - 2}px`, height: `${tall + 4}px` });
        this.pages.insertBefore(this.handle, this.grip);
    }

    /**
     * Where a block's handle would stand, for an application that draws it (`onBlockHandle`): the block, the box of
     * its lines on its page and the page's in the window's pixels, its first line's height, whether it reads from the
     * right; `null` for a block that has none, as one in a table's cell.
     */
    blockHandleOf(block) {
        const celled = !this.gripsInCells && this.cellsOn(block.page).some((cell) => block.x >= cell.x && block.x <= cell.x + cell.width && block.y >= cell.y && block.y < cell.y + cell.height);
        if (celled) {
            return null;
        }
        const frames = (block.frames ?? []).filter((one) => one.page === block.page);
        const [x, y] = frames.length ? [Math.min(...frames.map((one) => one.x)), Math.min(...frames.map((one) => one.y))] : [block.x, block.y];
        const right = frames.length ? Math.max(...frames.map((one) => one.x + one.width)) : block.x;
        const bottom = frames.length ? Math.max(...frames.map((one) => one.y + one.height)) : block.y + (block.height ?? 0);
        const rect = this.boxOf({ page: block.page, x, y, width: right - x, height: bottom - y });
        const sheet = this.sheetOf(block.page);
        const page = this.boxOf({ page: block.page, x: 0, y: 0, width: sheet.width * AU, height: sheet.height * AU });
        const line = (this.aim(block.page, block.x, block.y + AU)?.height ?? 0) * (this.scale / AU);
        return rect && { block, rect, page, line, rtl: block.dir === 'rtl' || (block.dir !== 'ltr' && block.x > (sheet.width * AU) / 2) };
    }

    /**
     * Carry `block` from a press on an element of the application's own, as its grip does: let go elsewhere it moves
     * there; let go where it was pressed, `press(block)` is called (else `onGrip`). Answers whether it was taken.
     */
    carryBlock(event, block, { press } = {}) {
        if (event.button !== 0 || !this.editable || !block) {
            return false;
        }
        const element = event.currentTarget instanceof Element ? event.currentTarget : event.target;
        this.carried = { block, to: null, after: false, from: [event.clientX, event.clientY], moved: false, press };
        element.setPointerCapture?.(event.pointerId);
        const move = (moved) => this.carry(moved);
        const end = (ended) => {
            element.removeEventListener('pointermove', move);
            element.removeEventListener('pointerup', end);
            element.removeEventListener('pointercancel', end);
            this.dropBlock(ended.type === 'pointerup');
        };
        element.addEventListener('pointermove', move);
        element.addEventListener('pointerup', end);
        element.addEventListener('pointercancel', end);
        return true;
    }

    /** A copy of a box of a page as the page shows it, as a canvas as large as the box is shown. */
    pageCopy(box) {
        const main = this.shown.get(box.page)?.main;
        const k = (this.scale / AU) * this.pageRatio(box.page);
        const [width, height] = [Math.round(box.width * k), Math.round(box.height * k)];
        if (!main || width < 1 || height < 1) {
            return null;
        }
        const copy = this.host.ownerDocument.createElement('canvas');
        Object.assign(copy, { width, height });
        copy.style.cssText = 'display: block; width: 100%; height: 100%;';
        copy.getContext('2d')?.drawImage(main, Math.round(box.x * k), Math.round(box.y * k), width, height, 0, 0, width, height);
        return copy;
    }

    /** While a block is carried: the block the pointer is over, and the line where it would go. */
    carry(event) {
        if (!this.carried) {
            return;
        }
        // A hand that only shakes a little presses the grip; it does not carry the block.
        const [startX, startY] = this.carried.from;
        if (!this.carried.moved && Math.hypot(event.clientX - startX, event.clientY - startY) < 4) {
            return;
        }
        if (!this.carried.moved) {
            const frames = this.ask('blocks', { ref: String(this.carried.block.id) })?.[0]?.frames ?? null;
            // A faint copy of the block as its page shows it follows the pointer, held where it was taken.
            const first = frames?.[0];
            if (first) {
                const box = this.boxOf(first);
                this.carryGhost = this.host.ownerDocument.createElement('div');
                this.carryGhost.className = 'ed-carry-ghost';
                this.carryGhost.style.width = `${box.width}px`;
                this.carryGhost.style.height = `${Math.min(box.height, 160)}px`;
                this.carryGhost.append(this.pageCopy({ ...first, height: Math.min(first.height, (160 * AU) / this.scale) }) ?? '');
                this.carried.held = [startX - box.left, startY - box.top];
                this.pages.append(this.carryGhost);
            }
            this.fade(frames);
        }
        this.carried.moved = true;
        this.carried.pointer = { clientX: event.clientX, clientY: event.clientY };
        if (this.carryGhost) {
            const pages = this.pages.getBoundingClientRect();
            const [dx, dy] = this.carried.held;
            this.carryGhost.style.left = `${event.clientX - pages.left - dx}px`;
            this.carryGhost.style.top = `${event.clientY - pages.top - dy}px`;
        }
        // Near the window's upper or lower edge the pages scroll under the carried block, faster nearer it.
        if (!this.carryScroll) {
            const roll = () => {
                this.carryScroll = 0;
                const held = this.carried?.pointer;
                if (!held) {
                    return;
                }
                const box = this.host.getBoundingClientRect();
                const near = 40;
                const past = held.clientY < box.top + near ? held.clientY - box.top - near : held.clientY > box.bottom - near ? held.clientY - box.bottom + near : 0;
                if (past === 0) {
                    return;
                }
                const before = this.host.scrollTop;
                this.host.scrollTop = before + Math.sign(past) * Math.min(40, 4 + Math.abs(past) / 2);
                if (this.host.scrollTop !== before) {
                    this.carry(held);
                }
                this.carryScroll ||= requestAnimationFrame(roll);
            };
            this.carryScroll = requestAnimationFrame(roll);
        }
        const { page, x, y } = this.place(event);
        const over = this.blockAt(page, x, y) ?? this.blocksOn(page)[0];
        if (!over) {
            return;
        }
        const after = y > over.y + over.height / 2;
        Object.assign(this.carried, { to: over, after });
        const k = this.scale / AU;
        // After a block the line stands where the next one starts, or a line's height under it.
        // The block after it: on its page, or the first of the next.
        const next = this.blocksOn(page).find((block) => block.index === over.index + 1) ?? this.blocksOn(page + 1).find((block) => block.index === over.index + 1);
        const under = next && next.page === over.page && next.y > over.y ? next.y : over.y + over.height;
        this.dropLine ??= this.host.ownerDocument.createElement('div');
        this.dropLine.className = 'ed-drop';
        const margin = 24 * this.scale;
        this.dropLine.style.cssText = `left:${this.leftOf(over.page) + margin}px;width:${this.pageSize(over.page).width - margin * 2}px;top:${this.top(over.page) + (after ? under : over.y) * k - 1}px`;
        this.pages.append(this.dropLine);
    }

    /** The carried block is let go: it goes where the line stood, as one step. */
    dropBlock(done) {
        const carried = this.carried;
        this.carried = null;
        this.dropLine?.remove();
        this.carryGhost?.remove();
        this.carryGhost = null;
        cancelAnimationFrame(this.carryScroll);
        this.carryScroll = 0;
        if (this.faded) {
            this.fade(null);
        }
        // Pressed and let go where it was: what can be done with the block, where a list of it is there.
        if (done && carried && !carried.moved) {
            (carried.press ?? this.onGrip)?.(carried.block);
            return;
        }
        if (!done || !carried?.to || carried.to.index === carried.block.index) {
            return;
        }
        const from = carried.block;
        const middle = Math.round(from.y + from.height / 2);
        this.send(
            new Request()
                .click(from.page, from.x, middle, false)
                .run('move-block', { to: carried.to.index, after: carried.after }),
            true,
        );
        this.showGrip(null);
    }

    keyDown(event) {
        if (this.composing || event.isComposing) {
            return;
        }
        // The command key with plus, minus and nought shows the pages larger, smaller, and as they are.
        const sized = (MAC ? event.metaKey : event.ctrlKey) && !event.altKey ? { '=': 1.1, '+': 1.1, '-': 1 / 1.1, '0': 0 }[event.key] : undefined;
        if (sized !== undefined) {
            event.preventDefault();
            this.setZoom(sized === 0 ? 1 : this.zoom * sized);
            return;
        }
        this.linkBox(null);
        // A field that floats, clicked last, is what the erase keys take until another key is pressed.
        if (!['Backspace', 'Delete', 'Shift', 'Control', 'Alt', 'Meta'].includes(event.key)) {
            this.clicked = null;
        }
        // Escape, then Tab: the keyboard leaves the pages for what stands after them on the page.
        const left = this.escaped === true;
        this.escaped = event.key === 'Escape' || (left && ['Shift', 'Control', 'Alt', 'Meta'].includes(event.key));
        this.leaving = left && event.key === 'Tab';
        if (event.key === 'Escape' && this.grab?.field) {
            event.preventDefault();
            this.cancelGrab();
            return;
        }
        if (event.key === 'Escape' && this.brush) {
            event.preventDefault();
            this.dropLooks();
            return;
        }
        // Led through places to fill, the Tab key goes to the next one and Escape ends it.
        if (this.tour && event.key === 'Escape') {
            this.tour = null;
        }
        if (this.tour && event.key === 'Tab' && !this.leaving && !event.ctrlKey && !event.metaKey && !event.altKey) {
            event.preventDefault();
            this.nextStop(event.shiftKey ? -1 : 1);
            return;
        }
        // A key is about the text again, not about the picture last pressed on; and a click after
        // it is a first click.
        if (!['Shift', 'Control', 'Alt', 'Meta'].includes(event.key)) {
            this.pictured = null;
            this.lastClick = null;
        }
        // The command key with Enter: what follows the caret starts a page of its own, as in Word —
        // one step to take back.
        if ((MAC ? event.metaKey : event.ctrlKey) && !event.altKey && !event.shiftKey && event.key === 'Enter' && !this.without.includes('editing')) {
            event.preventDefault();
            this.together(() => this.run('split-block').changed && this.run('set-keep', { 'page-break-before': true }));
            this.reveal(this.state.caret);
            return;
        }
        // F3, or the command key with G: the next place found, or with shift the one before.
        if ((event.key === 'F3' || ((MAC ? event.metaKey : event.ctrlKey) && shortcutKey(event) === 'g')) && this.onFindNext?.(event.shiftKey)) {
            event.preventDefault();
            return;
        }
        // The command key with F looks for words, with H replaces them, where a bar for it is there.
        const seeks = (MAC ? event.metaKey : event.ctrlKey) && !event.altKey && !event.shiftKey ? { f: false, h: true }[shortcutKey(event)] : undefined;
        if (seeks !== undefined && this.onFind) {
            event.preventDefault();
            this.onFind(seeks);
            return;
        }
        // A menu the application shows may take a key for itself: the arrows, Enter, Escape.
        if (this.onKey?.(event)) {
            event.preventDefault();
            return;
        }
        // The command key with shift and V puts in the words alone, without their looks.
        this.plainly = (MAC ? event.metaKey : event.ctrlKey) && event.shiftKey && shortcutKey(event) === 'v';
        // The command key with K: a link made of what is picked, or the caret's link changed.
        if ((MAC ? event.metaKey : event.ctrlKey) && !event.altKey && shortcutKey(event) === 'k') {
            event.preventDefault();
            this.editLink();
            return;
        }
        const request = this.key(event);
        if (request) {
            event.preventDefault();
            const from = WALKS.includes(event.key) ? this.where() : null;
            // What an erasing key takes out is said too: the words of its block before it.
            const erased = ['Backspace', 'Delete'].includes(event.key) ? this.where() : null;
            const stood = erased ? (this.ask('blocks', { ref: erased.id })?.[0]?.text ?? '') : '';
            const taken = erased && this.picked() ? this.engine.picked_text() : null;
            // A window's height is scrolled by the key itself; the caret is not run after. Nor
            // when everything is picked: what the user looks at stays where it is.
            const all = (MAC ? event.metaKey : event.ctrlKey) && !event.altKey && shortcutKey(event) === 'a';
            this.send(request, !all && !['PageUp', 'PageDown'].includes(event.key));
            if (from) {
                this.tell(from, event);
            }
            const now = erased ? this.where() : null;
            if (taken) {
                // What was picked is what went, whatever blocks it lay over.
                this.say(taken);
            } else if (now && now.id === erased.id) {
                const left = this.ask('blocks', { ref: now.id })?.[0]?.text ?? '';
                // Before the caret for the key that erases backwards, after it for the other;
                // where the words are only proposed to go, those the caret went back over.
                const at = Math.min(now.offset, erased.offset);
                const went = stood.length > left.length ? stood.slice(at, at + stood.length - left.length) : stood.slice(at, Math.max(now.offset, erased.offset));
                if (went !== '') {
                    this.say(went);
                }
            }
            // At the document's start the first page is seen from its top edge.
            if (event.key === 'Home' && (MAC ? event.metaKey : event.ctrlKey)) {
                this.host.scrollTop = 0;
            }
        }
    }

    /**
     * Say to a reader of screens what a key that moves the caret came to: what is picked, the
     * block gone into, the line gone to, or the letters passed over.
     */
    tell(from, event) {
        const to = this.where();
        if (!to) {
            return;
        }
        if (event.shiftKey) {
            this.say(this.picked() ? this.engine.picked_text() : '');
            return;
        }
        // A key that moved nothing — at the document's end, at a line's start already — says nothing.
        if (to.id === from.id && to.offset === from.offset) {
            return;
        }
        const [block] = this.ask('blocks', { ref: to.id }) ?? [];
        // Places are told in the units a string is cut by.
        const letters = block?.text ?? '';
        // A block gone into says what it is before its words: a title, an item of a list.
        const { kind, attrs } = to.id !== from.id ? this.look() : {};
        const what = kind === 'heading' ? `${this.words.heading} ` : attrs?.list ? `${this.words.item} ` : '';
        if (to.id !== from.id && !['ArrowUp', 'ArrowDown'].includes(event.key)) {
            this.say(what + letters);
        } else if (to.id !== from.id || ['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown'].includes(event.key)) {
            this.say(what + this.lineOf(to, letters));
        } else {
            this.say(letters.slice(Math.min(from.offset, to.offset), Math.max(from.offset, to.offset)));
        }
    }

    /** The words of the line a place of a block stands in. */
    lineOf(at, letters) {
        const stands = (offset) => {
            const [found] = this.ask('blocks', { ref: at.id, offset }) ?? [];
            return found ? [found.page, found.y] : null;
        };
        const here = stands(at.offset);
        if (!here) {
            return letters;
        }
        const before = (a) => a[0] < here[0] || (a[0] === here[0] && a[1] < here[1]);
        const after = (a) => a[0] > here[0] || (a[0] === here[0] && a[1] > here[1]);
        // The first place that is not on an earlier line, and the last that is not on a later one.
        let [low, high] = [0, at.offset];
        while (low < high) {
            const mid = (low + high) >> 1;
            const where = stands(mid);
            if (where && before(where)) {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        const start = low;
        [low, high] = [at.offset, letters.length];
        while (low < high) {
            const mid = (low + high + 1) >> 1;
            const where = stands(mid);
            if (!where || after(where)) {
                high = mid - 1;
            } else {
                low = mid;
            }
        }
        return letters.slice(start, low);
    }

    /**
     * Say words to a reader of screens: an application tells what it did to the document with it
     * (`view.say('Clause added')`). Nothing to say is said as an empty line.
     */
    say(words) {
        this.said.textContent = String(words).trim() === '' ? this.words.blank : String(words);
    }

    /**
     * Ask where the picked text — or the link the caret stands in — should lead, and make it lead
     * there; an empty answer takes the link away, no answer leaves things as they are.
     */
    async editLink() {
        const now = this.look().props.link ?? '';
        const around = now ? this.linkAround() : null;
        const words = around?.text ?? (this.picked() ? this.engine.picked_text() : '');
        const { caret } = this.state;
        const said = await this.askLink(now, { text: words, ...(caret ? { page: caret.page, x: caret.x, y: caret.y, height: caret.height } : {}) });
        // The application's box may answer `{ address, text }`: the link's words written anew too.
        const [told, text] = said !== null && typeof said === 'object' ? [said.address ?? null, said.text?.trim() || null] : [said, null];
        const rewritten = text !== null && text !== words;
        if (told === null || told === undefined || (told === now && !rewritten)) {
            return false;
        }
        // An address written as people write them — `www.example.com`, `name@example.com` — is
        // given the start it lacks.
        const bare = told.trim();
        const address = bare === '' || /^(https?:\/\/|mailto:)/i.test(bare) ? bare : /^[^\s@/]+@[^\s@/]+\.[^\s@/]+$/.test(bare) ? `mailto:${bare}` : `https://${bare}`;
        // New words go in place of the link's or the picked ones, leading where the address says.
        if (address && rewritten) {
            let written = false;
            this.together(() => {
                if (around) {
                    this.run('pick-block', { ref: around.id, from: around.from, to: around.to });
                }
                if (this.picked()) {
                    this.run('delete-backward');
                }
                written = this.run('set-link', { value: address })?.refused === undefined && this.run('insert-text', { text })?.changed === true;
                this.run('set-link', {});
            });
            this.focus();
            return written;
        }
        // With nothing picked and no link at the caret, the address itself is written, leading there.
        if (address && !now && !this.picked()) {
            let written = false;
            this.together(() => {
                written = this.run('set-link', { value: address })?.refused === undefined && this.run('insert-text', { text: text ?? bare })?.changed === true;
                this.run('set-link', {});
            });
            this.focus();
            return written;
        }
        const [done] = this.send(this.request().run('set-link', address === '' ? {} : { value: address }), true).results;
        this.focus();
        return !done.refused;
    }

    /**
     * The link the caret stands in, the caret left where it is: `{ address, text, id, from, to }`
     * — its words, its block's id and from where to where it runs there, in UTF-16 units. Null
     * where something is picked or the caret is in no link.
     */
    linkAround() {
        const address = this.look().props.link;
        const at = this.where();
        if (typeof address !== 'string' || !at || this.picked()) {
            return null;
        }
        // The caret is put at each place on either side, unseen, until it is out of the link.
        const kept = this.engine.selection();
        const put = (from, to) => this.engine.dispatch(new Request().run('pick-block', { ref: at.id, from, to }).encode());
        const inside = (offset) => {
            put(offset, offset);
            const { props, at: now } = this.look();
            return props.link === address && now?.offset === offset;
        };
        let [from, to] = [at.offset, at.offset];
        while (from > 0 && at.offset - from < 4000 && inside(from - 1)) {
            from -= 1;
        }
        while (to - at.offset < 4000 && inside(to + 1)) {
            to += 1;
        }
        // What the caret is told of is the character before it: the link runs from before the first place in it.
        put(from - 1, to);
        const text = this.engine.picked_text();
        this.engine.dispatch(new Request().select(kept).encode());
        return { address, text, id: at.id, from: from - 1, to };
    }

    /**
     * A small box under the caret for the link it stands in: the address, to follow, and buttons
     * to change it or take it away. Nothing for an address takes the box away.
     */
    linkBox(address) {
        this.linked?.remove();
        this.linked = null;
        const { caret } = this.state;
        // Only an address the editor itself would follow: none that runs anything.
        const shown = address && /^(https?:\/\/|mailto:)/i.test(address) && caret && !this.asking;
        // An application that draws the box itself is told of the link and the caret, or of none.
        if (this.onLinkBox) {
            const told = shown ? { address, page: caret.page, x: caret.x, y: caret.y, height: caret.height } : null;
            if (told || this.linkTold) {
                this.linkTold = told;
                this.onLinkBox(told);
            }
            return;
        }
        if (!shown) {
            return;
        }
        const doc = this.host.ownerDocument;
        const box = doc.createElement('div');
        box.className = 'ed-ask ed-linked';
        const goes = doc.createElement('a');
        goes.href = address;
        goes.target = '_blank';
        goes.rel = 'noopener';
        goes.textContent = address.length > 48 ? `${address.slice(0, 45)}…` : address;
        goes.dir = 'ltr';
        goes.addEventListener('click', (event) => {
            event.preventDefault();
            this.onLink(address);
        });
        const button = (does, label, run) => {
            const made = doc.createElement('button');
            made.type = 'button';
            made.dataset.does = does;
            made.textContent = label;
            made.addEventListener('click', () => {
                this.linkBox(null);
                run();
                // The keyboard goes back to the text (or stays with the box that asks for an address).
                this.focus();
            });
            return made;
        };
        box.append(goes, button('change', this.words.change, () => this.editLink()), button('remove', this.words.remove, () => this.run('set-link', {})));
        box.addEventListener('pointerdown', (event) => event.stopPropagation());
        const k = this.scale / AU;
        box.style.left = `${Math.min(Math.max(this.leftOf(caret.page) + caret.x * k - 20, 4), Math.max(this.pageWidth - 320, 4))}px`;
        box.style.top = `${this.top(caret.page) + (caret.y + caret.height) * k + 6}px`;
        this.linked = box;
        this.pages.append(box);
    }

    /**
     * The sheet the pages are made on now — the document's own where it says one —, in 1/64
     * point: `{ width, height, top, bottom, start, end, rtl }`, `start` the margin at the edge
     * lines start at, which is the right one where `rtl` says so.
     */
    sheetNow(page = this.state.caret?.page) {
        const told = this.engine.sheet();
        const [width, height, top, bottom, start, end, rtl] = new Int32Array(told.buffer, told.byteOffset, 7);
        const own = this.sheets?.[page];
        if (own) {
            const sides = ['top', 'bottom', 'start', 'end'].map((side) => [side, own[side]]);
            return { width: Math.round(own.width * AU), height: Math.round(own.height * AU), ...Object.fromEntries(sides), rtl: own.rtl, section: own.section };
        }
        return { width, height, top, bottom, start, end, rtl: rtl !== 0, section: null };
    }

    /**
     * Each page made (ADR 0068): `{ page, width, height, top, bottom, start, end, rtl }` — its
     * sheet in 1/64 point, `start` the margin at the edge its lines start at —, `orientation`
     * (`portrait` or `landscape`), `shown` (the number it shows), `section` (the id of the block its
     * section starts at; null in the document's own), `first` (the block of the document its text
     * starts in), `continues` (an earlier page holds that block's start), `next` (the block after
     * `first`) and `numbers`: its section's `{ place, start, digits, text }`. The pages not made
     * yet are made first, unless `made` says to tell only those that are.
     */
    pagesNow({ made = false } = {}) {
        for (let turn = 0; turn < 5000 && !made && !this.state.complete; turn += 1) {
            this.send(new Request().layout(200));
        }
        const sections = new Map((answers(this.engine.ask(new Request().named('sections', {}).encode())) ?? []).map((one) => [one.id ?? null, one]));
        return JSON.parse(this.engine.page_sheets()).map((one, page) => {
            const said = sections.get(one.section) ?? sections.get(null) ?? {};
            const numbers = {
                place: said['page-numbers'] ?? 'none',
                start: said['page-number-start'] ?? null,
                digits: said['page-number-digits'] ?? 'latin',
                text: said['page-number-text'] ?? '{page}',
            };
            return { page, ...one, orientation: one.width > one.height ? 'landscape' : 'portrait', numbers };
        });
    }

    /** The block the section after the one that starts at block `id` starts at; null after the last. */
    sectionAfter(id) {
        const all = this.ask('sections') ?? [];
        const at = all.findIndex((one) => (one.id ?? null) === (id ?? null));
        return at >= 0 ? (all[at + 1]?.id ?? null) : null;
    }

    /**
     * Set up pages (ADR 0068): `settings` as `set-section` takes them — `page-width`,
     * `page-height`, `margin-top|bottom|start|end` in 1/64 point, `page-numbers`,
     * `page-number-start`, `page-number-digits`, `page-number-text`; `null` takes one away — for
     * `apply`: `document` (every page), `section` (the pages of the section `page` is in), `from`
     * (`page` and every page after it) or `page` (`page` alone). `page` is the caret's where left
     * out. A page that starts inside a block has that block start with it. True where it changed
     * something.
     */
    pageSetup(settings, { apply = 'document', page = this.state.caret?.page ?? 0 } = {}) {
        const set = (args) => this.run('set-section', args, { still: true })?.changed === true;
        if (apply === 'document') {
            return set(settings);
        }
        const pages = this.pagesNow();
        const here = pages[Math.min(Math.max(page, 0), pages.length - 1)];
        if (!here?.first) {
            return false;
        }
        const starts = (one) => (one ? (one.continues ? one.next : one.first) : null);
        let [from, until] = [here.first, null];
        if (apply === 'page') {
            until = starts(pages[here.page + 1]);
        } else if (apply === 'section') {
            const later = pages.find((one) => one.page > here.page && one.section !== here.section);
            until = later ? (later.section ?? starts(later)) : null;
            from = here.section ?? pages[0].first;
            if (!here.section && !later) {
                return set(settings);
            }
        } else if (apply !== 'from') {
            return false;
        }
        return set({ ...settings, from, ...(until && until !== from ? { until } : {}) });
    }

    /**
     * Where a caret would stand at a place of a page, without putting it there: `{ inside, page,
     * x, y, height }` — `inside` says the place lies in the picked text. Null where no text is.
     */
    aim(page, x, y) {
        const told = this.engine.aim(page, Math.round(x), Math.round(y));
        if (!told.length) {
            return null;
        }
        const [inside, at, across, down, height] = new Int32Array(told.buffer, told.byteOffset, 5);
        return { inside: inside !== 0, page: at, x: across, y: down, height };
    }

    /** The line that shows where text carried by the mouse would go; nothing takes it away. */
    showDrop(at, field = null) {
        if (!at || !field) {
            this.dropChip?.remove();
            this.dropChip = null;
        }
        if (!at) {
            this.dropLine?.remove();
            this.dropLine = null;
            return;
        }
        if (!this.dropLine) {
            this.dropLine = this.host.ownerDocument.createElement('div');
            this.dropLine.className = 'ed-drop-caret';
            this.pages.append(this.dropLine);
        }
        const spot = this.spot(at);
        const tall = (at.height * this.scale) / AU;
        Object.assign(this.dropLine.style, { left: `${spot.left}px`, top: `${spot.top}px`, height: `${tall}px` });
        if (field) {
            // A field carried into a line: an outline of it stands beside the caret, on the side the line goes on.
            if (!this.dropChip) {
                this.dropChip = this.host.ownerDocument.createElement('div');
                this.dropChip.className = 'ed-drop-chip';
                this.pages.append(this.dropChip);
            }
            const k = this.scale / AU;
            const wide = Math.min(Math.max(field.width * k, 24), 110);
            const high = Math.min(Math.max(field.height * k, 12), tall);
            const left = this.sheet.rtl ? spot.left - 5 - wide : spot.left + 5;
            Object.assign(this.dropChip.style, { left: `${left}px`, top: `${spot.top + (tall - high) / 2}px`, width: `${wide}px`, height: `${high}px` });
        }
    }

    /**
     * Take the picked text to a place of a page — with its looks, its fields and its pictures —
     * or, with `copy`, put a copy of it there: what drawing picked text with the mouse does. One
     * step to take back. False where the place lies in the picked text itself, or nothing is picked.
     */
    movePicked(page, x, y, copy = false) {
        const to = this.aim(page, x, y);
        if (!this.picked() || !to || to.inside) {
            return false;
        }
        const [html, words, source] = [this.engine.picked_html(), this.engine.picked_text(), this.engine.selection()];
        let done = false;
        this.together(() => {
            this.send(new Request().click(page, x, y, false));
            done = (html && this.bring(html)) || Boolean(this.insert(words)?.docChanged);
            if (!done || copy) {
                return;
            }
            // What was picked is still held by its ends, wherever the new text pushed it.
            const after = this.engine.selection();
            if (this.send(new Request().select(source)).results[0]?.selected) {
                this.run('delete-backward');
            }
            this.send(new Request().select(after), true);
        });
        return done;
    }

    /**
     * Take the looks of the text at the caret, or of the picked text where all of it shares
     * them, to give to the text the mouse picks next — once; `dropLooks()` or Escape gives it up.
     * While they are held the pointer over the pages says so. Says the looks taken.
     */
    copyLooks() {
        const { props, mixed } = this.look();
        const looks = {};
        for (const name of LOOKS) {
            if (props[name] !== undefined && props[name] !== null && props[name] !== false && !mixed.includes(name)) {
                looks[name] = props[name];
            }
        }
        this.brush = looks;
        this.pages.style.cursor = 'copy';
        this.told();
        return looks;
    }

    /** Give up the looks taken by `copyLooks`. */
    dropLooks() {
        if (this.brush) {
            this.brush = null;
            this.pages.style.cursor = '';
            this.told();
        }
    }

    /** Tell the listeners that what a toolbar shows changed, though the document did not. */
    told() {
        const told = { ...this.state, docChanged: false, selectionChanged: false, results: [] };
        for (const listener of this.listeners) {
            listener(told);
        }
    }

    /**
     * A list of the document's titles, each with the page it stands on, led up to by dots: put in
     * at the caret, a line a title, set in by its level. Its lines are known by names of their own
     * (`contents-0`, `contents-1`, …), so that putting it in again where one stands already only
     * writes anew what changed — more or fewer titles, other words, other pages. Says how many
     * titles it lists; none where the document has no titles.
     */
    contents() {
        const mine = (ref) => /^contents-\d+$/.test(ref ?? '');
        // Every page is made before the titles are asked for: each must know the page it is on.
        const listed = () => {
            for (let turn = 0; turn < 5000 && !this.state.complete; turn += 1) {
                this.send(new Request().layout(200));
            }
            return (this.ask('titles') ?? []).filter((title) => title.page !== undefined);
        };
        const line = (title) => `${title.number ? `${title.number} ` : ''}${title.text}\t${title.page + 1}`;
        const step = 18 * AU;
        const wide = Math.round((this.sheet.width - this.sheet.start - this.sheet.end) * AU);
        const titles = listed();
        const old = (this.ask('blocks') ?? []).filter((block) => mine(block.ref));
        if (!titles.length && !old.length) {
            return 0;
        }
        const set = (title) => {
            const inset = Math.min(Math.max((title.level ?? 1) - 1, 0), 5) * step;
            this.run('set-tabs', { value: `${wide - inset}:e:d` });
            this.run('set-indent', { 'indent-start': inset || null });
        };
        this.together(() => {
            if (!old.length) {
                // Written at the caret, a line a title: in the empty block the caret stands in, or
                // before what stood after the caret, which keeps what it said of itself.
                if (!this.engine.at_empty()) {
                    this.run('split-block');
                }
                const lone = this.engine.at_empty();
                const was = this.look().attrs;
                titles.forEach((title, at) => {
                    if (lone && at > 0) {
                        this.run('split-block');
                    }
                    this.run('insert-text', { text: line(title) });
                    this.run('set-ref', { value: `contents-${at}` });
                    set(title);
                    if (!lone) {
                        this.run('split-block');
                    }
                });
                if (!lone) {
                    this.run('set-tabs', was.tabs ? { value: was.tabs } : {});
                    this.run('set-indent', { 'indent-start': was['indent-start'] ?? null });
                }
            } else {
                // The list that stands there: lines too many go, lines missing come after its last.
                for (let at = old.length - 1; at >= titles.length; at -= 1) {
                    this.run('remove-block', { ref: `contents-${at}` });
                }
                // A line added, or one that stood for a list never made, is set as the list's lines are.
                const kept = this.engine.selection();
                const bare = old.length === 1 && !old[0].text ? [0] : [];
                for (let at = old.length; at < titles.length; at += 1) {
                    this.run('add-block', { after: `contents-${at - 1}`, text: line(titles[at]), ref: `contents-${at}` });
                    bare.push(at);
                }
                for (const at of bare.filter((at) => at < titles.length)) {
                    this.run('pick-block', { ref: `contents-${at}` });
                    set(titles[at]);
                }
                if (bare.length) {
                    this.unpick(kept);
                }
            }
            // The list itself may have moved the titles to other pages: what it says is made true.
            const now = listed();
            const there = new Map((this.ask('blocks') ?? []).filter((block) => mine(block.ref)).map((block) => [block.ref, block.text]));
            now.forEach((title, at) => {
                if (there.has(`contents-${at}`) && there.get(`contents-${at}`) !== line(title)) {
                    this.run('write-block', { ref: `contents-${at}`, text: line(title) });
                }
            });
        });
        return titles.length;
    }

    /**
     * A while after the user's own change, the list `contents()` wrote, or a Word file's, is
     * written again from the titles and their pages, as part of that change's step to take back.
     * Not while they compose, suggest or only read.
     */
    keepContents() {
        clearTimeout(this.contentsDue);
        this.contentsDue = setTimeout(() => {
            if (this.composing) {
                this.keepContents();
                return;
            }
            const listed = (this.ask('blocks') ?? []).some((block) => /^contents-\d+$/.test(block.ref ?? ''));
            if (!listed || !this.editable || this.seat === 'reader' || this.suggests) {
                return;
            }
            this.freshening = true;
            try {
                this.amend(() => this.contents());
            } finally {
                this.freshening = false;
            }
        }, 800);
    }

    /**
     * What the document holds, counted: `{ words, characters, spaced, pages, picked }` — its
     * words, its characters without and with the spaces between them, its pages, and the same
     * of the picked text (`null` where nothing is picked).
     */
    count() {
        const tally = (text) => {
            const plain = text.replaceAll('\uFFFC', '');
            let words = 0;
            if (typeof Intl !== 'undefined' && Intl.Segmenter) {
                for (const part of new Intl.Segmenter(undefined, { granularity: 'word' }).segment(plain)) {
                    words += part.isWordLike ? 1 : 0;
                }
            } else {
                words = plain.split(/\s+/u).filter(Boolean).length;
            }
            const spaced = [...plain.replaceAll(/[\n\r\t]/gu, '')].length;
            return { words, characters: [...plain.replaceAll(/\s/gu, '')].length, spaced };
        };
        const picked = this.picked() ? tally(this.engine.picked_text()) : null;
        return { ...tally(this.text()), pages: this.state.pages, picked };
    }

    /**
     * The picture last pressed on — in its line or floating, kept as it is or not — as
     * `ask('images')` tells it, with its `index` among the document's pictures: what a menu about
     * a picture is about. Null once something else was pressed or typed, or the picture is gone.
     */
    pictureHeld() {
        if (!this.pictured) {
            return null;
        }
        const found = (this.ask('images') ?? [])[this.pictured.index];
        if (!found || (found.src ?? null) !== this.pictured.src) {
            this.pictured = null;
            return null;
        }
        return { ...found, index: this.pictured.index };
    }

    /**
     * Let the user say in words what a picture shows — the picture of that number among the
     * document's —, in a small box at the picture. Resolves with whether the words changed.
     */
    async describePicture(index) {
        const found = (this.ask('images') ?? [])[index];
        if (!found) {
            return false;
        }
        const said = await this.askWords(found.alt ?? '', { label: this.words.alt, at: found });
        // The picture may have gone, or another may stand at its number, while the user wrote.
        const now = (this.ask('images') ?? [])[index];
        if (said === null || !now || (now.src ?? null) !== (found.src ?? null)) {
            return false;
        }
        return this.run('set-image-alt', { index, value: said })?.changed === true;
    }

    /**
     * Let the user cut a picture to a part of itself: the picture of that number among the
     * document's is laid over the editor with a frame to draw in. The part is a file of its own,
     * kept as any picture the user brings (`upload`, or in the document where it is small), and
     * shown in the picture's place, as large as that part of it was. Resolves with whether the
     * picture changed: not one that is kept as it is, nor one that cannot be fetched whole.
     */
    async cropPicture(index) {
        const found = (this.ask('images', { whole: true }) ?? [])[index];
        if (!found?.src || found.locked || found.width === undefined) {
            return false;
        }
        let bitmap;
        try {
            const got = await fetch(this.resolve(found.src), { credentials: 'same-origin' });
            if (!got.ok) {
                return false;
            }
            bitmap = await createImageBitmap(await got.blob());
        } catch {
            return false;
        }
        const cut = await crop(this.host, bitmap, this.words);
        this.focus();
        const src = cut && (await this.keep(cut.file));
        // The picture may have gone, or another may stand at its number, while the user cut.
        const now = (this.ask('images', { whole: true }) ?? [])[index];
        if (!src || now?.src !== found.src) {
            return false;
        }
        const side = (units, share) => Math.max(AU, Math.round(units * share));
        const size = { width: side(found.width, cut.share.width), height: side(found.height, cut.share.height) };
        return this.run('set-image-source', { index, src, ...size })?.changed === true;
    }

    /** The address a picture's file is kept at: the application's, or the file itself where it is small. */
    async keep(file) {
        if (this.upload) {
            // An application that could not keep the file says so by answering nothing, or by
            // failing: either way no picture is put in, and the failure is the application's to show.
            try {
                return (await this.upload(file)) || null;
            } catch {
                return null;
            }
        }
        if (file.size > KEPT_INSIDE) {
            return null;
        }
        return new Promise((done, failed) => {
            const reader = new FileReader();
            reader.onload = () => done(reader.result);
            reader.onerror = failed;
            reader.readAsDataURL(file);
        });
    }

    /**
     * How the user is asked for a line of words, given what is there now: a small box of the
     * editor's own at a place of a page (`at`: `{ page, x, y, height }`; the caret without one).
     * Resolves with the words, or `null` for never mind.
     */
    askWords(now, { label = '', at = null } = {}) {
        const doc = this.host.ownerDocument;
        this.asking?.remove();
        const box = doc.createElement('form');
        box.className = 'ed-ask';
        const field = doc.createElement('input');
        field.type = 'text';
        field.value = now;
        field.placeholder = label;
        field.setAttribute('aria-label', label);
        field.dir = 'auto';
        const take = doc.createElement('button');
        take.type = 'submit';
        take.textContent = this.words.ok;
        box.append(field, take);
        const spot = at ?? this.state.caret;
        const k = this.scale / AU;
        box.style.left = `${spot ? Math.min(Math.max(this.leftOf(spot.page) + spot.x * k - 20, 4), Math.max(this.pageWidth - 300, 4)) : 4}px`;
        box.style.top = `${spot ? this.top(spot.page) + (spot.y + spot.height) * k + 6 : 4}px`;
        this.asking = box;
        this.pages.append(box);
        return new Promise((answer) => {
            const done = (words) => {
                box.remove();
                this.asking = null;
                this.focus();
                answer(words);
            };
            box.addEventListener('submit', (event) => {
                event.preventDefault();
                done(field.value.trim());
            });
            box.addEventListener('keydown', (event) => {
                event.stopPropagation();
                if (event.key === 'Escape') {
                    done(null);
                }
            });
            box.addEventListener('pointerdown', (event) => event.stopPropagation());
            const away = (event) => {
                if (!box.contains(event.target)) {
                    doc.removeEventListener('pointerdown', away, true);
                    if (this.asking === box) {
                        done(null);
                    }
                }
            };
            doc.addEventListener('pointerdown', away, true);
            field.focus();
            field.select();
        });
    }

    /**
     * How the user is asked for a link's address, given the one there is (`''` for none): a small
     * box of the editor's own beside the caret, with the address to write, a button that takes it
     * and — where there is a link — one that takes the link away. Enter takes, Escape gives up.
     * Resolves with the address, `''` for no link, `null` for never mind. Replace it to show the
     * application's own box; its words are `options.words` (`link`, `ok`, `remove`).
     */
    askLink(now) {
        const doc = this.host.ownerDocument;
        this.asking?.remove();
        const box = doc.createElement('form');
        box.className = 'ed-ask';
        const field = doc.createElement('input');
        // Not a field of addresses the browser checks: `www.example.com` is taken as it is written.
        field.type = 'text';
        field.inputMode = 'url';
        field.value = now;
        field.placeholder = this.words.link;
        field.setAttribute('aria-label', this.words.link);
        field.dir = 'ltr';
        const take = doc.createElement('button');
        take.type = 'submit';
        take.textContent = this.words.ok;
        box.append(field, take);
        const { caret } = this.state;
        const k = this.scale / AU;
        const left = caret ? Math.min(Math.max(this.leftOf(caret.page) + caret.x * k - 20, 4), Math.max(this.pageWidth - 300, 4)) : 4;
        box.style.left = `${left}px`;
        box.style.top = `${caret ? this.top(caret.page) + (caret.y + caret.height) * k + 6 : 4}px`;
        this.asking = box;
        this.pages.append(box);
        return new Promise((answer) => {
            const done = (address) => {
                box.remove();
                this.asking = null;
                this.focus();
                answer(address);
            };
            if (now) {
                const none = doc.createElement('button');
                none.type = 'button';
                none.dataset.does = 'remove';
                none.textContent = this.words.remove;
                none.addEventListener('click', () => done(''));
                box.append(none);
            }
            box.addEventListener('submit', (event) => {
                event.preventDefault();
                done(field.value.trim());
            });
            box.addEventListener('keydown', (event) => {
                event.stopPropagation();
                if (event.key === 'Escape') {
                    done(null);
                }
            });
            // A press in the box is the box's: it puts no caret on the page under it; a press
            // anywhere else is never mind.
            box.addEventListener('pointerdown', (event) => event.stopPropagation());
            const away = (event) => {
                if (!box.contains(event.target)) {
                    doc.removeEventListener('pointerdown', away, true);
                    if (this.asking === box) {
                        done(null);
                    }
                }
            };
            doc.addEventListener('pointerdown', away, true);
            field.focus();
            field.select();
        });
    }

    /**
     * The caret a window's height further down or up: a click, in the request, where it would
     * stand then, and the pages scrolled as far. Null where the caret is not on a page yet.
     */
    paged(way, extend, request) {
        const { caret } = this.state;
        if (!caret) {
            return null;
        }
        const far = way * Math.max(this.host.clientHeight - 60, 80);
        const spot = this.spot(caret);
        const pages = this.pages.getBoundingClientRect();
        const most = this.pages.offsetHeight - 2;
        const down = Math.min(Math.max(spot.top + (caret.height * this.scale) / AU / 2 + far, 1), most);
        const { page, x, y } = this.place({ clientX: pages.left + spot.left, clientY: pages.top + down });
        this.host.scrollTop += far;
        return request.click(page, x, y, extend);
    }

    /** A new request, saying first that the user paused if the last key was a while ago. */
    request() {
        const now = performance.now();
        const paused = this.breakNext || now - (this.lastKey ?? 0) > 1000;
        this.lastKey = now;
        this.breakNext = false;
        return paused ? new Request().pause() : new Request();
    }

    /**
     * The request a key stands for, if it is one of the editor's. A key that is none — a letter,
     * which arrives as text — leaves the time of the last key alone: the pause before it is seen
     * by the text it types. A key that changes looks or what a block is ends the step of typing
     * before it: what is typed next is taken back on its own.
     */
    key(event) {
        const [was, broke] = [this.lastKey, this.breakNext];
        const made = keyRequest(this, event);
        if (!made) {
            [this.lastKey, this.breakNext] = [was, broke];
        } else if ((event.ctrlKey || event.metaKey) && !['z', 'y'].includes(shortcutKey(event))) {
            this.breakNext = true;
        }
        return made;
    }

    /** Text arrived in the unseen field: from a key, a word list or a finished composition. */
    typed() {
        if (this.composing) {
            return;
        }
        const text = this.settled ? this.input.value : '';
        this.input.value = '';
        if (text) {
            this.insert(text);
        }
    }

    /** The text being composed is now this: put it in place of what was composed so far. */
    compose(text) {
        const now = (text ?? '').replace(/[\r\n]/g, '');
        if (this.composed === 0 && !now) {
            return;
        }
        // A pause before composing starts a step to undo; a pause while composing does not.
        if (this.composed === 0 && this.state.caret) {
            this.under = { ...this.state.caret };
        }
        const request = this.composed > 0 ? new Request() : this.request();
        const args = this.composed > 0 ? { text: now, replace: this.composed } : { text: now };
        const [done] = this.send(request.run('insert-text', args), true).results.slice(-1);
        if (!done.refused) {
            this.composed = now.length;
        } else if (now) {
            // What was composed is no longer before the caret — someone else wrote there: the text
            // goes in as typed.
            const [typed] = this.send(new Request().run('insert-text', { text: now }), true).results;
            this.composed = typed.refused ? 0 : now.length;
        }
    }

    /** Put plain text at the caret; each line end starts a new block. */
    insert(text) {
        const request = this.request();
        // A word is a step of its own to take back: the space after a word starts a new one.
        const spaces = /^\s+$/u.test(text);
        if (spaces && this.typedLast === false && request.empty) {
            request.pause();
        }
        this.typedLast = spaces;
        const before = request.words.length;
        text.split(/\r\n|\r|\n/).forEach((line, index) => {
            if (index > 0) {
                request.run('split-block');
            }
            if (line) {
                request.run('insert-text', { text: line });
            }
        });
        return request.words.length === before ? null : this.send(request, true);
    }

    copy(event, cut) {
        const text = this.engine.picked_text();
        if (!text) {
            return;
        }
        event.preventDefault();
        event.clipboardData.setData('text/plain', text);
        // With its looks, titles, lists and tables, for wherever takes them — this editor too.
        event.clipboardData.setData('text/html', this.engine.picked_html());
        if (cut) {
            this.send(new Request().run('delete-backward'), true);
        }
    }

    paste(event) {
        event.preventDefault();
        // A picture on the clipboard is put in as a picture.
        const brought = [...(event.clipboardData.files ?? [])].find((file) => PICTURES.test(file.type));
        if (brought) {
            this.insertPicture(brought);
            return;
        }
        // What was copied with its looks goes in with them — unless the user asked for the words
        // alone, with the shift key.
        const plain = this.plainly;
        this.plainly = false;
        const words = event.clipboardData.getData('text/plain');
        // An address pasted over picked text makes that text lead there.
        const address = words.trim();
        if (!plain && this.engine.picked_text() && /^(https?:\/\/|mailto:)\S+$/i.test(address) && address.length <= 2048) {
            const [linked] = this.send(this.request().run('set-link', { value: address }), true).results.slice(-1);
            if (linked.changed) {
                return;
            }
        }
        // Lines that came as words alone and each start as an item does are the list they are.
        const rich = plain ? '' : event.clipboardData.getData('text/html');
        if (rich && this.bring(rich)) {
            return;
        }
        // Words alone: what they say they are — a list, looks, links — is made of them; one
        // line keeps the spaces at its ends, which a paragraph of HTML would lose.
        const [, lead, core, trail] = /^(\s*)([\s\S]*?)(\s*)$/.exec(words);
        const line = !core.includes('\n');
        // Several lines with spaces before them, or more than a line's end after them, go in as
        // they were written: what is made of words keeps none of that.
        const kept = line || (lead === '' && /^(\r?\n)?$/.test(trail));
        const made = plain || !kept ? null : listed(core);
        const done = made && this.together(() => {
            if (line && lead) {
                this.insert(lead);
            }
            // Where nothing of it could go in after all, the words go in as they came — once.
            if (!this.bring(made)) {
                this.insert(line ? core + trail : words);
            } else if (trail && (line || !/^<[ou]l>/.test(made))) {
                // A list ends with its last item: the line's end after it starts no item more.
                this.insert(trail);
            }
            return true;
        });
        if (!done) {
            this.insert(words);
        }
    }

    /**
     * The text of the caret's block from its start to the caret, where nothing is picked: what a
     * page reads after a change to know that a sign was typed at the start of a line — a `/` that
     * opens its menu at `state.caret`. Empty where text is picked.
     */
    before() {
        return this.engine.before_caret();
    }

    /**
     * Put a Word file's content (.docx: a `File`, a `Blob` or its bytes) in at the caret, with its
     * titles, lists, tables, looks, links and pictures. With `sheet` true the document also takes
     * the file's sheet — its size, its margins, the side it starts at — and the words at the head
     * and the foot of its pages, each section's and even pages' own: what opening a Word file as a
     * new document does. Resolves false
     * where the file is not one, or nothing of it could go in.
     */
    async bringWord(file, { sheet = false, left = null } = {}) {
        let found = null;
        try {
            found = await readWord(file, { without: this.without, into: sheet ? null : this.sheetNow().rtl });
        } catch {
            // Not a file that can be read as one.
        }
        if (!found?.content) {
            return false;
        }
        // The sections there are before: those the file brings are the others.
        const had = new Set(sheet ? (this.ask('sections') ?? []).map((one) => one.id).filter(Boolean) : []);
        const request = this.request();
        // How the file's first section numbers its pages is the document's: said before the
        // content, whose later sections keep their own.
        const numbered = sheet && found.numbers;
        if (numbered) {
            request.run('set-section', found.numbers);
        }
        request.run('paste', found.content);
        // A long file comes in parts: each goes into a new block under the one before.
        for (const part of found.more ?? []) {
            request.run('split-block').run('paste', part);
        }
        // The sheet; what stands at the head and the foot of pages, as blocks with their looks
        // where the file has such, each in place of what stood there; a first page that shows
        // none of its own.
        const ends = found.ends ?? {};
        const more = [];
        if (sheet) {
            more.push(['set-page', found.sheet]);
            more.push(['set-notes-place', found.footnotes && { value: 'foot' }]);
            for (const [into, content] of Object.entries(ends)) {
                if (content) {
                    more.push(['paste', { ...content, into }]);
                }
            }
            for (const [name, into, line] of [['page-head', 'head', found.head], ['page-foot', 'foot', found.foot]]) {
                if (ends[into] && found.titled && !ends[`first-${into}`]) {
                    more.push([`set-${name}`, { 'skip-first': true }]);
                } else if (!ends[into] && line) {
                    more.push([into === 'head' ? 'set-header' : 'set-footer', line]);
                }
            }
        }
        const run = more.filter(([, said]) => said);
        for (const [name, said] of run) {
            request.run(name, said);
        }
        // What the content's own command answered: the answers of the others come after it.
        const { results } = this.send(request, true);
        // Later sections' own heads and feet, each named by the block its section starts at.
        if (sheet && found.sections?.length) {
            const starts = (this.ask('sections') ?? []).map((one) => one.id).filter((id) => id && !had.has(id));
            const own = this.request();
            for (const { at, into, content } of found.sections) {
                const section = starts[at];
                const end = into.endsWith('head') ? 'head' : 'foot';
                if (!section) {
                    continue;
                }
                if (content) {
                    own.run('paste', { ...content, into, section });
                } else {
                    own.run(`add-page-${end}`, { section, first: into.startsWith('first'), even: into.startsWith('even') });
                }
            }
            this.send(own);
        }
        // The file's table of contents is this editor's own from now on: written again from the titles.
        if (found.contents) {
            this.contents();
        }
        left?.push(...(found.left ?? []));
        return results.slice(numbered ? 1 : 0, results.length - run.length).some((done) => done?.changed);
    }

    /**
     * A block as HTML, with its looks, its kind and its fields — the block of that name or id, or
     * with `through` every block from it to a later one: what an application keeps of a block
     * before it changes it, to put it back (`replaceWith`). Null where there is no such block.
     * The caret stays where it was.
     */
    htmlOf(ref, through) {
        const kept = this.engine.selection();
        const picked = this.send(this.request().run('pick-block', through ? { ref, from: 0, through } : { ref })).results.at(-1);
        const html = picked?.refused ? null : this.engine.picked_html();
        this.unpick(kept);
        return html;
    }

    /** Put the caret back where it stood, as `engine.selection()` told it — or nowhere, if it stood nowhere. */
    unpick(kept) {
        if (kept.length > 0) {
            this.send(new Request().select(kept));
        } else {
            this.engine.deselect();
            this.send(new Request());
        }
    }

    /**
     * The body of a clause as HTML, with its looks, lists, fields and tables — a table that
     * stands first or last in it too; null where there is none. What `putClauseWording` takes.
     */
    clauseHtml(id) {
        const kept = this.engine.selection();
        const picked = this.send(this.request().run('pick-clause-body', { id })).results.at(-1);
        let html = picked?.selected ? this.engine.picked_html() : null;
        this.unpick(kept);
        // Before a table that stands first the body is picked from the end of the title: the
        // title itself, with none of its words, is no part of the body.
        if (html) {
            const read = new DOMParser().parseFromString(html, 'text/html');
            const first = read.body.firstElementChild;
            if (/^clause\?(.*&)?title=b:1/.test(first?.getAttribute('data-ed-block') ?? '') && first.textContent === '') {
                first.remove();
                html = read.body.innerHTML;
            }
        }
        return html;
    }

    /**
     * Put HTML in the place of what a block holds — or of every block from it `through` a later
     * one — as one step to take back: what an assistant's rewriting of a paragraph is, and what
     * puts back what `htmlOf` gave. The caret stays where it was. False where there is no such
     * block or nothing of the HTML could go in.
     */
    replaceWith(html, ref, through) {
        const kept = this.engine.selection();
        const done = this.together(() => {
            const picked = this.send(this.request().run('pick-block', through ? { ref, from: 0, through } : { ref })).results.at(-1);
            return !picked?.refused && this.bring(html);
        });
        this.unpick(kept);
        return Boolean(done);
    }

    /**
     * Put what a clipboard holds as HTML in at the caret; false where nothing of it could go in.
     * With `after` — the name an application gave a block, or the block's own id, or `true` for
     * the document's last block — it is put in blocks of its own after that block and the caret
     * stays where it was: what an application adds to the document (`view.bring('<h2>Terms</h2>
     * <ul><li>…</li></ul>', { after: 'opening', ref: 'terms' })`; `ref` names the first block
     * brought).
     */
    bring(html, { after, ref } = {}) {
        const content = brought(html, this.without);
        if (!content) {
            return false;
        }
        if (after !== undefined && after !== null && after !== false) {
            content.after = after;
            if (ref) {
                content.ref = ref;
            }
        }
        // Pictures the document had before are kept somewhere already.
        const had = this.upload ? new Set((this.ask('images', { whole: true }) ?? []).map((image) => image.src)) : null;
        const mark = this.engine.steps();
        // What is put after a block elsewhere leaves the caret, and the window, where they are.
        const [done] = this.send(this.request().run('paste', content), content.after === undefined).results.slice(-1);
        if (done.changed && had) {
            const named = Object.entries(content).filter(([name]) => name.endsWith('.image'));
            const foreign = [...new Set(named.map(([, src]) => src))].filter((src) => !had.has(src) && !this.keeps(src));
            if (foreign.length > 0) {
                this.keeping = this.keepPasted(foreign, mark);
            }
        }
        return Boolean(done.changed);
    }

    /**
     * Have the application keep the pictures that came in with pasted text from somewhere else —
     * written into the HTML, or at another site's address — and name them in the document by where
     * it keeps them. A picture that cannot be fetched stays at the address it came with. One step
     * with the paste to take back, unless the user went on writing meanwhile.
     */
    async keepPasted(addresses, mark) {
        let after = this.engine.steps();
        for (const from of addresses) {
            let src = null;
            try {
                const answer = await fetch(from);
                const file = answer.ok ? await answer.blob() : null;
                if (file && PICTURES.test(file.type)) {
                    src = await this.upload(new File([file], `pasted.${file.type.split('/')[1]}`, { type: file.type }));
                }
            } catch {
                src = null;
            }
            if (!src || !this.engine) {
                continue;
            }
            const alone = this.engine.steps() === after;
            (this.ask('images', { whole: true }) ?? []).forEach((image, index) => {
                if (image.src === from) {
                    // Only where it is had from changes: it stays as large as it is.
                    this.run('set-image-source', { index, src }, { still: true });
                }
            });
            if (alone) {
                this.engine.join_since(mark);
            }
            after = this.engine.steps();
        }
    }

    /**
     * Put another wording in the place of a clause's, from HTML — with its looks, lists, tables, and
     * the fields this editor copied as themselves: the clause named `id`, or the caret's. `title`,
     * if said, is the title's new words; `variant` which wording of the library's clause this is.
     * False where there is no such clause or nothing of the HTML could go in.
     */
    putClauseWording(html, { id, title, variant } = {}) {
        const content = brought(html, this.without);
        if (!content) {
            return false;
        }
        for (const [name, said] of Object.entries({ id, title, variant })) {
            if (said !== undefined && said !== null) {
                content[name] = said;
            }
        }
        const [done] = this.send(this.request().run('put-clause-wording', content), true).results.slice(-1);
        return Boolean(done.changed);
    }

    /**
     * Put a picture the user brought — chosen, pasted or dropped: a `File` — at the caret. The
     * application's `upload(file)` says the address it is kept at; without one a picture small
     * enough is kept in the document itself. It stands as large as it is, no wider than a column.
     * Resolves with whether it was put in: not a file that is no PNG, JPEG, GIF or WebP, nor one too
     * large to keep in the document. With a place of a page (`{ page, x, y }`) it floats with its
     * corner there, where otherwise it stands in the line.
     */
    async insertPicture(file, floats = null) {
        if (!PICTURES.test(file.type)) {
            return false;
        }
        const src = await this.keep(file);
        if (!src) {
            return false;
        }
        // A picture's dots are 1/96 inch each; a point is 1/72.
        const shape = await createImageBitmap(file);
        let [width, height] = [shape.width * 0.75, shape.height * 0.75];
        if (width > WIDEST) {
            [width, height] = [WIDEST, (height * WIDEST) / width];
        }
        const size = { width: Math.max(1, Math.round(width)) * AU, height: Math.max(1, Math.round(height)) * AU };
        if (!floats) {
            this.send(new Request().run('insert-image', { src, ...size }), true);
            return true;
        }
        // Put in, then taken from its line to the place: one step to take back.
        this.together(() => {
            const was = this.ask('images') ?? [];
            this.send(new Request().run('insert-image', { src, ...size }), true);
            // The pictures are told as the text reads: the new one is where the two tellings first
            // differ in what they show, or at the end where they do not.
            const now = this.ask('images') ?? [];
            const differs = now.findIndex((image, at) => image.src !== was[at]?.src);
            const index = differs >= 0 ? differs : now.length - 1;
            if (index < 0 || now.length !== was.length + 1) {
                return;
            }
            // It floats at its block's corner first, is seen there, and is taken the rest of the way.
            this.run('set-image-place', { index, x: 0, y: 0 });
            const first = (this.ask('images') ?? [])[index];
            if (first && first.page === floats.page) {
                const [across, down] = [Math.round(floats.x - first.x), Math.round(floats.y - first.y)];
                this.run('set-image-place', { index, x: across, y: down });
                // In a block that reads from the right, further across is further left.
                const then = (this.ask('images') ?? [])[index];
                if (then && (then.x - first.x) * across < 0) {
                    this.run('set-image-place', { index, x: -across, y: down });
                }
            }
        });
        return true;
    }

    /** Take the listeners off and the pages out of the host. */
    destroy() {
        clearTimeout(this.waiting);
        this.resizes.disconnect();
        this.pages.remove();
        this.host.classList.remove('ed-host');
    }
}

/** A cheap fingerprint of some bytes: enough to tell that a page must be drawn again. */
function signature(bytes) {
    let hash = 0x811c9dc5;
    for (let at = 0; at < bytes.length; at += 1) {
        hash = Math.imul(hash ^ bytes[at], 0x01000193);
    }
    return `${bytes.length}:${hash >>> 0}`;
}

/** A colour as four bytes — red, green, blue, how solid — from four bytes or a CSS colour; 0 for none. */
function rgba(value) {
    if (typeof value === 'number') {
        return value >>> 0;
    }
    const said = String(value ?? '').trim();
    const hex = /^#([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(said);
    if (hex) {
        return ((parseInt(hex[1], 16) << 8) | parseInt(hex[2] ?? 'ff', 16)) >>> 0;
    }
    const parts = /^rgba?\(([^)]*)\)$/i.exec(said)?.[1].split(/[\s,/]+/).filter(Boolean).map(Number);
    if (!parts || parts.length < 3 || parts.some(Number.isNaN)) {
        return 0;
    }
    const [red, green, blue, alpha = 1] = parts;
    return (((red & 255) << 24) | ((green & 255) << 16) | ((blue & 255) << 8) | Math.round(alpha * 255)) >>> 0;
}
