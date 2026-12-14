# Examples

Each example is one small HTML page. Open it, then read its source: everything it does is in
that one file (plus `examples/fonts.js`, the font list they share). They load the same built
engine as the [playground](playground/index.html).

| Example | Shows |
| --- | --- |
| [Minimal embed](examples/minimal.html) | `mount()` on a `div`, three plain HTML buttons driving `run`, `look` and `count` |
| [Custom toolbar items](examples/toolbar-item.html) | the ready toolbar with a button, a highlight toggle (`on`) and a drop-down of your own |
| [Pages and PDF](examples/pages.html) | page size, orientation, margins, page numbers, a header, thumbnails, the reading column, and the request `editor-cli` turns into a PDF |
| [Word files](examples/word.html) | opening a `.docx` as a new document with its page setup; saving HTML and text |
| [A command of your own](examples/custom-command.html) | several commands as one undo step, on the toolbar, in the `/` menu and on a key |

A new kind of content (a node, a mark, a command the engine runs) needs Rust: see
[Writing a plugin](plugins.md).

<iframe src="examples/minimal.html" title="Minimal embed" style="width: 100%; height: 420px; border: 1px solid #dee2e6; border-radius: 6px"></iframe>

To run the examples locally: `cargo xtask site`, then serve `target/site` with any static server
(`python3 -m http.server -d target/site 8000`) and open <http://localhost:8000/examples.html>.
