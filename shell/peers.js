// Writing together with no editor's server (ADR 0082): the pages talk to each other, directly where
// they can (a WebRTC data channel) and through the application's channel where they cannot. One
// page at a time orders everyone's changes — the host, holding a lease the application granted for
// a term — and only it saves, through the application, which replays the save with the seats it
// knows. Any writer's page takes the lease when it is free or lapsed: writing is never locked.
//
// `peers(options)` resolves as `join` of `sync.js` does — `{ actor, counter, seq, snapshot, seat,
// link }` — and `mount` takes it as `options.peers`. What the application supplies:
//
//   application.join(body)      → { actor, seat, term, host, key, saved: { seq, acked }, snapshot } for body
//                                 { key }: the public half of this page's own key, which the application keeps
//                                 as the actor's and hands to any page that asks
//   application.keys(actors)    → { [actor]: public key | null }: what each page said at `join`
//   application.lease(body, o)  → { granted, term, host, key, ttl, saved, snapshot, repair_next, seats }
//                                 for body { actor, term, carry?, release? }; `o.keepalive` for a page going away
//   application.save(body, o)   → { saved: { term, seq, acked }, term } or { conflict } for body
//                                 { actor, term, seq, txns, sigs, hash } — or { actor, rebase: true, txns, sigs }
//                                 from a writer no host answers
//   application.saved(o)        → { term, host, lapsed, key, seat, saved, snapshot (with o.snapshot) }
//   channel                     → a presence channel of Laravel Echo, or one shaped as it: `whisper`,
//                                 `listenForWhisper`, `leave`
//   Host, ready                 → the program's sequencer class, and the promise that it is loaded
//   writers                     → the name of the writers' seat, as the program's seats name it
//   ice                         → the ICE servers of the direct path (`[]`: only what needs none)
//
// Numbers of actors, terms and commits travel as decimal words, documents in base64. `key` is the term's
// writers' key in base64, given to writers only: every frame between pages carries a MAC of it, so a reader, or
// a writer whose term is over, cannot write as a writer through any page. Each page also holds a key of its
// own (ECDSA P-256, made here, never leaving it): it signs every frame, every offer and answer of the direct
// path, and every transaction its writer makes, so no page can speak or write as another, and the application
// replays only transactions their own writers signed.
// The application tells the link what its own channel says: `link.told('lease', { term, host })`
// and `link.told('saved', { term, seq, acked })`. The link says `link.onState('live' | 'away')`
// and `link.onSaved({ unsaved })`; `link.saveNow()` resolves once all written here is saved.

const RELAY = 'client-ed';
const SIGNAL = 'client-ed-signal';
/** A whisper carries at most 8 KB: a longer frame is cut into parts. */
const PART = 6000;
const RENEW_EVERY = 5000;
const SAVE_AFTER = 1200;
const LOOK_EVERY = 2000;
const QUIET = 7000;
const DIRECT_WAIT = 10000;
const DIRECT_RETRY = 30000;
const ALONE_AFTER = 12000;
const COLOURS = [0xe03131ff, 0x1c7ed6ff, 0x2f9e44ff, 0xe8590cff, 0x9c36b5ff, 0x0c8599ff];
const encoder = new TextEncoder();

const b64 = (bytes) => {
    let text = '';
    for (let at = 0; at < bytes.length; at += 0x8000) {
        text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
    }
    return btoa(text);
};
const unb64 = (text) => Uint8Array.from(atob(text), (sign) => sign.charCodeAt(0));

/** Runs of bytes as the engine hands them over: each its length (a word) and its bytes, to a whole word. */
function runs(bytes, skip = 0) {
    const out = [];
    const data = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    for (let at = skip; at + 4 <= bytes.length; ) {
        const length = data.getUint32(at, true);
        out.push(bytes.slice(at + 4, at + 4 + length));
        at += 4 + Math.ceil(length / 4) * 4;
    }
    return out;
}

/** The first numbers of a transaction or a commit as the program writes them: a version, then varints. */
function numbers(bytes, count) {
    const out = [];
    let at = 1;
    for (let n = 0; n < count; n += 1) {
        let value = 0n;
        for (let shift = 0n; at < bytes.length; shift += 7n) {
            const byte = bytes[at];
            at += 1;
            value |= BigInt(byte & 0x7f) << shift;
            if ((byte & 0x80) === 0) {
                break;
            }
        }
        out.push(value);
    }
    return out;
}
/** A transaction's writer, number and how many operations it holds. */
const txnOf = (bytes) => {
    const [actor, id, , ops] = numbers(bytes, 4);
    return { actor, id, ops: Number(ops) };
};
const commitOf = (bytes) => {
    const [seq, actor, txn] = numbers(bytes, 3);
    return { seq, actor, txn };
};
/** `actor:number` pairs between commas, as the sequencer takes and tells them. */
const pairs = (said) => Object.entries(said ?? {}).map(([actor, value]) => `${actor}:${value}`).join(',');

