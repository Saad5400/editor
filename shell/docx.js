// A Word file (.docx) read into the content the `paste` command is told: blocks of text with their
// looks, titles, items of lists, tables, links and pictures. The file is a zip of XML parts; the
// browser unpacks and reads them. Nothing in it is run.

import { said, squared } from './clip.js';

const W = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main';
const R = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const A = 'http://schemas.openxmlformats.org/drawingml/2006/main';
const WP = 'http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing';
const V = 'urn:schemas-microsoft-com:vml';
const MC = 'http://schemas.openxmlformats.org/markup-compatibility/2006';
/** How far a picture floats, either way, in 1/64 point. */
const FAR = 4000 * 64;
/** As many as the command takes, and the largest picture carried inside a document. */
// `blocks` and `rows` are what one `paste` and one table take; a file may hold more of both, up
// to `file` blocks and `long` rows of one table, and is handed over in parts.
const MOST = { blocks: 4000, runs: 2000, rows: 100, cols: 20, tables: 3, picture: 3 << 20, part: 64 << 20, file: 200000, long: 20000 };
/** The colours Word names for a marker's ink. */
const MARKERS = {
    yellow: 0xffff00ff, green: 0x00ff00ff, cyan: 0x00ffffff, magenta: 0xff00ffff, blue: 0x0000ffff, red: 0xff0000ff,
    darkBlue: 0x000080ff, darkCyan: 0x008080ff, darkGreen: 0x008000ff, darkMagenta: 0x800080ff, darkRed: 0x800000ff,
    darkYellow: 0x808000ff, darkGray: 0x808080ff, lightGray: 0xc0c0c0ff, black: 0x000000ff,
};
const KINDS = { png: 'png', jpg: 'jpeg', jpeg: 'jpeg', gif: 'gif', webp: 'webp' };

/** The parts of a zip file by name: each a function that unpacks it. */
function parts(bytes) {
    const data = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    // The index's end is the last record of the file; a note may follow it.
    let end = bytes.length - 22;
    while (end >= 0 && data.getUint32(end, true) !== 0x06054b50) {
        end -= 1;
    }
    if (end < 0) {
        return null;
    }
    const found = new Map();
    let at = data.getUint32(end + 16, true);
    for (let left = data.getUint16(end + 10, true); left > 0 && at + 46 <= bytes.length; left -= 1) {
        if (data.getUint32(at, true) !== 0x02014b50) {
            return null;
        }
        const method = data.getUint16(at + 10, true);
        const [packed, whole] = [data.getUint32(at + 20, true), data.getUint32(at + 24, true)];
        const [name, extra, note] = [data.getUint16(at + 28, true), data.getUint16(at + 30, true), data.getUint16(at + 32, true)];
        const local = data.getUint32(at + 42, true);
        const path = new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + name));
        found.set(path, async () => {
            if (whole > MOST.part || local + 30 > bytes.length) {
                return null;
            }
            const start = local + 30 + data.getUint16(local + 26, true) + data.getUint16(local + 28, true);
            const stored = bytes.subarray(start, start + packed);
            if (method === 0) {
                return stored;
            }
            if (method !== 8) {
                return null;
            }
            const unpacked = new Blob([stored]).stream().pipeThrough(new DecompressionStream('deflate-raw'));
            return new Uint8Array(await new Response(unpacked).arrayBuffer());
        });
        at += 46 + name + extra + note;
    }
    return found;
}

/** A part read as XML, or null where there is none. */
async function xml(found, path) {
    const bytes = await found.get(path)?.();
    if (!bytes) {
        return null;
    }
    const parsed = new DOMParser().parseFromString(new TextDecoder().decode(bytes), 'application/xml');
    return parsed.getElementsByTagName('parsererror').length ? null : parsed;
}

/** The children of an element that are Word's elements of a name. */
const children = (element, name) => [...(element?.children ?? [])].filter((child) => child.namespaceURI === W && child.localName === name);
const child = (element, name) => children(element, name)[0] ?? null;
const value = (element, name = 'val') => element?.getAttributeNS(W, name) ?? null;
/** Whether a setting that is on by being there is on: Word turns it off with a nought. */
const on = (element) => element !== null && !['0', 'false', 'off', 'none'].includes(value(element) ?? '1');

/** The kind of list a way of numbering makes. */
function listed(format) {
    return (
        { levelled: 'legal', bullet: 'bullet', decimal: 'decimal', lowerLetter: 'alpha', upperLetter: 'alpha', lowerRoman: 'roman', upperRoman: 'roman', arabicAbjad: 'abjad', arabicAlpha: 'abjad', hindiNumbers: 'arabic-indic' }[format] ?? 'decimal'
    );
}

/** What the file's own parts say that its text refers to: titles' styles, lists, links, pictures. */
async function setting(found) {
    const about = { levels: new Map(), lists: new Map(), targets: new Map(), styles: new Map(), usual: null, every: { p: null, r: null }, left: new Set() };
    const styles = await xml(found, 'word/styles.xml');
    // What every paragraph and every run has unless a style or the text itself says otherwise.
    const defaults = child(styles?.documentElement, 'docDefaults');
    about.every = { p: child(child(defaults, 'pPrDefault'), 'pPr'), r: child(child(defaults, 'rPrDefault'), 'rPr') };
    for (const style of children(styles?.documentElement, 'style')) {
        const id = value(style, 'styleId');
        about.styles.set(id, { p: child(style, 'pPr'), r: child(style, 'rPr'), based: value(child(style, 'basedOn')), name: value(child(style, 'name')) ?? '' });
        if (value(style, 'type') === 'paragraph' && ['1', 'true', 'on'].includes(value(style, 'default'))) {
            about.usual = id;
        }
    }
    for (const style of children(styles?.documentElement, 'style')) {
        const named = /^heading ([1-9])$/i.exec(value(child(style, 'name')) ?? '');
        const outline = value(child(child(style, 'pPr'), 'outlineLvl'));
        const level = named ? Number(named[1]) : outline !== null ? Number(outline) + 1 : null;
        if (level >= 1 && level <= 9) {
            about.levels.set(value(style, 'styleId'), Math.min(level, 6));
        }
    }
    const numbering = await xml(found, 'word/numbering.xml');
    const shapes = new Map();
    for (const shape of children(numbering?.documentElement, 'abstractNum')) {
        // A level whose number is written with the numbers of the levels above it — `1.2.3` — counts
        // as such, whatever its own number is written in.
        const levelled = (level) => ((value(child(level, 'lvlText')) ?? '').match(/%\d/g) ?? []).length > 1;
        // Its plain numbers too where a level under them is levelled: `1.` over `1.1`.
        const deep = children(shape, 'lvl').some(levelled);
        const formats = new Map(children(shape, 'lvl').map((level) => [value(level, 'ilvl'), levelled(level) || (deep && value(child(level, 'numFmt')) === 'decimal') ? 'levelled' : value(child(level, 'numFmt'))]));
        shapes.set(value(shape, 'abstractNumId'), formats);
    }
    for (const list of children(numbering?.documentElement, 'num')) {
        about.lists.set(value(list, 'numId'), shapes.get(value(child(list, 'abstractNumId'))) ?? new Map());
    }
    const links = await xml(found, 'word/_rels/document.xml.rels');
    for (const link of links?.documentElement?.children ?? []) {
        about.targets.set(link.getAttribute('Id'), { to: link.getAttribute('Target') ?? '', outside: link.getAttribute('TargetMode') === 'External' });
    }
    return about;
}

