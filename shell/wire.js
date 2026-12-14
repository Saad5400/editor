// What crosses to the engine and back: 32-bit little-endian words. A string or a run of bytes is its
// length in bytes, the bytes, then zeros up to a whole word. See bindings/wasm/src/lib.rs.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export const MOTION = {
    left: 0,
    right: 1,
    wordLeft: 2,
    wordRight: 3,
    lineStart: 4,
    lineEnd: 5,
    up: 6,
    down: 7,
    docStart: 8,
    docEnd: 9,
    pageUp: 10,
    pageDown: 11,
    blockUp: 12,
    blockDown: 13,
};

export const PICK = { word: 0, block: 1, more: 2 };

export const DOC_CHANGED = 1;
export const SELECTION_CHANGED = 2;
export const PAGES_COMPLETE = 4;
export const PAGES_GAVE_UP = 8;
export const FOLDS_CHANGED = 16;
/** The document has sections: its pages may be of other sheets. */
export const SECTIONS = 32;
const NOWHERE = 0xffffffff;

/** A request: a row of records, sent in one call. */
export class Request {
    constructor() {
        this.words = [];
    }

    get empty() {
        return this.words.length === 0;
    }

    word(value) {
        this.words.push(value >>> 0);
        return this;
    }

    bytes(bytes) {
        this.word(bytes.length);
        for (let at = 0; at < bytes.length; at += 4) {
            const [a, b = 0, c = 0, d = 0] = bytes.subarray(at, at + 4);
            this.word(a | (b << 8) | (c << 16) | (d << 24));
        }
        return this;
    }

    str(text) {
        return this.bytes(encoder.encode(text));
    }

    /** `x` and `y` in 1/64 point from the sheet's top left corner. */
    click(page, x, y, extend) {
        return this.word(1).word(page).word(x).word(y).word(extend ? 1 : 0);
    }

    /** A click that picks the word or the block under it. */
    pick(page, x, y, what) {
        return this.word(9).word(page).word(x).word(y).word(what);
    }

    press(motion, extend) {
        return this.word(2).word(motion).word(extend ? 1 : 0);
    }

    /** `args`: an object of strings, whole numbers, booleans and nulls. */
    run(name, args = {}) {
        return this.word(3).named(name, args);
    }

    /** A name and its arguments: what a command is run with and a question asked with. */
    named(name, args = {}) {
        const entries = Object.entries(args);
        this.str(name).word(entries.length);
        for (const [key, value] of entries) {
            this.str(key);
            if (value === null) {
                this.word(0);
            } else if (typeof value === 'boolean') {
                this.word(1).word(value ? 1 : 0);
            } else if (typeof value === 'number' || typeof value === 'bigint') {
                const whole = BigInt.asUintN(64, BigInt(value));
                this.word(2).word(Number(whole & 0xffffffffn)).word(Number(whole >> 32n));
            } else {
                this.word(3).str(String(value));
            }
        }
        return this;
    }

    /** The user paused: what is typed next is an undo step of its own. */
    pause() {
        return this.word(10);
    }

    undo() {
        return this.word(4);
    }

    redo() {
        return this.word(5);
    }

    layout(pages) {
        return this.word(6).word(pages);
    }

    /** Lengths in 1/64 point. */
    sheet({ width, height, top, bottom, start, end, rtl }) {
        return this.word(7).word(width).word(height).word(top).word(bottom).word(start).word(end).word(rtl ? 1 : 0);
    }

    /**
     * Lay the document out to be read on a small screen, on the sheet given — one column, without
     * what belongs to print — or, with `on` false, as it is printed, on that sheet where the
     * document asks for none of its own.
     */
    reading(on, { width, height, top, bottom, start, end, rtl }) {
        this.word(15).word(on ? 1 : 0);
        return this.word(width).word(height).word(top).word(bottom).word(start).word(end).word(rtl ? 1 : 0);
    }

    /** `commits`: an array of byte arrays from the server. */
    receive(commits) {
        const inner = new Request();
        for (const commit of commits) {
            inner.bytes(commit);
        }
        return this.word(8).bytes(inner.encode());
    }

    /**
     * Start again from the server's document, after too long away to be told what was missed: the
     * number of its last commit, the last transaction of this user's it had taken, its snapshot.
     */
    startAgain(snapshot, seq, acked) {
        const long = (value) => this.word(Number(value & 0xffffffffn)).word(Number(value >> 32n));
        this.word(11);
        long(BigInt(seq));
        long(BigInt(acked));
        return this.bytes(snapshot);
    }

    /**
     * Fold what a name means — a clause, down to its title — in this user's view alone, or with
     * `on` false show it whole again. Nothing in the document changes.
     */
    fold(name, on, whole = false) {
        return this.word(whole ? 21 : 19).str(name).word(on ? 1 : 0);
    }

