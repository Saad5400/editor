//! Clauses: the numbered parts of a contract. A clause is a title and the blocks after it that say they
//! belong to it; nothing holds them but the name of the clause each one carries, as the items of a list
//! are blocks that say their list. The number before a title is counted, never stored.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::base::Au;
use ed_api::display::Color;
use ed_api::inline::{BlockStyle, TextStyle};
use ed_api::layout::{Keep, Rules};
use ed_api::model::{AttrKey, AttrValue, Body, Child, Document, Node, NodeId, NodePos};
use ed_api::{
    Applied, Args, AttrSpec, CommandError, Content, Name, NodeSpec, Plugin, RegisterError, Registrar, Scope,
    Tx, ValueType, attr_key, kind_id,
};
use ed_plugin_editing as editing;
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "clause";
/// The kind of block a clause's title is.
pub const TITLE: &str = "clause-title";
/// On the title and on every block of the clause: the name the application knows the clause by.
/// A table made in a clause says it too (`claim`): it is the clause's also where it stands last.
pub const CLAUSE: &str = "clause";
/// On the title: `false` for a clause that is not counted and has no number.
pub const NUMBERED: &str = "clause-numbered";
/// On the title: the reader may take the clause or leave it.
pub const OPTIONAL: &str = "clause-optional";
/// On the title of a clause that may be left: `true` once taken, `false` once left.
pub const ACCEPTED: &str = "clause-accepted";
/// On every block of text in the body of a clause that was left — its own blocks, those in the
/// cells of a table among them, and a clause inside it with its title: `true`, so that they are
/// struck out as the title is, and a title so marked is not counted. Kept in step with the
/// title by the commands about clauses.
pub const LEFT_OUT: &str = "clause-left";
/// On the title: the clause of the library this one came from, and which wording of it.
pub const GROUP: &str = "clause-group";
pub const VARIANT: &str = "clause-variant";
/// On the title: what the application keeps about the clause for itself; the editor never reads it.
pub const DATA: &str = "clause-data";
/// On the title: words that explain the clause to whoever reads the contract, shown by the
/// application beside it; they are no part of the contract's text.
pub const EXPLANATION: &str = "clause-explanation";

/// Start a clause at the caret: `id`, and if wanted `numbered`, `optional`, `group`, `variant`, `data`.
/// An empty paragraph becomes its title; otherwise the title goes after the caret's block.
pub const INSERT_CLAUSE: &str = "insert-clause";
/// Change the clause named by `id`, or the caret's: any of `numbered`, `optional`, `accepted`, `group`,
/// `variant`, `data`, `explanation`. Null or an empty word takes a thing away. `hidden` true shows
/// the clause without its title: the title stays in the document, counted like any other, and is
/// shown again with `hidden` false; a clause that is only its title cannot hide it.
pub const SET_CLAUSE: &str = "set-clause";
/// Make the clause named by `id`, or the caret's, plain blocks again.
pub const UNWRAP_CLAUSE: &str = "unwrap-clause";
/// Take the clause named by `id`, or the caret's, out of the document with everything in it.
pub const REMOVE_CLAUSE: &str = "remove-clause";

/// Put another wording in the place of a clause's: the clause named by `id`, or the caret's. `text`
/// is the new body, a paragraph a line; `title`, if said, the new words of the title; `variant`, if
/// said, which wording of the library's clause this is. The title's settings — its number, whether
/// it may be left — stay. Blocks the new wording has no use for go; one step back brings the old
/// wording.
pub const SET_CLAUSE_WORDING: &str = "set-clause-wording";
/// Pick the body of the clause named by `id`, or of the caret's, whole — from before its first
/// block to after its last, a table that stands first or last in it too — so that what is
/// picked can be read with its looks and written over. Where the body starts with a table,
/// what is picked starts at the end of the title; where it ends with one, it ends at the start
/// of the block after it.
pub const PICK_CLAUSE_BODY: &str = "pick-clause-body";
/// A question: every clause in the order of their titles — its `id`, its `title`, its body as
/// `text` (a paragraph a line), the ids of the `first` and the `last` block of its body, its `data`
/// (what the application keeps about it, as it wrote it), `group`, `variant` and `explanation` where it says them, and whether
/// it is `numbered`, `optional`, `accepted`, and `hidden` (shown without its title). Asked with `id`: only that one. Each record is about the
/// clause's title, so whoever lays the document out adds where it stands.
pub const CLAUSES: &str = "clauses";
/// The longest wording a command puts in, in bytes.
const LONGEST_WORDING: usize = 200_000;

/// The room a title's number stands in.
pub const NUMBER_ROOM: Au = Au::points(24);
/// The colour of the title of a clause that was left.
pub const LEFT: Color = Color(0x8A8A_8AFF);
const LONGEST_ID: usize = 128;
const LONGEST_DATA: usize = 1 << 20;
const LONGEST_EXPLANATION: usize = 20_000;

#[derive(Clone, Copy, Debug, Default)]
pub struct Clause;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Clause)
}

