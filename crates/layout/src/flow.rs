//! Children laid one under another, and the one place where a page's end is chosen.

use std::sync::Arc;

use ed_model::{Body, Node, NodeId};

use crate::fragment::{Fragment, Kept, Placed};
use crate::layout::{Appeal, Cx, Flow, Outcome, Paged, Rest, Space};
use crate::token::{Part, Token};
use ed_base::{Au, Size};

/// A place between two children where the page could end.
#[derive(Clone, Copy)]
struct Cut {
    /// How many children are placed before it.
    count: usize,
    /// The height used before it.
    block: Au,
    appeal: Appeal,
    after: Option<NodeId>,
}

struct Run<'a> {
    node: &'a Node,
    inline: Au,
    placed: Vec<Placed>,
    block: Au,
    continues: bool,
}

impl Run<'_> {
    fn fragment(self, more: bool) -> Arc<Fragment> {
        Arc::new(Fragment {
            node: self.node.id(),
            size: Size { inline: self.inline, block: self.block },
            children: self.placed,
            payload: None,
            continues: self.continues,
            more,
        })
    }

    fn push(&mut self, gap: Au, inline: Au, fragment: Arc<Fragment>) {
        let block = self.block.plus(gap);
        self.block = block.plus(fragment.size.block);
        self.placed.push(Placed { inline, block, fragment });
    }

    fn cut(mut self, cut: Cut) -> Outcome {
        self.placed.truncate(cut.count);
        self.block = cut.block;
        let token = Token::new(self.node.id(), cut.after, 0, Vec::new());
        Outcome::Placed { fragment: self.fragment(true), rest: Some(Rest { token, appeal: cut.appeal }) }
    }
}

/// Where to carry on: the index of the first child to lay out and how far that child had got.
fn start<'t>(cx: &Cx<'_>, node: &Node, resume: Option<&'t Token>) -> (usize, Option<&'t Token>) {
    let Some(token) = resume else {
        return (0, None);
    };
    let first = match token.after {
        None => 0,
        Some(after) => {
            let found = cx.doc.index_in_parent(after).filter(|(parent, _)| *parent == node.id());
            found.map_or(0, |(_, index)| index.saturating_add(1))
        }
    };
    let inner = match token.parts.first() {
        Some(Part::At(inner)) => Some(&**inner),
        _ => None,
    };
    (first, inner)
}

/// What floats out of the children placed so far and asks the text after it to go round it:
/// counted from the left edge of the children's boxes — all of one holder's are one box wide —
/// and down from the holder's top.
#[derive(Default)]
struct Floats(Vec<Kept>);

impl Floats {
    /// What a child whose top is `top` keeps out of, counted from its own top.
    fn over(&self, top: Au) -> Vec<Kept> {
        let below = self.0.iter().filter(|kept| kept.bottom > top);
        below.map(|kept| Kept { top: kept.top.minus(top), bottom: kept.bottom.minus(top), ..*kept }).collect()
    }

    /// A child placed whole with its top at `top`: what floats out of it is kept out of from now on.
    fn placed(&mut self, top: Au, fragment: &Fragment) {
        if fragment.continues || fragment.more {
            return;
        }
        let Some(payload) = &fragment.payload else { return };
        for kept in payload.keeps_out() {
            self.0.push(Kept { top: kept.top.plus(top), bottom: kept.bottom.plus(top), ..kept });
        }
    }
}

/// Note how far the pages have looked, with a child whose count in reading order is `ordinal`,
/// and say the count of the child after it.
fn looked_at(cx: &mut Cx<'_>, child: &Node, ordinal: Option<u64>) -> Option<u64> {
    let at = ordinal?;
    let size = child.summary().visible_nodes;
    let is_flow = matches!(cx.layouts.get(child.kind()), Some(crate::layout::Model::Flow(_)));
    let seen = if is_flow { at } else { at.saturating_add(size.saturating_sub(1)) };
    cx.examined = cx.examined.max(seen);
    Some(at.saturating_add(size))
}

