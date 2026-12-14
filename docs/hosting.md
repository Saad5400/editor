# Hosting the editor in an application

What an application does to use the editor, in the order it meets it. The decisions behind each
part are in `docs/adr/` (numbers in brackets); this page only says how.

For a contract printed by the server, set `element.sheet = { rtl: false }` before
connecting the element. Direct calls to `mount` accept the same `sheet` option.
This matches the native default for snapshots where left-to-right page direction
is implicit. An explicit right-to-left document still wins. The host UI language
can then change without moving asymmetric margins, tables or floating images.

## 1. The server

```
ed-clm-server <address> <documents> <secret file> [application's address [fonts [address to tell]]]
```

- `<address>`: where browsers reach the rooms, over WebSocket. Behind the application's proxy,
  which brings TLS.
- `<documents>`: a directory; one directory per document is kept under it. Back it up as files.
- `<secret file>`: at least 32 bytes, shared with the application and nobody else [0023]. To
  change it without turning anyone away, write the new secret on the first line and the old one
  under it: passes signed with either are good, the server seals its own messages with the
  first. Take the old line out, and start the server again, once no pass under it is good any more.
- `[application's address]`: where the application's own side asks and writes over HTTP [0028].
  Only the application's machines should reach it.
- `[fonts]`: a directory of font files (`amiri.ttf`, `amiri-bold.ttf`, …); with it the server makes
  PDF files [0029]. These settings decide whether the pages come out as the browser shows them:
  - **The same files in both places.** Give the browser (`fonts` at mount) and this directory the
    same font files. A family's name is compared without regard to case, spaces or hyphens:
    `Readex Pro` in a document is the file `readexpro.ttf`.
  - **Fallback order.** Put the browser's fallback families in `fallbacks.txt`, one name per line in
    the order passed to the browser. The first family also supplies the default Word font.
    Remaining families follow in filename order. Blank lines and lines starting with `#` are ignored.
    Unknown and repeated names stop startup. Without this file, filename order applies throughout.
  - **The weights the old page showed.** A font that holds many weights in one file is the
    family's plain text at the weight the file starts from and its bold at 700, unless you say
    otherwise: in this directory a file `weights.txt`, a line each — `readexpro = 300 600`, the
    plain weight and then the bold —, and in the browser `{ family: 'Readex Pro', url, weight:
    300, boldWeight: 600 }`. CLM's old editor showed Readex Pro at 300 and bold at 600: say so in
    both places. Lines break by the widths of letters: at another weight a paragraph takes a
    line more, and pages end elsewhere. The family is told as families are everywhere — its
    letters and digits, whatever the case, spaces or signs between (`Readex Pro`, `readex-pro`
    and `readexpro` are one) —; a line that names a family the directory has not, or one whose
    file has a single weight, stops the server from starting, with the line said. A family's
    own bold file, if it is of many weights too, is read at the bold weight.
  - **Bold and italic without a file.** A family that has one regular file and no bold or
    italic one still shows bold and italic text: the file's letters are drawn heavier, or
    leaning, in the browser and in the PDF alike, and are as wide as the regular ones. Give a
    bold file where the family has a drawn bold you want; it is used in place of that.
  - **Families that stand in.** A file `stand-ins.txt` in the directory says which family sets
    text that asks for one you have no file of, a line each: `Arial = liberationsans`. In the
    browser, name the family you want in `fonts`: `{ family: 'Arial', url: '/fonts/liberationsans.ttf' }`.

- `[address to tell]`: `http://host:port/path` of the application's; the server POSTs there
  `{"documents": [{"doc": "…", "seq": 7}]}` when documents change, a second's changes in one
  message [0033]. The header `x-editor-signature` is the body's HMAC-SHA256 under the secret, in
  hexadecimal — in PHP, `hash_equals(hash_hmac('sha256', $body, $secret), $header)`. A message
  that is not answered with a 2xx is sent twice more, then given up.