fn key(name: &str) -> AttrKey {
    static KEYS: std::sync::LazyLock<std::collections::BTreeMap<&str, AttrKey>> =
        std::sync::LazyLock::new(|| {
            [CLAUSE, OPTIONAL, ACCEPTED, NUMBERED, LEFT_OUT]
                .into_iter()
                .map(|key| (key, attr_key(&Name::new(key))))
                .collect()
        });
    KEYS.get(name).copied().unwrap_or_else(|| attr_key(&Name::new(name)))
}

fn is_title(node: &Node) -> bool {
    static TITLE_KIND: std::sync::LazyLock<ed_api::model::KindId> =
        std::sync::LazyLock::new(|| kind_id(&Name::new(TITLE)));
    node.kind() == *TITLE_KIND
}

/// The clause a block says it belongs to.
pub fn clause_of(node: &Node) -> Option<&Arc<str>> {
    match node.attr(key(CLAUSE)) {
        Some(AttrValue::Str(id)) if !id.is_empty() => Some(id),
        _ => None,
    }
}

fn flag(node: &Node, name: &str) -> Option<bool> {
    match node.attr(key(name)) {
        Some(AttrValue::Bool(on)) => Some(*on),
        _ => None,
    }
}

/// A clause the reader left: it may be left and was.
fn left(title: &Node) -> bool {
    flag(title, OPTIONAL) == Some(true) && flag(title, ACCEPTED) == Some(false)
}

/// A title that is counted and has a number before it.
fn counted(title: &Node) -> bool {
    flag(title, NUMBERED) != Some(false) && !left(title) && flag(title, LEFT_OUT) != Some(true)
}

/// What the titles among the children of one node are labelled with.
fn labels(children: &[Arc<Node>]) -> Vec<Option<Arc<str>>> {
    let mut count = 0u64;
    let label = |node: &Arc<Node>| -> Option<Arc<str>> {
        if !is_title(node) || !counted(node) {
            return None;
        }
        count = count.saturating_add(1);
        Some(Arc::from(format!("{count}.")))
    };
    children.iter().map(label).collect()
}

/// Every block of text shown, and the titles that are not: a clause is found by its title also
/// where the title is hidden.
fn blocks(doc: &Document) -> Vec<NodeId> {
    ed_api::text_nodes_and(doc, &is_title)
}

/// The blocks of text of a clause, in reading order: its title first if it has one.
pub fn members(doc: &Document, id: &str) -> Vec<Arc<Node>> {
    let of = |node: NodeId| doc.node(node).filter(|node| clause_of(node).is_some_and(|named| &**named == id));
    blocks(doc).into_iter().filter_map(of).collect()
}

/// The names of the clauses of a document, in the order of their titles.
pub fn clauses(doc: &Document) -> Vec<Arc<str>> {
    let title = |node: NodeId| {
        let node = doc.node(node).filter(|node| is_title(node))?;
        clause_of(&node).cloned()
    };
    blocks(doc).into_iter().filter_map(title).collect()
}

fn plain(text: &str, longest: usize) -> bool {
    text.len() <= longest && !text.chars().any(char::is_control)
}

/// What a command says about a clause, checked: the attributes of its title to set or take away.
fn said(args: &Args) -> Result<Vec<(AttrKey, Option<AttrValue>)>, CommandError> {
    let bad = |name: &str| CommandError::BadArg(Arc::from(name));
    let mut changes = Vec::new();
    for (arg, attr) in [("optional", OPTIONAL), ("accepted", ACCEPTED)] {
        match args.get(arg) {
            None => {}
            Some(AttrValue::Null) => changes.push((key(attr), None)),
            Some(AttrValue::Bool(on)) => changes.push((key(attr), Some(AttrValue::Bool(*on)))),
            Some(_) => return Err(bad(arg)),
        }
    }
    // Only a clause without a number says so.
    match args.get("numbered") {
        None => {}
        Some(AttrValue::Null | AttrValue::Bool(true)) => changes.push((key(NUMBERED), None)),
        Some(AttrValue::Bool(false)) => changes.push((key(NUMBERED), Some(AttrValue::Bool(false)))),
        Some(_) => return Err(bad("numbered")),
    }
    for (arg, attr, longest) in [
        ("group", GROUP, LONGEST_ID),
        ("variant", VARIANT, LONGEST_ID),
        ("data", DATA, LONGEST_DATA),
        ("explanation", EXPLANATION, LONGEST_EXPLANATION),
    ] {
        match args.get(arg) {
            None => {}
            Some(AttrValue::Null) => changes.push((key(attr), None)),
            Some(AttrValue::Str(text)) if text.is_empty() => changes.push((key(attr), None)),
            Some(AttrValue::Str(text)) if plain(text, longest) => {
                changes.push((key(attr), Some(AttrValue::Str(Arc::clone(text)))));
            }
            Some(_) => return Err(bad(arg)),
        }
    }
    Ok(changes)
}

/// The name a block of a clause is carried under on a clipboard.
pub const CARRIED: &str = "clause";

