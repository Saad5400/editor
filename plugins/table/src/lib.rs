//! Tables: rows and columns of cells, each cell holding blocks of text, ruled with lines.

mod layout;

use std::sync::Arc;

use ed_api::base::{Au, IdRangeSet};
use ed_api::display::Color;
use ed_api::layout::{Flow, Model};
use ed_api::model::{
    AttrKey, AttrValue, Axis, Body, Document, LineId, Node, NodeId, NodePos, Op, RegionId, Side, TextProps,
    cell_child_id,
};
use ed_api::{
    Applied, Args, AttrSpec, CommandError, Content, HIDDEN, Name, NodeSpec, Plugin, RegisterError, Registrar,
    Scope, Told, Touched, Tx, ValueType, attr_key, is_hidden, kind_id,
};
use ed_plugin_editing as editing;
use ed_plugin_paragraph as paragraph;

pub use layout::{Lines, PAD, PAD_V, RULE, Ruled, Shade, TableLayout};

pub const ID: &str = "table";
pub const NODE: &str = "table";
pub const CELL: &str = "table-cell";

/// A new table of `rows` by `cols` after the caret's block; the caret goes into its first cell.
pub const INSERT_TABLE: &str = "insert-table";
/// A new row below the caret's, or above it with `before`.
pub const ADD_ROW: &str = "add-row";
/// A new column after the caret's, or before it with `before`.
pub const ADD_COLUMN: &str = "add-column";
/// A row like the caret's under it, with what its cells hold and how they look; and a column like
/// the caret's beside it. Not where a cell that lies over others is among them.
pub const DUPLICATE_ROW: &str = "duplicate-row";
pub const DUPLICATE_COLUMN: &str = "duplicate-column";
/// Move the caret's row one place down, or with `before` true one place up; and the caret's column
/// one place on, or with `before` true one place back. The caret goes with it. Not where a cell
/// that lies over others is among its cells, and not past the table's edge.
pub const MOVE_ROW: &str = "move-row";
pub const MOVE_COLUMN: &str = "move-column";
pub const DELETE_ROW: &str = "delete-row";
pub const DELETE_COLUMN: &str = "delete-column";
pub const DELETE_TABLE: &str = "delete-table";
/// Make one cell of the cells that what is picked reaches from and to, across and down; what the
/// others held goes into it.
pub const MERGE_CELLS: &str = "merge-cells";
/// Make the caret's merged cell the cells it lay over again.
pub const SPLIT_CELL: &str = "split-cell";
/// Give the caret's column — or column `col` of the caret's table — a `width` in 1/64 point; without
/// one it shares the room that is left.
pub const SET_COLUMN_WIDTH: &str = "set-column-width";

/// Say which lines the caret's table is drawn with: `value` is `none`, `between` (only the lines down
/// between its columns) or nothing for all of them.
pub const SET_TABLE_LINES: &str = "set-table-lines";
/// Pick the whole row the caret is in, from the start of its first cell to the end of its last: what
/// a command about cells, or the erase key, then acts on.
pub const PICK_ROW: &str = "pick-row";
/// Pick the whole column the caret is in, from its first cell to its last.
pub const PICK_COLUMN: &str = "pick-column";
/// Pick every cell of the caret's table.
pub const PICK_TABLE: &str = "pick-table";
/// On a table: how many rows at its head are shown again at the top of every page it goes on to.
pub const HEADER: &str = "table-header";
/// The grey behind a cell of titles.
pub const TITLES_FILL: i64 = 0xF5F5_F5FF;
/// Make the first row of the caret's table (`row`), its first column (`column`), or both, cells
/// of titles — grey behind them and their words bold — or, with `false`, plain cells again.
/// A cell that has a colour of its own behind it keeps that colour.
pub const SET_TABLE_TITLES: &str = "set-table-titles";
/// Say how many rows at the head of the caret's table are shown again on each page: `rows`, or
/// nothing for none.
pub const SET_TABLE_HEADER: &str = "set-table-header";
/// On a table: the room above and below what each of its cells holds, and the room above and
/// below the table itself, in 1/64 point; a table that says none has the usual.
pub const PAD_DOWN: &str = "table-pad-down";
pub const SPACE_BEFORE: &str = "table-space-before";
pub const SPACE_AFTER: &str = "table-space-after";
/// Say any of the three for the caret's table: `pad-down`, `before`, `after`; nothing takes one away.
pub const SET_TABLE_ROOM: &str = "set-table-room";
/// Whether a row of the table stays on one page: one that does not fit where it comes starts the
/// next page, where another table's row would go on over the two.
pub const ROWS_WHOLE: &str = "table-rows-whole";
/// Say whether the rows of the caret's table stay whole: `value`, true or false.
pub const SET_ROWS_WHOLE: &str = "set-rows-whole";
/// On a table: `other` where its first column stands at the other side than the text of its page
/// starts at — a table read from the left in a document read from the right, or the other way.
pub const SIDE: &str = "table-side";
pub const OTHER: &str = "other";
/// Say which side the caret's table starts at: `value` `other`, or nothing for its page's own.
pub const SET_TABLE_SIDE: &str = "set-table-side";
/// The colour of a table's lines, four bytes: red, green, blue, how solid. Black without it.
/// `set-table-lines` says it under `color`.
pub const LINE_COLOR: &str = "table-line-color";
/// True on a table whose columns and rows keep the sizes they have: nothing makes them wider,
/// narrower or taller until it is taken off.
pub const LOCKED: &str = "table-locked";
/// Say whether the caret's table keeps its sizes: `value`, true or false.
pub const SET_TABLE_LOCK: &str = "set-table-lock";
/// None of them is more than this.
const MOST_ROOM: i64 = 200 * 64;

/// A length a table says under a name, within what such a length may be.
pub(crate) fn length_of(node: &Node, name: &str) -> Option<Au> {
    match node.attr(key(name)) {
        Some(AttrValue::Int(length)) => i32::try_from((*length).clamp(0, MOST_ROOM)).ok().map(Au),
        _ => None,
    }
}

/// The room above and below what a cell of this table holds.
pub(crate) fn pad_of(node: &Node) -> Au {
    length_of(node, PAD_DOWN).unwrap_or(layout::PAD_V)
}

/// Whether a table's first column stands at the other side than its page's text starts at.
pub(crate) fn flipped(node: &Node) -> bool {
    matches!(node.attr(key(SIDE)), Some(AttrValue::Str(side)) if &**side == OTHER)
}

fn set_side(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(side)) if &**side == OTHER => Some(AttrValue::Str(Arc::clone(side))),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let Some(at) = here(tx).filter(|at| flipped(&at.table) != value.is_some()) else {
        return Ok(Applied::NotApplicable);
    };
    tx.set_attr(at.table.id(), key(SIDE), value)?;
    Ok(Applied::Yes)
}

/// Whether a table says its rows stay on one page.
pub(crate) fn whole_of(node: &Node) -> bool {
    matches!(node.attr(key(ROWS_WHOLE)), Some(AttrValue::Bool(true)))
}

fn set_whole(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null | AttrValue::Bool(false)) => None,
        Some(AttrValue::Bool(true)) => Some(AttrValue::Bool(true)),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let Some(at) = here(tx).filter(|at| whole_of(&at.table) != value.is_some()) else {
        return Ok(Applied::NotApplicable);
    };
    tx.set_attr(at.table.id(), key(ROWS_WHOLE), value)?;
    Ok(Applied::Yes)
}

/// The room a table says, and the command that says it.
fn room(r: &mut Registrar<'_>, table: &Name) -> Result<(), RegisterError> {
    for name in [PAD_DOWN, SPACE_BEFORE, SPACE_AFTER] {
        r.attr(AttrSpec {
            name: Name::new(name),
            value: ValueType::Int,
            on: Scope::Only(vec![table.clone()]),
        })?;
    }
    r.attr(AttrSpec {
        name: Name::new(ROWS_WHOLE),
        value: ValueType::Bool,
        on: Scope::Only(vec![table.clone()]),
    })?;
    r.command(&Name::new(SET_ROWS_WHOLE), set_whole)?;
    r.attr(AttrSpec { name: Name::new(SIDE), value: ValueType::Str, on: Scope::Only(vec![table.clone()]) })?;
    r.command(&Name::new(SET_TABLE_SIDE), set_side)?;
    r.attr(AttrSpec {
        name: Name::new(LINE_COLOR),
        value: ValueType::Int,
        on: Scope::Only(vec![table.clone()]),
    })?;
    r.attr(AttrSpec {
        name: Name::new(LOCKED),
        value: ValueType::Bool,
        on: Scope::Only(vec![table.clone()]),
    })?;
    r.command(&Name::new(SET_TABLE_LOCK), set_lock)?;
    r.command(&Name::new(SET_TABLE_ROOM), set_room)
}

fn set_room(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let mut changes = Vec::new();
    for (arg, attr) in [("pad-down", PAD_DOWN), ("before", SPACE_BEFORE), ("after", SPACE_AFTER)] {
        match args.get(arg) {
            None => {}
            Some(AttrValue::Null) => changes.push((attr, None)),
            Some(AttrValue::Int(length)) if (0..=MOST_ROOM).contains(length) => {
                changes.push((attr, Some(AttrValue::Int(*length))));
            }
            Some(_) => return Err(CommandError::BadArg(Arc::from(arg))),
        }
    }
    let Some(at) = here(tx).filter(|_| !changes.is_empty()) else {
        return Ok(Applied::NotApplicable);
    };
    for (attr, value) in changes {
        tx.set_attr(at.table.id(), key(attr), value)?;
    }
    Ok(Applied::Yes)
}

