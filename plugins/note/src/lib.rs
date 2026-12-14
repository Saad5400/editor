//! Notes: a small number in the text, and under that number, at the end of the document, what is
//! said about the place. A note is one character of text that says which note it is, and one or
//! more paragraphs at the document's end that say they are that note's. Their numbers are counted
//! in the order the text reads and kept on the characters; the paragraphs stand in that order.

use std::collections::BTreeSet;
use std::sync::Arc;

use ed_api::base::Au;
use ed_api::display::Color;
use ed_api::inline::{Object, Shown, TextStyle};
use ed_api::model::{
    AttrKey, AttrValue, Body, Child, Document, Node, NodeId, NodePos, Op, PropKey, Props, TextProps,
};
use ed_api::{
    Applied, Args, AttrSpec, CommandError, Name, Plugin, PropSpec, RegisterError, Registrar, Scope, Told,
    Touched, Tx, ValueType, attr_key, kind_id, prop_key,
};
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "note";
/// On the character that stands for a note in the text: the note's name.
pub const NOTE: &str = "note";
/// On that character: the note's number, counted in the order the text reads. Kept by the plugin.
pub const NUMBER: &str = "note-number";
/// On a paragraph at the document's end: the name of the note it says.
pub const OF: &str = "note-of";
/// Put a note in at the caret: its number in the text and a paragraph for it at the document's end,
/// holding `text` if said. The caret goes into that paragraph where there is nothing in it yet.
pub const INSERT_NOTE: &str = "insert-note";
/// Take a note away, number and paragraphs: the one named `id`, or the one the caret stands in or
/// has picked.
pub const REMOVE_NOTE: &str = "remove-note";
/// The notes of the document in the order the text reads: `id`, `number`, `text`, and where the
/// number stands.
pub const NOTES: &str = "notes";

/// On the document: where the words of its notes stand. `foot`: each note at the foot of the
/// page its number is on; said nothing, all of them after the document's last block.
pub const PLACE: &str = "notes-at";
pub const FOOT: &str = "foot";
/// Say where the notes stand: `value` `foot`, or nothing for the document's end.
pub const SET_NOTES_PLACE: &str = "set-notes-place";
/// The kind of the node that is the document, which says where its notes stand.
const DOCUMENT: &str = "doc";

/// The character that stands for a note.
pub const OBJECT: char = '\u{FFFC}';
/// How far a note's paragraphs start in from the edge, for its number to stand before them.
pub const ROOM: Au = Au::points(18);
const LONGEST: usize = 4000;

#[derive(Clone, Copy, Debug, Default)]
pub struct Note;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Note)
}

fn name_key() -> PropKey {
    prop_key(&Name::new(NOTE), false)
}

fn number_key() -> PropKey {
    prop_key(&Name::new(NUMBER), false)
}

fn of_key() -> AttrKey {
    static KEY: std::sync::LazyLock<AttrKey> = std::sync::LazyLock::new(|| attr_key(&Name::new(OF)));
    *KEY
}

/// The note a paragraph says it is of.
pub fn of(node: &Node) -> Option<&Arc<str>> {
    match node.attr(of_key()) {
        Some(AttrValue::Str(id)) if !id.is_empty() => Some(id),
        _ => None,
    }
}

fn named(props: &Props) -> Option<&Arc<str>> {
    match props.get(name_key()) {
        Some(AttrValue::Str(id)) if !id.is_empty() => Some(id),
        _ => None,
    }
}

/// Whether the document says its notes stand at the foot of pages.
pub fn at_foot(doc: &Document) -> bool {
    matches!(doc.root().attr(attr_key(&Name::new(PLACE))), Some(AttrValue::Str(said)) if &**said == FOOT)
}

/// A place in the text where a note's number stands.
struct Mark {
    id: Arc<str>,
    node: NodeId,
    at: u64,
    number: Option<i64>,
}

/// The numbers of the notes in the order the text reads. A number that stands in a note's own
/// paragraph is none: a note has no notes.
fn marks(doc: &Document) -> Vec<Mark> {
    let mut found = Vec::new();
    for holder in ed_api::text_blocks(doc).into_iter().filter(|holder| of(holder).is_none()) {
        let node = holder.id();
        let Body::Inline(runs) = holder.body() else { continue };
        let mut at = 0_u64;
        for run in runs.iter().filter(|run| run.is_live()) {
            let long = u64::try_from(run.text().encode_utf16().count()).unwrap_or(u64::MAX);
            if let Some(id) = named(run.props()) {
                let number = match run.props().get(number_key()) {
                    Some(AttrValue::Int(number)) => Some(*number),
                    _ => None,
                };
                // Characters side by side with one look are one run: each is a note's number.
                for step in 0..long {
                    found.push(Mark { id: Arc::clone(id), node, at: at.saturating_add(step), number });
                }
            }
            at = at.saturating_add(long);
        }
    }
    found
}