/// What a block of a clause is, written out for a clipboard: the clause it is of, and for the
/// title what the clause says of itself. Whether it was left is not carried: a clause put in again
/// is another clause.
fn carried(node: &Node) -> Option<String> {
    let of = clause_of(node)?;
    let mut told = vec![("of", AttrValue::Str(Arc::clone(of)))];
    if is_title(node) {
        told.push(("title", AttrValue::Bool(true)));
        if flag(node, NUMBERED) == Some(false) {
            told.push(("numbered", AttrValue::Bool(false)));
        }
        if flag(node, OPTIONAL) == Some(true) {
            told.push(("optional", AttrValue::Bool(true)));
        }
        for (arg, attr) in
            [("group", GROUP), ("variant", VARIANT), ("data", DATA), ("explanation", EXPLANATION)]
        {
            if let Some(AttrValue::Str(word)) = node.attr(key(attr)) {
                told.push((arg, AttrValue::Str(Arc::clone(word))));
            }
        }
    }
    Some(ed_api::carried::write(CARRIED, &told))
}

/// The look the text of a clause's title starts from: larger than a paragraph's, and bold.
fn title_look() -> TextStyle {
    TextStyle { bold: true, size: Au::points(14), ..TextStyle::default() }
}

/// Whether `bring` makes the title of a clause of a block that was brought, carried as this: a
/// paragraph of no clause yet, carried as the title of one.
fn heads(node: &Node, told: &Args) -> bool {
    clause_of(node).is_none()
        && matches!(told.get("of"), Some(AttrValue::Str(_)))
        && told.get("title") == Some(&AttrValue::Bool(true))
        && node.kind() == kind_id(&Name::new(paragraph::NODE))
}

/// The look the text of a block that was brought will start from once `bring` has made the
/// title of a clause of it; nothing for a block it leaves the kind it is. Whoever writes the
/// block's text before `bring` runs asks this, to know whether text in it is bold of itself.
#[must_use]
pub fn brought_look(node: &Node, told: &Args) -> Option<TextStyle> {
    heads(node, told).then(title_look)
}

/// Make clauses of blocks that were brought, in their order, each with what it was carried as
/// (`carried`, read back) or nothing. A paragraph carried as a title starts a clause with a name
/// of its own; the blocks after it carried as of the same clause are its body. A block that is in
/// a clause already — brought into one — stays that clause's, and one whose title was not brought
/// stays plain.
///
/// # Errors
/// Something a title says of its clause makes no sense.
pub fn bring(tx: &mut Tx<'_>, brought: &[(NodeId, Option<Args>)]) -> Result<(), CommandError> {
    let title_kind = kind_id(&Name::new(TITLE));
    // The clause being made: the name it was carried under, and its own.
    let mut open: Option<(Arc<str>, Arc<str>)> = None;
    for (node, told) in brought {
        let free = tx.doc().node(*node).filter(|found| clause_of(found).is_none());
        let of = told.as_ref().and_then(|told| match told.get("of") {
            Some(AttrValue::Str(of)) => Some(Arc::clone(of)),
            _ => None,
        });
        let (Some(found), Some(of), Some(told)) = (free, of, told) else {
            open = None;
            continue;
        };
        if told.get("title") == Some(&AttrValue::Bool(true)) {
            if !heads(&found, told) {
                open = None;
                continue;
            }
            let changes = said(told)?;
            let fresh = tx.fresh(1)?;
            let name: Arc<str> = Arc::from(format!("c{}-{}", fresh.actor().get(), fresh.counter()));
            tx.set_kind(*node, title_kind)?;
            tx.set_attr(*node, key(CLAUSE), Some(AttrValue::Str(Arc::clone(&name))))?;
            for (attr, value) in changes {
                tx.set_attr(*node, attr, value)?;
            }
            open = Some((of, name));
        } else if let Some((_, name)) = open.as_ref().filter(|(carried, _)| *carried == of) {
            tx.set_attr(*node, key(CLAUSE), Some(AttrValue::Str(Arc::clone(name))))?;
        } else {
            open = None;
        }
    }
    Ok(())
}

fn named(args: &Args) -> Result<&str, CommandError> {
    let id = args.str("id")?;
    if id.is_empty() || !plain(id, LONGEST_ID) {
        return Err(CommandError::BadArg(Arc::from("id")));
    }
    Ok(id)
}

/// The clause a command is about: the one it names, or the one the caret's block belongs to.
fn target(tx: &Tx<'_>, args: &Args) -> Result<Option<Arc<str>>, CommandError> {
    if args.get("id").is_some() {
        return Ok(Some(Arc::from(named(args)?)));
    }
    let block = tx.head().and_then(|(node, _)| tx.doc().node(node));
    Ok(block.and_then(|block| clause_of(&block).cloned()))
}