/// No table shows more rows again than this.
pub const MOST_HEADER: i64 = 5;
/// On a table: `none` or `between`; a table that says nothing is drawn with all its lines.
pub const LINES: &str = "table-lines";
pub const NO_LINES: &str = "none";
pub const LINES_BETWEEN: &str = "between";
/// Erase what the cells that what is picked reaches into hold, and leave them, each with one empty
/// line: the caret's cell where nothing is picked.
pub const CLEAR_CELLS: &str = "clear-cells";
/// Lay a colour behind the cells that what is picked reaches into: `value`, or nothing for none.
pub const SET_CELL_FILL: &str = "set-cell-fill";
/// Say where in their room those cells' content stands: `value` is `middle`, `bottom`, or nothing for
/// the top.
pub const SET_CELL_ALIGN: &str = "set-cell-align";
/// Say that the caret's row — or row `row` of the caret's table — is no shorter than `height`, in 1/64
/// point; without one it is as tall as its cells.
pub const SET_ROW_HEIGHT: &str = "set-row-height";
/// On a cell: the colour behind it.
pub const FILL: &str = "cell-fill";
/// On a cell: `middle` or `bottom`; a cell that says nothing has its content at the top.
pub const ALIGN: &str = "cell-align";
pub const MIDDLE: &str = "middle";
pub const BOTTOM: &str = "bottom";
/// On a cell: its row is no shorter than this, in 1/64 point.
pub const HEIGHT: &str = "cell-height";
pub const HEIGHTS: (i64, i64) = (64, 2000 * 64);
/// On a cell: how wide its column is, in 1/64 point.
pub const WIDTH: &str = "cell-width";
/// No column is narrower than this, or said to be wider than the second.
pub const NARROWEST: Au = Au::points(10);
pub const WIDTHS: (i64, i64) = (10 * 64, 2000 * 64);

/// The most rows and columns a new table is made with.
pub const MOST: (i64, i64) = (100, 20);

/// The commands about a table's rows and columns: more of them, fewer, one once more, one moved.
fn rows_and_columns(r: &mut Registrar<'_>) -> Result<(), RegisterError> {
    r.command(&Name::new(ADD_ROW), |tx, args| add(tx, args, Axis::Row))?;
    r.command(&Name::new(ADD_COLUMN), |tx, args| add(tx, args, Axis::Col))?;
    r.command(&Name::new(DELETE_ROW), |tx, _| delete(tx, Axis::Row))?;
    r.command(&Name::new(DELETE_COLUMN), |tx, _| delete(tx, Axis::Col))?;
    r.command(&Name::new(DUPLICATE_ROW), |tx, _| duplicate(tx, Axis::Row))?;
    r.command(&Name::new(DUPLICATE_COLUMN), |tx, _| duplicate(tx, Axis::Col))?;
    r.command(&Name::new(MOVE_ROW), |tx, args| shift_line(tx, args, Axis::Row))?;
    r.command(&Name::new(MOVE_COLUMN), |tx, args| shift_line(tx, args, Axis::Col))?;
    Ok(())
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Table {
    /// The colour of the lines of a table that says none.
    lines: Color,
}

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Table { lines: Color::BLACK })
}

/// Tables whose lines are drawn in `lines` where a table says no colour of its own.
pub fn plugin_lined(lines: Color) -> Arc<dyn Plugin> {
    Arc::new(Table { lines })
}

/// How many rows at its head a table says are shown again at the top of every page it goes on to.
pub(crate) fn header_of(node: &Node) -> usize {
    match node.attr(key(HEADER)) {
        Some(AttrValue::Int(rows)) => usize::try_from((*rows).clamp(0, MOST_HEADER)).unwrap_or(0),
        _ => 0,
    }
}

/// Which lines a table says it is drawn with; whatever else is stored counts as all of them.
/// The colour a table's lines are drawn in: what it says, or black.
pub(crate) fn line_color(node: &Node, otherwise: Color) -> Color {
    match node.attr(key(LINE_COLOR)) {
        Some(AttrValue::Int(color)) => u32::try_from(*color).map_or(otherwise, Color),
        _ => otherwise,
    }
}

/// Whether a table says its columns and rows keep the sizes they have.
pub(crate) fn locked(node: &Node) -> bool {
    matches!(node.attr(key(LOCKED)), Some(AttrValue::Bool(true)))
}

fn set_lock(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null | AttrValue::Bool(false)) => None,
        Some(AttrValue::Bool(true)) => Some(AttrValue::Bool(true)),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let Some(at) = here(tx).filter(|at| locked(&at.table) != value.is_some()) else {
        return Ok(Applied::NotApplicable);
    };
    tx.set_attr(at.table.id(), key(LOCKED), value)?;
    Ok(Applied::Yes)
}

pub(crate) fn lines_of(node: &Node) -> Lines {
    match node.attr(key(LINES)) {
        Some(AttrValue::Str(said)) if &**said == NO_LINES => Lines::None,
        Some(AttrValue::Str(said)) if &**said == LINES_BETWEEN => Lines::Between,
        _ => Lines::All,
    }
}

/// Where in its room a cell's content stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Upright {
    Top,
    Middle,
    Bottom,
}

pub(crate) fn align_of(cell: &Node) -> Upright {
    match cell.attr(key(ALIGN)) {
        Some(AttrValue::Str(said)) if &**said == MIDDLE => Upright::Middle,
        Some(AttrValue::Str(said)) if &**said == BOTTOM => Upright::Bottom,
        _ => Upright::Top,
    }
}

/// The colour a cell says is behind it, if what it says is a colour.
pub(crate) fn fill_of(cell: &Node) -> Option<Color> {
    match cell.attr(key(FILL)) {
        Some(AttrValue::Int(color)) => u32::try_from(*color).ok().map(Color),
        _ => None,
    }
}

/// The least height a cell says its row has, whatever is stored: within what a row may be.
pub(crate) fn height_of(cell: &Node) -> Option<Au> {
    match cell.attr(key(HEIGHT)) {
        Some(AttrValue::Int(height)) => i32::try_from((*height).clamp(HEIGHTS.0, HEIGHTS.1)).ok().map(Au),
        _ => None,
    }
}

/// The shown rows and columns of a table, in order.
pub fn lines(node: &Node) -> (Vec<LineId>, Vec<LineId>) {
    let Body::Grid(grid) = node.body() else {
        return (Vec::new(), Vec::new());
    };
    let live = |axis: Axis| -> Vec<LineId> {
        grid.lines(axis).iter().filter(|line| line.is_live()).map(ed_api::model::Line::id).collect()
    };
    (live(Axis::Row), live(Axis::Col))
}

fn key(name: &str) -> AttrKey {
    static KEYS: std::sync::LazyLock<std::collections::BTreeMap<&str, AttrKey>> =
        std::sync::LazyLock::new(|| {
            [WIDTH, HEIGHT, FILL, ALIGN, HEADER, ROWS_WHOLE, SIDE, LOCKED, COLUMN_NAMES]
                .into_iter()
                .map(|key| (key, attr_key(&Name::new(key))))
                .collect()
        });
    KEYS.get(name).copied().unwrap_or_else(|| attr_key(&Name::new(name)))
}

/// Column names on a parallel table. Its first cell in each row chooses the visible columns.
pub const COLUMN_NAMES: &str = "table-languages";
pub const ROW_SHOW: &str = "row-show";
pub const COLUMN_GAP: &str = "table-gap";

fn gutter(node: &Node) -> Au {
    if node.attr(key(COLUMN_NAMES)).is_none() {
        return Au::ZERO;
    }
    // Half of a 32 or 56 CSS pixel gutter, less the padding already in the cell flow.
    let large = matches!(node.attr(key(COLUMN_GAP)), Some(AttrValue::Str(value)) if value.as_ref() == "lg");
    Au::points(if large { 21 } else { 12 }).minus(PAD)
}

/// A single named column uses the full line. "all" puts each column on its own line.
#[derive(Clone, Copy, Debug)]
pub struct DisplayRow {
    pub source: usize,
    pub line: LineId,
    pub only: Option<LineId>,
}

// The recipient must still see untranslated passages when one language is chosen.
fn has_content(node: &Node) -> bool {
    match node.body() {
        Body::Inline(runs) => runs.iter().any(|run| run.is_live() && !run.text().is_empty()),
        Body::Blocks(items) => {
            items.iter().map(ed_api::model::Child::node).any(|item| item.is_live() && has_content(item))
        }
        Body::Grid(_) | Body::Leaf => true,
    }
}

