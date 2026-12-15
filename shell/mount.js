// The editor, put on a page in one call: the engine, its fonts, the page's view, and — for a document
// the server keeps — the link to its room. What an application imports.

import init, { Engine, Host } from './pkg/ed_clm_wasm.js';
import { EditorView } from './editor.js';
import { Request, answers } from './wire.js';
import { join } from './sync.js';
import { peers } from './peers.js';

let started = null;
/** A window narrower than this, in pixels, is a telephone's. */
const NARROW = 640;
// A family's name as the engine tells families apart: its letters and digits, in small letters.
const key = (family) => [...String(family)].filter((sign) => /[\p{L}\p{N}]/u.test(sign)).join('').toLowerCase();

/**
 * Put the editor into `host`, an element that scrolls.
 *
 * `fonts`: `[{ family, url, bold, italic, fallback }]` — the files the pages are set in. Those that
 * say `fallback`, or else the first family given, are where letters are looked for that a text's own
 * family has not, and text that names no family is set in; they are fetched at once, with the
 * families the document names, and the others only once the document names them (`loadFonts:
 * 'all'` fetches every one at the start). `view.started` says what starting took. A file that holds
 * many weights in one is the family's plain text at `weight` (the one it starts from where none
 * is said) and, unless the family has a bold file of its own, its bold at `boldWeight` (700):
 * `{ family: 'Readex Pro', url, weight: 300, boldWeight: 600 }`.
 *
 * For a document the server keeps: `server` (the address its rooms are reached at, `wss://…`), `doc`
 * (the document's name) and `pass` (what the application signed for this user and document, or a
 * function that gives a fresh one — asked again whenever the page comes back after its connection
 * was cut). Without `server` the document is one of this page alone: a new one, or the one
 * `snapshot` holds — a saved version, as `link.version(seq)` gives it — shown in the seat `seat`
 * names (`'reader'` to only look at it). Two such pages show two versions side by side, and
 * `view.compare(snapshot)` on one shows how it differs from the other. With `against` — an earlier
 * version's snapshot — the page shows `snapshot` read against it: what was taken out since stands
 * in the text again where it was, struck through in red, what was written since has green behind
 * it, and `view.differences()` tells each. Such a page is for reading: its document is nobody's.
 *
 * Or, for a document written together with no server, `peers`: what `peers()` of `peers.js` takes
 * from the application — its requests and its channel (ADR 0082).
 *
 * `who`: the name this user's suggestions are made under. In the seat of a suggester the user
 * suggests from the start; anyone else does once the application says `view.suggest(true, who)`.
 *
 * `upload`: a function handed a picture's `File` the user chose, pasted or dropped, that keeps it
 * and resolves with the address the document names it by. Without it small pictures are kept in
 * the document itself. `keeps`: a function that says of a picture's address whether it is one of
 * the application's own; a picture pasted with text from anywhere else is fetched and handed to
 * `upload`. Without it, the addresses of the page's own site are.
 *
 * `reading`: `true` to show the document to be read on a small screen — one column as wide as the
 * window — instead of as it is printed; `'auto'` to do so in a window narrower than 640 pixels.
 * `view.setReading(true | false)` changes it at any time; `view.reading` says which it is.
 *
 * `words`: the words on the menu a finger gets beside what it picked — `{ copy, cut, paste, all }` —
 * and in the box that asks for a link's address — `{ link, ok, remove }`; English where not said.
 *
 * `lang`: `ar` or `en`, the language of the words the view shows itself (the page's own where it is not said; Arabic unless that is English).
 * `placeholder`: words shown in grey on the first page while the document has nothing in it.
 * `dropFloats`: true where a picture's file dropped on a page should float where it fell (it
 *   stands in the line there otherwise).
 * `profile`: `text`, `plain` or `pages` for an editor that offers less (`PROFILES`), or `without`: the names
 *   of the plugins to keep quiet. What a document holds of theirs is still shown.
 * `hint`: words shown in grey in the empty paragraph the caret stands in — what can be done there.
 *
 * `onSeat`: called with the seat the user holds from then on, when the application gives them
 * another while they are in the room.
 *
 * `names`: a function from who the application says someone is to the name shown over their caret.
 * `cover`, `backdrop`, `zoom`, `resolve`, `sheet`: as the view takes them.
 *
 * Resolves with `{ view, engine, link, seat }`: `link` and `seat` are nothing for a document of the
 * page's own. `seat` is what the server lets this user do (`owner`, `reader`, `party:…`).
 */
/**
 * Editors that offer less than the whole: for each, the plugins kept quiet. `text` writes text
 * with titles, lists, quotes and links — a message, a note, what a clause is for; `plain`
 * paragraphs with their looks and nothing else; `pages` writes nothing at all and only puts
 * fields on what is there, moves and fills them — a contract that is the pages of a PDF. Each
 * still shows whatever a document holds.
 */
export const PROFILES = {
    full: [],
    text: ['table', 'image', 'field', 'clause', 'rule', 'comment', 'suggest', 'note'],
    plain: ['table', 'image', 'field', 'clause', 'rule', 'comment', 'suggest', 'note', 'heading', 'list', 'quote'],
    pages: ['table', 'image', 'clause', 'rule', 'comment', 'suggest', 'note', 'heading', 'list', 'quote', 'marks', 'paste', 'editing', 'paragraph'],
};

/**
 * Who writes in a document of the page alone: someone new each time, so that what is written
 * now is told apart from what the document was opened with — also where that was written on
 * such a page before — and two such documents name their blocks apart.
 */
function own() {
    const some = new Uint32Array(2);
    crypto.getRandomValues(some);
    return (BigInt(some[0] & 0xffff) << 32n) + BigInt(some[1]) + 1000n;
}

