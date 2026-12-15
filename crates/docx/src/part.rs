//! The parts of a Word file that hold text — the document, what stands at the head of pages, what
//! stands at their foot — and the writing of prose into them.

use core::fmt::Write;
use std::collections::BTreeMap;

use ed_base::Au;
use ed_display::Color;
use ed_inline::{
    Align, Change, Counted, Grid, GridCell, GridLines, Leading, Listed, Object, Passage, Piece, Shown, Stand,
    Stretch, TextStyle, strong,
};

use crate::Sources;

/// A length in twentieths of a point, the unit of most of Word's lengths.
pub(crate) fn twips(length: Au) -> i64 {
    i64::from(length.0).saturating_mul(5).div_euclid(16)
}

/// A text size in half points.
fn halves(size: Au) -> i64 {
    i64::from(size.0).div_euclid(32).clamp(2, 3276)
}

/// A length in the unit of drawings: 12700 to a point.
fn emu(length: Au) -> i64 {
    i64::from(length.0).saturating_mul(3175).div_euclid(16)
}

fn hex(color: Color) -> String {
    let [red, green, blue, _] = color.0.to_be_bytes();
    format!("{red:02X}{green:02X}{blue:02X}")
}

/// Text as it may stand in the file: its signs that the file reads as its own written out, and
/// nothing a file of this kind may not hold.
pub(crate) fn safe(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\u{FFFE}' | '\u{FFFF}' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// What a character says about the way text runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// A letter that runs from the right, or from the left.
    Letter(bool),
    /// A digit, or a number Word counts: it goes on as the letters before it run.
    Digit,
    /// A space, a sign, an object: it runs as what stands on both its sides does.
    Other,
}

/// One of the two words that stand for a number Word counts, if the text starts with one: how many
/// characters it takes and what Word is asked for.
fn token(chars: &[char]) -> Option<(usize, &'static str)> {
    let starts =
        |word: &str| chars.len() >= word.len() && chars.iter().zip(word.chars()).all(|(a, b)| *a == b);
    if starts("{pages}") {
        Some((7, "NUMPAGES"))
    } else if starts("{page}") {
        Some((6, "PAGE"))
    } else {
        None
    }
}

/// What each character of a text says about its direction. With `numbers`, the words that stand for
/// the numbers of pages count as the digits they will be.
fn said(text: &str, numbers: bool) -> Vec<Way> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::with_capacity(chars.len());
    let mut at = 0_usize;
    while let Some(c) = chars.get(at) {
        let counted = chars.get(at..).and_then(token).filter(|_| numbers);
        if let Some((taken, _)) = counted {
            found.extend(core::iter::repeat_n(Way::Digit, taken));
            at = at.saturating_add(taken);
            continue;
        }
        found.push(match strong(*c) {
            Some(rtl) => Way::Letter(rtl),
            None if c.is_numeric() => Way::Digit,
            None => Way::Other,
        });
        at = at.saturating_add(1);
    }
    found
}

/// Which way each character of a block's text runs, read over the whole block: letters as they are;
/// digits as the letters before them, or as the block where none are; what has no direction of its
/// own as what stands on both its sides where the two agree, and as the block where they do not —
/// the block's two ends counting as the block.
fn resolved(said: &[Way], block_rtl: bool) -> Vec<bool> {
    let mut before = block_rtl;
    let known: Vec<Option<bool>> = said
        .iter()
        .map(|way| match way {
            Way::Letter(rtl) => {
                before = *rtl;
                Some(*rtl)
            }
            Way::Digit => Some(before),
            Way::Other => None,
        })
        .collect();
    let mut found = Vec::with_capacity(known.len());
    let mut last = block_rtl;
    let mut at = 0_usize;
    while let Some(way) = known.get(at) {
        if let Some(way) = way {
            found.push(*way);
            last = *way;
            at = at.saturating_add(1);
            continue;
        }
        let open = known.iter().skip(at).take_while(|way| way.is_none()).count();
        let next = known.get(at.saturating_add(open)).copied().flatten().unwrap_or(block_rtl);
        found.extend(core::iter::repeat_n(if last == next { last } else { block_rtl }, open));
        at = at.saturating_add(open);
    }
    found
}

