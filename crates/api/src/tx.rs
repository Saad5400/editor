//! A transaction being built by a command, and the hooks that see it.

use core::any::Any;
use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_base::{ActorId, ElemId, IdRangeSet};
use ed_model::{
    Anchor, AttrKey, AttrValue, Body, Document, Fail, KindId, Node, NodeId, NodePos, Op, Outcome, PropChange,
    Props, Side, SuggestionId, TextProps,
};

use crate::name::Name;
use crate::schema::{Problem, Schema};

/// The user's selection, held by ids so it stays put while others edit. Equal ends are a caret.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Selection {
    pub anchor: Anchor,
    pub head: Anchor,
}

impl Selection {
    pub fn caret(at: Anchor) -> Self {
        Self { anchor: at, head: at }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Applied {
    Yes,
    /// The command has nothing to do in this state.
    NotApplicable,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CommandError {
    Unknown(Name),
    /// A named argument is missing or has the wrong type.
    BadArg(Arc<str>),
    Fail(Fail),
    OutOfIds,
    /// A plugin's filter refused the transaction.
    Rejected {
        by: Name,
        reason: Arc<str>,
    },
    /// The transaction would leave a node breaking the rules of its kind.
    Schema(Problem),
    /// Normalisers kept adding operations.
    Unsettled,
}

impl From<Fail> for CommandError {
    fn from(fail: Fail) -> Self {
        Self::Fail(fail)
    }
}

/// Named arguments of a command.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Args(BTreeMap<Arc<str>, AttrValue>);

impl Args {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with(mut self, key: &str, value: AttrValue) -> Self {
        self.0.insert(Arc::from(key), value);
        self
    }

    pub fn get(&self, key: &str) -> Option<&AttrValue> {
        self.0.get(key)
    }

    /// These arguments without the one named, and what it said.
    #[must_use]
    pub fn without(mut self, key: &str) -> (Self, Option<AttrValue>) {
        let said = self.0.remove(key);
        (self, said)
    }

    pub fn str(&self, key: &str) -> Result<&str, CommandError> {
        match self.0.get(key) {
            Some(AttrValue::Str(text)) => Ok(text),
            _ => Err(CommandError::BadArg(Arc::from(key))),
        }
    }

    pub fn int(&self, key: &str) -> Result<i64, CommandError> {
        match self.0.get(key) {
            Some(AttrValue::Int(value)) => Ok(*value),
            _ => Err(CommandError::BadArg(Arc::from(key))),
        }
    }

    /// Every argument, by name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &AttrValue)> + '_ {
        self.0.iter().map(|(key, value)| (&**key, value))
    }
}

/// The nodes a transaction changed, for checking only those against the schema.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Touched {
    Nodes(BTreeSet<NodeId>),
    All,
}

impl Touched {
    fn node(&mut self, doc: &Document, id: Option<NodeId>) {
        if let (Self::Nodes(nodes), Some(id)) = (self, id) {
            nodes.insert(id);
            nodes.extend(doc.parent_of(id));
        }
    }

    fn elems(&mut self, doc: &Document, elems: &IdRangeSet) {
        for range in elems.iter() {
            let pieces = doc.char_props(range);
            let covered = pieces.iter().fold(0u64, |total, (piece, _)| total.saturating_add(piece.len()));
            for (piece, _) in &pieces {
                let first = ElemId::new(piece.actor, piece.start).ok();
                self.node(doc, first.and_then(|id| doc.container_of(id)));
            }
            if covered == range.len() {
                continue;
            }
            if range.len() > 64 {
                *self = Self::All;
                return;
            }
            for id in (range.start..range.end).filter_map(|counter| ElemId::new(range.actor, counter).ok()) {
                if doc.contains_node(id) {
                    self.node(doc, Some(id));
                } else if doc.container_of(id).is_none() && doc.range(id).is_none() {
                    *self = Self::All;
                    return;
                }
            }
        }
    }

