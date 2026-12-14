//! Pictures in a line of text. A picture is one character of the text, the object replacement
//! character, carrying where the picture is fetched from and how large it stands; so a caret can stand
//! beside it and it is picked, erased and moved like a letter.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::display::Color;
use ed_api::inline::{Object, Shown, TextStyle, picture_address};
use ed_api::model::{AttrValue, Body, Document, NodeId, PropKey, Props, TextProps};
use ed_api::{
    Applied, Args, CommandError, Name, Plugin, PropSpec, RegisterError, Registrar, Scope, Told, Tx,
    ValueType, prop_key,
};

pub const ID: &str = "image";
/// Where the picture is fetched from: an address starting with `https://`, `http://` or one `/`.
pub const IMAGE: &str = "image";
/// How large it stands, in 1/64 point.
pub const WIDTH: &str = "image-width";
pub const HEIGHT: &str = "image-height";

/// On a picture that floats: how far it stands across from the edge where its block's lines start, and
/// how far down from the block's top, in 1/64 point. A picture that says both takes no room in its line
/// and is drawn over the page.
pub const X: &str = "image-x";
pub const Y: &str = "image-y";
/// What a picture that is one colour is written as instead of an address: this, then the colour as
/// eight digits of sixteen, red, green, blue and how solid.
pub const FILL: &str = "fill:";

/// Words for whoever cannot see the picture: read aloud in its place, and kept with it in a Word file.
pub const ALT: &str = "image-alt";
/// Put a picture at the caret: `src`, `width`, `height`, `x` and `y` for one that floats, and `alt`
/// for what it shows in words.
pub const INSERT_IMAGE: &str = "insert-image";
/// Take a picture out of the document: the one picked, or — one that floats cannot be picked —
/// the picture that is `index` among the document's pictures, as `images` tells them.
pub const REMOVE_IMAGE: &str = "remove-image";
/// Show another picture in a picture's place — what is left of it once it is cut to a part of
/// itself, kept by the application as a file of its own: `src`, `width` and `height` as
/// `insert-image` takes them, for the picture picked or the one that is `index`. Where it
/// stands, what it says in words and whether it floats stay; one that is kept as it is, is.
/// With no `width` and `height` only where it is had from changes — the application keeps the
/// file somewhere else — and that is done to a picture that is kept as it is, too.
pub const SET_IMAGE_SOURCE: &str = "set-image-source";
/// Say in words what a picture shows — the one that is picked, or the one that is `index` among
/// the document's —: `value`, a line of up to a thousand bytes; an empty one, or none, takes
/// the words away.
pub const SET_IMAGE_ALT: &str = "set-image-alt";
const LONGEST_ALT: usize = 1000;
/// Give the one picture that is picked another `width` and `height` — or, with `index`, the picture
/// of that number among the document's pictures, as `images` tells them: one that floats is not
/// picked.
pub const SET_IMAGE_SIZE: &str = "set-image-size";

/// The character a picture is in the text.
pub const OBJECT: char = '\u{FFFC}';
/// No picture stands smaller than a point or larger than four thousand a side.
const SIDES: (i64, i64) = (64, 4000 * 64);
/// The side a picture stands with when none that makes sense is stored.
const FALLBACK: i64 = 100 * 64;

