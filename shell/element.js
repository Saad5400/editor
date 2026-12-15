// The editor as an element of a page: `<ed-editor>`. What an application written in any framework
// puts in its markup; `mount.js` does the work. The element is as large as the page makes it and
// scrolls inside itself.
//
//   <ed-editor server="wss://…" doc="contract-7" pass-url="/editor-pass/contract-7" who="Ann"
//              fonts='[{"family":"amiri","url":"/fonts/Amiri-Regular.ttf"}]'></ed-editor>
//
// Attributes: `toolbar` (the ready bar of buttons over the pages: alone for the usual ones, or the
// names of those wanted with spaces between, `|` for a gap), `toolbar-rows` (`one`: the bar is one
// row and what has no room stands behind a button at its end; `wrap`, `scroll`: as `rows` of
// `toolbar()` in `toolbar.js`), `lang` (`ar` or `en`: the bar's words),
// `menus` (the ready menus on the pages: a bar over picked text, a list at a `/`, at a `+` beside
// a block and at the other button of the mouse), `server`, `doc`, `who`, `zoom`, `grips-in-cells` (a block in a table's cell has a grip and a `+` too), `placeholder` (words shown while the document is empty), `hint` (words shown in the empty paragraph the caret stands in), `profile` (`text` or `plain`: an editor that offers less), `reading` (`auto`, or `true`: the document shown to
// be read on a small screen), `fonts` (JSON, as `mount` takes them), and one of
// `pass` (the pass itself) or `pass-url` (an address that answers a fresh pass as text, asked again
// whenever the connection comes back). Without `server` the document is one of the page alone.
//
// Properties, set before the element is put on the page or at any time before `ready`: `sheet`
// (default page geometry, overridden by document attributes, as for mount), `upload`
// (a function that keeps a picture's file and resolves with its address), `resolve` (a function
// from the address a document names a picture by to the one it is fetched from: a signature the
// application keeps, a picture behind a pass), `keeps` (a function that says of a picture's
// address whether it is one the application keeps already, so that it is not uploaded again), `names` (a function
// from who someone is to the name shown over their caret), `words` (the words on a finger's menu:
// `{ copy, cut, paste, all }`), `snapshot` (for a document of the page alone: a saved version to
// show, in the seat the attribute `seat` names), `against` (with `snapshot`: an earlier version to show
// it against, what went and what came marked — also where the two share no history) and `askLink` (a function that, given the address a link leads to
// now, answers the one it should lead to, `''` for none, `null` for never mind — the
// application's own box in place of the browser's), and `peers` (a document written together with no
// server: what `peers()` of `peers.js` takes).
//
// `tools` (what the bar holds, where names are not enough: as `toolbar()` in `toolbar.js` takes
// its `items`), `toolWords` (words of the bar to say otherwise, by item name) and `menuOptions`
// (what `menus()` in `menus.js` takes: which parts, their entries, their words).
// `element.menus` is what `menus()` answered.
//
// The attribute `spelling` checks spelling as it is written (`spell.js`: Arabic and English
// with the dictionaries that come with the editor; `spellOptions` is what `speller()` takes),
// and `element.spelling` is what it answered, once it is there.
//
// The attribute `ruler` puts a ruler over the pages (`ruler="in"` counts in inches): the
// sheet's margins and the caret's block's indents, each drawn to change it; `element.ruler` is
// what `ruler()` in `ruler.js` answered.
//
// Looking for words and replacing them (the command key with F, with H) is there unless the
// attribute `find` says `off`; `findOptions` is what `finder()` in `find.js` takes, and
// `element.finder` what it answered.
//
// Once the editor stands: `element.view`, `element.link`, `element.seat`, `element.bar` (the bar,
// if one was asked for), and the events `focused` (detail `{ focused }`: the pages took the keyboard, or gave it up), `ready`
// (detail: `{ view, link, seat }`), `change` (what the view's `onChange` hands over), `field` (the
// field that was clicked), `fieldover` (the field the mouse came over, or `null` when it left them), `zoom` (detail `{ zoom }`: the pages are shown at another size), `chip` (the chip of `view.chips` pressed), `people` (who is in the document), `state` (`live`, `away`, `refused`)
// and `failed` (the reason the editor could not be opened: a pass that was refused, a server that
// cannot be reached).

import { mount } from './mount.js';
import { ruler } from './ruler.js';
import { finder } from './find.js';
import { menus } from './menus.js';
import { toolbar } from './toolbar.js';

class EdEditor extends HTMLElement {
    constructor() {
        super();
        this.view = null;
        this.link = null;
        this.seat = null;
        this.upload = null;
        this.resolve = null;
        this.keeps = null;
        this.names = null;
        this.words = null;
        this.askLink = null;
        this.snapshot = null;
        this.against = null;
        this.tools = null;
        this.toolWords = null;
        this.bar = null;
        this.menuOptions = null;
        this.findOptions = null;
        this.menus = null;
        this.opening = null;
        this.peers = null;
    }

    connectedCallback() {
        if (this.opening) {
            return;
        }
        if (!this.style.display) {
            this.style.display = 'block';
        }
        // Left on the page for a moment before it opens, so that properties set right after the
        // element was made are there.
        this.opening = Promise.resolve().then(() => this.open());
    }