pub fn display_rows(node: &Node, rows: &[LineId], cols: &[LineId]) -> Vec<DisplayRow> {
    let ordinary = || {
        rows.iter().enumerate().map(|(source, line)| DisplayRow { source, line: *line, only: None }).collect()
    };
    let (Some(AttrValue::Str(names)), Body::Grid(grid), Some(first)) =
        (node.attr(key(COLUMN_NAMES)), node.body(), cols.first())
    else {
        return ordinary();
    };
    let langs: Vec<_> = names.split_whitespace().collect();
    if langs.len() != cols.len() || grid.regions().any(|(_, region)| region.is_live()) {
        return ordinary();
    }
    let mut result = Vec::new();
    for (source, line) in rows.iter().copied().enumerate() {
        let show = grid.cell(line, *first).and_then(|cell| cell.attr(key(ROW_SHOW)));
        let col = match show {
            Some(AttrValue::Str(value)) if value.as_ref() == "all" => {
                result.extend(cols.iter().map(|id| DisplayRow { source, line, only: Some(*id) }));
                continue;
            }
            Some(AttrValue::Str(value)) => {
                let preferred = langs.iter().position(|name| *name == value.as_ref());
                let filled = |index: &usize| {
                    cols.get(*index)
                        .and_then(|col| grid.cell(line, *col))
                        .is_some_and(|cell| has_content(cell))
                };
                preferred.filter(filled).or_else(|| (0..cols.len()).find(filled)).or(preferred).or(Some(0))
            }
            _ => None,
        };
        result.push(DisplayRow { source, line, only: col.and_then(|index| cols.get(index)).copied() });
    }
    result
}

/// Cells omitted by the row's presentation still carry their translation in storage.
pub fn omitted(node: &Node, rows: &[LineId], cols: &[LineId]) -> std::collections::BTreeSet<NodeId> {
    let mut hidden = std::collections::BTreeSet::new();
    if node.attr(key(COLUMN_NAMES)).is_none() {
        return hidden;
    }
    let shown = display_rows(node, rows, cols);
    let full: std::collections::BTreeSet<_> =
        shown.iter().filter_map(|row| row.only.map(|col| (row.line, col))).collect();
    for row in shown.iter().filter(|row| row.only.is_some()) {
        for col in cols {
            if !full.contains(&(row.line, *col)) {
                hidden.insert(ed_api::model::cell_id(node.id(), row.line, *col));
            }
        }
    }
    hidden
}

/// What stands at a place of a table: the cell that lies there. `row` and `col` are where that cell
/// starts, `rows` and `cols` how many shown rows and columns it lies over; a cell by itself starts at
/// its own place and lies over one of each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Slot {
    pub(crate) row: usize,
    pub(crate) col: usize,
    pub(crate) rows: usize,
    pub(crate) cols: usize,
}

/// The shown lines of an axis that lie between two lines, those two included, as places among the
/// shown ones. The two may be in either order and need not be shown themselves.
fn between(all: &[LineId], shown: &[LineId], a: LineId, b: LineId) -> Vec<usize> {
    let at = |line: LineId| all.iter().position(|found| *found == line);
    let (Some(a), Some(b)) = (at(a), at(b)) else {
        return Vec::new();
    };
    let inside = all.iter().skip(a.min(b)).take(a.abs_diff(b).saturating_add(1));
    inside.filter_map(|line| shown.iter().position(|found| found == line)).collect()
}

/// The merged cells of a table that are shown: each one's name, and the shown rows and columns it
/// lies over.
fn regions(node: &Node, rows: &[LineId], cols: &[LineId]) -> Vec<(RegionId, Vec<usize>, Vec<usize>)> {
    let Body::Grid(grid) = node.body() else {
        return Vec::new();
    };
    let all = |axis: Axis| -> Vec<LineId> { grid.lines(axis).iter().map(ed_api::model::Line::id).collect() };
    let (all_rows, all_cols) = (all(Axis::Row), all(Axis::Col));
    let mut found = Vec::new();
    for (id, region) in grid.regions().filter(|(_, region)| region.is_live()) {
        let over_rows = between(&all_rows, rows, region.r1, region.r2);
        let over_cols = between(&all_cols, cols, region.c1, region.c2);
        if !over_rows.is_empty() && !over_cols.is_empty() {
            found.push((id, over_rows, over_cols));
        }
    }
    found
}

/// What stands at each shown row and column of a table.
pub(crate) fn shape(node: &Node, rows: &[LineId], cols: &[LineId]) -> Vec<Vec<Slot>> {
    let alone = |row: usize| (0..cols.len()).map(|col| Slot { row, col, rows: 1, cols: 1 }).collect();
    let mut shape: Vec<Vec<Slot>> = (0..rows.len()).map(alone).collect();
    for (_, over_rows, over_cols) in regions(node, rows, cols) {
        let (Some(row), Some(col)) = (over_rows.first().copied(), over_cols.first().copied()) else {
            continue;
        };
        let merged = Slot { row, col, rows: over_rows.len(), cols: over_cols.len() };
        for r in &over_rows {
            for c in &over_cols {
                if let Some(slot) = shape.get_mut(*r).and_then(|line| line.get_mut(*c)) {
                    *slot = merged;
                }
            }
        }
    }
    shape
}

/// How wide each column is in a table that has `inline` to stand in. A column is as wide as the first
/// of its cells that says a width; the columns that say none share what is left, which is ten points
/// each at least where the table has that much room. Columns that say more than there is room for are
/// made narrower together.
pub(crate) fn widths(node: &Node, rows: &[LineId], cols: &[LineId], inline: Au) -> Vec<Au> {
    let asked = asked(node, rows, cols);
    let free = i64::try_from(asked.iter().filter(|width| width.is_none()).count()).unwrap_or(i64::MAX);
    let fixed: i64 = asked.iter().flatten().map(|width| i64::from(*width)).sum();
    let narrowest = i64::from(NARROWEST.0);
    let room = i64::from(inline.0.max(0));
    // What the columns that say a width may have together, leaving the others their least.
    let most = room.saturating_sub(free.saturating_mul(narrowest)).max(0);
    let scaled = |width: i32| -> i64 {
        if fixed <= most {
            return i64::from(width);
        }
        i64::from(width).saturating_mul(most).checked_div(fixed).unwrap_or(0)
    };
    let taken: i64 = asked.iter().flatten().map(|width| scaled(*width)).sum();
    let share = room.saturating_sub(taken).checked_div(free).unwrap_or(0);
    let au = |width: i64| Au(i32::try_from(width).unwrap_or(i32::MAX));
    asked.iter().map(|width| width.map_or(au(share), |width| au(scaled(width)))).collect()
}

/// How wide each column of a table says it is: what the first of its cells that says a width says.
fn asked(node: &Node, rows: &[LineId], cols: &[LineId]) -> Vec<Option<i32>> {
    let Body::Grid(grid) = node.body() else {
        return Vec::new();
    };
    let said = |col: &LineId| {
        rows.iter().find_map(|row| match grid.cell(*row, *col)?.attr(key(WIDTH))? {
            AttrValue::Int(width) => i32::try_from((*width).clamp(WIDTHS.0, WIDTHS.1)).ok(),
            _ => None,
        })
    };
    cols.iter().map(said).collect()
}

const DEFAULT_SPACE: Au = Au::points(6);

/// The table as prose: its columns as wide as in a room of `room`, its rows, and each cell that is
/// shown with what `inside` says is in it.
fn prose(
    node: &Node,
    room: Au,
    unsaid: Color,
    inside: &mut dyn FnMut(&Arc<Node>, Au) -> Vec<ed_api::inline::Piece>,
) -> Option<ed_api::inline::Grid> {
    use ed_api::inline::{Grid, GridCell, GridLines, GridRow, Stand};
    let Body::Grid(grid) = node.body() else {
        return None;
    };
    let (rows, cols) = lines(node);
    let columns = widths(node, &rows, &cols, room);
    let shape = shape(node, &rows, &cols);
    let mut found = Vec::new();
    for display in display_rows(node, &rows, &cols) {
        let row = display.source;
        let mut cells = Vec::new();
        let mut height: Option<Au> = None;
        for (col, col_id) in cols.iter().enumerate() {
            if display.only.is_some() && col != 0 {
                continue;
            }
            let Some(cell) = grid.cell(display.line, display.only.unwrap_or(*col_id)) else { continue };
            let slot = if display.only.is_some() {
                Slot { row, col, rows: 1, cols: cols.len() }
            } else {
                shape.get(row).and_then(|line| line.get(col)).copied().unwrap_or(Slot {
                    row,
                    col,
                    rows: 1,
                    cols: 1,
                })
            };
            if (slot.row, slot.col) != (row, col) {
                continue;
            }
            height = height.max(height_of(cell));
            let wide: i32 = columns.iter().skip(col).take(slot.cols).map(|width| width.0).sum();
            let stand = match align_of(cell) {
                Upright::Top => Stand::Top,
                Upright::Middle => Stand::Middle,
                Upright::Bottom => Stand::Bottom,
            };
            cells.push(GridCell {
                col,
                cols: slot.cols,
                rows: slot.rows,
                fill: fill_of(cell),
                stand,
                pieces: inside(cell, Au(wide).minus(PAD).minus(PAD)),
            });
        }
        found.push(GridRow { height, cells });
    }
    let lines = match lines_of(node) {
        Lines::All => GridLines::All,
        Lines::Between => GridLines::Between,
        Lines::None => GridLines::None,
    };
    Some(Grid {
        columns,
        asked: asked(node, &rows, &cols).into_iter().map(|width| width.map(Au)).collect(),
        rows: found,
        lines,
        rtl: flipped(node),
        header: header_of(node),
        pad: PAD,
        pad_down: pad_of(node),
        space_before: length_of(node, SPACE_BEFORE).unwrap_or(DEFAULT_SPACE),
        space_after: length_of(node, SPACE_AFTER).unwrap_or(DEFAULT_SPACE),
        rule_inset: if lines == GridLines::All { Au(RULE.0.div_euclid(2)) } else { Au::ZERO },
        default_line: unsaid,
        whole: whole_of(node),
        // A table in the colour its lines have where none is said writes none.
        line: Some(line_color(node, unsaid)).filter(|color| *color != unsaid),
    })
}