/// Say where a picture stands: the picture that is `index` among the document's pictures in
/// reading order, counted from none, as `images` tells them. With `x` and `y` it floats there,
/// in 1/64 point from its block's corner; with neither it stands in its line again.
pub const SET_IMAGE_PLACE: &str = "set-image-place";
/// True on a picture that floats and whose block's text goes round it: its lines end before
/// the picture or start after it, and none stands under it. Otherwise the picture lies over
/// the text.
pub const WRAP: &str = "image-wrap";
/// True on a picture the text goes round: no line stands beside it, the text goes on under it, as
/// Word's wrapping top and bottom.
pub const CLEAR: &str = "image-clear";
/// True on a picture that floats from the sheet's corner: its `image-x` and `image-y` are counted
/// from the top left of the page its block starts on, not from its block's corner.
pub const PAGE: &str = "image-page";
/// True on a picture that floats under the text of its page, as a letterhead or a watermark lies.
pub const BEHIND: &str = "image-behind";
/// Say whether the text of a floating picture's block goes round it: the picture that is
/// `index` among the document's, `value` true or false; with `clear` true, only above and under it.
pub const SET_IMAGE_WRAP: &str = "set-image-wrap";
/// True on a picture that keeps its size and its place: nothing makes it larger or moves it
/// until that is taken off.
pub const LOCKED: &str = "image-locked";
/// Say whether a picture keeps its size and its place: the picture that is `index` among the
/// document's, or the one picked; `value` true or false.
pub const SET_IMAGE_LOCK: &str = "set-image-lock";

/// A question: every picture of the document in reading order, each with whether it `floats`, the
/// address it is had from (`src`), unless the picture itself is written into the document (asked
/// with `whole`, that picture too, however long it is), what
/// it shows in words (`alt`) where that is said, and of one that floats how far `across` and
/// `down` from its block's corner it stands. Each
/// record is about the picture's character, so whoever lays the document out adds where its box
/// stands: what a hand that drags its corner needs.
pub const IMAGES: &str = "images";

fn told(doc: &Document, args: &Args) -> Vec<Told> {
    let whole = args.get("whole") == Some(&AttrValue::Bool(true));
    let mut found = Vec::new();
    for holder in ed_api::text_blocks(doc) {
        let node = holder.id();
        let Body::Inline(runs) = holder.body() else { continue };
        let mut end = 0_u64;
        for run in runs.iter().filter(|run| run.is_live()) {
            let start = end;
            let units = u64::try_from(run.text().encode_utf16().count()).unwrap_or(u64::MAX);
            end = start.saturating_add(units);
            if !run.props().get(key(IMAGE)).is_some_and(is_source) {
                continue;
            }
            let floats =
                [X, Y].iter().all(|name| matches!(run.props().get(key(name)), Some(AttrValue::Int(_))));
            // Pictures side by side with one look are one run: each character is a picture.
            for at in start..end {
                let mut said = Args::new()
                    .with("floats", AttrValue::Bool(floats))
                    .with("block", AttrValue::Str(Arc::from(node.to_string())))
                    .with("offset", AttrValue::Int(i64::try_from(at).unwrap_or(i64::MAX)));
                // Where the picture is had from, unless the picture itself is written there.
                if let Some(AttrValue::Str(src)) = run.props().get(key(IMAGE))
                    && (whole || !src.starts_with("data:"))
                {
                    said = said.with("src", AttrValue::Str(Arc::clone(src)));
                }
                if let Some(AttrValue::Str(alt)) =
                    run.props().get(key(ALT)).filter(|alt| words(Some(alt)).is_ok())
                {
                    said = said.with("alt", AttrValue::Str(Arc::clone(alt)));
                }
                if run.props().get(key(LOCKED)) == Some(&AttrValue::Bool(true)) {
                    said = said.with("locked", AttrValue::Bool(true));
                }
                for (name, told) in [(WRAP, "wraps"), (CLEAR, "clear"), (PAGE, "page"), (BEHIND, "behind")] {
                    if floats && run.props().get(key(name)) == Some(&AttrValue::Bool(true)) {
                        said = said.with(told, AttrValue::Bool(true));
                    }
                }
                // Of one that floats: how far from its block's corner, for a hand that moves it.
                if let (true, Some(AttrValue::Int(across)), Some(AttrValue::Int(down))) =
                    (floats, run.props().get(key(X)), run.props().get(key(Y)))
                {
                    said = said.with("across", AttrValue::Int(*across)).with("down", AttrValue::Int(*down));
                }
                found.push(Told { object: true, said, at: Some((node, at)), of: None });
            }
        }
    }
    found
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Image;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Image)
}

