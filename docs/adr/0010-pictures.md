# 0010 — Pictures in a line

Status: accepted, 2026-11-11. Source: the design study (not published), file `10-core-model-spec.md` (inline atoms need no
new model part), `03-text-stack-and-arabic.md` §3.3.1 (inline objects).

## Decisions

1. A picture is one character of its block's text, the object replacement character, carrying three
   properties that typed text does not take over: where the picture is fetched from, its width and its
   height. So a caret stands beside it, and it is picked, erased, moved, locked and suggested as a
   letter is, with nothing new in the model.
2. The text engine knows objects, not pictures: a style can say that each character of its stretch is an
   object of a width and a height standing on the baseline (`Style::object`). Such a stretch is not
   shaped and has no glyphs; its line is at least as tall above the baseline as the object.
3. The engine never sees a picture's bytes. A page's display list names each picture by its address
   (`Item::Image`), written once per list; the shell fetches it and draws the pages again when it
   arrives, showing a grey box until then.
4. A picture is fetched only from the web (`https://`, `http://`) or from the server the editor came
   from (an address starting with one `/`). The command refuses anything else; anything else that is
   stored all the same is not an object and is fetched by nobody, and the shell checks again.
5. Whatever is stored, a picture has a size between one point and four thousand a side; in a line it is
   set no wider than the line, keeping its shape.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1, 2 | `a_picture_is_a_character_of_its_line_and_stands_on_the_baseline` |
| 3 | `crates/display/tests/wire.rs` (pictures among the random items; the bytes of a small list are fixed); two checks in `cargo xtask web-test` with a picture fetched in a real browser |
| 4, 5 | `a_picture_is_fetched_only_from_where_one_can_be_and_has_a_size_that_makes_sense`, `a_picture_wider_than_its_line_is_set_as_wide_as_the_line_and_keeps_its_shape` |

Pictures are put into the random documents of `real_pages_after_edits_equal_pages_from_nothing`.

## Not built yet

Pictures that stand beside the text with the text flowing round them, a picture picked by a click and
resized by its corners, uploading, a text read out in place of a picture, a picture taller than a page
(it goes on a page by itself and is drawn over the margin), cropping and turning.
