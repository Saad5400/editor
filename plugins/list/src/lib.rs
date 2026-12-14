//! Lists: any block of text can be an item, marked with a sign or numbered after the items before it.
//!
//! An item is not a node of its own and items are not nested: a block carries the kind of list it is in
//! and how deep, as contracts written in a word processor do. The numbers are worked out from the blocks
//! in order and stored nowhere.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::inline::{Counted, Listed};
use ed_api::model::{AttrKey, AttrValue, Body, Document, Node, NodeId};
use ed_api::{
    Applied, Args, AttrSpec, CommandError, Name, Plugin, RegisterError, Registrar, Scope, Tx, ValueType,
    attr_key,
};
use ed_plugin_editing as editing;
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "list";
/// The kind of list a block is an item of: one of [`KINDS`].
pub const LIST: &str = "list";
/// How deep the item is, from 0.
pub const LEVEL: &str = "list-level";
/// The number this item has, the items after it counting on from there.
pub const START: &str = "list-start";

pub const BULLET: &str = "bullet";
pub const DECIMAL: &str = "decimal";
pub const ALPHA: &str = "alpha";
pub const ROMAN: &str = "roman";
/// The Arabic letters in their old order: أ ب ج د.
pub const ABJAD: &str = "abjad";
/// The numbers of every level down to the item's own: 2.1.3.
pub const LEGAL: &str = "legal";
/// Numbers in the digits Arabic is written with: ١ ٢ ٣.
pub const INDIC: &str = "arabic-indic";
/// Things to tick: a box before each item, empty or ticked (`CHECKED`).
pub const CHECK: &str = "check";
pub const KINDS: [&str; 8] = [BULLET, DECIMAL, ALPHA, ROMAN, ABJAD, LEGAL, INDIC, CHECK];
/// True on an item of things to tick that is ticked.
pub const CHECKED: &str = "list-checked";
/// True on an item whose number is closed by a bracket — `1)`, `a)` — and not by a point.
pub const BRACKET: &str = "list-bracket";
/// Tick the caret's item of things to tick — or every such item picked —, or untick it: with
/// `value` true or false as said, without it the other way round from what the first one is.
pub const TOGGLE_CHECK: &str = "toggle-check";
/// A question: every item of things to tick, in reading order, each with whether it is
/// `checked`. Each record is about its item's start, so whoever lays the document out adds
/// where it stands: what a hand that presses the box needs.
pub const CHECKS: &str = "checks";

/// A number in the digits Arabic is written with.
fn indic(n: u64) -> String {
    let digit = |c: char| c.to_digit(10).and_then(|digit| char::from_u32(0x660_u32.saturating_add(digit)));
    n.to_string().chars().filter_map(digit).collect()
}

/// Make the caret's block an item of the list `kind`, or a plain block again if it is one already.
pub const TOGGLE_LIST: &str = "toggle-list";
pub const INDENT_LIST: &str = "indent-list";
/// One level up; at the top level the block leaves the list.
pub const OUTDENT_LIST: &str = "outdent-list";
/// Start counting again at `value` from the caret's item; with no value, count on from the item before.
pub const SET_LIST_START: &str = "set-list-start";

/// The deepest level, counted from 0.
pub const DEEPEST: i64 = 8;
/// The room each level takes at the start of an item's lines; its label stands in that room.
pub const STEP: Au = Au::points(24);
const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";
const ABJAD_LETTERS: &str = "أبجدهوزحطيكلمنسعفصقرشتثخذضظغ";
const ROMANS: [(u64, &str); 13] = [
    (1000, "m"),
    (900, "cm"),
    (500, "d"),
    (400, "cd"),
    (100, "c"),
    (90, "xc"),
    (50, "l"),
    (40, "xl"),
    (10, "x"),
    (9, "ix"),
    (5, "v"),
    (4, "iv"),
    (1, "i"),
];

#[derive(Clone, Copy, Debug, Default)]
pub struct List;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(List)
}

fn key(name: &str) -> AttrKey {
    static KEYS: std::sync::LazyLock<std::collections::BTreeMap<&str, AttrKey>> =
        std::sync::LazyLock::new(|| {
            [LEVEL, START, CHECKED, BRACKET].into_iter().map(|key| (key, attr_key(&Name::new(key)))).collect()
        });
    KEYS.get(name).copied().unwrap_or_else(|| attr_key(&Name::new(name)))
}