/// Where the caret is in a table: the table, and its row and column as places among the shown ones.
struct Place {
    table: Arc<Node>,
    rows: Vec<LineId>,
    cols: Vec<LineId>,
    row: usize,
    col: usize,
}

impl Place {
    /// The first block of text of a cell.
    fn text(&self, row: usize, col: usize) -> Option<NodeId> {
        Some(cell_child_id(self.table.id(), *self.rows.get(row)?, *self.cols.get(col)?))
    }

    fn cell(&self, row: usize, col: usize) -> Option<Arc<Node>> {
        let Body::Grid(grid) = self.table.body() else {
            return None;
        };
        grid.cell(*self.rows.get(row)?, *self.cols.get(col)?).map(Arc::clone)
    }

    fn shape(&self) -> Vec<Vec<Slot>> {
        shape(&self.table, &self.rows, &self.cols)
    }

    /// The cell that lies at a place.
    fn slot(&self, row: usize, col: usize) -> Slot {
        let found = self.shape().get(row).and_then(|line| line.get(col)).copied();
        found.unwrap_or(Slot { row, col, rows: 1, cols: 1 })
    }
}

/// The table cell a node is in, looking outwards from the node.
fn place(doc: &Document, from: NodeId) -> Option<Place> {
    let table_kind = kind_id(&Name::new(NODE));
    let mut inner = from;
    loop {
        let holder = doc.node(doc.parent_of(inner)?)?;
        if holder.kind() == table_kind
            && let Body::Grid(grid) = holder.body()
        {
            // Paired passages share grid layout, but only the languages plugin may
            // change their structure. Stop before scanning potentially thousands of rows.
            if holder.attr(key(COLUMN_NAMES)).is_some() {
                return None;
            }
            let (rows, cols) = lines(&holder);
            for (row, row_id) in rows.iter().enumerate() {
                for (col, col_id) in cols.iter().enumerate() {
                    if grid.cell(*row_id, *col_id).is_some_and(|cell| cell.id() == inner) {
                        return Some(Place { table: holder, rows, cols, row, col });
                    }
                }
            }
            return None;
        }
        inner = holder.id();
    }
}

/// A question: every cell that is shown, of every table, in reading order: which `table` it is of
/// (counted from none), its `row` and `col`, and how wide its column is said to be (`width-said`, in
/// 1/64 point) if it is said; the least its row is tall (`height-said`), the colour behind it
/// (`fill`), where what it holds stands (`stand`) and that its row is at the table's head
/// (`head`), where they are said. Each record is about the cell itself, so whoever lays the document out adds
/// the box it takes: what a hand that drags the edge of a column needs.
pub const CELLS: &str = "cells";

fn told(doc: &Document, _: &Args) -> Vec<Told> {
    let table_kind = kind_id(&Name::new(NODE));
    let mut tables = 0_usize;
    let mut found = Vec::new();
    // The tree is gone down once, in reading order; a table inside a cell comes after that cell.
    let mut waiting: Vec<Arc<Node>> = vec![Arc::clone(doc.root())];
    while let Some(node) = waiting.pop() {
        if !node.is_live() || ed_api::is_hidden(&node) {
            continue;
        }
        let before = waiting.len();
        match node.body() {
            Body::Blocks(children) => waiting.extend(children.iter().map(|child| Arc::clone(child.node()))),
            Body::Grid(grid) if node.kind() == table_kind => {
                let (rows, cols) = lines(&node);
                let table = tables;
                tables = tables.saturating_add(1);
                for (row, row_id) in rows.iter().enumerate() {
                    for (col, col_id) in cols.iter().enumerate() {
                        let Some(cell) = grid.cell(*row_id, *col_id).filter(|cell| shown(cell)) else {
                            continue;
                        };
                        found.push(Told {
                            object: false,
                            said: said_of(&node, cell, table, row, col),
                            at: None,
                            of: Some(cell.id()),
                        });
                        waiting.push(Arc::clone(cell));
                    }
                }
            }
            Body::Leaf | Body::Inline(_) | Body::Grid(_) => {}
        }
        if let Some(added) = waiting.get_mut(before..) {
            added.reverse();
        }
    }
    found
}

/// A cell that is there, is not put out of sight, and holds text a reader sees.
fn shown(cell: &Node) -> bool {
    cell.is_live() && !ed_api::is_hidden(cell) && !ed_api::text_within(cell).is_empty()
}

/// What `CELLS` says of one cell.
fn said_of(table: &Node, cell: &Node, table_number: usize, row: usize, col: usize) -> Args {
    let number = |value: usize| AttrValue::Int(i64::try_from(value).unwrap_or(i64::MAX));
    let mut said =
        Args::new().with("table", number(table_number)).with("row", number(row)).with("col", number(col));
    if let Some(AttrValue::Int(width)) = cell.attr(key(WIDTH)) {
        said = said.with("width-said", AttrValue::Int(*width));
    }
    // What else a toolbar shows of the cell: the least its row is tall, the colour behind it,
    // where what it holds stands, whether its row is one of those at the table's head, and
    // whether the table's rows stay on one page.
    for (told, attr) in [("height-said", HEIGHT), ("fill", FILL), ("stand", ALIGN)] {
        if let Some(value) = cell.attr(key(attr)).filter(|value| **value != AttrValue::Null) {
            said = said.with(told, value.clone());
        }
    }
    if row < header_of(table) {
        said = said.with("head", AttrValue::Bool(true));
    }
    if whole_of(table) {
        said = said.with("whole", AttrValue::Bool(true));
    }
    if flipped(table) {
        said = said.with("side", AttrValue::Str(Arc::from(OTHER)));
    }
    if table.attr(key(COLUMN_NAMES)).is_some() {
        said = said.with("parallel", AttrValue::Bool(true));
    }
    if locked(table) {
        said = said.with("locked", AttrValue::Bool(true));
    }
    said
}

fn here(tx: &Tx<'_>) -> Option<Place> {
    place(tx.doc(), tx.head()?.0)
}

/// A whole number argument between 1 and `most`.
fn count(args: &Args, name: &str, most: i64) -> Result<usize, CommandError> {
    let value = args.int(name)?;
    let fits = (1..=most).contains(&value);
    usize::try_from(value).ok().filter(|_| fits).ok_or_else(|| CommandError::BadArg(Arc::from(name)))
}

fn before(args: &Args) -> Result<bool, CommandError> {
    match args.get("before") {
        None => Ok(false),
        Some(ed_api::model::AttrValue::Bool(before)) => Ok(*before),
        Some(_) => Err(CommandError::BadArg(Arc::from("before"))),
    }
}

/// A new row or column beside the caret's, with a cell where it crosses each line of the other kind.
fn add(tx: &mut Tx<'_>, args: &Args, axis: Axis) -> Result<Applied, CommandError> {
    let before = before(args)?;
    let Some(at) = here(tx) else {
        return Ok(Applied::NotApplicable);
    };
    let (own, own_at, other) = match axis {
        Axis::Row => (&at.rows, at.row, &at.cols),
        Axis::Col => (&at.cols, at.col, &at.rows),
    };
    let after = if before { own_at.checked_sub(1).and_then(|at| own.get(at)) } else { own.get(own_at) };
    let line = tx.fresh(1)?;
    let grid = at.table.id();
    tx.push(Op::InsertLine { axis, id: line, grid, after: after.copied() })?;
    for crossing in other {
        let (row, col) = if axis == Axis::Row { (line, *crossing) } else { (*crossing, line) };
        tx.push(Op::Materialise { grid, row, col })?;
    }
    Ok(Applied::Yes)
}

/// The block of text nearest a table on one side of it, where the caret goes when the table does.
fn beside(doc: &Document, table: NodeId) -> Option<NodeId> {
    let all = ed_api::text_nodes(doc);
    let inside = |node: &NodeId| {
        let mut holder = doc.parent_of(*node);
        while let Some(found) = holder {
            if found == table {
                return true;
            }
            holder = doc.parent_of(found);
        }
        false
    };
    let first = all.iter().position(inside)?;
    let last = all.iter().rposition(inside)?;
    all.get(last.saturating_add(1)).or_else(|| all.get(first.checked_sub(1)?)).copied()
}

/// Take the caret's row or column away; the last one takes the table with it.
/// Write the blocks of one cell into another that holds one empty block: each with its kind, its
/// settings and its text in its looks.
fn copy_blocks(tx: &mut Tx<'_>, from: &Node, into: NodeId) -> Result<(), CommandError> {
    let Body::Blocks(children) = from.body() else {
        return Ok(());
    };
    let mut last = into;
    for (at, block) in
        children.iter().map(ed_api::model::Child::node).filter(|block| block.is_live()).enumerate()
    {
        let Body::Inline(runs) = block.body() else { continue };
        let copy = if at == 0 { into } else { tx.insert_node(block.kind(), NodePos::After(last))? };
        if at == 0 {
            tx.set_kind(copy, block.kind())?;
        }
        last = copy;
        for (attr, value, _) in block.attrs() {
            if let Some(value) = value {
                tx.set_attr(copy, attr, Some(value.clone()))?;
            }
        }
        let mut end = 0u64;
        for run in runs.iter().filter(|run| run.is_live()) {
            tx.insert_text(copy, end, run.text(), TextProps::Set(run.props().clone()))?;
            end = end.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(0));
        }
    }
    Ok(())
}

