# Using the editor

For someone who puts the editor on a page and makes a toolbar, panels and saving around it. The
server's flags, the passes and the HTTP calls are in [`hosting.md`](hosting.md); this page is the
browser side and the way to think about it.

## How it is put together

- The **engine** is one WebAssembly file (`shell/pkg`, made by `cargo xtask web`). It holds the
  document, lays it out on pages, and decides everything: what a key does, where the caret stands,
  what a page draws.
- The **shell** (`shell/*.js`) is plain JavaScript modules with no dependencies. It draws the pages
  the engine describes on canvases, hands it keys, clicks and touches, and talks to the server.
- Your **application** draws everything around the pages: toolbar, side panels, dialogs. It tells
  the editor what to do with *commands* and learns about the document with *questions*.

There is no HTML document under the pages: the text is not in the DOM. Anything you want to know
about the document, you ask the engine.

## The editor on a page

```html
<div id="host" style="height: 100vh"></div>
<script type="module">
    import { mount } from './shell/mount.js';

    const { view, link, seat } = await mount(document.getElementById('host'), {
        // The fonts pages are set in. Those that say `fallback: true` — or else the first family —
        // are where letters are looked for that a text's own family does not have, and are
        // fetched at once with the families the document names; the rest only once the document
        // names them (`loadFonts: 'all'` fetches every one at the start). The small program, the
        // room and these fonts are asked for together; `view.started` says what each took.
        fonts: [
            { family: 'amiri', url: '/fonts/Amiri-Regular.ttf' },
            { family: 'amiri', url: '/fonts/Amiri-Bold.ttf', bold: true },
        ],
        // For a document the server keeps; leave these out for a document of the page alone.
        server: 'wss://editor.example.com',
        doc: 'contract-7',
        pass: () => fetch('/editor-pass/contract-7').then((answer) => answer.text()),
        who: 'Ann',                          // the name this user's suggestions are made under
        names: (who) => displayNameOf(who),  // the name shown over another user's caret
    });
</script>
```

Or, without calling anything, as an element — what a page written in Vue, React or plain HTML
puts in its markup (`shell/element.js`; its attributes, properties and events are written at the
top of that file):

```html
<script type="module" src="./shell/element.js"></script>
<ed-editor server="wss://editor.example.com" doc="contract-7" pass-url="/editor-pass/contract-7"
           who="Ann" fonts='[{"family":"amiri","url":"/fonts/Amiri-Regular.ttf"}]'></ed-editor>
```

`host` must be an element that has a height and may scroll. `view` is the editor, `link` the
connection to the server (nothing for a document of the page alone), `seat` what the server lets
this user do.

The same fonts must be on the server (its fonts directory), or the PDF it makes breaks its lines
elsewhere than the screen does.

A family needs no bold or italic file to show bold and italic text. Where a family has none —
one regular `.ttf` — its bold is that file drawn heavier and its italic that file leaning, on
the screen and in the PDF alike, as a browser does it; the letters are as wide as the regular
ones, so no line breaks elsewhere. A bold or italic file of the family's own, or the bold weight
of a file of many weights (`boldWeight`), is used where there is one. `view.families` lists the
families the page gave, in their order.

## Commands: telling the editor what to do

```js
view.run('toggle-bold');
view.run('set-heading', { level: 2 });
view.run('toggle-list', { kind: 'decimal' });
view.run('insert-table', { rows: 3, cols: 2 });
view.run('set-align', { value: 'center' });
view.run('set-link', { value: 'https://example.com' });
view.run('insert-field', { id: 'buyer', name: 'Buyer', type: 'text', width: 150 * 64, height: 18 * 64 });
view.run('set-field', { id: 'buyer', value: 'Acme Ltd' });
```

- A field is a box of the size it says while it is empty, and when a party fills it (`party`),
  when it floats, or when it is taller than a line. One its writer filled — no party, one line
  tall — stands in its line as the words it was filled with: they go on over lines with the text
  around them, with the colour of a filled field behind them. `ask('fields')` says `flows` of
  such a one, tells where its words start, and in `lines` the room they take on each further
  line (`x y width height`, `;` between).
- A field may have a colour of its own: `view.run('set-field', { id, tint: 0xA5D8FFFF })` — or
  `tint` on `insert-field` — fills its box with that colour, waiting or filled, in place of the
  usual ones: colour each field by who fills it. `tint: null` gives it the usual colours again;
  `ask('fields')` says each field's `tint`, and a copied field keeps it. The file to sign
  (`clean`) is without the colour all the same, and without the name of a field nobody filled.
  The old editor's JSON knows no such colour: set it again after bringing a document over.
- A command acts on the caret or on what is picked, unless it names its target (`id`, `ref`).
- Arguments are words, whole numbers, `true`/`false`, or `null` to take a setting away. Lengths
  are whole numbers of 1/64 point: 12 points is `12 * 64`. Colours are `0xRRGGBBAA`.
- `view.run` answers what happened; a command that has nothing to do here does nothing, and one
  that is refused (a bad argument, a seat that may not) leaves the document as it was.
- Every command is one step for undo (`view.undo()`, `view.redo()`).

All of them, by plugin: [`commands.md`](commands.md). What each takes is written above its
name's constant in the plugin's source, for example `SET_FIELD` in `plugins/field/src/lib.rs`.

## Questions: learning about the document

```js
view.fieldPositions();                   // ids, revision, float flags and geometry for rendering
view.ask('fields');                      // every field, with where its box stands
view.ask('fields', { waiting: true });   // those the document waits for before it is signed
view.ask('suggestions');                 // open suggestions: who, what they wrote, what they would take out
view.ask('titles');                      // the outline: each title's level, text, number, page and place
view.ask('comments');
view.blockPositions();                   // ids, kinds, UTF-16 lengths, start carets and frames without the text
view.blockPositions('clause-title');     // also the end caret of each clause title, where laid out
view.ask('blocks', { ref: 'opening' });  // a block your application knows by a name
view.ask('blocks')[0].id;                // every block has an id of its own, good wherever a `ref` is asked for
view.ask('blocks', { ref: 'opening', offset: 12 }); // where a place inside that block stands
view.ask('fonts');                       // the families the text says it is set in: have their fonts
await view.whenComplete();               // every page is made: the places above are all there
view.ask('cells', { 'on-page': 3 });    // any question, of one page only: what stands on it, each with its `index` among all
```

An answer is an array of records. Where a record is about a place in the text it carries `page`,
`x`, `y`, `width`, `height` (1/64 point from the sheet's top left corner), so a panel beside the
pages can line up with what it is about.

## A toolbar

`view.look()` says what the caret's place or the picked text has: `{ canUndo, canRedo, props,
mixed, attrs, seen }`. `props` are looks of text (`bold`, `italic`, `size`, `color`, `link`, …), `attrs`
settings of the block (`align`, `dir`, `list`, `level`, …), `mixed` the looks that only part of
what is picked has. `seen` is how the text is seen, its block's look and its own together —
`{ bold, italic, underline, strike }`, each `true`, `false` or `null` where part is so: a title's
text is seen bold though it says nothing of it, and text that says it is not bold is seen plain.
Light a button by `seen`; `toggle-bold` and the others go by it too (seen bold, made plain; seen
plain, made bold), whatever the text says itself. `view.onChange(listener)` calls you whenever anything changed; light your
buttons there.

You need not make one. A bar is ready:

```html
<ed-editor toolbar fonts='[…]'></ed-editor>
<ed-editor toolbar="bold italic underline | bullets numbers | undo redo" lang="en"></ed-editor>
```

or, beside a view you mounted yourself:

```js
import { toolbar, STANDARD } from './shell/toolbar.js';

