//! A node of text laid out in lines: the document's text and its properties handed to the text engine,
//! the lines put on pages. Names no node type and no property: plugins say what each one means.

mod block;
mod fonts;
mod para;
mod prose;
mod style;

pub use block::{Digits, EMPTY_BOX, PageNumbers, TICKED_BOX, TextBlock, flowing_chars, numeral, one_line};
pub use ed_text::{Affinity, Base, Font, graphemes};
pub use fonts::Fonts;
pub use para::{BAR, KEPT, LABEL_GAP, Para, RULE, Row, TextPiece};
pub use prose::{
    Change, Counted, End, Grid, GridCell, GridLines, GridRow, Listed, Note, NoteMark, OwnEnd, Passage, Piece,
    Prose, ProseSection, SectionNumbers, Stand, Stretch, strong,
};
pub use style::{
    Align, BlockFn, BlockStyle, Leading, NodeTextFn, Object, Shown, Styles, TextFn, TextStyle,
    picture_address,
};

pub use ed_text::{Stop, TabKind, Tabs};
pub use style::{EDGE_BOTTOM, EDGE_END, EDGE_START, EDGE_TOP};