/// The kind of list a node is an item of, if it is one this plugin knows.
fn kind(node: &Node) -> Option<&'static str> {
    static LIST_KEY: std::sync::LazyLock<AttrKey> = std::sync::LazyLock::new(|| key(LIST));
    let AttrValue::Str(found) = node.attr(*LIST_KEY)? else {
        return None;
    };
    KINDS.into_iter().find(|kind| *kind == &**found)
}

/// An item's level, whatever is stored: a value out of range counts as the nearest level.
fn level(node: &Node) -> usize {
    match node.attr(key(LEVEL)) {
        Some(AttrValue::Int(level)) => usize::try_from((*level).clamp(0, DEEPEST)).unwrap_or(0),
        _ => 0,
    }
}

/// A count written with the signs of an alphabet: a, b … z, aa, ab.
fn lettered(mut n: u64, letters: &str) -> String {
    let signs: Vec<char> = letters.chars().collect();
    let base = u64::try_from(signs.len()).unwrap_or(1).max(1);
    let mut out: Vec<char> = Vec::new();
    while n > 0 {
        let digit = n.saturating_sub(1).rem_euclid(base);
        out.extend(usize::try_from(digit).ok().and_then(|digit| signs.get(digit)).copied());
        n = n.saturating_sub(1).div_euclid(base);
    }
    out.iter().rev().collect()
}

fn roman(mut n: u64) -> String {
    let mut out = String::new();
    for (value, sign) in ROMANS {
        while n >= value && out.len() < 64 {
            out.push_str(sign);
            n = n.saturating_sub(value);
        }
    }
    out
}

/// What the items among the children of one node are labelled with.
/// The items of lists among the children of one node: each one's kind, its level, and the
/// numbers of every level down to its own as they stand at it — nothing counted for a dot.
fn counted(children: &[Arc<Node>]) -> Vec<Option<(&'static str, usize, [u64; 9])>> {
    let mut counts = [0u64; 9];
    let item = |node: &Arc<Node>| {
        let kind = kind(node)?;
        let level = level(node);
        for deeper in counts.iter_mut().skip(level.saturating_add(1)) {
            *deeper = 0;
        }
        if kind != BULLET && kind != CHECK {
            let count = counts.get_mut(level)?;
            *count = match node.attr(key(START)) {
                Some(AttrValue::Int(start)) => u64::try_from((*start).max(1)).unwrap_or(1),
                _ => count.saturating_add(1),
            };
        }
        Some((kind, level, counts))
    };
    children.iter().map(item).collect()
}

/// The items of lists as a file that has lists of its own is told them.
fn listed(children: &[Arc<Node>]) -> Vec<Option<Listed>> {
    let said = |(kind, level, counts): (&'static str, usize, [u64; 9])| {
        let counted = match kind {
            BULLET | CHECK => Counted::Dots,
            ALPHA => Counted::Letters,
            ROMAN => Counted::Roman,
            ABJAD => Counted::Abjad,
            INDIC => Counted::Indic,
            LEGAL => Counted::Levels,
            _ => Counted::Numbers,
        };
        let number =
            if kind == BULLET || kind == CHECK { 0 } else { counts.get(level).copied().unwrap_or(0) };
        Listed { counted, depth: u8::try_from(level).unwrap_or(8), number, bracket: false }
    };
    let bracket = |node: &Arc<Node>| node.attr(key(BRACKET)) == Some(&AttrValue::Bool(true));
    let items = counted(children).into_iter().zip(children);
    items
        .map(|(item, node)| item.map(said).map(|listed| Listed { bracket: bracket(node), ..listed }))
        .collect()
}