Documents of the old editor are moved once with `ed-clm-migrate <file> <documents> [fonts]` [0020];
give it the fonts directory the server makes files in, so that what floated over the old pages —
a box to sign in, a stamp — is put on the page it stood on by where the blocks stand in those
fonts (the server's `PUT … {"import": …}` reads in its own fonts directory the same way).
The versions the old editor stored of a contract are documents of their own to it — each a
whole JSON — and come over as such: move each under a name of its own (`deal-41-v3`), to be
opened and read; the document people write in from then on is the last, and its history here
starts when it is moved. Two of them are still read against each other — `mount(host, { snapshot:
newer, against: older })` — by their words: documents that share no history are compared block
by block and word by word, what went struck through and what came in green. A block that reads the same is told as changed where its kind or its settings are others — not for the name it is called by or the room it keeps from the block before it, which are of where it stands (`Registrar::no_difference`). What the old cover's fields were is had with `ed_clm_import::cover_fields`.

The server keeps a document in memory while someone is in its room or the application asks about
it; a room nobody is in is closed within two minutes and opened again from what is stored when
someone next comes. No message from a browser may be longer than 8 MB — a connection that sends
one is ended. A connection that sends more than six hundred messages at once is read at five
hundred a second from then on: it is not cut off and loses nothing, the others are served
meanwhile.

### As a container

`docker build -t <registry>/editor-server .` at the repository's top makes an image with the
server (`ed-clm-server`), the program that moves old documents (`ed-clm-migrate`), and what a
browser fetches: `/srv/editor/shell` and `/srv/editor/dictionaries`, to be published side by
side under one path of the application (CLM copies them to `public/editor/` when its own image
is built). It listens for rooms on 8090 and for the application on 8091, and reads
`EDITOR_DOCUMENTS` (`/srv/editor/documents`), `EDITOR_SECRET_FILE` (`/srv/editor/secret`) and
`EDITOR_FONTS` (`/srv/editor/fonts`).

Run in a cluster:

- **One replica.** A document's room lives in one process: two servers would each hold their
  own copy of a document people believe they share. Roll out by replacing the one (`Recreate`,
  not a rolling update that runs two for a while); pages reconnect by themselves and send what
  they wrote meanwhile.
- **A volume for the documents**, mounted at `EDITOR_DOCUMENTS`. Where the application keeps
  the truth itself and only works here — as CLM does: each save stores the document in its own
  database, and a document the server has not is put again from there — the volume may be
  lost without loss; with it kept, a restart does not make everyone's document be put again.
- **The secret** as a file from a secret store, the same value the application signs passes
  with; **the fonts** as files the application also serves to browsers (build them into an
  image of your own `FROM` this one, or mount them).
- **Two services.** Port 8090 behind the ingress that brings TLS, with WebSocket upgrades and
  a read timeout longer than a quiet stretch of writing (an hour is not too long); port 8091
  inside the cluster only, for the application's pods — it trusts whoever holds the secret, and
  nothing else should reach it.
- **Health**: `GET /v1/docs` on 8091 with an owner's pass for `*` answers when the server is
  up; a TCP check of 8090 is enough for the ingress.
- **Room**: memory grows with the documents that are open, not with those stored — a room
  nobody is in is closed within two minutes. How much a document takes and how long a PDF takes
  to make have not been measured on a cluster: measure with your own contracts before sizing.

## 2. Passes

Nobody enters a document's room without a pass the application signed [0023]: five lines — `v1`,
the document's name, who the bearer is, their seat, the last second (Unix time) the pass is good at —
in base64 for URLs without padding, a dot, and their HMAC-SHA256 under the secret in hexadecimal.

```php
function editor_pass(string $secret, string $doc, string $who, string $seat, int $expires): string
{
    $words = implode("\n", ['v1', $doc, $who, $seat, $expires]);

    return rtrim(strtr(base64_encode($words), '+/', '-_'), '=').'.'.hash_hmac('sha256', $words, $secret);
}
```

This function's output for the test secret is the pass `bindings/server/tests/rooms.rs` reads
(`a_pass_is_what_the_application_signed_and_nothing_else`).

- A document's name: letters, digits, `-` and `_`, at most 64.
- `who`: the application's own name for the user, one line. The room remembers which actor each
  `who` is; it is also what the others are told to show a name by.
- Seats [0022, 0030]: `owner` (everything, and may copy and remove documents), `editor`,
  `suggester`, `commenter` (its own comments and nothing else), `reader`, `party:<name>` — fills the fields whose `party` is `<name>` and nothing else.
- Keep passes short-lived (minutes). The page asks for a fresh one whenever it reconnects [0024].

### Invalidating room passes

For a room whose access may change, read the current `epoch` from the document info response
(default 0), verify the user's current permission and sign the five lines with `v2:<epoch>`
on the first line. Use the ordinary `v1` pass only on the private application API.
A room pass cannot authorize a private API call.

When access changes, send an owner-authenticated `POST /v1/docs/<doc>/restrict` with
`{"who":"123","access":"reader"}` to downgrade every open tab of that user or
`{"who":"123","access":"remove"}` to close them. Omitting `who` with `reader` makes the
whole room read-only. Each operation invalidates previously issued passes for **future**
connections to the room. Existing connections of other users stay open. Reconnecting
clients need a fresh pass from the application. A removed tab receives a refusal and stops
reconnecting. The generation lives alongside the document directory in `<doc>.access`.
Preserve that file when replacing a document or restoring a snapshot.

## 3. The page

```js
import { mount } from './shell/mount.js';

const { view, link, seat } = await mount(hostElement, {
    server: 'wss://…',
    doc: 'contract-7',
    pass: () => fetch('/editor-pass/contract-7').then((answer) => answer.text()),
    fonts: [{ family: 'amiri', url: '/fonts/amiri.ttf' }],
    names: (who) => displayNameOf(who),
    cover: coverUrl,
    backdrop: paperUrl,
});
```

`shell/plain.html` is this and nothing else. What the view offers the application:

| For | Call |
| --- | --- |
| menus on the pages | ready: `<ed-editor menus>` or `menus(view, { picked, slash, context })` from `shell/menus.js`; your own: `view.picked()`, `view.spot(place)`, `view.before()`, `view.onKey`, `view.onPlus` |
| a toolbar | ready: `<ed-editor toolbar>` or `toolbar(view, host, { items, words })` from `shell/toolbar.js`; your own: `view.run(name, args)`, `view.can(name, args)`, `view.look()`, `view.onChange(listener)`, `view.undo()`, `view.redo()` |
| suggestions [0038] | `view.suggest(true, who)` / `view.suggest(false)`; `view.ask('suggestions')` (`{ all: true }`: answered ones too); `view.run('accept-suggestion', { id })`, `view.run('reject-suggestion', { id })` (no id: all), `view.run('reopen-suggestion', { id })`. In a suggester's seat `mount` turns suggesting on, under `who` |
| comments [0039] | `view.run('add-comment', { text, who })` about what is picked, `reply-comment`, `edit-comment`, `remove-comment` with `{ id }`; `view.ask('comments')` (each with its page and box) |
| anchors [0076] | `view.run('add-anchor', { thread, seq })` on what is picked or a named block's words; `view.ask('anchors')` (`thread`, `quote`, `seq`, `detached`); `view.showComment(thread)` |
| who is here [0025] | `view.people()` — `[{ name, color }]` — and `view.onPeople = (people) => …` when someone comes or goes |
| clauses | `view.ask('clauses')` — `id`, `title`, `text`, `group`, `variant`; `view.run('set-clause-wording', { id, text, title, variant })` puts another wording in its place as plain lines, `view.putClauseWording(html, { id, title, variant })` one with its looks, lists and fields |
| pictures | `mount`'s `upload: (file) => address` keeps what the user pastes or drops; `view.insertPicture(file)` for a button; `view.ask('images')` |
| fields [0015, 0021] | `view.ask('fields')` (each with its page and box), `view.ask('fields', { waiting: true })`, `view.onField = (field) => …`, `view.run('set-field', { id, value })` |
| blocks the application knows by name [0027] | `view.ask('blocks', { ref })`, `view.revealBlock(ref)`, `view.run('write-block' \| 'add-block' \| 'remove-block', …)` |
| notes, search results, an assistant's findings [0027] | `view.mark(group, [{ ref, from, to, color }])` |
| a strip of pages | `view.thumbnail(page, canvas, width)`, `view.revealPage(page)`, `view.state.pages` |
| size | `view.setZoom(zoom)` |
| versions [0034] | `link.versions()`, `link.saveVersion(name)`, `link.version(seq)` → a snapshot; `view.compare(snapshot)` shows and tells what differs, `view.compare(null)` ends it, `view.restoreTo(snapshot)` goes back; `mount(host, { snapshot, against })` is a page that reads one version against an earlier one, what went struck through, and `view.differences()` tells it |
| the connection [0024] | `link.onState = (state) => …` (`live`, `away`, `refused`), `link.close()` |

`seat` is the seat the server gave: show a reader no toolbar, a party only its fields.

## 4. The application's own side

Over HTTP on the application's address, the pass in `Authorization: Bearer <pass>` [0028–0031]:

| Request | Does |
| --- | --- |
| `POST /v1/docs/<doc>/ask` `{"question": "fields", "args": {"waiting": true}}` | answers `{"records": […]}`; also `blocks`, `cells` |
| `POST /v1/docs/<doc>/run` `{"command": "set-field", "args": {"id": "…", "value": "…"}}` | one transaction in the pass's seat, seen at once by everyone in the room; `{"changed": true}` |
| `GET /v1/docs/<doc>/pdf` (`?version=<seq>`) | the document as a PDF file |
| `POST /v1/docs/<doc>/pdf` `{"pictures": {"<address>": "<base64>"}}` | the same, with the pictures the application keeps — signatures, uploads — drawn where the document names those addresses (`ask` `images` and `fields` say which); with `"clean": true` without the colours that mark fields, without the clauses that were left and as the document read before its open suggestions — the file to sign and keep; with `"as_before": true` (also for `docx`, `html`, `text`) as before the open suggestions alone; with `"title"` and `"author"` (a line of up to 500 bytes each) the file says what it is called and who wrote it — a PDF without a title is called what its first title says |
| the same, with `"backdrop": "<address>"` and `"cover": "<address>"` | a picture behind every page of the file — a letterhead — and one that is a page of its own before the first, each as large as the sheet; the pictures are sent along under those addresses, and one that is not is refused (422) rather than left out |
| `POST /v1/docs/<doc>/pdf` `{"values": {"<field id>": "<value>"}, "appendix": ["<address>", …]}` | the same file with fields filled for it alone — the document is not changed; a field there is none of, or a value its field does not take, is refused (422) — and with pages after its last, each a picture sent along in `pictures`: who signed, and how that is checked. `values` is taken by `/docx`, `/html` and `/text` too |
| `GET` or `POST /v1/docs/<doc>/docx` | the document as a Word file (`.docx`), asked for as the PDF is: `?version=`, pictures sent along, `"clean": true`, `"title"`, `"author"` |
| `GET` or `POST /v1/docs/<doc>/html`, `/text` | the document as HTML (its looks, titles, lists and tables; no page around it: put it into your own) and as words alone (a block a line, a table's row a line with tabs between its cells, a field as the words it shows): for an e-mail, a search, a reader of text. Asked for as the PDF is; `"clean": true` leaves out the clauses that were left |
| `POST /v1/docs/<doc>/ask` `{"question": "suggestions"}` | the open suggestions: `id`, `who`, `inserted`, `deleted`; `run` `accept-suggestion` / `reject-suggestion` with `{"id": "…"}` (or none, for all) answers them |
| `POST /v1/docs/<doc>/ask` `{"question": "comments"}` | the comments: `id`, `who`, `text`, `about`, `re` for an answer; `run` `add-comment` with a block's name writes one with no caret — `{"ref": "…", "quote": "the words", "before": "…", "after": "…", "near": 12, "text": "…", "who": "…"}`, or `from` and `to` in place of the quote; words that are not found make none (`changed: false`) —, and `reply-comment`, `edit-comment`, `remove-comment` take `{"id": "…"}` |
| `PUT /v1/docs/<doc>` `{"copy_of": "<other>"}` | a document made out of another (a contract from a template) |
| `GET /v1/docs/<doc>/places` | where the document's fields stand on the pages of the file made of it, in points: `{"pages": [{"width", "height"}], "fields": [{"id", "page", "x", "y", "width", "height"}]}` — the page counted from nought, a cover not counted, a page of a PDF contract at its own size; what an application places a signature's box or a form's field by |
| `PUT /v1/docs/<doc>` `{"snapshot": "<base64>"}`, `GET /v1/docs/<doc>/snapshot` | a document made from one as a page's editor wrote it out (`view.snapshot()`), and a document handed over so (`{"snapshot": "<base64>"}`): for short texts the application keeps in its own tables and only reads here (the PHP kit's `read()`) |
| `PUT /v1/docs/<doc>` `{"import": <the old editor's JSON>}` | a document made from what the old editor stored — what CLM's Word and PDF importers still write. Answers `{"made": true, "left_out": {"<kind>": <times>}}`: what of the file had no place in the document. Never over a document that is stored; 422 for what is no such file. A contract that is a PDF is set on A4 unless the JSON's own `attrs` say `"pdfSheet": {"width": 612, "height": 792}` — points, from what the application keeps about the file's pages; where they are not all one size, also `"pdfSheets": [{"width": 842, "height": 595, "rotation": 0}, …]`, a page each in their order: such a page is shown whole, fitted to the sheet, and in a file made of the document it is as large as it was |
| `GET /v1/docs/<doc>/old` | the document as it stands, written out in the JSON the old editor stored documents as (`{"type": "doc", "attrs": {…}, "content": […]}`): for what of the application still reads contracts so — fields as `variable` nodes (those that float under `attrs.blockVariables`, with their page and their shares of it), clauses with their title and body, every block of text with the name it is known by as `attrs.id`, lists, tables, the looks of words. Any seat may ask. What the old shape has no place for — comments, notes, suggestions as such — is not in it; text stands as it does now, what a suggestion would take out included. 404 on a server that was given nothing to write documents so with (the PHP kit's `old()`) |
| `DELETE /v1/docs/<doc>` | the document taken away, once nobody is in it |
| `GET /v1/docs` | the documents stored, `{"documents": ["…"]}`; the pass is made out for `*` in the owner's seat |
| `GET /v1/docs/<doc>` | how it stands: `{"stored": true, "seq": 41, "people": [{"who": "…", "seat": "…"}], "writers": [{"actor": 100, "who": "…"}]}`; `seq` grows with every change; `writers` is everyone whose writing is in it — from the pages or by a command your side ran for them — by the number their writing carries: what a difference between versions tells as `actor`. Someone who only read is not among them |
| `GET /v1/docs/<doc>/versions`, `POST` there `{"name": "…"}` | saved versions listed, one saved |
| `POST /v1/docs/<doc>/restore` `{"seq": 7}` | the document made to read as that version did |
| `POST /v1/docs/<doc>/seats` `{"seat": "reader", "who": "<who>"}` | everyone the application names `who` — or, with no `who`, everyone who ever sat in the document — holds that seat from now on: those in the room are told and write no more than it allows, at once [0045]. Answers `{"moved": 3}` |

A new empty document needs no request: it comes into being when its room is first entered.
Errors are `{"error": "…"}` with 400 (cannot be read), 401 (the door), 404, 422 (refused).

To record a party's signature: sign a pass for `party:<name>`, then `run` `set-field` with the
field's `id` and the signature picture's address as `value`. The party's seat cannot touch anything
else, and neither can a request made in its name [0022].

## 5. What is not there yet

See [`remaining.md`](remaining.md) and "Not built yet" at the end of each ADR.

## Floating fields and page margins

Unless a physical sheet is specified, the block holding a floating field determines its page. Its coordinates
are offsets from that block. For a field with `page-relative` set to true, both are measured
from the top left of that sheet, in 1/64 point. The browser, PDF and Word writer use the
same origin. Dragging within the page changes the coordinates. Returning to inline text
clears the page anchor.

When importing an editable contract, a field explicitly placed in the bottom margin of
its declared page layout uses page coordinates. This keeps the signing area below the
body if line breaks change. The importer stores its physical page as `sheet-index`
(counted from zero). Two different signing areas therefore stay separate when text
from consecutive pages reflows onto one. When the original page no longer exists the
field is shown on its storage paragraph's page. A new copy or a drag across pages
takes its page from the new location. Word positions shapes relative to the page of
their paragraph, so its own repagination can change which physical sheet they occupy.
Ordinary in-body anchors, existing snapshots without the property and PDF page overlays
keep their existing behavior.
