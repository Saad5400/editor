// A ruler over the pages, ready to use: `ruler(view, host)` puts a strip into `host` — an
// element of yours above the editor — that shows the sheet's width in centimetres, its two side
// margins, and where the caret's block starts and ends its lines. The margins' edges are drawn
// to make the margins wider or narrower (for everyone: they are the document's); the three
// markers are drawn to set the block's indents: the lower one at the side lines start at for
// all its lines, the upper one for its first line only, the one at the other side for where
// its lines end. A press on the strip inside the text's room puts a stop for the tab key there;
// a stop is drawn along to move it, and drawn off the strip to take it away.
//
//   const strip = ruler(view, document.querySelector('#over-the-editor'));
//   const strip = ruler(view, host, { lang: 'en', unit: 'in' });
//
// `unit`: `cm` (the default) or `in`. `words` replaces any of the words shown, by name. The
// look is CSS variables: `--ed-ruler-back`, `--ed-ruler-ink`, `--ed-ruler-margin`,
// `--ed-ruler-accent`, `--ed-ruler-font`.
//
// Answers `{ element, refresh(), destroy() }`.

const AU = 64;

export const WORDS = {
    ar: {
        ruler: 'المسطرة',
        'margin-start': 'هامش بداية السطر: اسحب لتغييره',
        'margin-end': 'هامش نهاية السطر: اسحب لتغييره',
        'indent-start': 'إزاحة الفقرة: اسحب لتغييرها',
        'first-line': 'إزاحة السطر الأول: اسحب لتغييرها',
        'indent-end': 'إزاحة نهاية الفقرة: اسحب لتغييرها',
        tab: 'علامة جدولة: اسحبها لنقلها، أو خارج المسطرة لحذفها',
    },
    en: {
        ruler: 'Ruler',
        'margin-start': 'Margin where lines start: drag to change it',
        'margin-end': 'Margin where lines end: drag to change it',
        'indent-start': 'Paragraph indent: drag to change it',
        'first-line': 'First line indent: drag to change it',
        'indent-end': 'Indent where lines end: drag to change it',
        tab: 'Tab stop: drag to move it, or off the ruler to remove it',
    },
};

const STYLE = `
.ed-ruler { position: relative; height: 22px; overflow: hidden; background: var(--ed-ruler-margin, #dfe3e8); user-select: none; touch-action: none;
  color: var(--ed-ruler-ink, #495057); font: var(--ed-ruler-font, 9px system-ui, sans-serif); }
.ed-ruler-strip { position: absolute; top: 0; height: 100%; }
.ed-ruler-strip canvas { position: absolute; inset: 0; width: 100%; height: 100%; }
.ed-ruler-edge { position: absolute; top: 0; width: 9px; height: 100%; margin-left: -4px; cursor: col-resize; }
.ed-ruler-mark { position: absolute; width: 11px; height: 9px; margin-left: -5px; cursor: ew-resize; }
.ed-ruler-mark::before { content: ''; position: absolute; left: 0; border: 5.5px solid transparent; }
.ed-ruler-mark[data-at='indent-start'], .ed-ruler-mark[data-at='indent-end'] { bottom: 0; }
.ed-ruler-mark[data-at='indent-start']::before, .ed-ruler-mark[data-at='indent-end']::before { bottom: 0; border-top: 0; border-bottom: 8px solid var(--ed-ruler-accent, #1c7ed6); }
.ed-ruler-mark[data-at='first-line'] { top: 0; }
.ed-ruler-mark[data-at='first-line']::before { top: 0; border-bottom: 0; border-top: 8px solid var(--ed-ruler-accent, #1c7ed6); }
.ed-ruler-tab { position: absolute; bottom: 2px; width: 9px; height: 8px; margin-left: -4px; cursor: ew-resize;
  border-bottom: 2px solid var(--ed-ruler-ink, #495057); }
.ed-ruler-tab::before { content: ''; position: absolute; left: 3px; bottom: 0; height: 100%; border-left: 2px solid var(--ed-ruler-ink, #495057); }
.ed-ruler-guide { position: absolute; top: 0; width: 1px; height: 100%; background: var(--ed-ruler-accent, #1c7ed6); pointer-events: none; }
`;

/** No margin is drawn narrower than this, and the text keeps at least this much room, in points. */
const LEAST = 18;
const ROOM = 72;

