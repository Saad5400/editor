//! How text and the block that holds it are set, and who decides.

use core::fmt;
use std::sync::Arc;

use ed_base::Au;
use ed_display::Color;
use ed_layout::Rules;
use ed_model::{Node, Props};
use ed_text::Base;

/// How a stretch of text looks. Plugins change the fields their properties stand for.
#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "separate facts about a look, each set on its own")]
pub struct TextStyle {
    /// Font families to try, in order, before the fallbacks.
    pub families: Vec<Arc<str>>,
    pub size: Au,
    pub bold: bool,
    pub italic: bool,
    pub color: Color,
    pub underline: bool,
    pub strike: bool,
    /// A colour laid behind the text, as tall as its line.
    pub highlight: Option<Color>,
    /// How far above the line's baseline the text stands; below it where the length is less
    /// than nothing.
    pub rise: Au,
    /// Each character of the stretch is an object, not a letter.
    pub object: Option<Object>,
    /// Pairs of letters are set as the font's kerning says; off, as Word sets text it is not asked to kern.
    pub kern: bool,
}

/// What stands in a line in place of a character, and how large.
#[allow(
    clippy::struct_excessive_bools,
    reason = "separate facts about where an object stands, each set on its own"
)]
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Object {
    pub shown: Shown,
    pub width: Au,
    pub height: Au,
    /// The object floats: it takes no room in its line and is drawn over the page, its corner this far
    /// across from the edge where its block's lines start and this far down from the block's top.
    pub float: Option<(Au, Au)>,
    /// A floating object anchored to the page margins takes its coordinates from the
    /// top left of the page on which its block begins, independent of text reflow.
    pub page_relative: bool,
    /// A physical page for a page-relative object, counted from zero.
    pub sheet_index: Option<usize>,
    /// An object that floats takes room from the lines of its own block: they end before it or
    /// start after it, and none is set under it. Otherwise it lies over the text.
    pub wrap: bool,
    /// Taking room so, it has no line beside it: the text goes on under it.
    pub clear: bool,
    /// A floating object drawn under the text of its page, as Word's letterheads are.
    pub behind: bool,
    /// Words for whoever cannot see the object: what a file that keeps such words says of it.
    pub said: Option<Arc<str>>,
    /// What the object is, written out by the plugin whose it is, for whoever copies it: what a
    /// clipboard carries so that the object is put in again as itself.
    pub carried: Option<Arc<str>>,
    /// In its line, the object is centred on the line's middle, where a small letter's middle is,
    /// instead of standing on the baseline.
    pub middle: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Shown {
    /// A picture, fetched from this address, drawn as large as the object.
    Picture(Arc<str>),
    /// A box of one colour with a line of text in it, in the look of the text around it. The box grows
    /// to hold its text as far as the line has room; text longer than that is cut short. With
    /// `flows`, and where it does not float, there is no box: its text stands in the line as the
    /// text around it does, goes on over lines with it, and has the colour behind it. With `fits`
    /// the text is a name for what is to come into the box and the box is not there to hold it:
    /// it is no larger than text usually is, and smaller still until it lies in the box on one line.
    Boxed { text: Arc<str>, fill: Color, flows: bool, fits: bool },
    /// A sign in the text that stands for something written elsewhere — a note's number: its text
    /// alone, as wide as it is, with no box around it.
    Mark(Arc<str>),
    /// A small square to tick, drawn and not written — no font need have it: empty, or ticked.
    Tick(bool),
}

/// The longest picture carried inside the document itself, in bytes of its address.
const LONGEST_INSIDE: usize = 4 << 20;

/// An address a picture may be had from: on the web, on the server the editor came from, or the picture
/// itself written into the address (`data:`), of a kind that is only a picture: PNG, JPEG, GIF, WebP.
pub fn picture_address(src: &str) -> bool {
    let starts = |start: &str| src.get(..start.len()).is_some_and(|head| head.eq_ignore_ascii_case(start));
    for kind in ["png", "jpeg", "gif", "webp"] {
        let head = format!("data:image/{kind};base64,");
        if starts(&head) {
            let inside = src.get(head.len()..).unwrap_or("");
            let written = !inside.is_empty()
                && inside.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b));
            return written && src.len() <= LONGEST_INSIDE;
        }
    }
    let web = (starts("https://") && src.len() > 8) || (starts("http://") && src.len() > 7);
    let own = src.starts_with('/') && !src.starts_with("//") && src.len() > 1;
    (web || own) && src.len() <= 2048 && !src.chars().any(|c| c.is_control() || c.is_whitespace())
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            families: Vec::new(),
            size: Au::points(12),
            bold: false,
            italic: false,
            color: Color::BLACK,
            underline: false,
            strike: false,
            highlight: None,
            rise: Au::ZERO,
            object: None,
            kern: true,
        }
    }
}