const bar = toolbar(view, document.getElementById('bar'), {
    items: [...STANDARD, '|', {
        name: 'party-signature',
        label: 'توقيع الطرف',
        run: (view) => view.run('insert-field', { id: crypto.randomUUID(), name: 'توقيع', type: 'signature', width: 9600, height: 3840 }),
    }],
    words: { bold: 'غامق' },
    fonts: ['amiri', 'crimson'],
});
```

On a screen narrower than 640 pixels the bar is one row that is drawn through sideways, with
its boxes whole in the window; `rows: 'wrap'` keeps it in rows there, `rows: 'scroll'` makes it
that one row everywhere.

`rows: 'one'` (on the element: `toolbar-rows="one"`) keeps the bar to one row at any width and
drops nothing: the items its width has no room for stand behind a button at the bar's end (⋯,
`more` among the words) that opens a small box holding them, in their order. They are the very
items — a list, a colour, a picture's file, a button lit while it is on — and do there what they
do in the bar. The box follows the window as it is made wider or narrower, stays inside it
whichever way the page reads, and closes at Escape or a press outside it. From the keys the
button is the bar's last stop: Enter or the arrow down opens the box and goes into it, the
arrows walk it, Escape comes back to the button.

- **Ready items**: `undo`, `redo`, `block` (paragraph or a title of one of six levels), `font`
  (the families the page gave — `fonts` in the options, else `view.families` — showing the family
  of the caret's text), `size`, `line`, `zoom` (how large the pages are shown, with the window's
  width and a whole page among its entries), `find`, `bold`, `italic`,
  `underline`, `strike`, `code`, `superscript`, `subscript`, `color`, `highlight`, `link`,
  `align-start`, `align-center`, `align-end`, `align-justify`, `rtl`, `ltr`, `bullets`, `numbers`,
  `legal`, `indent`, `outdent`, `quote`, `rule`, `table`, `picture`; `'|'` is a gap. Without
  `items` the bar holds `STANDARD`. A list shows what is so now also where that is none of its
  entries: a size of 13, a line spacing of 1.2, pages at 87% after they were fitted to the window.
  `find` opens the bar that looks for words with the keys in its box and, where the user may
  write, the line to replace by — as Ctrl/⌘+H does.
- **An item of your own**: `{ name, label, title?, run(view, value), on?(look), can?(view, look) }`
  is a button — lit while `on` answers `true`, grey while `can` answers `false`. With `options:
  [[value, words], …]` it is a list to choose from (`on` answers the value shown, `run` is handed
  the one chosen); with `input: 'color'` a colour (`run` is handed its four bytes, `null` to take
  it off).
- **Words**: Arabic or English by the page's `lang` (or `lang` in the options); `words` replaces
  any, by item name.
- **Look**: the bar is plain elements under the class `ed-bar`; its colours and sizes are the CSS
  variables `--ed-bar-back`, `--ed-bar-ink`, `--ed-bar-line`, `--ed-bar-hover`, `--ed-bar-on`,
  `--ed-bar-on-line`, `--ed-bar-field`, `--ed-bar-focus`, `--ed-bar-size`, `--ed-bar-round`,
  `--ed-bar-gap`, `--ed-bar-pad`, `--ed-bar-font`. Set them on any element around it — a dark
  theme is six lines.
- The bar never takes the keyboard from the pages, greys itself in a document shown to be read
  only, is walked by the arrow keys, and names every button for a screen reader.
- `bar.refresh()` shows the state again after something of yours changed; `bar.destroy()` takes it
  away. On the element the bar is `element.bar`; `element.tools` and `element.toolWords` are the
  `items` and `words` above.

`shell/index.html` is a larger hand-made bar, to copy from where you want your own.

## Menus on the pages

```html
<ed-editor toolbar menus></ed-editor>
```

```js
import { menus, SLASH } from './shell/menus.js';

