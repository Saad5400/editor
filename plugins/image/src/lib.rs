//! Pictures in a line of text. A picture is one character of the text, the object replacement
//! character, carrying where the picture is fetched from and how large it stands; so a caret can stand
//! beside it and it is picked, erased and moved like a letter.

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::inline::{Object, TextStyle};
use ed_api::model::{AttrValue, PropKey, Props, TextProps};
use ed_api::{
    Applied, Args, CommandError, Name, Plugin, PropSpec, RegisterError, Registrar, Scope, Tx, ValueType,
    prop_key,
};

pub const ID: &str = "image";
/// Where the picture is fetched from: an address starting with `https://`, `http://` or one `/`.
pub const IMAGE: &str = "image";
/// How large it stands, in 1/64 point.
pub const WIDTH: &str = "image-width";
pub const HEIGHT: &str = "image-height";

/// Put a picture at the caret: `src`, `width`, `height`.
pub const INSERT_IMAGE: &str = "insert-image";
/// Give the one picture that is picked another `width` and `height`.
pub const SET_IMAGE_SIZE: &str = "set-image-size";

/// The character a picture is in the text.
pub const OBJECT: char = '\u{FFFC}';
/// No picture stands smaller than a point or larger than four thousand a side.
const SIDES: (i64, i64) = (64, 4000 * 64);
/// The side a picture stands with when none that makes sense is stored.
const FALLBACK: i64 = 100 * 64;
const LONGEST: usize = 2048;

#[derive(Clone, Copy, Debug, Default)]
pub struct Image;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Image)
}

fn key(name: &str) -> PropKey {
    prop_key(&Name::new(name), false)
}

/// An address a picture may be fetched from: on the web, or on the server the editor came from.
fn is_source(value: &AttrValue) -> bool {
    let AttrValue::Str(src) = value else {
        return false;
    };
    let starts = |start: &str| src.get(..start.len()).is_some_and(|head| head.eq_ignore_ascii_case(start));
    let web = (starts("https://") && src.len() > 8) || (starts("http://") && src.len() > 7);
    let own = src.starts_with('/') && !src.starts_with("//") && src.len() > 1;
    (web || own) && src.len() <= LONGEST && !src.chars().any(|c| c.is_control() || c.is_whitespace())
}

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
        style.object =
            Some(Object { src: Arc::clone(src), width: side(props, WIDTH), height: side(props, HEIGHT) });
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
    let beside = tx.doc().inherited_at(node, at).unwrap_or_default();
    let props = beside.with(&[
        (key(IMAGE), Some(src.clone())),
        (key(WIDTH), Some(width)),
        (key(HEIGHT), Some(height)),
    ]);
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
        r.prop(spec(WIDTH, ValueType::Int))?;
        r.prop(spec(HEIGHT, ValueType::Int))?;
        r.text_style(look);
        r.command(&Name::new(INSERT_IMAGE), insert)?;
        r.command(&Name::new(SET_IMAGE_SIZE), resize)?;
        Ok(())
    }
}
