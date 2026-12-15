# الأوامر والأسئلة {#commands-and-questions}

كل أمر (command) (`view.run(name, args)`، أو `POST /v1/docs/<doc>/run`) وكل سؤال (question)
(`view.ask(name, args)`، أو `POST …/ask`) في محرر العقود، مرتّبة حسب الإضافة (plugin) التي تأتي به.
وما يأخذه كل منها مكتوب فوق الثابت الذي يحمل اسمه في `plugins/<plugin>/src/lib.rs`.
تُولَّد هذه الصفحة بالأمر `cargo run -q -p ed-product-clm --example commands`.

| الإضافة | الأوامر | الأسئلة |
| --- | --- | --- |
| `clause` | `insert-clause`, `pick-clause-body`, `remove-clause`, `set-clause`, `set-clause-wording`, `unwrap-clause` | `clauses` |
| `comment` | `add-anchor`, `add-comment`, `edit-comment`, `remove-comment`, `reopen-comment`, `reply-comment`, `settle-comment` | `anchors`, `comments` |
| `document` | `add-page-foot`, `add-page-head`, `insert-section`, `remove-page-foot`, `remove-page-head`, `remove-section`, `set-footer`, `set-header`, `set-page`, `set-page-foot`, `set-page-head`, `set-section` | `ends`, `sections` |
| `editing` | `back-tab`, `delete-backward`, `delete-forward`, `insert-line-break`, `insert-text`, `split-block`, `tab` |  |
| `field` | `insert-field`, `pick-field`, `remove-field`, `set-field`, `settle-fields` | `fields` |
| `field-looks` | `set-field-looks` |  |
| `heading` | `set-heading`, `set-heading-numbered` |  |
| `image` | `insert-image`, `remove-image`, `set-image-alt`, `set-image-lock`, `set-image-place`, `set-image-size`, `set-image-source`, `set-image-wrap` | `images` |
| `languages` | `set-languages`, `set-row-show`, `split-languages`, `unsplit-languages` | `languages` |
| `list` | `indent-list`, `outdent-list`, `set-list-start`, `toggle-check`, `toggle-list` | `checks` |
| `marks` | `set-color`, `set-font`, `set-highlight`, `set-link`, `set-looks`, `set-raise`, `set-size`, `toggle-bold`, `toggle-code`, `toggle-italic`, `toggle-strike`, `toggle-underline` | `fonts` |
| `note` | `insert-note`, `remove-note`, `set-notes-place` | `notes` |
| `paragraph` | `add-block`, `move-block`, `move-block-down`, `move-block-up`, `pick-block`, `remove-block`, `set-align`, `set-block-edges`, `set-block-fill`, `set-direction`, `set-indent`, `set-keep`, `set-line-height`, `set-ref`, `set-spacing`, `set-tabs`, `set-text-size`, `write-block` | `blocks` |
| `paste` | `paste`, `put-clause-wording` |  |
| `quote` | `toggle-quote` |  |
| `rule` | `insert-rule` |  |
| `suggest` | `accept-suggestion`, `reject-suggestion`, `reopen-suggestion` | `suggestions` |
| `table` | `add-column`, `add-row`, `clear-cells`, `delete-column`, `delete-row`, `delete-table`, `duplicate-column`, `duplicate-row`, `insert-table`, `merge-cells`, `move-column`, `move-row`, `pick-column`, `pick-row`, `pick-table`, `set-cell-align`, `set-cell-fill`, `set-column-width`, `set-row-height`, `set-rows-whole`, `set-table-header`, `set-table-lines`, `set-table-lock`, `set-table-room`, `set-table-side`, `set-table-titles`, `split-cell` | `cells` |