/** What a number Word counts is written as here: the page's number, how many pages there are; nothing for any other. */
const counted = (asked) => (/\bNUMPAGES\b/.test(asked) ? '{pages}' : /\bPAGE\b/.test(asked) ? '{page}' : '');

/** A style and the styles it is based on, the nearest first: `p` their paragraph settings, `r` their run settings. */
function chain(about, id) {
    const found = [];
    for (let at = id, steps = 0; at && steps < 20; steps += 1) {
        const style = about.styles.get(at);
        if (!style) {
            break;
        }
        found.push(style);
        at = style.based;
    }
    return found;
}

/** The first of several settings elements that says a thing, as that thing's element; null where none does. */
const first = (sources, name) => {
    for (const source of sources) {
        const said = child(source, name);
        if (said) {
            return said;
        }
    }
    return null;
};

/** One attribute of a setting, from the first of the sources whose element of that name has it. */
const firstValue = (sources, name, attribute) => {
    for (const source of sources) {
        const said = value(child(source, name), attribute);
        if (said !== null) {
            return said;
        }
    }
    return null;
};

/** A length Word says in twentieths of a point, in the editor's units, within `least` and `most` points; null for none. */
const twips = (said, least, most) => {
    const points = Number(said) / 20;
    return said !== null && Number.isFinite(points) && points >= least && points <= most ? Math.round(points * 64) : null;
};

/**
 * What a paragraph says of how it is set — itself, its style and the styles that one is based on,
 * and what the file says of every paragraph — as the paragraph's settings are named.
 */
function settingsOf(sources, runs) {
    const set = {};
    const put = (name, said) => {
        if (said !== null && said !== undefined) {
            set[name] = said;
        }
    };
    const indent = (attribute, other) => firstValue(sources, 'ind', attribute) ?? firstValue(sources, 'ind', other);
    // Word's left and right are the start and the end of a line, whichever side it starts at.
    // Word's hanging indent pulls the first line back from where the others start; here the first
    // line starts where the block does and the others are set further in.
    const start = twips(indent('start', 'left'), 0, 2000) ?? 0;
    const hanging = twips(firstValue(sources, 'ind', 'hanging'), 0, 2000) ?? 0;
    put('indent-start', Math.max(start - hanging, 0) || null);
    put('indent-end', twips(indent('end', 'right'), 0, 2000) || null);
    put('first-line', hanging ? null : twips(firstValue(sources, 'ind', 'firstLine'), 0, 2000) || null);
    put('hanging', hanging || null);
    put('space-before', twips(firstValue(sources, 'spacing', 'before'), 0, 2000) || null);
    put('space-after', twips(firstValue(sources, 'spacing', 'after'), 0, 2000) || null);
    // A line is a share of what its font asks for (240 is one), an exact height, or a least one.
    const line = firstValue(sources, 'spacing', 'line');
    const rule = firstValue(sources, 'spacing', 'lineRule') ?? 'auto';
    if (line !== null && rule === 'auto') {
        const percent = Math.round((Number(line) / 240) * 100);
        put('line-percent', percent >= 25 && percent <= 1000 && percent !== 100 ? percent : null);
    } else if (line !== null) {
        put(rule === 'exact' ? 'line-exact' : 'line-least', twips(line, 1, 2000));
    }
    for (const [name, setting] of [['keepNext', 'keep-next'], ['keepLines', 'keep-lines'], ['pageBreakBefore', 'page-break-before']]) {
        if (on(first(sources, name))) {
            set[setting] = true;
        }
    }
    // Stops: those nearer to the text have the word; one that is cleared is none.
    const stops = new Map();
    for (const source of [...sources].reverse()) {
        for (const tab of children(child(source, 'tabs'), 'tab')) {
            const at = twips(value(tab, 'pos'), 0.02, 2000);
            const kind = { left: 's', start: 's', center: 'c', right: 'e', end: 'e', decimal: 'e' }[value(tab)];
            if (at === null) {
                continue;
            }
            if (kind) {
                stops.set(at, `${at}:${kind}${value(tab, 'leader') === 'dot' ? ':d' : ''}`);
            } else if (value(tab) === 'clear') {
                stops.delete(at);
            }
        }
    }
    if (stops.size) {
        set.tabs = [...stops.keys()].sort((a, b) => a - b).slice(0, 8).map((at) => stops.get(at)).join(';');
    }
    // The colour behind it, unless it is white or none, and the lines along its edges: Word's
    // left and right are the start and the end of a line.
    const shade = /^[0-9a-f]{6}$/i.exec(firstValue(sources, 'shd', 'fill') ?? '');
    if (shade && shade[0].toLowerCase() !== 'ffffff') {
        set['block-fill'] = ((parseInt(shade[0], 16) << 8) | 0xff) >>> 0;
    }
    const borders = first(sources, 'pBdr');
    let edges = '';
    let ink = null;
    for (const [side, letter] of [['top', 't'], ['bottom', 'b'], ['left', 's'], ['start', 's'], ['right', 'e'], ['end', 'e']]) {
        const line = child(borders, side);
        if (line && !['none', 'nil'].includes(value(line) ?? 'none') && !edges.includes(letter)) {
            edges += letter;
            ink ??= /^[0-9a-f]{6}$/i.exec(value(line, 'color') ?? '');
        }
    }
    if (edges) {
        set['block-edges'] = edges;
        if (ink) {
            set['edge-color'] = ((parseInt(ink[0], 16) << 8) | 0xff) >>> 0;
        }
    }
    // The size of its text where the text says none: in half points.
    const size = Number(firstValue(runs, 'sz', 'val'));
    if (size >= 2 && size <= 800) {
        set['text-size'] = Math.round(size * 32);
    }
    // Word kerns text only from the size its `kern` says, in half points too; ten points where none is said.
    const kern = Number(firstValue(runs, 'kern', 'val'));
    if (!(kern > 0 && (size >= 2 ? size : 20) >= kern)) {
        set['no-kern'] = true;
    }
    return set;
}

/**
 * The looks a run's settings give its text: `sources` are the run's own settings, its character
 * style's and its paragraph's style's, the nearest first; `near`, those of them that are the
 * run's own.
 */
