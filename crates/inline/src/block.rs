//! The layout of a node that holds text.

use std::sync::Arc;

use ed_base::{Au, Size};
use ed_layout::{Appeal, BlockLayout, Cx, Fragment, Outcome, Prepared, Rest, Rules, Space, Token};
use ed_model::{Body, Node};
use ed_text::{Base, Span, Style};

use crate::fonts::Fonts;
use crate::para::{Drawn, Paint, Para, Ready, TextPiece, What};
use crate::style::{BlockStyle, Shown, Styles, TextStyle};

/// Lays a text node out in lines. `text` and `block` are what the node starts from; what the plugins said
/// in `styles` changes them per node and per stretch of text.
#[derive(Clone, Debug)]
pub struct TextBlock {
    pub styles: Arc<Styles>,
    pub text: TextStyle,
    pub block: BlockStyle,
}

/// A text size the text engine can work with, whatever was asked for.
fn sane(size: Au) -> Au {
    size.max(Au::points(1)).min(Au::points(4000))
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

fn wide(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

/// Turns looks into what the text engine and the painter need, making each distinct one once.
struct Looks<'a> {
    /// No picture is set wider than this: the room a line has.
    widest: Au,
    fonts: Option<&'a Fonts>,
    /// The text is set to be read on a small screen: nothing floats, everything stands in its line.
    reading: bool,
    made: Vec<(TextStyle, Arc<Style>)>,
    spans: Vec<Span>,
    paints: Vec<Paint>,
}

/// The page a block is being set for, when it is set for one page: the blocks at the head and the foot
/// of pages. In their text `{page}` stands for the page's number and `{pages}` for how many there are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PageNumbers {
    pub number: usize,
    pub pages: usize,
    /// How the numbers are written.
    pub digits: Digits,
}

impl PageNumbers {
    /// A text with the numbers written in.
    pub fn written(&self, text: &str) -> String {
        if !text.contains('{') {
            return text.to_owned();
        }
        let (number, pages) = (numeral(self.number, self.digits), numeral(self.pages, self.digits));
        text.replace("{page}", &number).replace("{pages}", &pages)
    }
}

/// How a page's number is written: 1 2 3, ١ ٢ ٣, i ii iii or I II III.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Digits {
    #[default]
    Latin,
    Arabic,
    Roman,
    RomanUpper,
}