fn labels(children: &[Arc<Node>]) -> Vec<Option<Arc<str>>> {
    let label = |(kind, level, counts): (&'static str, usize, [u64; 9])| -> Option<Arc<str>> {
        if kind == BULLET {
            return Some(Arc::from(if level.is_multiple_of(2) { "•" } else { "–" }));
        }
        let n = counts.get(level).copied()?;
        let text = match kind {
            ALPHA => format!("{}.", lettered(n, LETTERS)),
            ABJAD => format!("{}.", lettered(n, ABJAD_LETTERS)),
            ROMAN => format!("{}.", roman(n)),
            INDIC => format!("{}.", indic(n)),
            LEGAL if level > 0 => {
                // A level that was skipped counts as its first item.
                let parts: Vec<String> =
                    counts.iter().take(level.saturating_add(1)).map(|n| (*n).max(1).to_string()).collect();
                parts.join(".")
            }
            _ => format!("{n}."),
        };
        Some(Arc::from(text))
    };
    let boxed = |node: &Arc<Node>| {
        let ticked = node.attr(key(CHECKED)) == Some(&AttrValue::Bool(true));
        Arc::from(if ticked { ed_api::inline::TICKED_BOX } else { ed_api::inline::EMPTY_BOX })
    };
    let counted = counted(children).into_iter().zip(children);
    // A number an item closes with a bracket, as it was typed: `1)`, not `1.`.
    let closed = |node: &Arc<Node>, label: Arc<str>| -> Arc<str> {
        let bracket = node.attr(key(BRACKET)) == Some(&AttrValue::Bool(true));
        match label.strip_suffix('.').filter(|_| bracket) {
            Some(number) => Arc::from(format!("{number})")),
            None => label,
        }
    };
    counted
        .map(|(item, node)| {
            if kind(node) == Some(CHECK) {
                Some(boxed(node))
            } else {
                item.and_then(label).map(|label| closed(node, label))
            }
        })
        .collect()
}

fn tick(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let said = match args.get("value") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Bool(on)) => Some(*on),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let items: Vec<Arc<Node>> = blocks(tx).into_iter().filter(|node| kind(node) == Some(CHECK)).collect();
    let ticked = |node: &Node| node.attr(key(CHECKED)) == Some(&AttrValue::Bool(true));
    let Some(on) = said.or_else(|| items.first().map(|first| !ticked(first))) else {
        return Ok(Applied::NotApplicable);
    };
    let mut changed = false;
    for item in items.iter().filter(|item| ticked(item) != on) {
        tx.set_attr(item.id(), key(CHECKED), on.then_some(AttrValue::Bool(true)))?;
        changed = true;
    }
    Ok(if changed { Applied::Yes } else { Applied::NotApplicable })
}

fn checks(doc: &ed_api::model::Document, _: &Args) -> Vec<ed_api::Told> {
    let items = ed_api::text_blocks(doc).into_iter().filter(|node| kind(node) == Some(CHECK));
    items
        .map(|node| ed_api::Told {
            object: false,
            said: Args::new()
                .with("checked", AttrValue::Bool(node.attr(key(CHECKED)) == Some(&AttrValue::Bool(true)))),
            at: Some((node.id(), 0)),
            of: None,
        })
        .collect()
}

/// The blocks of text a command is about: the caret's, or every one picked.
fn blocks(tx: &Tx<'_>) -> Vec<Arc<Node>> {
    tx.blocks().into_iter().filter_map(|node| tx.doc().node(node)).collect()
}

/// The shown block before a node among its siblings.
fn before(doc: &Document, node: NodeId) -> Option<Arc<Node>> {
    let holder = doc.node(doc.parent_of(node)?)?;
    let Body::Blocks(children) = holder.body() else {
        return None;
    };
    let shown: Vec<&Arc<Node>> =
        children.iter().map(ed_api::model::Child::node).filter(|child| child.is_live()).collect();
    let at = shown.iter().position(|child| child.id() == node)?;
    shown.get(at.checked_sub(1)?).map(|found| Arc::clone(found))
}

/// Take a block out of its list.
fn leave(tx: &mut Tx<'_>, node: NodeId) -> Result<(), CommandError> {
    for name in [LIST, LEVEL, START, CHECKED, BRACKET] {
        tx.set_attr(node, key(name), None)?;
    }
    Ok(())
}

