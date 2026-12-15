// What a clipboard holds as HTML, read into the content the `paste` command is told: blocks of text
// with their looks, titles, items of lists and tables. The browser reads the HTML; nothing in it is
// run or shown. What its own style sheets say of an element by its kind or its class is read as
// what the element says itself is.

const SKIPPED = new Set(['SCRIPT', 'STYLE', 'HEAD', 'META', 'TITLE', 'LINK', 'NOSCRIPT', 'TEMPLATE', 'IFRAME', 'OBJECT', 'SVG']);
const BLOCKS = new Set(['P', 'DIV', 'LI', 'BLOCKQUOTE', 'PRE', 'SECTION', 'ARTICLE', 'HEADER', 'FOOTER', 'MAIN', 'ASIDE', 'NAV', 'DD', 'DT', 'FIGURE', 'FIGCAPTION', 'ADDRESS', 'CENTER', 'UL', 'OL', 'DL', 'FORM', 'CAPTION']);
const TITLES = { H1: 1, H2: 2, H3: 3, H4: 4, H5: 5, H6: 6 };
/** As many as the command takes; of a style sheet, as many signs and rules as are read, and as many elements as are given what they say. */
const MOST = { blocks: 5000, runs: 2000, rows: 100, cols: 20, depth: 8, tables: 3, sheet: 1 << 20, rules: 2000, styled: 50000 };
/** What a style sheet may say of an element: the looks and the standing this reader knows said on the element itself. */
const SHEET = new Set(['font-weight', 'font-style', 'text-decoration', 'text-decoration-line', 'vertical-align', 'color', 'background', 'background-color', 'font-size', 'font-family', 'text-align', 'direction']);

let painter = null;
/** A colour's name as the six digits the browser knows it by; null for no colour's name. */
function named(name) {
    if (typeof document === 'undefined') {
        return null;
    }
    painter ??= document.createElement('canvas').getContext('2d');
    if (!painter) {
        return null;
    }
    // A name that is none leaves what was there: asked twice from two colours, it gives both back.
    const asked = (from) => {
        painter.fillStyle = from;
        painter.fillStyle = name;
        return painter.fillStyle;
    };
    const [one, other] = [asked('#000000'), asked('#ffffff')];
    return one === other && /^#[0-9a-f]{6}$/.test(one) ? one : null;
}

/** The kind of list a paragraph of Word's is an item of, by the sign Word wrote before it. */
function wordList(sign) {
    const said = sign.replace(/[\s\u00a0]+/g, '');
    if (/^[0-9]+[.)]$/.test(said)) {
        return 'decimal';
    }
    if (/^[\u0660-\u0669]+[.)\-]?$/.test(said)) {
        return 'arabic-indic';
    }
    if (/^[0-9]+(\.[0-9]+)+\.?$/.test(said)) {
        return 'legal';
    }
    if (/^(?:[ivx]+)[.)]$/i.test(said)) {
        return 'roman';
    }
    if (/^[a-z][.)]$/i.test(said)) {
        return 'alpha';
    }
    if (/^[\u0621-\u064a][.)\-]?$/.test(said)) {
        return 'abjad';
    }
    return 'bullet';
}

/** A colour of a stylesheet as red, green, blue and how solid, one byte each; null for none. */
function colour(said) {
    let text = (said ?? '').trim().toLowerCase();
    // A colour said by its name — `red`, `yellow`, as Word writes them — is what the browser
    // makes of the name; a name it does not know, and the colour of the window's own text, is none.
    if (/^[a-z]+$/.test(text) && !['transparent', 'inherit', 'initial', 'unset', 'currentcolor', 'windowtext', 'auto', 'none'].includes(text)) {
        text = named(text) ?? text;
    }
    let parts = null;
    const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/.exec(text);
    if (hex) {
        const digits = hex[1].length === 3 ? [...hex[1]].map((digit) => digit + digit).join('') : hex[1];
        parts = [0, 2, 4].map((at) => parseInt(digits.slice(at, at + 2), 16)).concat(1);
    }
    const rgb = /^rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)(?:[\s,/]+([\d.]+%?))?\s*\)$/.exec(text);
    if (rgb) {
        const solid = rgb[4] === undefined ? 1 : rgb[4].endsWith('%') ? parseFloat(rgb[4]) / 100 : parseFloat(rgb[4]);
        parts = [Number(rgb[1]), Number(rgb[2]), Number(rgb[3]), solid];
    }
    if (!parts || parts.slice(0, 3).some((part) => part > 255) || !(parts[3] > 0)) {
        return null;
    }
    const [red, green, blue] = parts;
    return ((red << 24) | (green << 16) | (blue << 8) | Math.round(Math.min(parts[3], 1) * 255)) >>> 0;
}