/// A line like the caret's — its row or its column — put after the line at `after` among the
/// shown ones, or first with none: a cell for each line it crosses, holding what the caret's
/// line's cell there holds, looking as it looks. `Ok(None)` where a cell of the caret's line lies
/// over others or under one: such a line is not copied.
fn copy_line(
    tx: &mut Tx<'_>,
    at: &Place,
    axis: Axis,
    after: Option<usize>,
) -> Result<Option<LineId>, CommandError> {
    let (own, other) = if axis == Axis::Row { (&at.rows, &at.cols) } else { (&at.cols, &at.rows) };
    let own_at = if axis == Axis::Row { at.row } else { at.col };
    let place = |crossing: usize| if axis == Axis::Row { (own_at, crossing) } else { (crossing, own_at) };
    let whole = (0..other.len()).all(|crossing| {
        let (row, col) = place(crossing);
        let slot = at.slot(row, col);
        (slot.row, slot.col, slot.rows, slot.cols) == (row, col, 1, 1)
    });
    if !whole {
        return Ok(None);
    }
    let line = tx.fresh(1)?;
    let grid = at.table.id();
    let after = after.and_then(|after| own.get(after)).copied();
    tx.push(Op::InsertLine { axis, id: line, grid, after })?;
    for (crossing, other_line) in other.iter().enumerate() {
        let (row, col) = if axis == Axis::Row { (line, *other_line) } else { (*other_line, line) };
        tx.push(Op::Materialise { grid, row, col })?;
        let (from_row, from_col) = place(crossing);
        let Some(from) = at.cell(from_row, from_col) else { continue };
        copy_blocks(tx, &from, cell_child_id(grid, row, col))?;
        // The cell looks as the one it is like: its colour, where its text stands, its sizes.
        let made = tx.doc().node(grid).and_then(|table| match table.body() {
            Body::Grid(cells) => cells.cell(row, col).map(|cell| cell.id()),
            _ => None,
        });
        if let Some(made) = made {
            for (attr, value, _) in from.attrs() {
                if let Some(value) = value.filter(|_| attr != key(HIDDEN)) {
                    tx.set_attr(made, attr, Some(value.clone()))?;
                }
            }
        }
    }
    Ok(Some(line))
}

/// The caret's row or column once more, after itself.
fn duplicate(tx: &mut Tx<'_>, axis: Axis) -> Result<Applied, CommandError> {
    let Some(at) = here(tx) else {
        return Ok(Applied::NotApplicable);
    };
    let own_at = if axis == Axis::Row { at.row } else { at.col };
    Ok(if copy_line(tx, &at, axis, Some(own_at))?.is_some() { Applied::Yes } else { Applied::NotApplicable })
}

/// The caret's row or column a place on or back: one like it is put there, the caret's own goes,
/// and the caret stands in the cell it stood in.
fn shift_line(tx: &mut Tx<'_>, args: &Args, axis: Axis) -> Result<Applied, CommandError> {
    let back = before(args)?;
    let Some(at) = here(tx) else {
        return Ok(Applied::NotApplicable);
    };
    let (own, own_at) = if axis == Axis::Row { (&at.rows, at.row) } else { (&at.cols, at.col) };
    // After the line beyond its neighbour: two back for a move back, one on for a move on.
    let after = if back {
        match own_at {
            0 => return Ok(Applied::NotApplicable),
            1 => None,
            at => at.checked_sub(2),
        }
    } else if own_at.saturating_add(1) < own.len() {
        Some(own_at.saturating_add(1))
    } else {
        return Ok(Applied::NotApplicable);
    };
    let Some(old) = own.get(own_at).copied() else {
        return Ok(Applied::NotApplicable);
    };
    let Some(line) = copy_line(tx, &at, axis, after)? else {
        return Ok(Applied::NotApplicable);
    };
    let mut elems = IdRangeSet::new();
    elems.insert_id(old);
    let op = tx.fresh(1)?;
    tx.push(Op::Delete { op, elems })?;
    let grid = at.table.id();
    let stays = if axis == Axis::Row { at.cols.get(at.col) } else { at.rows.get(at.row) };
    if let Some(stays) = stays {
        let (row, col) = if axis == Axis::Row { (line, *stays) } else { (*stays, line) };
        tx.place_caret(cell_child_id(grid, row, col), 0)?;
    }
    Ok(Applied::Yes)
}

fn delete(tx: &mut Tx<'_>, axis: Axis) -> Result<Applied, CommandError> {
    let Some(at) = here(tx) else {
        return Ok(Applied::NotApplicable);
    };
    let (own, own_at) = if axis == Axis::Row { (&at.rows, at.row) } else { (&at.cols, at.col) };
    if own.len() <= 1 {
        return delete_table(tx, &at);
    }
    let Some(line) = own.get(own_at) else {
        return Ok(Applied::NotApplicable);
    };
    // The caret goes to the cell that takes the place of its own, or the one before at the end.
    let stay = if own_at.saturating_add(1) < own.len() {
        own_at.saturating_add(1)
    } else {
        own_at.saturating_sub(1)
    };
    let target = if axis == Axis::Row { at.text(stay, at.col) } else { at.text(at.row, stay) };
    let mut elems = IdRangeSet::new();
    elems.insert_id(*line);
    let op = tx.fresh(1)?;
    tx.push(Op::Delete { op, elems })?;
    if let Some(target) = target {
        tx.place_caret(target, 0)?;
    }
    Ok(Applied::Yes)
}

fn delete_table(tx: &mut Tx<'_>, at: &Place) -> Result<Applied, CommandError> {
    let target = beside(tx.doc(), at.table.id());
    // The table alone: what is inside a deleted table is not shown, and stays as it was for undo.
    let mut elems = IdRangeSet::new();
    elems.insert_id(at.table.id());
    let op = tx.fresh(1)?;
    tx.push(Op::Delete { op, elems })?;
    match target {
        Some(target) => tx.place_caret(target, 0)?,
        None => tx.select(None),
    }
    Ok(Applied::Yes)
}

/// Go to the next cell, or the one before; past the last cell a new row is made.
fn step(tx: &mut Tx<'_>, back: bool) -> Result<Applied, CommandError> {
    let Some(at) = here(tx) else {
        return Ok(Applied::NotApplicable);
    };
    let (rows, cols) = (at.rows.len(), at.cols.len());
    let shape = at.shape();
    let shown = |index: usize| {
        let (row, col) = (index.div_euclid(cols.max(1)), index.rem_euclid(cols.max(1)));
        shape.get(row).and_then(|line| line.get(col)).is_some_and(|slot| (slot.row, slot.col) == (row, col))
    };
    // The next cell that no other lies over; the caret's own place may be inside a cell that starts
    // before it only if it was put there by hand.
    let mut next = Some(at.row.saturating_mul(cols).saturating_add(at.col));
    loop {
        next = next.and_then(|index| if back { index.checked_sub(1) } else { index.checked_add(1) });
        if next.is_none_or(|index| index >= rows.saturating_mul(cols) || shown(index)) {
            break;
        }
    }
    let Some(next) = next else {
        return Ok(Applied::Yes);
    };
    if next >= rows.saturating_mul(cols) {
        add(tx, &Args::new(), Axis::Row)?;
        let Some(grown) = here(tx) else {
            return Ok(Applied::Yes);
        };
        if let Some(target) = grown.text(at.row.saturating_add(1), 0) {
            tx.place_caret(target, 0)?;
        }
        return Ok(Applied::Yes);
    }
    let (row, col) = (next.div_euclid(cols.max(1)), next.rem_euclid(cols.max(1)));
    if let Some(target) = at.text(row, col) {
        tx.place_caret(target, 0)?;
    }
    // What the cell holds is picked, as in Word: typed over, it is written anew; an arrow lets
    // go of it. An empty cell has only the caret.
    let texts = at.cell(row, col).map(|cell| ed_api::text_within(&cell)).unwrap_or_default();
    if let (Some(first), Some(last)) = (texts.first(), texts.last()) {
        let end = tx.doc().text_len(*last).unwrap_or(0);
        let ends = tx.doc().anchor_at(*first, 0, ed_api::model::Side::Before).zip(tx.doc().anchor_at(
            *last,
            end,
            ed_api::model::Side::After,
        ));
        if let Some((anchor, head)) = ends.filter(|_| end > 0 || texts.len() > 1) {
            tx.select(Some(ed_api::Selection { anchor, head }));
        }
    }
    Ok(Applied::Yes)
}

