//! Tables: rows and columns of cells, each cell holding blocks of text, ruled with lines.

mod layout;

use std::sync::Arc;

use ed_api::base::{Au, IdRangeSet};
use ed_api::layout::{Flow, Model};
use ed_api::model::{Axis, Body, Document, LineId, Node, NodeId, NodePos, Op, cell_child_id};
use ed_api::{
    Applied, Args, CommandError, Content, Name, NodeSpec, Plugin, RegisterError, Registrar, Tx, kind_id,
};
use ed_plugin_editing as editing;
use ed_plugin_paragraph as paragraph;

pub use layout::{PAD, PAD_V, RULE, Ruled, TableLayout};

pub const ID: &str = "table";
pub const NODE: &str = "table";
pub const CELL: &str = "table-cell";

/// A new table of `rows` by `cols` after the caret's block; the caret goes into its first cell.
pub const INSERT_TABLE: &str = "insert-table";
/// A new row below the caret's, or above it with `before`.
pub const ADD_ROW: &str = "add-row";
/// A new column after the caret's, or before it with `before`.
pub const ADD_COLUMN: &str = "add-column";
pub const DELETE_ROW: &str = "delete-row";
pub const DELETE_COLUMN: &str = "delete-column";
pub const DELETE_TABLE: &str = "delete-table";

/// The most rows and columns a new table is made with.
pub const MOST: (i64, i64) = (100, 20);

#[derive(Clone, Copy, Debug, Default)]
pub struct Table;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Table)
}

/// The shown rows and columns of a table, in order.
pub(crate) fn lines(node: &Node) -> (Vec<LineId>, Vec<LineId>) {
    let Body::Grid(grid) = node.body() else {
        return (Vec::new(), Vec::new());
    };
    let live = |axis: Axis| -> Vec<LineId> {
        grid.lines(axis).iter().filter(|line| line.is_live()).map(ed_api::model::Line::id).collect()
    };
    (live(Axis::Row), live(Axis::Col))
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
    let index = at.row.saturating_mul(cols).saturating_add(at.col);
    let next = if back { index.checked_sub(1) } else { index.checked_add(1) };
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
    if let Some(target) = at.text(next.div_euclid(cols.max(1)), next.rem_euclid(cols.max(1))) {
        tx.place_caret(target, 0)?;
    }
    Ok(Applied::Yes)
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
        // A cell holds blocks of text, not tables.
        let children = vec![Name::new(paragraph::TEXT_BLOCK)];
        r.node(NodeSpec {
            name: cell.clone(),
            content: Content::Blocks { children, min: 1 },
            groups: vec![],
        })?;
        let content = Content::Grid { cell: cell.clone(), child: plain.clone() };
        r.node(NodeSpec { name: table.clone(), content, groups: vec![Name::new(paragraph::BLOCK)] })?;
        r.layout(&cell, Model::Flow(Flow { start: PAD, end: PAD }))?;
        r.layout(&table, Model::Block(Arc::new(TableLayout { space: Au::points(6) })))?;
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
        r.command(&Name::new(ADD_ROW), |tx, args| add(tx, args, Axis::Row))?;
        r.command(&Name::new(ADD_COLUMN), |tx, args| add(tx, args, Axis::Col))?;
        r.command(&Name::new(DELETE_ROW), |tx, _| delete(tx, Axis::Row))?;
        r.command(&Name::new(DELETE_COLUMN), |tx, _| delete(tx, Axis::Col))?;
        r.command(&Name::new(DELETE_TABLE), |tx, _| match here(tx) {
            Some(at) => delete_table(tx, &at),
            None => Ok(Applied::NotApplicable),
        })?;
        // In a table the tab key goes from cell to cell.
        r.before(&Name::new(editing::TAB), |tx, _| step(tx, false));
        r.before(&Name::new(editing::BACK_TAB), |tx, _| step(tx, true));
        Ok(())
    }
}