/** A size of text in 1/64 point, from points or pixels; null for any other way of saying it. */
function size(said) {
    const found = /^([\d.]+)(pt|px)$/.exec((said ?? '').trim().toLowerCase());
    if (!found) {
        return null;
    }
    const points = parseFloat(found[1]) * (found[2] === 'px' ? 0.75 : 1);
    return points >= 1 && points <= 1000 ? Math.round(points * 64) : null;
}

/** The looks an element gives the text in it, on top of those it stands in. */
function looksOf(element, looks) {
    const next = { ...looks };
    const style = element.style;
    const weight = style.fontWeight;
    const name = element.tagName;
    // A title is bold of itself, whatever stands around it says: a browser shows it so, and the
    // weight said around it — the wrapper some writers put about everything — is not the title's.
    if (/^H[1-6]$/.test(name)) {
        delete next.bold;
    }
    if (name === 'B' || name === 'STRONG') {
        next.bold = true;
    }
    // Some writers wrap everything in a bold element that says it is not bold.
    if (weight) {
        next.bold = weight === 'bold' || weight === 'bolder' || Number(weight) >= 600;
    }
    if (name === 'I' || name === 'EM') {
        next.italic = true;
    }
    if (style.fontStyle) {
        next.italic = style.fontStyle === 'italic' || style.fontStyle === 'oblique';
    }
    const lines = `${style.textDecorationLine} ${style.textDecoration}`;
    if (name === 'U' || name === 'INS' || lines.includes('underline')) {
        next.underline = true;
    }
    if (name === 'S' || name === 'STRIKE' || name === 'DEL' || lines.includes('line-through')) {
        next.strike = true;
    }
    const raised = { super: 'super', sub: 'sub' }[style.verticalAlign] ?? { SUP: 'super', SUB: 'sub' }[name];
    if (raised) {
        next.raise = raised;
    }
    if (name === 'CODE' || name === 'KBD' || name === 'SAMP' || name === 'TT' || name === 'PRE') {
        next.code = true;
    }
    if (name === 'A') {
        const address = element.getAttribute('href') ?? '';
        if (/^(https?:\/\/|mailto:)\S+$/i.test(address) && address.length <= 2048) {
            next.link = address;
        }
    }
    const ink = colour(style.color || (name === 'FONT' ? element.getAttribute('color') : ''));
    if (ink !== null) {
        next.color = ink;
    }
    const behind = colour(style.backgroundColor);
    if (behind !== null) {
        next.highlight = behind;
    }
    const tall = size(style.fontSize);
    if (tall !== null) {
        next.size = tall;
    }
    const family = (style.fontFamily || '').split(',')[0].trim().replace(/^['"]|['"]$/g, '');
    if (family && family.length <= 200) {
        next.font = family;
    }
    return next;
}

/** What a block says of where its lines start and stand. */
function standing(element, around) {
    const next = { ...around };
    const dir = (element.getAttribute('dir') || element.style.direction || '').toLowerCase();
    if (dir === 'rtl' || dir === 'ltr') {
        next.dir = dir;
    }
    const align = (element.style.textAlign || element.getAttribute('align') || '').toLowerCase();
    const fromRight = next.dir === 'rtl';
    if (align === 'center' || align === 'justify') {
        next.align = align;
    } else if (align === 'end' || (align === 'right' && !fromRight) || (align === 'left' && fromRight)) {
        next.align = 'end';
    } else if (align) {
        next.align = null;
    }
    return next;
}

/** Text as it may be typed: no control characters but the tab and the line's end. */
function typable(text) {
    return text.replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/g, '');
}

/** A picture as its character says it: where it is had from, how large, what it shows; null for none that can be had. */
function pictured(element) {
    const src = element.getAttribute('src') ?? '';
    const inside = /^data:image\/(png|jpeg|gif|webp);base64,[A-Za-z0-9+/=]+$/i.test(src) && src.length <= 4 << 20;
    const fetched = /^(https?:\/\/\S+|\/[^/\s]\S*)$/i.test(src) && src.length <= 2048;
    if (!inside && !fetched) {
        return null;
    }
    // A side said in pixels, of which four make three points; a picture that says none has one.
    const side = (name) => {
        const said = parseFloat(element.getAttribute(name) || element.style[name] || '');
        const units = Math.round((said > 0 ? said * 0.75 : 150) * 64);
        return Math.min(Math.max(units, 64), 4000 * 64);
    };
    const alt = typable(element.getAttribute('alt') ?? '').replace(/[\n\t]/g, ' ').slice(0, 300);
    return { src, width: side('width'), height: side('height'), alt };
}

/** The kind of list a list's element makes: what it says under `data-list`, or what it counts with. */
function listKind(element, name) {
    const said = element.getAttribute('data-list');
    if (['bullet', 'decimal', 'alpha', 'roman', 'abjad', 'legal', 'arabic-indic'].includes(said)) {
        return said;
    }
    if (name === 'UL') {
        return 'bullet';
    }
    const shape = (element.getAttribute('type') || element.style.listStyleType || '').toLowerCase();
    return { a: 'alpha', 'lower-alpha': 'alpha', 'upper-alpha': 'alpha', 'lower-latin': 'alpha', 'upper-latin': 'alpha', i: 'roman', 'lower-roman': 'roman', 'upper-roman': 'roman', 'arabic-indic': 'arabic-indic' }[shape] ?? 'decimal';
}

/** What a block's element says of how the block is set: the colour behind it, the lines along its edges. */
function setOf(element, fromRight) {
    const set = {};
    const style = element.style;
    const fill = colour(style.backgroundColor);
    if (fill !== null && fill !== 0xffffffff) {
        set['block-fill'] = fill;
    }
    const lined = (side) => !['', 'none', 'hidden'].includes(style[`border${side}Style`]) && parseFloat(style[`border${side}Width`] || '1') > 0;
    const sides = [['Top', 't'], ['Bottom', 'b'], [fromRight ? 'Right' : 'Left', 's'], [fromRight ? 'Left' : 'Right', 'e']];
    const edges = sides.filter(([side]) => lined(side)).map(([, letter]) => letter).join('');
    if (edges) {
        set['block-edges'] = edges;
        const side = sides.find(([name]) => lined(name))[0];
        const ink = colour(style[`border${side}Color`]);
        if (ink !== null) {
            set['edge-color'] = ink;
        }
    }
    // What a page of this editor wrote of the room around the block and of its lines.
    for (const pair of (element.getAttribute('data-ed-set') ?? '').split(';')) {
        const [name, value] = pair.split('=');
        if (SET.includes(name) && /^\d{1,7}$/.test(value ?? '')) {
            set[name] = Number(value);
        } else if (FLAGS.includes(name) && value === '1') {
            set[name] = true;
        } else if (name === 'tabs' && /^\d{1,7}:[sce](:d)?(,\d{1,7}:[sce](:d)?){0,63}$/.test(value ?? '')) {
            set[name] = value.replace(/,/g, ';');
        } else if (SECTION_WORDS.includes(name) && value) {
            set[name] = value.replace(/%3B/g, ';').replace(/%3D/g, '=').replace(/%25/g, '%');
        }
    }
    return Object.keys(set).length ? set : null;
}

/** The settings of a paragraph a page of this editor writes out with it. */
const SET = ['indent-start', 'indent-end', 'first-line', 'hanging', 'space-before', 'space-after', 'line-percent', 'line-exact', 'line-of-size', 'line-least', 'text-size', 'page-width', 'page-height', 'margin-top', 'margin-bottom', 'margin-start', 'margin-end', 'page-number-start'];
const FLAGS = ['keep-next', 'keep-lines', 'page-break-before', 'section', 'no-kern'];
/** What a block that starts a section says in words (ADR 0068). */
const SECTION_WORDS = ['page-numbers', 'page-number-digits', 'page-number-text'];

/** Where the braces opened at `open` are closed again: the place after the closing one, or the end of the text. */
function closed(text, open) {
    let depth = 0;
    for (let at = open; at < text.length; at += 1) {
        if (text[at] === '{') {
            depth += 1;
        } else if (text[at] === '}') {
            depth -= 1;
            if (depth === 0) {
                return at + 1;
            }
        }
    }
    return text.length;
}

/**
 * The rules of a style sheet this reader follows, in the order they are written: for each, the
 * elements it is about — `P`, `.name` or `P.name` — and what it says of them, as a `style` says
 * it. Only a rule about a kind of element, a class or both is one; whatever starts with `@` (a
 * sheet to fetch, a font, a page), a rule about a state or a place (`a:link`, `td p`) and
 * whatever cannot be read is passed over. Of what a rule says, only the looks in `SHEET` are
 * kept, and nothing that names an address.
 */
export function rulesOf(css) {
    // Word wraps its sheet in the signs of an HTML comment, and writes comments of its own.
    const text = String(css ?? '').slice(0, MOST.sheet).replace(/\/\*[\s\S]*?(?:\*\/|$)/g, ' ').replace(/<!--|-->/g, ' ');
    const rules = [];
    let at = 0;
    while (at < text.length && rules.length < MOST.rules) {
        const open = text.indexOf('{', at);
        // A brace closed that none opened is passed over.
        const head = text.slice(at, open < 0 ? text.length : open).replace(/^[\s}]+/, '');
        if (head.startsWith('@')) {
            // What starts with `@` ends at its first `;`, or with the braces it opens.
            const ends = text.indexOf(';', at);
            if (ends >= 0 && (open < 0 || ends < open)) {
                at = ends + 1;
                continue;
            }
        }
        if (open < 0) {
            break;
        }
        const end = closed(text, open);
        // A rule the sheet ends in the middle of says what it got to say.
        const body = text.slice(open + 1, text[end - 1] === '}' ? end - 1 : end);
        at = end;
        if (head.includes('@') || body.includes('{')) {
            continue;
        }
        const names = [];
        for (const one of head.split(',')) {
            const found = /^([a-z][a-z0-9]*)?(\.-?[_a-z][-_a-z0-9]*)?$/i.exec(one.trim());
            if (found && (found[1] || found[2])) {
                names.push((found[1] ?? '').toUpperCase() + (found[2] ?? ''));
            }
        }
        const says = [];
        for (const one of body.split(';')) {
            const colon = one.indexOf(':');
            const name = one.slice(0, Math.max(colon, 0)).trim().toLowerCase();
            const value = one.slice(colon + 1).replace(/!\s*important\s*$/i, '').trim();
            if (SHEET.has(name) && value && value.length <= 300 && !/url\s*\(|expression|[<>{}\\@]/i.test(value)) {
                says.push(`${name}:${value}`);
            }
        }
        if (names.length && says.length) {
            rules.push({ names, says: says.join(';') });
        }
    }
    return rules;
}

/**
 * Give every element of a document that was read — one that is shown nowhere and fetches nothing
 * — what the document's own style sheets say of it, written before what its `style` says: so that
 * what the element says itself stands, and of two rules the later. The sheets are read as text
 * and never put on a page.
 */
function sheeted(parsed) {
    const rules = [];
    for (const sheet of parsed.querySelectorAll('style')) {
        if (rules.length < MOST.rules) {
            rules.push(...rulesOf(sheet.textContent).slice(0, MOST.rules - rules.length));
        }
    }
    if (!rules.length || !parsed.body) {
        return;
    }
    const about = new Map();
    rules.forEach((rule, order) => {
        for (const name of rule.names) {
            about.set(name, [...(about.get(name) ?? []), [order, rule.says]]);
        }
    });
    for (const element of [...parsed.body.querySelectorAll('*')].slice(0, MOST.styled)) {
        const tag = element.tagName.toUpperCase();
        const names = [tag, ...[...element.classList].flatMap((name) => [`.${name}`, `${tag}.${name}`])];
        const said = names.flatMap((name) => about.get(name) ?? []).sort((one, other) => one[0] - other[0]);
        if (said.length) {
            element.setAttribute('style', `${said.map(([, says]) => says).join(';')};${element.getAttribute('style') ?? ''}`);
        }
    }
}

class Reader {
    constructor(tables) {
        this.blocks = [];
        this.open = null;
        this.tables = tables;
    }

    /** The block text goes into: the open one, or a new one of the kind the place asks for. */
    block(place) {
        if (!this.open) {
            this.open = { kind: place.level ? 'h' : 'p', level: place.level, list: place.list, bracket: place.bracket === true, depth: place.depth, align: place.align, dir: place.dir, carried: place.carried, quote: place.quote === true, set: place.set ?? null, runs: [] };
        }
        return this.open;
    }

    close() {
        if (this.open) {
            // Room at the end of a block is no text of it.
            const last = this.open.runs[this.open.runs.length - 1];
            if (last && !last.picture && !last.object) {
                last.text = last.text.replace(/ +$/, '');
                if (!last.text) {
                    this.open.runs.pop();
                }
            }
            // A space that must not be folded away is written as one that does not break: at a
            // block's edge, after another space. Here it is a space again — and a block that
            // holds nothing else, as Word writes an empty paragraph, holds nothing.
            const words = this.open.runs.filter((run) => !run.picture && !run.object);
            if (words.length === this.open.runs.length && words.every((run) => /^[\u00a0 ]*$/.test(run.text))) {
                this.open.runs.length = 0;
            }
            for (const run of words) {
                run.text = run.text.replaceAll('\u00a0', ' ');
            }
            this.blocks.push(this.open);
            this.open = null;
        }
    }

    write(text, looks, place) {
        const block = this.block(place);
        const last = block.runs[block.runs.length - 1];
        const same = last && !last.picture && !last.object && Object.keys({ ...last.looks, ...looks }).every((key) => last.looks[key] === looks[key]);
        if (same) {
            last.text += text;
        } else if (block.runs.length < MOST.runs) {
            block.runs.push({ text, looks });
        }
    }

    walk(node, looks, place, pre) {
        for (const child of node.childNodes) {
            if (this.blocks.length >= MOST.blocks) {
                return;
            }
            if (child.nodeType === 3) {
                // Room between words is one space; room where a block starts is none.
                // Room that folds is the room HTML folds: a space that does not break stays.
                let text = typable(pre ? child.data : child.data.replace(/[ \t\n\r\f]+/g, ' '));
                const at = this.open?.runs[this.open.runs.length - 1];
                if (!pre && (!at || (!at.picture && !at.object && (at.text.endsWith(' ') || at.text.endsWith('\n'))))) {
                    text = text.replace(/^ /, '');
                }
                if (text) {
                    this.write(text, looks, place);
                }
                continue;
            }
            if (child.nodeType !== 1 || SKIPPED.has(child.tagName.toUpperCase())) {
                continue;
            }
            // The sign Word writes before an item of a list, with the room after it: the list's
            // own label stands there instead.
            if (/mso-list:\s*ignore/i.test(child.getAttribute('style') ?? '')) {
                continue;
            }
            const name = child.tagName.toUpperCase();
            // An object of this editor's, carried as its plugin wrote it out: put in again as itself.
            const carried = child.getAttribute('data-ed-object');
            if (carried && carried.length <= 100000) {
                const block = this.block(place);
                if (block.runs.length < MOST.runs) {
                    block.runs.push({ object: carried, looks: {} });
                }
                continue;
            }
            if (name === 'IMG') {
                const picture = pictured(child);
                if (picture) {
                    const block = this.block(place);
                    if (block.runs.length < MOST.runs) {
                        block.runs.push({ picture, looks: {} });
                    }
                }
                continue;
            }
            if (name === 'BR') {
                // A break in a block with text is a line's end in it; alone, an empty block.
                if (this.open?.runs.length) {
                    this.write('\n', looks, place);
                } else {
                    this.block(place);
                    this.close();
                }
                continue;
            }
            if (name === 'TABLE') {
                this.close();
                this.table(child, place);
                continue;
            }
            if (name in TITLES || BLOCKS.has(name)) {
                this.close();
                let inside = standing(child, place);
                if (name in TITLES) {
                    inside = { ...inside, level: TITLES[name], list: null };
                } else if (name === 'UL' || name === 'OL') {
                    // A list in a list — inside one of its items or between them — is a level deeper.
                    const depth = place.lists ? Math.min(place.depth + 1, MOST.depth) : 0;
                    inside = { ...inside, lists: listKind(child, name), bracket: child.getAttribute('data-bracket') === '1', depth, list: null };
                } else if (name === 'LI') {
                    inside = { ...inside, list: place.lists ?? 'bullet' };
                } else if (name === 'BLOCKQUOTE') {
                    inside = { ...inside, quote: true };
                }
                // A paragraph Word made an item of a list says so in its own way: which level,
                // and before its words the sign it is counted with.
                const worded = name === 'P' ? /mso-list:\s*(?:\S+\s+)?level(\d+)/i.exec(child.getAttribute('style') ?? '') : null;
                if (worded) {
                    const sign = [...child.querySelectorAll('span[style]')].find((span) => /mso-list:\s*ignore/i.test(span.getAttribute('style')));
                    inside = { ...inside, list: wordList(sign?.textContent ?? ''), depth: Math.min(Math.max(Number(worded[1]) - 1, 0), MOST.depth) };
                }
                // A block of this editor's, carried as its plugin wrote it out: made that again.
                const carried = child.getAttribute('data-ed-block');
                if (name === 'P' || name === 'LI' || name in TITLES) {
                    inside = { ...inside, carried: carried && carried.length <= 100000 ? carried : null, set: setOf(child, place.dir === 'rtl') };
                }
                const before = this.blocks.length;
                this.walk(child, looksOf(child, looks), inside, pre || name === 'PRE');
                this.close();
                // A paragraph, a title or an item with nothing in it is still a block.
                const empty = this.blocks.length === before;
                if (empty && (name === 'P' || name === 'LI' || name in TITLES)) {
                    this.block(inside);
                    this.close();
                }
                // What follows an item's own words inside it — a list in a list — is no longer that item.
                continue;
            }
            this.walk(child, looksOf(child, looks), place, pre);
        }
    }

    table(element, place) {
        if (this.tables >= MOST.tables) {
            return;
        }
        // Each row's cells stand in the places no cell above lies over.
        const rows = [];
        const taken = new Set();
        for (const line of [...(element.rows ?? [])].slice(0, MOST.rows)) {
            const row = rows.length;
            const cells = [];
            let col = 0;
            for (const cell of line.cells ?? []) {
                while (taken.has(`${row},${col}`)) {
                    col += 1;
                }
                if (col >= MOST.cols) {
                    break;
                }
                const inside = new Reader(this.tables + 1);
                inside.walk(cell, {}, standing(cell, { dir: place.dir }), false);
                inside.close();
                const over = { cols: Math.min(Math.max(cell.colSpan || 1, 1), MOST.cols - col), rows: Math.max(cell.rowSpan || 1, 1) };
                for (let down = 0; down < over.rows; down += 1) {
                    for (let across = 0; across < over.cols; across += 1) {
                        taken.add(`${row + down},${col + across}`);
                    }
                }
                cells[col] = { blocks: inside.blocks, ...over };
                // The colour behind the cell, unless it is white, and where what it holds stands.
                const fill = colour(cell.style.backgroundColor || cell.getAttribute('bgcolor') || '');
                if (fill !== null && fill !== 0xffffffff) {
                    cells[col].fill = fill;
                }
                const stand = { middle: 'middle', bottom: 'bottom' }[(cell.style.verticalAlign || cell.getAttribute('valign') || '').toLowerCase()];
                if (stand) {
                    cells[col].stand = stand;
                }
                col += over.cols;
            }
            rows.push(cells);
        }
        // How wide the columns say they are, in the editor's units: a point is sixty-four.
        const widths = [];
        for (const col of element.querySelectorAll(':scope > colgroup > col, :scope > col')) {
            const said = /^([\d.]+)(pt|px)?$/.exec((col.style.width || col.getAttribute('width') || '').trim());
            const points = said ? parseFloat(said[1]) * (said[2] === 'pt' ? 1 : 0.75) : 0;
            const units = points > 0 ? Math.min(Math.max(Math.round(points * 64), 10 * 64), 2000 * 64) : null;
            for (let span = Math.min(Math.max(col.span || 1, 1), MOST.cols); span > 0 && widths.length < MOST.cols; span -= 1) {
                widths.push(units);
            }
        }
        // The colour of its lines, and which of them are drawn, as a page of this editor wrote them.
        const line = colour(element.style.borderColor || '');
        const lines = ['none', 'between'].includes(element.getAttribute('data-ed-lines')) ? element.getAttribute('data-ed-lines') : null;
        this.blocks.push(...squared(rows).map((table) => ({ ...table, widths, line, lines })));
    }
}

/**
 * Rows of cells — each `{ blocks, cols, rows }` at the place it starts, places a cell lies over left
 * out — as a table of whole rows: no cell past the table's edges, nothing where a cell lies over.
 * Nothing where there is no cell at all.
 */
export function squared(rows) {
    const cols = Math.max(0, ...rows.map((cells) => cells.reduce((most, cell, at) => Math.max(most, at + (cell?.cols ?? 1)), 0)));
    if (!rows.length || !cols) {
        return [];
    }
    const whole = rows.map((cells) => Array.from({ length: cols }, (_, at) => cells[at] ?? { blocks: [], cols: 1, rows: 1 }));
    for (const [row, cells] of whole.entries()) {
        for (const cell of cells) {
            cell.rows = Math.min(cell.rows, rows.length - row);
        }
    }
    return [{ kind: 'table', rows: whole }];
}

/**
 * Blocks made fit for an editor that keeps some plugins quiet (`without`: their names): what such
 * an editor cannot make comes in as what it can — a table as the blocks of its cells one after
 * another, a title or an item of a list or a quote as a paragraph, a field as nothing, a picture
 * as nothing, a clause's block as a plain one.
 */
export function tamed(blocks, without) {
    if (!without.length) {
        return blocks;
    }
    const quiet = (name) => without.includes(name);
    const found = [];
    for (const block of blocks) {
        if (block.kind === 'table') {
            if (quiet('table')) {
                for (const cells of block.rows) {
                    for (const cell of cells) {
                        found.push(...tamed(cell.blocks, without));
                    }
                }
            } else {
                const rows = block.rows.map((cells) => cells.map((cell) => ({ ...cell, blocks: tamed(cell.blocks, without) })));
                found.push({ ...block, rows });
            }
            continue;
        }
        const plain = { ...block };
        if (quiet('heading') && plain.kind === 'h') {
            plain.kind = 'p';
            delete plain.level;
        }
        if (quiet('list')) {
            delete plain.list;
            delete plain.depth;
        }
        if (quiet('quote')) {
            delete plain.quote;
        }
        if (quiet('clause')) {
            delete plain.carried;
        }
        plain.runs = plain.runs
            .filter((run) => !(run.object && quiet(run.object.startsWith('insert-note') ? 'note' : 'field')) && !(run.picture && quiet('image')))
            .map((run) => (quiet('marks') && run.looks ? { ...run, looks: {} } : run));
        found.push(plain);
    }
    return found;
}

/**
 * Blocks as the named values the `paste` command reads, each name under `under`. With `without`
 * they are first made fit for an editor that keeps those plugins quiet.
 */
export function said(given, under, args, without = []) {
    const blocks = tamed(given, without);
    args[`${under}n`] = blocks.length;
    blocks.forEach((block, at) => {
        const here = `${under}${at}.`;
        if (block.kind === 'table') {
            args[`${here}kind`] = 'table';
            args[`${here}rows`] = block.rows.length;
            args[`${here}cols`] = block.rows[0].length;
            (block.widths ?? []).slice(0, block.rows[0].length).forEach((width, col) => {
                if (width) {
                    args[`${here}width.${col}`] = width;
                }
            });
            (block.heights ?? []).slice(0, block.rows.length).forEach((height, row) => {
                if (height) {
                    args[`${here}height.${row}`] = height;
                }
            });
            if (block.header > 0) {
                args[`${here}header`] = Math.min(block.header, block.rows.length);
            }
            if (block.whole) {
                args[`${here}whole`] = true;
            }
            if (block.line !== null && block.line !== undefined) {
                args[`${here}line-color`] = block.line;
            }
            if (block.lines) {
                args[`${here}lines`] = block.lines;
            }
            if (block.side) {
                args[`${here}side`] = block.side;
            }
            block.rows.forEach((cells, row) =>
                cells.forEach((cell, col) => {
                    said(cell.blocks, `${here}${row}.${col}.`, args);
                    if (cell.cols > 1) {
                        args[`${here}${row}.${col}.cols`] = cell.cols;
                    }
                    if (cell.rows > 1) {
                        args[`${here}${row}.${col}.rows`] = cell.rows;
                    }
                    if (cell.fill) {
                        args[`${here}${row}.${col}.fill`] = cell.fill;
                    }
                    if (cell.stand) {
                        args[`${here}${row}.${col}.stand`] = cell.stand;
                    }
                }),
            );
            return;
        }
        if (block.kind === 'h') {
            args[`${here}kind`] = 'h';
            args[`${here}level`] = block.level;
        }
        if (block.list) {
            args[`${here}list`] = block.list;
            args[`${here}depth`] = block.depth ?? 0;
            if (block.bracket) {
                args[`${here}bracket`] = true;
            }
        }
        for (const name of ['align', 'dir']) {
            if (block[name]) {
                args[`${here}${name}`] = block[name];
            }
        }
        if (block.carried) {
            args[`${here}block`] = block.carried;
        }
        if (block.ref) {
            args[`${here}ref`] = block.ref;
        }
        if (block.quote) {
            args[`${here}quote`] = true;
        }
        // What the block says of how it is set, under the names of a paragraph's settings.
        for (const [name, value] of Object.entries(block.set ?? {})) {
            args[`${here}${name}`] = value;
        }
        args[`${here}n`] = block.runs.length;
        block.runs.forEach((run, number) => {
            if (run.object) {
                args[`${here}${number}.object`] = run.object;
                return;
            }
            if (run.picture) {
                args[`${here}${number}.image`] = run.picture.src;
                args[`${here}${number}.width`] = run.picture.width;
                args[`${here}${number}.height`] = run.picture.height;
                if (run.picture.alt) {
                    args[`${here}${number}.alt`] = run.picture.alt;
                }
                for (const [name, said] of Object.entries(run.picture.float ?? {})) {
                    args[`${here}${number}.${name}`] = said;
                }
                return;
            }
            args[`${here}${number}.text`] = run.text;
            for (const [look, value] of Object.entries(run.looks)) {
                // A link's blue and its line are the link's own.
                const own = run.looks.link && (look === 'color' || look === 'underline');
                // Text said to be not bold, or upright, says so: in a title, whose text is bold
                // of itself, saying nothing would make it bold. The engine keeps it only there.
                const unsaid = value === false && (look === 'bold' || look === 'italic');
                if ((value !== false || unsaid) && value !== null && value !== undefined && !own) {
                    args[`${here}${number}.${look}`] = value;
                }
            }
        });
    });
    return args;
}

/**
 * The content of a clipboard's HTML as the `paste` command is told it, or null where there is
 * nothing in it to put in.
 */
export function brought(html, without = []) {
    const parsed = new DOMParser().parseFromString(html, 'text/html');
    sheeted(parsed);
    const reader = new Reader(0);
    reader.walk(parsed.body, {}, { level: null, list: null, lists: null, depth: 0, align: null, dir: null }, false);
    reader.close();
    const blocks = tamed(reader.blocks, without);
    return blocks.length ? said(blocks, '', {}) : null;
}