/// Put what a cell holds at the end of another cell, and leave the first with one empty block.
fn pour(tx: &mut Tx<'_>, from: &Node, into: &Node) -> Result<(), CommandError> {
    let blocks = |cell: &Node| -> Vec<Arc<Node>> {
        let Body::Blocks(children) = cell.body() else {
            return Vec::new();
        };
        children.iter().map(|child| Arc::clone(child.node())).filter(|child| child.is_live()).collect()
    };
    let Some(mut last) = blocks(into).last().map(|block| block.id()) else {
        return Ok(());
    };
    for (at, block) in blocks(from).iter().enumerate() {
        let Body::Inline(runs) = block.body() else { continue };
        let length = tx.doc().text_len(block.id()).unwrap_or(0);
        if length > 0 {
            let copy = tx.insert_node(block.kind(), NodePos::After(last))?;
            last = copy;
            for (attr, value, _) in block.attrs() {
                if let Some(value) = value {
                    tx.set_attr(copy, attr, Some(value.clone()))?;
                }
            }
            let mut end = 0u64;
            for run in runs.iter().filter(|run| run.is_live()) {
                tx.insert_text(copy, end, run.text(), TextProps::Set(run.props().clone()))?;
                end = end.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(0));
            }
        }
        // The first block stays, empty: a cell always has a block.
        if at == 0 {
            tx.delete_text(block.id(), 0, length)?;
        } else {
            tx.delete_node(block.id())?;
        }
    }
    Ok(())
}

/// The rows and columns from one place of a table to another, widened until no cell lies half
/// inside: top, bottom, left, right, as places among the shown lines.
fn corners(from: &Place, to: &Place) -> (usize, usize, usize, usize) {
    let shape = from.shape();
    let (mut top, mut bottom) = (from.row.min(to.row), from.row.max(to.row));
    let (mut left, mut right) = (from.col.min(to.col), from.col.max(to.col));
    loop {
        let before = (top, bottom, left, right);
        for slot in shape.iter().flatten() {
            let (last_row, last_col) = (
                slot.row.saturating_add(slot.rows).saturating_sub(1),
                slot.col.saturating_add(slot.cols).saturating_sub(1),
            );
            if slot.row <= bottom && last_row >= top && slot.col <= right && last_col >= left {
                (top, bottom) = (top.min(slot.row), bottom.max(last_row));
                (left, right) = (left.min(slot.col), right.max(last_col));
            }
        }
        if before == (top, bottom, left, right) {
            return before;
        }
    }
}

/// The blocks of text under a cell, in reading order.
fn clear_cells(tx: &mut Tx<'_>, _: &Args) -> Result<Applied, CommandError> {
    let cells = picked_cells(tx);
    let mut changed = false;
    let mut first = None;
    for cell in &cells {
        let texts = texts_under(tx.doc(), cell.id());
        let Some((kept, rest)) = texts.split_first() else { continue };
        first.get_or_insert(*kept);
        // The blocks after the first that stand right in the cell go; what is in the others is erased.
        for node in rest {
            if tx.doc().parent_of(*node) == Some(cell.id()) {
                tx.delete_node(*node)?;
                changed = true;
            }
        }
        for node in texts_under(tx.doc(), cell.id()) {
            let length = tx.doc().text_len(node).unwrap_or(0);
            if length > 0 {
                tx.delete_text(node, 0, length)?;
                changed = true;
            }
        }
    }
    if !changed {
        return Ok(Applied::NotApplicable);
    }
    if let Some(node) = first {
        tx.place_caret(node, 0)?;
    }
    Ok(Applied::Yes)
}

fn texts_under(doc: &Document, cell: NodeId) -> Vec<NodeId> {
    let under = |node: &NodeId| {
        let mut above = Some(*node);
        while let Some(id) = above {
            if id == cell {
                return true;
            }
            above = doc.parent_of(id);
        }
        false
    };
    ed_api::text_nodes(doc).into_iter().filter(under).collect()
}

/// The blocks of text of the cell that stands `down` rows under and `across` columns beside the
/// cell a block is in, for whoever writes cells into cells: none of them for a place another cell
/// lies over, and nothing at all outside the table or for a block that is in no table.
pub fn cell_beside(doc: &Document, from: NodeId, down: usize, across: usize) -> Option<Vec<NodeId>> {
    let at = place(doc, from)?;
    let (row, col) = (at.row.checked_add(down)?, at.col.checked_add(across)?);
    if row >= at.rows.len() || col >= at.cols.len() {
        return None;
    }
    let starts = at.slot(row, col);
    let cell = at.cell(row, col).filter(|_| (starts.row, starts.col) == (row, col));
    Some(cell.map_or_else(Vec::new, |cell| texts_under(doc, cell.id())))
}

/// What is picked between two blocks that stand in different cells of one table: the cells from
/// the one's to the other's as corners, each whole, whatever lies between them in reading order.
fn picks(doc: &Document, first: NodeId, last: NodeId) -> Option<ed_api::Picked> {
    let (from, to) = (place(doc, first)?, place(doc, last)?);
    if from.table.id() != to.table.id() || (from.row, from.col) == (to.row, to.col) {
        return None;
    }
    let (top, bottom, left, right) = corners(&from, &to);
    let mut picked = ed_api::Picked::default();
    for row in top..=bottom {
        for col in left..=right {
            let starts = from.slot(row, col);
            let Some(cell) = from.cell(row, col).filter(|_| (starts.row, starts.col) == (row, col)) else {
                continue;
            };
            picked.texts.extend(texts_under(doc, cell.id()));
            picked.boxes.push(cell.id());
        }
    }
    Some(picked)
}

fn merge(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    let spans = tx.spans();
    let (Some(first), Some(last)) = (spans.first(), spans.last()) else {
        return Ok(Applied::NotApplicable);
    };
    let (Some(from), Some(to)) = (place(tx.doc(), first.0), place(tx.doc(), last.0)) else {
        return Ok(Applied::NotApplicable);
    };
    if from.table.id() != to.table.id() {
        return Ok(Applied::NotApplicable);
    }
    let (top, bottom, left, right) = corners(&from, &to);
    let whole = from.slot(top, left);
    let one = whole.row.saturating_add(whole.rows) > bottom && whole.col.saturating_add(whole.cols) > right;
    let (Some(into), false) = (from.cell(top, left), one) else {
        return Ok(Applied::NotApplicable);
    };
    // What the other cells hold goes into the first, in reading order.
    for row in top..=bottom {
        for col in left..=right {
            let starts = from.slot(row, col);
            let other = (starts.row, starts.col) == (row, col) && (row, col) != (top, left);
            if let Some(cell) = from.cell(row, col).filter(|_| other) {
                // What was poured before is in the document the next pouring reads.
                let into = tx.doc().node(into.id()).unwrap_or_else(|| Arc::clone(&into));
                pour(tx, &cell, &into)?;
            }
        }
    }
    // Cells merged before give way to the new one: two merged cells may not lie over one place.
    let mut gone = IdRangeSet::new();
    for (id, over_rows, over_cols) in regions(&from.table, &from.rows, &from.cols) {
        if over_rows.first().is_some_and(|row| (top..=bottom).contains(row))
            && over_cols.first().is_some_and(|col| (left..=right).contains(col))
        {
            gone.insert_id(id);
        }
    }
    if !gone.is_empty() {
        let op = tx.fresh(1)?;
        tx.push(Op::Delete { op, elems: gone })?;
    }
    let corner =
        |lines: &[LineId], at: usize| lines.get(at).copied().ok_or(CommandError::BadArg(Arc::from("cells")));
    let id = tx.fresh(1)?;
    tx.push(Op::SetRegion {
        id,
        grid: from.table.id(),
        r1: corner(&from.rows, top)?,
        c1: corner(&from.cols, left)?,
        r2: corner(&from.rows, bottom)?,
        c2: corner(&from.cols, right)?,
    })?;
    if let Some(target) = from.text(top, left) {
        tx.place_caret(target, 0)?;
    }
    Ok(Applied::Yes)
}

fn split_cell(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    let Some(at) = here(tx) else {
        return Ok(Applied::NotApplicable);
    };
    let slot = at.slot(at.row, at.col);
    let merged = regions(&at.table, &at.rows, &at.cols).into_iter().find(|(_, over_rows, over_cols)| {
        (over_rows.first(), over_cols.first()) == (Some(&slot.row), Some(&slot.col))
    });
    // A merged cell that only one cell is left of is a cell like any other.
    let Some((id, ..)) = merged.filter(|_| slot.rows > 1 || slot.cols > 1) else {
        return Ok(Applied::NotApplicable);
    };
    let mut elems = IdRangeSet::new();
    elems.insert_id(id);
    let op = tx.fresh(1)?;
    tx.push(Op::Delete { op, elems })?;
    Ok(Applied::Yes)
}

fn set_width(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let width = match args.get("width") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Int(width)) if (WIDTHS.0..=WIDTHS.1).contains(width) => Some(AttrValue::Int(*width)),
        Some(_) => return Err(CommandError::BadArg(Arc::from("width"))),
    };
    // A table that keeps its sizes is not made wider or narrower.
    let Some(at) = here(tx).filter(|at| !locked(&at.table)) else {
        return Ok(Applied::NotApplicable);
    };
    let col = line_of(args, "col", at.col, at.cols.len())?;
    // Every cell of the column says the width, so that the column keeps it whichever rows go.
    let mut changed = false;
    for row in 0..at.rows.len() {
        if let Some(cell) = at.cell(row, col).filter(|cell| cell.attr(key(WIDTH)) != width.as_ref()) {
            tx.set_attr(cell.id(), key(WIDTH), width.clone())?;
            changed = true;
        }
    }
    Ok(if changed { Applied::Yes } else { Applied::NotApplicable })
}

