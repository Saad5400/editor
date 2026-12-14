//! One user's editor: a session plus the plugins' commands, hooks and local states.

use std::sync::Arc;

use ed_api::{
    Applied, Args, Built, Change, CommandError, Name, Origin, PluginState, Problem, Registry, Selection,
    Touched, Tx,
};
use ed_model::{
    Anchor, AttrValue, Commit, Document, Node, NodeId, Op, PropChange, Side, Status, SuggestionId, Txn,
};

use crate::replica::{Received, Replica, ReplicaError};
use crate::session::Session;

/// What running a command did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ran {
    /// The command has nothing to do in this state.
    NotApplicable,
    /// Only the selection changed.
    Selected,
    /// The document changed; this is the transaction to send.
    Sent(Txn),
}

#[derive(Debug)]
pub struct Editor {
    registry: Arc<Registry>,
    session: Session,
    selection: Option<Selection>,
    /// Changes to the look of the next text typed, made while nothing was picked.
    carried: Vec<PropChange>,
    suggesting: Option<SuggestionId>,
    /// The kind of the last undo step, while a change of the same kind may still go on from it.
    step: Option<&'static str>,
    states: Vec<Arc<dyn PluginState>>,
    /// The plugins kept quiet for this user.
    quiet: Vec<Name>,
}

fn problems(registry: &Registry, doc: &Document, touched: &Touched) -> Vec<Problem> {
    match touched {
        Touched::All => registry.schema().problems(doc),
        Touched::Nodes(nodes) => registry.schema().problems_in(doc, nodes.iter().copied()),
    }
}