const menu = menus(view, {
    picked: ['bold', 'italic', 'link'],
    slash: [...SLASH, '|', { name: 'party-name', label: 'حقل اسم الطرف', run: (view) => view.run('insert-field', { id: crypto.randomUUID(), name: 'اسم الطرف', type: 'text', width: 9600, height: 1152 }) }],
    context: false,
});
```

- **Over text picked with the mouse** a small bar (`picked`: names of toolbar items, or items
  of your own as the toolbar takes them). It comes when the button is let go and goes with what
  is picked. It stands under what is picked, clear of its lines and the line above; over it
  where the window has no room below; and always in the window.
- **At a `/` typed where a block starts** a list of things to put in (`slash`). What is typed
  after the sign narrows it, the arrows walk it, Enter or a click takes one — the sign and what
  followed it go first — and Escape leaves the sign a sign.
- **At a `+` beside the block under the mouse** the same list, for that block (`plus: false`
  leaves it out).
- **At a press on the grip beside a block** — a press, not a drag, which carries the block —
  what can be done with that block (`block`, by default `BLOCK`): moved a place up or down, made
  a title, a list or a quote, taken away.
- **At the other button of the mouse** what can be done where it was pressed (`context`, by
  default `CONTEXT`): cut, copy, paste and paste without formatting (`paste-plain`), each with
  its keys, and in a table the list `table-menu` of what is done to its rows, columns and cells —
  made, moved a place, made once more, taken away, a colour behind the picked cells
  (`cell-fill`: `cell-fill-none` and `cell-fill-<name>` of `CELL_FILLS`) and where their text
  stands (`cell-align`: `cell-top`, `cell-middle`, `cell-bottom`). An entry that cannot be done
  there is left out; a list none of whose entries can be done, too. The arrows walk a list, the
  arrow toward the side lines end at (or Enter) opens the list an entry holds, the other arrow
  or Escape closes it. With `greyed: true` this list and the grips' lists show what cannot be
  done there grey instead of leaving it out — cut and copy with nothing picked, say.
- **At the table under the mouse, or the caret's** (`grips`, by default on; `grips: false`
  leaves them out): a grip beside the row and over the column under the mouse, one at the
  table's corner and one at the corner of the caret's cell. Pressed, a grip picks its row, its
  column or the table and opens what can be done to it — `ROW_GRIP`, `COLUMN_GRIP`,
  `TABLE_GRIP`, `CELL_GRIP`, each replaced by `grips: { row, column, table, cell }` — among them
  `clear-cells` (what the picked cells, the row or the column hold is erased) and `table-line`
  (the colour of the table's lines: `table-line-<name>` of `LINE_COLORS`). A sign
  under the last row and one beside the last column (shown under the mouse) add a row or a
  column at the end. More than one cell picked has an outline round them
  (`.ed-cells-picked`).
- **On a table's lines** the mouse takes hold of a line down that ends a column, or of a line
  across under a row, within six dots of where it is drawn, the whole length of the line — the
  pointer says so (`col-resize`, `row-resize`) — and drags it: the column (the next one giving
  what it takes) or the row is made wider or taller as the mouse goes, and the drag is one step
  to take back. A table that keeps its sizes has none. To draw handles of your own beside a
  table, `view.cellsOn(page)` are its cells and `view.gridsOn(page)` its lines as they are drawn:
  for each table ruled on the page `{ page, x, y, width, height, tops, rows, edges, table }` in
  1/64 point of the page — `tops` the lines across, the last under the last row; `rows` the
  number of the row between two of them; `edges` the middle of each of those rows' lines down;
  `table` the number its cells carry. `view.boxOf({ page, x, y, width, height })` puts them in the
  window. `set-column-width` and `set-row-height` take `col` or `row` for a column or row of the
  caret's table other than the caret's.
- **At the table the caret is in** a small bar (`table`, by default
  `TABLE`; `table: false` leaves it out): a row above or below, a column before or after — before
  is the side the table starts at, the right in a table read from the right —, the row or the
  column taken out, the picked cells made one and a merged cell made cells again (grey where
  there is nothing to merge or split), the first row made a row of titles or plain again, the
  table taken out. They run the commands the list at the other button runs, by the same words,
  and leave the caret and the keys in the table. The bar goes when the caret leaves the table or
  the document is shown to be read only, follows the size of the pages, and never stands on a
  line of text: over the table's top edge where the room above it is free of text, under its last
  row where the room there is, and otherwise upright in the page's margin at the side the table
  ends at, beside the rows the window shows (`.ed-at-table.ed-upright`). Only where that margin is
  too narrow for it does it stand over the table's top edge, or at the window's edge.
- **At a picture pressed on** a small bar (`picture`, by default `PICTURE`): float it or put it
  back in its line, the text round it, kept as it is, said in words, cut to a part, put at the
  start, the middle or the end of its line (`picture-start`, `picture-center`, `picture-end`:
  the alignment of its line, for a picture in its line), taken out.
- An entry is a name from `ENTRIES` or of a toolbar button, `'|'` for a line between groups, or
  your own `{ name, label, run(view), can?(view), icon?, keys?, items? }`: `icon` is an SVG as
  text, drawn before the words (scripts, handlers and anything fetched are taken out of it);
  `keys` are shown after them, said as `Mod+Shift+V` (⌘ on a Mac, Ctrl elsewhere); `items` makes
  it open a list of those entries, of any depth, in place of `run`; `panel(view, { rect, anchor,
  close, dir })`, in place of `run`, is for an entry that opens a panel of your own — a colour
  picker with a colour of the user's — handed where the entry stood (`rect` in the window, and
  `anchor`, an element over the pages there to place yours by) and `close()` to call when it is
  done, which takes the anchor away and gives the keys back to the pages. `{ heading }` is words over
  the entries after it. Every list takes them — the `/` and the `+` too, where what is typed is
  looked for inside the lists entries hold, and found entries are shown as one list.
- Each list says what opened it, for your CSS: `data-list` (and the class `ed-list-<it>`) is
  `context`, `slash`, `plus`, `block`, `row-grip`, `column-grip`, `table-grip` or `cell-grip`,
  and `data-depth` is 0 for the list opened and 1 and on for the lists its entries open. `false` leaves a part out.
  Words by `lang` and `words`, as the toolbar's.
- How each part looks is in [The look](#the-look).
- `menu.destroy()` takes them away. On the element they are `element.menus`, and
  `element.menuOptions` is what `menus()` takes.

## Tips

Every button of the shell — the toolbar's, the small bars', the grips, the sign beside a block —
says what it is in a tip shown while the mouse rests on it or the keys reach it, with its keys
where it has them (`keys` of an item, `KEYS` for the ready ones). `view.tooltips` chooses who
shows it: unset, the editor's own box (`.ed-tip`); `false`, the browser's (`title`); a function
`(element, words, keys)`, the application, which is called again with `(element, null)` when
the tip is to go. Set it before the bars are made. A screen reader hears the words either way
(`aria-label`).

## The look

Everything the shell draws over the pages takes its colours, corners, shadows and letters from
CSS variables, set on any element around the editor. The defaults are in brackets.

| Part | Variables |
| --- | --- |
| Toolbar and the small bars | `--ed-bar-back`, `--ed-bar-ink`, `--ed-bar-line`, `--ed-bar-hover`, `--ed-bar-on`, `--ed-bar-on-line`, `--ed-bar-field`, `--ed-bar-focus`, `--ed-bar-size`, `--ed-bar-round`, `--ed-bar-gap`, `--ed-bar-pad`, `--ed-bar-font` |
| Small bars over the pages, the box behind a bar's ⋯, a button's note | `--ed-float-back`, `--ed-float-pad` (3px 4px), `--ed-float-radius` (8px), `--ed-float-shadow` |
| Headings in lists | `--ed-list-heading-pad`, `--ed-list-heading-font`, `--ed-list-heading-ink`, `--ed-list-heading-case` |
| Lists (`/`, `+`, the other button, the grips' lists) | `--ed-list-back`, `--ed-list-ink`, `--ed-list-line`, `--ed-list-on` (the entry walked to), `--ed-list-hover`, `--ed-list-shadow`, `--ed-list-font`, `--ed-list-radius` (8px), `--ed-list-width` (least, 190px), `--ed-list-pad` (4px), `--ed-list-gap` (between picture, words and keys, 8px), `--ed-list-item-height` (least), `--ed-list-item-pad` (6px 10px), `--ed-list-item-radius` (6px), `--ed-list-icon-size` (16px), `--ed-list-icon` (an entry's picture), `--ed-list-keys` (its keys and ›) |
| Grips of a table | `--ed-table-grip-length` (the part of its row or column a grip runs along, 0.05–1; 1, less 4px, where unset), `--ed-table-corner-size` (the table's grip at its corner, as thick as the others where unset), `--ed-table-grip-size` (how thick, 10px), `--ed-table-grip-icon-size` (the dots on them, 0px: none), `--ed-table-cell-grip-size` (12px), `--ed-table-add-size` (how thick the signs that add a row or a column are, 12px), `--ed-table-grip` (at rest), `--ed-table-grip-ink`, `--ed-table-grip-on` (under the mouse; the cell's grip), `--ed-table-grip-on-ink`, `--ed-table-grip-radius` (4px), `--ed-table-add` and `--ed-table-add-font` (the signs that add a row or a column), `--ed-table-pick` (the outline round picked cells) |
| The grip and the sign beside a block | `--ed-grip-gap` (between the block's whole box — its number or sign with it — and the grip, 6px), `--ed-grip-width` (14px), `--ed-grip-height` (18px), `--ed-plus-width` (16px), `--ed-plus-height` (18px), `--ed-grip-back` (all its drawing, in place of the dots), `--ed-grip-ink` (its dots), `--ed-grip-hover`, `--ed-grip-radius` (3px), `--ed-grip-rest` (how solid at rest, 0.55), `--ed-plus-ink`, `--ed-plus-font`; what both stand on, `.ed-block-handle`: `--ed-block-handle-back`, `--ed-block-handle-border` (as `border`), `--ed-block-handle-radius` (6px), `--ed-block-handle-shadow`. A pill round both is `--ed-block-handle-back: #fff; --ed-block-handle-border: 1px solid #dee2e6; --ed-block-handle-shadow: 0 1px 2px rgb(0 0 0 / .08)` |
| Page edges | `--ed-page-radius` and `--ed-page-shadow` set the corners and shadow on screen only. |
| What is picked, the caret, spelling | `--ed-selection-text` (optional ink for selected text), `--ed-selection` (the colour behind what is picked; the engine's light blue where unset), `--ed-cells-picked` (behind cells picked whole, from the line above them to the line under them; as `--ed-selection` where unset), `--ed-caret` (black), `--ed-spell-color` (the line under a word not known, red; `speller`'s `color` wins) |
| Tips | `--ed-tip-back`, `--ed-tip-ink`, `--ed-tip-line`, `--ed-tip-radius` (6px), `--ed-tip-shadow`, `--ed-tip-font`, `--ed-tip-keys` |
| Find and replace | `--ed-find-back`, `--ed-find-ink`, `--ed-find-line`, `--ed-find-accent`, `--ed-find-accent-ink`, `--ed-find-hover`, `--ed-find-radius` (10px), `--ed-find-shadow`, `--ed-find-font`, `--ed-find-pad` (8px), `--ed-find-gap` (6px), `--ed-find-item-height` (28px: buttons and the boxes to type in), `--ed-find-item-radius` (6px), `--ed-find-field-width` (190px) |
| Fields | `--ed-field-over`, `--ed-field-frame` (the corner brackets of a field and a picture), `--ed-frame-line` (the line round them), `--ed-field-carried`, `--ed-field-carried-opacity`, `--ed-drop-chip`, `--ed-drop-chip-line` (the outline of a carried field beside the caret), `--ed-drop-caret` (the line where what is dragged would go) |
| Ruler | `--ed-ruler-back`, `--ed-ruler-ink`, `--ed-ruler-accent`, `--ed-ruler-margin`, `--ed-ruler-font` |

The grip, the sign and what they stand on also carry `part="grip"`, `part="plus"` and
`part="block-handle"`. A block in a table's cell has no grip and no sign beside it unless
`view.gripsInCells` is true (the element's `grips-in-cells` attribute, `mount`'s `gripsInCells`).

What is carried — a field taken by the mouse, a block taken by its grip — is shown faint where it
was until it is let go. A block carried by its grip has a faint copy of its box at the pointer
(`.ed-carry-ghost`: `--ed-carry-ghost-back`, `--ed-carry-ghost-border` as `border`,
`--ed-carry-ghost-radius`, `--ed-carry-ghost-shadow`, `--ed-carry-ghost-opacity`), and within 40
pixels of the window's upper or lower edge the pages scroll under it, faster nearer the edge. `view.fade(boxes)` does it for boxes of your own (`{ page, x, y, width,
height }`, as `ask` tells them; `null` shows them as they are), at `view.fadedTo` of their
strength (0.4). A field picked whole is framed, not coloured as picked text.

To build your own instead: `view.picked()` (the two ends of what is picked), `view.spot(place)`
(where a place of a page stands inside `view.pages`), `view.before()` (the text before the
caret), `view.onKey = (event) => handled` (a key your menu takes for itself) and
`view.onPlus = (block) => …` (the sign beside a block) are what these are made of.

The handle beside a block — its grip and its sign — may be drawn by the application too. With
`view.onBlockHandle = (info) => …` set, the shell draws neither and calls it whenever the mouse
comes to another block: `info` is `{ block, rect, page, line, rtl }` — the block's record, the box of
its lines on its page and the page's box (window pixels), its first line's height in pixels and
whether it reads from the right — or `null` for a block that has none, as one in a table's cell.
`view.blockHandleOf(block)` answers the same for any block record, to follow it as the window
scrolls. `view.carryBlock(pointerdown, block, { press })`, called from a press on the
application's own grip, carries the block as the shell's grip does; let go where it was pressed,
`press(block)` is called instead.

## Things dragged onto the pages

A list beside the pages — fields a contract may hold, say — lets its entries be dragged in:

```js
import { DRAGGED } from './shell/editor.js';

