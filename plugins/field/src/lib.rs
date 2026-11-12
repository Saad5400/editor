//! Fields: the places of a contract that are filled in, such as a name, a date or a signature. A field is
//! one character of the text, the object replacement character, carrying what the field is; so a caret
//! can stand beside it and it is picked, erased and moved like a letter. It is drawn as a box holding
//! what it was filled with, or its name while it is empty.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::display::Color;
use ed_api::inline::{Object, Shown, TextStyle, picture_address};
use ed_api::model::{AttrValue, Body, Document, NodeId, Op, PropChange, PropKey, Props, TextProps};
use ed_api::{
    Applied, Args, CommandError, Name, Plugin, PropSpec, RegisterError, Registrar, Scope, Told, Tx,
    ValueType, prop_key, text_nodes,
};

pub const ID: &str = "field";
/// The name the application knows the field by; no two fields of a document share it.
pub const FIELD: &str = "field";
/// What a reader calls it.
pub const NAME: &str = "field-name";
/// One of `KINDS`.
pub const KIND: &str = "field-type";
/// What it was filled with. A signature, initials or a stamp is filled with where its picture is.
pub const VALUE: &str = "field-value";
/// Who fills it, as the application names them.
pub const PARTY: &str = "field-party";
/// What the application keeps about the field for itself; the editor carries it and never reads it.
pub const DATA: &str = "field-data";
/// How large its box stands, in 1/64 point.
pub const WIDTH: &str = "field-width";
pub const HEIGHT: &str = "field-height";

/// On a field of dates: the order its day, month and year are written in — one of `FORMATS`; a field
/// that says none writes day, month, year.
pub const FORMAT: &str = "field-format";
pub const FORMATS: [&str; 3] = ["dd/mm/yyyy", "mm/dd/yyyy", "yyyy-mm-dd"];
/// On a field of dates: `ltr` if its parts are written from the left; a field that says nothing writes
/// them from the right, the first part rightmost, as a line of Arabic reads.
pub const DIRECTION: &str = "field-dir";

/// Words shown in a filled field in place of what it was filled with: the name of a file, where the
/// field is filled with the file's address.
pub const SHOWN: &str = "field-shown";
/// True on a field that must be filled before the document is signed. A signature, initials and a
/// stamp must be, whatever they say.
pub const REQUIRED: &str = "field-required";

/// On a field that floats: how far its box stands across from the edge where its block's lines start,
/// and how far down from the block's top, in 1/64 point. A field that says both takes no room in its
/// line and is drawn over the page.
pub const X: &str = "field-x";
pub const Y: &str = "field-y";

/// Put a field at the caret: `id`, `name`, `type`, and if wanted `value`, `party`, `data`, `width`,
/// `height`, and `x` and `y` for a field that floats.
pub const INSERT_FIELD: &str = "insert-field";
/// Change the field named by `id`, or the one field that is picked: any of `name`, `type`, `value`,
/// `party`, `data`, `shown`, `required`, `width`, `height`, `x`, `y`, `format`, `dir`. An empty `value`,
/// `party`, `data` or `shown` takes it away; nothing for `x` or `y` puts a field that floats back into
/// its line.
pub const SET_FIELD: &str = "set-field";
/// Take the field named by `id` out of the text.
pub const REMOVE_FIELD: &str = "remove-field";

pub const KINDS: [&str; 9] =
    ["text", "date", "signature", "initials", "stamp", "attachment", "choice", "single", "multi"];
/// The kinds that are filled with a picture.
const DRAWN: [&str; 3] = ["signature", "initials", "stamp"];

/// A question: every field of the document in reading order, each with its `id`, `name`, `type`,
/// `value`, `party`, `shown` and `data` where it has them, and whether it is `required`, `filled` and
/// `floats` — and then how far `across` and `down` from its block's corner. Asked with `waiting` true: only the fields the document waits for before it is signed.
/// Each record is about the field's character, so whoever lays the document out adds where its box
/// stands.
pub const FIELDS: &str = "fields";

/// The character a field is in the text.
pub const OBJECT: char = '\u{FFFC}';
/// No box stands smaller than a point or larger than four thousand a side.
const SIDES: (i64, i64) = (64, 4000 * 64);
/// The box of a field nothing sensible is stored for: 150 points by 18.
const FALLBACK: (i64, i64) = (150 * 64, 18 * 64);
/// The colour of a box that waits to be filled, and of one that was.
pub const EMPTY: Color = Color(0xFFF1_C2FF);
pub const FILLED: Color = Color(0xE4EC_F7FF);
/// A field floats no further than this from its block's corner, either way.
const FAR: i64 = 4000 * 64;
const LONGEST_ID: usize = 128;
const LONGEST_NAME: usize = 256;
const LONGEST_VALUE: usize = 4096;
const LONGEST_DATA: usize = 16384;

