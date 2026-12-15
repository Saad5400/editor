# JavaScript API

The browser side is plain ES modules in `shell/`. Import what you need; nothing needs a bundler.

| Module | Exports |
| --- | --- |
| `element.js` | the `<ed-editor>` element (`EdEditor`) |
| `mount.js` | `mount(host, options)`, `PROFILES` |
| `editor.js` | `EditorView` (what `mount` returns as `view`), `DRAGGED`, `WORDS` |
| `toolbar.js` | `toolbar(view, host, options)`, `ITEMS`, `STANDARD`, `WORDS`, `KEYS` |
| `menus.js` | `menus(view, options)`, `ENTRIES`, `PICKED`, `SLASH`, `CONTEXT`, `BLOCK`, `TABLE`, `PICTURE`, `ROW_GRIP`, `COLUMN_GRIP`, `TABLE_GRIP`, `CELL_GRIP`, `LINE_COLORS`, `CELL_FILLS`, `WORDS` |
| `find.js` | `finder(view, { lang, words, replace })` → `{ element, open, close, destroy }` |
| `ruler.js` | `ruler(view, host, { lang, unit: 'cm' \| 'in', words })` → `{ element, refresh, destroy }` |
| `spell.js` | `speller(view, options)` → `{ check, known, suggest, ignore, wordAt, show, shown, destroy }` |
| `sync.js` | `join(url, doc, pass)`: the link to a server room (`mount` calls it for you) |
| `peers.js` | `peers(options)`: writing together with no server, the pages talking to each other and the application granting one the lease and keeping the saves (ADR 0082; `mount` calls it for you with `options.peers`) |

Conventions: lengths are 1/64 point, colours `0xRRGGBBAA`, text offsets UTF-16 units, pages
counted from 0. Records that describe a place carry `page, x, y, width, height`.

This page lists the public surface. Each method has a doc comment in `shell/editor.js` with the
details. Names not listed here are internal and may change.

## `<ed-editor>`

| Attribute | Meaning |
| --- | --- |
| `fonts` | JSON array, as `mount`'s `fonts` |
| `toolbar` | show the toolbar; a value lists item names (`"bold italic \| undo redo"`) |
| `toolbar-rows` | `one`, `wrap` or `scroll` |
| `menus` | the selection bar, `/` menu, right-click menu, block and table grips |
| `ruler` | a ruler over the pages; `ruler="in"` for inches |
| `spelling` | spell checking (Arabic and English dictionaries) |
| `find` | `off` removes the built-in find bar (Ctrl/⌘+F, Ctrl/⌘+H) |
| `lang` | `en` or `ar`: the editor's own words |
| `server`, `doc`, `who`, `pass` or `pass-url` | a shared document (see [Collaboration](collaboration.md)) |
| `seat` | the role for a document without a server (`reader` to view only) |
| `profile`, `without` | fewer features: a profile name, or plugin names separated by spaces |
| `reading` | `auto` or `true`: a single reading column on small screens |
| `zoom`, `placeholder`, `hint`, `grips-in-cells` | as `mount`'s options |

**Properties** (set before the element is added, or right after): `sheet`, `snapshot`,
`against`, `upload`, `resolve`, `keeps`, `names`, `words`, `askLink`, `tools`, `toolWords`,
`menuOptions`, `findOptions`, `spellOptions`. **After `ready`**: `view`, `link`, `seat`, `bar`,
`menus`, `finder`, `ruler`, `spelling`.

**Events** (`event.detail`): `ready` `{ view, link, seat }` · `change` (as `onChange`) · `field`
(a field clicked) · `fieldover` · `focused` `{ focused }` · `zoom` `{ zoom }` · `people` · `put`
· `chip` · `state` `{ state, reason }` · `seat` `{ seat }` · `failed` `{ reason }`.

## Mount options

`mount(host, options)`: `host` must have a height. Resolves `{ view, engine, link, seat }`; `link` and `seat` are `null`
without a server.

| Option | Meaning |
| --- | --- |
| `fonts` | `[{ family, url, bold?, italic?, fallback?, weight?, boldWeight? }]` |
| `loadFonts` | `'all'` loads every font at start; otherwise fallbacks first, others on use |
| `server`, `doc`, `pass`, `who`, `names` | a shared room; `pass` may be a function (asked again on reconnect); `names(who)` gives the name shown on a cursor |
| `snapshot`, `seat` | open these bytes, in this role, without a server |
| `against` | with `snapshot`: show it compared with this older snapshot |
| `lang`, `words` | the editor's own words (`en` or `ar`) and overrides |
| `profile`, `without` | `text`, `plain`, `pages`, or plugin names to switch off |
| `placeholder`, `hint` | grey text in an empty document, in an empty paragraph |
| `reading` | `true` or `'auto'` (under 640 px wide): single reading column |
| `upload(file)` | keeps an image file, resolves its URL; without it small images are embedded |
| `keeps(url)`, `resolve(url)` | which image URLs are already yours; where to fetch an image the document names |
| `sheet` | default page `{ width, height, rtl, … }` in points, when the document says none |
| `zoom`, `gaps` | initial zoom; `{ top, between, side }` space around pages in px |
| `cover`, `backdrop` | an image before the first page; one behind every page (letterhead) |
| `dropFloats`, `droppable` | dropped images float; commands a drag-and-drop may run |
| `caretHidden`, `gripsInCells` | hide the caret; show block grips inside table cells |
| `onSeat(seat)` | called when the server gives this user another role |