fn insert(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let id = named(args)?;
    if !members(tx.doc(), id).is_empty() {
        return Err(CommandError::BadArg(Arc::from("id")));
    }
    let changes = said(args)?;
    let Some(here) = tx.head().and_then(|(node, _)| tx.doc().node(node)) else {
        return Ok(Applied::NotApplicable);
    };
    let (title_kind, plain_kind) = (kind_id(&Name::new(TITLE)), kind_id(&Name::new(paragraph::NODE)));
    let empty = here.kind() == plain_kind && tx.doc().text_len(here.id()) == Some(0);
    let title = if empty {
        tx.set_kind(here.id(), title_kind)?;
        here.id()
    } else {
        tx.insert_node(title_kind, NodePos::After(here.id()))?
    };
    let body = tx.insert_node(plain_kind, NodePos::After(title))?;
    let name = Some(AttrValue::Str(Arc::from(id)));
    tx.set_attr(title, key(CLAUSE), name.clone())?;
    tx.set_attr(body, key(CLAUSE), name)?;
    for (attr, value) in changes {
        tx.set_attr(title, attr, value)?;
    }
    tx.place_caret(title, 0)?;
    Ok(Applied::Yes)
}

fn set(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let changes = said(args)?;
    let Some(id) = target(tx, args)? else {
        return Ok(Applied::NotApplicable);
    };
    let Some(title) = members(tx.doc(), &id).into_iter().find(|node| is_title(node)) else {
        return Ok(Applied::NotApplicable);
    };
    let hide = match args.get("hidden") {
        None => None,
        Some(AttrValue::Bool(hide)) => Some(*hide).filter(|hide| *hide != ed_api::is_hidden(&title)),
        Some(_) => return Err(CommandError::BadArg(Arc::from("hidden"))),
    };
    if changes.is_empty() && hide.is_none() {
        return Ok(Applied::NotApplicable);
    }
    if let Some(hide) = hide {
        // The caret cannot stay in a title nobody sees: it goes to the clause's first other block,
        // and a clause without one keeps its title shown.
        let body = members(tx.doc(), &id).into_iter().find(|node| !is_title(node));
        let Some(body) = body.filter(|_| hide).map(|body| body.id()).or((!hide).then_some(title.id())) else {
            return Ok(Applied::NotApplicable);
        };
        let inside = tx.spans().iter().any(|span| span.0 == title.id());
        tx.set_attr(title.id(), key(ed_api::HIDDEN), hide.then_some(AttrValue::Bool(true)))?;
        if hide && inside {
            tx.place_caret(body, 0)?;
        }
    }
    for (attr, value) in changes {
        tx.set_attr(title.id(), attr, value)?;
    }
    strike_body(tx, &id)?;
    Ok(Applied::Yes)
}

/// The deepest clause inside a clause that is followed when marking what was left.
const DEEPEST: usize = 8;

/// Say on every block of text of a clause's body whether the clause was left — or stands in one
/// that was (`outer`): what strikes them out. A clause inside it is marked from its title down
/// by what it says of itself as well.
fn strike(tx: &mut Tx<'_>, id: &str, outer: bool, depth: usize) -> Result<(), CommandError> {
    let Some(title) = members(tx.doc(), id).into_iter().find(|node| is_title(node)) else {
        return Ok(());
    };
    let gone = outer || left(&title);
    let said = gone.then_some(AttrValue::Bool(true));
    let mut inside: Vec<Arc<str>> = Vec::new();
    for text in texts_of(tx.doc(), &body(tx.doc(), id)) {
        let other = clause_of(&text).filter(|named| &***named != id).cloned();
        // The blocks of a clause inside this one are that clause's to mark, after its title.
        if other.as_ref().is_some_and(|other| inside.contains(other)) {
            continue;
        }
        if text.attr(key(LEFT_OUT)) != said.as_ref() {
            tx.set_attr(text.id(), key(LEFT_OUT), said.clone())?;
        }
        if let Some(other) = other.filter(|_| is_title(&text)) {
            inside.push(other);
        }
    }
    for other in inside.iter().filter(|_| depth < DEEPEST) {
        strike(tx, other, gone, depth.saturating_add(1))?;
    }
    Ok(())
}

/// Mark the body of a clause as left or not, by its title and by whether the clause itself
/// stands in one that was left: for whoever wrote into a clause by other means than its commands.
///
/// # Errors
/// A block of the body cannot be marked.
pub fn strike_body(tx: &mut Tx<'_>, id: &str) -> Result<(), CommandError> {
    let title = members(tx.doc(), id).into_iter().find(|node| is_title(node));
    let outer = title.is_some_and(|title| flag(&title, LEFT_OUT) == Some(true));
    strike(tx, id, outer, 0)
}

/// The body of a clause, whole: what stands among its blocks after the title (`among`), then
/// the blocks that carry its name anywhere else. Nothing twice, and nothing that stands inside
/// something already there.
pub fn body(doc: &Document, id: &str) -> Vec<NodeId> {
    body_of(doc, &members(doc, id))
}

