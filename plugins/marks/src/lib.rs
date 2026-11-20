//! The look of text: bold, italic, underline, strike-through, font, size and colour.

use std::sync::Arc;

use ed_api::inline::TextStyle;
use ed_api::layout::Au;
use ed_api::model::{AttrValue, NodeId, PropKey, Props};
use ed_api::{
    Applied, Args, CommandError, Name, Plugin, PropSpec, RegisterError, Registrar, Scope, Tx, ValueType,
    prop_key,
};

pub const ID: &str = "marks";

pub const BOLD: &str = "bold";
pub const ITALIC: &str = "italic";
pub const UNDERLINE: &str = "underline";
pub const STRIKE: &str = "strike";
/// Text set as what a machine reads: in a family whose letters are all one width, on grey.
pub const CODE: &str = "code";
pub const FONT: &str = "font";
/// In 1/64 point.
pub const SIZE: &str = "size";
/// Red, green, blue and opacity, one byte each.
pub const COLOR: &str = "color";

/// A colour behind the text, as the text's own colour is written.
pub const HIGHLIGHT: &str = "highlight";
/// Where the text leads: an address starting with `http://`, `https://` or `mailto:`.
pub const LINK: &str = "link";

pub const TOGGLE_BOLD: &str = "toggle-bold";
pub const TOGGLE_ITALIC: &str = "toggle-italic";
pub const TOGGLE_UNDERLINE: &str = "toggle-underline";
pub const TOGGLE_STRIKE: &str = "toggle-strike";
pub const TOGGLE_CODE: &str = "toggle-code";
/// Text set small above its line (`super`) or below it (`sub`): a note's number, a formula's.
pub const RAISE: &str = "raise";
pub const SUPER: &str = "super";
pub const SUB: &str = "sub";
/// Say it of the text picked: `value` `super` or `sub`, or nothing to set the text on its line again.
pub const SET_RAISE: &str = "set-raise";
pub const SET_FONT: &str = "set-font";
pub const SET_SIZE: &str = "set-size";
pub const SET_COLOR: &str = "set-color";
pub const SET_HIGHLIGHT: &str = "set-highlight";
pub const SET_LINK: &str = "set-link";
/// Give the picked text exactly these looks: each look named — `bold`, `italic`, `underline`,
/// `strike`, `code`, `raise`, `font`, `size`, `color`, `highlight` — takes the value said, and
/// each that is not named is taken off; with none named the text is plain again. Where the text
/// leads stays. With nothing picked, the text typed next looks so. What clears the looks of
/// text, and what gives text the looks of other text.
pub const SET_LOOKS: &str = "set-looks";
/// The looks `SET_LOOKS` says: all of this plugin's but where text leads.
pub const LOOKS: [&str; 10] = [BOLD, ITALIC, UNDERLINE, STRIKE, CODE, RAISE, FONT, SIZE, COLOR, HIGHLIGHT];

/// The family code is set in where the page has it, and the colour behind it; a font or a colour
/// behind that the text says for itself has the last word.
pub const CODE_FAMILY: &str = "Courier New";
pub const CODE_BEHIND: u32 = 0xEEEE_EEFF;
/// The colour of text that leads somewhere, unless it is given another.
pub const LINK_COLOR: u32 = 0x1155_CCFF;
/// No address is longer than this.
const LONGEST_LINK: usize = 2048;

/// A colour as it is stored: four bytes.
fn is_color(value: &AttrValue) -> bool {
    matches!(value, AttrValue::Int(color) if u32::try_from(*color).is_ok())
}

/// An address a link may lead to: nothing that runs a script, nothing that is not an address.
fn is_address(value: &AttrValue) -> bool {
    let AttrValue::Str(address) = value else {
        return false;
    };
    let known = ["http://", "https://", "mailto:"].iter().any(|start| {
        address.get(..start.len()).is_some_and(|head| head.eq_ignore_ascii_case(start))
            && address.len() > start.len()
    });
    known && address.len() <= LONGEST_LINK && !address.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// Text is never set smaller than one point or larger than a thousand.
const SIZES: (i64, i64) = (64, 1000 * 64);

#[derive(Clone, Copy, Debug, Default)]
pub struct Marks;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Marks)
}

/// The key a look of text is kept under.
pub fn key(name: &str) -> PropKey {
    prop_key(&Name::new(name), true)
}

