# Collaboration

To let several people write one document, run the editor's server. It keeps the documents,
puts everyone's edits in one order, enforces each user's role, and makes PDF and Word files.
Your application stays in charge of who may open what: it signs short-lived **passes**.

```
 browser ──wss──▶ server :8090  (rooms; one per document)
 your back end ──http──▶ server :8091  (ask, run, files, versions; private)
 server ──POST──▶ your back end  (optional: "documents changed")
```

No server is needed for a single user: keep `view.snapshot()` yourself, or use
[`editor-cli`](cli.md) on your back end for files.

## 1. Run the server

```bash
cargo build --release -p ed-clm-server
ed-clm-server <rooms address> <documents dir> <secret file | --open> \
              [<application address> [<fonts dir> [<notify URL>]]]

# to try it: everyone may enter, no passes
ed-clm-server 127.0.0.1:8090 /tmp/docs --open 127.0.0.1:8091 fixtures/fonts
```

| Argument | Meaning |
| --- | --- |
| rooms address | where browsers connect over WebSocket; put it behind your TLS proxy |
| documents dir | one directory per document; back it up as files |
| secret file | at least 32 bytes, shared with your application only. To rotate, put the new secret on line 1 and the old one on line 2, then drop line 2 once old passes have expired |
| application address | the HTTP API for your back end; keep it private |
| fonts dir | font files; needed for PDF and Word output. Use the **same files** the browser gets |
| notify URL | the server POSTs `{"documents": [{"doc", "seq"}]}` here when documents change |

Font files in the fonts directory are matched by family name ignoring case, spaces and hyphens
(`Readex Pro` → `readexpro.ttf`). Optional files there: `fallbacks.txt` (fallback order, one
family per line), `weights.txt` (`readexpro = 300 600` for variable fonts), `stand-ins.txt`
(`Arial = liberationsans` for fonts you do not have).

Notifications carry `x-editor-signature`: the body's HMAC-SHA256 under the secret, in hex.
Failed deliveries are retried twice.

### As a container

The repository's `Dockerfile` builds an image with the server, the shell and the dictionaries.
It listens on 8090 (rooms) and 8091 (application) and reads `EDITOR_DOCUMENTS`,
`EDITOR_SECRET_FILE` and `EDITOR_FONTS`.

- **One replica.** A room lives in one process. Deploy with *recreate*, not a rolling update;
  browsers reconnect and resend their edits.
- **A volume** for the documents directory.
- **Two services.** 8090 behind your ingress with WebSocket upgrades and a long read timeout
  (an hour); 8091 inside the cluster only.
- **Health:** `GET /v1/docs` on 8091 with an owner's pass for `*`; a TCP check of 8090.
- A room nobody is in closes within two minutes. Messages over 8 MB end the connection; a
  flooding connection is slowed, not dropped.

## 2. Passes

A pass is five lines (`v1`, the document name, who the user is, their seat, expiry as Unix
seconds), base64url-encoded without padding, a dot, and the HMAC-SHA256 of the five lines under
the secret, in hex:

```php
function editor_pass(string $secret, string $doc, string $who, string $seat, int $expires): string
{
    $words = implode("\n", ['v1', $doc, $who, $seat, $expires]);
    return rtrim(strtr(base64_encode($words), '+/', '-_'), '=').'.'.hash_hmac('sha256', $words, $secret);
}
```

```js
// Node
const words = ['v1', doc, who, seat, expires].join('\n');
const pass = Buffer.from(words).toString('base64url') + '.' +
    crypto.createHmac('sha256', secret).update(words).digest('hex');
```

- Document names: letters, digits, `-`, `_`; at most 64.
- `who`: your own id for the user. It is also what `names(who)` turns into a display name.
- Seats: `owner` (everything, may copy and delete documents), `editor`, `suggester` (edits become
  suggestions), `commenter` (own comments only), `reader`, `party:<name>` (fills only the fields
  whose `party` is `<name>`).
- Keep passes short (minutes). The page asks for a fresh one on every reconnect.

To take access away from someone already in a room, see `POST …/restrict` below. For rooms
whose access may change, sign the pass with `v2:<epoch>` as its first line, where `epoch` comes
from `GET /v1/docs/<doc>`; each `restrict` raises the epoch, so older passes stop working for new
connections.

## 3. The page

```js
const { view, link, seat } = await mount(host, {
    server: 'wss://editor.example.com',
    doc: 'contract-7',
    pass: () => fetch('/editor-pass/contract-7').then((r) => r.text()),
    who: 'u-123',
    names: (who) => users[who]?.name ?? who,
    fonts,
});
link.onState = (state) => banner(state);     // 'live' | 'away' | 'refused'
```

or `<ed-editor server="wss://…" doc="contract-7" pass-url="/editor-pass/contract-7" who="u-123">`.
A new document comes into being when its room is first entered. `seat` is the role the server
gave: show a `reader` no toolbar. A `suggester` starts in suggesting mode.

## 4. The HTTP API

On the application address, with `Authorization: Bearer <pass>`. Errors are `{"error": "…"}`
with 400, 401, 404 or 422.

| Request | Does |
| --- | --- |
| `POST /v1/docs/<doc>/ask` `{"question", "args"}` | `{"records": […]}`: any question (`fields`, `blocks`, `comments`, `suggestions`, …) |
| `POST /v1/docs/<doc>/run` `{"command", "args"}` | one transaction in the pass's seat, seen at once by everyone; `{"changed": true}` |
| `GET` or `POST /v1/docs/<doc>/pdf`, `/docx`, `/html`, `/text` | the document as a file; see [Word and PDF](files.md) for the options |
| `GET /v1/docs/<doc>/places` | where each field stands on the PDF's pages, in points |
| `GET /v1/docs/<doc>/snapshot` | `{"snapshot": base64}` |
| `PUT /v1/docs/<doc>` `{"snapshot": base64}` | create a document from a snapshot |
| `PUT /v1/docs/<doc>` `{"copy_of": "<other>"}` | create a document as a copy (a contract from a template) |
| `GET /v1/docs/<doc>` | `{stored, seq, people, writers, epoch}`; `writers` maps `actor` numbers to `who` |
| `GET /v1/docs` | every stored document (owner pass for `*`) |
| `DELETE /v1/docs/<doc>` | delete it, once nobody is in it |
| `GET` / `POST /v1/docs/<doc>/versions` `{"name"}` | list versions; save one |
| `POST /v1/docs/<doc>/restore` `{"seq": 7}` | make the document read as that version did |
| `POST /v1/docs/<doc>/seats` `{"seat", "who"?}` | change a user's (or everyone's) seat, live |
| `POST /v1/docs/<doc>/restrict` `{"who"?, "access": "reader" \| "remove"}` | downgrade or close a user's open tabs; invalidates older passes |

To record a signature: sign a pass for `party:<name>`, then `run` `set-field` with the field's
`id` and the signature image's address as `value`. That seat cannot change anything else.

## CLM profile

The CLM build adds two endpoints for its earlier editor's JSON: `PUT /v1/docs/<doc>`
`{"import": …}` (create from it; answers what was left out) and `GET /v1/docs/<doc>/old`
(write it out). `ed-clm-migrate <file> <documents dir> [fonts]` moves stored documents under the
server once. These are not needed by other applications.
