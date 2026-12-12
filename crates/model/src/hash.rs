//! Two content hashes, cached per node so that an edit rehashes only the path it copied.

use core::fmt;
use std::sync::{Arc, OnceLock};

use ed_base::{ActorId, Digest, IdRangeSet};

use crate::doc::{Document, Slot};
use crate::grid::GridBody;
use crate::history::Did;
use crate::node::{Body, Node};
use crate::seq::{Fold, Seq};
use crate::suggest::{Proposed, Status, Suggestion};
use crate::text::{DelSet, TextRun};
use crate::types::{Anchor, AttrValue, NodeId, Props, Side};

/// Which hash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    /// Everything `apply` can change.
    State,
    /// Only what a reader sees.
    Visible,
}

/// A node's hashes once computed. A copy of a node starts with none.
#[derive(Default)]
pub(crate) struct Cached {
    state: OnceLock<u128>,
    visible: OnceLock<u128>,
}

impl Clone for Cached {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl fmt::Debug for Cached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Cached")
    }
}

impl Cached {
    fn slot(&self, mode: Mode) -> &OnceLock<u128> {
        match mode {
            Mode::State => &self.state,
            Mode::Visible => &self.visible,
        }
    }
}

/// The visible hash of anything a reader does not see.
const UNSEEN: u128 = 0;

fn value(digest: &mut Digest, value: &AttrValue) {
    match value {
        AttrValue::Null => digest.u64(0),
        AttrValue::Bool(flag) => digest.u64(1).u64(u64::from(*flag)),
        AttrValue::Int(number) => digest.u64(2).bytes(&number.to_le_bytes()),
        AttrValue::Str(text) => digest.u64(3).bytes(text.as_bytes()),
    };
}

fn optional(digest: &mut Digest, found: Option<&AttrValue>) {
    match found {
        None => {
            digest.u64(0);
        }
        Some(found) => {
            digest.u64(1);
            value(digest, found);
        }
    }
}

fn deletions(digest: &mut Digest, del: &DelSet) {
    digest.count(del.stamps().count());
    for (op, seq) in del.stamps() {
        digest.id(op).u64(seq);
    }
}

fn anchor(digest: &mut Digest, anchor: &Anchor) {
    match anchor {
        Anchor::Elem(id, side) => digest.u64(u64::from(*side == Side::After)).id(*id),
        Anchor::Start(node) => digest.u64(2).id(*node),
    };
}

impl Props {
    /// A content key for comparing the properties of a run across edits, independent
    /// of its location and of the operations that produced it.
    pub fn content_hash(&self) -> u128 {
        let mut digest = Digest::new(5);
        props(&mut digest, self);
        digest.finish()
    }
}

fn props(digest: &mut Digest, props: &Props) {
    digest.count(props.iter().count());
    for (key, found) in props.iter() {
        digest.u64(u64::from(key.raw()));
        value(digest, found);
    }
}

fn id_set(digest: &mut Digest, elems: &IdRangeSet) {
    digest.count(elems.iter().count());
    for range in elems.iter() {
        digest.u64(range.actor.get()).u64(range.start).u64(range.end);
    }
}

fn slot(digest: &mut Digest, slot: &Slot) {
    digest.id(slot.parent);
    for sibling in [slot.prev, slot.prev_live] {
        match sibling {
            None => digest.u64(0),
            Some(sibling) => digest.u64(1).id(sibling),
        };
    }
}

