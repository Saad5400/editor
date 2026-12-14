//! Rows and columns with ids. A cell is the pair (row id, column id); it needs no repair when lines are added.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::{ElemId, OrderKey};

use crate::node::{Child, Node, NodeSummary};
use crate::pmap::PMap;
use crate::seq::{Bias, Dimension, Item, Seq, Summary};
use crate::text::{ByKey, DelSet};
use crate::types::{Axis, KindId, LineId, NodeId, RegionId};

/// A row or a column.
#[derive(Clone, Debug)]
pub struct Line {
    pub(crate) id: LineId,
    pub(crate) key: OrderKey,
    pub(crate) del: DelSet,
}

impl Line {
    pub fn id(&self) -> LineId {
        self.id
    }

    pub fn deleted_by(&self) -> &DelSet {
        &self.del
    }

    pub fn is_live(&self) -> bool {
        self.del.is_empty()
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LineSummary {
    max_key: Option<OrderKey>,
    pub visible: u64,
}

impl Summary for LineSummary {
    fn add(&mut self, other: &Self) {
        if other.max_key.is_some() {
            self.max_key.clone_from(&other.max_key);
        }
        self.visible = self.visible.saturating_add(other.visible);
    }
}

impl Item for Line {
    type Summary = LineSummary;

    fn summary(&self) -> LineSummary {
        LineSummary { max_key: Some(self.key.clone()), visible: u64::from(self.del.is_empty()) }
    }
}

impl Dimension<LineSummary> for ByKey {
    fn of(summary: &LineSummary) -> Self {
        Self(summary.max_key.clone())
    }

    fn plus(self, other: Self) -> Self {
        self.plus_key(other)
    }
}

/// Cells merged into one: every line now between the corner lines, on both axes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Region {
    pub r1: LineId,
    pub c1: LineId,
    pub r2: LineId,
    pub c2: LineId,
    pub(crate) del: DelSet,
}

impl Region {
    pub fn deleted_by(&self) -> &DelSet {
        &self.del
    }

    pub fn is_live(&self) -> bool {
        self.del.is_empty()
    }
}

/// Inclusive index ranges on both axes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Extent {
    pub(crate) rows: (usize, usize),
    pub(crate) cols: (usize, usize),
}

pub(crate) fn overlaps(a: &Extent, b: &Extent) -> bool {
    let cross = |x: (usize, usize), y: (usize, usize)| x.0 <= y.1 && y.0 <= x.1;
    cross(a.rows, b.rows) && cross(a.cols, b.cols)
}

#[derive(Clone, Debug)]
pub struct GridBody {
    pub(crate) rows: Seq<Line>,
    pub(crate) cols: Seq<Line>,
    pub(crate) cells: PMap<(LineId, LineId), Child>,
    pub(crate) regions: PMap<RegionId, Region>,
    pub(crate) cell_kind: KindId,
    pub(crate) child_kind: KindId,
    /// What the cells add up to; visible totals count only cells whose row and column are live.
    pub(crate) below: NodeSummary,
}

/// The id of the cell node at (row, column) of a grid.
pub fn cell_id(grid: NodeId, row: LineId, col: LineId) -> NodeId {
    ElemId::derived(&[grid, row, col], 0)
}

/// The id of the text block a cell is created with.
pub fn cell_child_id(grid: NodeId, row: LineId, col: LineId) -> NodeId {
    ElemId::derived(&[grid, row, col], 1)
}

impl GridBody {
    pub(crate) fn empty(cell_kind: KindId, child_kind: KindId) -> Self {
        Self {
            rows: Seq::new(),
            cols: Seq::new(),
            cells: PMap::new(),
            regions: PMap::new(),
            cell_kind,
            child_kind,
            below: NodeSummary::default(),
        }
    }