## The view

### Commands, questions and state

| Member | Does |
| --- | --- |
| `run(name, args?, { still?, force? })` | run a command; `true` if it changed something. `still` keeps the scroll; `force` runs it even when read-only |
| `can(name, args?)` | whether `run` would do anything here, for this user |
| `ask(name, args?)` | a question; an array of records |
| `look()` | `{ canUndo, canRedo, props, mixed, attrs, seen }` at the caret |
| `undo()`, `redo()` | |
| `together(fn)` | everything `fn` runs is one undo step |
| `amend(fn)` | add what `fn` does to the last undo step |
| `forced(fn)` | run `fn` ignoring `setEditable(false)` |
| `onChange(fn)` | `fn({ docChanged, selectionChanged, foldsChanged, pages, caret })` after each change; returns an unsubscribe function |
| `state` | `{ pages, caret, complete }` |
| `whenComplete()` | promise: every page is laid out |
| `setEditable(on)`, `editable` | read-only view, whatever the role |
| `focus()`, `destroy()` | |

### Content in and out

| Member | Does |
| --- | --- |
| `snapshot()` | the document as bytes |
| `html()`, `text({ between? })` | export as HTML, or plain text |
| `htmlOf(ref, through?)` | one block (or a run of blocks) as HTML |
| `bring(html, { after?, ref? })` | insert HTML at the caret, or after the block `after` (a ref, an id, or `true` for the end) |
| `replaceWith(html, ref, through?)` | replace a block (or run of blocks) with HTML; one undo step |
| `bringWord(file, { sheet?, left? })` | read a `.docx`; `sheet: true` also takes its page setup, headers and footers |
| `insertPicture(file, floats?)` | insert an image file at the caret |
| `count()` | `{ words, characters, spaced, pages, picked }` |
| `contents()` | insert or refresh a table of contents at the caret |
| `asIfAnswered(taken)` | snapshot with every open suggestion accepted (`true`) or rejected |
| `old()` | CLM profile only: the document as CLM's earlier editor's JSON |

### Selection and places

| Member | Does |
| --- | --- |
| `picked()` | the two ends of the selection |
| `pickedText()` | `{ text, from: { id, offset }, to }` |
| `where()` | the caret: `{ id, ref, offset }` |
| `before()` | text of the caret's block up to the caret |
| `linkAround()` | the link at the caret: `{ address, text, id, from, to }` |
| `stops(places)`, `nextStop(by)` | walk the user through places to fill with Tab, like template blanks |
| `pickField(id)`, `fieldPicked()`, `holdField(id)` | select a field; the selected field; keep its frame shown |
| `pictureHeld()`, `movePicture(image, { at?, float? })` | the selected image; move or float it |
| `describePicture(index)`, `cropPicture(index)` | ask for alt text; crop (result goes through `upload`) |
| `putAt(page, x, y, { name, args, float })` | run an insert command at a point on a page |
| `copyLooks()`, `dropLooks()` | format painter |
| `say(words)` | announce text to screen readers |

### Pages, layout and geometry

| Member | Does |
| --- | --- |
| `boxOf(record)` | a record's box in window pixels `{ left, top, width, height }` |
| `spot({ page, x, y })` | a page point inside the scrolling area |
| `pageTop(page)`, `pageSize(page)`, `leftOf(page)` | where a page is, in px |
| `pageWidth`, `pageHeight` | the first sheet's size |
| `sheetNow(page?)`, `pagesNow({ made? })` | the sheet in use; every page's setup |
| `pageSetup(settings, { apply?, page? })` | page size, margins, numbers; `apply`: `document`, `section`, `from`, `page` |
| `setZoom(z)`, `zoom`, `fitWidth()`, `fitPage()` | |
| `zoomTo(record, { around? })` | show a box (a field to fill on a phone) across the window, above the keyboard; returns a function that goes back |
| `setReading(on)`, `reading` | single-column reading layout |
| `printedPlace({ image } \| { field }, canvas?, width?)` | where a floating picture or field stands on the printed page, also in the reading layout; draws that page with it marked |
| `setGaps({ top, between, side })` | |
| `revealPage(page)`, `revealBlock(ref)` | scroll to it |
| `thumbnail(page, canvas, width?)` | draw a page thumbnail |
| `blockPositions(kind?)`, `fieldPositions()` | fast position lists without text |
| `cellsOn(page)`, `gridsOn(page)` | table cells and grid lines on a page, for your own handles |
| `setCover(url)`, `setBackdrop(url)` | |
| `families`, `fontsLoaded()`, `started` | fonts given, fonts loaded, start-up timings |