fn toggle(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let asked = args.str("kind")?;
    let Some(asked) = KINDS.into_iter().find(|kind| *kind == asked) else {
        return Err(CommandError::BadArg(Arc::from("kind")));
    };
    let blocks = blocks(tx);
    let Some(first) = blocks.first() else {
        return Ok(Applied::NotApplicable);
    };
    // Chosen where every block is of that kind already, the kind is taken away.
    if blocks.iter().all(|node| kind(node) == Some(asked)) {
        for node in &blocks {
            leave(tx, node.id())?;
        }
        return Ok(Applied::Yes);
    }
    // A block that joins no list before it starts one, counting from one.
    let joins = before(tx.doc(), first.id()).is_some_and(|left| kind(&left).is_some());
    if kind(first).is_none() && !joins {
        tx.set_attr(first.id(), key(START), Some(AttrValue::Int(1)))?;
    }
    // Numbers are closed as those of the list they join are — by a bracket, or by a point —
    // and a list of dots, of boxes or of numbers in levels has no bracket.
    let numbered = !matches!(asked, BULLET | CHECK | LEGAL);
    // Where no list before them says, the first of the blocks that is an item already does.
    let leads = before(tx.doc(), first.id())
        .filter(|left| kind(left) == Some(asked))
        .or_else(|| blocks.iter().find(|node| kind(node).is_some()).cloned());
    let bracket =
        numbered && leads.is_some_and(|left| left.attr(key(BRACKET)) == Some(&AttrValue::Bool(true)));
    for node in &blocks {
        tx.set_attr(node.id(), key(LIST), Some(AttrValue::Str(Arc::from(asked))))?;
        let has = node.attr(key(BRACKET)) == Some(&AttrValue::Bool(true));
        if bracket && !has {
            tx.set_attr(node.id(), key(BRACKET), Some(AttrValue::Bool(true)))?;
        } else if !bracket && has {
            tx.set_attr(node.id(), key(BRACKET), None)?;
        }
        // A tick is of things to tick only.
        if asked != CHECK && node.attr(key(CHECKED)).is_some_and(|said| *said != AttrValue::Null) {
            tx.set_attr(node.id(), key(CHECKED), None)?;
        }
    }
    Ok(Applied::Yes)
}

/// Move one item `by` levels. `false` if there is no such level.
fn shift_one(tx: &mut Tx<'_>, node: &Node, by: i64) -> Result<bool, CommandError> {
    let next = i64::try_from(level(node)).unwrap_or(0).saturating_add(by);
    if next < 0 {
        leave(tx, node.id())?;
        return Ok(true);
    }
    if next > DEEPEST {
        return Ok(false);
    }
    tx.set_attr(node.id(), key(LEVEL), (next > 0).then_some(AttrValue::Int(next)))?;
    Ok(true)
}

/// Move every picked item `by` levels.
fn shift(tx: &mut Tx<'_>, by: i64) -> Result<Applied, CommandError> {
    let mut moved = false;
    for node in blocks(tx).iter().filter(|node| kind(node).is_some()) {
        moved |= shift_one(tx, node, by)?;
    }
    Ok(if moved { Applied::Yes } else { Applied::NotApplicable })
}

/// What a few characters typed at the start of a plain block ask for when a space follows them: the
/// kind of list, and the number it counts from if they say one. `-`, `*`, `+` and `•` are dots; `1.` or
/// `1)` numbers from that number, and `١.` the same in the digits Arabic is written with; `a.` letters; `أ.` the letters
/// of the Arabic count.
fn marker(typed: &str) -> Option<(&'static str, Option<i64>)> {
    if matches!(typed, "-" | "*" | "+" | "•") {
        return Some((BULLET, None));
    }
    // A box to tick as it is written elsewhere: empty with or without a space in it, or ticked.
    if matches!(typed, "[]" | "[ ]" | "[x]" | "[X]") {
        return Some((CHECK, None));
    }
    let counted = typed.strip_suffix('.').or_else(|| typed.strip_suffix(')'))?;
    match counted {
        "a" => Some((ALPHA, None)),
        "أ" | "ا" => Some((ABJAD, None)),
        _ => {
            let digit =
                |c: char| c.to_digit(10).or_else(|| u32::from(c).checked_sub(0x660).filter(|n| *n < 10));
            let digits: Option<Vec<u32>> = counted.chars().map(digit).collect();
            let digits = digits.filter(|digits| (1..=4).contains(&digits.len()))?;
            let number = digits
                .iter()
                .fold(0_i64, |sum, digit| sum.saturating_mul(10).saturating_add(i64::from(*digit)));
            // Numbers typed in the digits Arabic is written with are counted in them.
            let kind = if counted.chars().all(|c| c.is_ascii_digit()) { DECIMAL } else { INDIC };
            (number >= 1).then_some((kind, Some(number)))
        }
    }
}

