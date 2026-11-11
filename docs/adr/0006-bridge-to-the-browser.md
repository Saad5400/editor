# 0006 — The bridge to the browser

Status: accepted, 2026-11-11. Source: `editor-study/study/06-rust-architecture.md` §3.6–3.7.

## Decisions

1. The bridge is two crates. `ed-bind-wasm` holds `Session`: plain Rust with no browser in it, taking
   bytes and giving bytes, tested like any other crate and again inside 32-bit wasm. A product's own crate
   (`products/clm/wasm-editor`) calls `ed_bind_wasm::export!` with its plugins, and that is the only place
   `wasm-bindgen` appears. `wasm-bindgen` is pinned to one exact version, the same as the tool that
   writes the JavaScript glue.
2. Few calls, none per command: `open`, `add_font`, `fall_back_to`, `dispatch`, `page`, `digests`,
   `overlay`, `outlines`, `picked_text`, `take_outbox`, `snapshot`, and `blank` for a new document.
3. Everything a user does goes through `dispatch`: one request holds any number of records (click, key
   move, command by name with arguments, undo, redo, more pages, a new sheet, commits from the server) and
   is answered once, with how things stand afterwards (what changed, how many pages, where the caret is)
   and one result per record. A record that is refused does not stop those after it; a request that
   cannot be read stops there and says so. The format is 32-bit little-endian words throughout, as the
   display list already is; it is written down at the top of `bindings/wasm/src/lib.rs`.
4. The shell draws; it decides nothing. A page arrives as a display list, the marks of caret and picked
   text as two more lists (under the content and over it), and each page has a digest so that the shell
   asks for a page's list only when it differs.
5. Glyphs are drawn from their outlines, read from the font by the engine (`Font::outline`, through the
   font reader the shaper already uses) and handed to the shell once per glyph in font units. The
   browser's own text drawing is not used, so the shapes on screen are those of the fonts the lines were
   measured with, on every machine.
6. What is made here for the server waits in an outbox (`take_outbox`); the engine never calls out.
7. The shell (`shell/`) is plain JavaScript modules with no build step: `wire.js` writes requests and
   reads replies and lists, `editor.js` shows the pages in the window on canvases and turns keys, the
   mouse, typed and pasted text into requests. Typed text arrives through an unseen text field kept at
   the caret, so that keyboards on phones and input methods have something to write into.
8. A new document's first ids come from a founder actor (`ed_product_clm::FOUNDER`) that no user is given.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1 | `LAYERS` (`ed-clm-wasm` is the only crate allowed `wasm-bindgen`); the `wasm32-unknown-unknown` check in `cargo xtask ci`; `unsafe_code = "forbid"` holds in both crates |
| 2, 3 | `bindings/wasm/tests/session.rs`: `typing_changes_the_document_the_page_and_the_caret`, `clicks_and_keys_move_the_caret_and_pick_text`, `commands_take_their_arguments_and_undo_takes_them_back`, `a_request_that_cannot_be_read_stops_there_and_says_so`, `a_new_sheet_makes_the_pages_again_and_pages_are_made_in_steps`, `a_document_that_cannot_be_read_is_not_opened` |
| 4 | the same tests read pages and marks back with `ed_display::decode` |
| 5 | `a_glyph_has_a_shape_to_draw_and_a_space_has_none`, `glyph_shapes_are_the_same_everywhere` (a digest of every glyph of both test fonts, the same natively and in wasm), `glyph_shapes_are_handed_out_by_font_and_glyph` |
| 6 | `two_users_see_each_others_typing_through_a_server` (two sessions and a sequencer, everything as bytes) |
| 7 | `cargo xtask web-test`: the built editor in a real browser, typed into, clicked, dragged over, pasted into and scrolled, with the ink on the canvas measured (`tools/web/test.py`) |

## Deviations from the study, recorded

- The study builds wasm with `panic=unwind` on a pinned nightly. Here the build is stable Rust and a panic
  ends the instance; the lints that forbid panicking calls, indexing and plain arithmetic stand in for
  it. The shell does not yet open a new instance after one has died.
- The study generates a TypeScript API from the registry. The shell is hand-written JavaScript and
  commands are run by name; nothing is generated yet.
- Requests are words in the engine's own format, not CBOR or MessagePack: there is no serde in the
  workspace and the display list already speaks words.
- Replies and pages are copied into new byte arrays, not read in place from the engine's memory.
- A page is drawn again whole when its content or its marks change; only the caret has a canvas of its
  own.

## Not built yet

A fresh instance after a panic, the generated TypeScript API and its version check, permissions at open
(every user is allowed everything), the transport to the server, what a toolbar needs to show the state
at the caret, text being composed shown before it is finished, touch selection handles, picking a word
by a double click, zoom and sheet changes after start, drawing only what changed, a size budget for the
wasm file (2.3 MB today, not compressed, not run through `wasm-opt`).