    fn note(&mut self, before: &Document, after: &Document, op: &Op) {
        let container = |anchor: &Anchor| after.anchor_container(anchor);
        match op {
            Op::InsertText { at, .. } => self.node(after, container(at)),
            Op::InsertNode { id, .. } => self.node(after, Some(*id)),
            Op::Delete { elems, .. } | Op::Restore { elems, .. } | Op::SetPropsOn { elems, .. } => {
                self.elems(after, elems);
            }
            Op::Split { at, new_id } => {
                self.node(after, before.anchor_container(at));
                self.node(after, Some(*new_id));
            }
            Op::Merge { right, .. } => {
                self.node(after, Some(*right));
                self.node(after, Some(after.absorbed_by(*right)));
            }
            Op::Move { node, .. } => {
                self.node(before, Some(*node));
                self.node(after, Some(*node));
            }
            Op::SetProps { spans, .. } => {
                for (start, end) in spans {
                    let (first, last) = (container(start), container(end));
                    if first != last {
                        *self = Self::All;
                        return;
                    }
                    self.node(after, first);
                }
            }
            Op::SetAttr { node, .. } => self.node(after, Some(*node)),
            Op::SetKind { node, .. } => {
                // Whether a child may be where it is depends on its parent's kind.
                self.node(after, Some(*node));
                if let Some(Body::Blocks(children)) = after.node(*node).as_deref().map(Node::body) {
                    for child in children {
                        self.node(after, Some(child.node().id()));
                    }
                }
            }
            Op::InsertLine { grid, .. } | Op::SetRegion { grid, .. } | Op::Materialise { grid, .. } => {
                self.node(after, Some(*grid));
            }
            Op::Suggest { op, .. } => self.note(before, after, op),
            Op::Resolve { .. } | Op::Reopen { .. } => *self = Self::All,
            Op::PutRange { .. }
            | Op::SetRangeData { .. }
            | Op::OpenSuggestion { .. }
            | Op::Retract { .. } => {}
        }
    }
}

/// Where a change to the view came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    Local,
    Undo,
    Redo,
    /// Commits from the server, including the effect of replaying own unconfirmed work over them.
    Remote,
}

/// One change of the view, as plugin states see it.
#[derive(Clone, Copy, Debug)]
pub struct Change<'a> {
    pub before: &'a Document,
    pub after: &'a Document,
    /// The operations, when the change is exactly these applied to `before`.
    pub ops: Option<&'a [Op]>,
    pub origin: Origin,
}