function looksOf(sources, link, near = sources) {
    const looks = {};
    for (const [name, look] of [['b', 'bold'], ['i', 'italic'], ['strike', 'strike']]) {
        if (on(first(sources, name))) {
            looks[look] = true;
        }
    }
    const raised = { superscript: 'super', subscript: 'sub' }[firstValue(sources, 'vertAlign', 'val')];
    if (raised) {
        looks.raise = raised;
    }
    const lined = first(sources, 'u');
    if (lined && on(lined)) {
        looks.underline = true;
    }
    const ink = /^[0-9a-f]{6}$/i.exec(firstValue(sources, 'color', 'val') ?? '');
    if (ink && !link) {
        looks.color = ((parseInt(ink[0], 16) << 8) | 0xff) >>> 0;
    }
    const marker = MARKERS[firstValue(sources, 'highlight', 'val')];
    const shade = /^[0-9a-f]{6}$/i.exec(firstValue(sources, 'shd', 'fill') ?? '');
    if (marker !== undefined) {
        looks.highlight = marker;
    } else if (shade) {
        looks.highlight = ((parseInt(shade[0], 16) << 8) | 0xff) >>> 0;
    }
    // A size is said in half points.
    // Its size where the run or its own style says one: the size its paragraph's style gives is
    // the block's.
    const size = Number(firstValue(near, 'sz', 'val'));
    if (size >= 2 && size <= 2000) {
        looks.size = Math.round(size * 32);
    }
    const family = firstValue(sources, 'rFonts', 'ascii') ?? firstValue(sources, 'rFonts', 'cs');
    if (family && family.length <= 200) {
        looks.font = family;
    }
    if (link) {
        looks.link = link;
    }
    return looks;
}

class Reader {
    constructor(found, about, depth) {
        this.found = found;
        this.about = about;
        this.depth = depth;
        this.blocks = [];
        // The run settings the paragraph being read gives all its text.
        this.given = [];
        // A page break was met: the next paragraph starts a page.
        this.breaks = false;
        // At the head and the foot of pages, the numbers Word counts — the page's, how many there
        // are — are written as this editor counts them; `field` is where in such a number the
        // reader is (1 its name, 2 what it showed last, which is left out), `asked` its name.
        this.counts = false;
        this.field = 0;
        this.asked = '';
        // Where each section but the last ends: the block the next starts at, and its settings.
        this.sections = [];
        // The fields the reader is in, outermost first: what each asks and whether its result is being read.
        this.fields = [];
        // The paragraph being read is a line of the file's table of contents; `here` where the
        // table was never made and only stands for one.
        this.listed = false;
        // `head` or `foot` when what is read stands at the head or the foot of pages.
        this.ends = null;
        // The text boxes drawn in the paragraph being read.
        this.boxes = [];
    }

    /** Whether the reader is in what a table of contents field shows. */
    contents() {
        return this.depth === 0 && !this.ends && this.fields.some((field) => field.shown && /^\s*TOC\b/.test(field.asked));
    }

    /** A picture's file, named as the part names it, read into an address. */
    async source(id) {
        const target = this.about.targets.get(id);
        const kind = KINDS[(target?.to.split('.').pop() ?? '').toLowerCase()];
        const bytes = kind ? await this.found.get(`word/${target.to.replace(/^\//, '')}`)?.() : null;
        if (!bytes || bytes.length > MOST.picture) {
            return null;
        }
        let text = '';
        for (let at = 0; at < bytes.length; at += 0x8000) {
            text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
        }
        return `data:image/${kind};base64,${btoa(text)}`;
    }

    /**
     * Where a floating picture's side stands from the sheet's left or top edge, in 1/64 point: by
     * what Word counts it from, a length from there or a side to stand at. Null where it goes with
     * its line.
     */
    placed(from, offset, align, size, across) {
        const page = this.about.page;
        const margin = across ? [page.left, page.width - page.left - page.right] : [page.top, page.height - page.top - page.bottom];
        const frames = across
            ? { page: [0, page.width], leftMargin: [0, page.left], rightMargin: [page.width - page.right, page.right] }
            : { page: [0, page.height], topMargin: [0, page.top], bottomMargin: [page.height - page.bottom, page.bottom] };
        let frame = frames[from] ?? (across || ['margin', 'insideMargin', 'outsideMargin'].includes(from) ? margin : null);
        // Counted from its paragraph: at the head, from where the head stands; at the foot, it ends where the foot does.
        if (!frame && this.ends) {
            frame = this.ends === 'head' ? [page.head, 0] : [page.height - page.foot - size, 0];
        }
        if (!frame) {
            return null;
        }
        const [start, room] = frame;
        const at = offset ?? { center: (room - size) / 2, right: room - size, bottom: room - size, outside: room - size }[align] ?? 0;
        return Math.round(Math.min(Math.max(start + at, -FAR), FAR));
    }

    /** A picture drawn in a run: its file read into an address, with the size it is drawn at. */
    async picture(drawing) {
        const blip = drawing.getElementsByTagNameNS(A, 'blip')[0];
        const src = await this.source(blip?.getAttributeNS(R, 'embed'));
        if (!src) {
            return null;
        }
        const extent = drawing.getElementsByTagNameNS(WP, 'extent')[0];
        // Sizes are said in units of which 12700 make a point.
        const side = (name) => Math.min(Math.max(Math.round((Number(extent?.getAttribute(name)) / 12700 || 150) * 64), 64), 4000 * 64);
        const alt = (drawing.getElementsByTagNameNS(WP, 'docPr')[0]?.getAttribute('descr') ?? '').replace(/[\u0000-\u001f\u007f-\u009f]/g, ' ').slice(0, 300);
        const picture = { src, width: side('cx'), height: side('cy'), alt };
        if (['alphaModFix', 'lum', 'grayscl'].some((name) => blip.getElementsByTagNameNS(A, name).length)) {
            this.about.left.add('faded-picture');
        }
        // One anchored at the head or the foot of pages, or over or under the text, floats from the
        // sheet's corner; one the text goes round stands in its line.
        const anchor = drawing.getElementsByTagNameNS(WP, 'anchor')[0];
        const behind = ['1', 'true'].includes(anchor?.getAttribute('behindDoc'));
        if (anchor && (this.ends || behind || anchor.getElementsByTagNameNS(WP, 'wrapNone').length)) {
            const place = (name, across) => {
                const at = anchor.getElementsByTagNameNS(WP, name)[0];
                const offset = at?.getElementsByTagNameNS(WP, 'posOffset')[0];
                const align = at?.getElementsByTagNameNS(WP, 'align')[0]?.textContent.trim();
                const length = offset ? (Number(offset.textContent) / 12700) * 64 : null;
                return this.placed(at?.getAttribute('relativeFrom'), Number.isFinite(length) ? length : null, align, across ? picture.width : picture.height, across);
            };
            const down = anchor.getElementsByTagNameNS(WP, 'positionV')[0];
            const below = Number(down?.getElementsByTagNameNS(WP, 'posOffset')[0]?.textContent);
            const [x, y] = [place('positionH', true), place('positionV', false)];
            if (this.ends && ['paragraph', 'line'].includes(down?.getAttribute('relativeFrom')) && Number.isFinite(below) && x !== null) {
                // Counted down from its paragraph's top, and across from where its lines start.
                const page = this.about.page;
                const across = this.rtl ? page.width - page.right - x - picture.width : x - page.left;
                const far = (units) => Math.round(Math.min(Math.max(units, -FAR), FAR));
                picture.float = { x: far(across), y: far((below / 12700) * 64), behind: true };
            } else if (x !== null && y !== null) {
                // What stands at the head or the foot of Word's pages lies under the text.
                picture.float = { x, y, page: true, behind: Boolean(this.ends) || behind };
            }
        } else if (anchor && this.depth === 0) {
            const beside = this.beside(anchor, picture);
            if (beside) {
                picture.float = beside;
            }
        }
        return picture;
    }