#[derive(Clone, Copy, Debug, Default)]
pub struct Field;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Field)
}

fn key(name: &str) -> PropKey {
    prop_key(&Name::new(name), false)
}

fn text<'a>(props: &'a Props, name: &str) -> Option<&'a Arc<str>> {
    match props.get(key(name)) {
        Some(AttrValue::Str(text)) if !text.is_empty() => Some(text),
        _ => None,
    }
}

/// A side as it is stored, whatever is stored: between the smallest and the largest.
fn side(props: &Props, name: &str, fallback: i64) -> Au {
    let stored = match props.get(key(name)) {
        Some(AttrValue::Int(side)) => (*side).clamp(SIDES.0, SIDES.1),
        _ => fallback,
    };
    Au(i32::try_from(stored).unwrap_or(i32::MAX))
}

/// A date as its field shows it. What a field of dates is filled with is the date's year, month and
/// day as digits (`2026-09-08`), in the field's own calendar; shown, they are put in the order the
/// field says, and the other way round when its parts are written from the right. What is not such a
/// date is shown as it is.
pub fn date_text(value: &str, format: Option<&str>, from_left: bool) -> String {
    let day_part = value.split('T').next().unwrap_or(value);
    let parts: Vec<Option<u32>> = day_part.split('-').map(|part| part.trim().parse().ok()).collect();
    let [Some(year), Some(month), Some(day)] = parts.as_slice() else {
        return value.to_owned();
    };
    let (year, month, day) = (year.to_string(), format!("{month:02}"), format!("{day:02}"));
    let (mut parts, separator) = match format {
        Some("mm/dd/yyyy") => ([month, day, year], "/"),
        Some("yyyy-mm-dd") => ([year, month, day], "-"),
        _ => ([day, month, year], "/"),
    };
    if !from_left {
        parts.reverse();
    }
    parts.join(separator)
}

fn look(props: &Props, style: &mut TextStyle) {
    if text(props, FIELD).is_none() {
        return;
    }
    let value = text(props, VALUE);
    let drawn = text(props, KIND).is_some_and(|kind| DRAWN.contains(&&**kind));
    let shown = match value {
        Some(src) if drawn && picture_address(src) => Shown::Picture(Arc::clone(src)),
        Some(value) if text(props, KIND).is_some_and(|kind| &**kind == "date") => {
            let format = text(props, FORMAT).map(|format| &**format);
            let from_left = text(props, DIRECTION).is_some_and(|dir| &**dir == "ltr");
            Shown::Boxed { text: Arc::from(date_text(value, format, from_left)), fill: FILLED }
        }
        Some(value) => Shown::Boxed { text: Arc::clone(text(props, SHOWN).unwrap_or(value)), fill: FILLED },
        None => {
            let name = text(props, NAME).map_or_else(|| Arc::from(""), Arc::clone);
            Shown::Boxed { text: name, fill: EMPTY }
        }
    };
    style.object = Some(Object {
        shown,
        width: side(props, WIDTH, FALLBACK.0),
        height: side(props, HEIGHT, FALLBACK.1),
        float: far(props, X).zip(far(props, Y)),
    });
}

/// How far a field that floats stands from its block's corner one way, whatever is stored.
fn far(props: &Props, name: &str) -> Option<Au> {
    match props.get(key(name)) {
        Some(AttrValue::Int(far)) => i32::try_from((*far).clamp(-FAR, FAR)).ok().map(Au),
        _ => None,
    }
}

/// Where the field with this name is: its node and the offsets it lies between.
pub fn find(doc: &Document, id: &str) -> Option<(NodeId, u64, u64)> {
    for node in text_nodes(doc) {
        let Some(found) = doc.node(node) else { continue };
        let Body::Inline(runs) = found.body() else { continue };
        let mut at = 0_u64;
        for run in runs.iter().filter(|run| run.is_live()) {
            let units = u64::try_from(run.text().encode_utf16().count()).unwrap_or(u64::MAX);
            let end = at.saturating_add(units);
            if text(run.props(), FIELD).is_some_and(|named| &**named == id) {
                return Some((node, at, end));
            }
            at = end;
        }
    }
    None
}

/// The name of every field, in reading order.
pub fn fields(doc: &Document) -> Vec<Arc<str>> {
    let mut found = Vec::new();
    for node in text_nodes(doc) {
        let Some(node) = doc.node(node) else { continue };
        let Body::Inline(runs) = node.body() else { continue };
        found.extend(
            runs.iter().filter(|run| run.is_live()).filter_map(|run| text(run.props(), FIELD).cloned()),
        );
    }
    found
}

/// The names of the fields the document waits for before it is signed, in reading order: those that
/// must be filled and are not.
pub fn waiting(doc: &Document) -> Vec<Arc<str>> {
    let waited = told(doc, &Args::new().with("waiting", AttrValue::Bool(true)));
    waited.iter().filter_map(|field| field.said.str("id").ok().map(Arc::from)).collect()
}