fn key(name: &str) -> PropKey {
    prop_key(&Name::new(name), false)
}

/// The colour a picture is, if it is written as one colour.
fn colour(src: &str) -> Option<Color> {
    let digits = src.strip_prefix(FILL).filter(|digits| digits.len() == 8)?;
    u32::from_str_radix(digits, 16).ok().map(Color)
}

fn is_source(value: &AttrValue) -> bool {
    matches!(value, AttrValue::Str(src) if picture_address(src) || colour(src).is_some())
}

/// How far a picture floats, either way.
const FAR: i64 = 4000 * 64;

/// A side as it is stored, whatever is stored: between the smallest and the largest.
fn side(props: &Props, name: &str) -> Au {
    let stored = match props.get(key(name)) {
        Some(AttrValue::Int(side)) => (*side).clamp(SIDES.0, SIDES.1),
        _ => FALLBACK,
    };
    Au(i32::try_from(stored).unwrap_or(i32::MAX))
}

fn look(props: &Props, style: &mut TextStyle) {
    if let Some(AttrValue::Str(src)) = props.get(key(IMAGE)).filter(|src| is_source(src)) {
        let far = |name: &str| match props.get(key(name)) {
            Some(AttrValue::Int(far)) => i32::try_from((*far).clamp(-FAR, FAR)).ok().map(Au),
            _ => None,
        };
        let shown = match colour(src) {
            Some(fill) => Shown::Boxed { text: Arc::from(""), fill, flows: false, fits: false },
            None => Shown::Picture(Arc::clone(src)),
        };
        style.object = Some(Object {
            shown,
            width: side(props, WIDTH),
            height: side(props, HEIGHT),
            float: far(X).zip(far(Y)),
            page_relative: props.get(key(PAGE)) == Some(&AttrValue::Bool(true)),
            sheet_index: None,
            wrap: props.get(key(WRAP)) == Some(&AttrValue::Bool(true)),
            clear: props.get(key(CLEAR)) == Some(&AttrValue::Bool(true)),
            behind: props.get(key(BEHIND)) == Some(&AttrValue::Bool(true)),
            said: match props.get(key(ALT)) {
                Some(AttrValue::Str(said)) if !said.is_empty() => Some(Arc::clone(said)),
                _ => None,
            },
            carried: None,
            middle: false,
        });
    }
}

/// The two sides a command is given, if both make sense.
fn sides(args: &Args) -> Result<(AttrValue, AttrValue), CommandError> {
    let read = |name: &str| match args.get(name) {
        Some(AttrValue::Int(side)) if (SIDES.0..=SIDES.1).contains(side) => Ok(AttrValue::Int(*side)),
        _ => Err(CommandError::BadArg(Arc::from(name))),
    };
    Ok((read("width")?, read("height")?))
}

fn insert(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let src =
        args.get("src").filter(|src| is_source(src)).ok_or_else(|| CommandError::BadArg(Arc::from("src")))?;
    let (width, height) = sides(args)?;
    let Some((node, at)) = tx.head() else {
        return Ok(Applied::NotApplicable);
    };
    let mut far = Vec::new();
    for (arg, prop) in [("x", X), ("y", Y)] {
        match args.get(arg) {
            None | Some(AttrValue::Null) => {}
            Some(AttrValue::Int(units)) if (-FAR..=FAR).contains(units) => {
                far.push((key(prop), Some(AttrValue::Int(*units))));
            }
            Some(_) => return Err(CommandError::BadArg(Arc::from(arg))),
        }
    }
    let alt = words(args.get("alt"))?;
    let beside = tx.doc().inherited_at(node, at).unwrap_or_default();
    let props = beside
        .with(&[(key(IMAGE), Some(src.clone())), (key(WIDTH), Some(width)), (key(HEIGHT), Some(height))])
        .with(&far)
        .with(&[(key(ALT), alt)]);
    let mut text = [0u8; 4];
    tx.insert_text(node, at, OBJECT.encode_utf8(&mut text), TextProps::Set(props))?;
    tx.place_caret(node, at.saturating_add(1))?;
    Ok(Applied::Yes)
}