    /**
     * Where a picture the text goes round stands from its paragraph's corner, in 1/64 point, and
     * whether the text goes on only above and under it: null where it is not counted from its paragraph.
     */
    beside(anchor, picture) {
        const clear = anchor.getElementsByTagNameNS(WP, 'wrapTopAndBottom').length > 0;
        const round = clear || ['wrapSquare', 'wrapTight', 'wrapThrough'].some((name) => anchor.getElementsByTagNameNS(WP, name).length);
        const [across, down] = ['positionH', 'positionV'].map((name) => anchor.getElementsByTagNameNS(WP, name)[0]);
        const length = (at) => Number(at?.getElementsByTagNameNS(WP, 'posOffset')[0]?.textContent ?? 0) / 12700 * 64;
        if (!round || !['paragraph', 'line'].includes(down?.getAttribute('relativeFrom')) || !Number.isFinite(length(down))) {
            return null;
        }
        const offset = across?.getElementsByTagNameNS(WP, 'posOffset')[0] ? length(across) : null;
        const align = across?.getElementsByTagNameNS(WP, 'align')[0]?.textContent.trim();
        const left = this.placed(across?.getAttribute('relativeFrom'), Number.isFinite(offset) ? offset : null, align, picture.width, true);
        if (left === null) {
            return null;
        }
        const page = this.about.page;
        const room = page.width - page.left - page.right;
        // Word counts from the left; this editor from the side the paragraph's lines start at.
        const x = this.rtl ? room - (left - page.left) - picture.width : left - page.left;
        const far = (units) => Math.round(Math.min(Math.max(units, -FAR), FAR));
        return { x: far(x), y: far(length(down)), wrap: true, ...(clear && { clear: true }) };
    }

    /** A picture drawn as Word draws a watermark, in a shape of its own: its file, its size, where it floats. */
    async shape(drawn) {
        const shape = [...drawn.getElementsByTagNameNS(V, 'shape'), ...drawn.getElementsByTagNameNS(V, 'rect')][0];
        if (!shape) {
            return null;
        }
        if (shape.getElementsByTagNameNS(V, 'textpath').length) {
            this.about.left.add('text-watermark');
            return null;
        }
        const data = shape.getElementsByTagNameNS(V, 'imagedata')[0];
        const src = await this.source(data?.getAttributeNS(R, 'id'));
        if (!src) {
            this.about.left.add('shape');
            return null;
        }
        const style = new Map(
            (shape.getAttribute('style') ?? '').split(';').map((pair) => pair.split(':').map((part) => part.trim().toLowerCase())).filter((pair) => pair.length === 2),
        );
        const points = (said) => {
            const found = /^(-?[\d.]+)(pt|in|cm|mm|px)?$/.exec(said ?? '');
            return found ? Number(found[1]) * { pt: 1, in: 72, cm: 72 / 2.54, mm: 72 / 25.4, px: 0.75 }[found[2] ?? 'px'] * 64 : null;
        };
        const side = (name) => Math.min(Math.max(Math.round(points(style.get(name)) || 150 * 64), 64), FAR);
        const picture = { src, width: side('width'), height: side('height'), alt: (shape.getAttribute('alt') ?? '').slice(0, 300) };
        if (data.getAttribute('gain') || data.getAttribute('blacklevel')) {
            this.about.left.add('faded-picture');
        }
        const behind = Number(style.get('z-index')) < 0;
        if (style.get('position') === 'absolute' && (this.ends || behind)) {
            const areas = { page: 'page', margin: 'margin', text: 'margin', 'left-margin-area': 'leftMargin', 'right-margin-area': 'rightMargin', 'top-margin-area': 'topMargin', 'bottom-margin-area': 'bottomMargin' };
            const place = (across) => {
                const [way, edge, size] = across ? ['horizontal', 'margin-left', picture.width] : ['vertical', 'margin-top', picture.height];
                const align = style.get(`mso-position-${way}`);
                const from = areas[style.get(`mso-position-${way}-relative`) ?? (across ? 'text' : 'line')] ?? 'paragraph';
                return this.placed(from, !align || align === 'absolute' ? (points(style.get(edge)) ?? 0) : null, align, size, across);
            };
            const [x, y] = [place(true), place(false)];
            if (x !== null && y !== null) {
                picture.float = { x, y, page: true, behind: Boolean(this.ends) || behind };
            }
        }
        return picture;
    }

    /** The stretches of a paragraph's runs, those inside links and inserted text too. */
    async runs(element, link, out) {
        for (const part of element.children) {
            if (part.namespaceURI !== W || out.length >= MOST.runs) {
                continue;
            }
            if (part.localName === 'hyperlink') {
                const target = this.about.targets.get(part.getAttributeNS(R, 'id'));
                const address = target?.outside && /^(https?:\/\/|mailto:)\S+$/i.test(target.to) && target.to.length <= 2048 ? target.to : null;
                await this.runs(part, address, out);
            } else if (part.localName === 'fldSimple' && /^\s*TOC\b/.test(value(part, 'instr') ?? '') && this.depth === 0 && !this.ends) {
                // A table of contents Word never made: what it shows only stands for one.
                this.listed = 'here';
            } else if (part.localName === 'fldSimple' && this.counts && counted(value(part, 'instr') ?? '')) {
                out.push({ text: counted(value(part, 'instr')), looks: {} });
            } else if (['ins', 'smartTag', 'sdt', 'sdtContent', 'fldSimple'].includes(part.localName)) {
                await this.runs(part, link, out);
            } else if (part.localName === 'r') {
                // The run's own settings and its character style's: what its paragraph gives it
                // all, the paragraph says for itself.
                const own = child(part, 'rPr');
                const near = [own, ...chain(this.about, value(child(own, 'rStyle'))).map((style) => style.r)];
                const capitals = on(first([...near, ...this.given], 'caps'));
                const looks = looksOf([...near, ...this.given], link, near);
                const write = (text) => {
                    const last = out[out.length - 1];
                    const same = last && !last.picture && !last.object && Object.keys({ ...last.looks, ...looks }).every((key) => last.looks[key] === looks[key]);
                    if (same) {
                        last.text += text;
                    } else {
                        out.push({ text, looks });
                    }
                };
                for (const piece of part.children) {
                    if (piece.namespaceURI === MC && piece.localName === 'AlternateContent') {
                        this.boxed(piece);
                    }
                    if (piece.namespaceURI !== W) {
                        continue;
                    }
                    if (piece.localName === 'fldChar') {
                        const at = value(piece, 'fldCharType');
                        if (at === 'begin') {
                            this.fields.push({ asked: '', shown: false });
                        } else if (at === 'separate' && this.fields.length) {
                            this.fields[this.fields.length - 1].shown = true;
                        } else if (at === 'end') {
                            this.fields.pop();
                        }
                        this.listed ||= this.contents();
                        if (at === 'begin') {
                            this.field = 1;
                            this.asked = '';
                        } else if (at === 'separate' && this.counts && counted(this.asked)) {
                            write(counted(this.asked));
                            this.field = 2;
                        } else {
                            // A number that showed nothing is written where it ends.
                            if (at === 'end' && this.field === 1 && this.counts && counted(this.asked)) {
                                write(counted(this.asked));
                            }
                            this.field = 0;
                        }
                    } else if (piece.localName === 'instrText') {
                        this.asked += piece.textContent;
                        if (this.fields.length) {
                            this.fields[this.fields.length - 1].asked += piece.textContent;
                        }
                    } else if (piece.localName === 't' && this.field === 2) {
                        // What the number showed when the file was stored.
                    } else if (piece.localName === 't') {
                        const plain = piece.textContent.replace(/[\u0000-\u0008\u000a-\u001f\u007f-\u009f]/g, '');
                        // Text Word shows in capitals is written in capitals.
                        const text = capitals ? plain.toUpperCase() : plain;
                        if (text) {
                            write(text);
                        }
                    } else if (piece.localName === 'tab') {
                        write('\t');
                    } else if (piece.localName === 'br' && value(piece, 'type') === 'page') {
                        // What follows starts a page: the paragraph the break stands in, where
                        // nothing of it stands before the break, and the next one otherwise.
                        this.breaks = true;
                        this.leads ||= !out.length;
                    } else if (piece.localName === 'br') {
                        write('\n');
                    } else if ((piece.localName === 'drawing' || piece.localName === 'pict') && !this.boxed(piece)) {
                        const picture = piece.localName === 'drawing' ? await this.picture(piece) : await this.shape(piece);
                        if (picture) {
                            out.push({ picture, looks: {} });
                        }
                    } else if (piece.localName === 'footnoteReference' || piece.localName === 'endnoteReference') {
                        // A note of the file's — at the foot of its page, or at its end — is a note here,
                        // with its words; what parts one value from the next is written as numbers.
                        const notes = piece.localName === 'footnoteReference' ? this.about.footnotes : this.about.endnotes;
                        const words = notes?.get(value(piece, 'id'));
                        if (words) {
                            const written = words.replace(/%/g, '%25').replace(/&/g, '%26').replace(/=/g, '%3D');
                            out.push({ object: `insert-note?text=s:${written}`, looks: {} });
                            this.about.footed ||= piece.localName === 'footnoteReference';
                        }
                    }
                }
            }
        }
    }