    /// Recompute the totals after any change to lines or cells.
    pub(crate) fn sealed(mut self) -> Self {
        let live = |lines: &Seq<Line>| -> BTreeMap<LineId, bool> {
            lines.iter().map(|line| (line.id, line.is_live())).collect()
        };
        let (rows, cols) = (live(&self.rows), live(&self.cols));
        let mut below = NodeSummary::default();
        for ((row, col), cell) in self.cells.iter() {
            let mut summary = cell.node().summary();
            let shown = rows.get(row).copied().unwrap_or(false) && cols.get(col).copied().unwrap_or(false);
            if !shown {
                summary.visible_nodes = 0;
                summary.visible_chars = 0;
                summary.visible_utf16 = 0;
            }
            below.add(&summary);
        }
        below.max_key = None;
        self.below = below;
        self
    }

    /// The kind of every cell node.
    pub fn cell_kind(&self) -> KindId {
        self.cell_kind
    }

    /// The kind of the text block a cell is created with.
    pub fn child_kind(&self) -> KindId {
        self.child_kind
    }

    pub fn rows(&self) -> impl Iterator<Item = &Line> {
        self.rows.iter()
    }

    pub fn cols(&self) -> impl Iterator<Item = &Line> {
        self.cols.iter()
    }

    pub fn lines(&self, axis: Axis) -> &Seq<Line> {
        match axis {
            Axis::Row => &self.rows,
            Axis::Col => &self.cols,
        }
    }

    /// The cell node at (row, column), if anything was ever written into it.
    pub fn cell(&self, row: LineId, col: LineId) -> Option<&Arc<Node>> {
        self.cells.get(&(row, col)).map(Child::node)
    }

    /// Every region, deleted ones included, in id order.
    pub fn regions(&self) -> impl Iterator<Item = (RegionId, &Region)> {
        self.regions.iter().map(|(id, region)| (*id, region))
    }

    pub(crate) fn line_index(&self, axis: Axis, key: &OrderKey) -> Option<usize> {
        let lines = self.lines(axis);
        let index = lines.seek(&ByKey(Some(key.clone())), Bias::Left).index;
        lines.get(index).filter(|line| line.key == *key).map(|_| index)
    }

    pub(crate) fn with_lines(&self, axis: Axis, lines: Seq<Line>) -> Self {
        let mut next = self.clone();
        match axis {
            Axis::Row => next.rows = lines,
            Axis::Col => next.cols = lines,
        }
        if next.cells.is_empty() { next } else { next.sealed() }
    }

    pub(crate) fn with_cell(&self, row: LineId, col: LineId, cell: Arc<Node>) -> Self {
        let mut next = self.clone();
        let added = cell.summary();
        next.cells = next.cells.insert((row, col), Child(cell));
        // A split creates several thousand cells. Recounting every previous cell after
        // each insert, attribute change and move makes that operation quadratic.
        // No lines hidden means each cell contributes its own summary in full.
        let all_live = |lines: &Seq<Line>| usize::try_from(lines.summary().visible) == Ok(lines.len());
        if !all_live(&self.rows) || !all_live(&self.cols) {
            return next.sealed();
        }
        let previous = self.cell(row, col).map(|old| old.summary()).unwrap_or_default();
        let total = &mut next.below;
        total.visible_nodes = total.visible_nodes.saturating_sub(previous.visible_nodes);
        total.visible_chars = total.visible_chars.saturating_sub(previous.visible_chars);
        total.visible_utf16 = total.visible_utf16.saturating_sub(previous.visible_utf16);
        total.live_items = total.live_items.saturating_sub(previous.live_items);
        total.total_nodes = total.total_nodes.saturating_sub(previous.total_nodes);
        total.total_chars = total.total_chars.saturating_sub(previous.total_chars);
        total.add(&added);
        total.max_key = None;
        next
    }

    pub(crate) fn with_regions(&self, regions: PMap<RegionId, Region>) -> Self {
        Self { regions, ..self.clone() }
    }

    /// Cell nodes that exist, row by row, deleted lines included.
    pub(crate) fn cells_in_order(&self) -> Vec<Arc<Node>> {
        let mut found = Vec::new();
        for row in &self.rows {
            for col in &self.cols {
                found.extend(self.cell(row.id, col.id).map(Arc::clone));
            }
        }
        found
    }
}
