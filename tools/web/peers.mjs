// `peers.js` among pages that try to speak, write or open a path as another (ADR 0082): an
// application and its channel faked in memory, the host's sequencer faked, no browser. Run with
// `node tools/web/peers.mjs`; it exits other than 0 when a page is taken in.

import assert from 'node:assert/strict';

globalThis.document = { visibilityState: 'visible', addEventListener() {}, removeEventListener() {} };
globalThis.matchMedia = () => ({ matches: false });
globalThis.RTCPeerConnection = class {
    constructor() {
        this.iceGatheringState = 'complete';
        this.localDescription = { toJSON: () => ({ type: 'answer', sdp: 'v=0' }) };
    }
    createDataChannel() {
        return { readyState: 'connecting' };
    }
    async setRemoteDescription() {}
    async setLocalDescription() {}
    async createAnswer() {
        return { type: 'answer', sdp: 'v=0' };
    }
    async createOffer() {
        return { type: 'offer', sdp: 'v=0' };
    }
    addEventListener() {}
    close() {}
};

const { peers } = await import('../../shell/peers.js');

const b64 = (bytes) => Buffer.from(bytes).toString('base64');
const encoder = new TextEncoder();
const later = () => new Promise((done) => setTimeout(done, 60));
const varint = (value) => {
    const out = [];
    let left = BigInt(value);
    do {
        const low = Number(left & 0x7fn);
        left >>= 7n;
        out.push(left > 0n ? low | 0x80 : low);
    } while (left > 0n);
    return out;
};
/** A transaction as the engine writes it: its writer, its number, and no operations. */
const txnBytes = (actor, id) => Uint8Array.from([1, ...varint(actor), ...varint(id), 0, 0]);
const named = (kind, bytes) => Uint8Array.from([...encoder.encode(`ed-${kind}\n`), ...bytes]);
const SIGNING = { name: 'ECDSA', hash: 'SHA-256' };

// The application: actors, their public keys and seats; the term, its host and its writers' key.
const termKey = b64(crypto.getRandomValues(new Uint8Array(32)));
const app = { actors: new Map(), term: 1, host: null, saves: [] };
const application = (seat) => ({
    async join(body) {
        const actor = String(1_000_000 + app.actors.size);
        app.actors.set(actor, { key: body.key, seat });
        return {
            actor,
            seat,
            term: app.term,
            host: app.host,
            key: seat === 'editor' ? termKey : null,
            saved: { seq: 0, acked: {} },
            snapshot: '',
        };
    },
    async keys(actors) {
        return Object.fromEntries(actors.map((actor) => [actor, app.actors.get(actor)?.key ?? null]));
    },
    async lease() {
        return {
            granted: false,
            term: app.term,
            host: app.host,
            lapsed: false,
            key: seat === 'editor' ? termKey : null,
            seat,
            saved: { seq: 0, acked: {} },
        };
    },
    async saved() {
        return this.lease();
    },
    async save(body) {
        app.saves.push(body);
        return { saved: { term: app.term, seq: 0, acked: {} }, term: app.term };
    },
});

// The channel: what one page whispers, every other page hears.
const listeners = [];
const channel = () => {
    const mine = new Map();
    listeners.push(mine);
    return {
        whisper: (event, data) => {
            const copy = JSON.stringify(data);
            for (const other of listeners) {
                if (other !== mine) {
                    setTimeout(() => other.get(event)?.(JSON.parse(copy)), 0);
                }
            }
        },
        listenForWhisper: (event, heard) => mine.set(event, heard),
        leave: () => {},
    };
};
const whisper = channel().whisper;

const page = async (seat) =>
    (await peers({ application: application(seat), channel: channel(), writers: 'editor' })).link;

// An attacker with a key of its own, as the application knows it.
const attacker = async (seat) => {
    const keys = await crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, false, ['sign', 'verify']);
    const said = await application(seat).join({
        key: b64(new Uint8Array(await crypto.subtle.exportKey('spki', keys.publicKey))),
    });
    const sign = async (kind, bytes) =>
        b64(new Uint8Array(await crypto.subtle.sign(SIGNING, keys.privateKey, named(kind, bytes))));
    const mac = async (frame) => {
        const key = await crypto.subtle.importKey(
            'raw',
            Buffer.from(termKey, 'base64'),
            { name: 'HMAC', hash: 'SHA-256' },
            false,
            ['sign'],
        );
        const words = encoder.encode(JSON.stringify([frame.t, frame.k, frame.f, frame.o, frame.d]));
        return b64(new Uint8Array(await crypto.subtle.sign('HMAC', key, words)).subarray(0, 16));
    };
    /** A frame as `from` would send it, signed with this attacker's own key and, for a writer, the term's MAC. */
    const frame = async (from, to, kind, data) => {
        const made = { t: String(app.term), k: kind, f: from, o: to, d: data };
        made.s = await sign('frame', encoder.encode(JSON.stringify([made.t, made.k, made.f, made.o, made.d])));
        if (seat === 'editor') {
            made.m = await mac(made);
        }
        return JSON.stringify(made);
    };
    return { actor: said.actor, sign, frame };
};
const relay = (text) => whisper('client-ed', { i: Math.random().toString(36), n: 0, of: 1, c: text });