    /** A paragraph, then the text of the boxes drawn in it, top to bottom: their words, not where they stood. */
    async paragraph(element) {
        await this.lines(element);
        const boxes = this.boxes.splice(0);
        boxes.sort((a, b) => a.y - b.y || a.x - b.x);
        for (const box of boxes) {
            this.about.left.add('text-box');
            await this.body(box.content);
        }
    }

    /** The text boxes in what is drawn, kept to be read after their paragraph; whether there were any. */
    boxed(drawn) {
        // Of what Word writes for readers of other versions, its own choice where that holds the text, else the one for older readers.
        const options = drawn.namespaceURI === MC ? [...drawn.children] : [drawn];
        const holding = (option) => option.getElementsByTagNameNS(W, 'txbxContent').length > 0;
        const chosen = options.find((option) => option.localName === 'Choice' && holding(option)) ?? options.find((option) => option.localName === 'Fallback' && holding(option)) ?? options.find(holding);
        if (!chosen) {
            return false;
        }
        const inner = (content) => {
            for (let up = content.parentNode; up && up !== chosen; up = up.parentNode) {
                if (up.localName === 'txbxContent') {
                    return true;
                }
            }
            return false;
        };
        for (const content of chosen.getElementsByTagNameNS(W, 'txbxContent')) {
            if (!inner(content) && content.textContent.trim() && this.boxes.length < MOST.blocks) {
                this.boxes.push({ content, ...whereDrawn(content) });
            }
        }
        return true;
    }

    async lines(element) {
        const settings = child(element, 'pPr');
        const named = value(child(settings, 'pStyle'));
        const level = this.about.levels.get(named) ?? null;
        // What the paragraph is set by: itself, its style and those under it, what every one has.
        const under = chain(this.about, named ?? this.about.usual);
        const sources = [settings, ...under.map((style) => style.p), this.about.every.p];
        const looks = [...under.map((style) => style.r), this.about.every.r];
        // What its style makes of all its text beside the size, which the block says: bold, a
        // colour, a font — given to each run that says nothing of them.
        this.given = under.map((style) => style.r);
        const block = { kind: level ? 'h' : 'p', level, list: null, depth: 0, align: null, dir: null, set: settingsOf(sources, looks), runs: [] };
        const numbered = child(settings, 'numPr');
        const formats = this.about.lists.get(value(child(numbered, 'numId')));
        if (formats && !level && value(child(numbered, 'numId')) !== '0') {
            const deep = value(child(numbered, 'ilvl')) ?? '0';
            block.list = listed(formats.get(deep));
            block.depth = Math.min(Number(deep) || 0, 8);
        }
        if (on(first(sources, 'bidi'))) {
            block.dir = 'rtl';
        }
        this.rtl = block.dir === 'rtl';
        // Word's left and right mean the start and the end of a line, whichever side it starts at.
        block.align = { center: 'center', both: 'justify', distribute: 'justify', right: 'end', end: 'end' }[firstValue(sources, 'jc', 'val')] ?? null;
        // A page break asked for before this paragraph, by a break in the one before it.
        if (this.breaks) {
            block.set['page-break-before'] = true;
            this.breaks = false;
        }
        this.listed = this.contents();
        await this.runs(element, null, block.runs);
        // A line of the file's table of contents, which this editor writes again from the titles.
        const listing = this.depth === 0 && !this.ends && /^toc [1-9]$/i.test(this.about.styles.get(named)?.name ?? '');
        if (this.listed === 'here') {
            block.runs = [];
            block.contents = true;
        } else if ((this.listed || listing) && block.runs.some((run) => run.text?.trim())) {
            block.contents = true;
        }
        // A paragraph of a break alone ends its page, as Word shows it: the next starts the next page.
        const starts = block.set['page-break-before'] === true;
        if (this.breaks && !block.runs.length && !starts && !block.list && this.depth === 0 && !this.ends && !child(settings, 'sectPr')) {
            this.leads = false;
            return;
        }
        // A break with nothing of the paragraph before it starts the page with this paragraph.
        if (this.breaks && !starts && (this.leads || !block.runs.length)) {
            this.breaks = false;
            block.set['page-break-before'] = true;
        }
        this.leads = false;
        // A paragraph that holds a section's settings ends that section: empty, it is no text.
        const ended = this.depth === 0 ? child(settings, 'sectPr') : null;
        if (!ended || block.runs.length || block.list) {
            this.blocks.push(block);
        }
        if (ended) {
            this.sections.push({ at: this.blocks.length, element: ended });
        }
    }

