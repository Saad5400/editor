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
/// What it was filled with. A signature, initials or a stamp is filled with where its picture is; a
/// field of dates with a date as digits (`2026-09-08`), and with nothing else.
pub const VALUE: &str = "field-value";
/// Who fills it, as the application names them.
pub const PARTY: &str = "field-party";
/// What the application keeps about the field for itself; the editor carries it and never reads it.
pub const DATA: &str = "field-data";
/// How large its box stands, in 1/64 point.
pub const WIDTH: &str = "field-width";
pub const HEIGHT: &str = "field-height";
/// A writer explicitly dragged a corner, so this is a proposed size rather than a measured one.
pub const MANUAL: &str = "field-manual";

/// On a field of dates: the order its day, month and year are written in — one of `FORMATS`; a field
/// that says none writes day, month, year.
pub const FORMAT: &str = "field-format";
pub const FORMATS: [&str; 3] = ["dd/mm/yyyy", "mm/dd/yyyy", "yyyy-mm-dd"];
/// On a field of dates: `ltr` if its parts are written from the left; a field that says nothing writes
/// them from the right, the first part rightmost, as a line of Arabic reads.
pub const DIRECTION: &str = "field-dir";

/// On a field of choices (`choice`, `single`, `multi`): what may be chosen, the choices one after
/// another with `|` between them. Such a field is filled only with one of them — a `multi` with any
/// of them, written the same way. A field that says none takes any value.
pub const CHOICES: &str = "field-choices";
/// What stands between two choices, where they are written one after another.
pub const BETWEEN: char = '|';
/// The kinds that are filled by choosing.
const CHOSEN: [&str; 3] = ["choice", "single", "multi"];
/// No field has more choices than this.
const MOST_CHOICES: usize = 100;

/// True on a field that is settled: its party has signed, and what it was filled with stands. The
/// party's own seat can no longer change it, and `set-field` changes its value only when it says in
/// the same breath that the field is settled no longer.
pub const SETTLED: &str = "field-settled";
/// Settle every filled field of a `party` — or, with no party, every filled field: what the
/// application does once that party has signed.
pub const SETTLE_FIELDS: &str = "settle-fields";

/// Words shown in a filled field in place of what it was filled with: the name of a file, where the
/// field is filled with the file's address.
pub const SHOWN: &str = "field-shown";
/// True on a field that must be filled before the document is signed. A signature, initials and a
/// stamp must be, whatever they say.
pub const REQUIRED: &str = "field-required";
/// On a field of dates: `hijri` where its date is one of the Hijri calendar — a month there has
/// thirty days at most. Without it the date is of the Gregorian one.
pub const CALENDAR: &str = "field-calendar";
pub const HIJRI: &str = "hijri";
/// True on a field that is chosen from and may also be filled with words of the filler's own.
pub const OTHER: &str = "field-other";

/// A colour of the field's own, as red, green, blue and opacity in one whole number: its box is
/// filled with it whether it waits or was filled, in place of the usual colours — what an
/// application colours each field with by who fills it.
pub const TINT: &str = "field-tint";
/// The colour the name of a field that waits to be filled is written in, as `TINT` is told; without
/// it the name takes the colour of the text it stands in.
pub const INK: &str = "field-ink";
/// The size the name of an empty signature, initials or stamp is written in, at most: what the
/// application wrote it in before; smaller where the box needs it.
const DRAWN_NAME: Au = Au(672);

/// On a field that floats: how far its box stands across from the edge where its block's lines start,
/// and how far down from the block's top, in 1/64 point. A field that says both takes no room in its
/// line and is drawn over the page.
pub const X: &str = "field-x";
pub const Y: &str = "field-y";
/// True for page coordinates instead of offsets from the paragraph.
pub const PAGE_RELATIVE: &str = "field-page-relative";
/// The physical sheet of an imported margin field, counted from zero.
pub const SHEET_INDEX: &str = "field-sheet-index";