chip.draggable = true;
chip.addEventListener('dragstart', (event) => {
    event.dataTransfer.setData(DRAGGED, JSON.stringify({
        name: 'insert-field',
        args: { name: 'توقيع الطرف الثاني', type: 'signature', width: 9600, height: 3840 },
        float: true,
    }));
});
```

While it is drawn over a line's words a line shows where it would go. Dropped, the command is run
there: a field stands in the line, or with `float` floats with its box centred where it fell and
wholly on its sheet — the shift key turns the one into the other; with `float: 'auto'` a signature,
initials or a stamp stands in the line where it fell on words and floats where it fell off them, and
any other field stands in the line wherever it fell in a block's box and floats only in a margin or
between blocks — and is given a name of its own where `args` has no
`id`. `view.putAt(page, x, y, { name, args, float })` does the same by hand. Only commands that
put something in are run from a drag (`insert-field`, `insert-image`, `insert-clause`,
`insert-table`, `insert-rule`; `mount(host, { droppable: [...] })` names others): a thing dragged
from another page runs nothing else.

An empty field shows its name in its box. In a field that is drawn into — a signature, initials,
a stamp — the name is no larger than text usually is (12 points) whatever text the field stands
in, and is written smaller, down to 6 points, to lie in the box on one line: the box is as large
as it says, on the pages and in the PDF. Any other field's name is written as the text around it.

## Notes

`view.run('insert-note', { text: 'ما يُقال عن هذا الموضع' })` puts a note in at the caret: a small
number in the text and its words at the document's end; without `text` the caret goes into the
note's paragraph to write them. `remove-note` takes one away, `ask('notes')` tells them
(`id`, `number`, `text`, and where each number stands). A Word file's footnotes and endnotes
come over as notes.

`view.run('set-notes-place', { value: 'foot' })` — the toolbar's item `notes-place` — sets each
note's words at the foot of the page its number is on, under a short line, where they are
written in as anywhere; without a value they are at the document's end again.

## Columns

`view.run('set-page', { 'page-columns': 2 })` sets the text of every page in two columns (up to
four), `'page-column-gap'` says the room between them in 1/64 point; `'page-columns': 1` is one
column again. The text reads down the first column, then the second, then the next page; the
caret follows it.

## Page size and pages of their own: sections

A document's sheet is its root's (`set-page`); any stretch of it may be on another — another size,
side, margins, page numbers — as Word's sections are (ADR 0068). A section starts at a block of the
document itself, on a new page, and says only what it changes. Lengths are in 1/64 point; sizes are
lengths, the names (A4 595×842 pt, Letter 612×792, Legal 612×1008, A3 842×1191, A5 420×595, B5
499×709) are yours; landscape is wider than tall.

```js
const A4 = { 'page-width': 595 * 64, 'page-height': 842 * 64 };
view.pageSetup(A4);                                                     // every page
view.pageSetup({ 'page-width': 842 * 64, 'page-height': 595 * 64 }, { apply: 'page', page: 1 }); // the second page alone
view.pageSetup({ 'margin-top': 36 * 64 }, { apply: 'from' });           // from the caret's page on
view.pageSetup({ 'page-numbers': 'foot-center', 'page-number-start': 1, 'page-number-digits': 'roman' }, { apply: 'section' });
view.run('insert-section');                                             // a new page and section at the caret
view.run('remove-section', { id });                                      // a section's block: one section less
```

`apply` is `document` (the default), `section` (the pages of the section `page` is in), `from`
(`page` and every page after it) or `page` (`page` alone); `page` counts from 0 and is the caret's
where left out. A page that starts inside a block has that block start the section with it.
`pageSetup` runs `set-section`, which you may run yourself: without `from` it sets the whole document
and takes the names it sets away from every section; with `from` (a block's id) the settings hold
from that block, to the end or, with `until`, up to the block named. `null` takes a setting away.
Page numbers: `page-numbers` (`head-start|head-center|head-end|foot-start|foot-center|foot-end`, or
`none`), `page-number-start` (the section's first page has this number; without it the numbers go
on), `page-number-digits` (`latin`, `arabic` ١٢٣, `roman`, `roman-upper`), `page-number-text`
(`{page}` and `{pages}` in any words: `'صفحة {page} من {pages}'`).

`view.ask('pages')` tells each page: `{ page, width, height, top, bottom, start, end, rtl,
orientation, shown, section, first, continues, next, numbers: { place, start, digits, text } }` —
its sheet (`start` the margin where its lines start), the number it shows, the block its section
starts at (null for the document's own), the block its text starts in, whether an earlier page
holds that block's start, the block after it, and its section's numbers. The pages are made first
where they are not yet; `ask('pages', { made: true })` tells only the pages made. `ask('sections')`
tells each section, the document's own first, with `own`: the names it says itself.

Pages of other sizes stand one under another in the middle of the widest: `view.pageTop(page)` is
where a page starts down the scrolled area, `view.pageSize(page)` its size and `view.leftOf(page)`
how far it stands from the widest page's left edge, in the window's pixels. `fitWidth()` fits the
widest page, `fitPage()` the tallest, `thumbnail` draws each page in its own shape, the ruler shows
the caret's page and sets its section's margins. Word files keep their sections both ways; the PDF
has each page at its own size, and a field is told on its own page.

### Heads and feet of a section, of first and even pages

The words at the head and the foot of pages are blocks of their own (ADR 0019). Each section shows
those of the section before it until it is given its own; even pages may have theirs (ADR 0077).

```js
view.run('add-page-head', { text: 'Every page' });                  // the document's
view.run('add-page-head', { text: 'Cover', first: true });          // its first page's
view.run('set-page', { 'even-pages': true });                       // even pages show their own…
view.run('add-page-foot', { text: 'Even {page}', even: true });     // …this one, at the foot
view.run('add-page-head', { section: id, text: 'Part two' });       // a section's own: no longer the one before's
view.run('remove-page-head', { section: id });                      // the one before's again
view.run('set-page-head', { section: id, 'skip-first': true });        // its own shows none on its first page
view.run('paste', { html, into: 'even-head', section: id });        // a section's even head, pasted
```

`id` is the block the section starts at (`ask('sections')`); without `section` the command is the
document's own. `first` and `even` say which pages; both at once is an error. As in Word, a first
page's own are never passed on to the next section, a section's first page shows its own first
page's where it has them at either end (and else every page's, even or odd), and with `even-pages`
an even page without an even head or foot shows none at that end. `ask('ends')` tells each with
`first`, `even` and `section` where it has them; `ask('sections')` says `even-pages` of the
document's own. Word files keep all of these both ways.

## Clearing looks, copying them, counting words

The bar's `indent` and `outdent` take an item of a list a level deeper or back and set any other
block a step further in or out; `line` sets a block's lines apart (1 to 3 times the size of its
text) and `page-break` starts it on a page of its own.

The toolbar's `clear` makes the picked text plain again, `painter` takes the looks of the text
at the caret and gives them to the text the mouse picks next (once; Escape gives them up), and
`count` tells the words, characters and pages in a small box. By hand:

```js
view.run('set-looks', {});                           // plain again; where it leads stays
view.run('set-looks', { bold: true, size: 14 * 64 }); // exactly these looks, no others
view.copyLooks();  view.dropLooks();                  // the brush
view.count();      // { words, characters, spaced, pages, picked: { words, … } | null }
```

## Spelling

The pages are drawn by the editor, so the browser's spelling does not see their words. The
element's attribute `spelling` — or `await speller(view)` from `spell.js` — draws a line under
every word of the pages in the window that no dictionary knows, in Arabic and in English, and
with the ready menus on, the other button of the mouse offers what the word may have been
meant to be and to leave it alone. Serve `shell/spell-pkg/` and `dictionaries/` beside the
shell: they are fetched only where spelling is asked for (the Arabic dictionary is 7 MB).

```js
const spelling = await speller(view, {
    languages: { en: { aff: '/dict/en_GB.aff', dic: '/dict/en_GB.dic' } },  // any Hunspell dictionary; `false` leaves a language out
    ignored: wordsTheUserKeeps, onIgnore: (word) => keep(word),
});
spelling.known('العقدد');  spelling.suggest('agrement');  spelling.ignore('Qanoniah');
spelling.show(false);   // no lines, and nothing offered for them at the mouse; `show(true)` brings them back
```

`shown: false` among the options starts without the lines; the line's colour is `color`, or
`--ed-spell-color` of the page's CSS.

## A ruler

`ruler(view, host)` from `ruler.js` — the element's attribute `ruler` (`ruler="in"` for inches)
— puts a strip over the pages that shows the sheet's width, its side margins and where the
caret's block starts and ends its lines. The margins' edges and the three markers are drawn to
change them: `set-page` with `margin-start` or `margin-end`, `set-indent` with `indent-start`,
`first-line` or `indent-end`. `view.sheetNow()` tells the sheet in use. A press on the strip inside
the text's room puts a stop for the tab key there (`set-tabs`); a stop is drawn along to move it
and off the strip to take it away.

## Things to tick

The bar's `checks` — or `[]` and a space typed where a block starts — makes a list whose items
have a box before them; a press on the box ticks it. `view.run('toggle-check')` ticks the
caret's item (with `value` as said), and `view.ask('checks')` tells every item with whether it
is `checked` and where it stands.

## A table of contents, and signs no key types

`view.contents()` — the bar's `contents` — lists the document's titles at the caret, a line a
title with dots leading up to its page, set in by its level. Its lines are blocks named
`contents-0`, `contents-1`, …; called again it writes anew only what changed. The bar's
`symbols` opens a box of signs to put in at the caret (§, ©, «», ﷼, …).

## Finding and replacing words

The pages are drawn by the editor, so the browser's own search does not see their words. The
element has a bar for it — Ctrl/⌘+F to look, Ctrl/⌘+H to replace — unless it says `find="off"`;
on a view you mounted yourself, `finder(view)` from `find.js` gives the same bar (`{ lang,
words, replace: false }` to change it; the toolbar's item `find` opens it). Arabic is read over
its short vowels and lengthened joins, and every shape of alef is an alef.

```js
const count = view.find('الطرف الأول', { wholeWords: true });  // colours every place; says how many
view.pickFound(0);                    // picks the first and scrolls to it
view.replaceFound('الطرف الثاني', 0);  // that one place
view.replaceFound('الطرف الثاني');     // every place, as one step to undo
view.find('');                        // the colour goes
```

A bar of your own: say `find="off"` and set `view.onFind = (replacing) => …` — the editor calls it at
Ctrl/⌘+F (`false`) and Ctrl/⌘+H (`true`) —, `view.onFindNext = (back) => …` for F3 and Ctrl/⌘+G
from the pages (answer `true` where it went on), and `view.covered = () => pixels` for how much of
the top of the window your bar hides, so a place picked is shown below it. After `replaceFound`
of one place, `view.foundOnward()` is the place to go on to.

## An editor that offers less

```js
await mount(host, { profile: 'text', fonts });       // text with titles, lists, quotes, links
await mount(host, { profile: 'plain', fonts });      // paragraphs with their looks
await mount(host, { profile: 'pages', fonts });      // nothing is written: fields are put on what is there
await mount(host, { without: ['table', 'clause', 'field'], fonts });
```

```html
<ed-editor profile="text" toolbar="bold italic link | bullets numbers"></ed-editor>
```

For a message, a note, what a clause is for — and, with `pages`, for a contract that is the
pages of a PDF: its pages are pictures nobody moves, fields are dragged or put onto them
(`view.putAt`), moved and drawn larger or smaller by their corners, filled, and taken away by the erase key after a click on one; a page is never picked or framed. The plugins named are kept quiet: their commands do
nothing, nothing typed makes what they make, and what is pasted or read from a Word file comes
in as what the editor does offer (a table as its cells' paragraphs). A document that holds more
is still shown whole. Plugin names: `table`, `image`, `field`, `clause`, `rule`, `comment`,
`suggest`, `heading`, `list`, `quote`, `marks`.

## Hints, and the keyboard

- `mount(host, { hint: 'اكتب، أو اضغط / لإدراج شيء' })` (or the element's `hint`) shows those words
  in grey in the empty paragraph the caret stands in.
- `view.onFocus = (focused) => …` tells when the pages take the keyboard and when they give it
  up (the element's `focused` event). `onChange` says with `selectionChanged` that the caret
  or what is picked moved.

## Several commands as one step

`view.together(() => { view.run('insert-table', { rows: 2, cols: 2 }); view.run('set-table-header', { rows: 1 }); })`
makes one step of everything the function runs: one press of undo takes all of it back.

## The whole document as words or HTML

`view.text()` gives the document as words alone — a block a line, an item after its number, a
field as the words it shows, a table's row a line with tabs between its cells — and `view.html()`
as HTML with its looks, titles, lists and tables — for a reader: without what makes a field a
field again where it is pasted (its name for the application, who fills it), which only what is
copied carries. The server gives the same of a stored document:
`/v1/docs/<doc>/text` and `/html` (`docs/hosting.md`).

`view.old()` gives the document as the editor CLM used before stored one — the object
`{ type: 'doc', attrs, content }`, with fields as `variable` nodes, clauses, lists, tables and
every block's name as `attrs.id` — for what of an application still reads documents so. The
server gives the same of a stored document: `/v1/docs/<doc>/old`.

## Working with others

- **Carets**: everyone sees where the others write, under the names `names` gives.
  `view.people()` lists who is here — `{ name, color, who }`, `who` being who the pass said they are —; `view.onPeople = (people) => …` tells you when that changes.
  `view.run('set-field-looks', { id, bold, italic, underline, color, size, font })` sets the looks of a field's words by the field's id, with nothing picked (a look said as `null` or `false` is taken away).
  `view.forced(work)` does what `work` writes — `bring`, `replaceWith`, several `run`s — though the view was set read only, as `run(…, { force: true })` does for one command.
  `view.pickedText()` gives what is picked as `{ text, from: { id, offset }, to: { id, offset } }` — the words and their two ends by block — for a note or a question about them, also in a document that is only read. The pages take the pointer: listen for `pointerup`, not `mouseup`, to know a pick is done.
  `view.boxOf(record)` says where what a record of `ask` tells of stands in the window (`{ left, top, width, height }` in pixels): what you anchor your own box beside a field or a picture to.
  `view.onPut = ({ name, changed, id }) => …` (the element's `put` event) tells you what a drag from your own list made when it was dropped: `id` is the new field's.
  A field under the mouse is framed — a darker ground, and where the document may be written a bracket at each corner that draws the box larger or smaller, the corner across staying —; a press on a field in its line picks it whole and calls `view.onField(field)`; drawn along the words of a line it moves there, drawn off them it floats where it is let go, and keeps its id either way; one that floats is carried the same way — onto a line's words it goes into the line (a copy of it follows the mouse and an outline stands beside the caret), off them it floats there, on any page and wholly on its sheet; with the shift key it floats, with the command key it goes into the nearest line; near the window's edges the pages scroll under it. A field that floats is no smaller than the old page let it be: 120 by 60 pixels for a signature or a stamp, 64 by 28 for initials, 100 wide for the rest. After a click on a field that floats the erase keys take it away, until another key is pressed. Under the mouse a field of a colour of its own is drawn deeper in that colour; one of a clear colour as a field of the usual ones. `view.holdField(id)` keeps the frame on the field you show something beside (`null` lets it go), `view.pickField(id)` picks a field whole, in its line or floating (for your own copy or cut; the command `pick-field`), `view.fieldPicked()` is the field that alone is picked, `view.onFieldOver = (field) => …` (the element's `fieldover` event) tells you the field the mouse came over, or `null`, and `view.fieldCursor = (field) => 'not-allowed'` gives the pointer over a field another than the usual hand. A field's `ink` (`set-field`) is the colour its name is written in while it waits; `ask('fields')` tells the height a field says (`said-height`) beside the one its box is drawn at. A field's box has round corners, `view.fieldRadius` (1/64 point, three points). Words a field's writer filled it with flow with the line and keep a little room at each side inside their colour.
  `view.amend(work)` makes what `work` does part of the step taken last: one undo takes both back — the colour you give a field the user just put in, say.
  `view.dress({ [id]: { tint, ink } })` colours fields in this view alone, written nowhere and taking no step: a page that only shows a document, or one that colours fields by who fills them as it opens; `view.dress()` takes the colours away.
- **Suggestions**: `view.suggest(true, who)` — from then on what this user writes is a suggestion:
  in the text in its maker's colour (the `color` told by `ask('suggestions')`; green and red for a
  maker without a name), what it would take out struck through, waiting for
  `view.run('accept-suggestion', { id })` or `'reject-suggestion'`, and opened again by
  `'reopen-suggestion'`. In the seat `suggester` this is on from the start.
  `view.ask('suggestions', { all: true })` tells the answered ones too, with `answered`
  (`accepted` or `rejected`), `by` and the `seq` of the commit that answered them.
  `view.suggesting` says whether it is on, and `view.suggesting = true` (or `false`) is
  `view.suggest` under the name given last.
- **Words shown in place of others, in one view**: `view.standIn([{ ref, from, to, words, ink,
  back, struck }])` shows `words` where the block's text from `from` to `to` (UTF-16 units)
  stands — the text there hidden — or, with `from` and `to` the same, puts them in there and
  hides nothing: what a reviewer proposed, read in place on the page of whoever decides it. The
  document is not changed, nothing is sent and nobody else sees it; the caret still counts the
  document's own characters, and the words are drawn as part of the character they stand at.
  Each call replaces what the last one showed; `view.standIn([])` shows the text as it is.
  Without `ink` and `back` (four bytes, or a CSS colour) the words take `--ed-stand-in-ink` and
  `--ed-stand-in-back` — or, `struck`, `--ed-stand-in-struck-ink` and `--ed-stand-in-struck-back`
  —, read when you call, else the text's own. A stretch over another of its block is left out.
  The offsets are of the text as it is when you call: when the block changes, call again.
- **A chip at a block's start**: `view.chips([{ ref, icon, label, … }])` puts a small button of
  yours outside where each block's first line starts — a pencil where a reviewer proposed other
  words — with `icon` the text of an SVG (kept without scripts or anything fetched) and `label`
  its tip and what a reader of screens says. A press calls `view.onChip(chip)` (the element's
  `chip` event) with the chip as you gave it, whatever else you put in it. The chips follow
  their blocks when the pages change or are shown at another size, and stand over the grip.
  The look: `--ed-chip-size` (22px), `--ed-chip-gap` (from the line's start, 8px),
  `--ed-chip-back`, `--ed-chip-ink`, `--ed-chip-hover`, `--ed-chip-radius`, `--ed-chip-shadow`,
  `--ed-chip-icon-size` (12px). `view.chips([])` takes them away.
- **A clause's wording from the library**: `view.putClauseWording(html, { id, title, variant })`
  puts another wording in the clause's place with its looks, lists, tables and fields (HTML as this
  editor copies it, or any other); `view.run('set-clause-wording', { id, text })` does so with
  plain lines. `view.clauseHtml(id)` reads the clause's body as it stands, with its looks — what
  you keep of a wording the user changed before you put another in its place. A table made in
  a clause is the clause's: it is read and put back with the wording (once — the old wording's
  tables go with it), struck out and left out of the file to sign when the clause was left,
  taken out by `remove-clause`, and an ordinary table after `unwrap-clause`; so is a clause
  inside a clause. `view.run('pick-clause-body', { id })` picks the body whole. (A table of
  one cell is read as a table and put back as one.) The wordings the
  old editor kept come over in the clause's `data` with an `html` each, ready for it.
- **A clause folded to its title**: `view.fold(id)` shows a clause as its title alone, set
  fainter, in this user's view — or, with `view.fold(id, true, { whole: true })`, not at all,
  title included (a clause the user declined; `ask('clauses')` says `foldedWhole` — `hidden` there is the clause's own title hidden —, `view.foldedWhole()`
  lists them); `view.fold(id, false)` shows it whole again (each answers whether
  that changed anything). `view.folded()` lists the ids folded, every record of
  `view.ask('clauses')` says `folded`, and `onChange` hears `foldsChanged` whenever the folded
  clauses are others — also when the editor itself opened one. Nothing of it is in the document:
  the others, `html()`, `text()`, `old()`, the PDF and the Word file see the clause whole, and
  whoever only reads may fold too. The caret passes over a folded body. What the user does to
  it opens it first — erasing backwards from the block after it, erasing forwards at the end
  of the title, Enter at the end of the title, writing over what is picked across it, a
  command about its body, a step taken back that changes it —, and so does going to words a
  search found in it; what the others write in it leaves it folded, and so does your own
  `view.clauseHtml(id)`. The tables of a clause are folded with it. A clause whose title is
  hidden cannot be folded. Folds are not kept
  over a reload. The old editor's rule — a clause that may be left and is not decided yet
  starts folded — and a control of your own beside each title:

  ```js
  for (const clause of view.ask('clauses')) {
      if (clause.optional && clause.accepted === undefined) view.fold(clause.id);
  }
  view.onChange(({ docChanged, foldsChanged, pages }) => {
      for (const clause of view.ask('clauses')) {
          const at = view.boxOf(clause);      // null while the title's page is not made
          // place a button at `at`; on a press: view.fold(clause.id, !clause.folded)
      }
  });
  ```

- **Room of your own under a block**: `view.keepRoomAfter(ref, length)` keeps `length` (1/64
  point) after a block — named as `ask('blocks')` names it, or by its `id` — in this view alone,
  so that what you show under it (the buttons of a clause, a note) covers nothing: what follows
  stands that much lower. `0` takes it away; `view.roomsAfter()` lists it (`{ id: length }`).
  The length is the document's, as the pages are printed: shown larger, the room is larger with
  them, and nothing need be said again when the size changes.
  Like a fold it is nobody else's and the document knows nothing of it. Where to put your
  things: each record of `ask('blocks')` has `frames`, the box of every part of the block on
  every page made — `[{ page, x, y, width, height }]`, whole and not its first line —, and
  `view.boxOf(frame)` is that box in the window. Keep the room after a clause's last block.

- **Comments**: `view.run('add-comment', { text, who })` about what is picked — or, with no
  caret, about words of a block you name: `{ ref, quote, before, after, near, text, who }` finds
  the words in that block (the stand the words around fit, or the nearest) — or, where they
  left it, in the first block of the document that holds them —, `{ ref, from, to }` says where
  they are. `view.ask('comments')` tells each with where its words stand (`block`, `from`,
  `to-block`, `to`); `view.onComment = (comments) => …` is told a press on such words, and
  `view.showComment(id, color)` lays a colour of yours over one comment's words — the card the
  pointer is over, the one picked — and `view.showComment(null)` over none; `reply-comment`,
  `edit-comment`, `remove-comment` with `{ id }`.
- **Anchors** for discussions your application keeps (ADR 0076):
  `view.run('add-anchor', { thread, seq })` on what is picked, or `{ ref, quote | from, to, thread,
  seq }` on words of a block you name, puts on them a range that says only your `thread`, the
  words and the `seq` you give (`view.engine.seq()`, the commit you see). Words not in that block
  make none; `migrate: true` — for notes brought over — looks for them elsewhere and takes them only
  where one block alone holds them. `view.ask('anchors')` (or `{ thread }`) tells each with
  `quote`, `seq` and `detached`: once its words are gone it is told with no place and never moves
  onto other words. `view.showComment(thread)` shows one, `view.onComment` is told a press on
  their words too, and `remove-comment` with its `id` takes one away.
- **Two earlier versions side by side**: `mount(host, { snapshot: await link.version(seq),
  seat: 'reader', fonts })` shows a saved version on a page of its own, to be read and not
  written in; `view.compare(otherSnapshot)` there shows how it differs from another.
- **A version read against an earlier one**: `mount(host, { snapshot: newer, against: older,
  fonts })` shows the newer with what was taken out since struck through in red where it was and
  what was written since in green; `view.differences()` lists each with its page and place, and
  whose doing it is: `actor` — for what was written the number that writer's letters carry, for
  what was taken out the number of whoever took it out. Your application's side reads who that
  is from `GET /v1/docs/<doc>` (`writers`).
- **Versions**: `link.saveVersion(name)`, `link.versions()`, `link.version(seq)`;
  `view.compare(snapshot)` shows what differs on the pages, `view.restoreTo(snapshot)` goes back.
  `view.restorePreview(snapshot)` tells what going back would change, with the `hash` it read;
  `view.restoreTo(snapshot, { expect: hash })` is refused if the document changed since.
  `view.showLooks(false)` leaves out what only changed its look; a field whose value or party
  changed is still told, as `object` with `keys` and `was-<key>`.
  A version that shares no history with the document — one brought over from the old editor, each read in by itself — is not compared so (everything would read as gone and come): show the two on a page of their own, `mount(host, { snapshot: newer, against: older })` or the element's `snapshot` and `against`, where they are read against each other by their words.
- **The connection**: `link.onState = (state) => …` with `live`, `away`, `refused`. A page whose
  connection was cut comes back by itself with what it wrote meanwhile.

## What your application keeps

The server keeps the documents. Your application keeps who may open which document (it signs the
passes), and anything it wants to say *about* a document without it being part of it: for that,
give blocks names (`set-ref`), ask where they stand (`ask('blocks')`), and lay your own colours
over text (`view.mark(group, [{ ref, from, to, color }])`). A block nobody named is known by its
`id`, which `ask('blocks')` tells and which stays the block's for as long as the document lives:
notes, findings and search rows kept against it find it again.

## What your application does to the document itself

- `view.run('pick-block', { ref, from, to })` picks text of a block by its name or id — all of it
  with neither end said, a caret with only `from` — so that any command about what is picked is
  about it: `view.together(() => { view.run('pick-block', { ref }); view.run('set-heading', { level: 2 }); })`.
- `view.run(name, args, { still: true })` leaves the window where it is scrolled to; otherwise it
  follows the caret. `{ force: true }` runs the command though `setEditable(false)` was said: what
  your application writes into a document its user may only look at.
- `view.stops([{ ref, from, to }, …])` leads the user through places to fill, as the blanks of a
  template: the first is picked, Tab picks the next and Shift+Tab the one before, and what is
  typed over one moves the later ones of its block along. Escape, a press on the pages or the Tab
  after the last ends it.
- `view.where()` says where the caret stands: `{ id, ref, offset }` — its block and how far
  into it. `view.onMark = (group, stretch) => …` is told a press on text you laid a colour over
  with `view.mark`: the stretch comes back as you gave it, with whatever else you put in it (a
  note's id, say). `view.text({ between: ' ' })` gives the words with your own separator.
- For those who do not see the pages, the editor says what the caret comes to — a letter, a
  word, a line, a block, what is picked — in a live region a reader of screens reads.
  `view.say('Clause added')` says there what your application did to the document.
- `view.asIfAnswered(true)` gives the document as it would read with every open suggestion
  taken (`false`: with every one left), as bytes for `mount(host, { snapshot, seat: 'reader' })`:
  a look at the outcome before anything is answered. The document itself is not changed.
- `view.snapshot()` gives the whole document as bytes, and `mount(host, { snapshot })` shows it
  again: an editor with no server behind it — a clause in an admin page — is saved by keeping
  those bytes.

## Keys

Tab at the start of a paragraph or a title pushes it a step in, and Shift+Tab a step out (in a
list the item goes a level deeper, in a table the caret goes to the next cell, inside a line a tab
is written). Ctrl/⌘ with +, − and 0 shows the pages larger, smaller, and as they are.
Beside the usual ones (bold, italic, underline, undo, redo, pick everything; Ctrl/⌘+E for code,
Ctrl/⌘+. and Ctrl/⌘+, for text small above and below its line): Ctrl/⌘+Alt+1…6
makes the caret's block a title of that level and Ctrl/⌘+Alt+0 a paragraph; Ctrl/⌘+Shift+7 a
numbered list, +8 a list of dots, +B a quote, +S strikes the text through; Ctrl/⌘+Shift+L, E, R, J put the lines at the start, the middle,
the end, or from edge to edge; Ctrl/⌘+K makes or changes a link; Alt+Shift+↑/↓ moves the block.
Ctrl+Backspace and Ctrl+Delete (⌥ on a Mac) erase a whole word; Ctrl/⌘+Enter starts a new page;
Ctrl/⌘+F looks for words and Ctrl/⌘+H replaces them. With the find bar open, F3 or Ctrl/⌘+G goes to the next place
found (with shift, the one before). PageUp and PageDown go a window's height. Ctrl+↑ and Ctrl+↓
(⌥ on a Mac) go by blocks; a second click held and drawn on picks word by word; Escape, then Tab,
leaves the pages for what follows them on your page. Picked text is drawn
to another place with the mouse (with Ctrl, or ⌥ on a Mac, a copy of it).

Typed, not chosen: `- `, `1. `, `# ` and their like at the start of a paragraph make a list or a
title, `> ` a quote, `---` a line across; `**words**` makes the words bold as the last sign is
typed, `*words*` italic, `~~words~~` struck through and `` `words` `` code. The erase key at the
start of a list item, a quote or a title makes it a paragraph before it takes anything away; in
a clause's empty title it takes the clause away where nothing is in it, and leaves its words
without the clause where something is. A table that ends the document always has an empty
paragraph after it.