/// A number written in a way of writing numbers; in Roman numerals only from one to 3999, and in
/// Latin digits otherwise.
pub fn numeral(number: usize, digits: Digits) -> String {
    let latin = number.to_string();
    match digits {
        Digits::Arabic => latin
            .chars()
            .map(|digit| {
                digit
                    .to_digit(10)
                    .and_then(|value| char::from_u32(0x0660_u32.saturating_add(value)))
                    .unwrap_or(digit)
            })
            .collect(),
        Digits::Roman | Digits::RomanUpper if (1..4000).contains(&number) => {
            const PARTS: [(usize, &str); 13] = [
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
            let (mut left, mut out) = (number, String::new());
            for (value, letters) in PARTS {
                while left >= value {
                    out.push_str(letters);
                    left = left.saturating_sub(value);
                }
            }
            if digits == Digits::RomanUpper { out.to_uppercase() } else { out }
        }
        Digits::Latin | Digits::Roman | Digits::RomanUpper => latin,
    }
}

/// A label that is one of these is a box to tick, drawn: empty, and ticked.
pub const EMPTY_BOX: &str = "\u{2610}";
pub const TICKED_BOX: &str = "\u{2611}";

/// The room between the sides of a box and the text in it.
const BOX_PAD: Au = Au(4 * 64);
/// The most lines a box's words go on over: a box is set whole on one page, and one taller than
/// a page would hide what is under the page's end. Words past them are cut, with the sign of a cut.
const BOX_LINES: usize = 12;
/// What ends a text cut short.
const CUT: char = '\u{2026}';
/// The name of what is to come into a box is no larger than this — the size of text where nothing
/// says one — and is made no smaller than `NAME_LEAST` to lie in its box.
const NAME_SIZE: Au = Au(12 * 64);
const NAME_LEAST: Au = Au(6 * 64);

impl Looks<'_> {
    fn style(&mut self, look: &TextStyle, drawn: Option<&Drawn>) -> Arc<Style> {
        if let Some((_, style)) = self.made.iter().find(|(made, _)| made == look) {
            return Arc::clone(style);
        }
        let fonts = self.fonts.map(|fonts| fonts.chain(&look.families, look.bold, look.italic));
        // What floats takes no room in its line.
        let object = drawn.map(|drawn| match drawn.float {
            Some(_) => (Au::ZERO, Au::ZERO),
            None => (drawn.width, drawn.height),
        });
        let under = drawn.filter(|drawn| drawn.float.is_none()).map_or(Au::ZERO, |drawn| drawn.under);
        let style = Arc::new(Style {
            fonts: fonts.unwrap_or_default(),
            size: sane(look.size),
            object,
            under,
            kern: look.kern,
        });
        self.made.push((look.clone(), Arc::clone(&style)));
        style
    }

    /// What a look stands for, as large as it is set: never of no size and no wider than a line.
    fn object(&self, look: &TextStyle) -> Option<Drawn> {
        let mut drawn = self.drawn(look)?;
        let middle = look.object.as_ref().is_some_and(|object| object.middle);
        if middle && drawn.float.is_none() {
            // Centred where a small letter's middle is, a quarter of the text's size above the baseline.
            drawn.under =
                Au(drawn.height.0.div_euclid(2).saturating_sub(sane(look.size).0.div_euclid(4)).max(0));
        }
        Some(drawn)
    }

    /// What a look stands for, as large as it is set, standing on the baseline.
    fn drawn(&self, look: &TextStyle) -> Option<Drawn> {
        let object = look.object.as_ref()?;
        let least = Au::points(1);
        let float = object.float.filter(|_| !self.reading);
        // What floats is not in a line, and no line's width holds it back.
        let room = if float.is_some() { Au::MAX } else { self.widest.max(least) };
        let (asked, height) = (object.width.max(least), object.height.max(least));
        match &object.shown {
            // A picture keeps its shape.
            Shown::Picture(src) => {
                let width = asked.min(room);
                let scaled =
                    i64::from(height.0).saturating_mul(i64::from(width.0)).div_euclid(i64::from(asked.0));
                let height = Au(i32::try_from(scaled).unwrap_or(i32::MAX)).max(least);
                let wrap = object.wrap && float.is_some();
                Some(Drawn {
                    clear: wrap && object.clear,
                    what: What::Picture(Arc::clone(src)),
                    width,
                    height,
                    float,
                    page_relative: object.page_relative,
                    sheet_index: object.sheet_index,
                    wrap,
                    behind: object.behind && float.is_some(),
                    under: Au::ZERO,
                })
            }
            // A square to tick is three quarters as large as its text, whatever was asked.
            Shown::Tick(ticked) => {
                let side = Au(look.size.0.saturating_mul(3).div_euclid(4)).max(least);
                Some(Drawn {
                    what: What::Tick(*ticked),
                    width: side,
                    height: side,
                    float: None,
                    page_relative: false,
                    sheet_index: None,
                    wrap: false,
                    clear: false,
                    behind: false,
                    under: Au::ZERO,
                })
            }
            Shown::Mark(text) => {
                let inner = TextStyle { object: None, ..look.clone() };
                let (line, across) = self.fitted(text, &inner, room);
                let tall = line.rows.first().map_or(least, |row| row.height);
                Some(Drawn {
                    what: What::Boxed { text: Arc::new(line), fill: ed_display::Color(0), descent: None },
                    width: across.max(least),
                    height: tall,
                    float: None,
                    page_relative: false,
                    sheet_index: None,
                    wrap: false,
                    clear: false,
                    behind: false,
                    under: Au::ZERO,
                })
            }
            Shown::Boxed { text, fill, fits, .. } => {
                let mut inner = TextStyle { object: None, highlight: None, ..look.clone() };
                let pad = BOX_PAD.times(2);
                if *fits {
                    inner.size = self.fit_size(text, &inner, asked.min(room).minus(pad), height, NAME_SIZE);
                }
                let (mut line, mut across) = self.fitted(text, &inner, room.minus(pad));
                // An inline box rests on its surrounding typeface, even when its label and
                // value use different scripts. A taller fallback must not move its neighbours.
                let mut descent = None;
                if !*fits && float.is_none() && !object.middle && line.rows.len() == 1 && !text.is_empty() {
                    let reference = one_line(" ", &inner, Base::Auto, self.fonts);
                    descent = reference.rows.first().map(|row| row.height.minus(row.baseline));
                    if line.rows.first().is_some_and(|row| row.height > height) {
                        inner.size = self.fit_size(text, &inner, room.minus(pad), height, inner.size);
                        (line, across) = self.fitted(text, &inner, room.minus(pad));
                    }
                }
                // A box without text is as tall as it says: a bar of colour may be thinner than a line.
                let tall = line
                    .rows
                    .last()
                    .filter(|_| !text.is_empty())
                    .map_or(Au::ZERO, |row| row.top.plus(row.height));
                let width = asked.max(across.plus(pad)).min(room);
                Some(Drawn {
                    what: What::Boxed { text: Arc::new(line), fill: *fill, descent },
                    width,
                    height: height.max(tall),
                    float,
                    page_relative: object.page_relative,
                    sheet_index: object.sheet_index,
                    wrap: false,
                    clear: false,
                    behind: object.behind && float.is_some(),
                    under: Au::ZERO,
                })
            }
        }
    }

    /// Fit a line inside a box up to the requested size, and smaller until
    /// its one line lies inside the box — but never too small to read, where it goes on over lines
    /// as any box's words do.
    fn fit_size(&self, text: &str, look: &TextStyle, room: Au, tall: Au, limit: Au) -> Au {
        let mut size = sane(look.size).min(limit);
        // The size that makes `had` no more than `room`, a hair under it: what was rounded on
        // the way does not push the line out again.
        let less = |size: Au, room: Au, had: Au| {
            let scaled = i64::from(size.0).saturating_mul(i64::from(room.0.max(0)));
            Au(i32::try_from(scaled.div_euclid(i64::from(had.0.max(1)))).unwrap_or(size.0).saturating_sub(1))
        };
        // Glyphs are not quite as wide at one size as at another by the sizes' share: twice is enough.
        for _ in 0..2 {
            let line = one_line(text, &TextStyle { size, ..look.clone() }, Base::Auto, self.fonts);
            let wide = line.rows.iter().map(|row| row.line.width).max().unwrap_or(Au::ZERO);
            let high = line.rows.first().map_or(Au::ZERO, |row| row.height);
            let mut smaller = size;
            if wide > room {
                smaller = smaller.min(less(size, room, wide));
            }
            if high > tall {
                smaller = smaller.min(less(size, tall, high));
            }
            if smaller >= size {
                break;
            }
            size = smaller.max(NAME_LEAST);
        }
        size
    }

    /// `text` set no wider than `room`: one line where it fits, as many as it needs where it does
    /// not — nothing of what a box holds is left unread — and how wide its widest line came out.
    fn fitted(&self, text: &str, look: &TextStyle, room: Au) -> (Para, Au) {
        let across = |set: &Para| set.rows.iter().map(|row| row.line.width).max().unwrap_or(Au::ZERO);
        let line = one_line(text, look, Base::Auto, self.fonts);
        let wide = across(&line);
        if wide <= room {
            return (line, wide);
        }
        let set = |text: &str| {
            let mut looks = Looks {
                widest: room,
                fonts: self.fonts,
                reading: false,
                made: Vec::new(),
                spans: Vec::new(),
                paints: Vec::new(),
            };
            looks.push(look, text.len());
            let block = BlockStyle { base: Base::Auto, ..BlockStyle::default() };
            Para::build(text, &looks.spans, looks.paints, &block, room, sane(look.size), &[])
        };
        let mut broken = set(text);
        if broken.rows.len() > BOX_LINES {
            // The most characters that fit in those lines with the sign of a cut after them.
            let ends: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
            let (mut fits, mut over) = (0usize, ends.len());
            broken = set(&CUT.to_string());
            while fits.saturating_add(1) < over {
                let middle = fits.midpoint(over);
                let mut cut = text.get(..ends.get(middle).copied().unwrap_or(0)).unwrap_or("").to_owned();
                cut.push(CUT);
                let tried = set(&cut);
                if tried.rows.len() <= BOX_LINES {
                    (fits, broken) = (middle, tried);
                } else {
                    over = middle;
                }
            }
        }
        let wide = across(&broken).min(room);
        (broken, wide)
    }

    /// The text up to byte `end` has this look.
    fn push(&mut self, look: &TextStyle, end: usize) {
        self.push_target(look, end, None);
    }

    fn push_target(&mut self, look: &TextStyle, end: usize, target: Option<u32>) {
        let object = self.object(look);
        let style = self.style(look, object.as_ref());
        match self.spans.last_mut() {
            Some(last) if Arc::ptr_eq(&last.style, &style) => last.end = end,
            _ => self.spans.push(Span { end, style }),
        }
        let size = sane(look.size);
        let paint = Paint {
            end,
            color: look.color,
            underline: look.underline,
            strike: look.strike,
            highlight: look.highlight,
            target,
            size,
            rise: look.rise,
            object,
        };
        match self.paints.last_mut() {
            Some(last) if last.same_look(&paint) => last.end = end,
            _ => self.paints.push(paint),
        }
    }
}