fn body_of(doc: &Document, blocks: &[Arc<Node>]) -> Vec<NodeId> {
    let mut found =
        blocks.iter().find(|node| is_title(node)).map_or_else(Vec::new, |title| among(doc, title));
    let within = |found: &[NodeId], node: NodeId| {
        let mut above = Some(node);
        while let Some(at) = above {
            if found.contains(&at) {
                return true;
            }
            above = doc.parent_of(at);
        }
        false
    };
    for named in blocks.iter().filter(|node| !is_title(node)) {
        if !within(&found, named.id()) {
            found.push(named.id());
        }
    }
    found
}

/// Take a block of a clause's body out of the document. A table goes alone: what is inside a
/// deleted table is not shown, and stays as it was for the step back.
fn take_out(tx: &mut Tx<'_>, id: NodeId) -> Result<(), CommandError> {
    if tx.doc().node(id).is_some_and(|node| matches!(node.body(), Body::Inline(_))) {
        tx.delete_node(id)?;
        return Ok(());
    }
    let mut elems = ed_api::base::IdRangeSet::new();
    elems.insert_id(id);
    let op = tx.fresh(1)?;
    tx.push(ed_api::model::Op::Delete { op, elems })?;
    Ok(())
}

/// Every block of text some blocks hold or are, in their order: a table's are those of its cells.
fn texts_of(doc: &Document, blocks: &[NodeId]) -> Vec<Arc<Node>> {
    let nodes = blocks.iter().filter_map(|id| doc.node(*id));
    let texts = nodes.flat_map(|node| ed_api::text_within(&node));
    texts.filter_map(|id| doc.node(id)).collect()
}

/// A table made where a clause's block stands before it is the clause's, and says so: it is
/// folded, left, removed and written out with the clause also where it is the last thing in it.
/// Only what the change itself made is claimed; a table that stood after a clause stays its own.
fn claim(tx: &mut Tx<'_>) -> Result<(), CommandError> {
    let ed_api::Touched::Nodes(touched) = tx.touched().clone() else {
        return Ok(());
    };
    for id in touched {
        let made = tx.before().node(id).is_none();
        let Some(node) = tx.doc().node(id).filter(|node| made && node.is_live()) else { continue };
        if !matches!(node.body(), Body::Grid(_)) || clause_of(&node).is_some() {
            continue;
        }
        let Some((holder, index)) = tx.doc().index_in_parent(id) else { continue };
        let Some(Body::Blocks(children)) = tx.doc().node(holder).map(|holder| holder.body().clone()) else {
            continue;
        };
        let before = children.iter().take(index).map(Child::node);
        let before = before.filter(|node| node.is_live() && !ed_api::is_hidden(node)).last().cloned();
        let Some(name) = before.as_ref().and_then(|node| clause_of(node)).cloned() else { continue };
        tx.set_attr(id, key(CLAUSE), Some(AttrValue::Str(Arc::clone(&name))))?;
        strike_body(tx, &name)?;
    }
    Ok(())
}

/// What stands in a clause's body among the blocks after its title, though it does not say so
/// itself: everything up to the last block that carries the clause's name — a table among them,
/// and a clause inside the clause — as the file for the old editor nests them in the clause's
/// body. A block of plain text, or another title of the same name, ends the clause before it.
pub fn among(doc: &Document, title: &Node) -> Vec<NodeId> {
    let id = clause_of(title);
    let Some((holder, index)) = doc.index_in_parent(title.id()) else {
        return Vec::new();
    };
    let Some(Body::Blocks(children)) = doc.node(holder).map(|holder| holder.body().clone()) else {
        return Vec::new();
    };
    let after = children.iter_from(index.saturating_add(1)).map(Child::node);
    let mut found = Vec::new();
    let after = after.filter(|node| node.is_live() && !ed_api::is_hidden(node));
    let mut reach = 0usize;
    for node in after {
        found.push(node.id());
        let text = matches!(node.body(), Body::Inline(_));
        match clause_of(node) {
            None if !text => {}
            None => break,
            Some(other) if Some(other) != id => {}
            Some(_) if is_title(node) => break,
            Some(_) => reach = found.len(),
        }
    }
    found.truncate(reach);
    found
}

/// What a view that folds a clause keeps of it and leaves out: the title stays, and the body
/// goes (`body`). A clause whose title is not shown cannot be folded: nothing of it would be
/// left to unfold it by.
fn fold(doc: &Document, id: &str) -> Option<ed_api::Fold> {
    let blocks = members(doc, id);
    let title = blocks.iter().find(|node| is_title(node)).filter(|title| !ed_api::is_hidden(title))?;
    Some(ed_api::Fold { shown: vec![title.id()], left_out: body(doc, id) })
}