    /** Keep room after a block, by its id, in this user's view alone: a length in 1/64 point, 0 for none. */
    roomAfter(id, length) {
        return this.word(20).str(id).word(Math.max(0, Math.round(length)));
    }

    /**
     * Make the document read again as an earlier version of itself did: that version's snapshot. With
     * `within`, `[name, value]` of a setting, only the document's own blocks that say it so.
     */
    restoreTo(snapshot, within = null) {
        return within ? this.word(22).bytes(snapshot).str(within[0]).str(String(within[1])) : this.word(12).bytes(snapshot);
    }

    /**
     * From now on what the user writes is suggested, under the name given; or, with `on` false,
     * written as before.
     */
    suggesting(on, who = '') {
        return this.word(14).word(on ? 1 : 0).str(who);
    }

    /** Turn what is picked round: its other end is the one that moves now. */
    turn() {
        return this.word(13);
    }

    /** Pick from one end to another: the bytes `engine.selection()` gave earlier. */
    select(ends) {
        this.word(17);
        for (const word of new Uint32Array(ends.buffer, ends.byteOffset, ends.byteLength >> 2)) {
            this.word(word);
        }
        return this;
    }

    /** Put words in place of one of the places the last search found; no words take its words away. */
    replaced(index, words) {
        return this.word(18).word(index).str(words);
    }

    /** Pick one of the places the last search found, counted from none. */
    found(index) {
        return this.word(16).word(index);
    }

    encode() {
        return new Uint8Array(new Uint32Array(this.words).buffer);
    }
}

function words(bytes) {
    return new Uint32Array(bytes.buffer, bytes.byteOffset, bytes.byteLength >> 2);
}

/** The reply to a request. */
export function reply(bytes) {
    const all = words(bytes);
    if (all[0] !== 0x52444445 || all[1] !== 2) {
        throw new Error('the engine and the shell are of different versions');
    }
    const signed = new Int32Array(all.buffer, all.byteOffset, all.length);
    const results = [];
    let at = 12;
    for (let n = 0; n < all[11]; n += 1) {
        const code = all[at];
        at += 1;
        if (code === 3) {
            const length = all[at];
            const start = bytes.byteOffset + (at + 1) * 4;
            const reason = decoder.decode(new Uint8Array(bytes.buffer, start, length));
            results.push({ refused: reason });
            at += 1 + Math.ceil(length / 4);
        } else {
            results.push({ selected: code === 1, changed: code === 2 });
        }
    }
    return {
        docChanged: (all[2] & DOC_CHANGED) !== 0,
        selectionChanged: (all[2] & SELECTION_CHANGED) !== 0,
        complete: (all[2] & PAGES_COMPLETE) !== 0,
        gaveUp: (all[2] & PAGES_GAVE_UP) !== 0,
        foldsChanged: (all[2] & FOLDS_CHANGED) !== 0,
        sections: (all[2] & SECTIONS) !== 0,
        pages: all[3],
        sheet: { width: signed[4], height: signed[5] },
        caret:
            all[6] === NOWHERE
                ? null
                : { page: all[6], x: signed[7], y: signed[8], width: signed[9], height: signed[10] },
        results,
    };
}

/** What a toolbar shows (`Session::look`): `{canUndo, canRedo, kind, props, mixed, attrs, size}`. */
export function look(bytes) {
    const all = words(bytes);
    let at = 1;
    const text = () => {
        const length = all[at];
        const found = decoder.decode(new Uint8Array(bytes.buffer, bytes.byteOffset + (at + 1) * 4, length));
        at += 1 + Math.ceil(length / 4);
        return found;
    };
    const value = () => {
        const kind = all[at];
        at += 1;
        if (kind === 0) {
            return null;
        }
        if (kind === 1) {
            at += 1;
            return all[at - 1] !== 0;
        }
        if (kind === 2) {
            at += 2;
            return Number(BigInt.asIntN(64, BigInt(all[at - 2]) | (BigInt(all[at - 1]) << 32n)));
        }
        return text();
    };
    const pairs = () => {
        const found = {};
        for (let n = all[at++]; n > 0; n -= 1) {
            const name = text();
            found[name] = value();
        }
        return found;
    };
    const kind = text();
    const props = pairs();
    const mixed = [];
    for (let n = all[at++]; n > 0; n -= 1) {
        mixed.push(text());
    }
    // The size the block gives its text is told among what the block says, and is none of it:
    // it is handed on beside (`size`), for a list of sizes to show where the text says none.
    const attrs = pairs();
    const size = attrs['size-shown'] ?? null;
    delete attrs['size-shown'];
    // And where the caret stands — its block's id and how far into its text — is told the same
    // way and handed on beside (`at`).
    const at_ = attrs['block-id'] === undefined ? null : { id: attrs['block-id'], offset: attrs.offset ?? 0 };
    delete attrs['block-id'];
    delete attrs.offset;
    // How the text is seen, its block's look with its own: true, false, or null where part is so.
    const seen = {};
    for (const name of ['bold', 'italic', 'underline', 'strike']) {
        seen[name] = attrs[`${name}-seen`] ?? null;
        delete attrs[`${name}-seen`];
    }
    return { canUndo: (all[0] & 1) !== 0, canRedo: (all[0] & 2) !== 0, kind, props, mixed, attrs, size, at: at_, seen };
}