/// The paragraphs that say they are notes', in the order they stand under the root.
fn said(doc: &Document) -> Vec<(NodeId, Arc<str>)> {
    let Body::Blocks(children) = doc.root().body() else {
        return Vec::new();
    };
    let live = children.iter().map(Child::node).filter(|child| child.is_live());
    live.filter_map(|child| of(child).map(|id| (child.id(), Arc::clone(id)))).collect()
}

/// The last thing under the root that is shown: what a new note's paragraph goes after.
fn last(doc: &Document) -> Option<NodeId> {
    let Body::Blocks(children) = doc.root().body() else {
        return None;
    };
    children.iter().map(Child::node).filter(|child| child.is_live()).last().map(|child| child.id())
}

fn look(props: &Props, style: &mut TextStyle) {
    if named(props).is_none() {
        return;
    }
    let number = match props.get(number_key()) {
        Some(AttrValue::Int(number)) if *number > 0 => number.to_string(),
        _ => String::from("*"),
    };
    // Two thirds as large as the text it stands in, a third of its line up.
    let whole = style.size.0;
    style.rise = Au(whole.div_euclid(3));
    style.size = Au(whole.saturating_mul(2).div_euclid(3));
    style.object = Some(Object {
        shown: Shown::Mark(Arc::from(number)),
        width: Au(1),
        height: Au(1),
        float: None,
        page_relative: false,
        sheet_index: None,
        wrap: false,
        clear: false,
        behind: false,
        said: None,
        // Copied, it says which note it was: put in again in the same document it has that note's words.
        carried: named(props).map(|id| {
            Arc::from(ed_api::carried::write(INSERT_NOTE, &[("from", AttrValue::Str(Arc::clone(id)))]))
        }),
        middle: false,
    });
}

fn words(args: &Args) -> Result<Option<Arc<str>>, CommandError> {
    match args.get("text") {
        None | Some(AttrValue::Null) => Ok(None),
        Some(AttrValue::Str(text)) if text.is_empty() => Ok(None),
        Some(AttrValue::Str(text)) if text.len() <= LONGEST && !text.chars().any(char::is_control) => {
            Ok(Some(Arc::clone(text)))
        }
        Some(_) => Err(CommandError::BadArg(Arc::from("text"))),
    }
}

fn insert(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let text = words(args)?;
    // A note that was copied says which it was: its words are the new one's, where it is still here.
    let text = text.or_else(|| match args.get("from") {
        Some(AttrValue::Str(from)) => {
            let lines: Vec<String> = said(tx.doc())
                .into_iter()
                .filter(|(_, of)| of == from)
                .filter_map(|(node, _)| tx.doc().text(node))
                .collect();
            let all: String = lines.join(" ").chars().filter(|c| !c.is_control()).take(LONGEST / 4).collect();
            Some(Arc::from(all)).filter(|all: &Arc<str>| !all.is_empty())
        }
        _ => None,
    });
    let Some((node, at)) = tx.head() else {
        return Ok(Applied::NotApplicable);
    };
    // No note in a note, and none where no text is.
    if tx.doc().node(node).is_none_or(|here| of(&here).is_some()) {
        return Ok(Applied::NotApplicable);
    }
    let first = tx.fresh(1)?;
    let id: Arc<str> = Arc::from(format!("n{}-{}", first.actor().get(), first.counter()));
    let beside = tx.doc().inherited_at(node, at).unwrap_or_default();
    let props = beside.with(&[(name_key(), Some(AttrValue::Str(Arc::clone(&id))))]);
    let mut sign = [0; 4];
    tx.insert_text(node, at, OBJECT.encode_utf8(&mut sign), TextProps::Set(props))?;
    let Some(after) = last(tx.doc()) else {
        return Ok(Applied::NotApplicable);
    };
    let para = tx.insert_node(kind_id(&Name::new(paragraph::NODE)), NodePos::After(after))?;
    tx.set_attr(para, of_key(), Some(AttrValue::Str(id)))?;
    match text {
        Some(text) => {
            tx.insert_text(para, 0, &text, TextProps::Set(Props::default()))?;
            tx.place_caret(node, at.saturating_add(1))?;
        }
        None => tx.place_caret(para, 0)?,
    }
    Ok(Applied::Yes)
}

