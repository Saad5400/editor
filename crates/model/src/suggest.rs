//! Suggestions: edits made under a suggestion are in the document and recorded on it; deletions and joins
//! are only proposed. Accepting carries out what was proposed; rejecting takes back what was done.

use ed_base::{ActorId, ElemId, IdRange, IdRangeSet};

use crate::doc::Document;
use crate::history::{Did, invert};
use crate::op::{Op, PropEdit, overlap};
use crate::types::{AttrValue, Fail, LineId, NodeId, OpId, Outcome, RegionId};

pub type SuggestionId = ElemId;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Open,
    /// `op` resolved it, in commit `seq`.
    Accepted {
        op: OpId,
        seq: u64,
    },
    Rejected {
        op: OpId,
        seq: u64,
    },
}

/// Something a suggestion proposes and that is not done until it is accepted.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Proposed {
    Delete(IdRangeSet),
    /// Merge this block into the live block before it.
    Join(NodeId),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Suggestion {
    pub status: Status,
    /// Who made it and why; the model does not read it.
    pub data: Option<AttrValue>,
    /// What was done under it, oldest first. Rejecting takes these back.
    pub done: Vec<Did>,
    /// What it proposes. Accepting carries these out.
    pub proposed: Vec<Proposed>,
    /// What resolving it did. Reopening takes these back.
    pub resolved: Vec<Did>,
}

impl Suggestion {
    /// Every element it created.
    pub fn inserted(&self) -> IdRangeSet {
        let mut all = IdRangeSet::new();
        for did in &self.done {
            if let Did::Visibility { op: None, elems, deleted: false } = did {
                elems.iter().for_each(|range| all.insert(range));
            }
        }
        all
    }

    /// True if `block` was split off under this suggestion.
    pub fn split_off(&self, block: NodeId) -> bool {
        self.done.iter().any(|did| matches!(did, Did::Split { new_id, .. } if *new_id == block))
    }

    /// The ids of `elems` this suggestion created, and the rest.
    pub fn own_and_other(&self, elems: &IdRangeSet) -> (IdRangeSet, IdRangeSet) {
        let mut others = elems.clone();
        self.inserted().iter().for_each(|range| others.remove(range));
        let mut own = elems.clone();
        others.iter().for_each(|range| own.remove(range));
        (own, others)
    }

    fn note(&mut self, did: Did) {
        if let (Did::Visibility { op: None, elems: more, deleted: false }, Some(last)) =
            (&did, self.done.last_mut())
            && let Did::Visibility { op: None, elems, deleted: false } = last
        {
            more.iter().for_each(|range| elems.insert(range));
            return;
        }
        self.done.push(did);
    }

    fn propose(&mut self, proposed: Proposed) {
        if let Proposed::Delete(more) = &proposed {
            for existing in &mut self.proposed {
                if let Proposed::Delete(elems) = existing {
                    more.iter().for_each(|range| elems.insert(range));
                    return;
                }
            }
        }
        self.proposed.push(proposed);
    }
}

impl Document {
    pub fn suggestion(&self, id: SuggestionId) -> Option<&Suggestion> {
        self.suggestions.get(&id)
    }

    /// Every suggestion, closed ones included, in id order.
    pub fn suggestions(&self) -> impl Iterator<Item = (SuggestionId, &Suggestion)> {
        self.suggestions.iter().map(|(id, suggestion)| (*id, suggestion))
    }

    /// The suggestions `actor` opened, in id order.
    pub fn suggestions_of(&self, actor: ActorId) -> impl Iterator<Item = (SuggestionId, &Suggestion)> {
        let found = ElemId::new(actor, 0).ok().map(|first| self.suggestions.iter_from(&first));
        found
            .into_iter()
            .flatten()
            .take_while(move |(id, _)| id.actor() == actor)
            .map(|(id, found)| (*id, found))
    }

    /// The ids of `elems` that name something in the document.
    pub(crate) fn present(&self, elems: &IdRangeSet) -> IdRangeSet {
        let mut found = IdRangeSet::new();
        for range in elems.iter() {
            for (first, loc) in self.runs_in(range.actor, range.start, range.end) {
                let (low, high) = overlap(first, loc.len, range.start, range.end);
                found.insert(IdRange {
                    actor: range.actor,
                    start: first.saturating_add(low),
                    end: first.saturating_add(high),
                });
            }
            let within = |id: &ElemId| id.actor() == range.actor && id.counter() < range.end;
            let Ok(from) = ElemId::new(range.actor, range.start) else {
                continue;
            };
            let lines: Vec<LineId> =
                self.lines.iter_from(&from).map(|(id, _)| *id).take_while(within).collect();
            let regions: Vec<RegionId> =
                self.regions.iter_from(&from).map(|(id, _)| *id).take_while(within).collect();
            let others = self
                .nodes_in(range.actor, range.start, range.end)
                .into_iter()
                .chain(self.ranges_in(range.actor, range.start, range.end))
                .chain(lines)
                .chain(regions);
            others.for_each(|id| found.insert_id(id));
        }
        found
    }