/**
 * Where the two ends of what is picked stand (`Session::ends`): `[kept, moving]`, each
 * `{ page, x, y, height }` in 1/64 point; null where nothing is picked.
 */
export function ends(bytes) {
    const all = words(bytes);
    if (all.length < 8) {
        return null;
    }
    const signed = new Int32Array(all.buffer, all.byteOffset, all.length);
    const end = (at) => ({ page: all[at], x: signed[at + 1], y: signed[at + 2], height: signed[at + 3] });
    return [end(0), end(4)];
}

/** Where the others' carets stand on a page (`Session::others`): `[{ who, x, y, width, height }]`. */
export function others(bytes) {
    const all = words(bytes);
    const signed = new Int32Array(all.buffer, all.byteOffset, all.length);
    const found = [];
    for (let n = 0, at = 1; n < all[0]; n += 1, at += 6) {
        const who = BigInt(all[at]) | (BigInt(all[at + 1]) << 32n);
        found.push({ who, x: signed[at + 2], y: signed[at + 3], width: signed[at + 4], height: signed[at + 5] });
    }
    return found;
}

/** The text blocks and their places, without their contents (Session::block_positions). */
export function blockPositions(bytes) {
    const all = words(bytes);
    const signed = new Int32Array(all.buffer, all.byteOffset, all.length);
    let at = 1;
    const text = () => {
        const length = all[at++];
        const value = decoder.decode(bytes.subarray(at * 4, at * 4 + length));
        at += Math.ceil(length / 4);
        return value;
    };
    const readBox = (target) => {
        target.page = all[at++];
        target.x = signed[at++];
        target.y = signed[at++];
        target.width = signed[at++];
        target.height = signed[at++];
        return target;
    };
    const result = [];
    for (let i = 0; i < all[0]; i++) {
        const block = { id: text(), kind: text(), textLength: all[at++] + all[at++] * 0x100000000 };
        if (all[at] === 0xffffffff) at++;
        else block.end = readBox({});
        if (all[at] === 0xffffffff) at++;
        else readBox(block);
        const count = all[at++];
        if (count) {
            block.frames = [];
            for (let j = 0; j < count; j++) block.frames.push(readBox({}));
        }
        result.push(block);
    }
    return result;
}

/** What a question was answered with: an array of records, or null for a question nobody answers. */
export function answers(bytes) {
    const all = words(bytes);
    if (all[0] === 0) {
        return null;
    }
    let at = 2;
    const text = () => {
        const length = all[at];
        const found = decoder.decode(new Uint8Array(bytes.buffer, bytes.byteOffset + (at + 1) * 4, length));
        at += 1 + Math.ceil(length / 4);
        return found;
    };
    const records = [];
    for (let n = all[1]; n > 0; n -= 1) {
        const record = {};
        for (let pairs = all[at++]; pairs > 0; pairs -= 1) {
            const name = text();
            const kind = all[at++];
            if (kind === 0) {
                record[name] = null;
            } else if (kind === 1) {
                record[name] = all[at++] !== 0;
            } else if (kind === 2) {
                record[name] = Number(BigInt.asIntN(64, BigInt(all[at]) | (BigInt(all[at + 1]) << 32n)));
                at += 2;
            } else {
                record[name] = text();
            }
        }
        records.push(record);
    }
    return records;
}

/** Names as the engine writes a row of them: their count, then each as a string. */
/** The room a view keeps after blocks (`Session::rooms_after`): `{ id: length }`, in 1/64 point. */
export function rooms(bytes) {
    const all = words(bytes);
    const found = {};
    let at = 1;
    for (let n = all[0]; n > 0; n -= 1) {
        const length = all[at];
        const id = decoder.decode(new Uint8Array(bytes.buffer, bytes.byteOffset + (at + 1) * 4, length));
        at += 1 + Math.ceil(length / 4);
        found[id] = all[at] | 0;
        at += 1;
    }
    return found;
}

export function names(bytes) {
    const all = words(bytes);
    const found = [];
    let at = 1;
    for (let n = all[0]; n > 0; n -= 1) {
        const length = all[at];
        found.push(decoder.decode(new Uint8Array(bytes.buffer, bytes.byteOffset + (at + 1) * 4, length)));
        at += 1 + Math.ceil(length / 4);
    }
    return found;
}