/// How a run of text looks, as Word says it: the same for letters of every script.
fn look_of(look: &TextStyle, rtl: bool, fill: Option<Color>) -> String {
    let mut out = String::from("<w:rPr>");
    if let Some(family) = look.families.first() {
        let family = safe(family);
        let _ = write!(
            out,
            r#"<w:rFonts w:ascii="{family}" w:hAnsi="{family}" w:eastAsia="{family}" w:cs="{family}"/>"#
        );
    }
    if look.bold {
        out.push_str("<w:b/><w:bCs/>");
    }
    if look.italic {
        out.push_str("<w:i/><w:iCs/>");
    }
    if look.strike {
        out.push_str("<w:strike/>");
    }
    // Text that stands above or below its line is Word's own raised or lowered text, which Word
    // sets smaller itself: its size is said as it was before it was made two thirds as large.
    let raised = look.rise != Au::ZERO;
    let size = halves(if raised { Au(look.size.0.saturating_mul(3).div_euclid(2)) } else { look.size });
    // Word kerns text from the size `w:kern` says, here from one point; LibreOffice kerns where it is said at all.
    let kern = if look.kern { r#"<w:kern w:val="2"/>"# } else { "" };
    let _ = write!(
        out,
        r#"<w:color w:val="{}"/>{kern}<w:sz w:val="{size}"/><w:szCs w:val="{size}"/>"#,
        hex(look.color)
    );
    if look.underline {
        out.push_str(r#"<w:u w:val="single"/>"#);
    }
    if let Some(fill) = fill {
        let _ = write!(out, r#"<w:shd w:val="clear" w:color="auto" w:fill="{}"/>"#, hex(fill));
    }
    if raised {
        let way = if look.rise.0 > 0 { "superscript" } else { "subscript" };
        let _ = write!(out, r#"<w:vertAlign w:val="{way}"/>"#);
    }
    if rtl {
        out.push_str("<w:rtl/>");
    }
    out.push_str("</w:rPr>");
    out
}

/// The notes of a document as the part that holds a Word file's comments.
/// The lines along a block's edges and the colour behind it, as Word says them.
fn borders(out: &mut String, block: &ed_inline::BlockStyle, rtl: bool) {
    // A line across the block is a border above it; a line down it one at the side its lines
    // start at.
    if block.ruled.is_some() || block.barred.is_some() || block.edges.is_some() {
        out.push_str("<w:pBdr>");
        // Lines along its edges, in Word's order: above, at the left, below, at the right.
        if let Some((color, which)) = block.edges {
            use ed_inline::{EDGE_BOTTOM, EDGE_END, EDGE_START, EDGE_TOP};
            let (left, right) = if rtl { (EDGE_END, EDGE_START) } else { (EDGE_START, EDGE_END) };
            for (edge, side) in [(EDGE_TOP, "top"), (left, "left"), (EDGE_BOTTOM, "bottom"), (right, "right")]
            {
                if which & edge != 0 {
                    let _ = write!(
                        out,
                        r#"<w:{side} w:val="single" w:sz="6" w:space="1" w:color="{}"/>"#,
                        hex(color)
                    );
                }
            }
        }
        if let Some(color) = block.ruled {
            let _ = write!(out, r#"<w:top w:val="single" w:sz="6" w:space="1" w:color="{}"/>"#, hex(color));
        }
        if let Some((color, _)) = block.barred {
            let side = if rtl { "right" } else { "left" };
            let _ =
                write!(out, r#"<w:{side} w:val="single" w:sz="12" w:space="8" w:color="{}"/>"#, hex(color));
        }
        out.push_str("</w:pBdr>");
    }
    if let Some(fill) = block.fill {
        let _ = write!(out, r#"<w:shd w:val="clear" w:color="auto" w:fill="{}"/>"#, hex(fill));
    }
}

/// The stops a block's tabs go to: Word's left and right are the start and the end of a line.
fn tabs(out: &mut String, tabs: &ed_inline::Tabs) {
    if tabs.stops().next().is_none() {
        return;
    }
    out.push_str("<w:tabs>");
    for stop in tabs.stops() {
        let kind = match stop.kind {
            ed_inline::TabKind::Start => "left",
            ed_inline::TabKind::Center => "center",
            ed_inline::TabKind::End => "right",
        };
        let leader = if stop.dots { r#" w:leader="dot""# } else { "" };
        let _ = write!(out, r#"<w:tab w:val="{kind}"{leader} w:pos="{}"/>"#, twips(stop.at).max(1));
    }
    out.push_str("</w:tabs>");
}

pub(crate) fn notes(notes: &[ed_inline::Note]) -> String {
    let mut out = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#
    ));
    for (number, note) in notes.iter().enumerate() {
        let _ = write!(out, r#"<w:comment w:id="{number}" w:author="{}">"#, safe(&note.who));
        // Each line of a note is a paragraph of the comment.
        for line in note.text.split('\n') {
            let _ = write!(out, r#"<w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, safe(line));
        }
        out.push_str("</w:comment>");
    }
    out.push_str("</w:comments>");
    out
}

/// One run: text in one look. A line's end inside it is a break, not a new paragraph. Text that a
/// suggestion would take out is written as text Word shows struck out.
fn run(out: &mut String, look: &str, text: &str, taken_out: bool) {
    let tag = if taken_out { "w:delText" } else { "w:t" };
    let flush = |out: &mut String, held: &mut String| {
        if !held.is_empty() {
            let _ = write!(out, r#"<{tag} xml:space="preserve">{}</{tag}>"#, safe(held));
            held.clear();
        }
    };
    out.push_str("<w:r>");
    out.push_str(look);
    let mut held = String::new();
    for c in text.chars() {
        match c {
            '\n' | '\u{2028}' => {
                flush(out, &mut held);
                out.push_str("<w:br/>");
            }
            '\t' => {
                flush(out, &mut held);
                out.push_str("<w:tab/>");
            }
            c => held.push(c),
        }
    }
    flush(out, &mut held);
    out.push_str("</w:r>");
}

/// A number Word counts itself: the page's, or how many pages there are.
fn counted_by_word(out: &mut String, look: &str, what: &str) {
    let _ = write!(
        out,
        r#"<w:r>{look}<w:fldChar w:fldCharType="begin"/></w:r><w:r>{look}<w:instrText xml:space="preserve"> {what} </w:instrText></w:r><w:r>{look}<w:fldChar w:fldCharType="separate"/></w:r><w:r>{look}<w:t>1</w:t></w:r><w:r>{look}<w:fldChar w:fldCharType="end"/></w:r>"#
    );
}

/// One part of the file that holds text.
pub(crate) struct Part {
    pub(crate) xml: String,
    /// The pictures it shows: the name it knows each by, and the file.
    pub(crate) links: Vec<(String, String)>,
    /// The addresses its text leads to: the name it knows each by, and the address.
    pub(crate) leads: Vec<(String, String)>,
    /// It stands at an end of every page: `{page}` and `{pages}` in its text are numbers Word counts.
    numbers: bool,
    /// The text being written is one a suggestion would take out.
    taken_out: bool,
    /// Page-relative objects encountered while emitting the outermost table.
    margin: Option<String>,
}

impl Part {
    pub(crate) fn new(numbers: bool) -> Self {
        Self {
            xml: String::new(),
            links: Vec::new(),
            leads: Vec::new(),
            numbers,
            taken_out: false,
            margin: None,
        }
    }

    /// The name this part knows a picture's file by.
    fn link(&mut self, file: &str) -> String {
        if let Some((id, _)) = self.links.iter().find(|(_, known)| known == file) {
            return id.clone();
        }
        let id = format!("rIdPicture{}", self.links.len().saturating_add(1));
        self.links.push((id.clone(), file.to_owned()));
        id
    }

    /// The name this part knows an address by that its text leads to.
    fn lead(&mut self, address: &str) -> String {
        if let Some((id, _)) = self.leads.iter().find(|(_, known)| known == address) {
            return id.clone();
        }
        let id = format!("rIdLink{}", self.leads.len().saturating_add(1));
        self.leads.push((id.clone(), address.to_owned()));
        id
    }

    /// Text in one look, cut where its direction turns and where Word counts a number. `ways` says
    /// which way each of its characters runs.
    fn written(&mut self, text: &str, ways: &[bool], look: &TextStyle, fill: Option<Color>) {
        let chars: Vec<char> = text.chars().collect();
        let way = |at: usize| ways.get(at).copied().unwrap_or(false);
        let counted = |at: usize| chars.get(at..).and_then(token).filter(|_| self.numbers);
        let mut at = 0_usize;
        while at < chars.len() {
            if let Some((taken, what)) = counted(at) {
                counted_by_word(&mut self.xml, &look_of(look, way(at), fill), what);
                at = at.saturating_add(taken);
                continue;
            }
            let same = (at..chars.len()).take_while(|next| way(*next) == way(at) && counted(*next).is_none());
            let end = at.saturating_add(same.count());
            let piece: String = chars.iter().skip(at).take(end.saturating_sub(at)).collect();
            run(&mut self.xml, &look_of(look, way(at), fill), &piece, self.taken_out);
            at = end;
        }
    }

    /// A text that stands by itself — a label, what a field says — in a block that runs one way.
    fn alone(&mut self, text: &str, block_rtl: bool, look: &TextStyle, fill: Option<Color>) {
        let ways = resolved(&said(text, self.numbers), block_rtl);
        self.written(text, &ways, look, fill);
    }
}

/// The whole file while it is written: what all its parts share.
pub(crate) struct Book<'a> {
    /// A table can inherit a right-to-left section or outer table.
    explicit_table_direction: bool,
    sources: &'a Sources<'a>,
    /// The pictures' files, each under its name in the file.
    pub(crate) media: Vec<(String, Vec<u8>)>,
    /// The file of each picture asked for so far, by its address; `None` for one there is no file of.
    known: BTreeMap<String, Option<Picture>>,
    webp_left: usize,
    /// How many shapes were drawn: each has a number of its own.
    shapes: u32,
    /// How many changes were marked: each has a number of its own.
    changes: u32,
    /// The lists written so far: what each counts with, and where it starts counting if not at one —
    /// a depth and the number. A list in Word's sense: its items count on from one another.
    pub(crate) lists: Vec<(Counted, Option<(u8, u64)>)>,
    /// The number the next item of the list being written has at each depth, if it counts on.
    next: [u64; 9],
}

/// How Word names what a list counts with.
fn format_of(counted: Counted) -> &'static str {
    match counted {
        Counted::Dots => "bullet",
        Counted::Numbers | Counted::Levels => "decimal",
        Counted::Letters => "lowerLetter",
        Counted::Roman => "lowerRoman",
        Counted::Abjad => "arabicAbjad",
        Counted::Indic => "hindiNumbers",
    }
}

/// The part that says how lists count: one shape for each kind that is used, of nine depths, and
/// each list as that shape, started where it starts.
pub(crate) fn numbering(lists: &[(Counted, Option<(u8, u64)>)]) -> String {
    let mut kinds: Vec<Counted> = Vec::new();
    for (counted, _) in lists {
        if !kinds.contains(counted) {
            kinds.push(*counted);
        }
    }
    let mut out = String::new();
    for (shape, counted) in kinds.iter().enumerate() {
        let _ = write!(
            out,
            r#"<w:abstractNum w:abstractNumId="{shape}"><w:multiLevelType w:val="hybridMultilevel"/>"#
        );
        let format = format_of(*counted);
        for depth in 0..9_u8 {
            // A dot at every other depth, a dash between; a number with a point after it.
            let text = match (counted, depth % 2) {
                (Counted::Dots, 0) => "•".to_owned(),
                (Counted::Dots, _) => "–".to_owned(),
                (Counted::Levels, _) if depth > 0 => {
                    (1..=depth.saturating_add(1)).map(|at| format!("%{at}")).collect::<Vec<_>>().join(".")
                }
                _ => format!("%{}.", depth.saturating_add(1)),
            };
            let _ = write!(
                out,
                r#"<w:lvl w:ilvl="{depth}"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/></w:lvl>"#
            );
        }
        out.push_str("</w:abstractNum>");
    }
    for (at, (counted, start)) in lists.iter().enumerate() {
        let shape = kinds.iter().position(|kind| kind == counted).unwrap_or(0);
        let _ =
            write!(out, r#"<w:num w:numId="{}"><w:abstractNumId w:val="{shape}"/>"#, at.saturating_add(1));
        if let Some((depth, number)) = start {
            let _ = write!(
                out,
                r#"<w:lvlOverride w:ilvl="{depth}"><w:startOverride w:val="{number}"/></w:lvlOverride>"#
            );
        }
        out.push_str("</w:num>");
    }
    out
}

#[derive(Clone)]
struct Picture {
    name: String,
    size: Option<imagesize::ImageSize>,
}

impl Picture {
    // Negative source cropping extends the image with transparent space. Use the
    // original pixel ratio, keeping the Word drawing box and its anchor intact.
    fn inset(&self, width: Au, height: Au) -> String {
        let Some(size) = self.size else { return String::new() };
        let across = i128::from(width.0).saturating_mul(i128::try_from(size.height).unwrap_or(0));
        let down = i128::from(height.0).saturating_mul(i128::try_from(size.width).unwrap_or(0));
        let shorter = across.min(down);
        if shorter <= 0 || across == down {
            return String::new();
        }
        // DrawingML uses thousandths of a percent per side. Round to nearest.
        let extra = across.max(down).saturating_sub(shorter);
        let pad = extra
            .saturating_mul(50_000)
            .saturating_add(shorter.div_euclid(2))
            .div_euclid(shorter)
            .min(i128::from(i32::MAX));
        if pad == 0 {
            String::new()
        } else if across > down {
            format!(r#"<a:srcRect l="-{pad}" r="-{pad}"/>"#)
        } else {
            format!(r#"<a:srcRect t="-{pad}" b="-{pad}"/>"#)
        }
    }
}

/// Word cannot reliably display WebP. Keep the first frame, including its alpha channel.
/// Charge the uncompressed size before decoding a frame, even if it turns out to be invalid.
fn webp_as_png(bytes: &[u8], left: &mut usize) -> Option<Vec<u8>> {
    const LIMIT: usize = 64 * 1024 * 1024;
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    decoder.set_memory_limit(LIMIT);
    let size = decoder.output_buffer_size().filter(|size| *size <= LIMIT)?;
    *left = left.checked_sub(size)?;
    let mut pixels = vec![0; size];
    decoder.read_image(&mut pixels).ok()?;
    let (width, height) = decoder.dimensions();
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width, height);
    encoder.set_color(if decoder.has_alpha() { png::ColorType::Rgba } else { png::ColorType::Rgb });
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels).ok()?;
    writer.finish().ok()?;
    Some(png)
}

/// What kind of picture a file is, by how it starts, as the ending of its name.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG") {
        Some("png")
    } else if bytes.starts_with(b"\xFF\xD8") {
        Some("jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else {
        None
    }
}

/// What a holder holds as the editor sets it: its first block at its top, its last at its bottom.
fn held(pieces: &[Piece]) -> Vec<Piece> {
    let mut held = pieces.to_vec();
    if let Some(Piece::Text(first)) = held.first_mut() {
        first.block.rules.space_before = Au::ZERO;
    }
    if let Some(Piece::Text(last)) = held.last_mut() {
        last.block.rules.space_after = Au::ZERO;
    }
    held
}

fn leading(out: &mut String, passage: &Passage, in_table: bool) {
    match passage.block.leading {
        Leading::Font => {}
        Leading::Percent(percent) => {
            let line = i64::from(percent).saturating_mul(12).div_euclid(5).clamp(24, 31680);
            let _ = write!(out, r#" w:line="{line}" w:lineRule="auto""#);
        }
        Leading::Exact(height) => {
            let _ = write!(out, r#" w:line="{}" w:lineRule="exact""#, twips(height).clamp(20, 31680));
        }
        // Word can add a font's own leading to an at-least line. Preserve
        // the paragraph spacing when it holds 1.5 times every run size.
        // Raised text, large runs and inline pictures still need room to grow.
        Leading::OfSize(thousandths) => {
            // A table can specify one base size for an empty cell and
            // another for all its text. Native lines use the latter.
            let mut size = passage.look.size;
            if in_table
                && let Some(first) = passage.text.first()
                && passage.text.iter().all(|s| s.look.object.is_none() && s.look.size == first.look.size)
            {
                size = first.look.size;
            }
            let size = i64::from(size.0);
            let height = size.saturating_mul(i64::from(thousandths)).div_euclid(1000);
            let height = Au(i32::try_from(height).unwrap_or(i32::MAX));
            let fits = thousandths >= 1500
                && passage.text.iter().all(|stretch| {
                    let look = &stretch.look;
                    // An anchor paints outside the line. Its size and text
                    // style do not contribute to the line's height.
                    if let Some(object) = &look.object {
                        if object.float.is_some() {
                            return true;
                        }
                        match &object.shown {
                            Shown::Boxed { flows: true, .. } => {}
                            Shown::Boxed { .. } if object.height <= height => {}
                            _ => return false,
                        }
                    }
                    look.rise == Au::ZERO
                        && i64::from(look.size.0).saturating_mul(3) <= i64::from(height.0).saturating_mul(2)
                });
            let rule = if fits { "exact" } else { "atLeast" };
            let _ = write!(out, r#" w:line="{}" w:lineRule="{rule}""#, twips(height).clamp(20, 31680));
        }
    }
}

/// A field's box taller than a line of its text gives its line its height: Word is told its size.
fn taller_than_its_line(object: &Object, text: &TextStyle) -> bool {
    object.height.times(2) > text.size.times(3)
}

/// The room between the sides of a field's box and its text.
const BOX_PAD: Au = Au(4 * 64);
/// A paragraph that takes next to no room: what Word asks for after a table.
const SLIVER: &str = r#"<w:p><w:pPr><w:spacing w:line="20" w:lineRule="exact"/></w:pPr></w:p>"#;
const SHAPE: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
const PICTURE: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";

impl<'a> Book<'a> {
    pub(crate) fn new(sources: &'a Sources<'a>, explicit_table_direction: bool) -> Self {
        Self {
            explicit_table_direction,
            sources,
            media: Vec::new(),
            known: BTreeMap::new(),
            webp_left: 128 * 1024 * 1024,
            shapes: 0,
            changes: 0,
            lists: Vec::new(),
            next: [1; 9],
        }
    }

    /// The list of Word's an item belongs to, by its number among the file's lists: the one being
    /// written if the item counts on from it, a new one otherwise. Nothing for an item written
    /// with its label.
    fn listed(&mut self, item: Listed) -> Option<usize> {
        // Numbers closed by a bracket are written out as they read: Word's own lists here
        // close theirs by a point.
        if item.bracket {
            return None;
        }
        let depth = usize::from(item.depth.min(8));
        let dots = item.counted == Counted::Dots;
        let expected = self.next.get(depth).copied().unwrap_or(1);
        let goes_on = self.lists.last().is_some_and(|(counted, _)| *counted == item.counted)
            && (dots || item.number == expected);
        // A levelled number below the top is Word's only where Word has counted every level above it.
        let above = self.next.get(..depth).unwrap_or(&[]);
        if item.counted == Counted::Levels && depth > 0 && !(goes_on && above.iter().all(|next| *next > 1)) {
            return None;
        }
        if !goes_on {
            let start = (!dots && item.number != 1).then_some((item.depth.min(8), item.number));
            self.lists.push((item.counted, start));
            self.next = [1; 9];
        }
        // The next at this depth is one more; an item ends the counting of the depths under it.
        for (at, next) in self.next.iter_mut().enumerate() {
            match at.cmp(&depth) {
                core::cmp::Ordering::Equal => *next = item.number.saturating_add(1),
                core::cmp::Ordering::Greater => *next = 1,
                core::cmp::Ordering::Less => {}
            }
        }
        Some(self.lists.len())
    }

    /// A colour to lay behind text, unless it is one left out or cannot be seen.
    fn fill(&self, color: Option<Color>) -> Option<Color> {
        let [.., alpha] = color?.0.to_be_bytes();
        color.filter(|color| alpha != 0 && !self.sources.plain.contains(color))
    }

    /// The file of a picture inside the Word file, fetched the first time it is asked for.
    fn file(&mut self, src: &str) -> Option<Picture> {
        if let Some(known) = self.known.get(src) {
            return known.clone();
        }
        let found = (self.sources.image)(src).and_then(|bytes| {
            let bytes = if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
                webp_as_png(&bytes, &mut self.webp_left)?
            } else {
                bytes
            };
            let name = format!("media/image{}.{}", self.media.len().saturating_add(1), kind(&bytes)?);
            let size = imagesize::blob_size(&bytes).ok();
            self.media.push((name.clone(), bytes));
            Some(Picture { name, size })
        });
        self.known.insert(src.to_owned(), found.clone());
        found
    }

    pub(crate) fn pieces(&mut self, part: &mut Part, pieces: &[Piece]) {
        self.spaced_pieces(part, pieces, Au::ZERO);
    }

    fn spaced_pieces(&mut self, part: &mut Part, pieces: &[Piece], mut gap: Au) {
        let mut after = pieces.iter().skip(1);
        for piece in pieces {
            let next = after.next();
            match piece {
                Piece::Text(passage) => {
                    // Word has paragraph spacing but no equivalent property for a table.
                    let below = match next {
                        Some(Piece::Grid(grid)) if !grid.rows.is_empty() && !grid.columns.is_empty() => {
                            grid.space_before
                        }
                        _ => Au::ZERO,
                    };
                    self.passage(part, passage, gap, below);
                    gap = Au::ZERO;
                }
                // A table left with no rows or no columns is nothing: Word reads no such table.
                Piece::Grid(grid) if grid.rows.is_empty() || grid.columns.is_empty() => {}
                Piece::Grid(grid) => {
                    let outer = part.margin.is_none();
                    if outer {
                        part.margin = Some(String::new());
                    }
                    let start = part.xml.len();
                    let outer_direction = self.explicit_table_direction;
                    self.explicit_table_direction |= grid.rtl;
                    self.grid(part, grid);
                    self.explicit_table_direction = outer_direction;
                    if outer && let Some(objects) = part.margin.take().filter(|s| !s.is_empty()) {
                        // Writer clips page anchors to a cell even with layoutInCell disabled.
                        // Keep a minimal host paragraph attached to the first row. Nested
                        // tables contribute to the same host outside the outermost table.
                        let host = format!(
                            r#"<w:p><w:pPr><w:keepNext/><w:spacing w:before="0" w:after="0" w:line="1" w:lineRule="exact"/></w:pPr>{objects}</w:p>"#
                        );
                        part.xml.insert_str(start, &host);
                    }
                    gap = grid.space_after;
                    // Two tables with nothing between would be read as one, and no part ends in one.
                    if let Some(Piece::Grid(next)) = next {
                        let line = twips(gap.plus(next.space_before)).clamp(20, 31680);
                        let _ = write!(
                            part.xml,
                            r#"<w:p><w:pPr><w:spacing w:line="{line}" w:lineRule="exact"/></w:pPr></w:p>"#
                        );
                    } else if next.is_none() {
                        part.xml.push_str(SLIVER);
                    }
                }
            }
        }
    }

    fn passage(&mut self, part: &mut Part, passage: &Passage, above: Au, below: Au) {
        let block = &passage.block;
        // An item of a list is one of Word's own, which counts it; a title's number stays written.
        let listed = passage.list.filter(|_| passage.title.is_none()).and_then(|item| {
            let list = self.listed(item)?;
            Some((item.depth.min(8), list))
        });
        let out = &mut part.xml;
        out.push_str("<w:p><w:pPr>");
        // A title is one of Word's own titles of its level: its outline and its navigation list it.
        if let Some(level) = passage.title.filter(|level| (1..=9).contains(level)) {
            let _ = write!(out, r#"<w:pStyle w:val="Heading{level}"/>"#);
        }
        if block.rules.keep.with_next {
            out.push_str("<w:keepNext/>");
        }
        if block.rules.keep.together {
            out.push_str("<w:keepLines/>");
        }
        if block.rules.keep.break_before {
            out.push_str("<w:pageBreakBefore/>");
        }
        if let Some((depth, list)) = listed {
            let _ = write!(out, r#"<w:numPr><w:ilvl w:val="{depth}"/><w:numId w:val="{list}"/></w:numPr>"#);
        }
        borders(out, block, passage.rtl);
        tabs(out, &block.tabs);
        // Where the first line starts, and where the others do: as the editor sets them, always with some room left.
        let lead = |asked: Au| asked.min(passage.room.minus(ed_inline::KEPT));
        let first = twips(lead(block.indent_start.plus(block.first_line)));
        let (rest, rest_lead) = (
            twips(lead(block.indent_start.plus(block.hanging))),
            lead(block.indent_start.plus(block.hanging)),
        );
        // A label stands in the room before the first line, as much of it as a label takes, and the
        // text of that line starts after it at a tab's stop.
        let labelled = passage.label.is_some() || listed.is_some();
        let lead = if labelled { first.saturating_sub(first.clamp(0, 720)) } else { first };
        let (left, shift) = (rest, lead.saturating_sub(rest));
        if labelled && first != rest {
            let _ = write!(out, r#"<w:tabs><w:tab w:val="left" w:pos="{}"/></w:tabs>"#, first.max(0));
        }
        if passage.rtl {
            out.push_str("<w:bidi/>");
        }
        // A block that starts a page stands at its top, as the editor sets it; Word 2010's rules keep its room.
        let before =
            if block.rules.keep.break_before { Au::ZERO } else { block.rules.space_before.plus(above) };
        let _ = write!(
            out,
            r#"<w:spacing w:before="{}" w:after="{}""#,
            twips(before).max(0),
            twips(block.rules.space_after.plus(below)).max(0)
        );
        leading(out, passage, part.margin.is_some());
        out.push_str("/>");
        let most = passage.room.minus(rest_lead);
        let _ = write!(
            out,
            r#"<w:ind w:left="{left}" w:right="{}""#,
            twips(block.indent_end.min(most.minus(ed_inline::KEPT)))
        );
        match shift {
            0 => {}
            shift if shift > 0 => {
                let _ = write!(out, r#" w:firstLine="{shift}""#);
            }
            shift => {
                let _ = write!(out, r#" w:hanging="{}""#, shift.saturating_neg());
            }
        }
        out.push_str("/>");
        // Word counts left and right from where a paragraph's lines start: left is the start.
        let align = match block.align {
            Align::Start => "left",
            Align::Center => "center",
            Align::End => "right",
            Align::Justify => "both",
        };
        let _ =
            write!(out, r#"<w:jc w:val="{align}"/>{}</w:pPr>"#, look_of(&passage.look, passage.rtl, None));
        self.words(part, passage, listed.is_none());
        part.xml.push_str("</w:p>");
    }

    /// What a block of text holds: its label, then its stretches with the notes' marks between them.
    fn words(&mut self, part: &mut Part, passage: &Passage, labelled: bool) {
        if let Some(label) = passage.label.as_ref().filter(|_| labelled) {
            part.alone(label, passage.rtl, &passage.look, None);
            part.xml.push_str("<w:r><w:tab/></w:r>");
        }
        // Which way each character runs is read over the whole block, then the block is cut by look:
        // a space between two words of one direction runs as they do, whatever the look of each.
        let mut ways = Vec::new();
        for stretch in &passage.text {
            if let Some(object) = &stretch.look.object {
                // A field in its line counts as the first letter of what it says; a picture as a sign.
                let way = match &object.shown {
                    Shown::Boxed { text, .. } if object.float.is_none() => {
                        text.chars().find_map(strong).map_or(Way::Other, Way::Letter)
                    }
                    _ => Way::Other,
                };
                ways.extend(stretch.text.chars().map(|_| way));
            } else {
                ways.extend(said(&stretch.text, part.numbers));
            }
        }
        let ways = resolved(&ways, passage.rtl);
        // Where a note's stretch starts and ends is marked between the runs; the note itself is
        // named where its stretch ends.
        let noted = self.sources.review && !part.numbers;
        let mark = |part: &mut Part, before: usize| {
            for mark in passage.marks.iter().filter(|mark| noted && mark.before == before) {
                let number = mark.note;
                if mark.end {
                    let _ = write!(
                        part.xml,
                        r#"<w:commentRangeEnd w:id="{number}"/><w:r><w:commentReference w:id="{number}"/></w:r>"#
                    );
                } else {
                    let _ = write!(part.xml, r#"<w:commentRangeStart w:id="{number}"/>"#);
                }
            }
        };
        let mut at = 0_usize;
        for (number, stretch) in passage.text.iter().enumerate() {
            mark(part, number);
            let count = stretch.text.chars().count();
            let own = ways.get(at..at.saturating_add(count)).unwrap_or(&[]);
            self.stretch(part, stretch, own, passage);
            at = at.saturating_add(count);
        }
        mark(part, passage.text.len());
    }

    fn stretch(&mut self, part: &mut Part, stretch: &Stretch, ways: &[bool], passage: &Passage) {
        if let Some(foot) = stretch.foot {
            let _ = write!(
                part.xml,
                r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="{}"/></w:r>"#,
                foot.saturating_add(2)
            );
            return;
        }
        let look = &stretch.look;
        let Some(object) = &look.object else {
            let fill = self.fill(look.highlight);
            // Text that leads somewhere is a link Word follows.
            let link = stretch.link.as_deref().map(|address| part.lead(address));
            if let Some(id) = &link {
                let _ = write!(part.xml, r#"<w:hyperlink r:id="{id}" w:history="1">"#);
            }
            // What an open suggestion wrote, or would take out, is a change Word tracks: its
            // reader accepts or rejects it there.
            let change = stretch.change.as_ref().filter(|_| self.sources.review && !part.numbers);
            let tag = change.map(|(change, _)| if *change == Change::Written { "w:ins" } else { "w:del" });
            if let (Some(tag), Some((_, who))) = (tag, change) {
                self.changes = self.changes.saturating_add(1);
                let _ = write!(part.xml, r#"<{tag} w:id="{}" w:author="{}">"#, self.changes, safe(who));
            }
            part.taken_out = tag == Some("w:del");
            part.written(&stretch.text, ways, look, fill);
            part.taken_out = false;
            if let Some(tag) = tag {
                let _ = write!(part.xml, "</{tag}>");
            }
            if link.is_some() {
                part.xml.push_str("</w:hyperlink>");
            }
            return;
        };
        // What an object says runs, where it says nothing of its own, as the text around it does.
        for at in 0..stretch.text.chars().count() {
            let around = ways.get(at).copied().unwrap_or(passage.rtl);
            let start = part.xml.len();
            self.object(part, object, look, around, passage);
            if object.page_relative
                && object.float.is_some()
                && let Some(margin) = &mut part.margin
            {
                margin.push_str(&part.xml.split_off(start));
            }
        }
    }

    /// The opening of a shape: in its line, or over the page at a place counted from its paragraph.
    fn shape(&mut self, object: &Object, width: Au, height: Au, passage: &Passage) -> (String, &'static str) {
        self.shapes = self.shapes.saturating_add(1);
        let number = self.shapes;
        let size = format!(
            r#"<wp:extent cx="{}" cy="{}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>"#,
            emu(width),
            emu(height)
        );
        // Words for whoever cannot see the picture, where it has them.
        let said =
            object.said.as_ref().map_or_else(String::new, |said| format!(r#" descr="{}""#, safe(said)));
        let named =
            format!(r#"<wp:docPr id="{number}" name="Shape {number}"{said}/><wp:cNvGraphicFramePr/>"#);
        let Some((across, down)) = object.float else {
            let open = format!(r#"<wp:inline distT="0" distB="0" distL="0" distR="0">{size}{named}"#);
            return (open, "</wp:inline>");
        };
        // Text goes round it where it asks for that, and under it otherwise.
        let wrapped = match (object.wrap, object.clear) {
            (true, true) => "<wp:wrapTopAndBottom/>",
            (true, false) => r#"<wp:wrapSquare wrapText="bothSides"/>"#,
            _ => "<wp:wrapNone/>",
        };
        // Counted from the left of the column, whichever side the block's lines start at.
        let from_left = if passage.rtl && !object.page_relative {
            passage.room.minus(across).minus(width)
        } else {
            across
        };
        // Paragraph positioning in Word starts above the paragraph spacing.
        // The editor counts from the text frame, below that spacing.
        let (horizontal, vertical, y) = if object.page_relative {
            ("page", "page", down)
        } else {
            ("column", "paragraph", down.plus(passage.block.rules.space_before))
        };
        let open = format!(
            r#"<wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{number}" behindDoc="{}" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="{horizontal}"><wp:posOffset>{}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="{vertical}"><wp:posOffset>{}</wp:posOffset></wp:positionV>{size}{wrapped}{named}"#,
            u8::from(object.behind),
            emu(from_left),
            emu(y)
        );
        (open, "</wp:anchor>")
    }

    fn object(
        &mut self,
        part: &mut Part,
        object: &Object,
        look: &TextStyle,
        around: bool,
        passage: &Passage,
    ) {
        let least = Au::points(1);
        let block = &passage.block;
        let lines = passage
            .room
            .minus(block.indent_start)
            .minus(block.indent_end)
            .minus(block.first_line.max(block.hanging));
        let room = if object.float.is_some() { Au::MAX } else { lines.max(least) };
        let (asked, tall) = (object.width.max(least), object.height.max(least));
        match &object.shown {
            Shown::Picture(src) => {
                // A picture keeps its shape in the room it has.
                let width = asked.min(room);
                let scaled =
                    i64::from(tall.0).saturating_mul(i64::from(width.0)).div_euclid(i64::from(asked.0));
                let height = Au(i32::try_from(scaled).unwrap_or(i32::MAX)).max(least);
                // One there is no file of keeps its room, as on the pages.
                let Some(file) = self.file(src) else {
                    let (open, close) = self.shape(object, width, height, passage);
                    let (cx, cy) = (emu(width), emu(height));
                    let _ = write!(
                        part.xml,
                        r#"<w:r><w:drawing>{open}<a:graphic><a:graphicData uri="{SHAPE}"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic>{close}</w:drawing></w:r>"#
                    );
                    return;
                };
                let id = part.link(&file.name);
                let inset = file.inset(width, height);
                let (open, close) = self.shape(object, width, height, passage);
                let (cx, cy, number) = (emu(width), emu(height), self.shapes);
                let _ = write!(
                    part.xml,
                    r#"<w:r><w:drawing>{open}<a:graphic><a:graphicData uri="{PICTURE}"><pic:pic><pic:nvPicPr><pic:cNvPr id="{number}" name="Picture {number}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{id}"/>{inset}<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>{close}</w:drawing></w:r>"#
                );
            }
            // A box to tick is the sign for one: Word's fonts have it.
            Shown::Tick(ticked) => {
                let inner = TextStyle { object: None, ..look.clone() };
                part.alone(if *ticked { "\u{2611}" } else { "\u{2610}" }, around, &inner, None);
            }
            // A sign for something written elsewhere is its text, small above the line as its look says.
            Shown::Mark(text) => {
                let inner = TextStyle { object: None, ..look.clone() };
                part.alone(text, around, &inner, None);
            }
            Shown::Boxed { text, fill, flows, .. } => {
                let inner = TextStyle { object: None, highlight: None, ..look.clone() };
                let fill = self.fill(Some(*fill));
                if object.float.is_none() && (*flows || !taller_than_its_line(object, &inner)) {
                    // A field in its line is its text on its colour; an empty one is room to write in.
                    if text.is_empty() {
                        let third = i64::from(inner.size.0).div_euclid(3).max(1);
                        let blanks = i64::from(asked.min(room).0).div_euclid(third).clamp(3, 60);
                        let blank = "\u{A0}".repeat(usize::try_from(blanks).unwrap_or(3));
                        part.alone(&blank, around, &inner, fill);
                    } else {
                        // An RTL run describes the letters inside the value, but
                        // does not stop a reader grouping it with an adjacent
                        // RTL label. Match the page's first-strong isolate when
                        // the field carries text against the paragraph direction.
                        let cleaned = flows.then(|| ed_inline::flowing_chars(text).collect::<String>());
                        let value = cleaned.as_deref().unwrap_or(text);
                        let isolate =
                            *flows && value.chars().filter_map(strong).any(|rtl| rtl != passage.rtl);
                        // Keep the marks in separate unshaded runs so the words
                        // themselves can still be selected and edited as before.
                        if isolate {
                            part.alone("\u{2068}", around, &inner, None);
                        }
                        if fill.is_some() {
                            part.alone(&format!("\u{A0}{value}\u{A0}"), around, &inner, fill);
                        } else {
                            part.alone(value, around, &inner, None);
                        }
                        if isolate {
                            part.alone("\u{2069}", around, &inner, None);
                        }
                    }
                    return;
                }
                // The page centres a value inside its box. The drawing's anchor
                // controls vertical placement. Its paragraph centres it across.
                let (open, close) = self.shape(object, asked, tall, passage);
                let (cx, cy, pad) = (emu(asked), emu(tall), emu(BOX_PAD));
                let colour = fill.map_or_else(
                    || String::from("<a:noFill/>"),
                    |fill| format!(r#"<a:solidFill><a:srgbClr val="{}"/></a:solidFill>"#, hex(fill)),
                );
                let _ = write!(
                    part.xml,
                    r#"<w:r><w:drawing>{open}<a:graphic><a:graphicData uri="{SHAPE}"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{colour}<a:ln><a:noFill/></a:ln></wps:spPr><wps:txbx><w:txbxContent><w:p><w:pPr>{}<w:jc w:val="center"/></w:pPr>"#,
                    if passage.rtl { "<w:bidi/>" } else { "" }
                );
                part.alone(text, passage.rtl, &inner, None);
                let _ = write!(
                    part.xml,
                    r#"</w:p></w:txbxContent></wps:txbx><wps:bodyPr rot="0" vert="horz" wrap="square" lIns="{pad}" tIns="0" rIns="{pad}" bIns="0" anchor="ctr" anchorCtr="0"><a:noAutofit/></wps:bodyPr></wps:wsp></a:graphicData></a:graphic>{close}</w:drawing></w:r>"#
                );
            }
        }
    }

    fn cell(
        &mut self,
        part: &mut Part,
        grid: &Grid,
        col: usize,
        cols: usize,
        cell: Option<&GridCell>,
        inset: Option<Au>,
    ) {
        let wide: i64 = grid.columns.iter().skip(col).take(cols).map(|width| twips(*width)).sum();
        let _ = write!(part.xml, r#"<w:tc><w:tcPr><w:tcW w:w="{wide}" w:type="dxa"/>"#);
        if cols > 1 {
            let _ = write!(part.xml, r#"<w:gridSpan w:val="{cols}"/>"#);
        }
        // A place a cell from a row above lies over goes on with that cell and holds nothing.
        let Some(cell) = cell else {
            part.xml.push_str("<w:vMerge/></w:tcPr><w:p/></w:tc>");
            return;
        };
        if cell.rows > 1 {
            part.xml.push_str(r#"<w:vMerge w:val="restart"/>"#);
        }
        if let Some(fill) = self.fill(cell.fill) {
            let _ = write!(part.xml, r#"<w:shd w:val="clear" w:color="auto" w:fill="{}"/>"#, hex(fill));
        }
        // Some readers add cell margins outside an explicit row minimum.
        // For a simple row, keep its insets on the paragraph inside instead.
        // When a cell spans rows or contains several paragraphs, only
        // its top inset belongs to the first paragraph.
        let simple = cell.rows == 1 && cell.pieces.len() == 1;
        let inset = inset.filter(|_| cell.cols == 1 && matches!(cell.pieces.first(), Some(Piece::Text(_))));
        if let Some(pad) = inset {
            let bottom = if simple { 0 } else { twips(pad) };
            let _ = write!(
                part.xml,
                r#"<w:tcMar><w:top w:w="0" w:type="dxa"/><w:bottom w:w="{bottom}" w:type="dxa"/></w:tcMar>"#
            );
        }
        match cell.stand {
            Stand::Top => {}
            Stand::Middle => part.xml.push_str(r#"<w:vAlign w:val="center"/>"#),
            Stand::Bottom => part.xml.push_str(r#"<w:vAlign w:val="bottom"/>"#),
        }
        part.xml.push_str("</w:tcPr>");
        let pieces = held(&cell.pieces);
        if let (Some(pad), [Piece::Text(passage)]) = (inset, pieces.as_slice())
            && simple
        {
            self.passage(part, passage, pad, pad);
        } else {
            self.spaced_pieces(part, &pieces, inset.unwrap_or(Au::ZERO));
        }
        // A cell holds a paragraph at least.
        if cell.pieces.is_empty() {
            part.xml.push_str("<w:p/>");
        }
        part.xml.push_str("</w:tc>");
    }

    fn grid(&mut self, part: &mut Part, grid: &Grid) {
        let whole: i64 = grid.columns.iter().map(|width| twips(*width)).sum();
        part.xml.push_str("<w:tbl><w:tblPr>");
        if grid.rtl {
            part.xml.push_str("<w:bidiVisual/>");
        } else if self.explicit_table_direction {
            part.xml.push_str(r#"<w:bidiVisual w:val="0"/>"#);
        }
        let _ = write!(part.xml, r#"<w:tblW w:w="{whole}" w:type="dxa"/>"#);
        let line = format!(
            r#"w:val="single" w:sz="6" w:space="0" w:color="{}""#,
            hex(grid.line.unwrap_or(grid.default_line))
        );
        match grid.lines {
            GridLines::All => {
                let _ = write!(
                    part.xml,
                    "<w:tblBorders><w:top {line}/><w:left {line}/><w:bottom {line}/><w:right {line}/><w:insideH {line}/><w:insideV {line}/></w:tblBorders>"
                );
            }
            GridLines::Between => {
                let _ = write!(part.xml, "<w:tblBorders><w:insideV {line}/></w:tblBorders>");
            }
            GridLines::None => {}
        }
        let (side, down) = (twips(grid.pad).max(0), twips(grid.pad_down.minus(grid.rule_inset)).max(0));
        let _ = write!(
            part.xml,
            r#"<w:tblLayout w:type="fixed"/><w:tblCellMar><w:top w:w="{down}" w:type="dxa"/><w:left w:w="{side}" w:type="dxa"/><w:bottom w:w="{down}" w:type="dxa"/><w:right w:w="{side}" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid>"#
        );
        for width in &grid.columns {
            let _ = write!(part.xml, r#"<w:gridCol w:w="{}"/>"#, twips(*width));
        }
        part.xml.push_str("</w:tblGrid>");
        // The cells from rows above that still lie over this one: column, columns, rows to go.
        let mut over: Vec<(usize, usize, usize)> = Vec::new();
        for (number, row) in grid.rows.iter().enumerate() {
            part.xml.push_str("<w:tr>");
            // A row at the table's head is one Word shows again on every page.
            let again = if number < grid.header { "<w:tblHeader/>" } else { "" };
            // A row that stays on one page is one Word does not break either.
            let mut about = String::from(if grid.whole { "<w:cantSplit/>" } else { "" });
            if let Some(height) = row.height {
                let _ = write!(about, r#"<w:trHeight w:val="{}" w:hRule="atLeast"/>"#, twips(height).max(0));
            }
            about.push_str(again);
            if !about.is_empty() {
                let _ = write!(part.xml, "<w:trPr>{about}</w:trPr>");
            }
            let inset = (row.height.is_some() && down > 0).then(|| grid.pad_down.minus(grid.rule_inset));
            let mut places: Vec<(usize, usize, Option<&GridCell>)> =
                over.iter().map(|(col, cols, _)| (*col, *cols, None)).collect();
            places.extend(row.cells.iter().map(|cell| (cell.col, cell.cols.max(1), Some(cell))));
            places.sort_by_key(|(col, ..)| *col);
            // Every column of a row is some cell's: a place no cell stands at is an empty one, and
            // a cell that would lie over one already written, or past the last column, is cut to fit.
            let mut next = 0_usize;
            for (col, cols, cell) in places {
                if col < next || col >= grid.columns.len() {
                    continue;
                }
                for hole in next..col {
                    self.cell(part, grid, hole, 1, Some(&GridCell::EMPTY), None);
                }
                let cols = cols.min(grid.columns.len().saturating_sub(col));
                self.cell(part, grid, col, cols, cell, inset);
                next = col.saturating_add(cols);
            }
            for hole in next..grid.columns.len() {
                self.cell(part, grid, hole, 1, Some(&GridCell::EMPTY), None);
            }
            for (.., left) in &mut over {
                *left = left.saturating_sub(1);
            }
            over.retain(|(.., left)| *left > 0);
            let tall = row.cells.iter().filter(|cell| cell.rows > 1);
            over.extend(tall.map(|cell| (cell.col, cell.cols.max(1), cell.rows.saturating_sub(1))));
            part.xml.push_str("</w:tr>");
        }
        part.xml.push_str("</w:tbl>");
    }
}
