//! Text: fonts, shaping, direction, lines. Knows nothing of documents or pages.

mod font;
mod line;
mod shape;

pub use ed_base::Affinity;
pub use font::{Font, Seg, Styled};
pub use line::{Break, Line, LineEnd, Seen, Stop, TabKind, Tabs, next_line, solid};
pub use shape::{Base, Cluster, Glyph, Item, Shaped, Span, Style, ends_line, graphemes, shape, word_starts};
