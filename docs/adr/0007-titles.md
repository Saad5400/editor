# 0007 — Titles, and the kind of block that follows a kind

Status: accepted, 2026-11-11. Source: the design study (not published), file `06-rust-architecture.md` §3.1.

## Decisions

1. A title is a node kind of its own (`heading`) in the groups `block` and `text-block`, with a level
   from 1 to 6 in an attribute only titles may carry. Being a text block it takes every setting of the
   paragraph plugin (alignment, direction, indents, spacing) without either plugin naming the other's
   attributes.
2. A title's look is said the way any look is: the kind starts bold, kept with the block after it, with
   12 points above and 6 below; its level gives the text size. Whatever number is stored as the level,
   layout reads the nearest of the six. Settings on the block and looks on its text have the last word.
3. One command, `set-heading`, turns the caret's block into a title of a level, or with no level into a
   paragraph again. It touches paragraphs and titles only.
4. What kind an empty block split off the end of a block has is said by the plugin of the kind split
   (`Registrar::followed_by`, `Schema::follower`): a paragraph after a title. The editing plugin, which
   knows neither, changes the kind and clears the attributes the new kind may not carry
   (`Schema::admits_attr`). The first plugin to speak for a kind is heard; a kind nobody registered
   cannot follow.

5. A command on blocks acts on every block of text that what is picked reaches into (`Tx::blocks`); one
   on text acts on every stretch picked (`Tx::spans`), in whatever blocks. A block the picked text only
   touches the start of is not one of the blocks. A look is taken away only when all the picked text has
   it; a list kind only when every picked block is of it.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 3 | `only_a_paragraph_or_a_title_becomes_the_other`; `LAYERS` (`ed-plugin-heading` may use `ed-api` and the paragraph plugin's names) |
| 2 | `a_title_is_larger_stands_apart_and_stays_with_its_text`; titles are among the random settings of `real_pages_after_edits_equal_pages_from_nothing` |
| 3, 4 | `a_title_is_set_larger_and_the_block_after_it_is_a_paragraph_again` (through the bridge, with undo) |
| 4 | `the_kind_that_follows_a_kind_is_one_somebody_registered_and_the_first_word_stands` |

| 5 | `a_look_is_given_to_all_the_text_picked_over_several_blocks`, `a_setting_is_given_to_every_block_picked`, `a_list_is_made_of_every_block_picked` |

All in `products/clm/tests/pages.rs` and `bindings/wasm/tests/session.rs`.

## Not built yet

Numbered titles (lists are in ADR 0008), an outline, a title's level changed by a key, styles a user defines.
