// What a button of the shell is, shown beside it while the mouse rests on it or the keys reach it:
// a small box of its words and, where it has one, its keys. The look is CSS variables
// (`--ed-tip-back`, `--ed-tip-ink`, `--ed-tip-line`, `--ed-tip-radius`, `--ed-tip-shadow`,
// `--ed-tip-font`, `--ed-tip-keys`). `view.tooltips` chooses who shows it: unset, this box;
// `false`, the browser's own (`title`); a function, the application: it is called with the
// element, its words and its keys while it is to be shown, and with the element and `null` when
// it is to go.

const MAC = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);

/** Keys said as `Mod+Shift+B` written as this machine says them. */
export function keysOf(said) {
    if (!said) {
        return '';
    }
    return MAC
        ? said.replace(/Mod\+/g, '⌘').replace(/Shift\+/g, '⇧').replace(/Alt\+/g, '⌥')
        : said.replace(/Mod\+/g, 'Ctrl+');
}

const STYLE = `
.ed-tip{position:fixed;z-index:2147483000;pointer-events:none;max-width:260px;padding:4px 8px;box-sizing:border-box;
background:var(--ed-tip-back,#1f2329);color:var(--ed-tip-ink,#fff);border:1px solid var(--ed-tip-line,transparent);
border-radius:var(--ed-tip-radius,6px);box-shadow:var(--ed-tip-shadow,0 2px 8px rgb(0 0 0 / .2));
font:var(--ed-tip-font,12px/1.4 system-ui,sans-serif);white-space:normal}
.ed-tip kbd{margin-inline-start:8px;font:inherit;opacity:.7;color:var(--ed-tip-keys,inherit)}
`;

const shown = new WeakMap();

function homeOf(element) {
    const root = element.getRootNode();
    return root instanceof ShadowRoot ? root : element.ownerDocument.body;
}

function styled(home) {
    const holder = home instanceof ShadowRoot ? home : home.ownerDocument.head;
    if (!holder.querySelector('style[data-ed-tip]')) {
        const style = home.ownerDocument.createElement('style');
        style.dataset.edTip = '';
        style.textContent = STYLE;
        holder.append(style);
    }
}

function hide(element, view) {
    const box = shown.get(element);
    if (box) {
        box.remove();
        shown.delete(element);
    }
    if (typeof view.tooltips === 'function' && element.dataset.tipShown) {
        delete element.dataset.tipShown;
        view.tooltips(element, null);
    }
}

function show(element, view) {
    const text = element.dataset.tip;
    const keys = element.dataset.tipKeys ?? '';
    if (!text || !element.isConnected) {
        return;
    }
    if (typeof view.tooltips === 'function') {
        element.dataset.tipShown = '1';
        view.tooltips(element, text, keys);
        return;
    }
    hide(element, view);
    const home = homeOf(element);
    styled(home);
    const box = element.ownerDocument.createElement('div');
    box.className = 'ed-tip';
    box.setAttribute('role', 'tooltip');
    box.dir = element.closest('[dir]')?.dir || 'auto';
    box.textContent = text;
    if (keys) {
        const said = element.ownerDocument.createElement('kbd');
        said.textContent = keys;
        box.append(said);
    }
    home.append(box);
    shown.set(element, box);
    // An element taken off the page takes its tip with it.
    const watch = setInterval(() => {
        if (!element.isConnected || shown.get(element) !== box) {
            clearInterval(watch);
            hide(element, view);
        }
    }, 250);
    // Under the element, or over it where the window has no room under it; inside the window.
    const at = element.getBoundingClientRect();
    const win = element.ownerDocument.defaultView;
    const [wide, tall] = [box.offsetWidth, box.offsetHeight];
    const top = at.bottom + 6 + tall <= win.innerHeight ? at.bottom + 6 : at.top - 6 - tall;
    const left = Math.min(Math.max(at.left + at.width / 2 - wide / 2, 4), Math.max(win.innerWidth - wide - 4, 4));
    box.style.top = `${Math.max(top, 4)}px`;
    box.style.left = `${left}px`;
}

/** Give an element its words and keys as a tip: shown by the editor, the browser or the application, as `view.tooltips` says. */
export function tip(view, element, text, keys = '') {
    const said = keysOf(keys);
    element.setAttribute('aria-label', text);
    if (view.tooltips === false) {
        element.title = said ? `${text} (${said})` : text;
        return;
    }
    element.removeAttribute('title');
    element.dataset.tip = text;
    if (said) {
        element.dataset.tipKeys = said;
    } else {
        delete element.dataset.tipKeys;
    }
    if (element.dataset.tipped) {
        return;
    }
    element.dataset.tipped = '1';
    let waiting = 0;
    const away = () => {
        clearTimeout(waiting);
        hide(element, view);
    };
    element.addEventListener('pointerenter', (event) => {
        if (event.pointerType === 'mouse') {
            clearTimeout(waiting);
            waiting = setTimeout(() => show(element, view), 450);
        }
    });
    element.addEventListener('focus', () => element.matches(':focus-visible') && show(element, view));
    for (const name of ['pointerleave', 'pointerdown', 'blur', 'click']) {
        element.addEventListener(name, away);
    }
}