/// Put a field at the caret: `id`, `name`, `type`, and if wanted `value`, `party`, `data`, `width`,
/// `height`, `tint`, and `x` and `y` for a field that floats. One that says no size is as large as its
/// kind usually is (`usual`).
pub const INSERT_FIELD: &str = "insert-field";
/// Change the field named by `id`, or the one field that is picked: any of `name`, `type`, `value`,
/// `party`, `data`, `shown`, `required`, `width`, `height`, `x`, `y`, `format`, `dir`, `tint`, `ink`. An empty
/// `value`, `party`, `data` or `shown` takes it away; nothing for `x` or `y` puts a field that floats
/// back into its line; nothing for `tint` gives the field the usual colours again, nothing for `ink`
/// the colour of the text around it.
pub const SET_FIELD: &str = "set-field";
/// Take the field named by `id` out of the text.
pub const REMOVE_FIELD: &str = "remove-field";
/// Pick the field named by `id` whole, in its line or floating: what is copied, cut or erased next.
pub const PICK_FIELD: &str = "pick-field";

pub const KINDS: [&str; 9] =
    ["text", "date", "signature", "initials", "stamp", "attachment", "choice", "single", "multi"];
/// The kinds that are filled with a picture.
const DRAWN: [&str; 3] = ["signature", "initials", "stamp"];

/// A question: every field of the document in reading order, each with its `id`, `name`, `type`,
/// `value`, `party`, `shown`, `data`, `tint` and `ink` where it has them, the height it says (`said-height`), and whether it is `required`, `filled` and
/// `floats` — and then how far `across` and `down` from its block's corner (or page top left with `page-relative`). Asked with `waiting` true: only the fields the document waits for before it is signed.
/// Asked with `revision` true, the extra `revision` string compares the stored properties including inherited formatting. It excludes layout
/// coordinates, so typing earlier in the document need not refresh a field inspector.
/// With `geometry` true, return the id and `flows` for painting. Also asking
/// for `revision` adds the revision and `floats` for tracking changes.
/// Each record is about the field's character, so whoever lays the document out adds where its box
/// stands.
pub const FIELDS: &str = "fields";

/// The character a field is in the text.
pub const OBJECT: char = '\u{FFFC}';
/// No box stands smaller than a point or larger than four thousand a side.
const SIDES: (i64, i64) = (64, 4000 * 64);
/// The box of a field nothing sensible is stored for: 150 points by 18.
const FALLBACK: (i64, i64) = (150 * 64, 18 * 64);

/// The box a field of a kind has where it says none of its own, in 1/64 point: a date is short,
/// a signature and a stamp are tall, initials are small; anything else is a line of words.
pub fn usual(kind: Option<&str>) -> (i64, i64) {
    match kind {
        Some("date") => (69 * 64, 18 * 64),
        Some("signature" | "stamp") => (12_000, 60 * 64),
        Some("initials") => (6_192, 2_064),
        _ => FALLBACK,
    }
}

/// The kind a field says it is.
fn kind(props: &Props) -> Option<&str> {
    text(props, KIND).map(|kind| &**kind)
}
/// The colour of a box that waits to be filled, and of one that was: of fields with no colour
/// of their own (`TINT`).
pub const EMPTY: Color = Color(0xFFF1_C2FF);
/// The colour of an empty field that must be filled before the document is signed.
pub const WAITED_FOR: Color = Color(0xFFD8_A8FF);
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

const WORDS: [&str; 11] =
    [FIELD, NAME, KIND, VALUE, PARTY, DATA, FORMAT, DIRECTION, SHOWN, CHOICES, CALENDAR];
const FLAGS: [&str; 5] = [REQUIRED, MANUAL, PAGE_RELATIVE, OTHER, SETTLED];
const NUMBERS: [&str; 7] = [WIDTH, HEIGHT, X, Y, TINT, INK, SHEET_INDEX];

