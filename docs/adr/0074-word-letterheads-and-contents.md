# 0074 — A Word file's letterhead and table of contents

A Word file's letterhead is pictures at the head or the foot of its pages that lie under the text,
counted from the sheet's corner: a picture the size of the sheet on the first page's head, a band
at the bottom of every foot, a watermark in the middle. Its table of contents is a field whose
lines Word wrote when the file was last told to, with the pages it found then. Both came in dead:
the pictures in their lines, at the top of the head; the contents as words with old numbers.

## Decision

1. A picture may float from the sheet's corner (`image-page`) and lie under the text of its page
   (`image-behind`), both only with `image-x` and `image-y`. The layout gives a payload `under`,
   called for every fragment and every pinned object of a page before any is painted, as `over`
   is called after all; a floating object that is behind is drawn there and nowhere else. The
   PDF and the browser draw the page's list, so both have it; Word is written `behindDoc="1"` and
   `relativeFrom="page"`. `paste` takes `x`, `y`, `page`, `behind` and `wrap` for a picture, as
   `set-image-place` and `set-image-wrap` check them.
2. No plugin and no backdrop of the application's (ADR 0032) carry it: the letterhead is the
   document's own, written in its head and foot, where an editor can see, move and remove it.
3. The reader (`shell/docx.js`) places what Word anchors at the head or the foot, under the text
   or over it with nothing round it, from the sheet's corner: by a length or a side of the page,
   the margins or the paragraph. A watermark Word draws as a shape (`v:shape` with a picture) is
   read so; the sheet's colour or picture (`w:background`) is a picture the size of the sheet at
   the head of every page, the first's too.
4. The lines of Word's table of contents (a `TOC` field, simple or not, in a block Word marks as
   contents or not; else the `toc N` styles) are named `contents-0`, `contents-1`, … as
   `view.contents()` names its own, through `paste`'s `N.ref`; `bringWord` then calls
   `view.contents()`, which writes them again from the document's titles and pages and keeps
   Word's tabs and indents. From then on it is this editor's list, brought up to date when asked.
5. What the file has that is still not brought is told by name in `bringWord`'s `left`: a picture
   Word fades (`faded-picture`), a watermark of words (`text-watermark`), another shape (`shape`),
   a sheet picture Word tiles (`tiled-background`, drawn once over the sheet). Heads and feet of
   even pages (`even-page-ends`) have been brought since ADR 0077.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1 | `a_letterhead_brought_into_the_head_lies_behind_the_text_from_the_sheet_s_corner` in `products/clm/tests/pages.rs`; `pictures_are_carried_in_the_file` in `crates/docx/tests/file.rs` |
| 3, 4, 5 | `word_contents_and_ends_checks` in `tools/web/test.py`, over the files `tools/web/word_files.py` writes |
| 4 | `content_brought_from_elsewhere_goes_in_with_its_looks_and_kinds` (a block's `ref`) |

## Not built yet

- A picture keeps its own shape inside its box (ADR 0072): one Word stretches to another shape
  is drawn smaller, in the middle of its box.
- Fading, a watermark of words, Word's links from a line of the contents to its title.
- A level range (`\o "1-3"`) other than all titles. Contents are brought up to date after
  every change of the user's since ADR 0078.