impl Editor {
    /// `first_counter` is the first id counter this actor has not used.
    pub fn new(registry: Arc<Registry>, replica: Replica, first_counter: u64) -> Self {
        let states = registry.states().map(|(_, init)| init(replica.view())).collect();
        let session = Session::new(replica, first_counter);
        Self {
            registry,
            session,
            selection: None,
            carried: Vec::new(),
            suggesting: None,
            step: None,
            states,
            quiet: Vec::new(),
        }
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// From now on the user may do what this allows.
    pub fn set_policy(&mut self, policy: Arc<dyn ed_model::Policy>) {
        self.session.replica_mut().set_policy(policy);
    }

    /// What the user sees.
    pub fn view(&self) -> &Document {
        self.session.replica().view()
    }

    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    /// Moving the caret lets go of what it carried.
    pub fn select(&mut self, selection: Option<Selection>) {
        if selection != self.selection {
            self.carried.clear();
            self.step = None;
        }
        self.selection = selection;
    }

    /// From now on a change starts an undo step of its own, whatever came before: the user paused.
    pub fn break_step(&mut self) {
        self.step = None;
    }

    /// What the caret carries: changes to the look of the next text typed.
    pub fn carried(&self) -> &[PropChange] {
        &self.carried
    }

    /// A plugin's local state, by type.
    pub fn state<S: PluginState>(&self) -> Option<&S> {
        self.states.iter().find_map(|state| {
            let any: &dyn core::any::Any = &**state;
            any.downcast_ref::<S>()
        })
    }

    /// The suggestion that edits go into, while it is open.
    pub fn suggesting(&self) -> Option<SuggestionId> {
        let open = |id: &SuggestionId| self.view().suggestion(*id).is_some_and(|s| s.status == Status::Open);
        self.suggesting.filter(open)
    }

    /// From now on commands suggest instead of editing. Returns the transaction that opens the suggestion.
    pub fn start_suggesting(&mut self, data: Option<AttrValue>) -> Option<Txn> {
        let before = self.view().clone();
        let (id, txn) = self.session.open_suggestion(data)?;
        self.suggesting = Some(id);
        self.changed(&before, Some(&txn.ops), Origin::Local);
        Some(txn)
    }

    pub fn stop_suggesting(&mut self) {
        self.suggesting = None;
    }

    /// Run a command up to the point of applying it: the command, the normalisers, the schema, the filters.
    fn build(&self, name: &Name, args: &Args) -> Result<Option<Built>, CommandError> {
        let run = self.registry.command(name).ok_or_else(|| CommandError::Unknown(name.clone()))?;
        if self.registry.owner_of(name).is_some_and(|owner| self.quiet.contains(owner)) {
            return Err(CommandError::Unknown(name.clone()));
        }
        let view = self.view();
        let actor = self.session.replica().actor();
        let schema = self.registry.schema();
        let mut tx = Tx::new(
            schema,
            &self.states,
            actor,
            view,
            self.session.counter(),
            self.selection,
            self.suggesting(),
        )
        .carrying(&self.carried)
        .within(&self.registry)
        .hushed(&self.quiet);
        if run(&mut tx, args)? == Applied::NotApplicable {
            return Ok(None);
        }
        if !self.registry.normalise(&mut tx)? {
            return Err(CommandError::Unsettled);
        }
        // A problem someone else's concurrent edit left behind does not block this user's work.
        let already = problems(&self.registry, view, tx.touched());
        let new = problems(&self.registry, tx.doc(), tx.touched())
            .into_iter()
            .find(|new| !already.iter().any(|old| new.excused_by(old)));
        if let Some(problem) = new {
            return Err(CommandError::Schema(problem));
        }
        for (owner, filter) in self.registry.filters() {
            filter(&tx).map_err(|reason| CommandError::Rejected { by: owner.clone(), reason })?;
        }
        Ok(Some(tx.finish()))
    }

    /// How many steps there are to take back; see `Session::steps`.
    pub fn steps(&self) -> usize {
        self.session.steps()
    }

    /// Make one step of the steps done since a mark; see `Session::join_since`. What is typed next
    /// starts a step of its own.
    pub fn join_since(&mut self, mark: usize) {
        self.session.join_since(mark);
        self.step = None;
    }

    /// Keep plugins quiet from now on, by their names: their commands are unknown here and they
    /// change nothing as others' commands run — nothing typed makes a table where tables are quiet.
    /// What the document holds of theirs is shown as ever.
    pub fn keep_quiet(&mut self, plugins: Vec<Name>) {
        self.quiet = plugins;
    }

    /// Whether `run` would do something now. Changes nothing.
    pub fn can(&self, name: &Name, args: &Args) -> bool {
        match self.build(name, args) {
            Ok(Some(built)) => {
                let carries = built.carry.as_ref().is_some_and(|carry| *carry != self.carried);
                let does = !built.ops.is_empty() || built.selection != self.selection || carries;
                does && self.session.replica().would_accept(&built.ops).is_ok()
            }
            _ => false,
        }
    }

    /// Run a command as one undo step.
    pub fn run(&mut self, name: &Name, args: &Args) -> Result<Ran, CommandError> {
        let Some(built) = self.build(name, args)? else {
            return Ok(Ran::NotApplicable);
        };
        if built.ops.is_empty() {
            // A command that did nothing and said nothing leaves what the caret carries alone.
            let picked = built.selection != self.selection;
            let carry = built.carry.unwrap_or_else(|| if picked { Vec::new() } else { self.carried.clone() });
            let moved = picked || carry != self.carried;
            if picked {
                self.step = None;
            }
            self.selection = built.selection;
            self.carried = carry;
            return Ok(if moved { Ran::Selected } else { Ran::NotApplicable });
        }
        let before = self.view().clone();
        // One letter after another is one step: a change goes on from the step before it when both
        // are of one kind and nothing came between.
        let (kind, on) = built.step.map_or((None, false), |(kind, on)| (Some(kind), on));
        let made = if on && kind == self.step {
            self.session.edit_on(built.ops)
        } else {
            self.session.edit(built.ops)
        };
        let txn = made.map_err(|(fail, _)| CommandError::Fail(fail))?;
        self.step = kind;
        self.session.advance_to(built.counter);
        self.selection = built.selection;
        self.carried = built.carry.unwrap_or_default();
        self.changed(&before, Some(&txn.ops), Origin::Local);
        Ok(Ran::Sent(txn))
    }

    /// Accept or reject a suggestion, as one undo step. `None` if it is not open.
    pub fn resolve(&mut self, id: SuggestionId, accept: bool) -> Option<Txn> {
        let before = self.view().clone();
        let txn = self.session.resolve(id, accept)?;
        self.changed(&before, Some(&txn.ops), Origin::Local);
        Some(txn)
    }

    /// Go back to an earlier version, as one undo step; see `Session::restore`.
    pub fn restore(
        &mut self,
        old: &Document,
        within: Option<&dyn Fn(&Node) -> bool>,
    ) -> Result<Option<Txn>, String> {
        let before = self.view().clone();
        let Some(txn) = self.session.restore(old, within)? else { return Ok(None) };
        self.changed(&before, Some(&txn.ops), Origin::Local);
        Ok(Some(txn))
    }

    pub fn undo(&mut self) -> Option<Txn> {
        let before = self.view().clone();
        let txn = self.session.undo()?;
        self.carried.clear();
        self.step = None;
        self.changed(&before, Some(&txn.ops), Origin::Undo);
        self.go_to_change(&txn.ops);
        Some(txn)
    }

    pub fn redo(&mut self) -> Option<Txn> {
        let before = self.view().clone();
        let txn = self.session.redo()?;
        self.carried.clear();
        self.step = None;
        self.changed(&before, Some(&txn.ops), Origin::Redo);
        self.go_to_change(&txn.ops);
        Some(txn)
    }

    /// After a step was taken back or made again the caret stands where the text changed, so
    /// that the user sees what the step did: after what came back, or where what went stood.
    fn go_to_change(&mut self, ops: &[Op]) {
        let elem = |actor, counter| ed_base::ElemId::new(actor, counter).ok();
        let first = |elems: &ed_base::IdRangeSet| {
            elems.iter().next().and_then(|range| elem(range.actor, range.start))
        };
        let last = |elems: &ed_base::IdRangeSet| {
            elems.iter().last().and_then(|range| elem(range.actor, range.end.saturating_sub(1)))
        };
        let doc = self.view();
        let shown = |anchor: &Anchor| {
            doc.anchor_offset(anchor)
                .is_some_and(|at| doc.node(at.container).is_some_and(|node| node.is_live()))
        };
        let place = ops.iter().rev().find_map(|op| {
            let anchor = match op {
                Op::InsertText { id0, text, .. } => {
                    // Every sign of the text has a name of its own, whatever it takes to write.
                    let more = u64::try_from(text.chars().count()).unwrap_or(1).saturating_sub(1);
                    elem(id0.actor(), id0.counter().saturating_add(more))
                        .map(|id| Anchor::Elem(id, Side::After))
                }
                Op::Restore { elems, .. } => last(elems).map(|id| Anchor::Elem(id, Side::After)),
                Op::Delete { elems, .. } => first(elems).map(|id| Anchor::Elem(id, Side::Before)),
                Op::Split { at, .. } => Some(*at),
                Op::SetProps { spans, .. } => spans.last().map(|(_, to)| *to),
                Op::SetPropsOn { elems, .. } => last(elems).map(|id| Anchor::Elem(id, Side::After)),
                _ => None,
            };
            anchor.filter(shown)
        });
        // A step that only changed how text looks picks that text again, as it was picked when
        // the look was given; any other leaves the caret where the text changed.
        let looked = ops.iter().rev().find_map(|op| match op {
            Op::SetProps { spans, .. } => {
                spans.first().zip(spans.last()).map(|(first, last)| (first.0, last.1))
            }
            Op::SetPropsOn { elems, .. } => first(elems)
                .zip(last(elems))
                .map(|(from, to)| (Anchor::Elem(from, Side::Before), Anchor::Elem(to, Side::After))),
            _ => None,
        });
        let only_looks = ops.iter().all(|op| matches!(op, Op::SetProps { .. } | Op::SetPropsOn { .. }));
        match (looked.filter(|(from, to)| only_looks && shown(from) && shown(to)), place) {
            (Some((anchor, head)), _) => self.selection = Some(Selection { anchor, head }),
            (None, Some(at)) => self.selection = Some(Selection::caret(at)),
            (None, None) => {}
        }
    }

    /// Take commits from the server.
    pub fn receive(&mut self, commits: &[Commit]) -> Result<Received, ReplicaError> {
        let before = self.view().clone();
        let received = self.session.replica_mut().receive(commits)?;
        if received == Received::Changed {
            self.changed(&before, None, Origin::Remote);
        }
        Ok(received)
    }

    /// Start again from a snapshot; see `Replica::reset`.
    pub fn reset(&mut self, confirmed: Document, seq: u64, acked: u64) -> Vec<Txn> {
        let before = self.view().clone();
        let dropped = self.session.replica_mut().reset(confirmed, seq, acked);
        self.changed(&before, None, Origin::Remote);
        dropped
    }

    fn changed(&mut self, before: &Document, ops: Option<&[Op]>, origin: Origin) {
        let after = self.session.replica().view().clone();
        let change = Change { before, after: &after, ops, origin };
        for state in &mut self.states {
            if let Some(next) = state.apply(&change) {
                *state = next;
            }
        }
        // A selection end whose character was purged has nowhere to be.
        let gone = |selection: &Selection| {
            after.position(&selection.anchor).is_none() || after.position(&selection.head).is_none()
        };
        if self.selection.as_ref().is_some_and(gone) {
            self.selection = None;
        }
        // One whose block was taken away — by this user or another — goes to the text nearest it.
        let lost =
            |anchor: &Anchor| after.anchor_offset(anchor).is_none_or(|at| !after.is_shown(at.container));
        if let Some(selection) = self.selection.filter(|found| lost(&found.anchor) || lost(&found.head)) {
            self.selection = nearest(&after, &selection);
        }
    }
}

/// A caret in the shown text nearest a selection whose own block is not shown any more: at the start
/// of the first block after it, or at the end of the last one where none comes after.
fn nearest(doc: &Document, selection: &Selection) -> Option<Selection> {
    let was = doc.position(&selection.head)?;
    let start = |node: &NodeId| doc.anchor_at(*node, 0, Side::After);
    let nodes = ed_api::text_nodes(doc);
    let before = nodes.partition_point(|node| {
        start(node).and_then(|anchor| doc.position(&anchor)).is_some_and(|place| place < was)
    });
    let found = if let Some(node) = nodes.get(before) {
        start(node)
    } else {
        let last = nodes.last()?;
        doc.anchor_at(*last, doc.text_len(*last)?, Side::After)
    };
    found.map(Selection::caret)
}