export function ruler(view, host, { lang, unit = 'cm', words = {} } = {}) {
    const doc = host.ownerDocument;
    if (!doc.getElementById('ed-ruler-style')) {
        doc.head.append(Object.assign(doc.createElement('style'), { id: 'ed-ruler-style', textContent: STYLE }));
    }
    const spoken = (lang ?? host.closest('[lang]')?.lang ?? doc.documentElement.lang ?? 'ar').toLowerCase().startsWith('en') ? 'en' : 'ar';
    const say = { ...WORDS[spoken], ...words };
    const make = (tag, props = {}) => Object.assign(doc.createElement(tag), props);
    const element = make('div', { className: 'ed-ruler' });
    element.setAttribute('role', 'group');
    element.setAttribute('aria-label', say.ruler);
    const strip = make('div', { className: 'ed-ruler-strip' });
    const canvas = make('canvas');
    strip.append(canvas);
    const handles = {};
    for (const [at, kind] of [['margin-start', 'edge'], ['margin-end', 'edge'], ['indent-start', 'mark'], ['first-line', 'mark'], ['indent-end', 'mark']]) {
        const handle = make('div', { className: `ed-ruler-${kind}`, title: say[at] });
        handle.dataset.at = at;
        handle.setAttribute('aria-label', say[at]);
        handles[at] = handle;
        strip.append(handle);
    }
    element.append(strip);
    host.append(element);

    /** What is shown now: the sheet, the caret's block's indents, and how many pixels a 1/64 point is. */
    const now = () => {
        const sheet = view.sheetNow();
        const { attrs } = view.look();
        const length = (name) => (typeof attrs[name] === 'number' ? attrs[name] : 0);
        // The stops of the tab key, as the block says them: how far, what the text does there, dots or none.
        const tabs = String(attrs.tabs ?? '').split(';').filter(Boolean).map((stop) => {
            const [at, kind = 's', dots] = stop.split(':');
            return { at: Number(at), kind, dots: dots === 'd' };
        });
        return { sheet, k: view.scale / AU, start: length('indent-start'), first: length('first-line'), end: length('indent-end'), tabs: tabs.filter((stop) => Number.isFinite(stop.at)) };
    };
    /** The stops as the command takes them, in order, eight at most. */
    const written = (tabs) => {
        const kept = [...tabs].sort((a, b) => a.at - b.at).slice(0, 8);
        return kept.map((stop) => `${stop.at}:${stop.kind}${stop.dots ? ':d' : ''}`).join(';');
    };
    /** How many pixels from the strip's left a place stands that is `far` from the edge lines start at. */
    const across = ({ sheet, k }, far) => (sheet.rtl ? sheet.width - far : far) * k;

    const refresh = () => {
        const state = now();
        const { sheet, k } = state;
        const [pages, own] = [view.pages.getBoundingClientRect(), element.getBoundingClientRect()];
        const wide = sheet.width * k;
        // Over the caret's page, which may be narrower than the widest and stand in its middle.
        const page = view.state.caret?.page ?? 0;
        Object.assign(strip.style, { left: `${pages.left - own.left + (view.leftOf?.(page) ?? 0)}px`, width: `${wide}px` });
        const ratio = doc.defaultView.devicePixelRatio || 1;
        canvas.width = Math.round(wide * ratio);
        canvas.height = Math.round(22 * ratio);
        const paint = canvas.getContext('2d');
        paint.setTransform(ratio, 0, 0, ratio, 0, 0);
        const look = doc.defaultView.getComputedStyle(element);
        // The room for text is light; the margins keep the strip's own colour.
        const [from, to] = [across(state, sheet.start), across(state, sheet.width - sheet.end)].sort((a, b) => a - b);
        paint.fillStyle = look.getPropertyValue('--ed-ruler-back').trim() || '#fff';
        paint.fillRect(from, 3, to - from, 16);
        // A tick every eighth of an inch or every quarter of a centimetre, counted from where the
        // text starts, with a number at each whole one.
        const [whole, parts] = unit === 'in' ? [72 * AU, 8] : [(72 / 2.54) * AU, 4];
        paint.fillStyle = look.color;
        paint.font = look.font;
        paint.textAlign = 'center';
        paint.textBaseline = 'middle';
        const text = sheet.width - sheet.start - sheet.end;
        for (let n = -Math.floor((sheet.start / whole) * parts); n * (whole / parts) <= text + sheet.end; n += 1) {
            const x = Math.round(across(state, sheet.start + n * (whole / parts))) + 0.5;
            if (n % parts === 0 && n !== 0) {
                paint.fillText(String(Math.abs(n / parts)), x, 11);
            } else if (n !== 0) {
                const tall = n % (parts / 2) === 0 ? 6 : 3;
                paint.fillRect(x - 0.5, 11 - tall / 2, 1, tall);
            }
        }
        const place = (at, far) => {
            handles[at].style.left = `${across(state, far)}px`;
        };
        place('margin-start', sheet.start);
        place('margin-end', sheet.width - sheet.end);
        place('indent-start', sheet.start + state.start);
        place('first-line', sheet.start + state.start + state.first);
        place('indent-end', sheet.width - sheet.end - state.end);
        const writes = view.editable !== false;
        for (const handle of Object.values(handles)) {
            handle.style.display = writes ? '' : 'none';
        }
        // The stops of the tab key, each a small mark at its place.
        for (const old of strip.querySelectorAll('.ed-ruler-tab')) {
            old.remove();
        }
        state.tabs.forEach((stop, index) => {
            const mark = make('div', { className: 'ed-ruler-tab', title: say.tab });
            mark.dataset.tab = String(index);
            mark.style.left = `${across(state, sheet.start + stop.at)}px`;
            mark.style.display = writes ? '' : 'none';
            strip.append(mark);
        });
    };

    // A handle is drawn along the strip; a line shows where it would stand; let go, the command is run.
    let held = null;
    strip.addEventListener('pointerdown', (event) => {
        if (view.editable === false) {
            return;
        }
        const state = now();
        let at = event.target.dataset?.at;
        let tab = event.target.dataset?.tab;
        if (!at && tab === undefined) {
            // A press on the strip itself, inside the text's room: a new stop for the tab key there.
            const { sheet } = state;
            const place = far(event, state) - sheet.start;
            if (place <= 0 || place >= sheet.width - sheet.start - sheet.end || state.tabs.length >= 8) {
                return;
            }
            state.tabs.push({ at: place, kind: 's', dots: false });
            tab = String(state.tabs.length - 1);
        }
        event.preventDefault();
        at ??= 'tab';
        held = { at, tab: tab === undefined ? null : Number(tab), state, guide: make('div', { className: 'ed-ruler-guide' }) };
        strip.append(held.guide);
        held.guide.style.left = `${event.clientX - strip.getBoundingClientRect().left}px`;
        strip.setPointerCapture(event.pointerId);
    });
    /** How far from the edge lines start at the pointer is, in 1/64 point, to a whole point. */
    const far = (event, { sheet, k }) => {
        const x = (event.clientX - strip.getBoundingClientRect().left) / k;
        return Math.round((sheet.rtl ? sheet.width - x : x) / AU) * AU;
    };
    /** What the handle would be set to there: the command, its argument, and where the line stands. */
    const aimed = (event) => {
        const { at, state } = held;
        const { sheet } = state;
        const within = (value, least, most) => Math.min(Math.max(value, least), Math.max(most, least));
        const text = sheet.width - sheet.start - sheet.end;
        const at_far = far(event, state);
        if (at === 'tab') {
            // Drawn well off the strip, the stop is taken away; along it, it goes where it is let go.
            const box = strip.getBoundingClientRect();
            const off = event.clientY < box.top - 24 || event.clientY > box.bottom + 24;
            const value = within(at_far - sheet.start, AU, text - AU);
            const tabs = state.tabs.map((stop, index) => (index === held.tab ? { ...stop, at: value } : stop)).filter((_, index) => !(off && index === held.tab));
            return { run: ['set-tabs', tabs.length ? { value: written(tabs) } : {}], line: sheet.start + value };
        }
        if (at === 'margin-start') {
            const value = within(at_far, LEAST * AU, sheet.width - sheet.end - ROOM * AU);
            return { run: sheet.section ? ['set-section', { from: sheet.section, until: view.sectionAfter?.(sheet.section) ?? null, 'margin-start': value }] : ['set-page', { 'margin-start': value }], line: value };
        }
        if (at === 'margin-end') {
            const value = within(sheet.width - at_far, LEAST * AU, sheet.width - sheet.start - ROOM * AU);
            return { run: sheet.section ? ['set-section', { from: sheet.section, until: view.sectionAfter?.(sheet.section) ?? null, 'margin-end': value }] : ['set-page', { 'margin-end': value }], line: sheet.width - value };
        }
        if (at === 'indent-end') {
            const value = within(sheet.width - sheet.end - at_far, 0, text - state.start - ROOM * AU);
            return { run: ['set-indent', { 'indent-end': value || null }], line: sheet.width - sheet.end - value };
        }
        if (at === 'first-line') {
            const value = within(at_far - sheet.start - state.start, 0, text - state.start - state.end - ROOM * AU);
            return { run: ['set-indent', { 'first-line': value || null }], line: sheet.start + state.start + value };
        }
        const value = within(at_far - sheet.start, 0, text - state.end - ROOM * AU);
        return { run: ['set-indent', { 'indent-start': value || null }], line: sheet.start + value };
    };
    strip.addEventListener('pointermove', (event) => {
        if (held) {
            held.guide.style.left = `${across(held.state, aimed(event).line)}px`;
        }
    });
    const let_go = (event, done) => {
        if (!held) {
            return;
        }
        const { run } = aimed(event);
        held.guide.remove();
        held = null;
        if (done) {
            view.run(...run);
        }
        view.focus();
        refresh();
    };
    strip.addEventListener('pointerup', (event) => let_go(event, true));
    strip.addEventListener('pointercancel', (event) => let_go(event, false));

    // Shown again when the document, the caret, the size of the pages or the window changes.
    let waiting = 0;
    const later = () => {
        if (!waiting) {
            waiting = requestAnimationFrame(() => {
                waiting = 0;
                refresh();
            });
        }
    };
    const stop = view.onChange(later);
    view.host.addEventListener('scroll', later);
    const watch = new ResizeObserver(later);
    watch.observe(view.host);
    watch.observe(view.pages);
    refresh();

    return {
        element,
        refresh,
        destroy() {
            cancelAnimationFrame(waiting);
            stop();
            view.host.removeEventListener('scroll', later);
            watch.disconnect();
            element.remove();
        },
    };
}