fn set_lines(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(said)) if [NO_LINES, LINES_BETWEEN].contains(&&**said) => {
            Some(AttrValue::Str(Arc::clone(said)))
        }
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    // Their colour is said beside which of them are drawn, or alone: a command that says only a
    // colour leaves which are drawn as it is.
    let color = match args.get("color") {
        None => None,
        Some(AttrValue::Null) => Some(None),
        Some(AttrValue::Int(color)) if u32::try_from(*color).is_ok() => Some(Some(AttrValue::Int(*color))),
        Some(_) => return Err(CommandError::BadArg(Arc::from("color"))),
    };
    let only_color = color.is_some() && args.get("value").is_none();
    let Some(at) = here(tx) else {
        return Ok(Applied::NotApplicable);
    };
    let mut changed = false;
    if !only_color && at.table.attr(key(LINES)) != value.as_ref() {
        tx.set_attr(at.table.id(), key(LINES), value)?;
        changed = true;
    }
    if let Some(color) = color.filter(|color| at.table.attr(key(LINE_COLOR)) != color.as_ref()) {
        tx.set_attr(at.table.id(), key(LINE_COLOR), color)?;
        changed = true;
    }
    Ok(if changed { Applied::Yes } else { Applied::NotApplicable })
}

fn set_titles(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let said = |name: &str| match args.get(name) {
        None | Some(AttrValue::Null) => Ok(None),
        Some(AttrValue::Bool(on)) => Ok(Some(*on)),
        Some(_) => Err(CommandError::BadArg(Arc::from(name))),
    };
    let (row, column) = (said("row")?, said("column")?);
    let Some(at) = here(tx).filter(|at| !locked(&at.table)) else {
        return Ok(Applied::NotApplicable);
    };
    // The cells of the first column, then those of the first row, each with whether it is of
    // titles from now on: the corner, told twice where both are said, ends as the row says.
    let mut cells: Vec<(Arc<Node>, bool)> = Vec::new();
    for (line, across) in [(column, false), (row, true)] {
        let Some(on) = line else { continue };
        let count = if across { at.cols.len() } else { at.rows.len() };
        for index in 0..count {
            let found = if across { at.cell(0, index) } else { at.cell(index, 0) };
            if let Some(cell) = found.filter(|cell| cell.is_live() && !ed_api::is_hidden(cell)) {
                cells.push((cell, on));
            }
        }
    }
    let grey = AttrValue::Int(TITLES_FILL);
    let bold = ed_api::prop_key(&Name::new(ed_plugin_marks::BOLD), true);
    let mut changed = false;
    for (cell, on) in cells {
        let now = cell.attr(key(FILL)).filter(|fill| **fill != AttrValue::Null);
        let fill = match (on, now) {
            (true, None) => Some(Some(grey.clone())),
            (false, Some(fill)) if *fill == grey => Some(None),
            _ => None,
        };
        if let Some(fill) = fill {
            tx.set_attr(cell.id(), key(FILL), fill)?;
            changed = true;
        }
        for block in ed_api::text_within(&cell) {
            let end = tx.doc().text_len(block).unwrap_or(0);
            if end > 0 {
                tx.set_props(block, 0, end, vec![(bold, on.then_some(AttrValue::Bool(true)))])?;
                changed = true;
            }
        }
    }
    Ok(if changed { Applied::Yes } else { Applied::NotApplicable })
}

fn set_header(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("rows") {
        None | Some(AttrValue::Null | AttrValue::Int(0)) => None,
        Some(AttrValue::Int(rows)) if (1..=MOST_HEADER).contains(rows) => Some(AttrValue::Int(*rows)),
        Some(_) => return Err(CommandError::BadArg(Arc::from("rows"))),
    };
    let Some(at) = here(tx).filter(|at| at.table.attr(key(HEADER)) != value.as_ref()) else {
        return Ok(Applied::NotApplicable);
    };
    tx.set_attr(at.table.id(), key(HEADER), value)?;
    Ok(Applied::Yes)
}

/// Pick from the start of one cell to the end of another: the caret's row, or the whole table.
/// What a command picks of the caret's table.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pick {
    Row,
    Column,
    Table,
}

fn pick(tx: &mut Tx<'_>, what: Pick) -> Applied {
    let Some(at) = here(tx) else {
        return Applied::NotApplicable;
    };
    let (rows, cols) = (at.rows.len().saturating_sub(1), at.cols.len().saturating_sub(1));
    let (first_row, last_row) = if what == Pick::Row { (at.row, at.row) } else { (0, rows) };
    let (first_col, last_col) = if what == Pick::Column { (at.col, at.col) } else { (0, cols) };
    // The last block of text under a cell, in reading order.
    let last_text = |cell: &Arc<Node>| -> Option<NodeId> {
        let inside = ed_api::text_nodes(tx.doc());
        let under = |node: &NodeId| {
            let mut above = Some(*node);
            while let Some(id) = above {
                if id == cell.id() {
                    return true;
                }
                above = tx.doc().parent_of(id);
            }
            false
        };
        inside.into_iter().rfind(under)
    };
    // The first block of text under a cell, in reading order: a cell brought from elsewhere may hold
    // no block of the name a new cell's first has.
    let first_text = |cell: &Arc<Node>| ed_api::text_within(cell).first().copied();
    let first_cell = at.slot(first_row, first_col).col;
    let from = at
        .cell(first_row, first_cell)
        .and_then(|cell| first_text(&cell))
        .or_else(|| at.text(first_row, first_cell));
    let to =
        at.cell(last_row, last_col).and_then(|cell| last_text(&cell)).or_else(|| at.text(last_row, last_col));
    let (Some(from), Some(to)) = (from, to) else {
        return Applied::NotApplicable;
    };
    let end = tx.doc().text_len(to).unwrap_or(0);
    let doc = tx.doc();
    let ends = doc.anchor_at(from, 0, Side::Before).zip(doc.anchor_at(to, end, Side::After));
    let Some((anchor, head)) = ends else {
        return Applied::NotApplicable;
    };
    tx.select(Some(ed_api::Selection { anchor, head }));
    Applied::Yes
}

/// The cells that what is picked reaches into, each once: for a merged cell, the cell it starts at.
fn picked_cells(tx: &Tx<'_>) -> Vec<Arc<Node>> {
    let mut found: Vec<Arc<Node>> = Vec::new();
    // What is picked to the start of a block leaves it out, unless it has no text: an empty cell
    // a row, a column or the table was picked to is one of them.
    let mut spans = tx.spans();
    if spans.len() > 1
        && spans.last().is_some_and(|(node, _, to)| *to == 0 && tx.doc().text_len(*node).unwrap_or(0) > 0)
    {
        spans.pop();
    }
    for block in spans.into_iter().map(|(node, ..)| node) {
        let Some(at) = place(tx.doc(), block) else { continue };
        let slot = at.slot(at.row, at.col);
        if let Some(cell) =
            at.cell(slot.row, slot.col).filter(|cell| found.iter().all(|seen| seen.id() != cell.id()))
        {
            found.push(cell);
        }
    }
    found
}

/// Say something on every picked cell that does not say it already.
fn say(tx: &mut Tx<'_>, name: &str, value: Option<&AttrValue>) -> Result<Applied, CommandError> {
    let cells: Vec<Arc<Node>> =
        picked_cells(tx).into_iter().filter(|cell| cell.attr(key(name)) != value).collect();
    for cell in &cells {
        tx.set_attr(cell.id(), key(name), value.cloned())?;
    }
    Ok(if cells.is_empty() { Applied::NotApplicable } else { Applied::Yes })
}

fn set_fill(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Int(color)) if u32::try_from(*color).is_ok() => Some(AttrValue::Int(*color)),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    say(tx, FILL, value.as_ref())
}

fn set_align(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(said)) if [MIDDLE, BOTTOM].contains(&&**said) => {
            Some(AttrValue::Str(Arc::clone(said)))
        }
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    say(tx, ALIGN, value.as_ref())
}

/// The row or column an argument names, counted from none, among `count`; the caret's without one.
fn line_of(args: &Args, name: &str, caret: usize, count: usize) -> Result<usize, CommandError> {
    match args.get(name) {
        None | Some(AttrValue::Null) => Ok(caret),
        Some(AttrValue::Int(at)) => usize::try_from(*at)
            .ok()
            .filter(|at| *at < count)
            .ok_or_else(|| CommandError::BadArg(Arc::from(name))),
        Some(_) => Err(CommandError::BadArg(Arc::from(name))),
    }
}

fn set_height(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let height = match args.get("height") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Int(height)) if (HEIGHTS.0..=HEIGHTS.1).contains(height) => {
            Some(AttrValue::Int(*height))
        }
        Some(_) => return Err(CommandError::BadArg(Arc::from("height"))),
    };
    let Some(at) = here(tx).filter(|at| !locked(&at.table)) else {
        return Ok(Applied::NotApplicable);
    };
    let row = line_of(args, "row", at.row, at.rows.len())?;
    // Every cell of the row says the height, so that the row keeps it whichever columns go.
    let mut changed = false;
    for col in 0..at.cols.len() {
        if let Some(cell) = at.cell(row, col).filter(|cell| cell.attr(key(HEIGHT)) != height.as_ref()) {
            tx.set_attr(cell.id(), key(HEIGHT), height.clone())?;
            changed = true;
        }
    }
    Ok(if changed { Applied::Yes } else { Applied::NotApplicable })
}

