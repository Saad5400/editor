# Getting started

This page puts the editor on a web page, with a toolbar, in about five minutes. No server, no
bundler.

## 1. Get the files

There is no npm package yet. Build the engine from the repository:

```bash
git clone https://github.com/Saad5400/editor && cd editor
cargo install wasm-bindgen-cli --version 0.2.130   # once; must match Cargo.toml
cargo xtask web                                    # builds shell/pkg and shell/spell-pkg
```

Rust installs itself from `rust-toolchain.toml` on the first `cargo` command. Or skip the build
and copy `shell/` from the [docs site](https://saad5400.github.io/editor/), which serves a built
copy.

Serve these folders from your site, side by side:

| Folder | What | Needed |
| --- | --- | --- |
| `shell/` | the JavaScript modules and `shell/pkg/` (the engine, about 4 MB, 1.4 MB gzipped) | always |
| your fonts | `.ttf`/`.otf` files the pages are set in | always |
| `shell/spell-pkg/`, `dictionaries/` | spell checking (the Arabic dictionary is 7 MB) | only with `spelling` |

Serve `.wasm` as `application/wasm`. Any static server works:
`python3 -m http.server 8000` from the repository root is enough to try it.

## 2. Put it on a page

The quickest way is the `<ed-editor>` element. It works in plain HTML, Vue, React, Svelte or
anything else that renders HTML.

```html
<!doctype html>
<html lang="en">
<body style="margin: 0">
    <script type="module" src="/shell/element.js"></script>
    <ed-editor toolbar menus style="height: 100vh"
        fonts='[{"family": "Crimson Text", "url": "/fonts/CrimsonText-Regular.ttf"},
                {"family": "Amiri", "url": "/fonts/Amiri-Regular.ttf"}]'></ed-editor>
</body>
</html>
```

The element must have a height: it scrolls inside itself. `lang` on the page (or on the
element) picks the language of the editor's own words, `en` or `ar`. The page direction picks
which side the sheet starts on: put `dir="rtl"` on the page for Arabic documents.

## 3. Talk to it

Wait for `ready`, then use the view:

```js
const editor = document.querySelector('ed-editor');
editor.addEventListener('ready', ({ detail: { view } }) => {
    view.bring('<h1>Service agreement</h1><p>This agreement is made between…</p>');
    view.run('toggle-bold');                      // a command
    console.log(view.ask('blocks'));              // a question
    view.onChange(({ docChanged }) => docChanged && save(view.snapshot()));
});
```

- `view.run(name, args)` changes the document. Every change is one undo step.
- `view.ask(name, args)` reads it and answers an array of records.
- `view.onChange(fn)` is called after every change, and returns a function that stops it.

All commands and questions are listed in [Commands](commands.md); the full JavaScript surface is
in the [API reference](api.md).

## 4. Save and load

Without a server, the document lives in the page. Save it as bytes and open it again later:

```js
const bytes = view.snapshot();                  // Uint8Array: store it anywhere
editor.snapshot = bytes;                        // set before the element is added to the page
```

Also handy: `view.html()` (HTML with formatting), `view.text()` (plain text), and
`await view.bringWord(file)` to read a `.docx`. PDF and Word output are made by the server or
by [`editor-cli`](cli.md); see [Word and PDF](files.md).

For several people writing the same document, add a server: see
[Collaboration](collaboration.md).

## Without the element

`mount()` is the same thing as a function, for when you want to place each part yourself:

```js
import { mount } from '/shell/mount.js';
import { toolbar } from '/shell/toolbar.js';

const host = document.getElementById('pages');    // must have a height
const { view } = await mount(host, {
    fonts: [{ family: 'Crimson Text', url: '/fonts/CrimsonText-Regular.ttf' }],
    lang: 'en',
    placeholder: 'Start writing…',
});
toolbar(view, document.getElementById('bar'), { lang: 'en' });
```

`shell/plain.html` in the repository is the smallest working page; `shell/demo.html` is the full
UI.

## Fonts

The engine measures text itself, so it needs the font files, not CSS font names.

- Give one entry per file: `{ family, url, bold?, italic?, fallback?, weight?, boldWeight? }`.
- The fonts marked `fallback: true` (or else the first family) are loaded at once and used for
  letters a font lacks; other families load when the document first uses them
  (`loadFonts: 'all'` loads everything up front).
- A family with only a regular file still shows bold and italic: the engine draws it heavier or
  slanted, the same on screen and in the PDF.
- A variable font is one file: say which weight is regular and which is bold,
  `{ family: 'Readex Pro', url, weight: 300, boldWeight: 600 }`.
- If a server or `editor-cli` makes PDFs of the same documents, give it the **same font files**,
  or lines break differently.

## Read-only, phones, and other options

```js
view.setEditable(false);                 // read-only, whatever the user's role
await mount(host, { reading: 'auto' });  // narrow screens get a single reading column
await mount(host, { profile: 'text' });  // fewer features: no tables, images, fields…
```

The other `mount` options (images upload, cover page, zoom, page size) are in the
[API reference](api.md#mount-options).