/// The answer to `CLAUSES`.
fn told(doc: &Document, args: &Args) -> Vec<ed_api::Told> {
    let only = match args.get("id") {
        Some(AttrValue::Str(id)) => Some(id),
        _ => None,
    };
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    // Walk once for all clauses. The order is the order of their titles,
    // even when block names sort differently or a title is hidden.
    let mut names = Vec::new();
    let mut groups: BTreeMap<Arc<str>, Vec<Arc<Node>>> = BTreeMap::new();
    for block in ed_api::text_blocks_and(doc, &is_title) {
        let Some(id) = clause_of(&block).filter(|id| only.is_none_or(|only| only == *id)) else { continue };
        if is_title(&block) {
            names.push(Arc::clone(id));
        }
        groups.entry(Arc::clone(id)).or_default().push(block);
    }
    let mut found = Vec::with_capacity(names.len());
    for id in names {
        let Some(blocks) = groups.get(&id) else { continue };
        let Some(title) = blocks.iter().find(|node| is_title(node)) else { continue };
        // Every block of text of the body, those in the cells of a table among them too.
        let whole = body_of(doc, blocks);
        let inside: Vec<NodeId> = texts_of(doc, &whole).iter().map(|node| node.id()).collect();
        let body: Vec<String> = inside.iter().map(|node| doc.text(*node).unwrap_or_default()).collect();
        // Of those, the ones that stand in the body themselves and not in a cell.
        let inside: Vec<NodeId> = inside.into_iter().filter(|node| whole.contains(node)).collect();
        let mut said = Args::new()
            .with("id", AttrValue::Str(Arc::clone(&id)))
            .with("title", word(&doc.text(title.id()).unwrap_or_default()))
            .with("text", word(&body.join("\n")))
            .with("numbered", AttrValue::Bool(flag(title, NUMBERED) != Some(false)))
            .with("optional", AttrValue::Bool(flag(title, OPTIONAL) == Some(true)));
        // The first and the last block of text that stand in its body themselves: what lies
        // between them is picked with them. `PICK_CLAUSE_BODY` picks the body whole.
        if let (Some(first), Some(last)) = (inside.first(), inside.last()) {
            said = said.with("first", word(&first.to_string())).with("last", word(&last.to_string()));
        }
        if let Some(accepted) = flag(title, ACCEPTED) {
            said = said.with("accepted", AttrValue::Bool(accepted));
        }
        if ed_api::is_hidden(title) {
            said = said.with("hidden", AttrValue::Bool(true));
        }
        for (name, attr) in [("group", GROUP), ("variant", VARIANT), ("explanation", EXPLANATION)] {
            if let Some(AttrValue::Str(value)) = title.attr(key(attr)) {
                said = said.with(name, AttrValue::Str(Arc::clone(value)));
            }
        }
        // What the application keeps about the clause for itself, as it wrote it: the other
        // wordings of the library's clause among it.
        if let Some(AttrValue::Str(data)) = title.attr(key(DATA)) {
            said = said.with("data", AttrValue::Str(Arc::clone(data)));
        }
        found.push(ed_api::Told { object: false, said, at: Some((title.id(), 0)), of: None });
    }
    found
}

/// Make a block's text be `text`, in the look the block's text starts in. Nothing where it is so.
fn rewrite(tx: &mut Tx<'_>, block: NodeId, text: &str) -> Result<(), CommandError> {
    let old = tx.doc().text(block).unwrap_or_default();
    if old == text {
        return Ok(());
    }
    if let Some(length) = tx.doc().text_len(block).filter(|length| *length > 0) {
        tx.delete_text(block, 0, length)?;
    }
    if !text.is_empty() {
        tx.insert_text(block, 0, text, ed_api::model::TextProps::Inherit)?;
    }
    Ok(())
}

fn set_wording(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let bad = |name: &str| CommandError::BadArg(Arc::from(name));
    let lines_only = |text: &str| text.chars().all(|c| !c.is_control() || c == '\n');
    let body = args.str("text")?;
    if body.len() > LONGEST_WORDING || !lines_only(body) || body.contains('\u{FFFC}') {
        return Err(bad("text"));
    }
    let heading = match args.get("title") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(title)) if plain(title, LONGEST_DATA) && !title.contains('\u{FFFC}') => {
            Some(title)
        }
        Some(_) => return Err(bad("title")),
    };
    let variant = match args.get("variant") {
        None => None,
        Some(AttrValue::Null) => Some(None),
        Some(AttrValue::Str(name)) if name.is_empty() => Some(None),
        Some(AttrValue::Str(name)) if plain(name, LONGEST_ID) => Some(Some(AttrValue::Str(Arc::clone(name)))),
        Some(_) => return Err(bad("variant")),
    };
    let Some(id) = target(tx, args)? else {
        return Ok(Applied::NotApplicable);
    };
    let blocks = members(tx.doc(), &id);
    let Some(title) = blocks.iter().find(|node| is_title(node)).map(|node| node.id()) else {
        return Ok(Applied::NotApplicable);
    };
    if let Some(words) = heading {
        rewrite(tx, title, words)?;
    }
    if let Some(variant) = variant {
        tx.set_attr(title, key(VARIANT), variant)?;
    }
    // What the body holds besides the clause's own blocks of text — a table among them, a clause
    // inside it — is of the old wording, and goes with it.
    let own = |node: &NodeId| {
        let found = tx.doc().node(*node);
        found.is_some_and(|node| matches!(node.body(), Body::Inline(_)) && clause_of(&node) == Some(&id))
    };
    let (old, other): (Vec<NodeId>, Vec<NodeId>) = self::body(tx.doc(), &id).into_iter().partition(own);
    for node in other {
        take_out(tx, node)?;
    }
    // Each line of the new wording takes the place of a block of the old; blocks that are left
    // over go, lines that are left over are new blocks after the last.
    let plain_kind = kind_id(&Name::new(paragraph::NODE));
    let name = Some(AttrValue::Str(Arc::clone(&id)));
    let mut last = title;
    let mut lines = body.split('\n');
    let mut kept = old.iter();
    loop {
        match (lines.next(), kept.next()) {
            (Some(line), Some(block)) => {
                rewrite(tx, *block, line)?;
                last = *block;
            }
            (Some(line), None) => {
                let made = tx.insert_node(plain_kind, NodePos::After(last))?;
                tx.set_attr(made, key(CLAUSE), name.clone())?;
                rewrite(tx, made, line)?;
                last = made;
            }
            (None, Some(block)) => {
                tx.delete_node(*block)?;
            }
            (None, None) => break,
        }
    }
    strike_body(tx, &id)?;
    tx.place_caret(title, 0)?;
    Ok(Applied::Yes)
}