/// Whether a look of text may have this value, as the commands that set it would take it: for
/// whoever brings text with its looks from elsewhere.
/// A question: the families of letters the document's text says it is set in, each once, in the
/// order they are first met, with how many `letters` (UTF-16 units) say it: what an application
/// must have the fonts of before it shows or prints the document. Text that says none is set in
/// the family the editor starts from, and is not told.
pub const FONTS: &str = "fonts";

/// The answer to `FONTS`.
fn fonts(doc: &ed_api::model::Document, _: &ed_api::Args) -> Vec<ed_api::Told> {
    let mut found: Vec<(Arc<str>, u64)> = Vec::new();
    for block in ed_api::text_blocks(doc) {
        let ed_api::model::Body::Inline(runs) = block.body() else { continue };
        for run in runs.iter().filter(|run| run.is_live()) {
            let letters = u64::try_from(run.text().encode_utf16().count()).unwrap_or(u64::MAX);
            let code = matches!(run.props().get(key(CODE)), Some(AttrValue::Bool(true)));
            let said = match run.props().get(key(FONT)) {
                Some(AttrValue::Str(family)) => Some(Arc::clone(family)),
                _ => None,
            };
            for family in code.then(|| Arc::from(CODE_FAMILY)).into_iter().chain(said) {
                match found.iter_mut().find(|(known, _)| *known == family) {
                    Some((_, count)) => *count = count.saturating_add(letters),
                    None => found.push((family, letters)),
                }
            }
        }
    }
    let record = |(family, letters): (Arc<str>, u64)| {
        let letters = AttrValue::Int(i64::try_from(letters).unwrap_or(i64::MAX));
        ed_api::Told::from(
            ed_api::Args::new().with("family", AttrValue::Str(family)).with("letters", letters),
        )
    };
    found.into_iter().map(record).collect()
}

pub fn admits(name: &str, value: &AttrValue) -> bool {
    match name {
        BOLD | ITALIC | UNDERLINE | STRIKE | CODE => matches!(value, AttrValue::Bool(true)),
        RAISE => matches!(value, AttrValue::Str(said) if [SUPER, SUB].contains(&&**said)),
        COLOR | HIGHLIGHT => is_color(value),
        SIZE => matches!(value, AttrValue::Int(size) if (SIZES.0..=SIZES.1).contains(size)),
        FONT => {
            matches!(value, AttrValue::Str(family) if !family.is_empty() && family.len() <= 200 && !family.chars().any(char::is_control))
        }
        LINK => is_address(value),
        _ => false,
    }
}

fn on(props: &Props, name: &str) -> bool {
    matches!(props.get(key(name)), Some(AttrValue::Bool(true)))
}

/// What the properties of a stretch of text do to its look.
fn look(props: &Props, style: &mut TextStyle) {
    if props.is_empty() {
        return;
    }
    // Text that leads somewhere is blue and underlined, unless its own colour says otherwise below.
    if props.get(key(LINK)).is_some_and(is_address) {
        style.color = ed_api::display::Color(LINK_COLOR);
        style.underline = true;
    }
    if on(props, CODE) {
        style.families.insert(0, Arc::from(CODE_FAMILY));
        style.highlight = Some(ed_api::display::Color(CODE_BEHIND));
    }
    if let Some(AttrValue::Int(color)) = props.get(key(HIGHLIGHT))
        && let Ok(color) = u32::try_from(*color)
    {
        style.highlight = Some(ed_api::display::Color(color));
    }
    // Text that says it is not bold is not, also where its block's text is: a title's; so of the others.
    for (name, field) in [
        (BOLD, &mut style.bold),
        (ITALIC, &mut style.italic),
        (UNDERLINE, &mut style.underline),
        (STRIKE, &mut style.strike),
    ] {
        if let Some(AttrValue::Bool(said)) = props.get(key(name)) {
            *field = *said;
        }
    }
    if let Some(AttrValue::Str(family)) = props.get(key(FONT)) {
        style.families.insert(0, Arc::clone(family));
    }
    if let Some(AttrValue::Int(size)) = props.get(key(SIZE)) {
        style.size = Au(i32::try_from((*size).clamp(SIZES.0, SIZES.1)).unwrap_or(style.size.0));
    }
    if let Some(AttrValue::Int(color)) = props.get(key(COLOR))
        && let Ok(color) = u32::try_from(*color)
    {
        style.color = ed_api::display::Color(color);
    }
    // Raised or lowered text is two thirds as large, a third of its line up or a sixth down.
    if let Some(AttrValue::Str(said)) = props.get(key(RAISE)) {
        let whole = style.size.0;
        match &**said {
            SUPER => style.rise = Au(whole.div_euclid(3)),
            SUB => style.rise = Au(whole.div_euclid(6).saturating_neg()),
            _ => return,
        }
        style.size = Au(whole.saturating_mul(2).div_euclid(3).max(64));
    }
}

