# 0052 — A bar of buttons, ready

Status: accepted, 2026-11-12. Source: the goal that the editor be as easy to put on a page as the one it replaces: until now every application made its buttons from nothing, with `shell/index.html` to copy from.

## Decisions

1. `shell/toolbar.js` gives `toolbar(view, host, options)`: a bar of buttons over a view. It is
   the application's side of the bridge, written with what any application has — `view.run`,
   `view.can`, `view.look`, `view.onChange` — and nothing of its own in the engine. An
   application that wants another bar loses nothing by making it.
2. What the bar holds is a list: names of ready items, `'|'` for a gap, and items the
   application hands over (a button, a list to choose from, a colour). A ready item is no more
   than such an item; `ITEMS` and `STANDARD` are exported to build on.
3. A button is lit by what the caret's place has and grey where its command would do nothing
   (`view.can`) or the document is shown to be read only. Many changes in one turn are shown once.
4. The bar never takes the keyboard from the pages: a press on a button does not move the
   focus, and after a choice in a list the focus goes back.
5. Its words are Arabic or English by the page's language, any of them replaced by the
   application; its look is CSS variables (`--ed-bar-*`), with no style sheet to load. Its
   drawings are paths in the file. Those that point along the line turn with the direction.
6. The element takes it by an attribute: `<ed-editor toolbar>`, or `toolbar="bold italic | undo"`.

## Not done

A menu on a button (a table's size chosen on a grid, colours offered as a row of swatches), a
bar that folds what does not fit into a "more" button, a bar that floats over what is picked.