/// Local state a plugin keeps beside the document. Anything shared must be in the document instead.
pub trait PluginState: Any + Send + Sync + fmt::Debug {
    /// The state after `change`; `None` keeps the current one.
    fn apply(&self, change: &Change<'_>) -> Option<Arc<dyn PluginState>>;
}

pub type CommandFn = dyn Fn(&mut Tx<'_>, &Args) -> Result<Applied, CommandError> + Send + Sync;
/// What a plugin tells the application about a document when asked: a row of records.
pub type AnswerFn = dyn Fn(&Document, &Args) -> Vec<Told> + Send + Sync;

/// One record of an answer: named values as the arguments of a command are, and, if the record is
/// about an object in the text, the node and the offset of its character — so that whoever lays the
/// document out can add where on its pages the object stands.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Told {
    pub said: Args,
    pub at: Option<(NodeId, u64)>,
    /// Use the object's position for this record. A text anchor with the same offset
    /// still belongs to the paragraph even if the object floats on another sheet.
    pub object: bool,
    /// If the record is about a whole node — a cell of a table — the node: whoever lays the document
    /// out adds the box it takes on its first page, in place of a place in the text.
    pub of: Option<NodeId>,
}

impl From<Args> for Told {
    fn from(said: Args) -> Self {
        Self { said, at: None, of: None, object: false }
    }
}
pub type FilterFn = dyn Fn(&Tx<'_>) -> Result<(), Arc<str>> + Send + Sync;
pub type NormaliseFn = dyn Fn(&mut Tx<'_>) -> Result<(), CommandError> + Send + Sync;
pub type StateInit = dyn Fn(&Document) -> Arc<dyn PluginState> + Send + Sync;

/// A transaction under construction. Every operation pushed is applied at once, so a command always reads
/// the state its earlier operations produced.
#[derive(Debug)]
pub struct Tx<'a> {
    schema: &'a Schema,
    states: &'a [Arc<dyn PluginState>],
    actor: ActorId,
    before: &'a Document,
    doc: Document,
    ops: Vec<Op>,
    counter: u64,
    selection: Option<Selection>,
    under: Option<SuggestionId>,
    touched: Touched,
    at_commit: bool,
    carried: Vec<PropChange>,
    carry: Option<Vec<PropChange>>,
    step: Option<(&'static str, bool)>,
    registry: Option<&'a crate::Registry>,
    /// The plugins kept quiet for this user: their commands are not run and they get no first
    /// chance at another's.
    quiet: &'a [crate::Name],
}

/// What a finished transaction leaves for the engine.
#[derive(Debug)]
pub struct Built {
    pub ops: Vec<Op>,
    pub doc: Document,
    pub counter: u64,
    pub selection: Option<Selection>,
    pub touched: Touched,
    /// What the caret carries from now on, if the command said.
    pub carry: Option<Vec<PropChange>>,
    /// The kind of undo step the command said its change is, and whether it goes on from the step
    /// before when that is of the same kind.
    pub step: Option<(&'static str, bool)>,
}

/// What is picked in a document, as stretches of the text nodes it reaches over, in reading order:
/// node, start, end. A caret is one stretch with nothing in it. With the plugins, what they say is
/// picked between two blocks — the cells of a table — is picked whole.
pub fn picked_spans(
    doc: &Document,
    selection: &Selection,
    registry: Option<&crate::Registry>,
) -> Vec<(NodeId, u64, u64)> {
    let ends = (doc.anchor_offset(&selection.anchor), doc.anchor_offset(&selection.head));
    let (Some(anchor), Some(head)) = ends else {
        return Vec::new();
    };
    if anchor.container == head.container {
        return vec![(head.container, anchor.offset.min(head.offset), anchor.offset.max(head.offset))];
    }
    let forwards = doc.position(&selection.anchor) <= doc.position(&selection.head);
    let (first, last) = if forwards { (anchor, head) } else { (head, anchor) };
    // Where a plugin says what is picked between the two — cells of a table — that is it, whole.
    let said = registry.and_then(|registry| registry.picked(doc, first.container, last.container));
    if let Some(picked) = said {
        let whole = |node: NodeId| (node, 0, doc.text_len(node).unwrap_or(0));
        return picked.texts.into_iter().map(whole).collect();
    }
    let mut spans = Vec::new();
    for node in
        text_nodes_around(doc, first.container).into_iter().skip_while(|node| *node != first.container)
    {
        let from = if node == first.container { first.offset } else { 0 };
        let to = if node == last.container { last.offset } else { doc.text_len(node).unwrap_or(0) };
        spans.push((node, from, to));
        if node == last.container {
            break;
        }
    }
    spans
}

/// The attribute any node may carry to say that it is there but not shown: a cell another cell lies
/// over. Nothing inside such a node is laid out, and no caret goes into it.
pub const HIDDEN: &str = "hidden";

/// Whether a node says it is not shown.
pub fn is_hidden(node: &Node) -> bool {
    static KEY: std::sync::LazyLock<AttrKey> =
        std::sync::LazyLock::new(|| crate::attr_key(&Name::new(HIDDEN)));
    node.attr(*KEY) == Some(&AttrValue::Bool(true))
}

/// Every node that holds text and is shown, in reading order.
pub fn text_nodes(doc: &Document) -> Vec<NodeId> {
    text_under(Arc::clone(doc.root()), &|_| false)
}

/// What `text_nodes` finds, each node itself and not its name: for whoever reads them all, since
/// finding a node by its name goes down from the root every time.
pub fn text_blocks(doc: &Document) -> Vec<Arc<Node>> {
    text_blocks_and(doc, &|_| false)
}

/// As [`text_nodes_and`], returning the nodes without looking them up again.
pub fn text_blocks_and(doc: &Document, also: &dyn Fn(&Node) -> bool) -> Vec<Arc<Node>> {
    blocks_under(Arc::clone(doc.root()), also)
}

/// The text nodes under a node that are shown, in reading order: what `text_nodes` finds of a
/// part of the document, for whoever has that part in hand already.
pub fn text_within(top: &Node) -> Vec<NodeId> {
    let mut found = Vec::new();
    match top.body() {
        Body::Inline(_) => found.push(top.id()),
        Body::Blocks(children) => {
            for child in children.iter().map(ed_model::Child::node) {
                found.extend(text_under(Arc::clone(child), &|_| false));
            }
        }
        Body::Grid(grid) => {
            for row in grid.rows().filter(|row| row.is_live()) {
                for col in grid.cols().filter(|col| col.is_live()) {
                    if let Some(cell) = grid.cell(row.id(), col.id()) {
                        found.extend(text_under(Arc::clone(cell), &|_| false));
                    }
                }
            }
        }
        Body::Leaf => {}
    }
    found
}

/// Every node that holds text, in reading order: those shown, and of those not shown the ones
/// `also` says — a plugin's own, which it must find though no reader sees them.
pub fn text_nodes_and(doc: &Document, also: &dyn Fn(&Node) -> bool) -> Vec<NodeId> {
    text_under(Arc::clone(doc.root()), also)
}

/// The text nodes a place in the text is among, in reading order: the document's own, or — for a
/// place in a part that is not shown in the flow, such as the blocks at the head of every page — that
/// part's. What is picked, and a caret going from block to block, stay within them.
pub fn text_nodes_around(doc: &Document, node: NodeId) -> Vec<NodeId> {
    // The part is the nearest thing above the node that says it is not shown; a node under none —
    // also one that was erased — is among the document's own text.
    let mut top = Some(node);
    while let Some(id) = top.filter(|id| !doc.node(*id).is_some_and(|found| is_hidden(&found))) {
        top = doc.parent_of(id);
    }
    let Some(top) = top else {
        return text_nodes(doc);
    };
    doc.node(top).map_or_else(Vec::new, |part| {
        let mut found = Vec::new();
        match part.body() {
            Body::Inline(_) => found.push(part.id()),
            Body::Blocks(children) => {
                for child in children.iter().map(ed_model::Child::node) {
                    found.extend(text_under(Arc::clone(child), &|_| false));
                }
            }
            Body::Leaf | Body::Grid(_) => {}
        }
        found
    })
}

/// The text nodes under a node that are shown, in reading order.
fn text_under(top: Arc<Node>, also: &dyn Fn(&Node) -> bool) -> Vec<NodeId> {
    blocks_under(top, also).iter().map(|node| node.id()).collect()
}

fn blocks_under(top: Arc<Node>, also: &dyn Fn(&Node) -> bool) -> Vec<Arc<Node>> {
    let mut found = Vec::new();
    let mut waiting: Vec<Arc<Node>> = vec![top];
    while let Some(node) = waiting.pop() {
        if !node.is_live() || (is_hidden(&node) && !also(&node)) {
            continue;
        }
        let before = waiting.len();
        match node.body() {
            Body::Leaf => {}
            Body::Inline(_) => {
                found.push(node);
                continue;
            }
            Body::Blocks(children) => waiting.extend(children.iter().map(|child| Arc::clone(child.node()))),
            Body::Grid(grid) => {
                for row in grid.rows().filter(|row| row.is_live()) {
                    for col in grid.cols().filter(|col| col.is_live()) {
                        waiting.extend(grid.cell(row.id(), col.id()).map(Arc::clone));
                    }
                }
            }
        }
        // Taken from the end: the first child must be the last one added.
        if let Some(added) = waiting.get_mut(before..) {
            added.reverse();
        }
    }
    found
}

fn wraps(op: &Op) -> bool {
    !matches!(
        op,
        Op::Materialise { .. }
            | Op::PutRange { .. }
            | Op::SetRangeData { .. }
            | Op::OpenSuggestion { .. }
            | Op::Suggest { .. }
            | Op::Resolve { .. }
            | Op::Reopen { .. }
            | Op::Retract { .. }
    )
}

impl<'a> Tx<'a> {
    /// `counter` is the first id counter `actor` has not used. With `under`, edits become parts of that
    /// suggestion.
    pub fn new(
        schema: &'a Schema,
        states: &'a [Arc<dyn PluginState>],
        actor: ActorId,
        before: &'a Document,
        counter: u64,
        selection: Option<Selection>,
        under: Option<SuggestionId>,
    ) -> Self {
        let touched = Touched::Nodes(BTreeSet::new());
        Self {
            schema,
            states,
            actor,
            before,
            doc: before.clone(),
            ops: Vec::new(),
            counter,
            selection,
            under,
            touched,
            at_commit: false,
            carried: Vec::new(),
            carry: None,
            step: None,
            registry: None,
            quiet: &[],
        }
    }

    /// With the plugins' say in what is picked between two blocks.
    #[must_use]
    pub fn within(mut self, registry: &'a crate::Registry) -> Self {
        self.registry = Some(registry);
        self
    }

    /// The look the text of a block starts from, before what its stretches say: what its kind
    /// and its own settings give it. Nothing where the plugins have no say here, or the node is
    /// no block of text.
    pub fn starts_as(&self, node: NodeId) -> Option<ed_inline::TextStyle> {
        let registry = self.registry?;
        let node = self.doc().node(node)?;
        let (text, _) = registry.said().texts.get(&node.kind())?;
        Some(registry.styles().node_text(&node, text))
    }

    /// For the server: a transaction that starts after `ops` took `before` to `after`, so that normalisers
    /// can repair what the commit left. `ops()` then lists the repairs only.
    pub fn at_commit(
        schema: &'a Schema,
        actor: ActorId,
        before: &'a Document,
        after: &Document,
        ops: &[Op],
        counter: u64,
    ) -> Self {
        let mut tx = Self::new(schema, &[], actor, before, counter, None, None);
        for op in ops {
            tx.touched.note(before, after, op);
        }
        tx.doc = after.clone();
        tx.at_commit = true;
        tx
    }

    /// True on the server, where only what concurrent edits can break should be put right.
    pub fn is_commit(&self) -> bool {
        self.at_commit
    }

    pub fn finish(self) -> Built {
        Built {
            ops: self.ops,
            doc: self.doc,
            counter: self.counter,
            selection: self.selection,
            touched: self.touched,
            carry: self.carry,
            step: self.step,
        }
    }

    /// Say that this change is a step of a kind that the next change of the same kind may be undone
    /// together with: one letter typed after another. With `on`, it is itself undone together with the
    /// step before it, if that was of this kind and nothing has come between. The engine decides.
    pub fn step(&mut self, kind: &'static str, on: bool) {
        self.step = Some((kind, on));
    }

    /// Start with what the caret carries: changes to the look of the next text typed, made while
    /// nothing was picked.
    #[must_use]
    pub fn carrying(mut self, carried: &[PropChange]) -> Self {
        self.carried = carried.to_vec();
        self
    }

    /// Keep these plugins quiet: an editor that offers less than the document can hold — one for a
    /// message, for a note — still shows everything, and makes only what it offers.
    #[must_use]
    pub fn hushed(mut self, quiet: &'a [crate::Name]) -> Self {
        self.quiet = quiet;
        self
    }

    /// Whether a plugin is kept quiet here.
    pub fn hushes(&self, plugin: &crate::Name) -> bool {
        self.quiet.contains(plugin)
    }

    /// What the caret carried when the command began.
    pub fn carried(&self) -> &[PropChange] {
        &self.carried
    }

    /// Say what the caret carries after this command. A command that changes the document or what is
    /// picked without saying leaves the caret carrying nothing.
    pub fn carry(&mut self, changes: Vec<PropChange>) {
        self.carry = Some(changes);
    }

    /// With nothing picked: the caret's text node and offset, and the properties text typed there
    /// would get, what the caret carries included.
    pub fn typing(&self) -> Option<(NodeId, u64, Props)> {
        let (node, from, to) = self.span()?;
        let props = (from == to).then(|| self.doc.inherited_at(node, from))??;
        Some((node, from, props.with(&self.carried)))
    }

    pub fn schema(&self) -> &Schema {
        self.schema
    }

    /// The state before the transaction.
    pub fn before(&self) -> &Document {
        self.before
    }

    /// The state after the operations pushed so far.
    pub fn doc(&self) -> &Document {
        &self.doc
    }

    pub fn ops(&self) -> &[Op] {
        &self.ops
    }

    pub fn touched(&self) -> &Touched {
        &self.touched
    }

    pub fn actor(&self) -> ActorId {
        self.actor
    }

    /// The suggestion this transaction is part of, if the user is in suggestion mode.
    pub fn under(&self) -> Option<SuggestionId> {
        self.under
    }

    /// Another plugin's local state, by type.
    pub fn state<S: PluginState>(&self) -> Option<&S> {
        self.states.iter().find_map(|state| {
            let any: &dyn Any = &**state;
            any.downcast_ref::<S>()
        })
    }

    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    pub fn select(&mut self, selection: Option<Selection>) {
        self.selection = selection;
    }

    /// The caret or the moving end of the selection: its text node and UTF-16 offset.
    pub fn head(&self) -> Option<(NodeId, u64)> {
        let at = self.doc.anchor_offset(&self.selection?.head)?;
        Some((at.container, at.offset))
    }

    /// The selection as one stretch of one text node: node, start, end. `None` if it spans several.
    pub fn span(&self) -> Option<(NodeId, u64, u64)> {
        let selection = self.selection?;
        let (anchor, head) =
            (self.doc.anchor_offset(&selection.anchor)?, self.doc.anchor_offset(&selection.head)?);
        (anchor.container == head.container)
            .then(|| (head.container, anchor.offset.min(head.offset), anchor.offset.max(head.offset)))
    }

    /// What is picked, as stretches of the text nodes it reaches over, in reading order: node, start,
    /// end. A caret is one stretch with nothing in it. Empty when nothing is selected.
    pub fn spans(&self) -> Vec<(NodeId, u64, u64)> {
        self.selection.map_or_else(Vec::new, |selection| picked_spans(&self.doc, &selection, self.registry))
    }

    /// Run another command inside this one, as if it were part of it: what a command that puts in
    /// a table, or erases what is picked, does through the plugins that know how. A transaction
    /// that was not told its plugins knows no commands.
    pub fn run(&mut self, name: &str, args: &Args) -> Result<Applied, CommandError> {
        let name = crate::Name::new(name);
        let owner = self.registry.and_then(|registry| registry.owner_of(&name));
        if owner.is_some_and(|owner| self.hushes(owner)) {
            return Err(CommandError::Unknown(name));
        }
        let found = self.registry.and_then(|registry| registry.command(&name));
        let run = found.ok_or_else(|| CommandError::Unknown(name.clone()))?;
        run(self, args)
    }

    /// The blocks of text a command on blocks is about: the caret's, or every one that what is picked
    /// reaches into. A block the picked text only touches the start of is not one of them.
    pub fn blocks(&self) -> Vec<NodeId> {
        let mut spans = self.spans();
        if spans.len() > 1 && spans.last().is_some_and(|(_, _, to)| *to == 0) {
            spans.pop();
        }
        spans.into_iter().map(|(node, ..)| node).collect()
    }

    /// Put the caret at a UTF-16 offset of a text node, attached to the character before it.
    pub fn place_caret(&mut self, container: NodeId, offset: u64) -> Result<(), CommandError> {
        let at = self.doc.anchor_at(container, offset, Side::After).ok_or(Fail::Invalid)?;
        self.selection = Some(Selection::caret(at));
        Ok(())
    }

    /// `n` consecutive new ids; the first is returned.
    pub fn fresh(&mut self, n: u64) -> Result<ElemId, CommandError> {
        let first = ElemId::new(self.actor, self.counter).map_err(|_| CommandError::OutOfIds)?;
        let last = n.checked_sub(1).ok_or(CommandError::OutOfIds)?;
        first.offset(last).map_err(|_| CommandError::OutOfIds)?;
        self.counter = self.counter.checked_add(n).ok_or(CommandError::OutOfIds)?;
        Ok(first)
    }

    /// Apply one operation and add it to the transaction. One with no effect is left out.
    pub fn push(&mut self, op: Op) -> Result<Outcome, CommandError> {
        let op = match self.under {
            Some(id) if wraps(&op) => Op::Suggest { id, op: Box::new(op) },
            _ => op,
        };
        let (next, outcome) = self.doc.apply(&op)?;
        if outcome == Outcome::Applied {
            self.touched.note(&self.doc, &next, &op);
            self.doc = next;
            self.ops.push(op);
        }
        Ok(outcome)
    }

    /// Insert text at a UTF-16 offset of a text node. Returns the id of its first character.
    pub fn insert_text(
        &mut self,
        container: NodeId,
        offset: u64,
        text: &str,
        props: TextProps,
    ) -> Result<ElemId, CommandError> {
        let at = self.doc.anchor_at(container, offset, Side::After).ok_or(Fail::Invalid)?;
        let chars = u64::try_from(text.chars().count()).map_err(|_| CommandError::OutOfIds)?;
        let id0 = self.fresh(chars)?;
        self.push(Op::InsertText { id0, at, text: Arc::from(text), props })?;
        Ok(id0)
    }

    /// Delete the visible text between two UTF-16 offsets of a text node.
    pub fn delete_text(&mut self, container: NodeId, from: u64, to: u64) -> Result<Outcome, CommandError> {
        let elems = self.doc.ids_between(container, from, to).ok_or(Fail::Invalid)?;
        if elems.is_empty() {
            return Ok(Outcome::NoOp);
        }
        let op = self.fresh(1)?;
        self.push(Op::Delete { op, elems })
    }

    /// Change properties of the visible text between two UTF-16 offsets of a text node.
    pub fn set_props(
        &mut self,
        container: NodeId,
        from: u64,
        to: u64,
        changes: Vec<PropChange>,
    ) -> Result<Outcome, CommandError> {
        let elems = self.doc.ids_between(container, from, to).ok_or(Fail::Invalid)?;
        if elems.is_empty() {
            return Ok(Outcome::NoOp);
        }
        self.push(Op::SetPropsOn { elems, changes })
    }

    /// Move one inline object to the caret in this transaction. Carry the stored properties,
    /// including those another plugin owns. No clipboard conversion or intermediate deletion.
    pub fn move_object(
        &mut self,
        source: NodeId,
        from: u64,
        to: u64,
        changes: Vec<PropChange>,
    ) -> Result<Applied, CommandError> {
        let Some((target, mut at)) = self.head() else {
            return Ok(Applied::NotApplicable);
        };
        if to.checked_sub(from) != Some(1) {
            return Ok(Applied::NotApplicable);
        }
        if target == source && (from..=to).contains(&at) {
            self.set_props(source, from, to, changes)?;
            self.place_caret(source, to)?;
            return Ok(Applied::Yes);
        }
        let props = self
            .doc
            .ids_between(source, from, to)
            .and_then(|ids| {
                ids.iter()
                    .find_map(|range| self.doc.char_props(range).into_iter().next().map(|(_, props)| props))
            })
            .ok_or(Fail::Invalid)?;
        self.delete_text(source, from, to)?;
        if target == source && at > from {
            at = at.saturating_sub(1);
        }
        self.insert_text(target, at, "\u{fffc}", TextProps::Set(props.with(&changes)))?;
        self.place_caret(target, at.saturating_add(1))?;
        Ok(Applied::Yes)
    }

    /// Split a text node at a UTF-16 offset. Returns the new node, which holds the text after the offset.
    pub fn split(&mut self, container: NodeId, offset: u64) -> Result<NodeId, CommandError> {
        let at = self.doc.anchor_at(container, offset, Side::Before).ok_or(Fail::Invalid)?;
        let new_id = self.fresh(1)?;
        self.push(Op::Split { at, new_id })?;
        Ok(new_id)
    }

    /// Join a text node into the one before it.
    pub fn join(&mut self, right: NodeId) -> Result<Outcome, CommandError> {
        let op = self.fresh(1)?;
        self.push(Op::Merge { op, right })
    }

    /// Insert an empty node of a registered kind. Returns its id.
    pub fn insert_node(&mut self, kind: KindId, pos: NodePos) -> Result<NodeId, CommandError> {
        let shape = self.schema.shape(kind).ok_or(Fail::Invalid)?;
        let id = self.fresh(1)?;
        self.push(Op::InsertNode { id, kind, shape, pos })?;
        Ok(id)
    }

    /// Delete a node together with every node and character inside it, so that nothing of it comes back
    /// when someone else splits or moves a part of it at the same time.
    pub fn delete_node(&mut self, id: NodeId) -> Result<Outcome, CommandError> {
        let elems = self.doc.with_everything_inside(id).ok_or(Fail::Dependency)?;
        if elems.is_empty() {
            return Ok(Outcome::NoOp);
        }
        let op = self.fresh(1)?;
        self.push(Op::Delete { op, elems })
    }

    pub fn set_attr(
        &mut self,
        node: NodeId,
        key: AttrKey,
        value: Option<AttrValue>,
    ) -> Result<Outcome, CommandError> {
        let op = self.fresh(1)?;
        self.push(Op::SetAttr { op, node, key, value })
    }

    pub fn set_kind(&mut self, node: NodeId, kind: KindId) -> Result<Outcome, CommandError> {
        let op = self.fresh(1)?;
        self.push(Op::SetKind { op, node, kind })
    }
}
