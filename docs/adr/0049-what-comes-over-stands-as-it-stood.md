# 0049 — What comes over stands as it stood

Status: accepted, 2026-11-12. Source: measuring. The old editor's page of a contract was opened in a browser and asked where each block stands (`products/clm/import/examples/drift.rs` reads those measures); what came over was laid out and compared. Of 1,314 blocks of the measured contracts 112 stood on the page they had stood on, and a contract of 33 pages made 17: the import carried what the old documents *said* and nothing of what the old style sheet *gave* — and most of how a page looked was given, not said.

## Decisions

1. The import writes down what the old style sheet gave, on every block it makes, as that
   block's own settings — measured from the old page, not read off its style sheets, which say
   more than the page does:
   - text of fourteen pixels on lines of 1.714 of the text's size; in a table's cell twelve
     pixels on lines of 1.5; titles of 30, 20, 18 and 14 pixels on lines of 1.2, 1.4, 1.556 and
     1.429, and not bold unless their text said so; a clause's title of twenty pixels on 1.4;
   - sixteen pixels between paragraphs and between the items of lists; above and below titles
     what their level had (0/24, 32/16, 28/8, 20/8), the larger of two neighbours' rooms where
     both asked, and right under a title of the second to fourth level or a rule whatever the
     next block asked; a clause twelve pixels under what is before it, its body sixteen under
     its title, and forty-five and its neighbour's room under its body;
   - a table without room of its own, eleven pixels above and below what its cells hold; a
     cell of titles on grey with bold words;
   - the side the pages start at (ADR 0014, note of the same day).
2. For that the engine learnt what a web page can say and it could not, each a setting of a
   block like any other, with a command, for any document:
   - the height of lines as a share of the size of their text (`line-of-size`, thousandths;
     `Leading::OfSize`), beside the share of what the font asks for and the exact height;
   - the least a line is tall (`line-least`): a block's lines are never less than its own size
     asks for, however small its text;
   - the size of a block's text where the text says none (`text-size`): what an empty line is
     as large as and what is typed into it — text typed into a document that came over is of
     the size of the text around it;
   - text that says it is not bold (`bold` false), where its block's text is;
   - the room above and below a table and inside its cells (`table-space-before`,
     `table-space-after`, `table-pad-down`; `set-table-room`);
   - cells merged in the old editor itself (`rmMergeOrigin`, `rmColspan`, `rmRowspan`, with
     the cells lain over saying `rmMergedTo`) as merged cells, and columns that say their
     share of the table's room (`columnSize`) as wide as that share of the page's text;
   - the pictures that floated over the old page (`floatingImages`) as pictures that float from
     the first block, where its floating fields are; a picture kept under the name of a file
     (`src` a bare name of 36 letters) under the address `/media/<name>`, which the application
     answers where it hands pictures over; a picture written into the document as it is;
   - what a field that is chosen from may be filled with (`settings.options` → `field-choices`,
     what was written in by hand one more choice; several chosen with `|` between), and what a
     clause is for as one line of words (`clause-explanation`; with its looks it stays in
     `clause-data`);
   - a table that started at the other side than its page (`dir` on the table against the
     document's) as one that does (`table-side`: `other`; `set-table-side`): its first column
     at the far side, its cells as wide as they were; Word is told the same;
   - a table's rows each on one page (`table-rows-whole`, `set-rows-whole`): a row that does
     not fit what is left of a page starts the next, where a page can hold it; Word is told
     the same (`cantSplit`), and a Word file whose every row says so is read so;
   - the first block of a document stands as far under the top of its page as it asks to stand
     under a block (a block that starts a later page stands at the top, as before).
3. Nothing of this is the editor's own look: a new document is set as the plugins say, as
   before. Only what came over says these things, and says them in the open.
4. The measure is kept: `drift` is run over the measured contracts after a change to the import
   or to how blocks are laid out. On 2026-11-12, with fonts standing in for the contracts' own:
   746 of 1,314 blocks on their old page (767 since the tables that come over keep each row on
   one page, as the old editor did: `table-rows-whole`); a contract of clauses, four pages then and now, stands
   within a pixel of where it stood; a Word contract of 33 pages stands to the pixel until the
   first line that breaks elsewhere in another font. What is left is the fonts' (the contracts'
   own are not on this machine) and the things below.

## Enforced by

| Decision | Enforcing artifact |
| --- | --- |
| 1 | `blocks_stand_and_are_set_as_the_old_style_sheet_had_them`, `what_a_block_says_for_all_its_text_and_the_name_it_is_known_by_come_over`, `tables_and_pictures_come_over` in `products/clm/import/tests/import.rs` |
| 2 | `line_height_and_spacing_move_what_follows` in `products/clm/tests/pages.rs` |
| 4 | run by hand: `cargo run --release -p ed-clm-import --example drift -- …` |

## Not built yet

- A clause's title stays with its body here; the old editor let a page end between them. The
  thin line the old editor drew under each clause is not drawn.
- Lists: the old editor set an item 27 pixels in a level; here a level is 24 points.
- The room at the two sides of a cell (eight pixels there, five points here).
- The measured contracts are 20 of one workspace; the wider corpus is for Word and PDF files,
  which the old editor never showed.