const host = await page('editor');
const writer = await page('editor');
const follower = await page('editor');
const reader = await page('reader');
const forger = await attacker('editor');
const peeker = await attacker('reader');

// The host holds the lease, with a sequencer that only records what it is given.
const submitted = [];
let seq = 0;
host.sequencer = {
    seq: () => BigInt(seq),
    submit(txn) {
        submitted.push(Buffer.from(txn).toString('hex'));
        seq += 1;
        return Uint8Array.from([1, ...varint(seq), ...txn.slice(1)]);
    },
    unsaved: () => new Uint8Array(),
    saved() {},
    state_hash: () => '0',
    log_since: () => Uint8Array.from([1, 0, 0, 0]),
    acked: () => '',
};
host.until = Date.now() + 3_600_000;
app.host = String(host.actor);
for (const one of [writer, follower, reader]) {
    one.host = host.actor;
}

// 1. A writer's own transactions, signed by its page, are ordered.
const ownTxn = txnBytes(writer.actor, 1);
await writer.say(host.actor, 'txns', { txns: [b64(ownTxn)], sigs: [await writer.sign('txn', ownTxn)] });
await later();
await host.inbox;
assert.equal(submitted.length, 1, 'a writer’s own signed transaction is ordered');

// 2. A writer cannot pass off a transaction as another writer's, nor speak as another page.
const theirs = txnBytes(writer.actor, 2);
relay(
    await forger.frame(forger.actor, String(host.actor), 'txns', {
        txns: [b64(theirs)],
        sigs: [await forger.sign('txn', theirs)],
    }),
);
relay(
    await forger.frame(String(writer.actor), String(host.actor), 'txns', {
        txns: [b64(theirs)],
        sigs: [await forger.sign('txn', theirs)],
    }),
);
const unsigned = txnBytes(forger.actor, 1);
relay(await forger.frame(forger.actor, String(host.actor), 'txns', { txns: [b64(unsigned)], sigs: ['AAAA'] }));
await later();
await host.inbox;
assert.equal(submitted.length, 1, 'no page writes as another page, nor without its own signature');

// 3. The host's save carries each transaction as its writer signed it, for the application to check.
host.sequencer.unsaved = () => {
    const length = ownTxn.length;
    const out = new Uint8Array(12 + Math.ceil(length / 4) * 4);
    new DataView(out.buffer).setUint32(8, length, true);
    out.set(ownTxn, 12);
    return out;
};
await host.save();
const keyOfWriter = await crypto.subtle.importKey(
    'spki',
    Buffer.from(app.actors.get(String(writer.actor)).key, 'base64'),
    { name: 'ECDSA', namedCurve: 'P-256' },
    false,
    ['verify'],
);
const sent = app.saves.at(-1);
assert.equal(sent.txns[0], b64(ownTxn));
assert.ok(
    await crypto.subtle.verify(SIGNING, keyOfWriter, Buffer.from(sent.sigs[0], 'base64'), named('txn', ownTxn)),
    'the save carries the writer’s own signature',
);

// 4. A writer holding the term's key cannot pose as the host to the other pages.
follower.pending.length = 0;
relay(await forger.frame(String(host.actor), '*', 'commits', [{ c: b64(txnBytes(1, 1)), t: null, s: null }]));
await later();
await follower.inbox;
assert.equal(follower.pending.length, 0, 'a frame posing as the host is not taken');
await host.say('*', 'commits', []);
await later();
await follower.inbox;
assert.equal(follower.pending.length, 1, 'the host’s own frame is taken');

// 5. Nobody opens or closes the direct path of another page: an offer, an answer or a goodbye in its name is dropped.
const path = { peer: { close: () => (path.closed = true) }, n: 'a', channel: null, actor: String(writer.actor) };
host.pipes.set(String(writer.actor), path);
const offer = { f: String(writer.actor), o: String(host.actor), n: 'b', sdp: { type: 'offer', sdp: 'v=0' } };
offer.s = await peeker.sign('signal', encoder.encode(JSON.stringify([offer.f, offer.o, offer.n, offer.sdp])));
whisper('client-ed-signal', offer);
whisper('client-ed-signal', { ...offer, n: 'c', s: undefined });
relay(await peeker.frame(String(writer.actor), String(host.actor), 'bye', {}));
await later();
await host.inbox;
assert.equal(host.pipes.get(String(writer.actor)), path, 'the path is still the writer’s own');
assert.ok(!path.closed, 'no path was closed');

// The writer's own offer does open its path, once: the same offer sent again is not taken.
const genuine = { f: String(writer.actor), o: String(host.actor), n: 'd', sdp: { type: 'offer', sdp: 'v=0' } };
genuine.s = await writer.sign('signal', encoder.encode(JSON.stringify([genuine.f, genuine.o, genuine.n, genuine.sdp])));
whisper('client-ed-signal', genuine);
await later();
assert.equal(host.pipes.get(String(writer.actor)).n, 'd', 'the writer’s own offer opens its path');
const opened = host.pipes.get(String(writer.actor));
whisper('client-ed-signal', genuine);
await later();
assert.equal(host.pipes.get(String(writer.actor)), opened, 'an offer sent again is not taken again');

for (const one of [host, writer, follower, reader]) {
    one.sequencer = null;
    one.close();
}
console.log('peers: no page speaks, writes or opens a path as another');
process.exit(0);
