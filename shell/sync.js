// The link between an editor in this page and the server that orders everyone's changes.
// See bindings/server/src/lib.rs for the messages.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** How long after the connection is cut the first try to come back is made, and the longest wait. */
const FIRST_WAIT = 300;
const LONGEST_WAIT = 5000;
/** The others are told where this page's caret is no more often than this, in milliseconds. */
const TELL_EVERY = 80;
/** The colours the others are shown in: red, green, blue and how solid, a byte each. */
const COLOURS = [0xe03131ff, 0x1c7ed6ff, 0x2f9e44ff, 0xe8590cff, 0x9c36b5ff, 0x0c8599ff, 0xc2255cff, 0x5c7cfaff];

function padded(bytes) {
    const out = new Uint8Array(4 + Math.ceil(bytes.length / 4) * 4);
    new DataView(out.buffer).setUint32(0, bytes.length, true);
    out.set(bytes, 4);
    return out;
}

function joined(...parts) {
    const out = new Uint8Array(parts.reduce((total, part) => total + part.length, 0));
    let at = 0;
    for (const part of parts) {
        out.set(part, at);
        at += part.length;
    }
    return out;
}

function word(value) {
    const out = new Uint8Array(4);
    new DataView(out.buffer).setUint32(0, value, true);
    return out;
}

function long(value) {
    const out = new Uint8Array(8);
    new DataView(out.buffer).setBigUint64(0, BigInt(value), true);
    return out;
}

/** The commits of a message, from its count on: each as its own run of bytes, as the editor takes them. */
function commitsAt(bytes, data, from) {
    const commits = [];
    let at = from + 4;
    for (let n = data.getUint32(from, true); n > 0; n -= 1) {
        const length = data.getUint32(at, true);
        commits.push(bytes.slice(at + 4, at + 4 + length));
        at += 4 + Math.ceil(length / 4) * 4;
    }
    return commits;
}

/**
 * Come into a document's room, showing the pass the application gave (none where the server asks for
 * none). `pass` is the pass, or a function that gives one — asked again each time the page comes back
 * after its connection was cut, since a pass is good for a while only. Resolves with
 * `{ actor, counter, seq, snapshot, seat, link }` once the server has answered; `seat` is what the pass
 * lets its bearer do there. `link.attach(view, engine)` then sends what the editor makes and applies
 * what arrives; `link.onState` is called with `'live'` and `'away'` as the connection comes and goes,
 * and `link.close()` leaves for good. What is written while away is sent on coming back. Where the
 * application gives the user another seat while they are in the room, the editor allows from then
 * on what that seat allows, `link.seat` says it, and `link.onSeat(seat)` is called.
 *
 * The others in the room are shown where they write, each under the name `link.nameOf(who, actor)`
 * gives for who the application says they are — replace it to show names the application knows.
 */