async function keyOf(text) {
    return text ? crypto.subtle.importKey('raw', unb64(text), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']) : null;
}

/** What a frame says, as its MAC and its page's signature cover it. */
const wordsOf = (frame) => encoder.encode(JSON.stringify([frame.t, frame.k, frame.f, frame.o, frame.d]));

async function signed(key, frame) {
    return b64(new Uint8Array(await crypto.subtle.sign('HMAC', key, wordsOf(frame))).subarray(0, 16));
}

const PAGE_KEY = { name: 'ECDSA', namedCurve: 'P-256' };
const SIGNING = { name: 'ECDSA', hash: 'SHA-256' };
/** What a page's own key signs, named by its kind so a signature of one kind is never taken for another. */
function toSign(kind, bytes) {
    const named = encoder.encode(`ed-${kind}\n`);
    const out = new Uint8Array(named.length + bytes.length);
    out.set(named);
    out.set(bytes, named.length);
    return out;
}
const actorWord = /^[0-9]{1,20}$/;

/** The description once its addresses are gathered, so one whisper carries them all. */
async function gathered(peer) {
    if (peer.iceGatheringState !== 'complete') {
        await new Promise((done) => {
            const late = setTimeout(done, 2000);
            peer.addEventListener('icegatheringstatechange', () => {
                if (peer.iceGatheringState === 'complete') {
                    clearTimeout(late);
                    done();
                }
            });
        });
    }
    return peer.localDescription.toJSON();
}

/** Enter a document written together with no server; see the top of this file. */
export async function peers(options) {
    const { application, channel, writers = 'writer' } = options;
    const own = await crypto.subtle.generateKey(PAGE_KEY, false, ['sign', 'verify']);
    const spki = new Uint8Array(await crypto.subtle.exportKey('spki', own.publicKey));
    const joined = await application.join({ key: b64(spki) });
    const me = BigInt(joined.actor);
    const mine = String(me);
    const link = {
        actor: me,
        seat: joined.seat,
        term: BigInt(joined.term ?? 0),
        host: joined.host == null ? null : BigInt(joined.host),
        key: await keyOf(joined.key),
        saved: { seq: BigInt(joined.saved?.seq ?? 0), acked: joined.saved?.acked ?? {} },
        view: null,
        engine: null,
        /** The sequencer, while this page holds the lease; and when the lease runs out by this page's clock. */
        sequencer: null,
        until: 0,
        /** While hosting, each transaction not saved yet as its writer signed it (`t`, `s`), by `actor:number`. */
        signedBy: new Map(),
        /** What this page wrote that the application has not said it saved, by transaction number: `{ t, s }`. */
        own: new Map(),
        /** Commits of this term since the last save, as the host sent them, each with its signed transaction: what a new host carries. */
        held: [],
        /** The other pages' public keys, by actor, as the application keeps them. */
        keys: new Map(),
        /** The offers and answers of the direct path already taken: one sent again is not. */
        signals: new Set(),
        /** Frames from other pages and this page's own writing, each taken in the order it came. */
        inbox: Promise.resolve(),
        outbox: Promise.resolve(),
        live: false,
        closed: false,
        heard: Date.now(),
        awaySince: null,
        saving: null,
        saveTimer: null,
        early: [],
        pending: [],
        pipes: new Map(),
        parts: new Map(),
        timers: [],
        onState: () => {},
        onSeat: () => {},
        onSaved: () => {},
        nameOf: (who) => who,
        get writes() {
            return this.key !== null;
        },
        get hosting() {
            return this.sequencer !== null && Date.now() < this.until;
        },
        state(live) {
            if (live) {
                this.awaySince = null;
            } else {
                this.awaySince ??= Date.now();
            }
            if (live !== this.live) {
                this.live = live;
                this.onState(live ? 'live' : 'away');
            }
        },
        reseat(seat) {
            if (seat && seat !== this.seat) {
                this.seat = seat;
                this.engine?.reseat(seat);
                this.onSeat(seat);
            }
        },
        mineAcked(acked) {
            return BigInt(acked?.[mine] ?? 0);
        },

        // ---- what pages sign ----

        async sign(kind, bytes) {
            return b64(new Uint8Array(await crypto.subtle.sign(SIGNING, own.privateKey, toSign(kind, bytes))));
        },
        /** The public key the application keeps for a page, asked once and again while asking fails; none for a number it gave nobody. */
        pageKey(actor) {
            if (!this.keys.has(actor)) {
                if (this.keys.size > 2000) {
                    this.keys.clear();
                }
                const asked = (async () => {
                    for (let tries = 1; tries <= 5; tries += 1) {
                        try {
                            const said = await application.keys([actor]);
                            return said?.[actor]
                                ? await crypto.subtle.importKey('spki', unb64(said[actor]), PAGE_KEY, false, ['verify'])
                                : null;
                        } catch {
                            await new Promise((done) => setTimeout(done, 1000 * tries));
                        }
                    }
                    this.keys.delete(actor);
                    return null;
                })();
                this.keys.set(actor, asked);
            }
            return this.keys.get(actor);
        },
        /** Whether `sig` is the signature of the page `actor` over `bytes` of this kind. */
        async verify(actor, kind, bytes, sig) {
            if (typeof sig !== 'string' || !actorWord.test(String(actor))) {
                return false;
            }
            const key = String(actor) === mine ? own.publicKey : await this.pageKey(String(actor));
            try {
                return key !== null && (await crypto.subtle.verify(SIGNING, key, unb64(sig), toSign(kind, bytes)));
            } catch {
                return false;
            }
        },

        // ---- frames between pages ----

        /** Send a frame to one page or, with `'*'`, to all, signed by this page; a writer's frames carry the term's MAC too. */
        async say(to, kind, data) {
            const frame = { t: String(this.term), k: kind, f: mine, o: String(to), d: data };
            frame.s = await this.sign('frame', wordsOf(frame));
            if (this.key) {
                frame.m = await signed(this.key, frame);
            }
            const text = JSON.stringify(frame);
            const all = to === '*' ? [...this.pipes.values()] : [this.pipes.get(String(to))].filter(Boolean);
            const direct = all.filter((pipe) => pipe.channel?.readyState === 'open');
            for (const pipe of direct) {
                pipe.channel.send(text);
            }
            // Everyone not reached directly hears it once through the application's channel.
            if (to === '*' ? direct.length < this.pipes.size || this.pipes.size === 0 : direct.length === 0) {
                const id = Math.random().toString(36).slice(2);
                const of = Math.ceil(text.length / PART) || 1;
                for (let n = 0; n < of; n += 1) {
                    channel.whisper(RELAY, { i: id, n, of, c: text.slice(n * PART, (n + 1) * PART) });
                }
            }
        },
        /** One part of a whispered frame; the frame once all its parts are here. */
        part(part) {
            if (part.of === 1) {
                return part.c;
            }
            const now = Date.now();
            for (const [id, old] of this.parts) {
                if (now - old.at > 10000) {
                    this.parts.delete(id);
                }
            }
            const got = this.parts.get(part.i) ?? { at: now, c: new Array(part.of) };
            got.c[part.n] = part.c;
            this.parts.set(part.i, got);
            if (got.c.some((one) => one === undefined)) {
                return null;
            }
            this.parts.delete(part.i);
            return got.c.join('');
        },
        /** A frame from another page, by either path, taken after those that came before it. */
        hear(text, pipe = null) {
            this.inbox = this.inbox.then(() => this.hearNow(text, pipe)).catch(() => {});
            return this.inbox;
        },
        /** One of another term, for another page, not signed by the page it names, or on another page's direct path, is dropped. */
        async hearNow(text, pipe) {
            let frame;
            try {
                frame = JSON.parse(text);
            } catch {
                return;
            }
            if (!frame || (frame.o !== '*' && frame.o !== mine) || frame.f === mine || !actorWord.test(frame.f ?? '')) {
                return;
            }
            if (!actorWord.test(frame.t ?? '') || BigInt(frame.t) !== this.term || (pipe && pipe.actor !== frame.f)) {
                return;
            }
            if (!(await this.verify(frame.f, 'frame', wordsOf(frame), frame.s))) {
                return;
            }
            const writer = this.key !== null && typeof frame.m === 'string' && frame.m === (await signed(this.key, frame));
            if (this.hosting) {
                await this.asHost(frame, writer);
            } else if (this.host !== null && frame.f === String(this.host) && (writer || this.key === null)) {
                // Only the host's own page signs as the host; a writer also checks the term's MAC.
                this.heard = Date.now();
                this.asFollower(frame);
            }
        },

        // ---- as the host ----

        async asHost(frame, writer) {
            const from = BigInt(frame.f);
            if (!this.pipes.has(frame.f)) {
                this.pipes.set(frame.f, { channel: null, actor: frame.f });
            }
            if (frame.k === 'hello') {
                const log = this.sequencer.log_since(BigInt(frame.d.have ?? 0));
                const kept = new DataView(log.buffer, log.byteOffset, log.byteLength).getUint32(0, true) === 1;
                await this.say(from, 'welcome', { commits: kept ? this.entries(runs(log, 4)) : null });
            } else if (frame.k === 'txns' && writer) {
                // A writer sends its own transactions only, each signed by its page.
                const sigs = frame.d.sigs ?? [];
                const made = [];
                for (const [n, text] of (frame.d.txns ?? []).entries()) {
                    const txn = unb64(text);
                    if (txnOf(txn).actor === from && (await this.verify(frame.f, 'txn', txn, sigs[n]))) {
                        made.push(...this.sequence(txn, sigs[n]));
                    }
                }
                await this.spread(made);
            } else if (frame.k === 'save' && writer) {
                void this.save();
            } else if (frame.k === 'caret') {
                await this.say('*', 'caret', { a: frame.f, w: frame.d.w, at: frame.d.at });
                this.other(from, frame.d.w, unb64(frame.d.at));
            } else if (frame.k === 'bye') {
                this.pipes.get(frame.f)?.peer?.close();
                this.pipes.delete(frame.f);
                this.other(from, '', new Uint8Array());
            }
        },
        /** Commit one transaction its writer signed: the new commit, or nothing. */
        sequence(txn, sig) {
            const before = this.sequencer.seq();
            const commit = this.sequencer.submit(txn);
            if (commit.length === 0 || commitOf(commit).seq <= before) {
                return [];
            }
            const { actor, id } = txnOf(txn);
            this.signedBy.set(`${actor}:${id}`, { t: txn, s: sig });
            clearTimeout(this.saveTimer);
            this.saveTimer = setTimeout(() => void this.save(), SAVE_AFTER);
            return [commit];
        },
        /** Commits as they travel: each with the transaction it was made of, as its writer signed it. */
        entries(commits) {
            return commits.map((commit) => {
                const { actor, txn } = commitOf(commit);
                const signed = this.signedBy.get(`${actor}:${txn}`);
                return { c: b64(commit), t: signed ? b64(signed.t) : null, s: signed?.s ?? null };
            });
        },
        /** Apply what was committed here, and send it to everyone. */
        async spread(made) {
            if (made.length === 0) {
                return;
            }
            this.view?.receive(made);
            await this.say('*', 'commits', this.entries(made));
        },
        /** The transactions of the commits not saved yet, in order. */
        unsaved() {
            const bytes = this.sequencer.unsaved();
            const data = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
            const out = [];
            for (let at = 0; at + 12 <= bytes.length; ) {
                const length = data.getUint32(at + 8, true);
                out.push(bytes.slice(at + 12, at + 12 + length));
                at += 12 + Math.ceil(length / 4) * 4;
            }
            return out;
        },
        /** Save what was committed since the last save, one save at a time. */
        save(keepalive = false) {
            if (!this.sequencer || (this.saving && !keepalive)) {
                return this.saving ?? Promise.resolve();
            }
            const sequencer = this.sequencer;
            // Each transaction leaves as its writer signed it, for the application to check whose it is.
            const txns = this.unsaved().map((txn) => {
                const { actor, id } = txnOf(txn);
                return this.signedBy.get(`${actor}:${id}`) ?? { t: txn, s: null };
            });
            if (txns.length === 0) {
                return Promise.resolve();
            }
            const body = {
                actor: mine,
                term: String(this.term),
                seq: String(sequencer.seq()),
                txns: txns.map(({ t }) => b64(t)),
                sigs: txns.map(({ s }) => s),
                hash: sequencer.state_hash(),
            };
            this.saving = (async () => {
                try {
                    const answer = await application.save(body, { keepalive });
                    if (answer?.saved) {
                        sequencer.saved(BigInt(answer.saved.seq));
                        this.told('saved', answer.saved);
                    }
                    if (answer?.conflict || (answer?.term && BigInt(answer.term) !== this.term)) {
                        this.lost();
                    }
                } catch {
                    clearTimeout(this.saveTimer);
                    this.saveTimer = setTimeout(() => void this.save(), SAVE_AFTER * 4);
                } finally {
                    this.saving = null;
                }
            })();
            return this.saving;
        },
        /** Host a term just granted: go on from the saved document, carrying what this page holds. */
        become(answer) {
            this.inbox = this.inbox.then(() => this.becomeNow(answer)).catch(() => {});
            return this.inbox;
        },
        async becomeNow(answer) {
            await options.ready;
            const from = BigInt(answer.saved.seq);
            const carry = this.held.filter(({ seq }) => seq > from);
            const seats = Object.entries(answer.seats ?? {})
                .filter(([, seat]) => seat !== writers)
                .map(([actor, seat]) => `${actor}:${seat ?? '-'}`)
                .join(',');
            const snapshot = answer.snapshot ? unb64(answer.snapshot) : this.engine.snapshot();
            this.sequencer?.free?.();
            this.sequencer = new options.Host(
                snapshot,
                from,
                BigInt(answer.term),
                BigInt(answer.repair_next ?? 1),
                pairs(answer.saved.acked),
                writers,
                seats,
            );
            this.term = BigInt(answer.term);
            this.host = me;
            this.key = await keyOf(answer.key);
            this.saved = { seq: from, acked: answer.saved.acked ?? {} };
            this.signedBy.clear();
            this.held = [];
            // What the last host ordered is ordered again, as its writers signed it; nothing else is.
            for (const { t, s } of carry) {
                const txn = t ? unb64(t) : null;
                if (txn && (await this.verify(String(txnOf(txn).actor), 'txn', txn, s))) {
                    this.sequence(txn, s);
                }
            }
            for (const { t, s } of this.own.values()) {
                this.sequence(t, s);
            }
            this.until = Date.now() + Number(answer.ttl ?? 15000) - 3000;
            const acked = Object.fromEntries(
                this.sequencer.acked().split(',').filter(Boolean).map((pair) => pair.split(':')),
            );
            this.view?.startAgain(this.sequencer.snapshot(), this.sequencer.seq(), this.mineAcked(acked));
            if (this.engine) {
                const left = [];
                for (const txn of runs(this.engine.unconfirmed())) {
                    left.push(await this.keep(txn));
                }
                await this.spread(left.flatMap(({ t, s }) => this.sequence(t, s)));
            }
            await this.say('*', 'commits', this.entries(runs(this.sequencer.log_since(from), 4)));
            this.state(true);
        },
        /** The lease is over: this page follows whoever holds the next one. */
        lost() {
            if (this.sequencer) {
                this.sequencer.free?.();
                this.sequencer = null;
                this.signedBy.clear();
                this.until = 0;
                this.host = null;
                void this.follow();
            }
        },

        // ---- as a follower ----

        asFollower(frame) {
            if (frame.k === 'welcome') {
                if (frame.d.commits === null) {
                    void this.reload();
                    return;
                }
                this.take(frame.d.commits);
                this.state(true);
                void this.flush(true);
            } else if (frame.k === 'commits') {
                this.take(frame.d);
            } else if (frame.k === 'caret' && frame.d.a !== mine) {
                this.other(BigInt(frame.d.a), frame.d.w, unb64(frame.d.at));
            } else if (frame.k === 'beat') {
                this.state(true);
            }
        },
        /** Commits from the host in order: those this page has are passed over, a gap asks again. */
        take(entries) {
            if (!this.view) {
                this.pending.push(entries);
                return;
            }
            const fresh = [];
            let next = this.engine.seq() + 1n;
            for (const entry of entries) {
                const bytes = unb64(entry.c);
                const { seq } = commitOf(bytes);
                if (seq < next) {
                    continue;
                }
                if (seq > next) {
                    void this.hello();
                    break;
                }
                fresh.push(bytes);
                this.held.push({ seq, c: bytes, t: entry.t, s: entry.s });
                next += 1n;
            }
            if (fresh.length > 0 && this.view.receive(fresh)?.results?.[0]?.refused) {
                void this.reload();
            }
        },
        /** Start again from what the application saved, then ask the host for what came after. */
        async reload() {
            const said = await application.saved({ snapshot: true }).catch(() => null);
            if (!said?.snapshot || !this.view) {
                return;
            }
            await this.learn(said);
            this.saved = { seq: BigInt(said.saved.seq), acked: said.saved.acked ?? {} };
            this.held = [];
            this.view.startAgain(unb64(said.snapshot), this.saved.seq, this.mineAcked(this.saved.acked));
            this.forget();
            if (this.hosting) {
                return;
            }
            this.connect();
            await this.hello();
        },
        async hello() {
            if (this.host !== null && this.host !== me) {
                await this.say(this.host, 'hello', { have: String(this.engine?.seq() ?? this.saved.seq) });
            }
        },
        /** Send the host what this page wrote; with `all`, again everything not saved yet. One send at a time, in order. */
        flush(all = false) {
            this.outbox = this.outbox.then(() => this.flushNow(all)).catch(() => {});
            return this.outbox;
        },
        async flushNow(all) {
            if (!this.engine) {
                return;
            }
            const fresh = [];
            for (const txn of runs(all ? this.engine.unconfirmed() : this.engine.take_outbox())) {
                fresh.push(await this.keep(txn));
            }
            if (this.hosting) {
                await this.spread(fresh.flatMap(({ t, s }) => this.sequence(t, s)));
            } else {
                const sending = all ? [...this.own.values()] : fresh;
                if (sending.length > 0 && this.host !== null && this.writes) {
                    await this.say(this.host, 'txns', {
                        txns: sending.map(({ t }) => b64(t)),
                        sigs: sending.map(({ s }) => s),
                    });
                }
            }
            this.onSaved({ unsaved: this.own.size });
        },
        /** A transaction written here, signed by this page, and kept until the application says it saved it. */
        async keep(txn) {
            const { id } = txnOf(txn);
            const had = this.own.get(String(id));
            if (had) {
                return had;
            }
            const signed = { t: txn, s: await this.sign('txn', txn) };
            if (this.mineAcked(this.saved.acked) < id) {
                this.own.set(String(id), signed);
            }
            return signed;
        },
        /** Let go of what the application said it saved. */
        forget() {
            const acked = this.mineAcked(this.saved.acked);
            for (const id of [...this.own.keys()]) {
                if (BigInt(id) <= acked) {
                    this.own.delete(id);
                }
            }
            this.onSaved({ unsaved: this.own.size });
        },
        /** Find the host: ask the application, take the lease where it is free, and say hello. */
        async follow() {
            if (this.closed || this.hosting) {
                return;
            }
            const said = await application.saved().catch(() => null);
            if (!said) {
                this.state(false);
                return;
            }
            const moved = await this.learn(said);
            if (this.writes && (said.host == null || said.lapsed)) {
                await this.ask();
            } else if (moved) {
                await this.reload();
            } else {
                this.connect();
                await this.hello();
            }
        },
        /** What the application says of the lease; whether the term moved on. */
        async learn(said) {
            const term = BigInt(said.term ?? 0);
            const moved = term > this.term;
            if (moved) {
                this.term = term;
                this.held = [];
            }
            if (term >= this.term) {
                this.host = said.host == null ? null : BigInt(said.host);
                if ('key' in said) {
                    this.key = await keyOf(said.key);
                }
            }
            this.reseat(said.seat);
            // What the application says it saved counts as if its channel had said it.
            if (said.saved) {
                this.told('saved', said.saved);
            }
            return moved;
        },
        /** Ask for the lease: granted, this page hosts, else it follows the holder. */
        async ask() {
            const carry = [...new Set(this.held.map(({ c }) => String(commitOf(c).actor)))];
            const answer = await application.lease({ actor: mine, term: String(this.term), carry }).catch(() => null);
            if (!answer) {
                this.state(false);
            } else if (answer.granted) {
                await this.become(answer);
            } else if (await this.learn(answer)) {
                await this.reload();
            } else {
                this.connect();
                await this.hello();
            }
        },
        /** Keep the lease while it is held; lost once the application refuses it. */
        async renew() {
            const answer = await application.lease({ actor: mine, term: String(this.term) }).catch(() => null);
            // A lease being taken up has its carried commits ordered first: it is not renewed meanwhile.
            if (!answer || !this.sequencer || this.until === 0) {
                return;
            }
            if (!answer.granted || BigInt(answer.term) !== this.term) {
                this.lost();
                return;
            }
            const lapsed = !this.live;
            this.until = Date.now() + Number(answer.ttl ?? 15000) - 3000;
            this.state(true);
            // What was written here while the lease had run out is ordered now.
            if (lapsed) {
                await this.flush(true);
            }
        },

        // ---- the direct path ----

        connect() {
            if (this.host === null || this.host === me || !globalThis.RTCPeerConnection) {
                return;
            }
            const id = String(this.host);
            const had = this.pipes.get(id);
            if (had?.channel?.readyState === 'open' || (had && Date.now() < had.retry)) {
                return;
            }
            had?.peer?.close();
            const peer = new RTCPeerConnection({ iceServers: options.ice ?? [] });
            const n = Math.random().toString(36).slice(2);
            const pipe = { peer, n, retry: Date.now() + DIRECT_RETRY, actor: id };
            pipe.channel = peer.createDataChannel('ed', { ordered: true });
            this.pipes.set(id, pipe);
            this.wire(pipe, id);
            void peer
                .createOffer()
                .then((offer) => peer.setLocalDescription(offer))
                .then(() => gathered(peer))
                .then((sdp) => this.whisperSignal(id, n, sdp))
                .catch(() => {});
            setTimeout(() => {
                if (pipe.channel?.readyState !== 'open') {
                    pipe.channel = null;
                    peer.close();
                }
            }, DIRECT_WAIT);
        },
        wire(pipe, id) {
            pipe.channel.onmessage = (event) => void this.hear(event.data, pipe);
            pipe.channel.onopen = () => !this.hosting && void this.hello();
            pipe.channel.onclose = () => {
                if (this.pipes.get(id) === pipe) {
                    pipe.channel = null;
                }
            };
        },
        /** An offer or an answer carries all its addresses, names the attempt it belongs to, and is signed by its page. */
        async whisperSignal(to, n, sdp) {
            const said = { f: mine, o: to, n, sdp };
            said.s = await this.sign('signal', encoder.encode(JSON.stringify([said.f, said.o, said.n, said.sdp])));
            channel.whisper(SIGNAL, said);
        },
        /** One not signed by the page it names, or taken before, is dropped: no page opens or closes another's path. */
        async signal(said) {
            if (said?.o !== mine || !said.sdp || !actorWord.test(said.f ?? '') || typeof said.n !== 'string') {
                return;
            }
            const seen = `${said.f}:${said.n}:${said.sdp.type}`;
            const words = encoder.encode(JSON.stringify([said.f, said.o, said.n, said.sdp]));
            if (this.signals.has(seen) || !(await this.verify(said.f, 'signal', words, said.s))) {
                return;
            }
            if (this.signals.size > 500) {
                this.signals.clear();
            }
            this.signals.add(seen);
            if (said.sdp.type === 'answer') {
                const pipe = this.pipes.get(said.f);
                if (pipe?.n === said.n) {
                    await pipe.peer.setRemoteDescription(said.sdp).catch(() => {});
                }
                return;
            }
            this.pipes.get(said.f)?.peer?.close();
            const peer = new RTCPeerConnection({ iceServers: options.ice ?? [] });
            const pipe = { peer, n: said.n, channel: null, actor: said.f };
            this.pipes.set(said.f, pipe);
            peer.ondatachannel = ({ channel: opened }) => {
                pipe.channel = opened;
                this.wire(pipe, said.f);
            };
            try {
                await peer.setRemoteDescription(said.sdp);
                await peer.setLocalDescription(await peer.createAnswer());
                await this.whisperSignal(said.f, said.n, await gathered(peer));
            } catch {
                peer.close();
            }
        },

        // ---- what the application and the editor see ----

        other(actor, who, at) {
            if (!this.view) {
                this.early.push([actor, who, at]);
                return;
            }
            this.view.showOther(actor, at, this.nameOf(who, actor), COLOURS[Number(actor % BigInt(COLOURS.length))], who);
        },
        /** What the application heard on its own channel: a lease granted or let go, a save. */
        told(kind, said) {
            if (kind === 'saved') {
                const seq = BigInt(said.seq);
                if (BigInt(said.term ?? this.term) === this.term && seq >= this.saved.seq) {
                    this.saved = { seq, acked: said.acked ?? this.saved.acked };
                    this.held = this.held.filter((one) => one.seq > seq);
                    if (this.sequencer) {
                        // The host's log and what it keeps signed start at the save: a page behind it starts again from the saved document.
                        this.sequencer.saved(seq);
                        const left = new Set(this.unsaved().map((txn) => `${txnOf(txn).actor}:${txnOf(txn).id}`));
                        for (const one of [...this.signedBy.keys()]) {
                            if (!left.has(one)) {
                                this.signedBy.delete(one);
                            }
                        }
                    }
                } else {
                    this.saved = { seq: this.saved.seq, acked: { ...this.saved.acked, ...(said.acked ?? {}) } };
                }
                this.forget();
            } else if (kind === 'lease') {
                const term = BigInt(said.term ?? 0);
                if (term < this.term || (term === this.term && this.hosting)) {
                    return;
                }
                if (this.sequencer) {
                    this.lost();
                } else {
                    void this.follow();
                }
            }
        },
        attach(view, engine) {
            this.view = view;
            this.engine = engine;
            view.onChange(() => {
                void this.flush();
                this.tellSoon();
            });
            this.pending.splice(0).forEach((entries) => this.take(entries));
            this.early.splice(0).forEach((said) => this.other(...said));
            void this.follow();
        },
        tellSoon() {
            if (this.telling || !this.engine) {
                return;
            }
            this.telling = setTimeout(() => {
                this.telling = null;
                const said = { w: options.who ?? '', at: b64(this.engine.selection()) };
                if (this.hosting) {
                    void this.say('*', 'caret', { a: mine, ...said });
                } else if (this.host !== null) {
                    void this.say(this.host, 'caret', said);
                }
            }, 80);
        },
        /** Resolves with whether everything written here is saved: the host is asked, or this page saves alone. */
        async saveNow(wait = 15000) {
            await this.flush(true);
            const until = Date.now() + wait;
            while (this.own.size > 0 && Date.now() < until && !this.closed) {
                if (this.hosting) {
                    await this.save();
                } else if (this.host !== null && this.writes && this.live) {
                    await this.say(this.host, 'save', {});
                } else if (Date.now() > until - wait / 2) {
                    await this.alone();
                }
                if (this.own.size > 0) {
                    await new Promise((done) => setTimeout(done, 1000));
                    const said = await application.saved().catch(() => null);
                    if (said) {
                        await this.learn(said);
                    }
                }
            }
            return this.own.size === 0;
        },
        /** No host answers: what this page wrote is saved alone, put on the saved document as it stands. */
        async alone() {
            if (this.own.size === 0 || this.hosting || !this.writes) {
                return;
            }
            const mineAll = [...this.own.values()];
            const body = {
                actor: mine,
                rebase: true,
                txns: mineAll.map(({ t }) => b64(t)),
                sigs: mineAll.map(({ s }) => s),
            };
            const answer = await application.save(body).catch(() => null);
            if (answer?.saved) {
                this.told('saved', answer.saved);
                await this.follow();
            }
        },
        /** Leave: a host saves what it has and lets the lease go, with requests that outlive the page. */
        close() {
            if (this.closed) {
                return;
            }
            this.closed = true;
            this.timers.forEach((timer) => clearInterval(timer));
            if (this.sequencer) {
                void this.save(true);
                void application.lease({ actor: mine, term: String(this.term), release: true }, { keepalive: true });
            } else if (this.host !== null) {
                void this.say(this.host, 'bye', {});
            }
            for (const pipe of this.pipes.values()) {
                pipe.peer?.close();
            }
            channel.leave?.();
            document.removeEventListener('visibilitychange', this.shown);
        },
        /** A host on a telephone lets the lease go when its page is put away, since it may not run again. */
        shown: () => {
            if (document.visibilityState === 'hidden' && link.sequencer && matchMedia('(pointer: coarse)').matches) {
                void link.save(true);
                void application.lease({ actor: mine, term: String(link.term), release: true }, { keepalive: true });
                link.sequencer = null;
                link.until = 0;
            } else if (document.visibilityState === 'visible') {
                void link.follow();
            }
        },
    };

    channel.listenForWhisper(RELAY, (part) => {
        const text = link.part(part);
        if (text) {
            void link.hear(text);
        }
    });
    channel.listenForWhisper(SIGNAL, (said) => void link.signal(said));
    link.timers.push(
        setInterval(() => {
            if (link.sequencer) {
                if (!link.hosting) {
                    // The lease ran out before it was renewed: nothing more is ordered here until it is.
                    link.state(false);
                }
                void link.renew();
                void link.say('*', 'beat', {});
            }
        }, RENEW_EVERY),
        setInterval(() => {
            if (link.sequencer || link.closed) {
                return;
            }
            link.connect();
            if (Date.now() - link.heard > QUIET) {
                link.heard = Date.now();
                link.state(false);
                void link.follow();
            }
            if (!link.live && link.own.size > 0 && Date.now() - (link.awaySince ?? Date.now()) > ALONE_AFTER) {
                link.awaySince = Date.now();
                void link.alone();
            }
        }, LOOK_EVERY),
    );
    document.addEventListener('visibilitychange', link.shown);
    return { actor: me, counter: 1n, seq: link.saved.seq, snapshot: unb64(joined.snapshot), seat: joined.seat, link };
}