impl TextBlock {
    fn para(&self, node: &Node, inline: Au, cx: &Cx<'_>) -> Para {
        let block = self.styles.block(node, self.block);
        let start = self.styles.node_text(node, &self.text);
        let mut looks = Looks {
            widest: inline
                .minus(block.indent_start)
                .minus(block.indent_end)
                .minus(block.first_line.max(block.hanging)),
            fonts: cx.resources.get::<Fonts>(),
            reading: cx.resources.get::<ed_layout::Reading>().is_some(),
            made: Vec::new(),
            spans: Vec::new(),
            paints: Vec::new(),
        };
        let mut text = String::new();
        // The stretches of the text that each stand for one character of the node's.
        let mut stood: Vec<(usize, usize)> = Vec::new();
        // Words this view shows in place of stretches of the text, and where it has come to in them.
        let stand_ins = cx
            .resources
            .get::<ed_layout::StandIns>()
            .and_then(|all| all.0.get(&node.id()))
            .filter(|list| !list.is_empty());
        let mut at = 0_u64;
        let whole: u64 = match node.body() {
            Body::Inline(runs) if stand_ins.is_some() => runs
                .iter()
                .filter(|run| run.is_live())
                .map(|run| u64::try_from(run.text().encode_utf16().count()).unwrap_or(0))
                .fold(0, u64::saturating_add),
            _ => 0,
        };
        // Read as one column, what floats on the printed page stands after its paragraph's words.
        let (after, mut moved) = (looks.reading && worded(node), Vec::new());
        if let Body::Inline(runs) = node.body() {
            let mut last: Option<(&ed_model::Props, TextStyle)> = None;
            for run in runs.iter().filter(|run| run.is_live()) {
                let look = match last.take() {
                    Some((props, look)) if props == run.props() => look,
                    _ => self.styles.text(run.props(), &start),
                };
                if after && look.object.as_ref().is_some_and(|object| object.float.is_some()) {
                    let plain = TextStyle { object: None, ..look.clone() };
                    let shows = stand_ins.map_or(&[][..], |all| &all[..]);
                    for sign in run.text().chars() {
                        let next = at.saturating_add(u64::try_from(sign.len_utf16()).unwrap_or(1));
                        moved.extend((sign == '\u{FFFC}').then(|| (at, look.clone())));
                        let (sign, seen) =
                            if sign == '\u{FFFC}' { ('\u{200B}', &plain) } else { (sign, &look) };
                        stand_in(shows, (at, next >= whole), sign, seen, &mut text, &mut stood, &mut looks);
                        at = next;
                    }
                    last = Some((run.props(), look));
                    continue;
                }
                if let Some(list) = stand_ins
                    && flowing(&look, looks.reading).is_none()
                {
                    for sign in run.text().chars() {
                        let units = u64::try_from(sign.len_utf16()).unwrap_or(1);
                        let next = at.saturating_add(units);
                        stand_in(list, (at, next >= whole), sign, &look, &mut text, &mut stood, &mut looks);
                        at = next;
                    }
                    last = Some((run.props(), look));
                    continue;
                }
                at = at.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(0));
                // What stands for words that flow with the line is those words, in the line.
                if let Some((words, flowing)) = flowing(&look, looks.reading) {
                    for sign in run.text().chars() {
                        let from = text.len();
                        if sign == '\u{FFFC}' {
                            text.push_str(&words);
                            stood.push((from, text.len()));
                            looks.push(&flowing, text.len());
                        } else {
                            text.push(sign);
                            looks.push(&look, text.len());
                        }
                    }
                    last = Some((run.props(), look));
                    continue;
                }
                // Text set for one page says the page's number where it asks for it.
                match cx.resources.get::<PageNumbers>() {
                    Some(numbers) => text.push_str(&numbers.written(run.text())),
                    None => text.push_str(run.text()),
                }
                looks.push(&look, text.len());
                last = Some((run.props(), look));
            }
        }
        let (own, floated) = set_after(&mut text, &mut looks, moved);
        if looks.spans.is_empty() {
            looks.push(&start, 0);
        }
        Para::build(&text, &looks.spans, looks.paints, &block, inline, sane(start.size), cx.kept_out())
            .standing(stood)
            .floated(own, floated)
    }
}