function hex(all, at) {
    let text = '';
    for (let word = 3; word >= 0; word -= 1) {
        text += all[at + word].toString(16).padStart(8, '0');
    }
    return text;
}

function css(color) {
    const [r, g, b, a] = [color >>> 24, (color >>> 16) & 255, (color >>> 8) & 255, color & 255];
    return a === 255 ? `rgb(${r} ${g} ${b})` : `rgb(${r} ${g} ${b} / ${(a / 255).toFixed(3)})`;
}

/**
 * A display list (crates/display/src/wire.rs). Glyph runs keep their glyphs as words in place:
 * `id, x, y` each, read through `ids` and `at`.
 */
export function list(bytes) {
    const all = words(bytes);
    if (all[0] !== 0x4c444445 || all[1] !== 2) {
        throw new Error('a page the shell cannot read');
    }
    const signed = new Int32Array(all.buffer, all.byteOffset, all.length);
    const fonts = [];
    let at = 5;
    for (let n = 0; n < all[2]; n += 1) {
        fonts.push({ key: hex(all, at), words: all.slice(at, at + 4) });
        at += 4;
    }
    // Where each picture is fetched from.
    const images = [];
    for (let n = 0; n < all[3]; n += 1) {
        const length = all[at];
        images.push(decoder.decode(new Uint8Array(bytes.buffer, bytes.byteOffset + (at + 1) * 4, length)));
        at += 1 + Math.ceil(length / 4);
    }
    const items = [];
    for (let n = 0; n < all[4]; n += 1) {
        if (all[at] === 3) {
            items.push({
                image: images[all[at + 1]],
                x: signed[at + 2],
                y: signed[at + 3],
                width: signed[at + 4],
                height: signed[at + 5],
            });
            at += 6;
        } else if (all[at] === 1) {
            const count = all[at + 6];
            items.push({
                font: fonts[all[at + 1]],
                size: signed[at + 2],
                color: css(all[at + 3]),
                x: signed[at + 4],
                y: signed[at + 5],
                count,
                ids: all.subarray(at + 7, at + 7 + count * 3),
                at: signed.subarray(at + 7, at + 7 + count * 3),
            });
            at += 7 + count * 3;
        } else {
            items.push({
                fill: css(all[at + 5]),
                x: signed[at + 1],
                y: signed[at + 2],
                width: signed[at + 3],
                height: signed[at + 4],
            });
            at += 6;
        }
    }
    return items;
}

/** The two lists of an overlay: under the page's content and over it. */
export function overlay(bytes) {
    const length = words(bytes)[0];
    const padded = Math.ceil(length / 4) * 4;
    const behind = bytes.subarray(4, 4 + length);
    const front = bytes.subarray(8 + padded, 8 + padded + words(bytes.subarray(4 + padded))[0]);
    return { behind: list(behind), front: list(front) };
}

/** Glyph shapes from the engine's reply, as paths in font units with y upwards. */
export function outlines(bytes, ids, into, bounds) {
    const all = words(bytes);
    const numbers = new Float32Array(all.buffer, all.byteOffset, all.length);
    let at = 1;
    for (const id of ids) {
        const end = at + 1 + all[at];
        at += 1;
        const path = new Path2D();
        let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
        while (at < end) {
            const kind = all[at];
            if (bounds) {
                // The hull of the end and control points contains every curve.
                const points = kind < 2 ? 1 : kind === 2 ? 2 : kind === 3 ? 3 : 0;
                for (let i = 0; i < points; i++) {
                    const x = numbers[at + i * 2 + 1], y = numbers[at + i * 2 + 2];
                    minX = Math.min(minX, x);
                    minY = Math.min(minY, y);
                    maxX = Math.max(maxX, x);
                    maxY = Math.max(maxY, y);
                }
            }
            if (kind === 0) {
                path.moveTo(numbers[at + 1], numbers[at + 2]);
                at += 3;
            } else if (kind === 1) {
                path.lineTo(numbers[at + 1], numbers[at + 2]);
                at += 3;
            } else if (kind === 2) {
                path.quadraticCurveTo(numbers[at + 1], numbers[at + 2], numbers[at + 3], numbers[at + 4]);
                at += 5;
            } else if (kind === 3) {
                path.bezierCurveTo(
                    numbers[at + 1],
                    numbers[at + 2],
                    numbers[at + 3],
                    numbers[at + 4],
                    numbers[at + 5],
                    numbers[at + 6],
                );
                at += 7;
            } else {
                path.closePath();
                at += 1;
            }
        }
        if (bounds && minX <= maxX) bounds.set(id, [minX, minY, maxX, maxY]);
        into.set(id, path);
    }
    return all[0];
}