fn key(name: &str) -> PropKey {
    // The same property names are read on every run of every paragraph.
    static KEYS: std::sync::LazyLock<std::collections::BTreeMap<&str, PropKey>> =
        std::sync::LazyLock::new(|| {
            WORDS
                .into_iter()
                .chain(FLAGS)
                .chain(NUMBERS)
                .map(|name| (name, prop_key(&Name::new(name), false)))
                .collect()
        });
    KEYS.get(name).copied().unwrap_or_else(|| prop_key(&Name::new(name), false))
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

/// The colour a field says for itself, whatever is stored.
fn tint(props: &Props) -> Option<Color> {
    colour(props, TINT)
}

/// A colour a field keeps under this name, whatever is stored.
fn colour(props: &Props, name: &str) -> Option<Color> {
    match props.get(key(name)) {
        Some(AttrValue::Int(color)) => u32::try_from(*color).ok().map(Color),
        _ => None,
    }
}

/// The colours that mark the fields of a document on its pages, for whoever takes them off a
/// file that is signed and kept: the usual ones, and what fields say for themselves. A box that
/// waits to be filled and has a colour of its own is told from a filled one of that colour by
/// where it stands (`fields` says each field's `tint` and whether it is `filled`).
pub fn colours(doc: &Document) -> Vec<Color> {
    let mut boxes = vec![EMPTY, FILLED, WAITED_FOR];
    for node in ed_api::text_blocks(doc) {
        let Body::Inline(runs) = node.body() else { continue };
        for run in runs.iter().filter(|run| run.is_live() && text(run.props(), FIELD).is_some()) {
            if let Some(own) = tint(run.props()).filter(|own| !boxes.contains(own)) {
                boxes.push(own);
            }
        }
    }
    boxes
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

/// A box no taller than this holds one line of words.
const ONE_LINE: i64 = 30 * 64;

/// Whether a field's words stand in its line as the text around them does and go on over lines
/// with it: one that is filled with words, by whoever writes the document — no party fills it —,
/// stands in its line and is a single line tall. Any other field is a box of the size it says.
pub fn flows(props: &Props) -> bool {
    let drawn = text(props, KIND).is_some_and(|kind| DRAWN.contains(&&**kind));
    let floats = far(props, X).zip(far(props, Y)).is_some();
    // What it shows is words: an empty line of them is a box still.
    let shown = text(props, SHOWN).or_else(|| text(props, VALUE));
    shown.is_some_and(|words| !words.is_empty())
        && text(props, VALUE).is_some()
        && !drawn
        && !floats
        && text(props, PARTY).is_none()
        && i64::from(side(props, HEIGHT, usual(kind(props)).1).0) <= ONE_LINE
}

fn look(props: &Props, style: &mut TextStyle) {
    if text(props, FIELD).is_none() {
        return;
    }
    let value = text(props, VALUE);
    let drawn = text(props, KIND).is_some_and(|kind| DRAWN.contains(&&**kind));
    let flows = flows(props);
    // A field with a colour of its own is filled with it, waiting or not.
    let own = tint(props);
    let filled = own.unwrap_or(FILLED);
    let shown = match value {
        Some(src) if drawn && picture_address(src) => Shown::Picture(Arc::clone(src)),
        Some(value) if text(props, KIND).is_some_and(|kind| &**kind == "date") => {
            let format = text(props, FORMAT).map(|format| &**format);
            let from_left = text(props, DIRECTION).is_some_and(|dir| &**dir == "ltr");
            Shown::Boxed {
                text: Arc::from(date_text(value, format, from_left)),
                fill: filled,
                flows,
                fits: false,
            }
        }
        // What was chosen of several is read as a list, in the script it is written in.
        Some(value)
            if text(props, SHOWN).is_none()
                && text(props, KIND).is_some_and(|kind| &**kind == "multi")
                && value.contains(BETWEEN) =>
        {
            let arabic = value.chars().find_map(ed_api::inline::strong) == Some(true);
            let listed = value.split(BETWEEN).collect::<Vec<_>>().join(if arabic { "، " } else { ", " });
            Shown::Boxed { text: Arc::from(listed), fill: filled, flows, fits: false }
        }
        Some(value) => Shown::Boxed {
            text: Arc::clone(text(props, SHOWN).unwrap_or(value)),
            fill: filled,
            flows,
            fits: false,
        },
        None => {
            let name = text(props, NAME).map_or_else(|| Arc::from(""), Arc::clone);
            if let Some(ink) = colour(props, INK) {
                style.color = ink;
            }
            // The name of what is drawn into its box later is plain words, not the looks of the line.
            if drawn {
                style.bold = false;
                style.italic = false;
                style.size = style.size.min(DRAWN_NAME);
            }
            // A field the document waits for stands out among the empty ones.
            let must = drawn || matches!(props.get(key(REQUIRED)), Some(AttrValue::Bool(true)));
            Shown::Boxed {
                text: name,
                fill: own.unwrap_or(if must { WAITED_FOR } else { EMPTY }),
                flows: false,
                // What is drawn into its box later is as large as the box says: its name fits it.
                fits: drawn,
            }
        }
    };
    let said = side(props, HEIGHT, usual(kind(props)).1);
    // A box of one line of words in its line is as tall as the line of its text, whatever height it says,
    // as the old chips were: twenty for text of fourteen. What is drawn, a box that floats and a taller
    // box keep theirs.
    let floats = far(props, X).zip(far(props, Y)).is_some();
    let words = !drawn && !floats;
    let height = if words && i64::from(said.0) <= ONE_LINE {
        Au(i32::try_from(i64::from(style.size.0).saturating_mul(20).div_euclid(14)).unwrap_or(said.0))
            .max(Au(64))
    } else {
        said
    };
    style.object = Some(Object {
        shown,
        width: side(props, WIDTH, usual(kind(props)).0),
        height,
        float: far(props, X).zip(far(props, Y)),
        page_relative: props.get(key(PAGE_RELATIVE)) == Some(&AttrValue::Bool(true)),
        sheet_index: match props.get(key(SHEET_INDEX)) {
            Some(AttrValue::Int(index)) => usize::try_from(*index).ok(),
            _ => None,
        },
        wrap: false,
        clear: false,
        behind: false,
        said: None,
        carried: Some(Arc::from(carried(props))),
        // What is drawn into a box — a signature, initials, a stamp — stands in the middle of its line,
        // as the old editor set such boxes.
        middle: drawn,
    });
}

/// What a field is, written out for a clipboard: the command that puts one in and what it is told,
/// all but the field's name for the application — a field put in again is another field. Each
/// value says its kind first: a word, a whole number, yes.
fn carried(props: &Props) -> String {
    let words = [
        ("type", KIND),
        ("name", NAME),
        ("value", VALUE),
        ("party", PARTY),
        ("data", DATA),
        ("shown", SHOWN),
        ("choices", CHOICES),
        ("format", FORMAT),
        ("dir", DIRECTION),
        ("calendar", CALENDAR),
    ];
    let mut told: Vec<(&str, AttrValue)> = Vec::new();
    // The name it had: it has it again where it is brought to a document with no field so named.
    if let Some(id) = text(props, FIELD) {
        told.push((WAS, AttrValue::Str(Arc::clone(id))));
    }
    for (arg, prop) in words {
        if let Some(value) = text(props, prop) {
            told.push((arg, AttrValue::Str(Arc::clone(value))));
        }
    }
    for (arg, prop) in
        [("width", WIDTH), ("height", HEIGHT), ("x", X), ("y", Y), ("tint", TINT), ("ink", INK)]
    {
        if let Some(AttrValue::Int(value)) = props.get(key(prop)) {
            told.push((arg, AttrValue::Int(*value)));
        }
    }
    for (arg, prop) in
        [("required", REQUIRED), ("other", OTHER), ("manual", MANUAL), ("page-relative", PAGE_RELATIVE)]
    {
        if props.get(key(prop)) == Some(&AttrValue::Bool(true)) {
            told.push((arg, AttrValue::Bool(true)));
        }
    }
    ed_api::carried::write(INSERT_FIELD, &told)
}

/// How far a field that floats stands from its block's corner one way, whatever is stored.
fn far(props: &Props, name: &str) -> Option<Au> {
    match props.get(key(name)) {
        Some(AttrValue::Int(far)) => i32::try_from((*far).clamp(-FAR, FAR)).ok().map(Au),
        _ => None,
    }
}

/// What a field carried on a clipboard says of the name it had (`carried`).
pub const WAS: &str = "was";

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
    for node in ed_api::text_blocks(doc) {
        let Body::Inline(runs) = node.body() else { continue };
        found.extend(
            runs.iter().filter(|run| run.is_live()).filter_map(|run| text(run.props(), FIELD).cloned()),
        );
    }
    found
}

/// Whether a field says it is settled.
fn settled(props: &Props) -> bool {
    matches!(props.get(key(SETTLED)), Some(AttrValue::Bool(true)))
}

/// Settle the filled fields of a party, or of everyone.
fn settle(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let party = match args.get("party") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(party)) if !party.is_empty() && plain(party, LONGEST_ID) => {
            Some(Arc::clone(party))
        }
        Some(_) => return Err(CommandError::BadArg(Arc::from("party"))),
    };
    let mut found: Vec<(NodeId, u64, u64)> = Vec::new();
    for node in text_nodes(tx.doc()) {
        let Some(holder) = tx.doc().node(node) else { continue };
        let Body::Inline(runs) = holder.body() else { continue };
        let mut end = 0_u64;
        for run in runs.iter().filter(|run| run.is_live()) {
            let at = end;
            end = at.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(u64::MAX));
            let props = run.props();
            let theirs = party.as_ref().is_none_or(|party| text(props, PARTY) == Some(party));
            let filled = text(props, FIELD).is_some() && text(props, VALUE).is_some();
            if theirs && filled && !settled(props) {
                found.push((node, at, end));
            }
        }
    }
    for (node, from, to) in &found {
        tx.set_props(*node, *from, *to, vec![(key(SETTLED), Some(AttrValue::Bool(true)))])?;
    }
    Ok(if found.is_empty() { Applied::NotApplicable } else { Applied::Yes })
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
    let geometry = args.get("geometry") == Some(&AttrValue::Bool(true));
    let mut found = Vec::new();
    for holder in ed_api::text_blocks(doc) {
        let node = holder.id();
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
            let mut field = Args::new().with("id", AttrValue::Str(Arc::clone(id)));
            if flows(props) {
                field = field.with("flows", AttrValue::Bool(true));
            }
            let versioned = args.get("revision") == Some(&AttrValue::Bool(true));
            if !geometry || versioned {
                field = field.with("floats", AttrValue::Bool(far(props, X).zip(far(props, Y)).is_some()));
            }
            if versioned {
                let revision = format!("{:032x}", props.content_hash());
                field = field.with("revision", AttrValue::Str(Arc::from(revision)));
            }
            if geometry {
                found.push(Told { object: true, said: field, at: Some((node, at)), of: None });
                continue;
            }
            field = field.with("required", AttrValue::Bool(must)).with("filled", AttrValue::Bool(filled));
            if props.get(key(PAGE_RELATIVE)) == Some(&AttrValue::Bool(true)) {
                field = field.with("page-relative", AttrValue::Bool(true));
            }
            // Only a settled field says so.
            if settled(props) {
                field = field.with("settled", AttrValue::Bool(true));
            }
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
                ("choices", CHOICES),
                ("calendar", CALENDAR),
            ];
            for (arg, prop) in words {
                if let Some(said) = text(props, prop) {
                    field = field.with(arg, AttrValue::Str(Arc::clone(said)));
                }
            }
            if props.get(key(MANUAL)) == Some(&AttrValue::Bool(true)) {
                field = field.with("manual", AttrValue::Bool(true));
            }
            if props.get(key(OTHER)) == Some(&AttrValue::Bool(true)) {
                field = field.with("other", AttrValue::Bool(true));
            }
            if let Some(own) = tint(props) {
                field = field.with("tint", AttrValue::Int(i64::from(own.0)));
            }
            if let Some(ink) = colour(props, INK) {
                field = field.with("ink", AttrValue::Int(i64::from(ink.0)));
            }
            // The height it says, which its box may be drawn taller than to hold its words.
            field = field
                .with("said-height", AttrValue::Int(i64::from(side(props, HEIGHT, usual(kind(props)).1).0)));
            found.push(Told { object: true, said: field, at: Some((node, at)), of: None });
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
            // A field that is settled is no longer its party's to fill.
            let fills = text(&props, FIELD).is_some()
                && text(&props, PARTY).is_some_and(|who| &**who == party)
                && !settled(&props);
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

