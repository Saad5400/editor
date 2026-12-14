# Writing a plugin

Everything the editor can do is a plugin. To add a kind of block, a text style, a command or a
question, you write a small Rust crate and build the editor with it. This page builds one from
scratch: a **callout** paragraph (a tinted box with a bar down its side) and a **term** mark
(defined terms shown bold and blue), with commands for both and a question that lists callouts.

If you only need new buttons or menu entries that combine existing commands, you do not need a
plugin: see [Customising](customising.md).

## How plugins work

- A plugin is a crate that depends on `ed-api` (and on another plugin when it uses that plugin's
  names). It implements `Plugin` and registers what it brings with a `Registrar`.
- Everything is known **by name**: nodes, attributes, properties, commands, questions. Two
  plugins that register the same name fail when the registry is built.
- A **product** is the list of plugins one editor is built with (`products/clm` is the default).
  Plugins are compiled in; there is no run-time loading, so every browser, the server and the
  CLI apply the same rules.
- The same plugin code runs in the browser (wasm) and natively on the server. That is why it must
  be deterministic: no clock, no randomness, no floats, no `HashMap` iteration order.

## The plugin, whole

`Cargo.toml`:

```toml
[package]
name = "my-plugin-callout"
version = "0.1.0"
edition = "2024"

[dependencies]
ed-api = { git = "https://github.com/Saad5400/editor" }
ed-plugin-paragraph = { git = "https://github.com/Saad5400/editor" }
```

`src/lib.rs` (compiled against `main` when this page was written):

```rust
use std::sync::Arc;

use ed_api::display::Color;
use ed_api::model::AttrValue;
use ed_api::{
    Applied, Args, AttrSpec, CommandError, Name, Plugin, PropSpec, RegisterError, Registrar, Scope, Told,
    Tx, ValueType, attr_key, prop_key, text_nodes,
};
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "callout";
pub const CALLOUT: &str = "callout";
pub const TERM: &str = "term";
/// Make the caret's paragraph a callout, or a plain paragraph again.
pub const TOGGLE_CALLOUT: &str = "toggle-callout";
/// Mark the picked words as a defined term, or unmark them.
pub const TOGGLE_TERM: &str = "toggle-term";
/// Every callout: `text`, and where it stands on the pages.
pub const CALLOUTS: &str = "callouts";

pub struct Callout;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Callout)
}

fn is_callout(node: &ed_api::model::Node) -> bool {
    node.attr(attr_key(&Name::new(CALLOUT))) == Some(&AttrValue::Bool(true))
}

fn toggle_callout(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    let Some(node) = tx.head().and_then(|(id, _)| tx.doc().node(id)) else {
        return Ok(Applied::NotApplicable);
    };
    let value = (!is_callout(&node)).then_some(AttrValue::Bool(true));
    tx.set_attr(node.id(), attr_key(&Name::new(CALLOUT)), value)?;
    Ok(Applied::Yes)
}

fn toggle_term(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    let spans: Vec<_> = tx.spans().into_iter().filter(|(_, from, to)| to > from).collect();
    if spans.is_empty() {
        return Ok(Applied::NotApplicable);
    }
    let key = prop_key(&Name::new(TERM), true);
    for (node, from, to) in spans {
        tx.set_props(node, from, to, vec![(key, Some(AttrValue::Bool(true)))])?;
    }
    Ok(Applied::Yes)
}

fn callouts(doc: &ed_api::model::Document, _: &Args) -> Vec<Told> {
    text_nodes(doc)
        .into_iter()
        .filter(|id| doc.node(*id).is_some_and(|node| node.is_live() && is_callout(&node)))
        .map(|id| {
            let text = doc.text(id).unwrap_or_default();
            Told { at: Some((id, 0)), ..Told::from(Args::new().with("text", AttrValue::Str(Arc::from(text))))}
        })
        .collect()
}

impl Plugin for Callout {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(paragraph::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let on = Scope::Only(vec![Name::new(paragraph::NODE)]);
        r.attr(AttrSpec { name: Name::new(CALLOUT), value: ValueType::Bool, on })?;
        r.prop(PropSpec { name: Name::new(TERM), value: ValueType::Bool, inherits: true, on: Scope::Everywhere })?;
        r.block_style(|node, style| {
            if is_callout(node) {
                style.fill = Some(Color(0xFFF4_E5FF));
                style.barred = Some((Color(0xF08C_00FF), ed_api::base::Au(0)));
            }
        });
        r.text_style(|props, style| {
            if props.get(prop_key(&Name::new(TERM), true)) == Some(&AttrValue::Bool(true)) {
                style.bold = true;
                style.color = Color(0x1C7E_D6FF);
            }
        });
        r.command(&Name::new(TOGGLE_CALLOUT), |tx, _| toggle_callout(tx))?;
        r.command(&Name::new(TOGGLE_TERM), |tx, _| toggle_term(tx))?;
        r.answer(&Name::new(CALLOUTS), callouts)?;
        Ok(())
    }
}
```

What each part does:

- **`attr`** adds a block attribute (here only on paragraphs). **`prop`** adds a text property;
  `inherits: true` means text typed next to it carries it on, like bold.
- **`block_style`** and **`text_style`** say what they look like. Layout calls every plugin's
  style functions for every block and stretch of text; later plugins have the last word.
- **`command`** is a function over a transaction `Tx`. It reads the document (`tx.doc()`), the
  caret (`tx.head()`) or selection (`tx.spans()`), changes it through `tx`, and answers
  `Applied::Yes` or `Applied::NotApplicable`. Everything it does is one transaction: one undo
  step, sent to the server as one, refused as one if the user's role does not allow part of it.