/// The answer to `FIELDS`.
fn told(doc: &Document, args: &Args) -> Vec<Told> {
    let only_waiting = matches!(args.get("waiting"), Some(AttrValue::Bool(true)));
    let mut found = Vec::new();
    for node in text_nodes(doc) {
        let Some(holder) = doc.node(node) else { continue };
        let Body::Inline(runs) = holder.body() else { continue };
        let mut end = 0_u64;
        for run in runs.iter().filter(|run| run.is_live()) {
            let at = end;
            end = at.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(u64::MAX));
            let props = run.props();
            let Some(id) = text(props, FIELD) else { continue };
            let must = text(props, KIND).is_some_and(|kind| DRAWN.contains(&&**kind))
                || matches!(props.get(key(REQUIRED)), Some(AttrValue::Bool(true)));
            let filled = text(props, VALUE).is_some();
            if only_waiting && (filled || !must) {
                continue;
            }
            let mut field = Args::new()
                .with("id", AttrValue::Str(Arc::clone(id)))
                .with("required", AttrValue::Bool(must))
                .with("filled", AttrValue::Bool(filled))
                .with("floats", AttrValue::Bool(far(props, X).zip(far(props, Y)).is_some()));
            // Where a field that floats is said to stand from its block's corner: what a command that
            // moves it sets.
            if let Some((across, down)) = far(props, X).zip(far(props, Y)) {
                field = field
                    .with("across", AttrValue::Int(i64::from(across.0)))
                    .with("down", AttrValue::Int(i64::from(down.0)));
            }
            let words = [
                ("name", NAME),
                ("type", KIND),
                ("value", VALUE),
                ("party", PARTY),
                ("shown", SHOWN),
                ("data", DATA),
            ];
            for (arg, prop) in words {
                if let Some(said) = text(props, prop) {
                    field = field.with(arg, AttrValue::Str(Arc::clone(said)));
                }
            }
            found.push(Told { said: field, at: Some((node, at)), of: None });
        }
    }
    found
}

/// Whether an operation does nothing but fill fields of this party: it changes, on characters that
/// are all fields the party fills, only what they are filled with and the words they show for it.
pub fn fills(op: &Op, doc: &Document, party: &str) -> bool {
    let Op::SetPropsOn { elems, changes } = op else {
        return false;
    };
    let fits = |(prop, value): &PropChange| {
        let longest = if *prop == key(VALUE) {
            LONGEST_VALUE
        } else if *prop == key(SHOWN) {
            LONGEST_NAME
        } else {
            return false;
        };
        match value {
            None => true,
            Some(AttrValue::Str(text)) => plain(text, longest),
            Some(_) => false,
        }
    };
    if !changes.iter().all(fits) {
        return false;
    }
    let mut theirs = 0_u64;
    for range in elems.iter() {
        for (piece, props) in doc.char_props(range) {
            let fills =
                text(&props, FIELD).is_some() && text(&props, PARTY).is_some_and(|who| &**who == party);
            if fills {
                theirs = theirs.saturating_add(piece.end.saturating_sub(piece.start));
            }
        }
    }
    // Every character must be one: a letter, another's field and a character the document does not
    // have are not.
    theirs == elems.len()
}

fn plain(text: &str, longest: usize) -> bool {
    text.len() <= longest && !text.chars().any(char::is_control)
}

