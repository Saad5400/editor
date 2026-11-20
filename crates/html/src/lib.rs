//! Prose written as HTML: what is picked, for the clipboard of a browser, so that it is pasted
//! elsewhere — or here again — with its looks, its titles, its lists and its tables.

use core::fmt::Write as _;

use ed_base::Au;
use ed_display::Color;
use ed_inline::{Align, Counted, Grid, Listed, Passage, Piece, Shown, Stretch, TextStyle};

/// Text as HTML holds it: the three signs that mean something there, and the quote, written out.
fn safe(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// Text whose spaces HTML would fold away — the first of a block and its last, one after
/// another — written as spaces that do not break, so that they are there when it is read again.
/// `ends`: whether the text starts its block, and whether it ends it.
fn kept(text: &str, (starts, ends): (bool, bool)) -> String {
    let mut out = String::with_capacity(text.len());
    let mut signs = text.chars().peekable();
    let mut before: Option<char> = None;
    while let Some(c) = signs.next() {
        let edge = (starts && before.is_none()) || (ends && signs.peek().is_none());
        let folded = c == ' ' && (edge || matches!(before, Some(' ' | '\u{a0}' | '\n')));
        out.push(if folded { '\u{a0}' } else { c });
        before = Some(c);
    }
    out
}

/// A colour as a stylesheet writes it: red, green and blue, without how solid it is.
fn hex(color: Color) -> String {
    format!("#{:06x}", color.0 >> 8)
}

/// A length in the pixels of a stylesheet, of which there are four to three points.
fn pixels(length: Au) -> i32 {
    length.0.saturating_mul(4).div_euclid(3 * 64)
}

/// A size of text in points, to a quarter of a point.
fn points(size: Au) -> String {
    let quarters = size.0.div_euclid(16);
    let (whole, part) = (quarters.div_euclid(4), quarters.rem_euclid(4));
    match part {
        0 => whole.to_string(),
        1 => format!("{whole}.25"),
        2 => format!("{whole}.5"),
        _ => format!("{whole}.75"),
    }
}

/// One stretch of a block's text, in what differs from the look the block's text starts from.
fn stretch(out: &mut String, stretch: &Stretch, start: &TextStyle, ends: (bool, bool)) {
    let look = &stretch.look;
    if let Some(object) = &look.object {
        // Each character of the stretch stands for one object.
        for _ in stretch.text.chars() {
            match &object.shown {
                // A picture that is one colour is no picture a browser fetches.
                Shown::Picture(src) if src.starts_with("fill:") => {}
                Shown::Picture(src) => {
                    let _ = write!(
                        out,
                        r#"<img src="{}" width="{}" height="{}""#,
                        safe(src),
                        pixels(object.width),
                        pixels(object.height)
                    );
                    if let Some(said) = &object.said {
                        let _ = write!(out, r#" alt="{}""#, safe(said));
                    }
                    out.push('>');
                }
                Shown::Tick(ticked) => out.push_str(if *ticked { "\u{2611}" } else { "\u{2610}" }),
                // A sign for something written elsewhere stands small above the line.
                Shown::Mark(text) => {
                    let _ = write!(out, "<sup>{}</sup>", safe(text));
                }
                // What the object's plugin wrote of it goes along, so that it is put in again as itself.
                Shown::Boxed { text, .. } => match &object.carried {
                    Some(carried) => {
                        let _ =
                            write!(out, r#"<span data-ed-object="{}">{}</span>"#, safe(carried), safe(text));
                    }
                    None => out.push_str(&safe(text)),
                },
            }
        }
        return;
    }
    let mut styles = String::new();
    // A link's blue and its line are the link's, not looks of the text.
    let linked = stretch.link.is_some();
    if look.color != start.color && !linked {
        let _ = write!(styles, "color:{};", hex(look.color));
    }
    // Raised or lowered text says so, and its size as it was before it was made smaller: whoever
    // reads it makes it smaller again.
    let raised = look.rise != start.rise;
    let size = if raised { Au(look.size.0.saturating_mul(3).div_euclid(2)) } else { look.size };
    if (size.0.saturating_sub(start.size.0)).abs() > 2 {
        let _ = write!(styles, "font-size:{}pt;", points(size));
    }
    if raised {
        styles.push_str(if look.rise.0 > 0 { "vertical-align:super;" } else { "vertical-align:sub;" });
    }
    if look.families != start.families
        && let Some(family) = look.families.first()
    {
        // A family's name is written between quotes of its own.
        let name: String = family.chars().filter(|c| *c != '\'' && *c != '\\').collect();
        let _ = write!(styles, "font-family:'{name}';");
    }
    if let Some(behind) = look.highlight {
        let _ = write!(styles, "background-color:{};", hex(behind));
    }
    // Text that is not bold in a block whose text is bold of itself — a title's — says so, or it
    // would be read back as bold as the rest.
    if start.bold && !look.bold {
        styles.push_str("font-weight:normal;");
    }

    let tags = [
        ("b", look.bold && !start.bold),
        ("i", look.italic && !start.italic),
        ("u", look.underline && !start.underline && !linked),
        ("s", look.strike && !start.strike),
    ];
    if let Some(address) = &stretch.link {
        let _ = write!(out, r#"<a href="{}">"#, safe(address));
    }
    if !styles.is_empty() {
        let _ = write!(out, r#"<span style="{}">"#, safe(&styles));
    }
    for (tag, on) in tags {
        if on {
            let _ = write!(out, "<{tag}>");
        }
    }
    // A line that ends inside a block is a break there.
    out.push_str(&kept(&safe(&stretch.text), ends).replace('\n', "<br>"));
    for (tag, on) in tags.iter().rev() {
        if *on {
            let _ = write!(out, "</{tag}>");
        }
    }
    if !styles.is_empty() {
        out.push_str("</span>");
    }
    if linked {
        out.push_str("</a>");
    }
}

/// What a block says of itself on its tag: which side its lines start at, and where they stand.
fn said(passage: &Passage) -> String {
    let mut said = String::from(if passage.rtl { r#" dir="rtl""# } else { r#" dir="ltr""# });
    let align = match passage.block.align {
        Align::Start => None,
        Align::Center => Some("center"),
        Align::End => Some("end"),
        Align::Justify => Some("justify"),
    };
    // Where its lines stand, the colour behind it, the lines along its edges.
    let mut styles = String::new();
    if let Some(align) = align {
        let _ = write!(styles, "text-align:{align};");
    }
    if let Some(fill) = passage.block.fill {
        let _ = write!(styles, "background-color:{};", hex(fill));
    }
    if let Some((color, which)) = passage.block.edges {
        use ed_inline::{EDGE_BOTTOM, EDGE_END, EDGE_START, EDGE_TOP};
        // Left and right as they are seen: whoever reads this may know no other way to say a side.
        let (start, end) = if passage.rtl { ("right", "left") } else { ("left", "right") };
        let sides = [(EDGE_TOP, "top"), (EDGE_BOTTOM, "bottom"), (EDGE_START, start), (EDGE_END, end)];
        for (edge, side) in sides {
            if which & edge != 0 {
                let _ = write!(styles, "border-{side}:1px solid {};", hex(color));
            }
        }
    }
    if !styles.is_empty() {
        let _ = write!(said, r#" style="{}""#, styles.trim_end_matches(';'));
    }
    // What the block says of the room around it and of its lines, for a page of this editor
    // that puts it in again.
    if let Some(set) = &passage.set {
        let _ = write!(said, r#" data-ed-set="{}""#, safe(set));
    }
    // What the block's plugin wrote of it goes along, so that it is put in again as itself.
    if let Some(carried) = &passage.carried {
        let _ = write!(said, r#" data-ed-block="{}""#, safe(carried));
    }
    said
}

/// The words of a block, or a break where it has none: an empty block is still a line.
fn words(out: &mut String, passage: &Passage) {
    if passage.text.is_empty() {
        out.push_str("<br>");
    }
    let last = passage.text.len().saturating_sub(1);
    for (at, part) in passage.text.iter().enumerate() {
        stretch(out, part, &passage.look, (at == 0, at == last));
    }
}

/// Whether a label counts: a number or a letter, and not a dot or a dash.
fn counts(label: &str) -> bool {
    label.chars().next().is_some_and(char::is_alphanumeric)
}

/// The list a block is an item of: what the block says, or what its label looks like.
fn list_of(passage: &Passage) -> Option<Listed> {
    passage.list.or_else(|| {
        let counted = if counts(passage.label.as_deref()?) { Counted::Numbers } else { Counted::Dots };
        Some(Listed { counted, depth: 0, number: 0, bracket: false })
    })
}

/// The tag that opens a list of a kind: what a browser counts it with, and under `data-list` the
/// kind's name for a page that reads it back.
fn opens(counted: Counted) -> &'static str {
    match counted {
        Counted::Dots => "<ul>",
        Counted::Numbers => "<ol>",
        Counted::Letters => r#"<ol type="a" data-list="alpha">"#,
        Counted::Roman => r#"<ol type="i" data-list="roman">"#,
        Counted::Abjad => r#"<ol data-list="abjad">"#,
        Counted::Indic => r#"<ol style="list-style-type:arabic-indic" data-list="arabic-indic">"#,
        Counted::Levels => r#"<ol data-list="legal">"#,
    }
}

fn grid(out: &mut String, grid: &Grid) {
    out.push_str(if grid.rtl { r#"<table dir="rtl""# } else { "<table" });
    // The colour of its lines, and which of them are drawn where not all are.
    if let Some(color) = grid.line {
        let _ = write!(out, r#" style="border-color:{}""#, hex(color));
    }
    match grid.lines {
        ed_inline::GridLines::All => {}
        ed_inline::GridLines::Between => out.push_str(r#" data-ed-lines="between""#),
        ed_inline::GridLines::None => out.push_str(r#" data-ed-lines="none""#),
    }
    out.push('>');
    // The columns that say how wide they are say so; the others say nothing.
    if grid.asked.iter().any(Option::is_some) {
        out.push_str("<colgroup>");
        for width in &grid.asked {
            match width {
                Some(width) => {
                    let _ = write!(out, r#"<col style="width:{}pt">"#, points(*width));
                }
                None => out.push_str("<col>"),
            }
        }
        out.push_str("</colgroup>");
    }
    for row in &grid.rows {
        out.push_str("<tr>");
        for cell in &row.cells {
            out.push_str("<td");
            if cell.cols > 1 {
                let _ = write!(out, r#" colspan="{}""#, cell.cols);
            }
            if cell.rows > 1 {
                let _ = write!(out, r#" rowspan="{}""#, cell.rows);
            }
            // The colour behind the cell, and where what it holds stands in its room.
            let mut styles = String::new();
            if let Some(fill) = cell.fill {
                let _ = write!(styles, "background-color:{};", hex(fill));
            }
            match cell.stand {
                ed_inline::Stand::Top => {}
                ed_inline::Stand::Middle => styles.push_str("vertical-align:middle;"),
                ed_inline::Stand::Bottom => styles.push_str("vertical-align:bottom;"),
            }
            if !styles.is_empty() {
                let _ = write!(out, r#" style="{styles}""#);
            }
            out.push('>');
            pieces(out, &cell.pieces);
            out.push_str("</td>");
        }
        out.push_str("</tr>");
    }
    out.push_str("</table>");
}

fn pieces(out: &mut String, all: &[Piece]) {
    // The lists that are open, the outermost first: what each counts with. A list inside a list
    // stands in it between its items, as most writers of HTML put it.
    let mut open: Vec<Counted> = Vec::new();
    let close = |out: &mut String, open: &mut Vec<Counted>, down_to: usize| {
        while open.len() > down_to {
            let counted = open.pop() != Some(Counted::Dots);
            out.push_str(if counted { "</ol>" } else { "</ul>" });
        }
    };
    // Blocks with a line down their side are a quote: those that follow one another, one quote.
    let mut quoted = false;
    // Whether the numbers of each list that is open are closed by a bracket.
    let mut brackets: Vec<bool> = Vec::new();
    for piece in all {
        let quote = matches!(piece, Piece::Text(passage) if passage.block.barred.is_some());
        if quote != quoted {
            close(out, &mut open, 0);
            out.push_str(if quote { "<blockquote>" } else { "</blockquote>" });
            quoted = quote;
        }
        match piece {
            Piece::Grid(found) => {
                close(out, &mut open, 0);
                grid(out, found);
            }
            Piece::Text(passage) => {
                let about = said(passage);
                // A title is a title whatever number stands before it.
                if let Some(level) = passage.title {
                    close(out, &mut open, 0);
                    let level = level.clamp(1, 6);
                    let _ = write!(out, "<h{level}{about}>");
                    words(out, passage);
                    let _ = write!(out, "</h{level}>");
                } else if let Some(item) = list_of(passage) {
                    let depth = usize::from(item.depth).saturating_add(1);
                    close(out, &mut open, depth);
                    brackets.truncate(open.len());
                    // A list of another kind at this depth — or one whose numbers are closed
                    // otherwise — ends the one that was open there.
                    let other = open.last() != Some(&item.counted) || brackets.last() != Some(&item.bracket);
                    if open.len() == depth && other {
                        close(out, &mut open, depth.saturating_sub(1));
                        brackets.truncate(open.len());
                    }
                    while open.len() < depth {
                        brackets.push(item.bracket);
                        // A list whose numbers are closed by a bracket says so, for a page
                        // that reads it back.
                        let tag = opens(item.counted);
                        match tag.strip_suffix('>').filter(|_| item.bracket) {
                            Some(open) => {
                                out.push_str(open);
                                out.push_str(" data-bracket=\"1\">");
                            }
                            None => out.push_str(tag),
                        }
                        open.push(item.counted);
                    }
                    let _ = write!(out, "<li{about}>");
                    words(out, passage);
                    out.push_str("</li>");
                } else {
                    close(out, &mut open, 0);
                    let _ = write!(out, "<p{about}>");
                    words(out, passage);
                    out.push_str("</p>");
                }
            }
        }
    }
    close(out, &mut open, 0);
    if quoted {
        out.push_str("</blockquote>");
    }
}

/// The pieces as HTML for a reader — an e-mail, a page — and not for a clipboard: without what the
/// plugins wrote of their fields and clauses to make them again where they are pasted, which is
/// the application's own and nothing a reader of the text is to be sent.
pub fn read(all: &[Piece]) -> String {
    write(&bare(all))
}

/// The pieces without what their plugins wrote of them for a clipboard.
fn bare(all: &[Piece]) -> Vec<Piece> {
    let plain = |piece: &Piece| match piece {
        Piece::Text(passage) => {
            let mut passage = (**passage).clone();
            passage.carried = None;
            passage.set = None;
            for stretch in &mut passage.text {
                if let Some(object) = &mut stretch.look.object {
                    object.carried = None;
                }
            }
            Piece::text(passage)
        }
        Piece::Grid(grid) => {
            let mut grid = grid.clone();
            for cell in grid.rows.iter_mut().flat_map(|row| row.cells.iter_mut()) {
                cell.pieces = bare(&cell.pieces);
            }
            Piece::Grid(grid)
        }
    };
    all.iter().map(plain).collect()
}

/// The pieces as words alone: a block a line, an item of a list after its label, a field as the
/// words it shows, a picture as what it is said to show, a table's row a line with a tab between
/// its cells — and where a cell holds more than one block, a space between them.
pub fn plain(all: &[Piece]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for piece in all {
        match piece {
            Piece::Text(passage) => lines.push(line(passage)),
            Piece::Grid(grid) => {
                for row in &grid.rows {
                    let cells: Vec<String> = row
                        .cells
                        .iter()
                        .map(|cell| plain(&cell.pieces).split('\n').collect::<Vec<_>>().join(" "))
                        .collect();
                    lines.push(cells.join("\t"));
                }
            }
        }
    }
    lines.join("\n")
}

/// The words of one block of text, after its label where it has one.
fn line(passage: &Passage) -> String {
    let mut out = String::new();
    if let Some(label) = passage.label.as_deref().filter(|label| !label.is_empty()) {
        out.push_str(label);
        out.push(' ');
    }
    for stretch in &passage.text {
        match &stretch.look.object {
            None => out.push_str(&stretch.text),
            Some(object) => {
                let (said, sign) = match &object.shown {
                    Shown::Boxed { text, .. } => (&**text, false),
                    Shown::Mark(text) => (&**text, true),
                    Shown::Tick(ticked) => (if *ticked { "[x]" } else { "[ ]" }, false),
                    Shown::Picture(_) => (object.said.as_deref().unwrap_or(""), false),
                };
                // Each character of the stretch stands for one object; a sign for something written
                // elsewhere is set off from the words it follows.
                for _ in stretch.text.chars() {
                    if sign {
                        out.push('[');
                    }
                    out.push_str(said);
                    if sign {
                        out.push(']');
                    }
                }
            }
        }
    }
    out
}

/// The pieces as HTML: a paragraph a block, titles by their level, blocks with a label as items of
/// a list, grids as tables; text in what its look differs by from its block's.
pub fn write(all: &[Piece]) -> String {
    let mut out = String::new();
    pieces(&mut out, all);
    out
}