    async table(element) {
        if (this.depth >= MOST.tables) {
            return;
        }
        const rows = [];
        // The cell that goes on down each column, where one does: Word writes a cell in every row
        // it lies over, and says of each but the first that it goes on.
        const above = [];
        // How wide the table says its columns are, the least each row is tall, how many rows at
        // its head it shows again on each page, and whether every row stays on one page.
        const widths = children(child(element, 'tblGrid'), 'gridCol').map((column) => twips(value(column, 'w'), 10, 2000));
        // The side its first column stands at, where it says one: the page's own where it does not.
        const visual = child(child(element, 'tblPr'), 'bidiVisual');
        const side = visual && on(visual) !== this.about.fromRight ? 'other' : null;
        const heights = [];
        let header = 0;
        let whole = 0;
        for (const line of children(element, 'tr').slice(0, this.depth ? MOST.rows : MOST.long)) {
            const about = child(line, 'trPr');
            heights.push(twips(value(child(about, 'trHeight')), 1, 2000));
            if (on(child(about, 'tblHeader')) && header === heights.length - 1) {
                header += 1;
            }
            whole += on(child(about, 'cantSplit')) ? 1 : 0;
            const cells = [];
            let col = 0;
            for (const cell of children(line, 'tc')) {
                if (col >= MOST.cols) {
                    break;
                }
                const settings = child(cell, 'tcPr');
                const wide = Math.min(Math.max(Number(value(child(settings, 'gridSpan'))) || 1, 1), MOST.cols - col);
                const down = child(settings, 'vMerge');
                if (down && value(down) !== 'restart' && above[col]) {
                    above[col].rows += 1;
                } else {
                    const inside = new Reader(this.found, this.about, this.depth + 1);
                    inside.ends = this.ends;
                    inside.counts = this.counts;
                    await inside.body(cell);
                    // A cell with one empty paragraph has nothing in it.
                    const empty = inside.blocks.length === 1 && inside.blocks[0].kind === 'p' && !inside.blocks[0].runs.length && !inside.blocks[0].list;
                    cells[col] = { blocks: empty ? [] : inside.blocks, cols: wide, rows: 1 };
                    // The colour behind the cell, unless it is white or none, and where what it
                    // holds stands in its room.
                    const shade = /^[0-9a-f]{6}$/i.exec(value(child(settings, 'shd'), 'fill') ?? '');
                    if (shade && shade[0].toLowerCase() !== 'ffffff') {
                        cells[col].fill = ((parseInt(shade[0], 16) << 8) | 0xff) >>> 0;
                    }
                    const stand = { center: 'middle', bottom: 'bottom' }[value(child(settings, 'vAlign'))];
                    if (stand) {
                        cells[col].stand = stand;
                    }
                    for (let across = 0; across < wide; across += 1) {
                        above[col + across] = down ? cells[col] : null;
                    }
                }
                col += wide;
            }
            rows.push(cells);
        }
        // A table of more rows than a table is made with is as many tables, one under another.
        for (let from = 0; from < rows.length; from += MOST.rows) {
            const part = squared(rows.slice(from, from + MOST.rows));
            this.blocks.push(...part.map((table) => ({ ...table, widths, heights: heights.slice(from, from + MOST.rows), header: from ? 0 : Math.min(header, 5), whole: whole > 0 && whole === heights.length, side })));
        }
    }

    async body(element) {
        for (const part of element.children) {
            if (part.namespaceURI !== W || this.blocks.length >= (this.depth ? MOST.blocks : MOST.file)) {
                continue;
            }
            if (part.localName === 'p') {
                await this.paragraph(part);
            } else if (part.localName === 'tbl') {
                await this.table(part);
            } else if (part.localName === 'sdt') {
                await this.body(child(part, 'sdtContent') ?? part);
            }
        }
    }
}

/** Where a text box is drawn, in points from what it is placed by: Word's anchor, or the style of an older shape. */
function whereDrawn(content) {
    for (let up = content.parentNode; up; up = up.parentNode) {
        if (up.namespaceURI === WP && up.localName === 'anchor') {
            const part = (element, name) => [...(element?.children ?? [])].find((one) => one.namespaceURI === WP && one.localName === name);
            const offset = (side) => Number(part(part(up, side), 'posOffset')?.textContent) / 12700 || 0;
            return { x: offset('positionH'), y: offset('positionV') };
        }
        if (up.namespaceURI === V && up.getAttribute?.('style')) {
            const style = up.getAttribute('style');
            const said = (name) => parseFloat(new RegExp(`(?:^|;)\\s*${name}\\s*:\\s*(-?[\\d.]+)`).exec(style)?.[1]) || 0;
            return { x: said('margin-left') || said('left'), y: said('margin-top') || said('top') };
        }
    }
    return { x: 0, y: 0 };
}

/** Lengths are said in twentieths of a point: in 1/64 point, where between `least` and `most` points. */
function length(element, name, least, most) {
    const said = Number(value(element, name));
    return said >= least * 20 && said <= most * 20 ? Math.round(said * 3.2) : null;
}

/** A section's sheet as `set-page` is told it: what its settings say of it. */
function sheetOf(section, fromRight) {
    const [size, margins] = [child(section, 'pgSz'), child(section, 'pgMar')];
    const sides = {
        'page-width': length(size, 'w', 72, 5000),
        'page-height': length(size, 'h', 72, 5000),
        'margin-top': length(margins, 'top', 0, 2000),
        'margin-bottom': length(margins, 'bottom', 0, 2000),
        'margin-start': length(margins, fromRight ? 'right' : 'left', 0, 2000),
        'margin-end': length(margins, fromRight ? 'left' : 'right', 0, 2000),
    };
    return Object.fromEntries(Object.entries(sides).filter(([, side]) => side !== null));
}

/** The relation of the head or the foot a section names for its pages of a kind: `default`, `first`, `even`. */
function named(section, name, type) {
    return children(section, name).find((one) => (value(one, 'type') ?? 'default') === type)?.getAttributeNS(R, 'id') ?? null;
}

/** What a part at an end of pages says but for a line that counts pages: its words and pictures. */
function bare(part) {
    const kept = [...(part?.children ?? [])].filter((piece) => !(piece.localName === 'p' && line(piece)?.text.includes('{page}')));
    return kept.map((piece) => `${piece.textContent}|${piece.getElementsByTagNameNS('*', 'blip').length}`).join('\n');
}

/** Where a section starts counting its pages again and how it writes their numbers. */
function numbersOf(section) {
    const counted = child(section, 'pgNumType');
    const said = {};
    const start = Number(value(counted, 'start'));
    if (Number.isInteger(start) && start >= 0 && start <= 100000 && value(counted, 'start') !== null) {
        said['page-number-start'] = start;
    }
    const digits = { lowerRoman: 'roman', upperRoman: 'roman-upper', hindiNumbers: 'arabic', arabicAbjad: 'arabic' }[value(counted, 'fmt')];
    if (digits) {
        said['page-number-digits'] = digits;
    }
    return said;
}

/** The last paragraph of a part that counts pages: its words, `{page}` and `{pages}` in them, and where it stands. */
function numbered(part) {
    const paragraphs = [...(part?.getElementsByTagNameNS(W, 'p') ?? [])].reverse();
    for (const paragraph of paragraphs) {
        const found = line(paragraph);
        if (found?.text.includes('{page}')) {
            return { text: found.text.slice(0, 100), align: found.align };
        }
    }
    return null;
}