/// Whether a block holds words besides its objects: only then is what floats set after them to be read.
fn worded(node: &Node) -> bool {
    let Body::Inline(runs) = node.body() else { return false };
    runs.iter().any(|run| run.is_live() && run.text().chars().any(|sign| sign != '\u{FFFC}'))
}

/// Objects set after a paragraph's text, each on a line of its own: where the text ends, and where each starts.
fn set_after(
    text: &mut String,
    looks: &mut Looks<'_>,
    moved: Vec<(u64, TextStyle)>,
) -> (usize, Vec<(usize, u64)>) {
    let own = text.len();
    let floated = moved
        .into_iter()
        .map(|(units, look)| {
            let start = text.len();
            text.push('\n');
            looks.push(&TextStyle { object: None, ..look.clone() }, text.len());
            text.push('\u{FFFC}');
            looks.push(&look, text.len());
            (start, units)
        })
        .collect();
    (own, floated)
}

/// One character of a block's text where the view may show other words in place of some of it:
/// the words in place of a stretch's first character and nothing seen for its others, words put
/// in where nothing is taken out with the character after them (or, at the block's end, before
/// them) — so that each character still stands for one, as a caret counts them.
fn stand_in(
    list: &[ed_layout::StandIn],
    (at, closing): (u64, bool),
    sign: char,
    look: &TextStyle,
    text: &mut String,
    stood: &mut Vec<(usize, usize)>,
    looks: &mut Looks<'_>,
) {
    let units = u64::try_from(sign.len_utf16()).unwrap_or(1);
    let next = at.saturating_add(units);
    let plain = TextStyle { object: None, ..look.clone() };
    let written = |one: &ed_layout::StandIn| TextStyle {
        color: one.ink.unwrap_or(look.color),
        highlight: one.behind.or(look.highlight),
        strike: one.struck,
        object: None,
        ..look.clone()
    };
    let from = text.len();
    let mut joined = false;
    let mut put = |one: &ed_layout::StandIn, text: &mut String, looks: &mut Looks<'_>| {
        let style = written(one);
        let base = text.len();
        text.push_str(&one.words);
        let mut painted_to = 0;
        for mark in &one.marks {
            if mark.from > painted_to {
                looks.push(&style, base.saturating_add(mark.from));
            }
            let marked = TextStyle { highlight: Some(mark.color), ..style.clone() };
            looks.push_target(&marked, base.saturating_add(mark.to), Some(mark.target));
            painted_to = mark.to;
        }
        if painted_to < one.words.len() {
            looks.push(&style, text.len());
        }
        joined = true;
    };
    for one in list.iter().filter(|one| one.from == one.to && one.from == at) {
        put(one, text, looks);
    }
    match list.iter().find(|one| one.from <= at && at < one.to) {
        None => {
            text.push(sign);
            looks.push(look, text.len());
        }
        Some(one) if one.from == at => put(one, text, looks),
        Some(_) => {
            text.push('\u{200B}');
            looks.push(&plain, text.len());
        }
    }
    if closing {
        for one in list.iter().filter(|one| one.from == one.to && one.from == next) {
            put(one, text, looks);
        }
    }
    if joined {
        stood.push((from, text.len()));
    }
}