/// The note a command is about: the one named, the one whose paragraph the caret is in, or the
/// one whose number is picked or stands before the caret.
fn target(tx: &Tx<'_>, args: &Args) -> Result<Option<Arc<str>>, CommandError> {
    match args.get("id") {
        Some(AttrValue::Str(id)) if !id.is_empty() => return Ok(Some(Arc::clone(id))),
        None | Some(AttrValue::Null) => {}
        Some(_) => return Err(CommandError::BadArg(Arc::from("id"))),
    }
    let Some((node, from, to)) = tx.span() else {
        return Ok(None);
    };
    if let Some(id) = tx.doc().node(node).and_then(|here| of(&here).cloned()) {
        return Ok(Some(id));
    }
    let before = if from == to { from.saturating_sub(1) } else { from };
    let found = marks(tx.doc()).into_iter().find(|mark| mark.node == node && mark.at == before);
    Ok(found.map(|mark| mark.id))
}

fn remove(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let Some(id) = target(tx, args)? else {
        return Ok(Applied::NotApplicable);
    };
    let found: Vec<(NodeId, u64)> =
        marks(tx.doc()).into_iter().filter(|mark| mark.id == id).map(|mark| (mark.node, mark.at)).collect();
    // The last first, so that the places before it stay where they are.
    for (node, at) in found.iter().rev() {
        tx.delete_text(*node, *at, at.saturating_add(1))?;
    }
    // Its paragraphs go with it: a paragraph of a note that has no sign is taken away as the
    // notes are mended.
    if found.is_empty() {
        return Ok(Applied::NotApplicable);
    }
    // A caret that stood in what went goes to the text nearest it.
    if let Some((node, at)) = found.first() {
        tx.place_caret(*node, *at)?;
    }
    Ok(Applied::Yes)
}

/// Whether a change may have touched a note: a block that holds a note's number, or is a note's
/// paragraph, now or before the change.
fn concerned(tx: &Tx<'_>) -> bool {
    let holds = |doc: &Document, id: NodeId| {
        doc.node(id).is_some_and(|node| {
            of(&node).is_some()
                || match node.body() {
                    Body::Inline(runs) => runs.iter().any(|run| named(run.props()).is_some()),
                    _ => false,
                }
        })
    };
    match tx.touched() {
        Touched::All => true,
        Touched::Nodes(nodes) => nodes.iter().any(|id| holds(tx.doc(), *id) || holds(tx.before(), *id)),
    }
}

/// Keep the notes as they must be: every number in the text has its paragraphs and every such
/// paragraph its number; a name met twice — a number copied — is a note of its own from the second
/// on; the paragraphs stand at the document's end in the order of their numbers; the numbers count
/// from one in the order the text reads.
fn mend(tx: &mut Tx<'_>) -> Result<(), CommandError> {
    if !concerned(tx) {
        return Ok(());
    }
    let mut seen: BTreeSet<Arc<str>> = BTreeSet::new();
    let mut order: Vec<Arc<str>> = Vec::new();
    for mark in marks(tx.doc()) {
        let mut id = mark.id;
        if seen.contains(&id) {
            let first = tx.fresh(1)?;
            id = Arc::from(format!("n{}-{}", first.actor().get(), first.counter()));
            let named = vec![(name_key(), Some(AttrValue::Str(Arc::clone(&id))))];
            tx.set_props(mark.node, mark.at, mark.at.saturating_add(1), named)?;
        }
        seen.insert(Arc::clone(&id));
        let number = i64::try_from(order.len()).unwrap_or(i64::MAX).saturating_add(1);
        if mark.number != Some(number) {
            let counted = vec![(number_key(), Some(AttrValue::Int(number)))];
            tx.set_props(mark.node, mark.at, mark.at.saturating_add(1), counted)?;
        }
        order.push(id);
    }
    // Paragraphs of a note whose number is gone go with it.
    for (node, id) in said(tx.doc()) {
        if !seen.contains(&id) {
            tx.delete_node(node)?;
        }
    }
    // A number without a paragraph is given an empty one.
    let plain = kind_id(&Name::new(paragraph::NODE));
    for id in &order {
        if !said(tx.doc()).iter().any(|(_, of)| of == id) {
            let Some(after) = last(tx.doc()) else { continue };
            let para = tx.insert_node(plain, NodePos::After(after))?;
            tx.set_attr(para, of_key(), Some(AttrValue::Str(Arc::clone(id))))?;
        }
    }
    // They stand last under the root, note after note in the order of the numbers, each note's
    // own in the order they are in.
    let now = said(tx.doc());
    let mut wanted: Vec<NodeId> = Vec::new();
    for id in &order {
        wanted.extend(now.iter().filter(|(_, of)| of == id).map(|(node, _)| *node));
    }
    let Body::Blocks(children) = tx.doc().root().body() else {
        return Ok(());
    };
    let live: Vec<NodeId> =
        children.iter().map(Child::node).filter(|child| child.is_live()).map(|child| child.id()).collect();
    let tail = live.get(live.len().saturating_sub(wanted.len())..).unwrap_or(&[]);
    if tail != wanted.as_slice() {
        for node in wanted {
            let Some(after) = last(tx.doc()).filter(|after| *after != node) else { continue };
            tx.push(Op::Move { node, pos: NodePos::After(after) })?;
        }
    }
    Ok(())
}