/**
 * The words of a part that stands at an end of every page, as one line: the paragraphs' text one
 * after another, the page's number and the number of pages — which Word counts — as `{page}` and
 * `{pages}`. With where the line stands: `start`, `center` or `end`. Null for a part without words.
 */
function line(part) {
    const paragraphs = part?.localName === 'p' ? [part] : [...(part?.getElementsByTagNameNS(W, 'p') ?? [])];
    const texts = [];
    let align = null;
    for (const paragraph of paragraphs) {
        let text = '';
        // Inside a number Word counts: its name is read, what it showed last is left out.
        let counted = 0;
        const count = (asked) => (/\bNUMPAGES\b/.test(asked) ? '{pages}' : /\bPAGE\b/.test(asked) ? '{page}' : '');
        for (const piece of paragraph.getElementsByTagNameNS(W, '*')) {
            if (piece.localName === 'fldSimple') {
                text += count(value(piece, 'instr') ?? '');
                counted = 3;
            } else if (piece.localName === 'fldChar') {
                counted = { begin: 1, separate: 2, end: 0 }[value(piece, 'fldCharType')] ?? 0;
            } else if (piece.localName === 'instrText' && counted === 1) {
                text += count(piece.textContent);
            } else if (piece.localName === 't' && counted === 0 && !piece.closest('fldSimple')) {
                text += piece.textContent;
            } else if (piece.localName === 'r' && counted === 3 && !piece.closest('fldSimple')) {
                counted = 0;
            }
        }
        text = text.replace(/[\u0000-\u001f\u007f-\u009f]/g, ' ').trim();
        if (text) {
            texts.push(text);
            align ??= { center: 'center', right: 'end', end: 'end' }[value(child(child(paragraph, 'pPr'), 'jc'))] ?? 'start';
        }
    }
    const text = texts.join(' ').slice(0, 500);
    return text ? { text, align } : null;
}

/**
 * What a Word file holds — a `Blob`, a `File` or its bytes: its `content` as the `paste` command is
 * told it; its `sheet` as `set-page` is told it (lengths in 1/64 point, and the side it starts
 * at); the words at the `head` and the `foot` of its pages as `set-header` and `set-footer` are
 * told them. Null where the file is not one; each part null where the file says nothing of it.
 * With `into` (true for pages that start at the right), its tables take their sides against those pages, not its own.
 */
