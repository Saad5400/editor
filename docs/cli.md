# editor-cli

`editor-cli` runs the editor on your back end, one request per process: a snapshot (or other
input) on standard input, the answer on standard output. Use it to make PDF and Word files, read
a document's text, HTML and fields, run a command on a stored document, or make a redacted copy,
without running the [server](collaboration.md). Any language that can start a process can use
it.

```bash
cargo build --release -p ed-bind-cli                 # target/release/editor-cli
editor-cli [--profile <name>] <verb> [--fonts <dir>] [--want a,b] < input > output
```

- **Exit codes**: `0` answered; `2` the input was refused (your request is wrong); `1` anything
  else. The reason is one line on standard error.
- **`--fonts <dir>`**: the font files, the same ones the browser gets. Needed by everything that
  lays a document out (PDF, Word, `places`).
- Snapshots travel as base64 inside JSON: `{"snapshot": "<base64>", …}`.
- The release build is a static Linux binary (`x86_64-unknown-linux-musl`): copy it into any
  image.

## Verbs

| Verb | Input | Answer |
| --- | --- | --- |
| `read --want …` | a snapshot's raw bytes | `{…wanted}` |
| `print pdf` / `print docx` | `{"snapshot", …options}` | the file |
| `run` | `{"snapshot", "command", "args", "actor", "suggest"}` | the snapshot after the command |
| `outsider` | `{"snapshot", "values"}` | the snapshot to hand to someone outside your organisation |
| `replace-blocks` | `{"snapshot", "from", "blocks": [name, …]}` | `{"snapshot", …wanted}`: the named blocks taken from `from` (another snapshot) |
| `import` | another editor's document, when the profile reads one | `{"snapshot", "left_out", …wanted}` |

**`--want`** names what to answer: `text`, `html`, `places` (where fields stand on the PDF's
pages, in points), or any question a plugin answers (`fields`, `images`, `clauses`, `blocks`,
`comments`, …), each as its records.

### read

```bash
editor-cli read --want text,fields < contract.snapshot
# {"text": "Service agreement\n…", "fields": [{"id": "buyer", "name": "Buyer", …}]}
```

### print

The options are those of the server's `POST …/pdf` ([Word and PDF](files.md#making-a-pdf-or-word-file)):
`pictures`, `clean`, `as_before`, `values`, `appendix`, `title`, `author`, `cover`, `backdrop`.

```bash
jq -n --arg s "$(base64 -w0 contract.snapshot)" '{snapshot: $s, clean: true, title: "Lease"}' \
  | editor-cli print pdf --fonts ./fonts > lease.pdf
```

### run

Runs one plugin command on the document, as the given `actor` (a number that names the writer,
kept with what it writes; `suggest: true` records it as a suggestion), and answers the new
snapshot. The same commands as `view.run` ([Commands](commands.md)).

```bash
jq -n --arg s "$(base64 -w0 doc.snapshot)" \
  '{snapshot: $s, command: "set-field", args: {id: "buyer", value: "Acme Ltd"}, actor: 7, suggest: false}' \
  | editor-cli run > answer.json
```

### outsider

Makes the copy you give to someone who must not see your internal work: fields filled from
`values` (by field name: a string, or `null` to empty it), open
suggestions left out, clauses that were left removed, every comment and range removed, and
deleted text purged. It fails closed: if anything of that kind would remain, the request is
refused rather than answered.

### replace-blocks

Writes the named blocks (by `ref` or id) from `from` into `snapshot`, as one change by the
application's own actor: a block both have takes `from`'s content, one only `from` has is added,
one only `snapshot` has is removed. Nothing else changes, so comments and suggestions elsewhere
stay. A block named in neither is refused.

## Profiles

A **profile** is what one application adds to the generic program: its plugins, another
editor's format to read and write, and what its outsiders' copy is filled with (`Profile` in
`bindings/cli/src/profile.rs`). Choose one per request with `--profile <name>`:

- **`standard`** (the default): every generic plugin, snapshots only. No `import`.
- **`clm`** (only in a build with `--features clm`): CLM's earlier (Tiptap) editor JSON.
  `import` reads it into a snapshot with `left_out` counting what had no place;
  `--want old` writes it back out; `replace-blocks` also takes `old` (that JSON) in place of
  `from`; `outsider` values may also be `{"value", "reference_id"}`.

To add a profile for your own product, implement `Profile` next to the others and select it
behind a cargo feature, as `clm` is.

Decisions and tests: [ADR 0075](adr/0075-the-application-runs-the-editor-as-a-program.md).