fn told(doc: &Document, _: &Args) -> Vec<Told> {
    let paragraphs = said(doc);
    let mut found = Vec::new();
    for (number, mark) in marks(doc).into_iter().enumerate() {
        let lines: Vec<String> = paragraphs
            .iter()
            .filter(|(_, of)| *of == mark.id)
            .filter_map(|(node, _)| doc.text(*node))
            .collect();
        let said = Args::new()
            .with("id", AttrValue::Str(Arc::clone(&mark.id)))
            .with("number", AttrValue::Int(i64::try_from(number).unwrap_or(i64::MAX).saturating_add(1)))
            .with("text", AttrValue::Str(Arc::from(lines.join("\n"))));
        found.push(Told { object: true, said, at: Some((mark.node, mark.at)), of: None });
    }
    found
}

impl Plugin for Note {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(paragraph::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        // Text typed beside a note's number is no note.
        let spec = |name: &str, value| PropSpec {
            name: Name::new(name),
            value,
            inherits: false,
            on: Scope::Everywhere,
        };
        r.prop(spec(NOTE, ValueType::Str))?;
        r.prop(spec(NUMBER, ValueType::Int))?;
        let on = Scope::Only(vec![Name::new(paragraph::TEXT_BLOCK)]);
        r.attr(AttrSpec { name: Name::new(OF), value: ValueType::Str, on })?;
        r.text_style(look);
        // A note's paragraphs start in from the edge, and the first of each has the note's number
        // before it.
        r.block_style(|node, style| {
            if of(node).is_some() {
                style.indent_start = style.indent_start.plus(ROOM);
            }
        });
        r.labels(|children| {
            let mut number = 0_u64;
            let mut before: Option<&Arc<str>> = None;
            children
                .iter()
                .map(|child| {
                    let id = of(child)?;
                    let first = before != Some(id);
                    before = Some(id);
                    first.then(|| {
                        number = number.saturating_add(1);
                        Arc::from(format!("{number}"))
                    })
                })
                .collect()
        });
        let whole = Scope::Only(vec![Name::new(DOCUMENT)]);
        r.attr(AttrSpec { name: Name::new(PLACE), value: ValueType::Str, on: whole })?;
        r.command(&Name::new(SET_NOTES_PLACE), |tx, args| {
            let value = match args.get("value") {
                None | Some(AttrValue::Null) => None,
                Some(AttrValue::Str(said)) if &**said == FOOT => Some(AttrValue::Str(Arc::clone(said))),
                Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
            };
            let root = tx.doc().root();
            if at_foot(tx.doc()) == value.is_some() {
                return Ok(Applied::NotApplicable);
            }
            let id = root.id();
            tx.set_attr(id, attr_key(&Name::new(PLACE)), value)?;
            Ok(Applied::Yes)
        })?;
        // At the foot of pages, the words of each note stand under the page its number is on.
        r.asides(|doc| {
            if !at_foot(doc) {
                return Vec::new();
            }
            let Body::Blocks(children) = doc.root().body() else {
                return Vec::new();
            };
            let mut seen: Vec<Arc<str>> = Vec::new();
            let mut found = Vec::new();
            for mark in marks(doc) {
                if seen.contains(&mark.id) {
                    continue;
                }
                let nodes: Vec<Arc<Node>> = children
                    .iter()
                    .map(ed_api::model::Child::node)
                    .filter(|node| node.is_live() && of(node) == Some(&mark.id))
                    .map(Arc::clone)
                    .collect();
                seen.push(Arc::clone(&mark.id));
                if !nodes.is_empty() {
                    found.push(ed_api::layout::Aside { at: (mark.node, mark.at), nodes });
                }
            }
            found
        });
        r.command(&Name::new(INSERT_NOTE), insert)?;
        r.command(&Name::new(REMOVE_NOTE), remove)?;
        r.answer(&Name::new(NOTES), told)?;
        r.normaliser(0, mend);
        Ok(())
    }
}

/// The colour behind a note's number: none.
pub const BEHIND: Color = Color(0);