export function join(url, doc, pass = '') {
    const shown = async () => encoder.encode(typeof pass === 'function' ? await pass() : pass);
    return new Promise((resolve, reject) => {
        const link = {
            socket: null,
            view: null,
            engine: null,
            actor: 0n,
            seat: '',
            /** Whether the server hears this page now. */
            live: false,
            closed: false,
            wait: FIRST_WAIT,
            waiting: [],
            /** Those waiting for the server to answer about saved versions, oldest first. */
            asked: [],
            /** Ask the server something about saved versions; the answer comes as a promise. */
            ask(kind, ...parts) {
                return new Promise((answered, failed) => {
                    if (!this.open) {
                        failed(new Error('the server is not heard now'));
                        return;
                    }
                    this.asked.push({ kind, answered, failed });
                    this.socket.send(joined(word(kind), ...parts));
                });
            },
            /** The saved versions of the document, oldest first: `[{ seq, time, name }]`. */
            versions() {
                return this.ask(7);
            },
            /** Save the document as it stands as a version under a name; gives the list again. */
            saveVersion(name) {
                return this.ask(9, padded(encoder.encode(name))).then((all) => all);
            },
            /** A saved version's snapshot: what `view.compare` and `view.restoreTo` take. */
            version(seq) {
                return this.ask(8, long(seq));
            },
            /** What was said about the others before the editor was attached. */
            early: [],
            telling: null,
            onState: () => {},
            /** Called with the seat the user holds from now on, when the server says it changed. */
            onSeat: () => {},
            /** The server says which seat the user holds: if it is another, the editor is told. */
            reseat(seat) {
                if (seat === this.seat) {
                    return;
                }
                this.seat = seat;
                this.engine?.reseat(seat);
                this.onSeat(seat);
            },
            nameOf: (who) => who,
            /** From now on the editor's changes go to the server and the server's come to the editor. */
            attach(view, engine) {
                this.view = view;
                this.engine = engine;
                view.onChange(() => {
                    this.flush();
                    this.tellSoon();
                });
                for (const commits of this.waiting.splice(0)) {
                    view.receive(commits);
                }
                for (const said of this.early.splice(0)) {
                    this.other(...said);
                }
                this.flush();
                this.tellSoon();
            },
            /** Tell the others where this page's caret is, a little later, and not for every key. */
            tellSoon() {
                if (this.telling !== null) {
                    return;
                }
                this.telling = setTimeout(() => {
                    this.telling = null;
                    if (this.open && this.engine) {
                        this.socket.send(joined(word(5), padded(this.engine.selection())));
                    }
                }, TELL_EVERY);
            },
            /** Show where another one in the room is; with nothing for where, that they left. */
            other(actor, who, at) {
                if (!this.view) {
                    this.early.push([actor, who, at]);
                    return;
                }
                const color = COLOURS[Number(actor % BigInt(COLOURS.length))];
                this.view.showOther(actor, at, this.nameOf(who, actor), color, who);
            },
            /** Nobody is shown anywhere: said when the connection goes, since nothing more is heard. */
            forgetOthers() {
                for (const actor of [...(this.view?.others.keys() ?? [])]) {
                    this.view.showOther(actor, new Uint8Array());
                }
            },
            /** Send transactions as the engine hands them over: each its length and its bytes. */
            send(made) {
                const data = new DataView(made.buffer, made.byteOffset, made.byteLength);
                let at = 0;
                while (at < made.length) {
                    const whole = 4 + Math.ceil(data.getUint32(at, true) / 4) * 4;
                    this.socket.send(joined(word(2), made.subarray(at, at + whole)));
                    at += whole;
                }
            },
            /** Send every transaction the editor made since the last time. While away they wait. */
            flush() {
                if (this.open && this.engine) {
                    this.send(this.engine.take_outbox());
                }
            },
            /** Whether the server hears this page now: in the room, and the line not going down. */
            get open() {
                return this.live && this.socket.readyState === WebSocket.OPEN;
            },
            /** Leave the room for good. */
            close() {
                this.closed = true;
                this.socket.close();
            },
        };
        let welcomed = false;
        const refuse = (reason) => {
            if (!welcomed) {
                link.close();
                reject(new Error(reason));
            } else if (link.live && link.asked.length > 0) {
                // What was asked about versions could not be done: whoever asked first is told.
                link.asked.shift().failed(new Error(reason));
            } else if (link.live) {
                console.error(`the server refused: ${reason}`);
            } else {
                // Turned away on coming back — the pass is no longer good, say: no more tries.
                link.closed = true;
                link.socket.close();
                link.onState('refused', reason);
            }
        };
        const connect = () => {
            const socket = new WebSocket(url);
            socket.binaryType = 'arraybuffer';
            link.socket = socket;
            socket.onopen = async () => {
                const name = padded(encoder.encode(doc));
                const pass = padded(await shown());
                if (welcomed) {
                    socket.send(joined(word(4), name, long(link.actor), pass, long(link.engine.seq())));
                } else {
                    socket.send(joined(word(1), name, long(0), pass));
                }
            };
            socket.onerror = () => {
                if (!welcomed) {
                    reject(new Error('the server cannot be reached'));
                }
            };
            socket.onclose = () => {
                if (!welcomed || link.closed) {
                    return;
                }
                if (link.live) {
                    link.live = false;
                    link.forgetOthers();
                    link.onState('away');
                }
                setTimeout(connect, link.wait);
                link.wait = Math.min(link.wait * 2, LONGEST_WAIT);
            };
            socket.onmessage = (event) => {
                const bytes = new Uint8Array(event.data);
                const data = new DataView(bytes.buffer);
                const kind = data.getUint32(0, true);
                if (kind === 1) {
                    const length = data.getUint32(28, true);
                    const after = 32 + Math.ceil(length / 4) * 4;
                    const seat = bytes.subarray(after + 4, after + 4 + data.getUint32(after, true));
                    welcomed = true;
                    link.live = true;
                    link.actor = data.getBigUint64(4, true);
                    link.seat = decoder.decode(seat);
                    resolve({
                        seat: link.seat,
                        actor: link.actor,
                        counter: data.getBigUint64(12, true),
                        seq: data.getBigUint64(20, true),
                        snapshot: bytes.slice(32, 32 + length),
                        link,
                    });
                } else if (kind === 2) {
                    const commits = commitsAt(bytes, data, 4);
                    if (link.view) {
                        link.view.receive(commits);
                    } else {
                        link.waiting.push(commits);
                    }
                } else if (kind === 4) {
                    // Back in the room: what was missed, or the whole document; then everything of this
                    // page's the server has not confirmed is sent again.
                    const length = data.getUint32(4, true);
                    let at = 8 + Math.ceil(length / 4) * 4;
                    link.reseat(decoder.decode(bytes.subarray(8, 8 + length)));
                    const acked = data.getBigUint64(at, true);
                    at += 8;
                    if (data.getUint32(at, true) === 0) {
                        link.view.receive(commitsAt(bytes, data, at + 4));
                    } else {
                        const seq = data.getBigUint64(at + 4, true);
                        const size = data.getUint32(at + 12, true);
                        link.view.startAgain(bytes.slice(at + 16, at + 16 + size), seq, acked);
                    }
                    link.live = true;
                    link.wait = FIRST_WAIT;
                    link.send(link.engine.unconfirmed());
                    link.tellSoon();
                    link.onState('live');
                } else if (kind === 11) {
                    // The application withdrew access. Do not reconnect with an old pass.
                    link.closed = true;
                    link.live = false;
                    link.reseat('reader');
                    socket.close();
                    link.onState('refused', 'access withdrawn');
                } else if (kind === 10) {
                    // The application gave this user another seat while they sat here.
                    link.reseat(decoder.decode(bytes.subarray(8, 8 + data.getUint32(4, true))));
                } else if (kind === 5) {
                    // Where another one in the room is: their actor, who they are, and their own
                    // editor's word for the place.
                    const name = data.getUint32(12, true);
                    const at = 16 + Math.ceil(name / 4) * 4;
                    const where = bytes.slice(at + 4, at + 4 + data.getUint32(at, true));
                    link.other(data.getBigUint64(4, true), decoder.decode(bytes.subarray(16, 16 + name)), where);
                } else if (kind === 7 || kind === 8) {
                    // An answer about saved versions, for whoever asked first. Saving answers a list.
                    const at = link.asked.findIndex((waiting) => (waiting.kind === 9 ? 7 : waiting.kind) === kind);
                    const [waiting] = at < 0 ? [] : link.asked.splice(at, 1);
                    if (kind === 8) {
                        waiting?.answered(bytes.slice(16, 16 + data.getUint32(12, true)));
                    } else {
                        const all = [];
                        let from = 8;
                        for (let n = data.getUint32(4, true); n > 0; n -= 1) {
                            const length = data.getUint32(from + 16, true);
                            const name = decoder.decode(bytes.subarray(from + 20, from + 20 + length));
                            all.push({
                                seq: data.getBigUint64(from, true),
                                time: Number(data.getBigUint64(from + 8, true)),
                                name: name || null,
                            });
                            from += 20 + Math.ceil(length / 4) * 4;
                        }
                        waiting?.answered(all);
                    }
                } else if (kind === 6) {
                    link.other(data.getBigUint64(4, true), '', new Uint8Array());
                } else {
                    const length = data.getUint32(4, true);
                    refuse(decoder.decode(bytes.subarray(8, 8 + length)));
                }
            };
        };
        connect();
    });
}