## A toolbar's state, a page to read only, a hint

- `view.can(name, args)` says whether a command would do anything now — where the caret is, and
  for this user: grey your button where it is `false`.
- `view.caretHidden = true` (or mount `caretHidden: true`) hides the caret and offers no bar
  over picked text while a box of yours holds the user — an answer about what is picked, say;
  what is picked stays picked and shown. `false` gives them back.
- `view.setEditable(false)` shows the document to be read only, whatever seat the user holds;
  `true` gives them their seat back. What your application runs with `{ force: true }` is still
  done.
- `view.fitWidth()` shows the pages as wide as the window and `view.fitPage()` a whole page in
  it; `setZoom`, the wheel and the keys change it from there.
- `mount(host, { placeholder: 'اكتب نص العقد هنا' })` shows those words in grey while the
  document has nothing in it.
- An address typed out — `https://…` — and a space after it make the address a link.

## A menu of your own at the caret

After a change, `view.before()` is the text of the caret's block up to the caret (empty where text
is picked) and `view.state.caret` is where the caret stands on its page (`page`, `x`, `y`,
`height`, in 1/64 point). So a menu that opens when `/` is typed at the start of a line is:
`view.onChange(() => { if (view.before() === '/') openMenuAt(view.state.caret); })`, and its
items run `delete-backward` and then their command.

