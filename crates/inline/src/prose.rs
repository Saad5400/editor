//! A document as prose: its blocks of text and its tables in reading order, each with the look it has,
//! and nothing about pages or lines. What a file that holds text and not pages is written from: a Word
//! file sets its own lines.

use std::sync::Arc;

use ed_base::Au;
use ed_display::Color;
use ed_layout::Geometry;

use crate::style::{BlockStyle, TextStyle};

/// A whole document.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Prose {
    pub sheet: Geometry,
    /// A lone line is allowed at the top or bottom of a page.
    pub loose_ends: bool,
    pub body: Vec<Piece>,
    /// The notes written about stretches of its text: comments. Where each starts and ends is said
    /// by the blocks of text (`Passage::marks`).
    pub notes: Vec<Note>,
    /// What stands at the head of every page, and at its foot. In their text `{page}` stands for the
    /// page's number and `{pages}` for how many there are.
    pub head: Option<End>,
    pub foot: Option<End>,
    /// Even pages show ends of their own (`End::even`, `OwnEnd::even`): Word's even and odd heads.
    pub even_pages: bool,
    /// How many columns the text of its pages is set in and the room between two: one where it
    /// says nothing.
    pub columns: (usize, Au),
    /// Its sections, the document's own first, where it has more than its own (ADR 0068); none
    /// where it is one section on `sheet`.
    pub sections: Vec<ProseSection>,
    /// What is set at the foot of the page its sign is on, by the number the sign says
    /// (`Stretch::foot`): the pieces of `body` that are its words.
    pub footnotes: Vec<Vec<usize>>,
}

/// A stretch of a document whose pages are of a sheet and numbers of their own.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ProseSection {
    /// The first piece of the body it holds.
    pub at: usize,
    pub sheet: Geometry,
    /// The number its first page has, where it does not go on from the page before.
    pub first_number: Option<usize>,
    /// Where its pages show their number and in what words, and how the numbers are written.
    pub numbers: Option<SectionNumbers>,
    /// What it has at the head and the foot of its pages of its own; what it does not have is the
    /// section's before it.
    pub head: Option<OwnEnd>,
    pub foot: Option<OwnEnd>,
}

/// What a section has of its own at one end of its pages: for every page, its first page, its
/// even pages. Each that is `None` is the section's before it; the first page's is only its own.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct OwnEnd {
    pub edge: Option<Au>,
    /// Its first page shows nothing at this end.
    pub skip_first: bool,
    pub every: Option<Vec<Piece>>,
    pub first: Option<Vec<Piece>>,
    pub even: Option<Vec<Piece>>,
}

/// A section's page numbers: at the head or the foot, a line whose text says `{page}` and
/// `{pages}` where the numbers stand.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SectionNumbers {
    pub head: bool,
    pub line: Box<Passage>,
    pub digits: crate::Digits,
}

/// What stands at one end of every page.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct End {
    /// How far it stands from the sheet's edge.
    pub edge: Au,
    /// The first page does not show it: a page of the title.
    pub skip_first: bool,
    pub pieces: Vec<Piece>,
    /// What stands there on the first page in place of it: other words for that page.
    pub first: Option<Vec<Piece>>,
    /// What stands there on even pages where they have ends of their own.
    pub even: Option<Vec<Piece>>,
}

/// A note about a stretch of text: who wrote it, and its words.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Note {
    pub who: Arc<str>,
    pub text: Arc<str>,
}

/// Where a note's stretch starts or ends in a block of text: before the stretch of that number
/// (after the last, where the number is how many there are).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoteMark {
    pub before: usize,
    /// Which of the document's notes, counted from none.
    pub note: usize,
    /// Its stretch ends here; otherwise it starts here.
    pub end: bool,
}

/// What an open suggestion did to a stretch: wrote it, or would take it out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    Written,
    TakenOut,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Piece {
    Text(Box<Passage>),
    Grid(Grid),
}

impl Piece {
    /// A block of text as a piece.
    pub fn text(passage: Passage) -> Self {
        Self::Text(Box::new(passage))
    }
}

/// What the items of a list are counted with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Counted {
    /// Not counted: a dot before each.
    Dots,
    Numbers,
    Letters,
    Roman,
    /// The Arabic letters in their old order.
    Abjad,
    /// Numbers in the digits Arabic is written with.
    Indic,
    /// The numbers of every level down to the item's own: 2.1.3.
    Levels,
}

