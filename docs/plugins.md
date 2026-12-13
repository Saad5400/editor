# Adding to the editor: plugins and products

For someone who wants a feature the editor does not have, or an editor for something other than
contracts. Everything the editor can do is a plugin; the core knows no kind of node, no property
and no command by name.

## The idea

- A **plugin** is a Rust crate that depends on `ed-api` and nothing else of the engine (and on
  another plugin where it uses that plugin's names). It registers what it brings with a
  `Registrar`: kinds of node, attributes and properties, commands, questions, how its nodes look
  and are laid out, what it repairs.
- A **product** names the set of plugins that make one editor. `products/clm` is the contract
  editor: `plugins()` is the list, and beside it are that product's seats, its server and its
  browser build.
- Plugins are compiled in. There is no loading at run time, on purpose: the browser, the server
  and every user's page must hold exactly the same rules, or their documents drift apart.

## A plugin, whole

`plugins/rule` is the smallest real one — a line across the page — and shows most of what a plugin
does in ninety lines:

```rust
impl Plugin for Rule {
    fn id(&self) -> Name { Name::new("rule") }

    // Registered after the paragraph plugin: this one uses its node.
    fn requires(&self) -> Vec<Name> { vec![Name::new(paragraph::ID)] }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        // An attribute paragraphs may carry.
        let on = Scope::Only(vec![Name::new(paragraph::NODE)]);
        r.attr(AttrSpec { name: Name::new("rule"), value: ValueType::Bool, on })?;
        // When a block is split, the new half does not inherit it.
        r.stays_at_split(&Name::new("rule"));
        // How it looks: the layout of text asks every plugin what a block's settings mean.
        r.block_style(|node, style| {
            if is_rule(node) {
                style.ruled = Some(COLOR);
            }
        });
        // What the user can do.
        r.command(&Name::new("insert-rule"), |tx, _| insert(tx))?;
        // What is put right after every change, by anyone: text typed into a rule makes it a
        // paragraph again.
        r.normaliser(0, mend);
        Ok(())
    }
}
```

A command is a function over a transaction. It reads the document as it stands, makes changes
through the transaction, and says whether it did anything:

```rust
fn insert(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    let Some(here) = tx.head().and_then(|(node, _)| tx.doc().node(node)) else {
        return Ok(Applied::NotApplicable);          // no caret: nothing to do
    };
    let plain = kind_id(&Name::new(paragraph::NODE));
    let rule = tx.insert_node(plain, NodePos::After(here.id()))?;
    tx.set_attr(rule, key(), Some(AttrValue::Bool(true)))?;
    let after = tx.insert_node(plain, NodePos::After(rule))?;
    tx.place_caret(after, 0)?;
    Ok(Applied::Yes)
}
```

Everything the command pushed is one transaction: one step for undo, sent to the server as one,
refused as one if the user's seat may not make any part of it.

## What a plugin can register

| To | Call on the `Registrar` | An example |
| --- | --- | --- |
| add a kind of node | `node`, with what it holds and the groups it is in | `plugins/heading` |
| say how a node is laid out | `text_layout` for text in lines; `layout` for anything else | `plugins/paragraph`, `plugins/table` |
| add a setting of nodes or a look of text | `attr`, `prop` | `plugins/paragraph`, `plugins/marks` |
| say what settings and looks mean on the page | `block_style`, `text_style`, `node_text_style` | `plugins/marks` |
| let the user or the application do something | `command` | every plugin |
| act before another plugin's command | `before` (the first to say yes wins) | `plugins/list`: Tab in an item, `1.` and a space |
| let the application ask about the document | `answer` | `plugins/field`: `fields` |
| keep the document sound after any change | `normaliser`; `filter` to refuse a change | `plugins/table`, `plugins/document` |
| number things | `labels` | `plugins/list`, `plugins/clause` |
| draw on every page, or leave room on it | `furniture`, `room`, `stands`, `sheet` | `plugins/document`: heads, feet, margins |
| anchor something to text without changing it | `range` | `plugins/comment` |
| lay a colour behind text on everyone's pages | `lays_over` | `plugins/comment` |
| say what one user's view may fold away by a name, and what of it stays shown | `folds` (ADR 0064) | `plugins/clause` |
| be read into Word and PDF files | `grid`, `page_ends`, `title`, `leads` | `plugins/table`, `plugins/document`, `plugins/heading`, `plugins/marks` |
| be copied and pasted as what it is | `carries` for a block, `Object.carried` for an object in a line, both written with `ed_api::carried::write` | `plugins/clause`, `plugins/field` |
| stand in the middle of its line, not on the baseline | `Object.middle`: centred where a small letter's middle is, the line as tall above and below as it needs | `plugins/field` |
| keep state of its own beside the document | `state` | `tools/testkit` |

The doc comment on each of these in `crates/api/src/registry.rs` says exactly what it promises.

## Rules a plugin lives by

- **Names are the interface.** A node, attribute, property, command and question is known by its
  name; two plugins that register the same name are refused when the registry is built. Export
  your names as constants and document what a command takes above its constant: that comment is
  the reference the application's developers read.
- **Read nodes, never pages.** A plugin's functions are handed the document (or one node) and must
  answer from that alone. The same function runs in the browser and on the server and must give
  the same answer in both: no clock, no randomness, no floating point, no `HashMap` (its order
  differs between runs). The lints refuse most of this.
- **Never trust what is stored.** Another program, or another version of yours, may have written
  any value into an attribute. Clamp, check, and fall back: see how `plugins/table` reads a width.
- **No panics.** `unwrap`, `expect`, indexing and unchecked arithmetic are refused by the lints
  outside tests. A command that cannot go on returns `NotApplicable` or an error.
- **Test with the real thing.** `products/clm/tests/pages.rs` has a `World`: a document, an editor
  and pages with real fonts. Write the story of your feature there — do, look, undo — and then
  break your code once to see the test fail.

## Adding a plugin to the contract editor

1. `plugins/<name>/Cargo.toml` (copy `plugins/rule`'s) and `src/lib.rs`.
2. Add the crate to `members` and `[workspace.dependencies]` in the root `Cargo.toml`.
3. Add it to `LAYERS` in `tools/xtask/src/main.rs` with the crates it may depend on: the gate
   refuses a dependency that is not listed. A plugin depends on `ed-api`, and on other plugins
   only for their names.
4. Add it to `products/clm/Cargo.toml`, re-export it and put it in `plugins()` in
   `products/clm/src/lib.rs`. Its place in the list matters where two plugins have a say in the
   same thing: later style functions have the last word, earlier `before` hooks run first.
5. Write its test, an ADR in `docs/adr/` if it decides something, and run
   `cargo run -q -p ed-product-clm --example commands > docs/commands.md`.

## Another product

A product is three small things, all in `products/clm` to copy:

- `plugins()`: the list. Leave out fields and clauses and you have a plain document editor.
- An empty document (`blank()`), and — if you want seats — a `Policy` saying what each may do.
- Its builds: `products/clm/wasm-editor` is one line,
  `ed_bind_wasm::export!(plugins, blank, seated)`, and `products/clm/server/src/main.rs` puts
  `ed-bind-server`'s rooms on sockets with that product's printer and door.

The shell needs no change: it knows nothing of plugins. It sends the commands your toolbar names
and draws what the engine says.

## Changing how the editor looks or behaves in the browser

That is the shell, not a plugin: `shell/editor.js` (drawing, keys, mouse, touch), `shell/sync.js`
(the link to the server), `shell/mount.js` (what an application calls). They are plain modules
without a build step; change them and reload. A key that should run a command is one line in
`key()` in `editor.js`. Anything that changes *the document* belongs in a plugin instead, so that
the server and every other page agree about it.

### Answer positions

A query record about an inline object uses `Told { object: true, at: Some((node, offset)), .. }`.
A text position at the same offset uses `object: false`, including the start of a
paragraph that stores a floating field. Each can be on a different page. A record
about an entire node still uses `of`. The browser resolves coordinates and page
filters according to that distinction.
