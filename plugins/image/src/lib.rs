//! Pictures in a line of text. A picture is one character of the text, the object replacement
//! character, carrying where the picture is fetched from and how large it stands; so a caret can stand
//! beside it and it is picked, erased and moved like a letter.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::display::Color;
use ed_api::inline::{Object, Shown, TextStyle, picture_address};
use ed_api::model::{AttrValue, Body, Document, PropKey, Props, TextProps};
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

/// Put a picture at the caret: `src`, `width`, `height`, and `x` and `y` for one that floats.
pub const INSERT_IMAGE: &str = "insert-image";
/// Give the one picture that is picked another `width` and `height`.
pub const SET_IMAGE_SIZE: &str = "set-image-size";

/// The character a picture is in the text.
pub const OBJECT: char = '\u{FFFC}';
/// No picture stands smaller than a point or larger than four thousand a side.
const SIDES: (i64, i64) = (64, 4000 * 64);
/// The side a picture stands with when none that makes sense is stored.
const FALLBACK: i64 = 100 * 64;

/// A question: every picture of the document in reading order, each with whether it `floats` and the
/// address it is had from (`src`), unless the picture itself is written into the document. Each
/// record is about the picture's character, so whoever lays the document out adds where its box
/// stands: what a hand that drags its corner needs.
pub const IMAGES: &str = "images";

fn told(doc: &Document, _: &Args) -> Vec<Told> {
    let mut found = Vec::new();
    for node in ed_api::text_nodes(doc) {
        let Some(holder) = doc.node(node) else { continue };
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
                let mut said = Args::new().with("floats", AttrValue::Bool(floats));
                // Where the picture is had from, unless the picture itself is written there.
                if let Some(AttrValue::Str(src)) = run.props().get(key(IMAGE))
                    && !src.starts_with("data:")
                {
                    said = said.with("src", AttrValue::Str(Arc::clone(src)));
                }
                found.push(Told { said, at: Some((node, at)), of: None });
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
            Some(fill) => Shown::Boxed { text: Arc::from(""), fill },
            None => Shown::Picture(Arc::clone(src)),
        };
        style.object = Some(Object {
            shown,
            width: side(props, WIDTH),
            height: side(props, HEIGHT),
            float: far(X).zip(far(Y)),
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
    let beside = tx.doc().inherited_at(node, at).unwrap_or_default();
    let props = beside
        .with(&[(key(IMAGE), Some(src.clone())), (key(WIDTH), Some(width)), (key(HEIGHT), Some(height))])
        .with(&far);
    let mut text = [0u8; 4];
    tx.insert_text(node, at, OBJECT.encode_utf8(&mut text), TextProps::Set(props))?;
    tx.place_caret(node, at.saturating_add(1))?;
    Ok(Applied::Yes)
}

fn resize(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let (width, height) = sides(args)?;
    // One picture and nothing else is picked.
    let Some((node, from, to)) = tx.span().filter(|(_, from, to)| to.saturating_sub(*from) == 1) else {
        return Ok(Applied::NotApplicable);
    };
    let picked = tx.doc().ids_between(node, from, to);
    let is_picture = picked.is_some_and(|ids| {
        ids.iter()
            .all(|range| tx.doc().char_props(range).iter().all(|(_, props)| props.get(key(IMAGE)).is_some()))
    });
    if !is_picture {
        return Ok(Applied::NotApplicable);
    }
    tx.set_props(node, from, to, vec![(key(WIDTH), Some(width)), (key(HEIGHT), Some(height))])?;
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
        r.text_style(look);
        r.command(&Name::new(INSERT_IMAGE), insert)?;
        r.command(&Name::new(SET_IMAGE_SIZE), resize)?;
        r.answer(&Name::new(IMAGES), told)?;
        Ok(())
    }
}