export async function read(file, { without = [], into = null } = {}) {
    const bytes = new Uint8Array(file instanceof Blob ? await file.arrayBuffer() : file);
    const found = parts(bytes);
    const text = found && (await xml(found, 'word/document.xml'));
    const body = child(text?.documentElement, 'body');
    if (!body) {
        return null;
    }
    const about = await setting(found);
    // The words of the file's notes, by the number each is known by: one line each, a space
    // between the paragraphs of one.
    for (const [name, part, one] of [['footnotes', 'word/footnotes.xml', 'footnote'], ['endnotes', 'word/endnotes.xml', 'endnote']]) {
        const notes = new Map();
        const all = await xml(found, part);
        for (const note of children(all?.documentElement, one)) {
            // The lines Word draws between the text and its notes are notes of a kind too, and no words.
            if (value(note, 'type')) {
                continue;
            }
            const lines = [...note.getElementsByTagNameNS(W, 'p')].map((paragraph) =>
                [...paragraph.getElementsByTagNameNS(W, 't')].map((text) => text.textContent).join(''),
            );
            const words = lines.join(' ').replace(/[\u0000-\u001f\u007f-\u009f]/g, ' ').replace(/\s+/g, ' ').trim().slice(0, 4000);
            if (words) {
                notes.set(value(note, 'id'), words);
            }
        }
        about[name] = notes;
    }
    // The sheet of the first section, in 1/64 point: what a picture that floats is placed on.
    const sized = body.getElementsByTagNameNS(W, 'sectPr')[0];
    const twentieths = (element, name, usual) => Math.round((Number(value(element, name)) || usual) * 3.2);
    const [size, margins] = [child(sized, 'pgSz'), child(sized, 'pgMar')];
    about.page = {
        width: twentieths(size, 'w', 11906),
        height: twentieths(size, 'h', 16838),
        left: twentieths(margins, 'left', 1440),
        right: twentieths(margins, 'right', 1440),
        top: twentieths(margins, 'top', 1440),
        bottom: twentieths(margins, 'bottom', 1440),
        head: twentieths(margins, 'header', 720),
        foot: twentieths(margins, 'footer', 720),
    };
    // The side the pages it goes into start at: its own, or those of the document it is put into.
    about.fromRight = typeof into === 'boolean' ? into : on(child(sized, 'bidi'));
    const reader = new Reader(found, about, 0);
    await reader.body(body);
    // The lines of the file's table of contents, named as `view.contents()` names its own.
    const listed = reader.blocks.filter((block) => block.contents);
    listed.forEach((block, at) => {
        block.ref = `contents-${at}`;
    });
    // The last paragraph of a file is the one its sheet's settings hang on: empty, it is no text.
    const last = reader.blocks[reader.blocks.length - 1];
    if (reader.blocks.length > 1 && last.kind === 'p' && !last.runs.length && !last.list) {
        reader.blocks.pop();
    }
    // The file's sections (ADR 0068): each but the last ends at a paragraph that holds its
    // settings, the last's stand at the body's end. The first's are the document's own; each
    // later one starts at a block of its own, which says all of its sheet and its numbers.
    const closing = child(body, 'sectPr');
    const section = reader.sections[0]?.element ?? closing;
    const fromRight = on(child(section, 'bidi'));
    const sheet = sheetOf(section, fromRight);
    const firstNumbers = numbersOf(section);
    // Even pages with heads and feet of their own, where the file says so.
    const evenPages = on(child((await xml(found, 'word/settings.xml'))?.documentElement, 'evenAndOddHeaders'));
    const partOf = async (id) => {
        const target = about.targets.get(id);
        return target ? (await xml(found, `word/${target.to.replace(/^\//, '')}`))?.documentElement : null;
    };
    // Each kind of head and foot as the section before names it: one named by none is linked (ADR 0077).
    const shown = Object.fromEntries(['headerReference', 'footerReference'].map((name) => [name, Object.fromEntries(['default', 'first', 'even'].map((type) => [type, named(section, name, type)]))]));
    // A later section's own heads and feet: what says other than the one before's, and a title's page's.
    const own = [];
    let breaks = 0;
    for (const [at, ended] of reader.sections.entries()) {
        const element = reader.sections[at + 1]?.element ?? closing;
        const block = reader.blocks[ended.at];
        if (!block || !element || block.kind === 'table') {
            continue;
        }
        const index = breaks++;
        Object.assign(block.set, { section: true }, sheetOf(element, fromRight), numbersOf(element));
        const titled = on(child(element, 'titlePg'));
        for (const [name, end] of [['footerReference', 'foot'], ['headerReference', 'head']]) {
            for (const type of ['default', 'even', 'first']) {
                const before = shown[name][type];
                const id = named(element, name, type) ?? before;
                shown[name][type] = id;
                if (type === 'first') {
                    // A title's page shows its own, or an empty one where the file names none.
                    if (titled && id !== shown[name].default) {
                        own.push({ at: index, end, type, id });
                    }
                    continue;
                }
                if (!id || id === before || (type === 'even' && !evenPages)) {
                    continue;
                }
                const part = await partOf(id);
                const counted = type === 'default' ? numbered(part) : null;
                if (bare(part) !== bare(await partOf(before))) {
                    own.push({ at: index, end, type, id });
                } else if (counted) {
                    // The same with its numbers: those are the section's.
                    block.set['page-numbers'] = `${end}-${counted.align}`;
                    block.set['page-number-text'] = counted.text;
                }
            }
        }
    }
    if (evenPages) {
        sheet['even-pages'] = true;
    }
    if (section) {
        sheet['page-dir'] = fromRight ? 'rtl' : 'ltr';
    }
    // Text set in columns: how many, two to four, and the room between two.
    const columns = Number(value(child(section, 'cols'), 'num'));
    if (columns >= 2 && columns <= 4) {
        sheet['page-columns'] = columns;
        const between = length(child(section, 'cols'), 'space', 0, 2000);
        if (between !== null) {
            sheet['page-column-gap'] = between;
        }
    }
    const end = async (name) => {
        const all = children(section, name);
        const every = all.find((one) => (value(one, 'type') ?? 'default') === 'default') ?? all[0];
        const target = about.targets.get(every?.getAttributeNS(R, 'id'));
        return target ? line((await xml(found, `word/${target.to.replace(/^\//, '')}`))?.documentElement) : null;
    };
    // What stands at the head and the foot of pages, as blocks with their looks: of every page,
    // and of the first where the file gives the first page its own.
    const ended = async (name, type, id = named(section, name, type)) => {
        const target = about.targets.get(id);
        const path = target ? `word/${target.to.replace(/^\//, '')}` : null;
        const part = path ? await xml(found, path) : null;
        if (!part) {
            return null;
        }
        // What the part refers to — its pictures, its links — is said beside the part itself.
        const beside = await xml(found, path.replace(/([^/]+)$/, '_rels/$1.rels'));
        const targets = new Map();
        for (const link of beside?.documentElement?.children ?? []) {
            targets.set(link.getAttribute('Id'), { to: link.getAttribute('Target') ?? '', outside: link.getAttribute('TargetMode') === 'External' });
        }
        const inside = new Reader(found, { ...about, targets }, 1);
        inside.counts = true;
        inside.ends = name === 'headerReference' ? 'head' : 'foot';
        await inside.body(part.documentElement);
        return inside.blocks;
    };
    // The sheet's own colour or picture, under all its text: a picture that fills the sheet,
    // drawn with what stands at the head of pages.
    const ground = child(text.documentElement, 'background');
    const fill = ground?.getElementsByTagNameNS(V, 'fill')[0];
    const colour = /^[0-9a-f]{6}$/i.exec(value(ground, 'color') ?? '');
    const sheetWide = { x: 0, y: 0, page: true, behind: true };
    let backdrop = null;
    const painted = fill && new Reader(found, about, 1);
    const picture = painted ? await painted.source(fill.getAttributeNS(R, 'id')) : null;
    if (picture) {
        backdrop = picture;
        if (fill.getAttribute('type') === 'tile') {
            about.left.add('tiled-background');
        }
    } else if (colour && colour[0].toLowerCase() !== 'ffffff') {
        backdrop = `fill:${colour[0].toLowerCase()}ff`;
    }
    const grounded = (blocks) => {
        if (!backdrop) {
            return blocks;
        }
        const run = { picture: { src: backdrop, width: Math.min(about.page.width, FAR), height: Math.min(about.page.height, FAR), alt: '', float: sheetWide }, looks: {} };
        const [top] = blocks ?? [];
        if (top && top.kind !== 'table') {
            return [{ ...top, runs: [run, ...top.runs] }, ...blocks.slice(1)];
        }
        return [{ kind: 'p', level: null, list: null, depth: 0, align: null, dir: null, set: {}, runs: [run] }, ...(blocks ?? [])];
    };
    const told = (blocks) => (blocks?.some((block) => block.kind === 'table' || block.runs?.length) ? said(blocks.slice(0, 40), '', {}, without) : null);
    const titled = on(child(section, 'titlePg'));
    const ends = {
        head: told(grounded(await ended('headerReference', 'default'))),
        foot: told(await ended('footerReference', 'default')),
        'first-head': titled ? told(grounded(await ended('headerReference', 'first'))) : null,
        'first-foot': titled ? told(await ended('footerReference', 'first')) : null,
        'even-head': evenPages ? told(grounded(await ended('headerReference', 'even'))) : null,
        'even-foot': evenPages ? told(await ended('footerReference', 'even')) : null,
    };
    // Each later section's own, by its section break (`at`, from 0), as `paste` takes it (`into`).
    const sections = [];
    for (const { at, end, type, id } of own) {
        const blocks = id ? await ended(end === 'head' ? 'headerReference' : 'footerReference', type, id) : null;
        const into = `${{ default: '', first: 'first-', even: 'even-' }[type]}${end}`;
        sections.push({ at, into, content: blocks && told(end === 'head' ? grounded(blocks) : blocks) });
    }
    // Where a long file is cut into parts: after a block of text, so that the next part starts a
    // block of its own under it.
    const cuts = [];
    for (let at = MOST.blocks; at < reader.blocks.length; at += MOST.blocks) {
        while (at < reader.blocks.length && reader.blocks[at - 1].kind === 'table') {
            at += 1;
        }
        if (at < reader.blocks.length) {
            cuts.push(at);
        }
    }
    return {
        numbers: Object.keys(firstNumbers).length ? firstNumbers : null,
        content: reader.blocks.length ? said(reader.blocks.slice(0, cuts[0] ?? reader.blocks.length), '', {}, without) : null,
        // What a long file holds beyond what one `paste` takes, a part a `paste`: each starts a
        // block of its own after the one before.
        more: cuts.map((from, at) => said(reader.blocks.slice(from, cuts[at + 1] ?? reader.blocks.length), '', {}, without)),
        sheet: Object.keys(sheet).length ? sheet : null,
        head: await end('headerReference'),
        foot: await end('footerReference'),
        ends,
        // Later sections' own heads and feet; a section without its own shows the one before's.
        sections,
        // The first page has ends of its own: where the file gives it none, it shows none.
        titled,
        // The file has a table of contents, its lines named as `view.contents()` names its own.
        contents: listed.length > 0,
        // Its notes stand at the foot of their pages.
        footnotes: about.footed === true,
        // What the file has that is not brought in, by name.
        left: [...about.left],
    };
}

/**
 * The content of a Word file — a `Blob`, a `File` or its bytes — as the `paste` command is told
 * it, or null where the file is not one or holds nothing to put in.
 */
export async function word(file) {
    return (await read(file))?.content ?? null;
}