    fn store(&mut self, id: SuggestionId, suggestion: Suggestion) {
        self.suggestions = self.suggestions.insert(id, suggestion);
    }

    pub(crate) fn open_suggestion(
        &mut self,
        id: SuggestionId,
        data: Option<AttrValue>,
    ) -> Result<Outcome, Fail> {
        if self.suggestions.contains_key(&id) {
            return Ok(Outcome::NoOp);
        }
        let taken = self.nodes.contains_key(&id)
            || self.locate_char(id).is_some()
            || self.ranges.contains_key(&id)
            || self.lines.contains_key(&id)
            || self.regions.contains_key(&id);
        if taken || id.actor().is_derived() {
            return Err(Fail::Invalid);
        }
        let blank =
            Suggestion { status: Status::Open, data, done: vec![], proposed: vec![], resolved: vec![] };
        self.store(id, blank);
        Ok(Outcome::Applied)
    }

    /// Carry out one proposal as `op`, recording what was done. A proposal that no longer applies is skipped.
    fn carry_out(&mut self, op: OpId, proposed: &Proposed, resolved: &mut Vec<Did>) {
        match proposed {
            Proposed::Delete(elems) => {
                let elems = self.present(elems);
                let mut trial = self.clone();
                if !elems.is_empty() && trial.set_deleted(op, &elems, true).is_ok() {
                    *self = trial;
                    resolved.push(Did::Visibility { op: Some(op), elems, deleted: true });
                }
            }
            Proposed::Join(right) => {
                let mut trial = self.clone();
                if let Ok(Outcome::Applied) = trial.merge(op, *right) {
                    *self = trial;
                    resolved.push(Did::Merge { right: *right });
                }
            }
        }
    }

    /// Take back one thing that was done, recording what that did. Skipped if it no longer applies. Every
    /// deletion and register write this makes carries `op`, the operation that closed or reopened the
    /// suggestion.
    fn take_back(&mut self, did: &Did, op: OpId, resolved: &mut Vec<Did>) {
        let mut fresh = || Some(op);
        if let Some((_, next, inverse)) = invert(did, self, &mut fresh) {
            *self = next;
            resolved.push(inverse);
        } else if let Did::Split { new_id, from } = did
            && let Some((next, inverse)) = crate::history::drop_split_off(self, *new_id, *from, op)
        {
            *self = next;
            resolved.push(inverse);
        }
    }

    /// Record `did` as done under a suggestion; if the suggestion was rejected meanwhile, take it back.
    fn keep(&mut self, next: &mut Suggestion, did: Did) {
        if let Status::Rejected { op, .. } = next.status {
            self.take_back(&did, op, &mut next.resolved);
        }
        next.note(did);
    }

    /// Record `proposed` under a suggestion; if the suggestion was accepted meanwhile, carry it out.
    fn put_forward(&mut self, next: &mut Suggestion, proposed: Proposed) {
        if let Status::Accepted { op, .. } = next.status {
            self.carry_out(op, &proposed, &mut next.resolved);
        }
        next.propose(proposed);
    }

    /// Apply `inner` as part of suggestion `id`. Deleting other people's content, or joining blocks the
    /// suggestion did not itself split, is only proposed. Everything else is done and recorded, including
    /// deleting, restoring and rejoining what the suggestion created. If the suggestion is already closed,
    /// the new part is resolved the same way at once, so nobody's work depends on who reached the server
    /// first.
    pub(crate) fn suggest(
        &mut self,
        id: SuggestionId,
        inner: &Op,
        edits: &mut Vec<PropEdit>,
    ) -> Result<Outcome, Fail> {
        let mut next = self.suggestions.get(&id).ok_or(Fail::Dependency)?.clone();
        let before = next.clone();
        // Proposing again what is already proposed changes nothing.
        let mut real = true;
        match inner {
            Op::Delete { op, elems } => {
                if self.present(elems) != *elems {
                    return Err(Fail::Dependency);
                }
                // What could never be deleted cannot be proposed for deletion either.
                let fixed = |node: &NodeId| {
                    *node == self.root.id || self.nodes.get(node).is_some_and(|loc| loc.cell.is_some())
                };
                if elems
                    .iter()
                    .any(|range| self.nodes_in(range.actor, range.start, range.end).iter().any(fixed))
                {
                    return Err(Fail::Invalid);
                }
                let (own, others) = next.own_and_other(elems);
                real = !own.is_empty();
                if !own.is_empty() {
                    self.set_deleted(*op, &own, true)?;
                    self.keep(&mut next, Did::Visibility { op: Some(*op), elems: own, deleted: true });
                }
                if !others.is_empty() {
                    self.put_forward(&mut next, Proposed::Delete(others));
                }
            }
            Op::Restore { op, elems } => {
                if !next.own_and_other(elems).1.is_empty() {
                    return Err(Fail::Invalid);
                }
                self.set_deleted(*op, elems, false)?;
                self.keep(&mut next, Did::Visibility { op: Some(*op), elems: elems.clone(), deleted: false });
            }
            Op::Merge { op, right } => {
                if !self.nodes.contains_key(right) {
                    return Err(Fail::Dependency);
                }
                if next.split_off(*right) {
                    if self.merge(*op, *right)? == Outcome::NoOp {
                        return Ok(Outcome::NoOp);
                    }
                    self.keep(&mut next, Did::Merge { right: *right });
                } else {
                    real = false;
                    self.put_forward(&mut next, Proposed::Join(*right));
                }
            }
            Op::InsertText { .. }
            | Op::InsertNode { .. }
            | Op::InsertLine { .. }
            | Op::SetRegion { .. }
            | Op::Split { .. }
            | Op::Move { .. }
            | Op::SetProps { .. }
            | Op::SetPropsOn { .. }
            | Op::SetKind { .. }
            | Op::SetAttr { .. } => {
                let (after, outcome, changed) = self.apply_recording(inner)?;
                if outcome == Outcome::NoOp {
                    return Ok(Outcome::NoOp);
                }
                let did = self.did(inner, &after, changed.clone());
                edits.extend(changed);
                *self = after;
                if let Some(did) = did {
                    self.keep(&mut next, did);
                }
            }
            _ => return Err(Fail::Invalid),
        }
        if !real && next == before {
            return Ok(Outcome::NoOp);
        }
        self.store(id, next);
        Ok(Outcome::Applied)
    }