fn did(digest: &mut Digest, did: &Did) {
    match did {
        Did::Props { writes } => {
            digest.u64(1).count(writes.len());
            for (changes, edits) in writes {
                digest.count(changes.len());
                for (key, found) in changes {
                    digest.u64(u64::from(key.raw()));
                    optional(digest, found.as_ref());
                }
                digest.count(edits.len());
                for edit in edits {
                    digest.u64(edit.range.actor.get()).u64(edit.range.start).u64(edit.range.end);
                    props(digest, &edit.old);
                }
            }
        }
        Did::Visibility { op, elems, deleted } => {
            digest.u64(2).u64(u64::from(*deleted));
            match op {
                None => digest.u64(0),
                Some(op) => digest.u64(1).id(*op),
            };
            id_set(digest, elems);
        }
        Did::Split { new_id, from } => {
            digest.u64(3).id(*new_id).id(*from);
        }
        Did::Merge { right } => {
            digest.u64(4).id(*right);
        }
        Did::Move { node, from, placed } => {
            digest.u64(5).id(*node);
            slot(digest, from);
            slot(digest, placed);
        }
        Did::Attr { op, node, key, old, old_writer } => {
            digest.u64(6).id(*op).id(*node).u64(u64::from(key.0));
            optional(digest, old.as_ref());
            match old_writer {
                None => digest.u64(0),
                Some(writer) => digest.u64(1).id(*writer),
            };
        }
        Did::RangeData { op, id, old, old_writer } => {
            digest.u64(7).id(*op).id(*id).id(*old_writer);
            optional(digest, old.as_ref());
        }
        Did::Kind { op, node, old, old_writer } => {
            digest.u64(8).id(*op).id(*node).u64(u64::from(old.0));
            match old_writer {
                None => digest.u64(0),
                Some(writer) => digest.u64(1).id(*writer),
            };
        }
    }
}

fn suggestion(digest: &mut Digest, found: &Suggestion) {
    match found.status {
        Status::Open => digest.u64(0),
        Status::Accepted { op, seq } => digest.u64(1).id(op).u64(seq),
        Status::Rejected { op, seq } => digest.u64(2).id(op).u64(seq),
    };
    optional(digest, found.data.as_ref());
    for list in [&found.done, &found.resolved] {
        digest.count(list.len());
        for entry in list {
            did(digest, entry);
        }
    }
    digest.count(found.proposed.len());
    for proposed in &found.proposed {
        match proposed {
            Proposed::Delete(elems) => {
                digest.u64(1);
                id_set(digest, elems);
            }
            Proposed::Join(right) => {
                digest.u64(2).id(*right);
            }
        }
    }
}

/// A stretch of text that hashes as one piece however it is split into runs.
struct Piece<'a> {
    actor: ActorId,
    start: u64,
    end: u64,
    del: &'a DelSet,
    props: &'a Props,
    text: Vec<&'a str>,
}

/// Hash runs as maximal pieces of consecutive ids with one deletion state and one set of properties.
fn text(digest: &mut Digest, runs: &Seq<TextRun>, mode: Mode) {
    let flush = |digest: &mut Digest, piece: Piece<'_>| {
        digest.u64(piece.actor.get()).u64(piece.start).u64(piece.end);
        if mode == Mode::State {
            deletions(digest, piece.del);
        }
        props(digest, piece.props);
        digest.bytes(piece.text.concat().as_bytes());
    };
    let mut open: Option<Piece<'_>> = None;
    for run in runs {
        if mode == Mode::Visible && !run.is_live() {
            continue;
        }
        let end = run.start.saturating_add(run.len());
        if let Some(piece) = &mut open
            && piece.actor == run.actor
            && piece.end == run.start
            && *piece.del == run.del
            && *piece.props == run.props
        {
            piece.end = end;
            piece.text.push(&run.text);
            continue;
        }
        if let Some(piece) = open.take() {
            flush(digest, piece);
        }
        open = Some(Piece {
            actor: run.actor,
            start: run.start,
            end,
            del: &run.del,
            props: &run.props,
            text: vec![&run.text],
        });
    }
    if let Some(piece) = open {
        flush(digest, piece);
    }
    digest.u64(u64::MAX);
}

impl Mode {
    /// Where a sequence remembers its fold for this hash.
    fn slot(self) -> usize {
        match self {
            Self::State => 0,
            Self::Visible => 1,
        }
    }
}

/// The children whose hashes must be known before this node's hash can be computed. With `fresh`, all of
/// them; otherwise, for a list of blocks, only those in the parts of the list that changed.
fn below(node: &Node, mode: Mode, fresh: bool) -> Vec<Arc<Node>> {
    match (&node.body, mode) {
        (Body::Leaf | Body::Inline(_), _) => Vec::new(),
        (Body::Blocks(children), _) if fresh => children.iter().map(|child| Arc::clone(&child.0)).collect(),
        (Body::Blocks(children), _) => {
            children.pending(mode.slot()).into_iter().map(|child| Arc::clone(&child.0)).collect()
        }
        (Body::Grid(grid), Mode::State) => grid.cells.iter().map(|(_, cell)| Arc::clone(&cell.0)).collect(),
        (Body::Grid(grid), Mode::Visible) => {
            let mut cells = Vec::new();
            for row in grid.rows.iter().filter(|line| line.is_live()) {
                for col in grid.cols.iter().filter(|line| line.is_live()) {
                    cells.extend(grid.cell(row.id, col.id).map(Arc::clone));
                }
            }
            cells
        }
    }
}

