# Customising

Everything on this page is JavaScript and CSS: no Rust, no rebuild. To add new kinds of content
or commands to the engine itself, see [Writing a plugin](plugins.md). Colours and sizes are on
[Theming](theming.md).

## The toolbar

```html
<ed-editor toolbar></ed-editor>                                        <!-- the standard set -->
<ed-editor toolbar="bold italic underline | bullets numbers | undo redo"></ed-editor>
```

Or next to a view you mounted yourself:

```js
import { toolbar, STANDARD } from '/shell/toolbar.js';

const bar = toolbar(view, document.getElementById('bar'), {
    items: [...STANDARD, '|', myItem],   // names, '|' for a gap, or item objects
    lang: 'en',
    words: { bold: 'Strong' },           // rename any item
    rows: 'one',                         // 'one' | 'wrap' | 'scroll'
});
bar.refresh();                           // after your own state changed
bar.destroy();
```

Built-in items (`ITEMS` in `shell/toolbar.js`): `undo` `redo` `painter` `block` `font` `size`
`line` `zoom` `find` `count` `bold` `italic` `underline` `strike` `code` `superscript`
`subscript` `color` `highlight` `link` `clear` `align-start` `align-center` `align-end`
`align-justify` `rtl` `ltr` `bullets` `numbers` `legal` `checks` `indent` `outdent` `quote`
`rule` `note` `notes-place` `page-break` `table` `picture` `symbols` `contents`.

`rows: 'one'` keeps one row at any width and moves what does not fit behind a "more" button.
On the element: `toolbar-rows="one"`. The element's `tools` and `toolWords` properties are the
`items` and `words` options.

### Your own item

An item is an object. The toolbar calls `on` and `can` after every change with `view.look()`:

```js
const signatureLine = {
    name: 'signature-line',
    label: 'Signature line',                       // the button's text and tooltip
    icon: '<svg viewBox="0 0 16 16"><path d="M2 12h12"/></svg>', // optional, sanitised
    keys: 'Mod+Shift+L',                           // shown in the tooltip only
    run: (view) => view.together(() => {
        view.run('insert-rule');
        view.run('insert-text', { text: 'Signature: ' });
    }),
    can: (view) => view.can('insert-rule'),        // greyed out when false
    on: (look) => false,                           // highlighted when true
};
```

- `options: [[value, label], …]` makes it a drop-down; `on(look)` then returns the value to show
  and `run(view, value)` receives the one picked.
- `input: 'color'` makes it a colour picker; `run(view, color)` gets `0xRRGGBBAA` or `null`.
- `look` is `{ canUndo, canRedo, props, mixed, attrs, seen }`: `props` are text properties at the
  caret (`bold`, `size`, `color`, `link`…), `attrs` the block's (`align`, `level`, `list`…),
  `mixed` the properties only part of the selection has, and `seen` how text is actually shown
  (`{ bold, italic, underline, strike }`; a heading is seen bold even if its text says nothing).
  Light buttons by `seen`.

### Your own toolbar from scratch

You do not need the shell's toolbar at all. Any UI can drive the editor with four calls:

```js
const button = document.querySelector('#bold');
button.onclick = () => view.run('toggle-bold');
view.onChange(() => {
    const look = view.look();
    button.classList.toggle('on', look.seen.bold === true);
    button.disabled = !view.can('toggle-bold');
});
```

`shell/index.html` in the repository is a larger hand-made toolbar to copy from.

## Menus

```html
<ed-editor menus></ed-editor>
```

```js
import { menus, SLASH, CONTEXT } from '/shell/menus.js';

const menu = menus(view, {
    picked: ['bold', 'italic', 'link'],        // the small bar over selected text
    slash: [...SLASH, '|', myItem],             // the list at '/' and at '+' beside a block
    context: [...CONTEXT],                      // right-click
    plus: false,                                // no '+' beside blocks
    greyed: true,                               // show unavailable entries greyed, not hidden
});
menu.destroy();
```