/// What a command says about a field, checked: the properties to set or take away.
fn said(args: &Args) -> Result<Vec<(PropKey, Option<AttrValue>)>, CommandError> {
    let bad = |name: &str| CommandError::BadArg(Arc::from(name));
    let mut changes = Vec::new();
    let words = [
        ("name", NAME, LONGEST_NAME),
        ("value", VALUE, LONGEST_VALUE),
        ("party", PARTY, LONGEST_ID),
        ("data", DATA, LONGEST_DATA),
        ("shown", SHOWN, LONGEST_NAME),
    ];
    for (arg, prop, longest) in words {
        match args.get(arg) {
            None => {}
            Some(AttrValue::Null) => changes.push((key(prop), None)),
            Some(AttrValue::Str(text)) if text.is_empty() => changes.push((key(prop), None)),
            Some(AttrValue::Str(text)) if plain(text, longest) => {
                changes.push((key(prop), Some(AttrValue::Str(Arc::clone(text)))));
            }
            Some(_) => return Err(bad(arg)),
        }
    }
    match args.get("required") {
        None => {}
        Some(AttrValue::Bool(true)) => changes.push((key(REQUIRED), Some(AttrValue::Bool(true)))),
        Some(AttrValue::Bool(false) | AttrValue::Null) => changes.push((key(REQUIRED), None)),
        Some(_) => return Err(bad("required")),
    }
    match args.get("type") {
        None => {}
        Some(AttrValue::Str(kind)) if KINDS.contains(&&**kind) => {
            changes.push((key(KIND), Some(AttrValue::Str(Arc::clone(kind)))));
        }
        Some(_) => return Err(bad("type")),
    }
    for (arg, prop, known) in [("format", FORMAT, &FORMATS[..]), ("dir", DIRECTION, &["ltr", "rtl"][..])] {
        match args.get(arg) {
            None => {}
            Some(AttrValue::Null) => changes.push((key(prop), None)),
            Some(AttrValue::Str(said)) if known.contains(&&**said) => {
                changes.push((key(prop), Some(AttrValue::Str(Arc::clone(said)))));
            }
            Some(_) => return Err(bad(arg)),
        }
    }
    for (arg, prop) in [("x", X), ("y", Y)] {
        match args.get(arg) {
            None => {}
            Some(AttrValue::Null) => changes.push((key(prop), None)),
            Some(AttrValue::Int(far)) if (-FAR..=FAR).contains(far) => {
                changes.push((key(prop), Some(AttrValue::Int(*far))));
            }
            Some(_) => return Err(bad(arg)),
        }
    }
    for (arg, prop) in [("width", WIDTH), ("height", HEIGHT)] {
        match args.get(arg) {
            None => {}
            Some(AttrValue::Int(side)) if (SIDES.0..=SIDES.1).contains(side) => {
                changes.push((key(prop), Some(AttrValue::Int(*side))));
            }
            Some(_) => return Err(bad(arg)),
        }
    }
    Ok(changes)
}

fn named(args: &Args) -> Result<&str, CommandError> {
    let id = args.str("id")?;
    if id.is_empty() || !plain(id, LONGEST_ID) {
        return Err(CommandError::BadArg(Arc::from("id")));
    }
    Ok(id)
}

fn insert(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let id = named(args)?;
    if find(tx.doc(), id).is_some() {
        return Err(CommandError::BadArg(Arc::from("id")));
    }
    args.str("type")?;
    let changes = said(args)?;
    let Some((node, at)) = tx.head() else {
        return Ok(Applied::NotApplicable);
    };
    let beside = tx.doc().inherited_at(node, at).unwrap_or_default();
    let mut all = vec![(key(FIELD), Some(AttrValue::Str(Arc::from(id))))];
    all.extend(changes);
    let mut text = [0u8; 4];
    tx.insert_text(node, at, OBJECT.encode_utf8(&mut text), TextProps::Set(beside.with(&all)))?;
    tx.place_caret(node, at.saturating_add(1))?;
    Ok(Applied::Yes)
}

/// The field a command is about: the one it names, or the one that alone is picked.
fn target(tx: &Tx<'_>, args: &Args) -> Result<Option<(NodeId, u64, u64)>, CommandError> {
    if args.get("id").is_some() {
        return Ok(find(tx.doc(), named(args)?));
    }
    let Some((node, from, to)) = tx.span().filter(|(_, from, to)| to.saturating_sub(*from) == 1) else {
        return Ok(None);
    };
    let picked = tx.doc().ids_between(node, from, to);
    let is_field = picked.is_some_and(|ids| {
        ids.iter()
            .all(|range| tx.doc().char_props(range).iter().all(|(_, props)| text(props, FIELD).is_some()))
    });
    Ok(is_field.then_some((node, from, to)))
}

fn set(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let changes = said(args)?;
    let Some((node, from, to)) = target(tx, args)? else {
        return Ok(Applied::NotApplicable);
    };
    tx.set_props(node, from, to, changes)?;
    Ok(Applied::Yes)
}

fn remove(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let Some((node, from, to)) = find(tx.doc(), named(args)?) else {
        return Ok(Applied::NotApplicable);
    };
    tx.delete_text(node, from, to)?;
    Ok(Applied::Yes)
}

impl Plugin for Field {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        // Text typed beside a field does not become one.
        let spec = |name: &str, value| PropSpec {
            name: Name::new(name),
            value,
            inherits: false,
            on: Scope::Everywhere,
        };
        for name in [FIELD, NAME, KIND, VALUE, PARTY, DATA, FORMAT, DIRECTION, SHOWN] {
            r.prop(spec(name, ValueType::Str))?;
        }
        r.prop(spec(REQUIRED, ValueType::Bool))?;
        for name in [WIDTH, HEIGHT, X, Y] {
            r.prop(spec(name, ValueType::Int))?;
        }
        r.text_style(look);
        r.command(&Name::new(INSERT_FIELD), insert)?;
        r.command(&Name::new(SET_FIELD), set)?;
        r.command(&Name::new(REMOVE_FIELD), remove)?;
        r.answer(&Name::new(FIELDS), told)?;
        Ok(())
    }
}