/// With nothing picked a change of look is carried by the caret and shows in the next text typed.
fn carry(tx: &mut Tx<'_>, key: PropKey, value: impl FnOnce(&Props) -> Option<AttrValue>) -> Applied {
    let Some((_, _, props)) = tx.typing() else {
        return Applied::NotApplicable;
    };
    let mut carried: Vec<_> = tx.carried().iter().filter(|(carried, _)| *carried != key).cloned().collect();
    carried.push((key, value(&props)));
    tx.carry(carried);
    Applied::Yes
}

/// The stretches of picked text that have something in them.
/// The link the caret stands inside: its block, and from where to where it runs. At a link's end
/// the caret is outside it: what is said there is about what is typed next.
fn link_around(tx: &Tx<'_>) -> Option<(NodeId, u64, u64)> {
    let (block, at) = tx.head()?;
    let node = tx.doc().node(block)?;
    let ed_api::model::Body::Inline(runs) = node.body() else {
        return None;
    };
    // Runs side by side that lead to one address are one link.
    let mut links: Vec<(u64, u64, &AttrValue)> = Vec::new();
    let mut from = 0_u64;
    for run in runs.iter().filter(|run| run.is_live()) {
        let to = from.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(0));
        if let Some(address) = run.props().get(key(LINK)) {
            match links.last_mut() {
                Some((_, last, known)) if *last == from && *known == address => *last = to,
                _ => links.push((from, to, address)),
            }
        }
        from = to;
    }
    links.into_iter().find(|(from, to, _)| *from < at && at < *to).map(|(from, to, _)| (block, from, to))
}

fn picked(tx: &Tx<'_>) -> Vec<(NodeId, u64, u64)> {
    tx.spans().into_iter().filter(|(_, from, to)| to > from).collect()
}

/// Whether a block's text is so of itself — a title's bold — before what its stretches say.
fn of_itself(tx: &Tx<'_>, node: NodeId, name: &str) -> bool {
    tx.starts_as(node).is_some_and(|look| match name {
        BOLD => look.bold,
        ITALIC => look.italic,
        UNDERLINE => look.underline,
        STRIKE => look.strike,
        _ => false,
    })
}

/// What a stretch says of a yes-or-no property, as it is seen: what it says itself, or what its
/// block gives its text where it says nothing.
fn seen(props: &Props, name: &str, unsaid: bool) -> bool {
    match props.get(key(name)) {
        Some(AttrValue::Bool(on)) => *on,
        _ => unsaid,
    }
}

/// Turn a yes-or-no property off if all of the picked text is seen to have it, on otherwise.
/// Text is so where it says so, and where it says nothing in a block whose text is so of itself —
/// a title's bold: there it is made plain by saying it is not, and so again by saying nothing.
fn toggle(tx: &mut Tx<'_>, name: &str) -> Result<Applied, CommandError> {
    let key = key(name);
    let spans = picked(tx);
    if spans.is_empty() {
        let Some((node, ..)) = tx.typing() else {
            return Ok(Applied::NotApplicable);
        };
        let unsaid = of_itself(tx, node, name);
        return Ok(carry(tx, key, |props| {
            let wanted = !seen(props, name, unsaid);
            (wanted != unsaid).then_some(AttrValue::Bool(wanted))
        }));
    }
    let has = |(node, from, to): &(NodeId, u64, u64)| {
        let unsaid = of_itself(tx, *node, name);
        tx.doc().ids_between(*node, *from, *to).is_some_and(|ids| {
            ids.iter()
                .all(|range| tx.doc().char_props(range).iter().all(|(_, props)| seen(props, name, unsaid)))
        })
    };
    let wanted = !spans.iter().all(has);
    let spans: Vec<_> =
        spans.into_iter().map(|(node, from, to)| (node, from, to, of_itself(tx, node, name))).collect();
    for (node, from, to, unsaid) in spans {
        let value = (wanted != unsaid).then_some(AttrValue::Bool(wanted));
        tx.set_props(node, from, to, vec![(key, value)])?;
    }
    Ok(Applied::Yes)
}