/// What a picture's character says, for whoever brings a picture from elsewhere: where it is had
/// from, how large it stands and what it shows in words — checked as the commands check them;
/// nothing where one of them makes no sense.
pub fn brought(
    src: &AttrValue,
    width: &AttrValue,
    height: &AttrValue,
    alt: Option<&AttrValue>,
) -> Option<Vec<(PropKey, Option<AttrValue>)>> {
    let side = |side: &AttrValue| matches!(side, AttrValue::Int(side) if (SIDES.0..=SIDES.1).contains(side));
    if !is_source(src) || !side(width) || !side(height) {
        return None;
    }
    let alt = words(alt).ok()?;
    Some(vec![
        (key(IMAGE), Some(src.clone())),
        (key(WIDTH), Some(width.clone())),
        (key(HEIGHT), Some(height.clone())),
        (key(ALT), alt),
    ])
}

/// Where a picture brought from elsewhere floats, checked as `set-image-place` checks it: `x` and
/// `y` in 1/64 point, from the sheet's corner with `page`, under the text with `behind`, the text
/// round it with `wrap`. Nothing for a picture that stands in its line; `None` where it makes no sense.
pub fn floating(
    x: Option<&AttrValue>,
    y: Option<&AttrValue>,
    flags: [Option<&AttrValue>; 4],
) -> Option<Vec<(PropKey, Option<AttrValue>)>> {
    let far = |said: Option<&AttrValue>| match said {
        None => Some(None),
        Some(AttrValue::Int(units)) if (-FAR..=FAR).contains(units) => Some(Some(AttrValue::Int(*units))),
        Some(_) => None,
    };
    let (x, y) = (far(x)?, far(y)?);
    if x.is_none() {
        return (y.is_none() && flags.iter().all(Option::is_none)).then(Vec::new);
    }
    let mut found = vec![(key(X), x), (key(Y), Some(y?))];
    for (said, name) in flags.into_iter().zip([PAGE, BEHIND, WRAP, CLEAR]) {
        match said {
            None | Some(AttrValue::Bool(false)) => {}
            Some(AttrValue::Bool(true)) => found.push((key(name), Some(AttrValue::Bool(true)))),
            Some(_) => return None,
        }
    }
    Some(found)
}

/// What is said in words of a picture, checked: a line, not too long; nothing for no words.
fn words(said: Option<&AttrValue>) -> Result<Option<AttrValue>, CommandError> {
    match said {
        None | Some(AttrValue::Null) => Ok(None),
        Some(AttrValue::Str(said)) if said.is_empty() => Ok(None),
        Some(AttrValue::Str(said)) if said.len() <= LONGEST_ALT && !said.chars().any(char::is_control) => {
            Ok(Some(AttrValue::Str(Arc::clone(said))))
        }
        Some(_) => Err(CommandError::BadArg(Arc::from("alt"))),
    }
}

/// The one picture that is picked, with nothing else: its block and where it stands.
fn picked(tx: &Tx<'_>) -> Option<(NodeId, u64, u64)> {
    let (node, from, to) = tx.span().filter(|(_, from, to)| to.saturating_sub(*from) == 1)?;
    let ids = tx.doc().ids_between(node, from, to)?;
    let is_picture = ids
        .iter()
        .all(|range| tx.doc().char_props(range).iter().all(|(_, props)| props.get(key(IMAGE)).is_some()));
    is_picture.then_some((node, from, to))
}