/// What starts a stretch that reads in the direction of its own first strong letter, and what ends it.
const ISOLATE: char = '\u{2068}';
const END_ISOLATE: char = '\u{2069}';
/// What stands at each side of words that flow with their line, inside their colour.
const ROOM: char = '\u{a0}';

/// A mark that steers the direction of text: none of a field's own may end the stretch it is in.
fn is_steering(sign: char) -> bool {
    matches!(sign, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// The characters of an inline value. A control in the value cannot open
/// or close a directional scope in the surrounding paragraph.
pub fn flowing_chars(text: &str) -> impl Iterator<Item = char> {
    text.chars().map(|sign| if sign.is_control() || is_steering(sign) { ' ' } else { sign })
}

/// The words a look's object stands for where they flow with the line, as they are set — on one
/// line, whatever they hold — and the look they are set in. `None` for any other look.
fn flowing(look: &TextStyle, reading: bool) -> Option<(String, TextStyle)> {
    let object = look.object.as_ref()?;
    let Shown::Boxed { text, fill, flows: true, .. } = &object.shown else {
        return None;
    };
    if text.is_empty() || (object.float.is_some() && !reading) {
        return None;
    }
    // The words read in their own direction, whatever the line's: a number with spaces, a name
    // that ends in a full stop, stay as they were written. The marks that say so show nothing.
    // A little room at each side inside their colour keeps them from running into the words beside them.
    let mut words = String::from(ISOLATE);
    words.push(ROOM);
    words.extend(flowing_chars(text));
    words.push(ROOM);
    words.push(END_ISOLATE);
    Some((words, TextStyle { object: None, highlight: Some(*fill), ..look.clone() }))
}

/// One line of text in one look, not broken whatever its length: what stands outside the document's own
/// text, such as the line at the head of a page.
pub fn one_line(text: &str, look: &TextStyle, base: Base, fonts: Option<&Fonts>) -> Para {
    let mut looks = Looks {
        widest: Au(i32::MAX),
        fonts,
        reading: false,
        made: Vec::new(),
        spans: Vec::new(),
        paints: Vec::new(),
    };
    looks.push(look, text.len());
    let block = BlockStyle { base, ..BlockStyle::default() };
    Para::build(text, &looks.spans, looks.paints, &block, Au(i32::MAX), sane(look.size), &[])
}

impl TextBlock {
    /// A label as one line of text in the look the node's text starts from, read in the node's direction.
    fn label(&self, node: &Node, text: &str, rtl: bool, cx: &Cx<'_>) -> Para {
        let start = self.styles.node_text(node, &self.text);
        // A label is set as the first words after it are: in their family, their size and their
        // colour, so that a number does not stand in another font beside its item.
        let first = match node.body() {
            Body::Inline(runs) => {
                let looks =
                    runs.iter().filter(|run| run.is_live()).map(|run| self.styles.text(run.props(), &start));
                looks.into_iter().find(|look| look.object.is_none())
            }
            _ => None,
        };
        let start = match first {
            Some(first) => {
                TextStyle { families: first.families, size: first.size, color: first.color, ..start }
            }
            None => start,
        };
        let base = if rtl { Base::Rtl } else { Base::Ltr };
        // A box to tick is drawn, not written: no font need have its sign.
        let ticked = match text {
            EMPTY_BOX => Some(false),
            TICKED_BOX => Some(true),
            _ => None,
        };
        if let Some(ticked) = ticked {
            let object = crate::Object {
                shown: Shown::Tick(ticked),
                width: start.size,
                height: start.size,
                float: None,
                page_relative: false,
                sheet_index: None,
                wrap: false,
                clear: false,
                behind: false,
                said: None,
                carried: None,
                middle: false,
            };
            let look = TextStyle { object: Some(object), ..start };
            return one_line("\u{FFFC}", &look, base, cx.resources.get::<Fonts>());
        }
        one_line(text, &start, base, cx.resources.get::<Fonts>())
    }
}

impl BlockLayout for TextBlock {
    fn rules(&self, node: &Node) -> Rules {
        self.styles.block(node, self.block).rules
    }

    fn prepare(&self, node: &Arc<Node>, inline: Au, cx: &mut Cx<'_>) -> Arc<dyn Prepared> {
        Arc::new(Ready(Arc::new(self.para(node, inline, cx))))
    }

    fn fragment(
        &self,
        node: &Arc<Node>,
        prepared: &dyn Prepared,
        space: &Space,
        resume: Option<&Token>,
        cx: &mut Cx<'_>,
    ) -> Outcome {
        let Some(Ready(para)) = prepared.as_any().downcast_ref::<Ready>() else {
            return Outcome::BreakBefore;
        };
        let total = para.rows.len();
        let first = resume.map_or(0, |token| usize::try_from(token.cursor).unwrap_or(total)).min(total);
        let left = total.saturating_sub(first);
        let (mut take, mut appeal) = (left, Appeal::Perfect);
        if let Some(page) = space.page {
            let fits = |rows: &usize| para.span(&(first..first.saturating_add(*rows))) <= page.left;
            let fit = (1..=left).take_while(fits).count();
            if fit < left {
                // Leave enough lines on both sides, or break nowhere inside.
                take = fit.min(left.saturating_sub(wide(cx.policy.widows)));
                if take == 0 || (first == 0 && take < wide(cx.policy.orphans)) {
                    if fit == 0 && !page.at_start {
                        return Outcome::BreakBefore;
                    }
                    take = fit.clamp(1, left);
                    appeal = Appeal::ViolatesWidowsOrphans;
                }
            }
        }
        let rows = first..first.saturating_add(take);
        let more = rows.end < total;
        let text = cx.label(node.id()).filter(|_| first == 0).cloned();
        let label = text.map(|text| Arc::new(self.label(node, &text, para.rtl, cx)));
        let fragment = Arc::new(Fragment {
            node: node.id(),
            size: Size { inline: space.inline, block: para.span(&rows) },
            children: Vec::new(),
            continues: first > 0,
            more,
            payload: Some(Arc::new(TextPiece { para: Arc::clone(para), rows: rows.clone(), label })),
        });
        let rest =
            more.then(|| Rest { token: Token::new(node.id(), None, count(rows.end), Vec::new()), appeal });
        Outcome::Placed { fragment, rest }
    }
}
