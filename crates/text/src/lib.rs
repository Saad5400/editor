//! Text: fonts, shaping, direction, lines. Knows nothing of documents or pages.

mod font;
mod line;
mod shape;

pub use font::Font;
pub use line::{Affinity, Break, Line, LineEnd, Seen, next_line, solid};
pub use shape::{Base, Cluster, Glyph, Item, Shaped, Span, Style, ends_line, shape};