/// Give the picked text a value for a property, or clear it when no value is given.
fn give(
    tx: &mut Tx<'_>,
    args: &Args,
    name: &str,
    admit: fn(&AttrValue) -> bool,
) -> Result<Applied, CommandError> {
    let value = match args.get("value") {
        None | Some(AttrValue::Null) => None,
        Some(value) if admit(value) => Some(value.clone()),
        Some(_) => return Err(CommandError::BadArg(Arc::from("value"))),
    };
    let mut spans = picked(tx);
    // With nothing picked and the caret inside a link, the link is what is meant, all of it.
    if spans.is_empty() && name == LINK {
        spans.extend(link_around(tx));
    }
    if spans.is_empty() {
        return Ok(carry(tx, key(name), |_| value));
    }
    for (node, from, to) in spans {
        tx.set_props(node, from, to, vec![(key(name), value.clone())])?;
    }
    Ok(Applied::Yes)
}

fn set_looks(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let mut looks = Vec::new();
    for name in LOOKS {
        let value = match args.get(name) {
            None | Some(AttrValue::Null | AttrValue::Bool(false)) => None,
            Some(value) if admits(name, value) => Some(value.clone()),
            Some(_) => return Err(CommandError::BadArg(Arc::from(name))),
        };
        looks.push((key(name), value));
    }
    let spans = picked(tx);
    if spans.is_empty() {
        if tx.typing().is_none() {
            return Ok(Applied::NotApplicable);
        }
        tx.carry(looks);
        return Ok(Applied::Yes);
    }
    for (node, from, to) in spans {
        tx.set_props(node, from, to, looks.clone())?;
    }
    Ok(Applied::Yes)
}

/// The signs that, typed around words, say a look: `**bold**` and `__bold__`, `~~struck~~`,
/// `` `code` ``, `*italic*` and `_italic_`. The longer signs are looked for first.
const SIGNS: [(&str, &str); 6] =
    [("**", BOLD), ("__", BOLD), ("~~", STRIKE), ("`", CODE), ("*", ITALIC), ("_", ITALIC)];

/// The last sign of a pair typed after words that started with the same: the words take the look
/// and the signs go. The signs must hug the words, the first must start a word, and the words hold
/// no such sign themselves — `2 * 3 * 4` stays as it is typed.
fn signed(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let (Some(AttrValue::Str(typed)), None) = (args.get("text"), args.get("replace")) else {
        return Ok(Applied::NotApplicable);
    };
    let Some((node, from, _)) = tx.span().filter(|(_, from, to)| from == to) else {
        return Ok(Applied::NotApplicable);
    };
    // The text before the caret, counted in UTF-16 units as places in text are.
    let text = tx.doc().text(node).unwrap_or_default();
    let mut units = 0_u64;
    let mut before = String::new();
    for c in text.chars() {
        if units >= from {
            break;
        }
        units = units.saturating_add(u64::try_from(c.len_utf16()).unwrap_or(1));
        before.push(c);
    }
    let all = format!("{before}{typed}");
    let wide = |text: &str| u64::try_from(text.encode_utf16().count()).unwrap_or(u64::MAX);
    for (sign, name) in SIGNS {
        let mark = sign.chars().next().unwrap_or(' ');
        let Some(words_end) = all.len().checked_sub(sign.len()).filter(|_| all.ends_with(sign)) else {
            continue;
        };
        let head = all.get(..words_end).unwrap_or("");
        let Some(open) = head.rfind(sign) else {
            continue;
        };
        let words = head.get(open.saturating_add(sign.len())..).unwrap_or("");
        let lead = all.get(..open).unwrap_or("").chars().next_back();
        let starts = lead.is_none_or(|c| c.is_whitespace() || "([{\"'«،".contains(c));
        let hugged = words.chars().next().is_some_and(|c| !c.is_whitespace())
            && words.chars().next_back().is_some_and(|c| !c.is_whitespace());
        if typed.len() != mark.len_utf8() || !starts || !hugged || words.contains([mark, OBJECT]) {
            continue;
        }
        let (first, last) = (wide(all.get(..open).unwrap_or("")), wide(head));
        let sign_wide = wide(sign);
        // What of the closing sign was typed before now goes, then the words take the look, then
        // the opening sign goes; what is typed next does not have the look.
        if last < from {
            tx.delete_text(node, last, from)?;
        }
        tx.set_props(
            node,
            first.saturating_add(sign_wide),
            last,
            vec![(key(name), Some(AttrValue::Bool(true)))],
        )?;
        tx.delete_text(node, first, first.saturating_add(sign_wide))?;
        tx.place_caret(node, last.saturating_sub(sign_wide))?;
        tx.carry(vec![(key(name), None)]);
        return Ok(Applied::Yes);
    }
    Ok(Applied::NotApplicable)
}

/// The sign an object stands as in text.
const OBJECT: char = '\u{FFFC}';

