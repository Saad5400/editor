// The editor as an element of a page: `<ed-editor>`. What an application written in any framework
// puts in its markup; `mount.js` does the work. The element is as large as the page makes it and
// scrolls inside itself.
//
//   <ed-editor server="wss://…" doc="contract-7" pass-url="/editor-pass/contract-7" who="Ann"
//              fonts='[{"family":"amiri","url":"/fonts/Amiri-Regular.ttf"}]'></ed-editor>
//
// Attributes: `server`, `doc`, `who`, `zoom`, `placeholder` (words shown while the document is empty), `reading` (`auto`, or `true`: the document shown to
// be read on a small screen), `fonts` (JSON, as `mount` takes them), and one of
// `pass` (the pass itself) or `pass-url` (an address that answers a fresh pass as text, asked again
// whenever the connection comes back). Without `server` the document is one of the page alone.
//
// Properties, set before the element is put on the page or at any time before `ready`: `upload`
// (a function that keeps a picture's file and resolves with its address), `names` (a function
// from who someone is to the name shown over their caret), `words` (the words on a finger's menu:
// `{ copy, cut, paste, all }`), `snapshot` (for a document of the page alone: a saved version to
// show, in the seat the attribute `seat` names) and `askLink` (a function that, given the address a link leads to
// now, answers the one it should lead to, `''` for none, `null` for never mind — the
// application's own box in place of the browser's).
//
// Once the editor stands: `element.view`, `element.link`, `element.seat`, and the events `ready`
// (detail: `{ view, link, seat }`), `change` (what the view's `onChange` hands over), `field` (the
// field that was clicked), `people` (who is in the document), `state` (`live`, `away`, `refused`)
// and `failed` (the reason the editor could not be opened: a pass that was refused, a server that
// cannot be reached).

import { mount } from './mount.js';

class EdEditor extends HTMLElement {
    constructor() {
        super();
        this.view = null;
        this.link = null;
        this.seat = null;
        this.upload = null;
        this.names = null;
        this.words = null;
        this.askLink = null;
        this.snapshot = null;
        this.opening = null;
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
        this.view?.destroy();
        this.view = null;
        this.link = null;
        this.opening = null;
        this.replaceChildren();
    }

    tell(name, detail) {
        this.dispatchEvent(new CustomEvent(name, { detail }));
    }

    async open() {
        const host = this.ownerDocument.createElement('div');
        host.style.height = '100%';
        this.replaceChildren(host);
        const said = (name) => this.getAttribute(name) ?? undefined;
        const address = said('pass-url');
        const pass = address
            ? () => fetch(address, { credentials: 'same-origin' }).then((answer) => answer.text())
            : (said('pass') ?? '');
        try {
            const { view, link, seat } = await mount(host, {
                server: said('server'),
                doc: said('doc'),
                pass,
                who: said('who') ?? '',
                zoom: Number(said('zoom')) || 1,
                reading: said('reading') === 'auto' ? 'auto' : said('reading') === 'true' || said('reading') === '',
                fonts: JSON.parse(said('fonts') ?? '[]'),
                upload: this.upload ?? undefined,
                names: this.names ?? undefined,
                words: this.words ?? undefined,
                snapshot: this.snapshot ?? undefined,
                placeholder: said('placeholder') ?? undefined,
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
            if (this.askLink) {
                view.askLink = this.askLink;
            }
            view.onChange((change) => this.tell('change', change));
            view.onField = (field) => this.tell('field', field);
            view.onPeople = (people) => this.tell('people', people);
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