/// The room between a child and the one before it, which asked for `after` under itself.
fn room_before(after: Option<Au>, leads: bool, before: Au, collapse: bool) -> Au {
    match after {
        // The first block of the document stands as far under the top of its page as it asks
        // to stand under a block before it; a block that starts a later page, or a holder
        // inside the document, stands at the top.
        None if leads => before,
        None => Au::ZERO,
        Some(after) if collapse => after.max(before),
        Some(after) => after.plus(before),
    }
}

/// The children of a holder laid one under another. What a holder's own children keep each
/// other out of is theirs alone: a holder inside starts with none, and its own holder's are
/// there again after it.
pub(crate) fn run(
    cx: &mut Cx<'_>,
    node: &Arc<Node>,
    spec: Flow,
    space: &Space,
    resume: Option<&Token>,
    ordinal: Option<u64>,
) -> Outcome {
    let outer = std::mem::take(&mut cx.intruding);
    let outcome = run_inner(cx, node, spec, space, resume, ordinal);
    cx.intruding = outer;
    outcome
}

fn run_inner(
    cx: &mut Cx<'_>,
    node: &Arc<Node>,
    spec: Flow,
    space: &Space,
    resume: Option<&Token>,
    ordinal: Option<u64>,
) -> Outcome {
    let inner_inline = space.inline.minus(spec.start).minus(spec.end);
    let mut run =
        Run { node, inline: space.inline, placed: Vec::new(), block: Au::ZERO, continues: resume.is_some() };
    let Body::Blocks(children) = node.body() else {
        return Outcome::Placed { fragment: run.fragment(false), rest: None };
    };
    let Some(page) = space.page else {
        return whole(cx, run, children, spec, inner_inline);
    };
    let (first, mut inner) = start(cx, node, resume);
    let mut next_ordinal =
        ordinal.map(|own| own.saturating_add(1).saturating_add(children.summary_before(first).visible_nodes));
    // The best place seen so far to end the page between two children; among equals, the latest.
    let mut best: Option<Cut> = None;
    let mut previous: Option<(NodeId, Au, bool)> = None;
    // Placing nothing here and ending the page before this node is possible unless the node is the first
    // thing on the page.
    let may_refuse = !page.at_start && resume.is_none();
    let leads = resume.is_none() && node.id() == cx.doc.root().id();
    let mut floats = Floats::default();
    for child in children.iter_from(first) {
        let child = child.node();
        if !child.is_live() {
            continue;
        }
        let child_ordinal = next_ordinal;
        next_ordinal = looked_at(cx, child, child_ordinal);
        // A child that says it is not shown is counted and left out; so is one that is set at
        // the foot of a page, and one this view has folded away.
        if cx.layouts.hides(child) || cx.aside.contains(&child.id()) || cx.folded.contains(&child.id()) {
            continue;
        }
        let mut rules = cx.layouts.rules(child);
        rules.keep.break_before |= cx.breaks.contains(&child.id());
        let child_resume = inner.take();
        let gap = room_before(
            previous.map(|(_, after, _)| after),
            leads,
            rules.space_before,
            cx.policy.collapse_spacing,
        );
        if let Some((before, _, keep_with_next)) = previous {
            let appeal = if keep_with_next { Appeal::ViolatesKeep } else { Appeal::Perfect };
            let cut = Cut { count: run.placed.len(), block: run.block, appeal, after: Some(before) };
            if rules.keep.break_before && child_resume.is_none() {
                return run.cut(Cut { appeal: Appeal::Forced, ..cut });
            }
            if best.is_none_or(|known| appeal >= known.appeal) {
                best = Some(cut);
            }
        } else if rules.keep.break_before && may_refuse {
            return Outcome::BreakBefore;
        }
        let at_start = page.at_start && run.placed.is_empty();
        let left = page.left.minus(run.block).minus(gap);
        let child_space =
            Space { inline: inner_inline, page: Some(Paged { full: page.full, left, at_start }) };
        let top = run.block.plus(gap);
        cx.intruding = floats.over(top);
        let mut outcome = cx.node(child, &child_space, child_resume, child_ordinal);
        if let Outcome::Placed { fragment, rest: None } = &outcome
            && fragment.size.block > left
            && !at_start
        {
            // A node that does not fit and did not say so is moved to the next page.
            outcome = Outcome::BreakBefore;
        }
        let inside = match &outcome {
            Outcome::Placed { rest: None, .. } => {
                if let Outcome::Placed { fragment, .. } = outcome {
                    floats.placed(top, &fragment);
                    run.push(gap, spec.start, fragment);
                }
                previous = Some((child.id(), after_of(cx, child, rules.space_after), rules.keep.with_next));
                continue;
            }
            Outcome::Placed { rest: Some(rest), .. } => {
                let kept = rules.keep.together && rest.appeal < Appeal::Forced;
                Some(if kept { rest.appeal.min(Appeal::ViolatesKeep) } else { rest.appeal })
            }
            Outcome::BreakBefore => None,
        };
        // The page ends here: inside the child, or at the best place between two children if that is
        // better. The parent weighs the answer against its own places in the same way, so the best place
        // on the whole page wins, and among equals the latest.
        let own = best.map(|cut| cut.appeal);
        if let (Some(appeal), Outcome::Placed { fragment, rest: Some(rest) }) = (inside, outcome)
            && own.is_none_or(|own| appeal >= own)
        {
            run.push(gap, spec.start, fragment);
            let after = previous.map(|(id, ..)| id).or(resume.and_then(|token| token.after));
            let token = Token::new(node.id(), after, 0, vec![Part::At(rest.token)]);
            return Outcome::Placed { fragment: run.fragment(true), rest: Some(Rest { token, appeal }) };
        }
        match best {
            Some(cut) => return run.cut(cut),
            None if may_refuse => return Outcome::BreakBefore,
            None => {}
        }
        // The first thing on a page must be placed, whatever it says.
        let whole = Space { inline: inner_inline, page: None };
        if let Outcome::Placed { fragment, .. } = cx.node(child, &whole, None, None) {
            run.push(Au::ZERO, spec.start, fragment);
        }
        previous = Some((child.id(), after_of(cx, child, rules.space_after), rules.keep.with_next));
    }
    Outcome::Placed { fragment: run.fragment(false), rest: None }
}

