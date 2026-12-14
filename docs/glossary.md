# Glossary

The code and the decision records use plain words of their own, often instead of the usual
technical term. This table maps them, so you can read the code and search for the right name.

| In the code | Usual term | Notes |
| --- | --- | --- |
| **actor** | client id, site id | who wrote an element; half of every id `(actor, counter)` |
| **amend** | append to last undo step | `view.amend(fn)` |
| **answer**, **ask**, **question** | query | `view.ask(name)`; a plugin registers it with `Registrar::answer` |
| **Applied** | command result | `Yes` or `NotApplicable` |
| **asides** | footnote placement | blocks set at the foot of the page their reference is on |
| **attr** | node attribute | belongs to a block: `align`, `level` |
| **Au** | length unit | 1/64 point, a whole number |
| **before** (hook) | command interceptor | a plugin acting before another plugin's command |
| **bring** | insert HTML | `view.bring(html)` |
| **carried**, **carries** | clipboard payload | what a block or object writes so pasting recreates it |
| **chip** | inline button | a small button beside a block (`view.chips`) |
| **clean** | final copy | file without field colours, left-out clauses or open suggestions |
| **display list** | render list | what one page draws: glyphs, lines, images, boxes |
| **dress** | local field colours | colours shown in one view only |
| **ends** | headers and footers | `ask('ends')` |
| **fold** | collapse | a clause shown as its title only, in one view |
| **forced** | bypass read-only | `view.forced(fn)`, `run(…, { force: true })` |
| **furniture** | page decoration | drawn on every page outside the text flow (page numbers) |
| **grip** | drag handle | beside a block, or on a table's row or column |
| **head**, **foot** | header, footer | `add-page-head`, `add-page-foot` |
| **keep_quiet**, **quiet**, `without` | disable plugins | `engine.keep_quiet('table image')`, `mount({ without })` |
| **labels** | list numbering | what list items and clauses are numbered with |
| **lays_over** | highlight layer | a colour drawn behind text on everyone's pages |
| **look**, **looks** | formatting, marks | `view.look()`; "set-looks" sets text properties |
| **normaliser** | normalisation pass | runs after every change to keep the document valid |
| **old** | legacy JSON | CLM's earlier (Tiptap) editor format; CLM profile only |
| **outsider** | redacted copy | the copy given to someone outside the workspace (`editor-cli outsider`) |
| **party** | signer role | `party:<name>` fills only that party's fields |
| **pass** | access token | signed by your app, checked by the server |
| **picked** | selection | `view.picked()`, `pickedText()` |
| **policy** | access policy | what a seat may do; checked per operation |
| **product** | build preset | a list of plugins plus a blank document and a policy (`products/clm`) |
| **profile** | feature preset | `text`, `plain`, `pages`: plugins switched off in one editor; in `editor-cli`, the product's extras (`--profile clm`) |
| **prop** | text property, mark | belongs to a stretch of text: `bold`, `size`, `link` |
| **prose** | document as flow | the document read as paragraphs, for Word and HTML writers |
| **range** | annotation | sits over text without changing it: comments, anchors |
| **ref** | block name | your app's name for a block (`set-ref`) |
| **room** | (1) document session, (2) reserved space | (1) one per document on the server; (2) space a plugin reserves on every page |
| **seat** | role | `owner`, `editor`, `suggester`, `commenter`, `reader`, `party:<name>` |
| **seen** | computed style | how text is actually shown, block and text together |
| **seq** | revision number | grows with every confirmed change |
| **sequencer** | ordering server | puts everyone's transactions in one order |
| **sheet** | page setup | page size, margins, direction |
| **snapshot** | serialised document | `view.snapshot()`: the document's bytes |
| **stand-in**, **standIn** | inline preview | other words shown in place of text, in one view |
| **stands** | page-anchored blocks | parts placed on every page that can be edited (headers, footers) |
| **stops** | tab stops through a form | places the user walks with Tab (`view.stops`) |
| **suggestion** | tracked change | waits for `accept-suggestion` or `reject-suggestion` |
| **together** | batch, transaction | `view.together(fn)`: one undo step |
| **told**, `Told` | answer record | one record of a question's answer; `at` adds its page position |
| **Tx** | transaction builder | what a command changes the document through |
| **wire** | protocol | the bytes between the shell and the engine (`shell/wire.js`) |
| **World** | test fixture | a document, an editor and pages with real fonts, in tests |
| **writers** | authors | everyone whose writing is in a document, by `actor` |
