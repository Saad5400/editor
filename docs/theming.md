# Theming

What is **on** a page (text, tables, the page's own colours) belongs to the document and its
fonts. Everything the shell draws **around** it (toolbar, menus, grips, tooltips, the caret and
selection colours) takes its colours, sizes and fonts from CSS custom properties. Set them on any
element that contains the editor.

## A dark toolbar in six lines

```css
ed-editor {
    --ed-bar-back: #1f2329;  --ed-bar-ink: #e9ecef;  --ed-bar-line: #343a40;
    --ed-bar-hover: #2b3036; --ed-bar-on: #364fc7;   --ed-bar-on-line: #4c6ef5;
    --ed-list-back: #1f2329; --ed-list-ink: #e9ecef; --ed-list-on: #2b3036;
    --ed-tip-back: #000;     --ed-tip-ink: #fff;
}
```

The [playground](playground/index.html) has a theme switch that sets these, to see them live.

## The variables

Defaults are in brackets where they are fixed sizes; colours default to a light grey theme.

| Part | Variables |
| --- | --- |
| Toolbar and small bars | `--ed-bar-back`, `--ed-bar-ink`, `--ed-bar-line`, `--ed-bar-hover`, `--ed-bar-on` (a lit button), `--ed-bar-on-line`, `--ed-bar-field` (drop-downs), `--ed-bar-focus`, `--ed-bar-size` (button size), `--ed-bar-round`, `--ed-bar-gap`, `--ed-bar-pad`, `--ed-bar-font` |
| Floating bars and popovers | `--ed-float-back`, `--ed-float-pad` (3px 4px), `--ed-float-radius` (8px), `--ed-float-shadow` |
| Menus and lists | `--ed-list-back`, `--ed-list-ink`, `--ed-list-line`, `--ed-list-on` (the highlighted entry), `--ed-list-hover`, `--ed-list-shadow`, `--ed-list-font`, `--ed-list-radius` (8px), `--ed-list-width` (190px minimum), `--ed-list-pad` (4px), `--ed-list-gap` (8px), `--ed-list-item-height`, `--ed-list-item-pad` (6px 10px), `--ed-list-item-radius` (6px), `--ed-list-icon-size` (16px), `--ed-list-icon`, `--ed-list-keys` |
| Menu headings | `--ed-list-heading-pad`, `--ed-list-heading-font`, `--ed-list-heading-ink`, `--ed-list-heading-case` |
| Table grips | `--ed-table-grip`, `--ed-table-grip-ink`, `--ed-table-grip-on`, `--ed-table-grip-on-ink`, `--ed-table-grip-size` (10px), `--ed-table-grip-length` (0.05–1 of the row or column), `--ed-table-grip-radius` (4px), `--ed-table-grip-icon-size` (0px: no dots), `--ed-table-corner-size`, `--ed-table-cell-grip-size` (12px), `--ed-table-add`, `--ed-table-add-font`, `--ed-table-add-size` (12px), `--ed-table-pick` (outline of selected cells) |
| Block grip and `+` | `--ed-grip-gap` (6px), `--ed-grip-width` (14px), `--ed-grip-height` (18px), `--ed-grip-back`, `--ed-grip-ink`, `--ed-grip-hover`, `--ed-grip-radius` (3px), `--ed-grip-rest` (opacity at rest, 0.55), `--ed-plus-width` (16px), `--ed-plus-height` (18px), `--ed-plus-ink`, `--ed-plus-font` |
| What the grip and `+` stand on | `--ed-block-handle-back`, `--ed-block-handle-border` (a full `border` value), `--ed-block-handle-radius` (6px), `--ed-block-handle-shadow` |
| A dragged block | `--ed-carry-ghost-back`, `--ed-carry-ghost-border`, `--ed-carry-ghost-radius`, `--ed-carry-ghost-shadow`, `--ed-carry-ghost-opacity` |
| Pages | `--ed-page-radius`, `--ed-page-shadow` (screen only) |
| Caret and selection | `--ed-caret` (black), `--ed-selection`, `--ed-selection-text`, `--ed-cells-picked` |
| Spelling | `--ed-spell-color` (red) |
| Tooltips | `--ed-tip-back`, `--ed-tip-ink`, `--ed-tip-line`, `--ed-tip-radius` (6px), `--ed-tip-shadow`, `--ed-tip-font`, `--ed-tip-keys` |
| Find and replace | `--ed-find-back`, `--ed-find-ink`, `--ed-find-line`, `--ed-find-accent`, `--ed-find-accent-ink`, `--ed-find-hover`, `--ed-find-radius` (10px), `--ed-find-shadow`, `--ed-find-font`, `--ed-find-pad` (8px), `--ed-find-gap` (6px), `--ed-find-item-height` (28px), `--ed-find-item-radius` (6px), `--ed-find-field-width` (190px) |
| Ruler | `--ed-ruler-back`, `--ed-ruler-ink`, `--ed-ruler-accent`, `--ed-ruler-margin`, `--ed-ruler-font` |
| Fields and image frames | `--ed-field-over`, `--ed-field-frame` (corner brackets), `--ed-frame-line`, `--ed-field-carried`, `--ed-field-carried-opacity`, `--ed-drop-chip`, `--ed-drop-chip-line`, `--ed-drop-caret` |
| Chips beside blocks | `--ed-chip-size` (22px), `--ed-chip-gap` (8px), `--ed-chip-back`, `--ed-chip-ink`, `--ed-chip-hover`, `--ed-chip-radius`, `--ed-chip-shadow`, `--ed-chip-icon-size` (12px) |
| Words shown in place (`view.standIn`) | `--ed-stand-in-ink`, `--ed-stand-in-back`, `--ed-stand-in-struck-ink`, `--ed-stand-in-struck-back` |

## Classes and parts

When a variable is not enough, style the elements directly:

- `.ed-host` is the scrolling area, `.ed-page` each page.
- `.ed-bar` is the toolbar; each button carries `data-item="<name>"`.
- `.ed-list` is a menu, with `data-list` (`context`, `slash`, `plus`, `block`, `row-grip`,
  `column-grip`, `table-grip`, `cell-grip`) and `data-depth`; also the class `ed-list-<kind>`.
- `.ed-tip` is a tooltip, `.ed-cells-picked` the outline of selected cells,
  `.ed-at-table` the table bar.
- The block grip, its `+` and their background carry `part="grip"`, `part="plus"` and
  `part="block-handle"`.

The toolbar and menus add their own `<style>` once to the document (or to the shadow root they
are in), so they work inside a shadow DOM too.