/// Every table of a document.
fn tables(doc: &Document) -> Vec<Arc<Node>> {
    let table_kind = kind_id(&Name::new(NODE));
    let mut found = Vec::new();
    let mut waiting: Vec<Arc<Node>> = vec![Arc::clone(doc.root())];
    while let Some(node) = waiting.pop() {
        if !node.is_live() {
            continue;
        }
        match node.body() {
            Body::Blocks(children) => waiting.extend(children.iter().map(|child| Arc::clone(child.node()))),
            Body::Grid(grid) if node.kind() == table_kind => {
                // The tables in its cells too.
                let (rows, cols) = lines(&node);
                for (row, col) in rows.iter().flat_map(|row| cols.iter().map(move |col| (*row, *col))) {
                    waiting.extend(grid.cell(row, col).map(Arc::clone));
                }
                found.push(node);
            }
            _ => {}
        }
    }
    found
}

/// A table that comes to end the document is given an empty paragraph after it: somewhere to
/// write on. Only a change that made the table the last thing does this — one that puts it in at
/// the end, or takes away what followed it. A change elsewhere adds nothing: whoever may only
/// fill a field, or write a note, is not held back by a table that already ended the document.
fn followed(tx: &mut Tx<'_>) -> Result<(), CommandError> {
    // The writing command already includes its caret paragraph. A terminal
    // table is valid in an imported document. Adding a paragraph while
    // replaying a restore or undo would change the saved text on the server.
    if tx.is_commit() {
        return Ok(());
    }
    let last = |doc: &Document| -> Option<Arc<Node>> {
        let Body::Blocks(children) = doc.root().body() else {
            return None;
        };
        children.iter().map(ed_api::model::Child::node).filter(|child| child.is_live()).last().cloned()
    };
    let table = kind_id(&Name::new(NODE));
    let ends = last(tx.doc()).filter(|found| found.kind() == table);
    let ended = last(tx.before()).filter(|found| found.kind() == table);
    if let Some(now) = ends.filter(|now| ended.as_ref().is_none_or(|was| was.id() != now.id())) {
        tx.insert_node(kind_id(&Name::new(paragraph::NODE)), NodePos::After(now.id()))?;
    }
    Ok(())
}

/// A cell another cell lies over says that it is not shown, and no other cell does.
fn mend(tx: &mut Tx<'_>) -> Result<(), CommandError> {
    let table_kind = kind_id(&Name::new(NODE));
    let touched: Vec<Arc<Node>> = match tx.touched() {
        Touched::All => tables(tx.doc()),
        Touched::Nodes(nodes) => {
            // The tables the touched nodes are, or are inside.
            let mut found: Vec<Arc<Node>> = Vec::new();
            for node in nodes {
                let mut at = Some(*node);
                while let Some(id) = at {
                    let table = tx.doc().node(id).filter(|node| node.kind() == table_kind);
                    if let Some(table) =
                        table.filter(|table| found.iter().all(|seen| seen.id() != table.id()))
                    {
                        found.push(table);
                    }
                    at = tx.doc().parent_of(id);
                }
            }
            found
        }
    };
    for table in touched {
        let (rows, cols) = lines(&table);
        let Body::Grid(grid) = table.body() else { continue };
        let hidden = omitted(&table, &rows, &cols);
        for (r, (row, line)) in rows.iter().zip(shape(&table, &rows, &cols)).enumerate() {
            for (c, (col, slot)) in cols.iter().zip(line).enumerate() {
                let Some(cell) = grid.cell(*row, *col) else { continue };
                let shown = (slot.row, slot.col) == (r, c) && !hidden.contains(&cell.id());
                if is_hidden(cell) == shown {
                    tx.set_attr(cell.id(), key(HIDDEN), (!shown).then_some(AttrValue::Bool(true)))?;
                }
            }
        }
    }
    Ok(())
}

impl Plugin for Table {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(paragraph::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let (table, cell) = (Name::new(NODE), Name::new(CELL));
        let plain = Name::new(paragraph::NODE);
        // A cell holds blocks of text, and tables: a table may stand in a cell of another.
        let children = vec![Name::new(paragraph::TEXT_BLOCK), table.clone()];
        r.node(NodeSpec {
            name: cell.clone(),
            content: Content::Blocks { children, min: 1 },
            groups: vec![],
        })?;
        let content = Content::Grid { cell: cell.clone(), child: plain.clone() };
        r.node(NodeSpec { name: table.clone(), content, groups: vec![Name::new(paragraph::BLOCK)] })?;
        for (name, value) in [
            (WIDTH, ValueType::Int),
            (HEIGHT, ValueType::Int),
            (FILL, ValueType::Int),
            (ALIGN, ValueType::Str),
        ] {
            r.attr(AttrSpec { name: Name::new(name), value, on: Scope::Only(vec![cell.clone()]) })?;
        }
        r.layout(&cell, Model::Flow(Flow { start: PAD, end: PAD }))?;
        r.layout(&table, Model::Block(Arc::new(TableLayout { space: DEFAULT_SPACE, lines: self.lines })))?;
        let lined = self.lines;
        r.grid(&table, move |node, room, inside| prose(node, room, lined, inside));
        let (table_kind, plain_kind) = (kind_id(&table), kind_id(&plain));
        r.command(&Name::new(INSERT_TABLE), move |tx, args| {
            let (rows, cols) = (count(args, "rows", MOST.0)?, count(args, "cols", MOST.1)?);
            let Some((block, _)) = tx.head() else {
                return Ok(Applied::NotApplicable);
            };
            // Inside a table a new one goes after the whole table.
            let after = place(tx.doc(), block).map_or(block, |at| at.table.id());
            let grid = tx.insert_node(table_kind, NodePos::After(after))?;
            let mut made: [Vec<LineId>; 2] = [Vec::new(), Vec::new()];
            for (axis, count, lines) in [(Axis::Row, rows, 0), (Axis::Col, cols, 1)] {
                let mut after = None;
                for _ in 0..count {
                    let line = tx.fresh(1)?;
                    tx.push(Op::InsertLine { axis, id: line, grid, after })?;
                    after = Some(line);
                    if let Some(lines) = made.get_mut(lines) {
                        lines.push(line);
                    }
                }
            }
            let [row_ids, col_ids] = made;
            for row in &row_ids {
                for col in &col_ids {
                    tx.push(Op::Materialise { grid, row: *row, col: *col })?;
                }
            }
            // A table is never the last thing in its holder: there is a block to write in after it.
            let last = tx.doc().index_in_parent(grid).and_then(|(holder, _)| {
                let holder = tx.doc().node(holder)?;
                let Body::Blocks(children) = holder.body() else {
                    return None;
                };
                let shown = children.iter().filter(|child| child.node().is_live()).last()?;
                Some(shown.node().id() == grid)
            });
            if last == Some(true) {
                tx.insert_node(plain_kind, NodePos::After(grid))?;
            }
            if let (Some(row), Some(col)) = (row_ids.first(), col_ids.first()) {
                tx.place_caret(cell_child_id(grid, *row, *col), 0)?;
            }
            Ok(Applied::Yes)
        })?;
        rows_and_columns(r)?;
        r.command(&Name::new(DELETE_TABLE), |tx, _| match here(tx) {
            Some(at) => delete_table(tx, &at),
            None => Ok(Applied::NotApplicable),
        })?;
        r.command(&Name::new(MERGE_CELLS), |tx, _| merge(tx))?;
        r.command(&Name::new(SPLIT_CELL), |tx, _| split_cell(tx))?;
        r.command(&Name::new(SET_COLUMN_WIDTH), set_width)?;
        r.answer(&Name::new(CELLS), told)?;
        r.attr(AttrSpec {
            name: Name::new(LINES),
            value: ValueType::Str,
            on: Scope::Only(vec![table.clone()]),
        })?;
        r.command(&Name::new(SET_TABLE_LINES), set_lines)?;
        r.attr(AttrSpec {
            name: Name::new(HEADER),
            value: ValueType::Int,
            on: Scope::Only(vec![table.clone()]),
        })?;
        r.command(&Name::new(SET_TABLE_HEADER), set_header)?;
        r.command(&Name::new(SET_TABLE_TITLES), set_titles)?;
        room(r, &table)?;
        r.command(&Name::new(PICK_ROW), |tx, _| Ok(pick(tx, Pick::Row)))?;
        r.command(&Name::new(PICK_COLUMN), |tx, _| Ok(pick(tx, Pick::Column)))?;
        r.command(&Name::new(PICK_TABLE), |tx, _| Ok(pick(tx, Pick::Table)))?;
        r.picks(picks);
        r.command(&Name::new(CLEAR_CELLS), clear_cells)?;
        r.command(&Name::new(SET_CELL_FILL), set_fill)?;
        r.command(&Name::new(SET_CELL_ALIGN), set_align)?;
        r.command(&Name::new(SET_ROW_HEIGHT), set_height)?;
        r.normaliser(0, mend);
        r.normaliser(0, followed);
        // In a table the tab key goes from cell to cell.
        r.before(&Name::new(editing::TAB), |tx, _| step(tx, false));
        r.before(&Name::new(editing::BACK_TAB), |tx, _| step(tx, true));
        Ok(())
    }
}