/// The room after a child: what it asks for, with what this view keeps after it.
fn after_of(cx: &Cx<'_>, child: &Node, asked: Au) -> Au {
    cx.room_after.get(&child.id()).map_or(asked, |kept| asked.plus(*kept))
}

/// Every child placed, with no page to end: how a node is measured.
fn whole(
    cx: &mut Cx<'_>,
    mut run: Run<'_>,
    children: &ed_model::seq::Seq<ed_model::Child>,
    spec: Flow,
    inline: Au,
) -> Outcome {
    let space = Space { inline, page: None };
    let mut after: Option<Au> = None;
    let shown =
        |child: &&Arc<Node>| child.is_live() && !cx.layouts.hides(child) && !cx.folded.contains(&child.id());
    let shown: Vec<&Arc<Node>> = children.iter().map(ed_model::Child::node).filter(shown).collect();
    let mut floats = Floats::default();
    for child in shown {
        let rules = cx.layouts.rules(child);
        let gap = match after {
            None => Au::ZERO,
            Some(after) if cx.policy.collapse_spacing => after.max(rules.space_before),
            Some(after) => after.plus(rules.space_before),
        };
        let top = run.block.plus(gap);
        cx.intruding = floats.over(top);
        let outcome = cx.node(child, &space, None, None);
        cx.intruding = Vec::new();
        if let Outcome::Placed { fragment, .. } = outcome {
            floats.placed(top, &fragment);
            run.push(gap, spec.start, fragment);
        }
        after = Some(after_of(cx, child, rules.space_after));
    }
    Outcome::Placed { fragment: run.fragment(false), rest: None }
}