const OF_TITLE: [&str; 7] = [NUMBERED, OPTIONAL, ACCEPTED, GROUP, VARIANT, DATA, EXPLANATION];

fn pick_body(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    use ed_api::model::Side;
    let Some(id) = target(tx, args)? else {
        return Ok(Applied::NotApplicable);
    };
    let doc = tx.doc();
    let whole = body(doc, &id);
    let (Some(first), Some(last)) = (whole.first().and_then(|id| doc.node(*id)), whole.last().copied())
    else {
        return Ok(Applied::NotApplicable);
    };
    let is_text = |node: &Node| matches!(node.body(), Body::Inline(_));
    let title = members(doc, &id).into_iter().find(|node| is_title(node) && !ed_api::is_hidden(node));
    // Before a table that stands first: the end of the title, or else the table's first words.
    let anchor = match title.filter(|_| !is_text(&first)) {
        Some(title) => doc.anchor_at(title.id(), doc.text_len(title.id()).unwrap_or(0), Side::After),
        None => ed_api::text_within(&first).first().and_then(|text| doc.anchor_at(*text, 0, Side::Before)),
    };
    // After a table that stands last: the start of the block of text after it, or else the
    // end of the table's last words.
    let inside = doc.node(last).and_then(|node| ed_api::text_within(&node).last().copied());
    let order = ed_api::text_nodes(doc);
    let next = inside.and_then(|text| order.iter().skip_while(|found| **found != text).nth(1).copied());
    let head = match next.filter(|_| doc.node(last).is_some_and(|node| !is_text(&node))) {
        Some(next) => doc.anchor_at(next, 0, Side::Before),
        None => inside.and_then(|text| doc.anchor_at(text, doc.text_len(text).unwrap_or(0), Side::After)),
    };
    let (Some(anchor), Some(head)) = (anchor, head) else {
        return Ok(Applied::NotApplicable);
    };
    tx.select(Some(ed_api::Selection { anchor, head }));
    Ok(Applied::Yes)
}

fn unwrap(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let Some(id) = target(tx, args)? else {
        return Ok(Applied::NotApplicable);
    };
    let blocks = members(tx.doc(), &id);
    // Nothing of the body is marked as left any more; what a clause inside it says of itself
    // is said again afterwards.
    let whole = body(tx.doc(), &id);
    let texts = texts_of(tx.doc(), &whole);
    for text in &texts {
        if text.attr(key(LEFT_OUT)).is_some() {
            tx.set_attr(text.id(), key(LEFT_OUT), None)?;
        }
    }
    // A table that said the clause is an ordinary table again.
    let held: Vec<Arc<Node>> = whole.iter().filter_map(|node| tx.doc().node(*node)).collect();
    for node in held {
        if clause_of(&node) == Some(&id) {
            tx.set_attr(node.id(), key(CLAUSE), None)?;
        }
    }
    for block in &blocks {
        tx.set_attr(block.id(), key(CLAUSE), None)?;
        tx.set_attr(block.id(), key(LEFT_OUT), None)?;
        if is_title(block) {
            tx.set_kind(block.id(), kind_id(&Name::new(paragraph::NODE)))?;
            for name in OF_TITLE {
                tx.set_attr(block.id(), key(name), None)?;
            }
            // A title that was hidden is a paragraph like the others again, and seen.
            tx.set_attr(block.id(), key(ed_api::HIDDEN), None)?;
        }
    }
    let inside = texts.iter().filter(|text| is_title(text)).filter_map(|title| clause_of(title).cloned());
    for other in inside.filter(|other| **other != *id).collect::<Vec<_>>() {
        strike(tx, &other, false, 1)?;
    }
    Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
}