    disconnectedCallback() {
        this.link?.close();
        this.bar?.destroy();
        this.menus?.destroy();
        this.menus = null;
        this.finder?.destroy();
        this.finder = null;
        this.ruler?.destroy();
        this.ruler = null;
        this.spelling?.destroy();
        this.spelling = null;
        this.view?.destroy();
        this.view = null;
        this.bar = null;
        this.link = null;
        this.opening = null;
        this.replaceChildren();
    }

    tell(name, detail) {
        this.dispatchEvent(new CustomEvent(name, { detail }));
    }

    async open() {
        const said = (name) => this.getAttribute(name) ?? undefined;
        const barred = this.tools !== null || this.hasAttribute('toolbar');
        const frame = this.ownerDocument.createElement('div');
        frame.style.cssText = 'height:100%;display:flex;flex-direction:column';
        const top = this.ownerDocument.createElement('div');
        const host = this.ownerDocument.createElement('div');
        host.style.cssText = 'flex:1;min-height:0';
        frame.append(top, host);
        this.replaceChildren(frame);
        const address = said('pass-url');
        const pass = address
            ? () => fetch(address, { credentials: 'same-origin' }).then((answer) => answer.text())
            : (said('pass') ?? '');
        try {
            const { view, link, seat } = await mount(host, {
                server: said('server'),
                peers: this.peers ?? undefined,
                doc: said('doc'),
                pass,
                who: said('who') ?? '',
                sheet: this.sheet ?? undefined,
                zoom: Number(said('zoom')) || 1,
                gripsInCells: this.hasAttribute('grips-in-cells'),
                reading: said('reading') === 'auto' ? 'auto' : said('reading') === 'true' || said('reading') === '',
                fonts: JSON.parse(said('fonts') ?? '[]'),
                upload: this.upload ?? undefined,
                resolve: this.resolve ?? undefined,
                keeps: this.keeps ?? undefined,
                names: this.names ?? undefined,
                words: this.words ?? undefined,
                lang: said('lang') ?? undefined,
                snapshot: this.snapshot ?? undefined,
                against: this.against ?? undefined,
                placeholder: said('placeholder') ?? undefined,
                hint: said('hint') ?? undefined,
                profile: said('profile') ?? undefined,
                // The plugins to keep quiet, by name with spaces between, where no profile fits.
                without: said('without')?.split(/\s+/).filter(Boolean) ?? undefined,
                seat: said('seat') ?? undefined,
                onSeat: (seat) => {
                    this.seat = seat;
                    this.tell('seat', { seat });
                },
            });
            // Taken off the page while it opened: nothing is left standing.
            if (!this.isConnected) {
                link?.close();
                view.destroy();
                return;
            }
            Object.assign(this, { view, link, seat });
            if (barred) {
                const names = (said('toolbar') ?? '').split(/\s+/).filter(Boolean);
                this.bar = toolbar(view, top, {
                    items: this.tools ?? (names.length ? names : undefined),
                    words: this.toolWords ?? undefined,
                    rows: said('toolbar-rows'),
                    lang: said('lang'),
                    fonts: [...new Set(JSON.parse(said('fonts') ?? '[]').map((font) => font.family))],
                });
            }
            // Spelling is checked where the page asks for it: the attribute `spelling`. The small
            // program and the dictionaries are fetched then, and the pages do not wait for them.
            if (this.hasAttribute('spelling')) {
                import('./spell.js')
                    .then(({ speller }) => speller(view, this.spellOptions ?? {}))
                    .then((spelling) => {
                        if (this.view === view) {
                            this.spelling = spelling;
                        } else {
                            spelling.destroy();
                        }
                    })
                    .catch((reason) => this.tell('failed', { reason: `spelling: ${String(reason?.message ?? reason)}` }));
            }
            // A ruler over the pages where the page asks for one: the attribute `ruler`.
            if (this.hasAttribute('ruler')) {
                this.ruler = ruler(view, top, { lang: said('lang'), unit: said('ruler') === 'in' ? 'in' : 'cm' });
            }
            if (this.askLink) {
                view.askLink = this.askLink;
            }
            if (this.menuOptions !== null || this.hasAttribute('menus')) {
                this.menus = menus(view, { lang: said('lang'), ...this.menuOptions });
            }
            // Looking for words is there unless the page says it has its own: `find="off"`.
            if (said('find') !== 'off') {
                this.finder = finder(view, { lang: said('lang'), ...this.findOptions });
            }
            view.onChange((change) => this.tell('change', change));
            view.onField = (field) => this.tell('field', field);
            view.onFieldOver = (field) => this.tell('fieldover', field);
            view.onFocus = (focused) => this.tell('focused', { focused });
            view.onZoom = (zoom) => this.tell('zoom', { zoom });
            view.onPeople = (people) => this.tell('people', people);
            view.onPut = (put) => this.tell('put', put);
            view.onChip = (chip) => this.tell('chip', chip);
            if (link) {
                link.onState = (state, reason) => this.tell('state', { state, reason });
            }
            this.tell('ready', { view, link, seat });
        } catch (reason) {
            this.tell('failed', { reason: String(reason?.message ?? reason) });
        }
    }
}

if (!customElements.get('ed-editor')) {
    customElements.define('ed-editor', EdEditor);
}

export { EdEditor };
