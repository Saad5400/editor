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
#[allow(clippy::struct_excessive_bools, reason = "four separate facts about a look, each set on its own")]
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
    /// Each character of the stretch is a picture, not a letter.
    pub object: Option<Object>,
}

/// A picture in a line: where it is fetched from, and how large it stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Object {
    pub src: Arc<str>,
    pub width: Au,
    pub height: Au,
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
            object: None,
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
    pub rules: Rules,
}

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
            rules: Rules::default(),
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
