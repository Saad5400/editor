import assert from 'node:assert/strict';
import { test } from 'node:test';
import { EditorView } from '../../shell/editor.js';
import { DOC_CHANGED, FOLDS_CHANGED, PAGES_COMPLETE, Request } from '../../shell/wire.js';

function ready(flags, complete = true) {
    const view = Object.create(EditorView.prototype);
    const fields = [];
    const events = [];
    const response = new Uint32Array([0x52444445, 2, flags, 1, 38080, 53888, 0xffffffff, 0, 0, 0, 0, 1, 0]);
    Object.assign(view, {
        state: { pages: 1, complete }, known: fields, sheet: {},
        engine: { dispatch: () => new Uint8Array(response.buffer) },
        onSheets() {}, size() {}, draw() {}, later() {}, awaited: [],
        listeners: [(change) => events.push(change)],
    });
    return { view, fields, events };
}

test('an acknowledged edit keeps the settled layout queries and still notifies listeners', () => {
    const { view, fields, events } = ready(PAGES_COMPLETE);
    view.receive([]);
    assert.equal(view.known, fields);
    assert.equal(events.length, 1);
    assert.equal(events[0].docChanged, false);
});

test('remote changes, folds, partial layouts and local requests still invalidate geometry', () => {
    for (const [flags, complete] of [[DOC_CHANGED | PAGES_COMPLETE, true], [FOLDS_CHANGED | PAGES_COMPLETE, true],
        [PAGES_COMPLETE, false], [0, true]]) {
        const { view } = ready(flags, complete);
        view.receive([]);
        assert.equal(view.known, null);
    }
    const { view } = ready(PAGES_COMPLETE);
    view.send(new Request().layout(1));
    assert.equal(view.known, null);
});

test('drawing fields share a compact query until a real change invalidates it', () => {
    const { view } = ready(DOC_CHANGED | PAGES_COMPLETE);
    const queries = [];
    view.known = null;
    view.ask = (name, args) => {
        queries.push([name, args]);
        return [{ id: 'buyer' }];
    };
    const positions = view.fieldPositions();
    assert.equal(view.fieldPositions(), positions);
    assert.deepEqual(queries, [['fields', { geometry: true, revision: true }]]);
    view.receive([]);
    assert.notEqual(view.fieldPositions(), positions);
    assert.equal(queries.length, 2);
});

test('a local edit can take over settled pages before drawing without losing the original change', () => {
    const { view, events } = ready(DOC_CHANGED);
    view.state.pages = 60;
    let sent = 0;
    view.engine.dispatch = () => {
        const first = ++sent === 1;
        const flags = first ? DOC_CHANGED : PAGES_COMPLETE;
        return new Uint8Array(new Uint32Array([0x52444445, 2, flags, first ? 1 : 60, 38080, 53888,
            0xffffffff, 0, 0, 0, 0, 1, first ? 2 : 0]).buffer);
    };
    const result = view.send(new Request().run('split-block'));
    assert.equal(result.pages, 60);
    assert.ok(result.complete && result.docChanged && result.results[0].changed);
    assert.equal(sent, 2);
    assert.equal(events.length, 1);
});
