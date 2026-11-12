// Cutting a picture to a part of itself: `crop(host, bitmap, words)` lays the picture over the
// window with a frame the user draws in by its corners or moves whole, and resolves with the
// part that was kept — `{ file, share: { x, y, width, height } }`, a PNG file and the share of
// the picture it is, each between nought and one — or `null` where the user gave up or kept all.

const STYLE = `
.ed-crop { position: fixed; inset: 0; z-index: 1000; display: grid; place-items: center; background: rgb(0 0 0 / 0.6); }
.ed-crop-box { display: grid; gap: 10px; justify-items: center; }
.ed-crop-stage { position: relative; line-height: 0; touch-action: none; user-select: none; }
.ed-crop-stage canvas { display: block; }
.ed-crop-frame { position: absolute; box-sizing: border-box; border: 1px solid #fff; box-shadow: 0 0 0 9999px rgb(0 0 0 / 0.55); cursor: move; }
.ed-crop-corner { position: absolute; width: 16px; height: 16px; margin: -8px; background: #fff; border: 1px solid #1c7ed6; border-radius: 50%; }
.ed-crop-corner[data-at='nw'] { left: 0; top: 0; cursor: nwse-resize; }
.ed-crop-corner[data-at='ne'] { right: 0; top: 0; cursor: nesw-resize; }
.ed-crop-corner[data-at='sw'] { left: 0; bottom: 0; cursor: nesw-resize; }
.ed-crop-corner[data-at='se'] { right: 0; bottom: 0; cursor: nwse-resize; }
.ed-crop-row { display: flex; gap: 8px; }
.ed-crop-row button { padding: 6px 16px; border: 0; border-radius: 6px; background: #fff; color: #212529; font: 14px system-ui, sans-serif; cursor: pointer; }
.ed-crop-row button[data-does='take'] { background: #1c7ed6; color: #fff; }
`;

/** No part kept is smaller than this many of the screen's dots a side. */
const LEAST = 16;

export function crop(host, bitmap, words = {}) {
    const doc = host.ownerDocument;
    if (!doc.getElementById('ed-crop-style')) {
        const style = Object.assign(doc.createElement('style'), { id: 'ed-crop-style', textContent: STYLE });
        doc.head.append(style);
    }
    const make = (tag, props = {}) => Object.assign(doc.createElement(tag), props);
    // Over the whole window, as large as fits it with room round it; a small picture is shown
    // larger, so that its frame can be taken hold of.
    const window_ = doc.defaultView;
    const [room_wide, room_tall] = [window_.innerWidth * 0.8, window_.innerHeight * 0.7];
    const fit = Math.min(Math.max(1, 240 / Math.max(bitmap.width, bitmap.height)), room_wide / bitmap.width, room_tall / bitmap.height);
    const [wide, tall] = [Math.max(LEAST, Math.round(bitmap.width * fit)), Math.max(LEAST, Math.round(bitmap.height * fit))];
    const over = make('div', { className: 'ed-crop', tabIndex: -1 });
    const stage = make('div', { className: 'ed-crop-stage' });
    const canvas = make('canvas', { width: wide, height: tall });
    canvas.getContext('2d').drawImage(bitmap, 0, 0, wide, tall);
    const frame = make('div', { className: 'ed-crop-frame' });
    for (const at of ['nw', 'ne', 'sw', 'se']) {
        const corner = make('div', { className: 'ed-crop-corner' });
        corner.dataset.at = at;
        frame.append(corner);
    }
    stage.append(canvas, frame);
    const take = make('button', { type: 'button', textContent: words.ok ?? 'OK' });
    take.dataset.does = 'take';
    const leave = make('button', { type: 'button', textContent: words.cancel ?? 'Cancel' });
    leave.dataset.does = 'leave';
    const row = make('div', { className: 'ed-crop-row' });
    row.append(take, leave);
    const box = make('div', { className: 'ed-crop-box' });
    box.append(stage, row);
    over.append(box);

    const kept = { x: 0, y: 0, width: wide, height: tall };
    const place = () => {
        Object.assign(frame.style, { left: `${kept.x}px`, top: `${kept.y}px`, width: `${kept.width}px`, height: `${kept.height}px` });
    };
    place();
    let held = null;
    stage.addEventListener('pointerdown', (event) => {
        const at = event.target.dataset?.at ?? (event.target === frame ? 'move' : null);
        if (!at) {
            return;
        }
        event.preventDefault();
        held = { at, from: [event.clientX, event.clientY], was: { ...kept } };
        stage.setPointerCapture(event.pointerId);
    });
    stage.addEventListener('pointermove', (event) => {
        if (!held) {
            return;
        }
        const [across, down] = [event.clientX - held.from[0], event.clientY - held.from[1]];
        const { was, at } = held;
        const within = (value, least, most) => Math.min(Math.max(value, least), most);
        if (at === 'move') {
            kept.x = within(was.x + across, 0, wide - was.width);
            kept.y = within(was.y + down, 0, tall - was.height);
        } else {
            // The corner goes with the hand; the one across from it stays.
            const [right, bottom] = [was.x + was.width, was.y + was.height];
            if (at.includes('w')) {
                kept.x = within(was.x + across, 0, right - LEAST);
                kept.width = right - kept.x;
            } else {
                kept.width = within(was.width + across, LEAST, wide - was.x);
            }
            if (at.includes('n')) {
                kept.y = within(was.y + down, 0, bottom - LEAST);
                kept.height = bottom - kept.y;
            } else {
                kept.height = within(was.height + down, LEAST, tall - was.y);
            }
        }
        place();
    });
    const let_go = () => {
        held = null;
    };
    stage.addEventListener('pointerup', let_go);
    stage.addEventListener('pointercancel', let_go);
    // What happens over the picture is the picture's: no caret, no menu, no key for the pages.
    for (const kind of ['pointerdown', 'mousedown', 'contextmenu', 'keyup', 'keypress', 'wheel']) {
        over.addEventListener(kind, (event) => event.stopPropagation());
    }
    host.append(over);
    over.focus({ preventScroll: true });

    return new Promise((answer) => {
        const done = (found) => {
            over.remove();
            answer(found);
        };
        const cut = () => {
            if (kept.width >= wide && kept.height >= tall) {
                done(null);
                return;
            }
            // The part is cut from the picture as it is, not as it is shown here.
            const share = { x: kept.x / wide, y: kept.y / tall, width: kept.width / wide, height: kept.height / tall };
            const part = make('canvas', {
                width: Math.max(1, Math.round(bitmap.width * share.width)),
                height: Math.max(1, Math.round(bitmap.height * share.height)),
            });
            const from = [Math.round(bitmap.width * share.x), Math.round(bitmap.height * share.y)];
            part.getContext('2d').drawImage(bitmap, from[0], from[1], part.width, part.height, 0, 0, part.width, part.height);
            part.toBlob((blob) => done(blob ? { file: new File([blob], 'cut.png', { type: 'image/png' }), share } : null), 'image/png');
        };
        take.addEventListener('click', cut);
        leave.addEventListener('click', () => done(null));
        over.addEventListener('keydown', (event) => {
            event.stopPropagation();
            if (event.key === 'Escape') {
                event.preventDefault();
                done(null);
            } else if (event.key === 'Enter' && event.target.tagName !== 'BUTTON') {
                // On a button Enter presses that button, whichever it is.
                event.preventDefault();
                cut();
            }
        });
    });
}