/// The picture that is `index` among the document's pictures in reading order, counted from
/// none, as `images` tells them: its block and where it stands.
fn numbered(tx: &Tx<'_>, args: &Args) -> Result<(NodeId, u64, u64), CommandError> {
    let bad = || CommandError::BadArg(Arc::from("index"));
    let index = match args.get("index") {
        Some(AttrValue::Int(index)) => usize::try_from(*index).map_err(|_| bad())?,
        _ => return Err(bad()),
    };
    let found = told(tx.doc(), &Args::new());
    let (node, at) = found.get(index).and_then(|picture| picture.at).ok_or_else(bad)?;
    Ok((node, at, at.saturating_add(1)))
}

fn resize(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let (width, height) = sides(args)?;
    // The picture named by its number — one that floats cannot be picked — or the one picked.
    let found = if args.get("index").is_some() { Some(numbered(tx, args)?) } else { picked(tx) };
    let Some((node, from, to)) = found.filter(|found| !kept(tx, *found)) else {
        return Ok(Applied::NotApplicable);
    };
    tx.set_props(node, from, to, vec![(key(WIDTH), Some(width)), (key(HEIGHT), Some(height))])?;
    Ok(Applied::Yes)
}

/// Whether the picture at a stretch of text says it keeps its size and its place.
fn kept(tx: &Tx<'_>, (node, from, to): (NodeId, u64, u64)) -> bool {
    tx.doc().ids_between(node, from, to).is_some_and(|ids| {
        ids.iter().any(|range| {
            tx.doc()
                .char_props(range)
                .iter()
                .any(|(_, props)| props.get(key(LOCKED)) == Some(&AttrValue::Bool(true)))
        })
    })
}

fn lock(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null | AttrValue::Bool(false)) => None,
        Some(AttrValue::Bool(true)) => Some(AttrValue::Bool(true)),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let found = if args.get("index").is_some() { Some(numbered(tx, args)?) } else { picked(tx) };
    let Some((node, from, to)) = found.filter(|found| kept(tx, *found) != value.is_some()) else {
        return Ok(Applied::NotApplicable);
    };
    tx.set_props(node, from, to, vec![(key(LOCKED), value)])?;
    Ok(Applied::Yes)
}

fn stand(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let bad = |name: &str| CommandError::BadArg(Arc::from(name));
    let far = |name: &str| match args.get(name) {
        None | Some(AttrValue::Null) => Ok(None),
        Some(AttrValue::Int(units)) if (-FAR..=FAR).contains(units) => Ok(Some(AttrValue::Int(*units))),
        Some(_) => Err(bad(name)),
    };
    let (x, y) = (far("x")?, far("y")?);
    // Both or neither: a picture cannot float one way only.
    if x.is_some() != y.is_some() {
        return Err(bad("y"));
    }
    let (node, from, to) = numbered(tx, args)?;
    if kept(tx, (node, from, to)) {
        return Ok(Applied::NotApplicable);
    }
    let mut changes = vec![(key(X), x), (key(Y), y)];
    // A picture that stands in its line again is counted from nothing and lies over nothing.
    if changes.iter().all(|(_, value)| value.is_none()) {
        changes.extend([(key(PAGE), None), (key(BEHIND), None)]);
    }
    if args.get("at-caret") == Some(&AttrValue::Bool(true)) {
        return tx.move_object(node, from, to, changes);
    }
    tx.set_props(node, from, to, changes)?;
    Ok(Applied::Yes)
}

fn describe(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let said = words(args.get("value")).map_err(|_| CommandError::BadArg(Arc::from("value")))?;
    let found = if args.get("index").is_some() { Some(numbered(tx, args)?) } else { picked(tx) };
    let Some((node, from, to)) = found else {
        return Ok(Applied::NotApplicable);
    };
    tx.set_props(node, from, to, vec![(key(ALT), said)])?;
    Ok(Applied::Yes)
}