fn grid(digest: &mut Digest, grid: &GridBody, mode: Mode) {
    let all = mode == Mode::State;
    if all {
        digest.u64(u64::from(grid.cell_kind.0)).u64(u64::from(grid.child_kind.0));
    }
    for lines in [&grid.rows, &grid.cols] {
        for line in lines.iter().filter(|line| all || line.is_live()) {
            digest.u64(1).id(line.id);
            if all {
                deletions(digest, &line.del);
            }
        }
        digest.u64(0);
    }
    for (id, region) in grid.regions().filter(|(_, region)| all || region.is_live()) {
        digest.u64(1).id(id).id(region.r1).id(region.c1).id(region.r2).id(region.c2);
        if all {
            deletions(digest, &region.del);
        }
    }
    digest.u64(0);
}

fn node_hash(node: &Node, mode: Mode, children: &[u128], fresh: bool) -> u128 {
    let all = mode == Mode::State;
    if !all && !node.is_live() {
        return UNSEEN;
    }
    let mut digest = Digest::new(if all { 1 } else { 2 });
    digest.id(node.id).u64(u64::from(node.kind.0));
    if all {
        match node.kind_writer {
            None => digest.u64(0),
            Some(writer) => digest.u64(1).id(writer),
        };
    }
    for (key, (found, writer)) in node.attrs.iter() {
        if all {
            digest.u64(1).u64(u64::from(key.0)).id(*writer);
            optional(&mut digest, found.as_ref());
        } else if let Some(found) = found {
            digest.u64(1).u64(u64::from(key.0));
            value(&mut digest, found);
        }
    }
    digest.u64(0);
    if all {
        deletions(&mut digest, &node.del);
        match &node.merged {
            None => {
                digest.u64(0);
            }
            Some(merge) => {
                digest.u64(1).id(merge.op).id(merge.into).u64(merge.seq);
                anchor(&mut digest, &merge.boundary);
            }
        }
    }
    match &node.body {
        Body::Leaf => {
            digest.u64(0);
        }
        Body::Blocks(_) => {
            digest.u64(1);
        }
        Body::Inline(runs) => {
            digest.u64(2);
            text(&mut digest, runs, mode);
        }
        Body::Grid(body) => {
            digest.u64(3);
            grid(&mut digest, body, mode);
        }
    }
    // What is not shown does not enter the visible hash.
    let seen = |hash: u128| (all || hash != UNSEEN).then_some(hash);
    let fold = match &node.body {
        // A list of blocks remembers the fold of its unchanged parts; by now every child that had to be
        // hashed again has been.
        Body::Blocks(list) if !fresh => {
            list.fold(mode.slot(), &|child| child.0.hash.slot(mode).get().copied().and_then(seen))
        }
        _ => Fold::of(children.iter().copied().filter_map(seen)),
    };
    let [first, second] = fold.words();
    digest.u64(fold.count()).u64(first).u64(second);
    digest.finish()
}

/// Hash of the subtree at `root`. With `fresh`, nothing cached is read or written.
fn tree_hash(root: &Arc<Node>, mode: Mode, fresh: bool) -> u128 {
    let mut work: Vec<(Arc<Node>, Option<usize>)> = vec![(Arc::clone(root), None)];
    let mut values: Vec<u128> = Vec::new();
    while let Some((node, expanded)) = work.pop() {
        let Some(count) = expanded else {
            if !fresh && let Some(known) = node.hash.slot(mode).get() {
                values.push(*known);
                continue;
            }
            let children = below(&node, mode, fresh);
            work.push((node, Some(children.len())));
            work.extend(children.into_iter().rev().map(|child| (child, None)));
            continue;
        };
        let children = values.split_off(values.len().saturating_sub(count));
        let hash = node_hash(&node, mode, &children, fresh);
        if !fresh {
            let _ = node.hash.slot(mode).set(hash);
        }
        values.push(hash);
    }
    values.pop().unwrap_or(UNSEEN)
}

