// The link between an editor in this page and the server that orders everyone's changes.
// See bindings/server/src/lib.rs for the messages.

const encoder = new TextEncoder();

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

/**
 * Come into a document's room, showing the pass the application gave (none where the server asks for
 * none). Resolves with `{ actor, counter, seq, snapshot, seat, link }` once the server has answered;
 * `seat` is what the pass lets its bearer do there. `link.attach(view, engine)` then sends what the
 * editor makes and applies what arrives.
 */
export function join(url, doc, pass = '') {
    return new Promise((resolve, reject) => {
        const socket = new WebSocket(url);
        socket.binaryType = 'arraybuffer';
        const link = {
            socket,
            view: null,
            engine: null,
            waiting: [],
            /** From now on the editor's changes go to the server and the server's come to the editor. */
            attach(view, engine) {
                this.view = view;
                this.engine = engine;
                view.onChange(() => this.flush());
                for (const commits of this.waiting.splice(0)) {
                    view.receive(commits);
                }
                this.flush();
            },
            /** Send every transaction the editor made since the last time. */
            flush() {
                const made = this.engine.take_outbox();
                const data = new DataView(made.buffer, made.byteOffset, made.byteLength);
                let at = 0;
                while (at < made.length) {
                    const whole = 4 + Math.ceil(data.getUint32(at, true) / 4) * 4;
                    socket.send(joined(word(2), made.subarray(at, at + whole)));
                    at += whole;
                }
            },
        };
        socket.onopen = () => {
            const none = new Uint8Array(8);
            socket.send(joined(word(1), padded(encoder.encode(doc)), none, padded(encoder.encode(pass))));
        };
        socket.onerror = () => reject(new Error('the server cannot be reached'));
        socket.onmessage = (event) => {
            const bytes = new Uint8Array(event.data);
            const data = new DataView(bytes.buffer);
            const kind = data.getUint32(0, true);
            if (kind === 1) {
                const length = data.getUint32(28, true);
                const after = 32 + Math.ceil(length / 4) * 4;
                const seat = bytes.subarray(after + 4, after + 4 + data.getUint32(after, true));
                resolve({
                    seat: new TextDecoder().decode(seat),
                    actor: data.getBigUint64(4, true),
                    counter: data.getBigUint64(12, true),
                    seq: data.getBigUint64(20, true),
                    snapshot: bytes.slice(32, 32 + length),
                    link,
                });
            } else if (kind === 2) {
                // Each commit as its own run of bytes, as the editor takes them.
                const commits = [];
                let at = 8;
                for (let n = data.getUint32(4, true); n > 0; n -= 1) {
                    const length = data.getUint32(at, true);
                    commits.push(bytes.slice(at + 4, at + 4 + length));
                    at += 4 + Math.ceil(length / 4) * 4;
                }
                if (link.view) {
                    link.view.receive(commits);
                } else {
                    link.waiting.push(commits);
                }
            } else {
                const length = data.getUint32(4, true);
                const reason = new TextDecoder().decode(bytes.subarray(8, 8 + length));
                console.error(`the server refused: ${reason}`);
                reject(new Error(reason));
            }
        };
    });
}