/// What a command says of one of a field's own colours, checked: a colour, or nothing to take it away.
fn tinted(args: &Args, arg: &str, prop: &str) -> Result<Option<(PropKey, Option<AttrValue>)>, CommandError> {
    match args.get(arg) {
        None => Ok(None),
        Some(AttrValue::Null) => Ok(Some((key(prop), None))),
        Some(AttrValue::Int(color)) if u32::try_from(*color).is_ok() => {
            Ok(Some((key(prop), Some(AttrValue::Int(*color)))))
        }
        Some(_) => Err(CommandError::BadArg(Arc::from(arg))),
    }
}

/// End both parts of a page anchor when a field returns to the text.
fn placement(args: &Args, changes: &mut Vec<(PropKey, Option<AttrValue>)>) -> Result<(), CommandError> {
    let inline = ["x", "y"].iter().any(|arg| matches!(args.get(arg), Some(AttrValue::Null)));
    if inline || matches!(args.get("page-relative"), Some(AttrValue::Bool(false) | AttrValue::Null)) {
        changes.push((key(PAGE_RELATIVE), None));
        changes.push((key(SHEET_INDEX), None));
        return Ok(());
    }
    match args.get("page-relative") {
        None => {}
        Some(AttrValue::Bool(true)) => changes.push((key(PAGE_RELATIVE), Some(AttrValue::Bool(true)))),
        _ => return Err(CommandError::BadArg(Arc::from("page-relative"))),
    }
    match args.get("sheet-index") {
        None => {}
        Some(AttrValue::Int(index @ 0..=5000)) => {
            changes.push((key(SHEET_INDEX), Some(AttrValue::Int(*index))));
        }
        Some(AttrValue::Null) => changes.push((key(SHEET_INDEX), None)),
        _ => return Err(CommandError::BadArg(Arc::from("sheet-index"))),
    }
    Ok(())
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
    match args.get("choices") {
        None => {}
        Some(AttrValue::Null) => changes.push((key(CHOICES), None)),
        Some(AttrValue::Str(text)) if text.is_empty() => changes.push((key(CHOICES), None)),
        Some(AttrValue::Str(text)) if plain(text, LONGEST_DATA) => {
            // Each choice once, with something in it, without the room around it.
            let choices: Vec<&str> = text.split(BETWEEN).map(str::trim).collect();
            let twice = choices
                .iter()
                .enumerate()
                .any(|(at, choice)| choices.iter().skip(at.saturating_add(1)).any(|other| other == choice));
            if twice || choices.len() > MOST_CHOICES || choices.iter().any(|choice| choice.is_empty()) {
                return Err(bad("choices"));
            }
            let kept = choices.join(&BETWEEN.to_string());
            changes.push((key(CHOICES), Some(AttrValue::Str(Arc::from(kept)))));
        }
        Some(_) => return Err(bad("choices")),
    }
    for (arg, prop) in [("settled", SETTLED), ("required", REQUIRED), ("other", OTHER), ("manual", MANUAL)] {
        match args.get(arg) {
            None => {}
            Some(AttrValue::Bool(true)) => changes.push((key(prop), Some(AttrValue::Bool(true)))),
            Some(AttrValue::Bool(false) | AttrValue::Null) => changes.push((key(prop), None)),
            Some(_) => return Err(bad(arg)),
        }
    }
    match args.get("type") {
        None => {}
        Some(AttrValue::Str(kind)) if KINDS.contains(&&**kind) => {
            changes.push((key(KIND), Some(AttrValue::Str(Arc::clone(kind)))));
        }
        Some(_) => return Err(bad("type")),
    }
    let known = [
        ("format", FORMAT, &FORMATS[..]),
        ("dir", DIRECTION, &["ltr", "rtl"][..]),
        ("calendar", CALENDAR, &[HIJRI][..]),
    ];
    for (arg, prop, known) in known {
        match args.get(arg) {
            None => {}
            Some(AttrValue::Null) => changes.push((key(prop), None)),
            Some(AttrValue::Str(said)) if known.contains(&&**said) => {
                changes.push((key(prop), Some(AttrValue::Str(Arc::clone(said)))));
            }
            Some(_) => return Err(bad(arg)),
        }
    }
    placement(args, &mut changes)?;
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
    changes.extend(tinted(args, "tint", TINT)?);
    changes.extend(tinted(args, "ink", INK)?);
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

/// Whether a field of this kind with these choices may be filled with this value: a field that is
/// chosen from, and says what may be chosen, takes one of its choices — a `multi` any of them, each
/// once.
fn chosen(kind: Option<&str>, choices: Option<&str>, value: Option<&str>, other: bool) -> bool {
    let (Some(kind), Some(choices), Some(value)) = (kind, choices, value) else {
        return true;
    };
    // A field that also takes the filler's own words takes any.
    if !CHOSEN.contains(&kind) || other {
        return true;
    }
    let known = |one: &str| choices.split(BETWEEN).any(|choice| choice == one);
    if kind != "multi" {
        return known(value);
    }
    let picked: Vec<&str> = value.split(BETWEEN).collect();
    let twice = picked
        .iter()
        .enumerate()
        .any(|(at, one)| picked.iter().skip(at.saturating_add(1)).any(|other| other == one));
    !twice && picked.iter().all(|one| known(one))
}

/// Whether a field of this kind may be filled with this value as a date: a field of dates takes a
/// year of four digits, a month and a day, as digits with `-` between (`2026-09-08`) — a month there
/// is, and a day no month is longer than, in whatever calendar the field keeps.
fn dated(kind: Option<&str>, value: Option<&str>, hijri: bool) -> bool {
    let (Some("date"), Some(value)) = (kind, value) else {
        return true;
    };
    let digits = |part: &str, most: usize| -> Option<u32> {
        let plain = !part.is_empty() && part.len() <= most && part.bytes().all(|byte| byte.is_ascii_digit());
        plain.then(|| part.parse().ok()).flatten()
    };
    let mut parts = value.split('-');
    let (year, month, day) = (parts.next(), parts.next(), parts.next());
    let year = year.filter(|year| year.len() == 4).and_then(|year| digits(year, 4));
    let month = month.and_then(|month| digits(month, 2));
    let day = day.and_then(|day| digits(day, 2));
    parts.next().is_none()
        && year.is_some()
        && month.is_some_and(|month| (1..=12).contains(&month))
        && day.is_some_and(|day| (1..=if hijri { 30 } else { 31 }).contains(&day))
}

/// What a field would say of its kind, its choices and its value once `changes` are made to `now`,
/// and whether that value may fill it.
fn fits(now: &Props, changes: &[(PropKey, Option<AttrValue>)]) -> bool {
    let after = |name: &str| {
        let said = changes.iter().rev().find(|(prop, _)| *prop == key(name));
        match said {
            Some((_, Some(AttrValue::Str(said)))) => Some(said.to_string()),
            Some(_) => None,
            None => text(now, name).map(ToString::to_string),
        }
    };
    // Whether it also takes the filler's own words, as it will say once the changes are made.
    let other = changes.iter().rev().find(|(prop, _)| *prop == key(OTHER)).map_or_else(
        || now.get(key(OTHER)) == Some(&AttrValue::Bool(true)),
        |(_, said)| *said == Some(AttrValue::Bool(true)),
    );
    let hijri = after(CALENDAR).as_deref() == Some(HIJRI);
    chosen(after(KIND).as_deref(), after(CHOICES).as_deref(), after(VALUE).as_deref(), other)
        && dated(after(KIND).as_deref(), after(VALUE).as_deref(), hijri)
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
    if !fits(&Props::default(), &changes) {
        return Err(CommandError::BadArg(Arc::from("value")));
    }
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
    // A field that is chosen from is filled with what may be chosen, whichever of the two is said.
    let now = tx.doc().ids_between(node, from, to).and_then(|ids| {
        ids.iter().find_map(|range| tx.doc().char_props(range).into_iter().next().map(|(_, props)| props))
    });
    let now = now.unwrap_or_default();
    if !fits(&now, &changes) {
        return Err(CommandError::BadArg(Arc::from("value")));
    }
    // What a settled field was filled with stands, unless the command unsettles it.
    let unsettles = changes.iter().any(|(prop, value)| *prop == key(SETTLED) && value.is_none());
    let refills = changes.iter().any(|(prop, _)| *prop == key(VALUE) || *prop == key(SHOWN));
    if settled(&now) && refills && !unsettles {
        return Err(CommandError::BadArg(Arc::from("value")));
    }
    if args.get("at-caret") == Some(&AttrValue::Bool(true)) {
        return tx.move_object(node, from, to, changes);
    }
    tx.set_props(node, from, to, changes)?;
    Ok(Applied::Yes)
}

fn pick(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    use ed_api::model::Side;
    let Some((node, from, to)) = find(tx.doc(), named(args)?) else {
        return Ok(Applied::NotApplicable);
    };
    let (anchor, head) =
        (tx.doc().anchor_at(node, from, Side::Before), tx.doc().anchor_at(node, to, Side::After));
    let (Some(anchor), Some(head)) = (anchor, head) else {
        return Ok(Applied::NotApplicable);
    };
    tx.select(Some(ed_api::Selection { anchor, head }));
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
        for name in WORDS {
            r.prop(spec(name, ValueType::Str))?;
        }
        for name in FLAGS {
            r.prop(spec(name, ValueType::Bool))?;
        }
        r.command(&Name::new(SETTLE_FIELDS), settle)?;
        for name in NUMBERS {
            r.prop(spec(name, ValueType::Int))?;
        }
        r.text_style(look);
        r.command(&Name::new(INSERT_FIELD), insert)?;
        r.command(&Name::new(SET_FIELD), set)?;
        r.command(&Name::new(REMOVE_FIELD), remove)?;
        r.command(&Name::new(PICK_FIELD), pick)?;
        r.answer(&Name::new(FIELDS), told)?;
        Ok(())
    }
}