## Copying and pasting

Copying puts the words on the clipboard and, beside them, HTML with their looks, titles, lists,
tables and links; pasting HTML — from this editor, from Word, from a web page — puts it in with
those. Ctrl/⌘+Shift+V pastes the words alone. An address pasted over picked words makes them a
link. Lines pasted as words alone that each start as an item does — `1.`, `2)`, `-`, `•` — are
the list they are. Text of a title that was made not bold says so in the HTML
(`font-weight:normal`) and is not bold where it is pasted; a title in HTML from elsewhere whose
text says a regular weight — `font-weight: normal` or `400`, on the title or inside it, as Word
and Google Docs write it — comes in not bold, and one that says nothing is bold as titles are.
What pasted HTML says in a style sheet of its own (`<style>`) of a kind of element, of a class
or of both — `h1 {…}`, `.c2 {…}`, `p.MsoNormal, li.MsoNormal {…}`, as Word and Google Docs
write much of theirs — is read as if the element said it: weight, slant, lines under and
through, colour and the colour behind, size, family, where lines stand and which side they
start at. What the element says itself stands over the sheet, and of two rules the later.
Rules about a place or a state (`td p`, `a:link`) and whatever starts with `@` are passed
over. The sheet is read as text in a document that is shown nowhere: it is never the page's,
and nothing it names is fetched.
A table of one cell is a table where it is copied with anything outside it — the blocks
around it, the whole document (`view.html()`), a clause's wording — and is pasted as one;
words picked inside its cell are copied as words, as in any cell.
To put content in yourself, run `paste` with the
content as named values ([`commands.md`](commands.md) says how), or `view.bring(html)` with HTML.
To add content somewhere else than at the caret — a title, a list, a table an assistant wrote —
say the block it comes after: `view.bring(html, { after: 'opening', ref: 'terms' })` (a block's
name or its id; `true` is the document's last block; `ref` names the first block brought). The
caret stays where it was, and one step takes it all back. To change a block that is there —
an assistant's rewriting of a paragraph — read it first and put the new one in its place:
`const before = view.htmlOf('terms')`, `view.replaceWith(html, 'terms')`, and to take the change
back later, whoever made it, `view.replaceWith(before, 'terms')`. Both take a second name to
go on `through` a later block.
A picture in pasted HTML is put in by its address; where you gave an `upload`, a picture that
came from somewhere else — written into the HTML, or at another site's address — is then fetched
and handed to it, and the document names it by where you keep it (`mount(host, { keeps: (src) =>
… })` says which addresses are yours already; without it, those of the page's own site). A
picture another site will not let the page fetch stays at its address. A picture's file on the
clipboard is put in as a picture, through your `upload` if you gave one.

## A Word file

`await view.bringWord(file)` puts a `.docx` file's content in at the caret — text with its looks,
titles, lists, tables, links and pictures — and resolves `false` where the file is not one. A
`.docx` dropped on a page does the same where it is dropped. The file is read in the browser;
nothing is sent anywhere. For a button: `<input type="file" accept=".docx">` and
`view.bringWord(input.files[0])`. To open a file as a new document, with its sheet and the words
at the head and foot of its pages, each section's and even pages' own: `view.bringWord(file, { sheet: true })` on an empty document.
A letterhead, a watermark or the sheet's colour comes in as pictures under the text at the head
and foot of pages, and Word's table of contents as this editor's own (`view.contents()`), its
pages counted again. `bringWord(file, { left })` adds to the array `left` the names of what the
file has that did not come in ([ADR 0074](adr/0074-word-letterheads-and-contents.md)).
What is not read is listed in
[ADR 0046](adr/0046-a-word-file-read-in.md).

## Links

`view.run('set-link', { value })` makes what is picked a link; with nothing picked and the caret inside
a link, it changes that whole link, and without a `value` takes it away. The command key with K
does this for the user: it asks for the address through `view.askLink(now)` — a small box of the
editor's own beside the caret (its words are `words.link`, `words.ok`, `words.remove`), unless
you replace it with your dialog (return the address, `''` to take the link away, `null` for
never mind; a promise is fine). A click with the command key follows a link through
`view.onLink(address)`.

To draw the boxes yourself: `askLink(now, { text, page, x, y, height })` is also given the link's
or the picked words and the caret (`view.boxOf({ ...it, width: 0 })` puts it in the window), and may
answer `{ address, text }` — the words then written in place of the link's or the picked ones,
leading there, one step to undo. Set `view.onLinkBox = (info) => …` and the box shown at a click in
a link is yours: `info` is `{ address, page, x, y, height }`, then `null` when it should go; the
editor draws none. `view.linkAround()` tells the link the caret stands in — `{ address, text, id,
from, to }` — without moving the caret.

## Pictures

A picture's file that the user pastes or drops on a page is put in where the caret is; for a button,
call `view.insertPicture(file)` with the `File` of a file input. Give `mount` an `upload(file)` that
keeps the file and resolves with its address, and the document names the picture by that address;
an `upload` that could not keep the file resolves with nothing, or fails — no picture is put in, and saying so to the user is yours;
without one, a picture under about 3 MB is kept inside the document. A click on a picture picks it
and frames it as a field is framed: a bracket at each corner draws it larger or smaller, the corner
across staying, in its line or floating. Drag the picture itself to put it in a line
or float it on the page. Hold Shift during the drag to float it even over text, or Ctrl
(Command on a Mac) to use the nearest line. Escape cancels the drag. A locked picture stays put.

For placement controls, `view.movePicture(view.pictureHeld(), { float: box })` floats the
selected picture at the given page coordinates, and `view.movePicture(view.pictureHeld(), {})`
returns it to its text anchor. A field is placed the same way, by dragging it: onto words it
stands in their line, off the text it floats. The `set-field` and `set-image-place` commands
accept `'at-caret': true` to move the original object to the current caret and change placement
in one transaction.

`view.insertPicture(file)` puts a picture in at the caret (kept by your `upload`, or inside the
document when small); a file pasted or dropped on a page goes the same way. With
`mount(host, { dropFloats: true })` a dropped file floats with its corner where it fell. A
picture's corner is drawn to make it larger or smaller: it keeps its shape and is never less
than thirty points across; with the shift key it takes any shape.

A picture that was pressed on has a small bar of its own where the menus are on (`menus`): it
floats over the text or stands in its line again, is kept as it is, says in words what it shows,
is cut to a part of itself, is taken out. `menus(view, { picture: [...] })` chooses what the
bar holds (`PICTURE` in `menus.js`, or items of your own), `picture: false` leaves it out. The
same by hand: `view.pictureHeld()` (the picture last pressed on, with its `index`),
`view.describePicture(index)`, `view.cropPicture(index)` — the part that is kept goes to your
`upload` as a PNG file of its own, so the picture is fetched with the page's own leave —, and
the commands `set-image-place`, `set-image-lock`, `set-image-alt`, `set-image-source`,
`remove-image`, each with the picture's `index`.

The words the view shows itself — on a finger's menu, in the box that asks for a link or for a
picture's words — are Arabic unless the page (`lang`) or the option `lang` says English;
`words` replaces any of them.

## On a telephone

A finger held in place picks the word under it, with a handle at each end to draw elsewhere; a handle
held at the window's upper or lower edge scrolls it. Beside what is picked stands a small menu: copy,
cut, paste, pick everything. Its words are English unless `mount` is given others:
`words: { copy: 'نسخ', cut: 'قص', paste: 'لصق', all: 'تحديد الكل' }`. Paste reads the clipboard, which a
browser allows only on a secure page and may ask the user about.

Give `mount` `reading: 'auto'` and a window narrower than 640 pixels shows the document to be read:
one column as wide as the screen in letters of their true size, without the page's margins, head
and foot; fields that float on the printed page stand in their line. `view.setReading(false)`
shows the printed pages, `view.setReading(true)` the column again; `view.reading` says which. It is
this user's view only: the document, the others and the files are not touched.

To show a telephone the pages as they are printed instead — every line where the PDF has it —
leave `reading` out (or call `view.setReading(false)`) and call `view.fitWidth()` once the
editor is mounted: the whole sheet is then as wide as the window, small but true, and two
fingers make it larger.

## Looks and size

A sheet starts at the side the page around the editor does — at the right where the element's
direction is `rtl` — unless `sheet: { rtl }` in the options or the document's own page says
otherwise. Tables start at the sheet's side.

- `view.setGaps({ top, between, side })` sets the room around the pages in the window's pixels
  (16 each at first, or `gaps` of `mount`'s options): above the first page, between two pages and
  under the last, and at their sides when they are fitted to the window (`fitWidth`, `fitPage`).
- `view.setZoom(1.25)`; the wheel with Ctrl/⌘ and a pinch do the same. `view.onZoom = (zoom) =>
  …` is told each new size (the element's `zoom` event, detail `{ zoom }`).
- A document may say that its pages end loosely — `view.run('set-page', { 'page-ends': 'loose' })`:
  a line may then stand alone at the foot of a page or the head of the next. Documents that come
  over from the old editor say so, to keep the pages they had; one that says nothing keeps two
  lines of a paragraph together at either end of a page, as Word does.
- `cover` and `backdrop` options: a picture before the first page and one behind every page.
  The cover is your page: what stands on it — fields to fill among it — you draw over it
  yourselves, as a child of `view.pages` placed at `view.top(-1)` (where the cover's sheet
  starts; `view.pageWidth` and `view.pageHeight` are its size).
- The pages' surroundings are CSS classes of the shell (`.ed-host`, `.ed-page`): restyle them in
  your own stylesheet. What is *on* a page is the document's and the fonts'.

## Files

Ask the server from your application's own side: `GET /v1/docs/<doc>/pdf` and `…/docx`
([`hosting.md`](hosting.md), section 4). Pictures your application keeps (signatures, uploads) are
sent along with the request; `"clean": true` leaves the colours that mark fields out — the file to
sign and keep. `"as_before": true` makes any of the files — PDF, Word, HTML, text — as the
document read before its open suggestions: what they would write left out, what they would take
out still there, until someone answers them. The file to sign and keep is always so.

## The program `editor-cli`

Your application can run the editor as a program, once a request, with no server: the verb and its
options on the command line, the request on standard input, the answer on standard output (ADR 0075).
Exit 0 is an answer, 2 a request refused, 1 anything else; the reason is one line on standard error.
Build it with `cargo build --release -p ed-bind-cli` (add `--target x86_64-unknown-linux-musl` for a
static binary, `--features clm` for CLM's profile).

```sh
editor-cli [--profile <name>] <verb> [--fonts <directory>] [--want a,b]
```

| Verb | Input | Answer |
| --- | --- | --- |
| `read --want …` | a snapshot | `{…wanted}`: `text`, `html`, `places`, or anything a plugin answers (`fields`, `blocks`, `clauses`, …) |
| `print pdf` / `print docx` | `{"snapshot": base64, "pictures", "clean", "title", "values", …}` | the file |
| `run` | `{"snapshot", "command", "args", "actor", "suggest"}` | the snapshot after the command |
| `outsider` | `{"snapshot", "values"}` | the copy for someone outside: fields filled, open suggestions left, every comment and left clause gone |
| `replace-blocks` | `{"snapshot", "from": base64 snapshot, "blocks": [name, …]}` | `{"snapshot", …wanted}` |
| `import` | another editor's document, if the profile reads one | `{"snapshot", "left_out", …wanted}` |

`--fonts` names the directory of fonts that `print` and `places` lay pages out in. Without
`--profile` the program is `standard`: every plugin, snapshots only. A profile is what one
application adds (`Profile` in `bindings/cli/src/profile.rs`): its plugins, another editor's format
(`--profile clm` reads and writes CLM's old JSON: `import`, `--want old`, `old` in `replace-blocks`),
and what its outsiders' copy is filled with.

## What is not there

[`remaining.md`](remaining.md). The ones an application meets first: a table does not go
round a floating picture (text does), a note taller than its page is not split, and nothing has
been tried on a real telephone or in Word itself.

### Parallel language columns

For a text document use `view.run('split-languages', { languages: 'ar en', divider: true })`.
Pass both `from` and `to` as block references to limit the split. A boundary within a clause
includes the clause. The host can choose the source language by passing the block id as a key
and the language code as its value. Two and three columns are supported. Pass `pair: true` to pair consecutive runs of different languages and keep isolated foreign names with the dominant language.

`view.ask('languages')` gives one record per cell, including its table, row index, cell id, lang,
text, block ids (space separated), part, widths, gap, lines and whether it is hidden.
`set-row-show` accepts a table id, an optional cell id to limit the command to a row, and
`show` set to a language, `all` for stacked text, or null for parallel text. This retains
every translation. `set-languages` takes the table id, languages, gap (sm or lg), divider
and widths (even, narrow-start, narrow-end). Removing a language in settings removes its
contents, so the host should confirm nonempty columns before dropping them.