/// Where a line's text sits in the room it has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    /// At the edge where the block's lines start.
    #[default]
    Start,
    Center,
    End,
    /// Every line but the last filled from edge to edge by widening its spaces; the last as `Start`.
    Justify,
}

/// The height of a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Leading {
    /// What the tallest font on the line asks for.
    #[default]
    Font,
    /// That, times so many hundredths.
    Percent(u32),
    Exact(Au),
    /// So many thousandths of the size of the largest text on the line, whatever its font asks
    /// for — as a web page counts a line's height. An object taller than that makes its line
    /// taller.
    OfSize(u32),
}

/// How a block of text is set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BlockStyle {
    pub align: Align,
    pub base: Base,
    /// Room left empty at the two ends of every line.
    pub indent_start: Au,
    pub indent_end: Au,
    /// More room at the start of the first line only.
    pub first_line: Au,
    /// More room at the start of every line but the first.
    pub hanging: Au,
    pub leading: Leading,
    /// No line of the block is less tall than this, whatever its text asks for.
    pub least: Au,
    /// The stops its tabs go to, from the edge its lines start at.
    pub tabs: ed_text::Tabs,
    pub rules: Rules,
    /// A line of this colour is drawn across the block, through the middle of its first line.
    pub ruled: Option<Color>,
    /// A line of this colour is drawn down the block, this far from the edge its lines start at.
    pub barred: Option<(Color, Au)>,
    /// A colour laid behind the whole block.
    pub fill: Option<Color>,
    /// Lines of this colour along the block's edges: which of them, as `EDGE_*` added up.
    pub edges: Option<(Color, u8)>,
    /// How much of the room before the lines is there for a label to stand in — an item's
    /// number, its dot: what is drawn in the room before the lines keeps out of it.
    pub label_room: Au,
}

/// The edges of a block a line may be drawn along: above it, below it, at the side its lines
/// start at and at the side they end at.
pub const EDGE_TOP: u8 = 1;
pub const EDGE_BOTTOM: u8 = 2;
pub const EDGE_START: u8 = 4;
pub const EDGE_END: u8 = 8;

impl Default for BlockStyle {
    fn default() -> Self {
        Self {
            align: Align::Start,
            base: Base::Auto,
            indent_start: Au::ZERO,
            indent_end: Au::ZERO,
            first_line: Au::ZERO,
            hanging: Au::ZERO,
            leading: Leading::Font,
            least: Au::ZERO,
            tabs: ed_text::Tabs::default(),
            rules: Rules::default(),
            ruled: None,
            barred: None,
            fill: None,
            edges: None,
            label_room: Au::ZERO,
        }
    }
}

pub type TextFn = dyn Fn(&Props, &mut TextStyle) + Send + Sync;
pub type BlockFn = dyn Fn(&Node, &mut BlockStyle) + Send + Sync;
pub type NodeTextFn = dyn Fn(&Node, &mut TextStyle) + Send + Sync;

/// What every plugin said about how properties and attributes change the look, in the order they said it:
/// a later one has the last word.
#[derive(Clone, Default)]
pub struct Styles {
    pub text: Vec<Arc<TextFn>>,
    pub block: Vec<Arc<BlockFn>>,
    /// Changes to the style a node's text starts from, before the text's own properties.
    pub node_text: Vec<Arc<NodeTextFn>>,
}

impl fmt::Debug for Styles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Styles")
            .field("text", &self.text.len())
            .field("block", &self.block.len())
            .field("node_text", &self.node_text.len())
            .finish()
    }
}

impl Styles {
    pub fn block(&self, node: &Node, start: BlockStyle) -> BlockStyle {
        let mut style = start;
        for change in &self.block {
            change(node, &mut style);
        }
        style
    }

    pub fn node_text(&self, node: &Node, start: &TextStyle) -> TextStyle {
        let mut style = start.clone();
        for change in &self.node_text {
            change(node, &mut style);
        }
        style
    }

    pub fn text(&self, props: &Props, start: &TextStyle) -> TextStyle {
        let mut style = start.clone();
        for change in &self.text {
            change(props, &mut style);
        }
        style
    }
}
