// @ts-check
import { MOTION } from './wire.js';

export const MAC = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);

/**
 * Respect Latin layouts such as AZERTY. Arabic and other non-Latin layouts
 * can produce multiple characters for one key, e.g. لا on KeyB.
 * @param {KeyboardEvent} event
 */
export function shortcutKey(event) {
    if (/[^\x00-\x7f]/.test(event.key) && /^Key[A-Z]$/.test(event.code)) {
        return event.code.slice(3).toLowerCase();
    }
    return event.key.toLowerCase();
}

/**
 * @param {import('./keyboard-view').KeyboardView} view
 * @param {KeyboardEvent} event
 */
export function keyRequest(view, event) {
    const request = view.request();
    const extend = event.shiftKey;
    const word = MAC ? event.altKey : event.ctrlKey;
    const command = MAC ? event.metaKey : event.ctrlKey;
    /** @param {number} motion */
    const move = (motion) => request.press(motion, extend);
    switch (event.key) {
        case 'ArrowLeft':
            return move(MAC && event.metaKey ? MOTION.lineStart : word ? MOTION.wordLeft : MOTION.left);
        case 'ArrowRight':
            return move(MAC && event.metaKey ? MOTION.lineEnd : word ? MOTION.wordRight : MOTION.right);
        case 'ArrowUp':
            // With Alt and Shift the caret's block itself moves up a place, as in Word.
            if (event.altKey && event.shiftKey) {
                return request.run('move-block-up');
            }
            // With the word key the caret goes by blocks, as in Word.
            return move(MAC && event.metaKey ? MOTION.docStart : word ? MOTION.blockUp : MOTION.up);
        case 'ArrowDown':
            if (event.altKey && event.shiftKey) {
                return request.run('move-block-down');
            }
            return move(MAC && event.metaKey ? MOTION.docEnd : word ? MOTION.blockDown : MOTION.down);
        case 'PageUp':
        case 'PageDown':
            // A window's height up or down, as far as the pages go; the caret keeps its place
            // in the window.
            return view.paged(event.key === 'PageDown' ? 1 : -1, extend, request) ?? move(event.key === 'PageDown' ? MOTION.pageDown : MOTION.pageUp);
        case 'Home':
            return move(command ? MOTION.docStart : MOTION.lineStart);
        case 'End':
            return move(command ? MOTION.docEnd : MOTION.lineEnd);
        case 'Backspace':
            // Where nothing is written — the pages of a contract that is a PDF — the erase keys
            // still take away the field that is picked.
            // With the word key held, a whole word goes.
            return view.without.includes('editing') || view.floatClicked() ? view.eraseField(request) : request.run('delete-backward', word ? { word: true } : {});
        case 'Delete':
            return view.without.includes('editing') || view.floatClicked() ? view.eraseField(request) : request.run('delete-forward', word ? { word: true } : {});
        case 'Tab':
            // A tab in the text, a level in a list, the next cell in a table: the plugins decide.
            // Right after Escape the key is the page's own again: it leaves the editor.
            // A field picked whole stays: a tab does not write over it.
            if (!event.ctrlKey && !event.metaKey && !event.altKey && !view.leaving && view.fieldPicked()) {
                return request;
            }
            return event.ctrlKey || event.metaKey || event.altKey || view.leaving ? null : request.run(event.shiftKey ? 'back-tab' : 'tab');
        case 'Enter':
            return request.run(event.shiftKey ? 'insert-line-break' : 'split-block');
        default:
    }
    // The command key with Alt and a digit: a title of that level, or with nought a paragraph —
    // by the key's place on the keyboard, whatever Alt makes of its letter.
    const digit = /^Digit([0-6])$/.exec(event.code ?? '');
    if (command && event.altKey && !event.shiftKey && digit) {
        return request.run('set-heading', digit[1] === '0' ? {} : { level: Number(digit[1]) });
    }
    // The command key with shift: a list of numbers (7) or of dots (8), a quote (B), and where
    // the lines stand.
    if (command && event.shiftKey && !event.altKey) {
        const made = {
            Digit7: ['toggle-list', { kind: 'decimal' }],
            Digit8: ['toggle-list', { kind: 'bullet' }],
            KeyB: ['toggle-quote', {}],
            KeyS: ['toggle-strike', {}],
            KeyL: ['set-align', { value: 'start' }],
            KeyE: ['set-align', { value: 'center' }],
            KeyR: ['set-align', { value: 'end' }],
            KeyJ: ['set-align', { value: 'justify' }],
        }[event.code];
        if (made) {
            return request.run(made[0], made[1]);
        }
    }
    if (!command || event.altKey) {
        return null;
    }
    switch (shortcutKey(event)) {
        case 'a':
            return request.press(MOTION.docStart, false).press(MOTION.docEnd, true);
        case 'b':
            return request.run('toggle-bold');
        case 'i':
            return request.run('toggle-italic');
        case 'u':
            return request.run('toggle-underline');
        case 'e':
            return event.shiftKey || event.altKey ? null : request.run('toggle-code');
        // Small above the line, small below it; pressed again where it is so already, on the line.
        case '.':
        case ',': {
            const way = event.key === '.' ? 'super' : 'sub';
            return request.run('set-raise', view.look().props.raise === way ? {} : { value: way });
        }
        case 'z':
            return event.shiftKey ? request.redo() : request.undo();
        case 'y':
            return request.redo();
        default:
            return null;
    }
}