/** A document of the page alone: the one handed over, or a new one its own writer starts. */
function alone(Engine, options) {
    const writer = own();
    // A new document's first block is its writer's, written before anything the writer adds.
    return options.snapshot
        ? new Engine(writer, 1n, 0n, options.snapshot, options.seat ?? '')
        : new Engine(writer, 16n, 0n, Engine.blank_by(writer), options.seat ?? '');
}

export async function mount(host, options = {}) {
    const { server, doc, pass = '', fonts = [], names } = options;
    // The small program, the room and the first fonts are asked for at once, none waiting for another.
    const timing = { start: performance.now() };
    started ??= init();
    const joining = server
        ? join(server, doc, pass)
        : options.peers
          ? peers({ ...options.peers, Host, ready: started, who: options.who })
          : null;
    const bytes = new Map();
    const fetchFont = (font) => {
        if (!bytes.has(font.url)) {
            bytes.set(font.url, fetch(font.url).then(async (answer) => new Uint8Array(await answer.arrayBuffer())));
        }
        return bytes.get(font.url);
    };
    // Every family's files where asked (`loadFonts: 'all'`); else the families letters fall back to —
    // those that say `fallback`, or the first given — now, and the others as the document uses them.
    const all = options.loadFonts === 'all';
    const marked = fonts.filter((font) => font.fallback === true).map((font) => key(font.family));
    const fallbacks = new Set(marked.length ? marked : fonts.slice(0, 1).map((font) => key(font.family)));
    const eager = fonts.filter((font) => all || fallbacks.has(key(font.family)));
    eager.forEach(fetchFont);
    await started;
    timing.program = performance.now() - timing.start;
    const room = joining ? await joining : null;
    timing.room = performance.now() - timing.start;
    const engine = room
        ? new Engine(room.actor, room.counter, room.seq, room.snapshot, room.seat)
        : options.against
          ? Engine.against(options.snapshot ?? Engine.blank(), options.against, options.seat ?? 'reader')
          : alone(Engine, options);
    // The families the document names, as soon as it is known.
    const used = () => new Set((answers(engine.ask(new Request().named('fonts', {}).encode())) ?? []).map((told) => key(told.family)));
    const wanted = (families) => fonts.filter((font) => families.has(key(font.family)));
    const loaded = new Set();
    const add = async (chosen) => {
        const fresh = chosen.filter((font) => !loaded.has(font));
        const fetched = await Promise.all(fresh.map(fetchFont));
        fresh.forEach((font, index) => {
            if (loaded.has(font)) {
                return;
            }
            loaded.add(font);
            const [bold, italic] = [font.bold === true, font.italic === true];
            if (!engine.add_font_at(font.family, bold, italic, fetched[index], font.weight ?? 0)) {
                throw new Error(`${font.url} is no font`);
            }
            // One file for many weights is the family's bold too, where no file of its own is.
            const own = fonts.some((other) => key(other.family) === key(font.family) && other.bold === true && (other.italic === true) === italic);
            if (!bold && !own && Engine.font_weights(fetched[index]).length > 0) {
                engine.add_font_at(font.family, true, italic, fetched[index], font.boldWeight ?? 700);
            }
        });
        for (const family of new Set(fresh.map((font) => font.family))) {
            engine.fall_back_to(family);
        }
        return fresh.length > 0;
    };
    await add([...eager, ...wanted(used())]);
    timing.fonts = performance.now() - timing.start;
    // An editor that offers less than a document can hold keeps some plugins quiet.
    const without = options.without ?? PROFILES[options.profile ?? 'full'] ?? [];
    if (without.length) {
        engine.keep_quiet(without.join(' '));
    }
    const view = new EditorView(host, engine, { ...options, without, seat: room ? room.seat : (options.seat ?? '') });
    timing.ready = performance.now() - timing.start;
    // What starting took, in milliseconds from the call: the program, the room, the fonts, the view.
    view.started = timing;
    view.fontsLoaded = () => [...new Set([...loaded].map((font) => font.family))];
    // A family the document comes to name — chosen from a list, pasted, written by another — is fetched then.
    if (!all) {
        let asking = false;
        const follow = () => {
            if (asking) {
                return;
            }
            const missing = wanted(used()).filter((font) => !loaded.has(font));
            if (!missing.length) {
                return;
            }
            asking = true;
            add(missing)
                .then((fresh) => fresh && view.send(new Request()))
                .catch(() => {})
                .finally(() => {
                    asking = false;
                    follow();
                });
        };
        view.onChange((change) => change.docChanged && follow());
        follow();
    }
    // The families the page gave, in their order: what a list of fonts offers (`toolbar.js`).
    view.families = [...new Set(fonts.map((font) => font.family))];
    // On a narrow window — a telephone — the document is shown to be read, not as it is printed,
    // where the application asks for that; `view.setReading(false)` shows the printed pages.
    if (options.reading === true || (options.reading === 'auto' && host.clientWidth < NARROW)) {
        view.setReading(true);
    }
    if (room) {
        if (names) {
            room.link.nameOf = names;
        }
        room.link.attach(view, engine);
        // Who may only suggest, suggests: their writing is not refused, it waits for an answer.
        if (room.seat === 'suggester') {
            view.suggest(true, options.who ?? '');
        }
        // Given another seat while here, the user suggests or not as that seat does.
        room.link.onSeat = (seat) => {
            // The seat to go back to when the page lets the user write again; a page that shows
            // the document to be read only stays so.
            view.seat = seat;
            if (!view.editable) {
                engine.reseat('reader');
            }
            view.suggest(seat === 'suggester', options.who ?? '');
            options.onSeat?.(seat);
        };
    }
    return { view, engine, link: room ? room.link : null, seat: room ? room.seat : null };
}