/// A space typed after a marker at the start of a plain paragraph: the marker goes and the paragraph
/// is an item of the list it asked for.
fn start_by_typing(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let spaced = matches!(args.get("text"), Some(AttrValue::Str(text)) if &**text == " ");
    let Some((node, from, to)) = tx.span().filter(|_| spaced && args.get("replace").is_none()) else {
        return Ok(Applied::NotApplicable);
    };
    let plain = ed_api::kind_id(&Name::new(paragraph::NODE));
    let fits = tx.doc().node(node).is_some_and(|found| found.kind() == plain && kind(&found).is_none());
    if !fits || from != to || !(1..=9).contains(&from) {
        return Ok(Applied::NotApplicable);
    }
    let text = tx.doc().text(node).unwrap_or_default();
    let typed: String = text.chars().take(usize::try_from(from).unwrap_or(0)).collect();
    // Every marker is of characters that are one unit each.
    let whole = u64::try_from(typed.encode_utf16().count()).ok() == Some(from);
    // Spaces before a marker are no part of it and go with it.
    let typed = typed.trim_start_matches(' ').to_owned();
    let Some((asked, number)) = marker(&typed).filter(|_| whole && typed.chars().count() <= 5) else {
        return Ok(Applied::NotApplicable);
    };
    tx.delete_text(node, 0, from)?;
    // A number that was typed is the number the item has; a block with no number of its own that
    // joins no list of its kind before it starts one, counting from one.
    let joins = before(tx.doc(), node).is_some_and(|left| kind(&left) == Some(asked));
    if !joins || number.is_some() {
        tx.set_attr(node, key(START), Some(AttrValue::Int(number.unwrap_or(1))))?;
    }
    tx.set_attr(node, key(LIST), Some(AttrValue::Str(Arc::from(asked))))?;
    if matches!(typed.as_str(), "[x]" | "[X]") {
        tx.set_attr(node, key(CHECKED), Some(AttrValue::Bool(true)))?;
    }
    // A number typed with a bracket after it keeps the bracket; one that joins a list is closed
    // as the item before it is.
    let before_it = before(tx.doc(), node).filter(|left| kind(left) == Some(asked));
    let bracket = match before_it {
        Some(left) if number.is_none() => left.attr(key(BRACKET)) == Some(&AttrValue::Bool(true)),
        _ => typed.ends_with(')'),
    };
    if bracket && asked != CHECK && asked != BULLET {
        tx.set_attr(node, key(BRACKET), Some(AttrValue::Bool(true)))?;
    }
    tx.place_caret(node, 0)?;
    Ok(Applied::Yes)
}

/// The caret's item, if nothing is picked and the caret is at the item's start and `empty` or not.
fn at_start(tx: &Tx<'_>, empty: bool) -> Option<Arc<Node>> {
    let (node, from, to) = tx.span()?;
    let found = tx.doc().node(node).filter(|found| kind(found).is_some())?;
    let fits = from == 0 && to == 0 && (!empty || tx.doc().text_len(node) == Some(0));
    fits.then_some(found)
}