### Shown in this view only

These change what this user sees. Nothing is written to the document or sent to others.

| Member | Does |
| --- | --- |
| `mark(group, [{ ref, from, to, color }])` | colour text (search hits, AI findings); `onMark(group, stretch)` hears clicks |
| `standIn([{ ref, from, to, words, ink?, back?, struck? }])` | show other words in place of text (a proposed rewrite) |
| `chips([{ ref, icon, label }])` | small buttons at block starts; `onChip(chip)` hears clicks |
| `fold(id, on?, { whole? })`, `folded()`, `foldedWhole()` | collapse a clause to its title |
| `keepRoomAfter(ref, length)`, `roomsAfter()` | reserve space under a block for your own UI |
| `showComment(id, color?)` | highlight one comment's or anchor's text |
| `dress({ [fieldId]: { tint, ink } })` | colour fields |
| `fade(boxes)` | show boxes faded |
| `showLooks(on)` | in a comparison, include formatting-only changes |

### Find and replace

`find(words, { exactCase?, wholeWords? })` highlights every match and returns the count;
`pickFound(i)`, `replaceFound(words, i?)` (all when `i` is omitted, one undo step),
`foundOnward()`. Arabic matching ignores short vowels and treats all alef forms as one.

### Suggestions, people and versions

| Member | Does |
| --- | --- |
| `suggest(on, who)`, `suggesting` | suggesting mode (tracked changes) |
| `people()` | `[{ name, color, who }]` in the room; `onPeople(people)` on change |
| `compare(snapshot)` | show differences from another version on the pages, also one that shares no history (matched by its words); `compare(null)` ends it |
| `differences()` | the differences, each with its page, place and `actor`; between unrelated documents a changed field is an `object`, a block found elsewhere `moved` |
| `restorePreview(snapshot, { within? })` | what restoring would change, with a `hash` |
| `restoreTo(snapshot, { expect?, within? })` | go back to a version, one undo step; refused if the document changed since `expect`. `within: { clause: 'pay' }` (one block setting and value) restores only the blocks that say it |
| `link.versions()`, `link.saveVersion(name)`, `link.version(seq)` | saved versions on the server |
| `link.onState = (state) => …` | `live`, `away`, `refused`; `link.close()` |

### Hooks you assign

Set these to a function to take over an interaction.

| Hook | Called with |
| --- | --- |
| `onKey(event)` | every key first; return `true` to stop the editor handling it |
| `onField(field)`, `onFieldOver(field)`, `fieldCursor(field)` | a field clicked, hovered; the pointer over it |
| `onLink(address)` | Ctrl/⌘+click on a link |
| `askLink(now, at)` | Ctrl/⌘+K: return the new address (`''` removes, `null` cancels) |
| `onLinkBox(info)` | replace the popover shown at a link |
| `onComment(comments)` | a click on commented text |
| `onPut({ name, changed, id })` | something dropped from your UI was inserted |
| `onFocus(focused)`, `onZoom(zoom)` | |
| `onBlockHandle(info)` | draw your own block grip; also `blockHandleOf(block)`, `carryBlock(event, block, { press })` |
| `onPlus(block)` | the `+` beside a block |
| `onFind(replacing)`, `onFindNext(back)`, `covered()` | your own find bar (use `find="off"`) |
| `tooltips` | `false`, or `(element, words, keys)` to show tooltips yourself |

## Keyboard

Besides the usual (bold, italic, underline, undo, redo, select all):

| Keys | Does |
| --- | --- |
| Ctrl/⌘+Alt+1…6, +0 | heading level, paragraph |
| Ctrl/⌘+Shift+7, +8, +B, +S | numbered list, bulleted list, quote, strikethrough |
| Ctrl/⌘+Shift+L, E, R, J | align start, centre, end, justify |
| Ctrl/⌘+E, Ctrl/⌘+., Ctrl/⌘+, | code, superscript, subscript |
| Ctrl/⌘+K | link |
| Ctrl/⌘+Enter | page break |
| Ctrl/⌘+F, Ctrl/⌘+H, F3 | find, replace, next |
| Ctrl/⌘+Shift+V | paste without formatting |
| Alt+Shift+↑/↓ | move the block |
| Tab, Shift+Tab | indent; next cell in a table |
| Ctrl/⌘ with +, −, 0 | zoom |
| Escape, then Tab | leave the editor for the rest of the page |

Typed shortcuts: `- `, `1. `, `# `, `> `, `[] ` at a paragraph's start; `---` for a rule;
`**bold**`, `*italic*`, `~~strike~~`, `` `code` ``; a URL followed by a space becomes a link.