- **`answer`** is a question. A `Told` record with `at` gets `page`, `x`, `y`, `width`, `height`
  added by the layout, so the browser can place things beside it.

A real example of each: `plugins/rule` (90 lines, the smallest), `plugins/marks` (text
properties), `plugins/table` (its own layout), `plugins/field` (inline objects),
`plugins/comment` (ranges over text).

## Build an editor with it

Make a product crate that lists your plugins next to the standard ones, and a wasm crate that
exports it:

```rust
// my-editor-wasm/src/lib.rs   (crate-type = ["cdylib", "rlib"])
use std::sync::Arc;

use ed_api::Plugin;

pub fn plugins() -> Vec<Arc<dyn Plugin>> {
    let mut all = ed_product_clm::plugins();
    all.push(my_plugin_callout::plugin());
    all
}

ed_bind_wasm::export!(plugins, ed_product_clm::blank, ed_product_clm::blank_by, ed_product_clm::seated);
```

The four arguments are: the plugin list, a blank document, a blank document started by a given
writer, and the access policy for a role name. Here the last three are reused from the default
product; write your own `seated` to define other roles (see `products/clm/src/lib.rs`). Depend on
`wasm-bindgen = "=0.2.130"` (the version the shell is built with).

Build it for the browser. `shell/mount.js` imports `./pkg/ed_clm_wasm.js`, so keep that file
name:

```bash
cargo build --release --target wasm32-unknown-unknown -p my-editor-wasm
wasm-bindgen --target web --out-dir shell/pkg --out-name ed_clm_wasm \
    target/wasm32-unknown-unknown/release/my_editor_wasm.wasm
wasm-opt -Oz shell/pkg/ed_clm_wasm_bg.wasm -o shell/pkg/ed_clm_wasm_bg.wasm   # optional, −20 %
```

Then use it like any built-in feature:

```js
view.run('toggle-callout');
view.ask('callouts');                          // [{ text, page, x, y, width, height }]
toolbar(view, bar, { items: [...STANDARD, '|', {
    name: 'term', label: 'Term', run: (v) => v.run('toggle-term'), can: (v) => v.can('toggle-term'),
}] });
```

If you also run the server or `editor-cli`, build them from the same plugin list, or they will
refuse (or mis-draw) what your plugin writes.

## What a plugin can register

| To | `Registrar` method | See |
| --- | --- | --- |
| add a kind of node | `node` (content and groups) | `plugins/heading` |
| lay a node out | `text_layout` for text in lines, `layout` for anything else | `plugins/paragraph`, `plugins/table` |
| add a block attribute or a text property | `attr`, `prop` | `plugins/paragraph`, `plugins/marks` |
| say how they look | `block_style`, `text_style`, `node_text_style` | `plugins/marks` |
| add a command | `command` | every plugin |
| act before another plugin's command | `before` (first to answer `Yes` wins) | `plugins/list`: Tab, `1.` + space |
| answer a question | `answer` | `plugins/field` |
| keep the document valid after any change | `normaliser`; `filter` refuses a change | `plugins/table`, `plugins/document` |
| number things | `labels` | `plugins/list`, `plugins/clause` |
| draw on every page, or reserve room on it | `furniture`, `room`, `stands`, `sheet` | `plugins/document` |
| anchor something to text | `range`; `lays_over` to colour it | `plugins/comment` |
| let one user fold content away | `folds` | `plugins/clause` |
| feed Word and PDF output | `grid`, `page_ends`, `title`, `leads` | `plugins/table`, `plugins/heading` |
| copy and paste as itself | `carries` | `plugins/clause`, `plugins/field` |
| keep state beside the document | `state` | `tools/testkit` |

The doc comment on each method in `crates/api/src/registry.rs` says exactly what it promises.

## Rules a plugin lives by

- **Names are the interface.** Export them as constants and document each command's arguments
  in a doc comment above its constant: [Commands](commands.md) points readers there.
- **Answer from the document alone.** Same input, same output, in the browser and on the server.
- **Never trust stored values.** Another program or version may have written anything into an
  attribute: clamp, check, fall back (see how `plugins/table` reads a width).
- **No panics.** `unwrap`, `expect`, indexing and unchecked arithmetic are lint errors outside
  tests. Return `NotApplicable` or an error instead.
- **Test the story.** `products/clm/tests/pages.rs` has a `World` (a document, an editor and
  pages with real fonts) to write a feature's test as a story: do, look, undo. Then break your
  code once and watch the test fail.

## Adding a plugin to this repository

1. `plugins/<name>/` with `Cargo.toml` (copy `plugins/rule`) and `src/lib.rs`.
2. Add it to `members` and `[workspace.dependencies]` in the root `Cargo.toml`.
3. Add it to `LAYERS` in `tools/xtask/src/main.rs` with what it may depend on.
4. Add it to `plugins()` in `products/clm/src/lib.rs`. Order matters: later style functions win,
   earlier `before` hooks run first.
5. Write its test, an ADR if it decides something, and regenerate the command list:
   `cargo run -q -p ed-product-clm --example commands > docs/commands.md`.

## The browser side is not a plugin

Changing how the editor behaves in the browser (drawing, keys, mouse) is the shell:
`shell/editor.js`, `shell/mount.js`. They are plain modules: edit and reload. Anything that
changes the **document** belongs in a plugin, so the server and every other page agree.

A question's record about an inline object uses `Told { object: true, at: Some((node, offset)), .. }`;
a text position at the same offset uses `object: false`; a record about a whole node uses `of`.
The browser resolves page and coordinates from that.