    /// Close an open suggestion. The first to close it wins; a later attempt changes nothing.
    pub(crate) fn close_suggestion(
        &mut self,
        op: OpId,
        id: SuggestionId,
        accept: bool,
    ) -> Result<Outcome, Fail> {
        let found = self.suggestions.get(&id).ok_or(Fail::Dependency)?.clone();
        if found.status != Status::Open {
            return Ok(Outcome::NoOp);
        }
        let mut resolved = Vec::new();
        if accept {
            for proposed in &found.proposed {
                self.carry_out(op, proposed, &mut resolved);
            }
        } else {
            for did in found.done.iter().rev() {
                self.take_back(did, op, &mut resolved);
            }
        }
        let seq = self.now;
        let status = if accept { Status::Accepted { op, seq } } else { Status::Rejected { op, seq } };
        self.store(id, Suggestion { status, resolved, ..found });
        Ok(Outcome::Applied)
    }

    /// Open a closed suggestion again, taking back what closing it did.
    pub(crate) fn reopen(&mut self, op: OpId, id: SuggestionId) -> Result<Outcome, Fail> {
        let found = self.suggestions.get(&id).ok_or(Fail::Dependency)?.clone();
        if found.status == Status::Open {
            return Ok(Outcome::NoOp);
        }
        let mut scratch = Vec::new();
        for did in found.resolved.iter().rev() {
            self.take_back(did, op, &mut scratch);
        }
        self.store(id, Suggestion { status: Status::Open, resolved: vec![], ..found });
        Ok(Outcome::Applied)
    }

    /// Withdraw a proposal from an open suggestion.
    pub(crate) fn retract(&mut self, id: SuggestionId, what: &Proposed) -> Result<Outcome, Fail> {
        let found = self.suggestions.get(&id).ok_or(Fail::Dependency)?;
        if found.status != Status::Open {
            return Ok(Outcome::NoOp);
        }
        let mut next = found.clone();
        match what {
            Proposed::Delete(elems) => {
                for existing in &mut next.proposed {
                    if let Proposed::Delete(kept) = existing {
                        elems.iter().for_each(|range| kept.remove(range));
                    }
                }
                next.proposed.retain(|kept| !matches!(kept, Proposed::Delete(elems) if elems.is_empty()));
            }
            Proposed::Join(_) => {
                if let Some(index) = next.proposed.iter().position(|kept| kept == what) {
                    next.proposed.remove(index);
                }
            }
        }
        if next == *found {
            return Ok(Outcome::NoOp);
        }
        self.store(id, next);
        Ok(Outcome::Applied)
    }

    /// The nodes and elements a suggestion's records name.
    pub(crate) fn suggestion_reach(&self, id: SuggestionId) -> (IdRangeSet, Vec<NodeId>) {
        let mut elems = IdRangeSet::new();
        let mut nodes = Vec::new();
        let Some(found) = self.suggestions.get(&id) else {
            return (elems, nodes);
        };
        for did in found.done.iter().chain(&found.resolved) {
            match did {
                Did::Visibility { elems: more, .. } => more.iter().for_each(|range| elems.insert(range)),
                Did::Props { writes } => {
                    for edit in writes.iter().flat_map(|(_, edits)| edits) {
                        elems.insert(edit.range);
                    }
                }
                Did::Split { new_id: node, .. }
                | Did::Merge { right: node }
                | Did::Move { node, .. }
                | Did::Kind { node, .. }
                | Did::Attr { node, .. } => nodes.push(*node),
                Did::RangeData { .. } => {}
            }
        }
        for proposed in &found.proposed {
            match proposed {
                Proposed::Delete(more) => more.iter().for_each(|range| elems.insert(range)),
                Proposed::Join(right) => nodes.push(*right),
            }
        }
        (self.present(&elems), nodes)
    }
}