fn wrap(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null | AttrValue::Bool(false)) => None,
        Some(AttrValue::Bool(true)) => Some(AttrValue::Bool(true)),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let clear = match args.get("clear") {
        None | Some(AttrValue::Null | AttrValue::Bool(false)) => None,
        Some(AttrValue::Bool(true)) => value.clone(),
        Some(_) => return Err(CommandError::BadArg(Arc::from("clear"))),
    };
    let (node, from, to) = numbered(tx, args)?;
    let now = |name: &str| {
        tx.doc().ids_between(node, from, to).is_some_and(|ids| {
            ids.iter().any(|range| {
                tx.doc()
                    .char_props(range)
                    .iter()
                    .any(|(_, props)| props.get(key(name)) == Some(&AttrValue::Bool(true)))
            })
        })
    };
    if kept(tx, (node, from, to)) || (now(WRAP) == value.is_some() && now(CLEAR) == clear.is_some()) {
        return Ok(Applied::NotApplicable);
    }
    tx.set_props(node, from, to, vec![(key(WRAP), value), (key(CLEAR), clear)])?;
    Ok(Applied::Yes)
}

fn remove(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let found = if args.get("index").is_some() { Some(numbered(tx, args)?) } else { picked(tx) };
    let Some((node, from, to)) = found else {
        return Ok(Applied::NotApplicable);
    };
    tx.delete_text(node, from, to)?;
    tx.place_caret(node, from)?;
    Ok(Applied::Yes)
}

fn swap(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let src =
        args.get("src").filter(|src| is_source(src)).ok_or_else(|| CommandError::BadArg(Arc::from("src")))?;
    // With no size said the picture stays as large as it is, and only where it is had from
    // changes: that much is done to a picture that is kept as it is, too.
    let as_it_is = args.get("width").is_none() && args.get("height").is_none();
    let size = if as_it_is { None } else { Some(sides(args)?) };
    let found = if args.get("index").is_some() { Some(numbered(tx, args)?) } else { picked(tx) };
    let Some((node, from, to)) = found.filter(|found| as_it_is || !kept(tx, *found)) else {
        return Ok(Applied::NotApplicable);
    };
    let mut now = vec![(key(IMAGE), Some(src.clone()))];
    if let Some((width, height)) = size {
        now.extend([(key(WIDTH), Some(width)), (key(HEIGHT), Some(height))]);
    }
    tx.set_props(node, from, to, now)?;
    Ok(Applied::Yes)
}

impl Plugin for Image {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        // Text typed beside a picture does not become one.
        let spec = |name: &str, value| PropSpec {
            name: Name::new(name),
            value,
            inherits: false,
            on: Scope::Everywhere,
        };
        r.prop(spec(IMAGE, ValueType::Str))?;
        for name in [WIDTH, HEIGHT, X, Y] {
            r.prop(spec(name, ValueType::Int))?;
        }
        r.prop(spec(ALT, ValueType::Str))?;
        r.prop(spec(LOCKED, ValueType::Bool))?;
        r.prop(spec(WRAP, ValueType::Bool))?;
        r.prop(spec(CLEAR, ValueType::Bool))?;
        r.prop(spec(PAGE, ValueType::Bool))?;
        r.prop(spec(BEHIND, ValueType::Bool))?;
        r.command(&Name::new(SET_IMAGE_WRAP), wrap)?;
        r.command(&Name::new(SET_IMAGE_LOCK), lock)?;
        r.text_style(look);
        r.command(&Name::new(INSERT_IMAGE), insert)?;
        r.command(&Name::new(SET_IMAGE_SIZE), resize)?;
        r.command(&Name::new(SET_IMAGE_ALT), describe)?;
        r.command(&Name::new(SET_IMAGE_PLACE), stand)?;
        r.command(&Name::new(REMOVE_IMAGE), remove)?;
        r.command(&Name::new(SET_IMAGE_SOURCE), swap)?;
        r.answer(&Name::new(IMAGES), told)?;
        Ok(())
    }
}
