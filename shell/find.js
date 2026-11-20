// Find and replace, ready to use: `finder(view)` gives the editor a small bar at the top of its
// pages that opens at the command key with F (with H, or with `open(true)`: with a line to
// replace by) and looks through all the text as it is typed in. The pages are drawn by the
// editor, so the browser's own search does not see their words: this one does.
//
//   const find = finder(view);
//   const find = finder(view, { lang: 'en', replace: false, words: { next: 'Next one' } });
//   find.open();          // or the user's Ctrl+F
//
// Enter goes to the next place, Shift+Enter to the one before, Escape closes. `replace: false`
// leaves replacing out (a page that is only read has none either way). `words` replaces any of
// the words shown, by name. The look is CSS variables: `--ed-find-back`, `--ed-find-ink`,
// `--ed-find-line`, `--ed-find-accent`, `--ed-find-shadow`, `--ed-find-font`.
//
// Answers `{ open(replace), close(), destroy(), element }`.

import { tip } from './tip.js';

export const WORDS = {
    ar: {
        find: 'ابحث في المستند',
        replace: 'استبدله بـ',
        next: 'النتيجة التالية',
        previous: 'النتيجة السابقة',
        one: 'استبدال',
        all: 'استبدال الكل',
        case: 'مطابقة حالة الأحرف',
        whole: 'كلمات كاملة فقط',
        close: 'إغلاق البحث',
        none: 'لا نتائج',
        of: 'من',
    },
    en: {
        find: 'Find in document',
        replace: 'Replace with',
        next: 'Next result',
        previous: 'Previous result',
        one: 'Replace',
        all: 'Replace all',
        case: 'Match case',
        whole: 'Whole words only',
        close: 'Close search',
        none: 'No results',
        of: 'of',
    },
};

const STYLE = `
.ed-find-holder { position: sticky; top: 0; left: 0; height: 0; z-index: 6; }
.ed-find { position: absolute; top: 8px; inset-inline-end: 12px; display: grid; gap: var(--ed-find-gap, 6px); padding: var(--ed-find-pad, 8px); border-radius: var(--ed-find-radius, 10px);
  background: var(--ed-find-back, #fff); color: var(--ed-find-ink, #212529); border: 1px solid var(--ed-find-line, #dee2e6);
  box-shadow: var(--ed-find-shadow, 0 4px 16px rgb(0 0 0 / 0.18)); font: var(--ed-find-font, 14px system-ui, sans-serif); }
.ed-find[hidden] { display: none; }
.ed-find-row { display: flex; align-items: center; gap: 4px; }
.ed-find input { width: var(--ed-find-field-width, 190px); height: var(--ed-find-item-height, auto); box-sizing: border-box; padding: 5px 8px; border: 1px solid var(--ed-find-line, #dee2e6); border-radius: var(--ed-find-item-radius, 6px);
  background: transparent; color: inherit; font: inherit; }
.ed-find input:focus { outline: 2px solid var(--ed-find-accent, #1c7ed6); outline-offset: -1px; }
.ed-find button { min-width: var(--ed-find-item-height, 28px); height: var(--ed-find-item-height, 28px); padding: 0 6px; border: 0; border-radius: var(--ed-find-item-radius, 6px); background: transparent;
  color: inherit; font: inherit; cursor: pointer; }
.ed-find button:hover:not(:disabled) { background: var(--ed-find-hover, rgb(0 0 0 / 0.07)); }
.ed-find button:disabled { opacity: 0.4; cursor: default; }
.ed-find button[aria-pressed='true'] { background: var(--ed-find-accent, #1c7ed6); color: var(--ed-find-accent-ink, #fff); }
.ed-find-count { min-width: 64px; text-align: center; font-variant-numeric: tabular-nums; opacity: 0.75; white-space: nowrap; }
`;

function styleOnce(doc) {
    if (!doc.getElementById('ed-find-style')) {
        const style = doc.createElement('style');
        style.id = 'ed-find-style';
        style.textContent = STYLE;
        doc.head.append(style);
    }
}

const MAC = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);