fn remove(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let Some(id) = target(tx, args)? else {
        return Ok(Applied::NotApplicable);
    };
    // The title and the whole body: the tables among its blocks and a clause inside it too.
    let blocks = members(tx.doc(), &id);
    let whole = body(tx.doc(), &id);
    for block in blocks.iter().filter(|node| is_title(node)) {
        tx.delete_node(block.id())?;
    }
    for node in whole {
        take_out(tx, node)?;
    }
    Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
}

/// A new block asked for in a title: the title is not cut in two; the caret goes to a new first block of
/// the clause.
fn leave_title(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    let Some((node, from, to)) = tx.span() else {
        return Ok(Applied::NotApplicable);
    };
    let in_title = tx.doc().node(node).is_some_and(|node| is_title(&node));
    let Some(end) = tx.doc().text_len(node).filter(|_| in_title && from == to) else {
        return Ok(Applied::NotApplicable);
    };
    let new = tx.split(node, end)?;
    tx.set_kind(new, kind_id(&Name::new(paragraph::NODE)))?;
    for name in OF_TITLE {
        tx.set_attr(new, key(name), None)?;
    }
    tx.place_caret(new, 0)?;
    Ok(Applied::Yes)
}

/// The erase key in a title that holds nothing: a clause with nothing in it at all goes; one with
/// words in it stays as those words, a clause no longer.
fn erase_title(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    let Some((node, 0, 0)) = tx.span() else {
        return Ok(Applied::NotApplicable);
    };
    let empty = |block: &Node| tx.doc().text_len(block.id()) == Some(0);
    let Some(title) = tx.doc().node(node).filter(|found| is_title(found) && empty(found)) else {
        return Ok(Applied::NotApplicable);
    };
    let Some(id) = clause_of(&title).cloned() else {
        return Ok(Applied::NotApplicable);
    };
    let bare = members(tx.doc(), &id).iter().all(|block| empty(block));
    let said = Args::new().with("id", AttrValue::Str(id));
    if bare { remove(tx, &said) } else { unwrap(tx, &said) }
}

impl Plugin for Clause {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(paragraph::ID), Name::new(editing::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let title = Name::new(TITLE);
        let groups = vec![Name::new(paragraph::BLOCK), Name::new(paragraph::TEXT_BLOCK)];
        r.node(NodeSpec { name: title.clone(), content: Content::Text, groups })?;
        // Blocks of text say their clause; so does a table that stands in one.
        let blocks = Scope::Only(vec![Name::new(paragraph::TEXT_BLOCK)]);
        r.attr(AttrSpec { name: Name::new(CLAUSE), value: ValueType::Str, on: Scope::Everywhere })?;
        r.attr(AttrSpec { name: Name::new(LEFT_OUT), value: ValueType::Bool, on: blocks })?;
        let on = || Scope::Only(vec![title.clone()]);
        for name in [NUMBERED, OPTIONAL, ACCEPTED] {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Bool, on: on() })?;
        }
        for name in [GROUP, VARIANT, DATA, EXPLANATION] {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Str, on: on() })?;
        }
        for name in OF_TITLE {
            r.stays_at_split(&Name::new(name));
        }
        let keep = Keep { with_next: true, ..Keep::default() };
        let rules = Rules { keep, space_before: Au::points(12), space_after: Au::points(1) };
        r.text_layout(&title, title_look(), BlockStyle { rules, ..BlockStyle::default() })?;
        // A title's number stands in room of its own before the title's text.
        r.block_style(|node, style| {
            if is_title(node) && counted(node) {
                style.indent_start = style.indent_start.plus(NUMBER_ROOM);
            }
        });
        // The title of a clause that was left is struck out, and so is every block of text of
        // its body: its own, those in a table of it, those of a clause inside it.
        r.node_text_style(|node, style| {
            if (is_title(node) && left(node)) || flag(node, LEFT_OUT) == Some(true) {
                style.strike = true;
                style.color = LEFT;
            }
        });
        r.labels(labels);
        r.carries(carried);
        // A clause's title is a title under the document's own: the second level of an outline.
        r.title(|node| is_title(node).then_some(2));
        r.followed_by(&title, &Name::new(paragraph::NODE));
        r.command(&Name::new(INSERT_CLAUSE), insert)?;
        r.command(&Name::new(SET_CLAUSE), set)?;
        r.command(&Name::new(UNWRAP_CLAUSE), unwrap)?;
        r.command(&Name::new(REMOVE_CLAUSE), remove)?;
        r.command(&Name::new(SET_CLAUSE_WORDING), set_wording)?;
        r.command(&Name::new(PICK_CLAUSE_BODY), pick_body)?;
        r.answer(&Name::new(CLAUSES), told)?;
        r.folds(fold);
        r.normaliser(0, claim);
        r.before(&Name::new(editing::SPLIT_BLOCK), |tx, _| leave_title(tx));
        r.before(&Name::new(editing::DELETE_BACKWARD), |tx, _| erase_title(tx));
        Ok(())
    }
}