pub(crate) fn content_hash(node: &Arc<Node>) -> u128 {
    tree_hash(node, Mode::Visible, false)
}

impl Document {
    /// True if `id` and everything above it is neither deleted nor merged away, and no cell on the way is in
    /// a deleted row or column.
    pub fn is_shown(&self, id: NodeId) -> bool {
        let mut current = id;
        for _ in 0..=self.nodes.len() {
            let (Some(loc), Ok(node)) = (self.nodes.get(&current), self.fetch(current)) else {
                return false;
            };
            if !node.is_live() {
                return false;
            }
            let Some(parent) = loc.parent else {
                return true;
            };
            if let Some((row, col)) = loc.cell {
                let live = |line| {
                    let Some(at) = self.lines.get(&line) else {
                        return false;
                    };
                    let Ok(holder) = self.fetch(at.grid) else {
                        return false;
                    };
                    let Body::Grid(grid) = &holder.body else {
                        return false;
                    };
                    let lines = grid.lines(at.axis);
                    grid.line_index(at.axis, &at.key)
                        .and_then(|index| lines.get(index))
                        .is_some_and(crate::grid::Line::is_live)
                };
                if !live(row) || !live(col) {
                    return false;
                }
            }
            current = parent;
        }
        false
    }

    /// Where a live range shows: container and offset of both ends. An end inside hidden content shows at
    /// the other end. `None` when the range is deleted or wholly inside hidden content.
    pub fn range_as_seen(&self, range: &crate::doc::Range) -> Option<[(NodeId, u64); 2]> {
        let place = |anchor: &Anchor| {
            let pos = self.anchor_offset(anchor)?;
            self.is_shown(pos.container).then_some((pos.container, pos.offset))
        };
        let (start, end) = (place(&range.start), place(&range.end));
        let ends = [start.or(end)?, end.or(start)?];
        range.is_live().then_some(ends)
    }

    fn hash(&self, mode: Mode, fresh: bool) -> u128 {
        let all = mode == Mode::State;
        let mut digest = Digest::new(if all { 3 } else { 4 });
        digest.u128(tree_hash(&self.root, mode, fresh));
        for (id, range) in self.ranges.iter() {
            if all {
                digest.u64(1).id(*id).u64(u64::from(range.kind.0)).id(range.data_writer);
                anchor(&mut digest, &range.start);
                anchor(&mut digest, &range.end);
                optional(&mut digest, range.data.as_ref());
                digest.u64(u64::from(range.detached));
                deletions(&mut digest, &range.del);
                continue;
            }
            if let Some([start, end]) = self.range_as_seen(range) {
                digest.u64(1).id(*id).u64(u64::from(range.kind.0));
                digest.id(start.0).u64(start.1).id(end.0).u64(end.1);
                optional(&mut digest, range.data.as_ref());
            }
        }
        digest.u64(0);
        // A closed suggestion shows nothing; an open one marks what it covers.
        for (id, found) in self.suggestions.iter().filter(|(_, found)| all || found.status == Status::Open) {
            digest.u64(1).id(*id);
            suggestion(&mut digest, found);
        }
        digest.finish()
    }

    /// Hash of everything `apply` can change, deleted content and commit stamps included. Two replicas at
    /// the same commit must agree on it.
    pub fn state_hash(&self) -> u128 {
        self.hash(Mode::State, false)
    }

    /// Hash of what a reader sees: live structure, text with its ids and properties, live ranges by where
    /// they resolve. A deletion that is undone, or a purge, leaves it unchanged.
    pub fn visible_hash(&self) -> u128 {
        self.hash(Mode::Visible, false)
    }

    /// Both hashes recomputed from nothing, for checking the cached ones.
    #[doc(hidden)]
    pub fn hashes_from_scratch(&self) -> (u128, u128) {
        (self.hash(Mode::State, true), self.hash(Mode::Visible, true))
    }
}