/// A block is an item of a list: how its list counts, how deep it is from none, and the number it
/// has at its depth — one for a list's first, nought for an item that is not counted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Listed {
    pub counted: Counted,
    pub depth: u8,
    pub number: u64,
    /// Its number is closed by a bracket — `1)` — and not by a point.
    pub bracket: bool,
}

/// One block of text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Passage {
    pub block: BlockStyle,
    /// Its lines start at the right.
    pub rtl: bool,
    /// How wide the room is that its lines have before its own indents.
    pub room: Au,
    /// The look its text starts from: that of its label, and of its line when it is empty.
    pub look: TextStyle,
    /// What it is labelled with — a number, a dot — in the room before its first line.
    pub label: Option<Arc<str>>,
    /// It is an item of a list: a file that has lists of its own writes it as one, in place of
    /// its label.
    pub list: Option<Listed>,
    /// It is a title, of this level counted from one: what an outline of the document is made of.
    pub title: Option<u8>,
    /// What its plugin wrote of it for a clipboard, so that it is put in again as what it is.
    pub carried: Option<Arc<String>>,
    /// What the block itself says of how it is set — the room around it, the height of its
    /// lines — as its plugin wrote it for a page of this editor to read back.
    pub set: Option<Arc<str>>,
    /// Where notes about its text start and end.
    pub marks: Vec<NoteMark>,
    pub text: Vec<Stretch>,
}

/// A stretch of text in one look. Where the look is an object's, each character stands for one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stretch {
    pub text: Arc<str>,
    pub look: TextStyle,
    /// The address the stretch leads to, if it leads somewhere.
    pub link: Option<Arc<str>>,
    /// What an open suggestion did to it, and who made the suggestion.
    pub change: Option<(Change, Arc<str>)>,
    /// It is the one sign of what is set at the foot of its page: of this number among `Prose::footnotes`.
    pub foot: Option<usize>,
}

/// Which lines a grid is drawn with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GridLines {
    All,
    /// Only those down between its columns.
    Between,
    None,
}

/// Where in its room a cell's content stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stand {
    Top,
    Middle,
    Bottom,
}

/// A table.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Grid {
    /// How wide each column is.
    pub columns: Vec<Au>,
    /// How wide each column says it is; one that says nothing shares the room that is left.
    pub asked: Vec<Option<Au>>,
    pub rows: Vec<GridRow>,
    pub lines: GridLines,
    /// Its first column is at the right.
    pub rtl: bool,
    /// How many rows at its head are shown again on every page it goes on to.
    pub header: usize,
    /// The room between a cell's sides and what is in it, and between its top and bottom and that.
    pub pad: Au,
    pub pad_down: Au,
    /// Its rows stay on one page each.
    pub whole: bool,
    /// Spacing between the table and the blocks on either side.
    pub space_before: Au,
    pub space_after: Au,
    /// How much of each cell's vertical padding is occupied by the horizontal rule.
    pub rule_inset: Au,
    /// The colour used by the page when the table has no explicit override.
    pub default_line: Color,
    /// An explicit colour, kept separate for clipboard and HTML round trips.
    pub line: Option<Color>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GridRow {
    /// It is at least this tall.
    pub height: Option<Au>,
    /// The cells that start in this row, by column.
    pub cells: Vec<GridCell>,
}

impl GridCell {
    /// A cell of one column and one row with nothing in it.
    pub const EMPTY: Self =
        Self { col: 0, cols: 1, rows: 1, fill: None, stand: Stand::Top, pieces: Vec::new() };
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GridCell {
    /// The column it starts in, counted from none, and how many columns and rows it lies over.
    pub col: usize,
    pub cols: usize,
    pub rows: usize,
    pub fill: Option<Color>,
    pub stand: Stand,
    pub pieces: Vec<Piece>,
}

/// Whether a character says which way text runs, and if so whether from the right. Digits say nothing.
pub fn strong(c: char) -> Option<bool> {
    if c.is_numeric() {
        return None;
    }
    let from_right = matches!(
        u32::from(c),
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x1_0800..=0x1_0FFF | 0x1_E800..=0x1_EFFF
    );
    (from_right || c.is_alphabetic()).then_some(from_right)
}
