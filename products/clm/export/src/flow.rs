//! Blocks that stand one after another here, put back under what held them in the old editor:
//! clauses with a title and a body, quotes, lists with their items.

use std::collections::VecDeque;
use std::sync::Arc;

use ed_product_clm::list;
use serde_json::{Map, Value, json};

use crate::INDENT;

/// What a block of a list says of its place in it.
#[derive(Clone, Copy)]
pub(crate) struct Listed {
    pub(crate) ordered: bool,
    pub(crate) level: i64,
    pub(crate) start: Option<i64>,
}

/// A block written out, with what it is grouped by.
pub(crate) struct Block {
    pub(crate) json: Value,
    /// The clause it says it belongs to.
    pub(crate) clause: Option<Arc<str>>,
    /// For a clause's title: what the clause says of itself.
    pub(crate) title: Option<Map<String, Value>>,
    pub(crate) quote: bool,
    pub(crate) list: Option<Listed>,
    /// How far from where lines start it is set in.
    pub(crate) indent: i64,
    /// Not a block of text: a table, a line across the page, or blocks grouped already.
    pub(crate) whole: bool,
}

impl Block {
    pub(crate) fn whole(json: Value, clause: Option<Arc<str>>) -> Self {
        Self { json, clause, title: None, quote: false, list: None, indent: 0, whole: true }
    }

    /// The block as it is written, set in by what is left of its indent beyond `under`: whole
    /// steps of the old editor's.
    fn finished(mut self, under: i64) -> Value {
        let steps = self.indent.saturating_sub(under).max(0).div_euclid(INDENT);
        let even = self.indent.saturating_sub(under).rem_euclid(INDENT) == 0;
        if let Some(attrs) = self.json.get_mut("attrs").and_then(Value::as_object_mut).filter(|_| !self.whole)
        {
            attrs.insert("indent".to_owned(), json!(if even { steps.min(20) } else { 0 }));
        }
        self.json
    }
}

/// The blocks of one holder as the old editor nested them.
pub(crate) fn grouped(blocks: Vec<Block>) -> Vec<Value> {
    listed(quoted(claused(blocks)))
}

/// How many of the blocks after a clause's title are the clause's: up to the last that says so.
/// A table says nothing and may stand among them, and so may a clause inside it.
fn reach(after: &VecDeque<Block>, id: Option<&Arc<str>>) -> usize {
    let mut end = 0usize;
    for (at, block) in after.iter().enumerate() {
        match &block.clause {
            None if block.whole => {}
            None => break,
            Some(other) if Some(other) != id => {}
            Some(_) if block.title.is_some() => break,
            Some(_) => end = at.saturating_add(1),
        }
    }
    end
}

/// Each title with the blocks of its clause after it made one clause.
fn claused(blocks: Vec<Block>) -> Vec<Block> {
    let mut rest: VecDeque<Block> = blocks.into();
    let mut found = Vec::new();
    while let Some(mut block) = rest.pop_front() {
        let Some(attrs) = block.title.take() else {
            found.push(block);
            continue;
        };
        let body: Vec<Block> = rest.drain(..reach(&rest, block.clause.as_ref())).collect();
        let clause = json!({
            "type": "clause",
            "attrs": attrs,
            "content": [block.json, { "type": "clauseBody", "content": grouped(body) }],
        });
        found.push(Block::whole(clause, None));
    }
    found
}

/// Blocks of a quote that follow one another made one quote.
fn quoted(blocks: Vec<Block>) -> Vec<Block> {
    let mut found: Vec<Block> = Vec::new();
    let mut quote: Vec<Block> = Vec::new();
    let close = |quote: &mut Vec<Block>, found: &mut Vec<Block>| {
        if !quote.is_empty() {
            let inside = listed(core::mem::take(quote));
            found.push(Block::whole(json!({ "type": "blockquote", "content": inside }), None));
        }
    };
    for block in blocks {
        if block.quote {
            quote.push(block);
        } else {
            close(&mut quote, &mut found);
            found.push(block);
        }
    }
    close(&mut quote, &mut found);
    found
}

/// An item of a list: its place, and its blocks — the one that carries the label, then those set
/// under it.
struct Item {
    of: Listed,
    content: Vec<Value>,
}

/// Blocks of lists that follow one another made lists, a block set under an item made part of it.
fn listed(blocks: Vec<Block>) -> Vec<Value> {
    let mut found = Vec::new();
    let mut items: VecDeque<Item> = VecDeque::new();
    for block in blocks {
        let under =
            items.back().map(|item| i64::from(list::STEP.0).saturating_mul(item.of.level.saturating_add(1)));
        match (block.list, under) {
            (Some(of), _) => items.push_back(Item { of, content: vec![block.finished(0)] }),
            (None, Some(under)) if !block.whole && block.indent >= under => {
                if let Some(item) = items.back_mut() {
                    item.content.push(block.finished(under));
                }
            }
            (None, _) => {
                while !items.is_empty() {
                    found.push(list_of(&mut items, 0));
                }
                found.push(block.finished(0));
            }
        }
    }
    while !items.is_empty() {
        found.push(list_of(&mut items, 0));
    }
    found
}

/// One list at a depth, of the items that come next: those of its depth and its kind, with the
/// deeper ones under the item before them.
fn list_of(items: &mut VecDeque<Item>, depth: i64) -> Value {
    let ordered = items.front().is_some_and(|item| item.of.ordered);
    let start = items.front().filter(|item| item.of.level == depth).and_then(|item| item.of.start);
    let mut made: Vec<Value> = Vec::new();
    while let Some(next) = items.front() {
        if next.of.level < depth {
            break;
        }
        if next.of.level > depth {
            let nested = list_of(items, depth.saturating_add(1));
            let last = made.last_mut().and_then(|item| item.get_mut("content"));
            match last.and_then(Value::as_array_mut) {
                Some(content) => content.push(nested),
                None => made.push(json!({ "type": "listItem", "content": [nested] })),
            }
            continue;
        }
        // Another kind of list, or one that starts counting again, is a list of its own.
        if next.of.ordered != ordered || (next.of.start.is_some() && !made.is_empty()) {
            break;
        }
        if let Some(item) = items.pop_front() {
            made.push(json!({ "type": "listItem", "content": item.content }));
        }
    }
    if ordered {
        json!({ "type": "orderedList", "attrs": { "start": start.unwrap_or(1).max(1) }, "content": made })
    } else {
        json!({ "type": "bulletList", "content": made })
    }
}