The parts and their defaults: `picked` (`PICKED`), `slash` (`SLASH`), `block` (`BLOCK`, the
grip beside a block), `context` (`CONTEXT`), `table` (`TABLE`, a bar at the caret's table),
`picture` (`PICTURE`), `grips: { row, column, table, cell }` (`ROW_GRIP`, `COLUMN_GRIP`,
`TABLE_GRIP`, `CELL_GRIP`). `false` turns a part off.

An entry is a name from `ENTRIES`, a toolbar item name, `'|'`, `{ heading: 'Insert' }`, or an
object `{ name, label, run(view), can?(view), icon?, keys?, items? }`. `items` opens a sub-menu;
`panel(view, { rect, anchor, close, dir })` in place of `run` opens a panel of your own (a colour
picker, say) at the entry's place.

Each list carries `data-list` (`context`, `slash`, `plus`, `block`, `row-grip`…) and
`data-depth` for your CSS.

## Keys

`view.onKey = (event) => true` takes a key before the editor does; return `true` if you
handled it:

```js
view.onKey = (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key === 's') {
        save(view.snapshot());
        return true;
    }
    return false;
};
```

The built-in shortcuts are listed in [API: keys](api.md#keyboard).

## Words and languages

The editor's own words (tooltips, menus, dialogs) come in English and Arabic. `lang` (`en` or
`ar`) is read from the `lang` option, or the nearest `lang` attribute on the page. **Any other
value falls back to Arabic**, so for another language pass `lang: 'en'` and your own words:

```js
import { WORDS as BAR } from '/shell/toolbar.js';
import { WORDS as MENU } from '/shell/menus.js';
import { WORDS as VIEW } from '/shell/editor.js';

const fr = { bold: 'Gras', italic: 'Italique', undo: 'Annuler' /* … */ };
await mount(host, { lang: 'en', words: { copy: 'Copier', paste: 'Coller' } });
toolbar(view, bar, { lang: 'en', words: fr, dir: 'ltr' });
menus(view, { lang: 'en', words: fr });
```

`Object.keys(BAR.en)` (and `MENU.en`, `VIEW.en`, `WORDS.en` in `find.js` and `ruler.js`) lists
every key to translate. The toolbar and menus read right to left when `lang` is `ar`; `dir`
overrides it.

Tooltips: set `view.tooltips` before creating bars. Unset, the editor draws its own
(`.ed-tip`); `false` uses the browser's `title`; a function `(element, words, keys)` lets your
app show them (it is called again with `(element, null)` to hide).

## An editor that offers less

A **profile** switches plugins off for one editor. Their commands do nothing, typing and pasting
cannot create their content, and a Word file brings it in as plain paragraphs. A document that
already holds such content still shows it.

```js
await mount(host, { profile: 'text' });   // text, headings, lists, quotes, links
await mount(host, { profile: 'plain' });  // paragraphs with formatting only
await mount(host, { profile: 'pages' });  // write nothing; place and fill fields on fixed pages
await mount(host, { without: ['table', 'image', 'comment'] });
```

Plugin names: `table`, `image`, `field`, `clause`, `rule`, `comment`, `suggest`, `note`,
`heading`, `list`, `quote`, `marks`, `paste`, `editing`, `paragraph`. Set `hint` or
`placeholder` to show grey help text in an empty paragraph or an empty document.

## Things dragged in from your UI

A list beside the pages (fields, clauses, snippets) can be dragged onto them. The drop runs a
command where it lands:

```js
import { DRAGGED } from '/shell/editor.js';

chip.draggable = true;
chip.addEventListener('dragstart', (event) => {
    event.dataTransfer.setData(DRAGGED, JSON.stringify({
        name: 'insert-field',
        args: { name: 'Buyer', type: 'text', width: 150 * 64, height: 18 * 64 },
        float: 'auto',
    }));
});
```

Only commands that insert something are run from a drop (`insert-field`, `insert-image`,
`insert-clause`, `insert-table`, `insert-rule`); `mount(host, { droppable: [...] })` allows
others. `view.putAt(page, x, y, { name, args, float })` does the same from code.

## Your own handles, bubbles and panels

The shell exposes the positions it uses, so you can draw your own UI over the pages:

- `view.boxOf(record)` turns any record with `page, x, y, width, height` into window pixels.
- `view.picked()`, `view.where()`, `view.pickedText()`, `view.before()` describe the selection.
- `view.onBlockHandle = (info) => …` replaces the grip beside blocks with yours;
  `view.carryBlock(event, block)` drags a block from your grip.
- `view.onLinkBox`, `view.askLink`, `view.onField`, `view.onComment`, `view.onChip` hand the
  matching interactions to your app.

The [API reference](api.md) lists them all.