impl Plugin for Marks {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let spec = |name: &str, value| PropSpec {
            name: Name::new(name),
            value,
            inherits: true,
            on: Scope::Everywhere,
        };
        for name in [BOLD, ITALIC, UNDERLINE, STRIKE, CODE] {
            r.prop(spec(name, ValueType::Bool))?;
        }
        r.prop(spec(FONT, ValueType::Str))?;
        r.answer(&Name::new(FONTS), fonts)?;
        r.prop(spec(RAISE, ValueType::Str))?;
        r.command(&Name::new(SET_RAISE), |tx, args| {
            give(
                tx,
                args,
                RAISE,
                |value| matches!(value, AttrValue::Str(said) if [SUPER, SUB].contains(&&**said)),
            )
        })?;
        r.prop(spec(SIZE, ValueType::Int))?;
        r.prop(spec(COLOR, ValueType::Int))?;
        r.prop(spec(HIGHLIGHT, ValueType::Int))?;
        r.prop(spec(LINK, ValueType::Str))?;
        // An address typed out, then a space: the address leads where it says. The space after it
        // does not; one step back takes both.
        r.before(&Name::new("insert-text"), |tx, args| {
            let spaced = matches!(args.get("text"), Some(AttrValue::Str(text)) if &**text == " ");
            let Some((node, from, to)) = tx.span().filter(|_| spaced && args.get("replace").is_none()) else {
                return Ok(Applied::NotApplicable);
            };
            let text = tx.doc().text(node).unwrap_or_default();
            // The word that ends at the caret, counted in UTF-16 units as places in text are.
            let mut units = 0_u64;
            let mut word = (0_u64, String::new());
            for c in text.chars() {
                if units >= from {
                    break;
                }
                units = units.saturating_add(u64::try_from(c.len_utf16()).unwrap_or(1));
                if c.is_whitespace() || c == '\u{FFFC}' {
                    word = (units, String::new());
                } else {
                    word.1.push(c);
                }
            }
            let (start, address) = word;
            let web = ["http://", "https://"].iter().any(|head| address.starts_with(head));
            let value = AttrValue::Str(Arc::from(address.as_str()));
            let linked =
                tx.doc().inherited_at(node, from).is_some_and(|props| props.get(key(LINK)).is_some());
            if from != to || !web || linked || !is_address(&value) {
                return Ok(Applied::NotApplicable);
            }
            tx.set_props(node, start, from, vec![(key(LINK), Some(value))])?;
            let after = tx.doc().inherited_at(node, from).unwrap_or_default().with(&[(key(LINK), None)]);
            tx.insert_text(node, from, " ", ed_api::model::TextProps::Set(after.with(tx.carried())))?;
            tx.place_caret(node, from.saturating_add(1))?;
            Ok(Applied::Yes)
        });
        r.before(&Name::new("insert-text"), signed);
        r.command(&Name::new(SET_HIGHLIGHT), |tx, args| give(tx, args, HIGHLIGHT, is_color))?;
        r.command(&Name::new(SET_LINK), |tx, args| give(tx, args, LINK, is_address))?;
        r.command(&Name::new(SET_LOOKS), set_looks)?;
        // Where text leads, for a file that keeps its links.
        r.leads(|props| match props.get(key(LINK)).filter(|address| is_address(address)) {
            Some(AttrValue::Str(address)) => Some(Arc::clone(address)),
            _ => None,
        });
        r.text_style(look);
        let toggles = [
            (TOGGLE_BOLD, BOLD),
            (TOGGLE_ITALIC, ITALIC),
            (TOGGLE_UNDERLINE, UNDERLINE),
            (TOGGLE_STRIKE, STRIKE),
            (TOGGLE_CODE, CODE),
        ];
        for (command, name) in toggles {
            r.command(&Name::new(command), move |tx, _| toggle(tx, name))?;
        }
        r.command(&Name::new(SET_FONT), |tx, args| {
            give(tx, args, FONT, |value| matches!(value, AttrValue::Str(family) if !family.is_empty()))
        })?;
        r.command(&Name::new(SET_SIZE), |tx, args| {
            give(
                tx,
                args,
                SIZE,
                |value| matches!(value, AttrValue::Int(size) if (SIZES.0..=SIZES.1).contains(size)),
            )
        })?;
        r.command(&Name::new(SET_COLOR), |tx, args| {
            give(
                tx,
                args,
                COLOR,
                |value| matches!(value, AttrValue::Int(color) if u32::try_from(*color).is_ok()),
            )
        })?;
        Ok(())
    }
}