export function finder(view, { lang, words = {}, replace = true } = {}) {
    const doc = view.host.ownerDocument;
    styleOnce(doc);
    const spoken = (lang ?? view.host.closest('[lang]')?.lang ?? doc.documentElement.lang ?? 'ar').toLowerCase().startsWith('en') ? 'en' : 'ar';
    const say = { ...WORDS[spoken], ...words };
    const make = (tag, props = {}) => Object.assign(doc.createElement(tag), props);
    const button = (name, sign) => {
        const made = make('button', { type: 'button', textContent: sign });
        tip(view, made, say[name]);
        made.dataset.does = name;
        return made;
    };
    const holder = make('div', { className: 'ed-find-holder' });
    const bar = make('div', { className: 'ed-find', hidden: true });
    bar.setAttribute('role', 'search');
    bar.dir = spoken === 'ar' ? 'rtl' : 'ltr';
    const sought = make('input', { type: 'search', placeholder: say.find });
    sought.setAttribute('aria-label', say.find);
    const count = make('span', { className: 'ed-find-count' });
    count.setAttribute('aria-live', 'polite');
    const [previous, next, exact, whole, close] = [button('previous', '↑'), button('next', '↓'), button('case', 'Aa'), button('whole', '“ ”'), button('close', '✕')];
    const first = make('div', { className: 'ed-find-row' });
    first.append(sought, count, previous, next, exact, whole, close);
    const put = make('input', { type: 'text', placeholder: say.replace });
    put.setAttribute('aria-label', say.replace);
    const [one, all] = [button('one', say.one), button('all', say.all)];
    const second = make('div', { className: 'ed-find-row' });
    second.append(put, one, all);
    bar.append(first, second);
    holder.append(bar);
    view.host.prepend(holder);

    const state = { found: 0, at: -1, exact: false, whole: false, replacing: false, looking: 0 };

    const show = () => {
        const some = state.found > 0;
        count.textContent = !sought.value ? '' : some ? `${Math.max(state.at, 0) + 1} ${say.of} ${state.found}` : say.none;
        for (const control of [previous, next]) {
            control.disabled = !some;
        }
        const writes = replace && view.editable !== false;
        second.hidden = !state.replacing || !writes;
        for (const control of [one, all]) {
            control.disabled = !some;
        }
        exact.setAttribute('aria-pressed', String(state.exact));
        whole.setAttribute('aria-pressed', String(state.whole));
    };

    /** Look again; the place the user is at stays theirs where it is still there. */
    const look = () => {
        state.found = view.find(sought.value, { exactCase: state.exact, wholeWords: state.whole });
        state.at = state.found ? Math.min(Math.max(state.at, 0), state.found - 1) : -1;
        show();
    };

    /** Go to a place found and show which it is. */
    const go = (index) => {
        if (!state.found) {
            return;
        }
        state.at = ((index % state.found) + state.found) % state.found;
        view.pickFound(state.at);
        show();
    };

    const close_ = () => {
        if (bar.hidden) {
            return;
        }
        bar.hidden = true;
        view.find('');
        view.focus();
    };

    // A place found is shown below the bar, not under it.
    view.covered = () => (bar.hidden ? 0 : bar.getBoundingClientRect().height + 16);

    const open = (replacing = false) => {
        state.replacing = replacing && replace;
        bar.hidden = false;
        const picked = view.picked() ? view.engine.picked_text() : '';
        if (picked && !picked.includes('\n') && picked.length <= 200) {
            sought.value = picked;
        }
        state.at = -1;
        look();
        sought.focus();
        sought.select();
    };

    sought.addEventListener('input', () => {
        state.at = -1;
        look();
        // The first place is shown as the words are typed, and the typing goes on in the bar.
        if (state.found) {
            go(0);
        }
    });
    bar.addEventListener('keydown', (event) => {
        event.stopPropagation();
        if (event.key === 'Escape') {
            event.preventDefault();
            close_();
        } else if (event.key === 'Enter') {
            event.preventDefault();
            if (event.target === put) {
                one.click();
            } else {
                go(state.at + (event.shiftKey ? -1 : 1));
            }
        } else if (event.key === 'F3' || ((MAC ? event.metaKey : event.ctrlKey) && event.key.toLowerCase() === 'g')) {
            event.preventDefault();
            go(state.at + (event.shiftKey ? -1 : 1));
        } else if (event.key === 'Tab' && !event.shiftKey && event.target === sought && !second.hidden) {
            // From what is looked for straight to what it is replaced by.
            event.preventDefault();
            put.focus();
        } else if ((MAC ? event.metaKey : event.ctrlKey) && ['f', 'h'].includes(event.key.toLowerCase())) {
            event.preventDefault();
            open(event.key.toLowerCase() === 'h');
        }
    });
    // What is typed, pasted or cut in the bar is the bar's, not the document's.
    for (const kind of ['keyup', 'keypress', 'paste', 'copy', 'cut', 'pointerdown', 'mousedown', 'contextmenu']) {
        bar.addEventListener(kind, (event) => event.stopPropagation());
    }
    // A button of the bar does not take the keyboard from the line that is written in: Enter
    // and Escape go on working after a click, in every browser.
    bar.addEventListener('mousedown', (event) => {
        if (event.target.closest('button')) {
            event.preventDefault();
            if (!bar.contains(doc.activeElement)) {
                sought.focus();
            }
        }
    });
    bar.addEventListener('click', (event) => {
        const does = event.target.closest('button')?.dataset.does;
        if (does === 'next' || does === 'previous') {
            go(state.at + (does === 'next' ? 1 : -1));
        } else if (does === 'case' || does === 'whole') {
            state[does === 'case' ? 'exact' : 'whole'] = !state[does === 'case' ? 'exact' : 'whole'];
            state.at = -1;
            look();
        } else if (does === 'close') {
            close_();
        } else if (does === 'one' && state.found) {
            view.replaceFound(put.value, Math.max(state.at, 0));
            look();
            // On from the words just written — which may hold what is looked for themselves —
            // to the next place after them; past the last, round to the first.
            const onward = view.engine.found_onward();
            go(onward < state.found ? onward : 0);
        } else if (does === 'all' && state.found) {
            view.replaceFound(put.value);
            state.at = -1;
            look();
        }
    });
    // The text changed under an open bar: what was found may be more or fewer now.
    const stop = view.onChange((change) => {
        if (bar.hidden || !sought.value || !change?.docChanged || state.looking) {
            return;
        }
        state.looking = requestAnimationFrame(() => {
            state.looking = 0;
            if (!bar.hidden) {
                look();
            }
        });
    });
    view.onFind = open;
    // With the bar open, F3 and the command key with G go on from the pages too.
    view.onFindNext = (back) => {
        if (bar.hidden || !state.found) {
            return false;
        }
        go(state.at + (back ? -1 : 1));
        return true;
    };

    return {
        element: bar,
        open,
        close: close_,
        destroy() {
            cancelAnimationFrame(state.looking);
            stop?.();
            if (view.onFind === open) {
                view.onFind = null;
                view.onFindNext = null;
            }
            view.find('');
            holder.remove();
        },
    };
}
