//! Clauses: the numbered parts of a contract. A clause is a title and the blocks after it that say they
//! belong to it; nothing holds them but the name of the clause each one carries, as the items of a list
//! are blocks that say their list. The number before a title is counted, never stored.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::display::Color;
use ed_api::inline::{BlockStyle, TextStyle};
use ed_api::layout::{Keep, Rules};
use ed_api::model::{AttrKey, AttrValue, Document, Node, NodeId, NodePos};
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
pub const CLAUSE: &str = "clause";
/// On the title: `false` for a clause that is not counted and has no number.
pub const NUMBERED: &str = "clause-numbered";
/// On the title: the reader may take the clause or leave it.
pub const OPTIONAL: &str = "clause-optional";
/// On the title of a clause that may be left: `true` once taken, `false` once left.
pub const ACCEPTED: &str = "clause-accepted";
/// On the blocks of a clause that was left, its title aside: `true`, so that they are struck out
/// as the title is. Kept in step with the title by the commands about clauses.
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
    attr_key(&Name::new(name))
}

fn is_title(node: &Node) -> bool {
    node.kind() == kind_id(&Name::new(TITLE))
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
    flag(title, NUMBERED) != Some(false) && !left(title)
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

/// Make clauses of blocks that were brought, in their order, each with what it was carried as
/// (`carried`, read back) or nothing. A paragraph carried as a title starts a clause with a name
/// of its own; the blocks after it carried as of the same clause are its body. A block that is in
/// a clause already — brought into one — stays that clause's, and one whose title was not brought
/// stays plain.
///
/// # Errors
/// Something a title says of its clause makes no sense.
pub fn bring(tx: &mut Tx<'_>, brought: &[(NodeId, Option<Args>)]) -> Result<(), CommandError> {
    let (title_kind, plain_kind) = (kind_id(&Name::new(TITLE)), kind_id(&Name::new(paragraph::NODE)));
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
            if found.kind() != plain_kind {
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

/// Say on every block of a clause, its title aside, whether the clause was left: what strikes
/// them out.
fn strike_body(tx: &mut Tx<'_>, id: &str) -> Result<(), CommandError> {
    let blocks = members(tx.doc(), id);
    let gone = blocks.iter().find(|node| is_title(node)).is_some_and(|title| left(title));
    let said = gone.then_some(AttrValue::Bool(true));
    for block in blocks.iter().filter(|node| !is_title(node)) {
        if block.attr(key(LEFT_OUT)) != said.as_ref() {
            tx.set_attr(block.id(), key(LEFT_OUT), said.clone())?;
        }
    }
    Ok(())
}

/// What a view that folds a clause keeps of it and leaves out: the title stays, the blocks of the
/// body go. A clause whose title is not shown cannot be folded: nothing of it would be left to
/// unfold it by.
fn fold(doc: &Document, id: &str) -> Option<ed_api::Fold> {
    let blocks = members(doc, id);
    let title = blocks.iter().find(|node| is_title(node)).filter(|title| !ed_api::is_hidden(title))?;
    let body = blocks.iter().filter(|node| !is_title(node)).map(|node| node.id());
    Some(ed_api::Fold { shown: vec![title.id()], left_out: body.collect() })
}

/// The answer to `CLAUSES`.
fn told(doc: &Document, args: &Args) -> Vec<ed_api::Told> {
    let only = match args.get("id") {
        Some(AttrValue::Str(id)) => Some(id),
        _ => None,
    };
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let mut found = Vec::new();
    for id in clauses(doc).into_iter().filter(|id| only.is_none_or(|only| only == id)) {
        let blocks = members(doc, &id);
        let Some(title) = blocks.iter().find(|node| is_title(node)) else { continue };
        let body: Vec<String> = blocks
            .iter()
            .filter(|node| !is_title(node))
            .map(|node| doc.text(node.id()).unwrap_or_default())
            .collect();
        let mut said = Args::new()
            .with("id", AttrValue::Str(Arc::clone(&id)))
            .with("title", word(&doc.text(title.id()).unwrap_or_default()))
            .with("text", word(&body.join("\n")))
            .with("numbered", AttrValue::Bool(flag(title, NUMBERED) != Some(false)))
            .with("optional", AttrValue::Bool(flag(title, OPTIONAL) == Some(true)));
        // The blocks of its body, the first and the last: what picks the body whole, to read it
        // with its looks.
        let inside: Vec<_> = blocks.iter().filter(|node| !is_title(node)).map(|node| node.id()).collect();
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
        found.push(ed_api::Told { said, at: Some((title.id(), 0)), of: None });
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
    // Each line of the new wording takes the place of a block of the old; blocks that are left
    // over go, lines that are left over are new blocks after the last.
    let old: Vec<NodeId> = blocks.iter().filter(|node| !is_title(node)).map(|node| node.id()).collect();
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

fn unwrap(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let Some(id) = target(tx, args)? else {
        return Ok(Applied::NotApplicable);
    };
    let blocks = members(tx.doc(), &id);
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
    Ok(if blocks.is_empty() { Applied::NotApplicable } else { Applied::Yes })
}

fn remove(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let Some(id) = target(tx, args)? else {
        return Ok(Applied::NotApplicable);
    };
    let blocks = members(tx.doc(), &id);
    for block in &blocks {
        tx.delete_node(block.id())?;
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
        let blocks = Scope::Only(vec![Name::new(paragraph::TEXT_BLOCK)]);
        r.attr(AttrSpec { name: Name::new(CLAUSE), value: ValueType::Str, on: blocks.clone() })?;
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
        let text = TextStyle { bold: true, size: Au::points(14), ..TextStyle::default() };
        let keep = Keep { with_next: true, ..Keep::default() };
        let rules = Rules { keep, space_before: Au::points(12), space_after: Au::points(6) };
        r.text_layout(&title, text, BlockStyle { rules, ..BlockStyle::default() })?;
        // A title's number stands in room of its own before the title's text.
        r.block_style(|node, style| {
            if is_title(node) && counted(node) {
                style.indent_start = style.indent_start.plus(NUMBER_ROOM);
            }
        });
        // The title of a clause that was left is struck out, and so are its blocks.
        r.node_text_style(|node, style| {
            let body = !is_title(node) && flag(node, LEFT_OUT) == Some(true) && clause_of(node).is_some();
            if (is_title(node) && left(node)) || body {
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
        r.answer(&Name::new(CLAUSES), told)?;
        r.folds(fold);
        r.before(&Name::new(editing::SPLIT_BLOCK), |tx, _| leave_title(tx));
        r.before(&Name::new(editing::DELETE_BACKWARD), |tx, _| erase_title(tx));
        Ok(())
    }
}