impl Plugin for List {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(paragraph::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let on = || Scope::Only(vec![Name::new(paragraph::TEXT_BLOCK)]);
        r.attr(AttrSpec { name: Name::new(LIST), value: ValueType::Str, on: on() })?;
        for name in [LEVEL, START] {
            r.attr(AttrSpec { name: Name::new(name), value: ValueType::Int, on: on() })?;
        }
        r.attr(AttrSpec { name: Name::new(CHECKED), value: ValueType::Bool, on: on() })?;
        r.attr(AttrSpec { name: Name::new(BRACKET), value: ValueType::Bool, on: on() })?;
        r.stays_at_split(&Name::new(START));
        // The item split off one that is ticked is not ticked itself.
        r.stays_at_split(&Name::new(CHECKED));
        r.command(&Name::new(TOGGLE_CHECK), tick)?;
        r.answer(&Name::new(CHECKS), checks)?;
        // An item's lines start one step further in for each level, after the block's own indent.
        r.block_style(|node, style| {
            if kind(node).is_some() {
                let steps = i32::try_from(level(node)).unwrap_or(0).saturating_add(1);
                style.indent_start = style.indent_start.plus(Au(STEP.0.saturating_mul(steps)));
                // The last step is where the item's label stands.
                style.label_room = STEP;
                // A line down the block that stood in that room stands before it instead.
                if let Some((color, far)) = style.barred {
                    style.barred =
                        Some((color, far.min(style.indent_start.minus(STEP).minus(Au::points(6)))));
                }
            }
        });
        r.labels(labels);
        r.lists(listed);
        r.command(&Name::new(TOGGLE_LIST), toggle)?;
        r.command(&Name::new(INDENT_LIST), |tx, _| shift(tx, 1))?;
        r.command(&Name::new(OUTDENT_LIST), |tx, _| shift(tx, -1))?;
        r.command(&Name::new(SET_LIST_START), |tx, args| {
            let value = match args.get("value") {
                None | Some(AttrValue::Null) => None,
                Some(AttrValue::Int(value)) if *value >= 1 => Some(AttrValue::Int(*value)),
                Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
            };
            // The count starts again at the first item picked.
            let Some(node) = blocks(tx).into_iter().find(|node| kind(node).is_some()) else {
                return Ok(Applied::NotApplicable);
            };
            tx.set_attr(node.id(), key(START), value)?;
            Ok(Applied::Yes)
        })?;
        // A new block asked for in an empty item ends the list there instead: one level up, then out.
        r.before(&Name::new(editing::SPLIT_BLOCK), |tx, _| match at_start(tx, true) {
            Some(node) => shift_one(tx, &node, -1).map(|_| Applied::Yes),
            None => Ok(Applied::NotApplicable),
        });
        // Items that change places leave the count where it was: the number an item starts from
        // belongs to its place in the list, not to the item that happened to stand there.
        for (command, down) in [(paragraph::MOVE_BLOCK_UP, false), (paragraph::MOVE_BLOCK_DOWN, true)] {
            r.before(&Name::new(command), move |tx, _| {
                let Some(at) = paragraph::beside(tx) else {
                    return Ok(Applied::NotApplicable);
                };
                // The two that will have changed which of them comes first.
                let (Some(leading), Some(other)) = (
                    if down { Some(at.first) } else { at.before },
                    if down { at.after } else { Some(at.first) },
                ) else {
                    return Ok(Applied::NotApplicable);
                };
                let item = |node: NodeId| tx.doc().node(node).filter(|found| kind(found).is_some());
                if let (Some(was_first), Some(now_first)) = (item(leading), item(other)) {
                    let (ahead, behind) =
                        (was_first.attr(key(START)).cloned(), now_first.attr(key(START)).cloned());
                    if ahead != behind {
                        tx.set_attr(leading, key(START), behind)?;
                        tx.set_attr(other, key(START), ahead)?;
                    }
                }
                // The move itself is the paragraph's.
                Ok(Applied::NotApplicable)
            });
        }
        // A marker and a space typed at the start of a paragraph start a list.
        r.before(&Name::new(editing::INSERT_TEXT), start_by_typing);
        // The key that ends a paragraph, pressed after a marker, does as the space does.
        r.before(&Name::new(editing::SPLIT_BLOCK), |tx, _| {
            // Only where the marker is all the paragraph holds: with words after it the key
            // cuts the paragraph, as ever.
            let alone = tx.span().is_some_and(|(block, _, to)| tx.doc().text_len(block) == Some(to));
            if !alone {
                return Ok(Applied::NotApplicable);
            }
            start_by_typing(tx, &Args::new().with("text", AttrValue::Str(Arc::from(" "))))
        });
        // In an item the tab key moves it a level.
        r.before(&Name::new(editing::TAB), |tx, _| shift(tx, 1));
        r.before(&Name::new(editing::BACK_TAB), |tx, _| shift(tx, -1));
        // Erasing backwards at the start of an item takes its label away before anything else.
        r.before(&Name::new(editing::DELETE_BACKWARD), |tx, _| match at_start(tx, false) {
            Some(node) => leave(tx, node.id()).map(|()| Applied::Yes),
            None => Ok(Applied::NotApplicable),
        });
        Ok(())
    }
}
