//! A document as a Word file (`.docx`): its prose written in the words Word reads — paragraphs, runs
//! of text in a look, tables, pictures, what stands at the head and the foot of pages. Word sets its
//! own lines and pages, in the fonts it has: the file says what the document says, not where each
//! letter stands.

mod part;
mod zip;

use core::fmt::Write;

use ed_display::Color;
use ed_inline::{Piece, Prose, ProseSection};

use crate::part::{Book, Part, twips};

/// Where the bytes of pictures come from, and what is left out.
pub struct Sources<'a> {
    /// A picture's file by the address the document names it with. PNG, JPEG and GIF pass through.
    /// WebP is converted to PNG within a bounded pixel budget (ADR 0070).
    pub image: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// Colours not laid behind text: those that only mark the fields to fill.
    pub plain: &'a [Color],
    /// The font family of text that names none.
    pub family: Option<&'a str>,
    /// Write what is under review as Word shows it: what open suggestions wrote and would take out
    /// as tracked changes, and the notes as comments. Without it the text is written as it reads
    /// now, and no notes.
    pub review: bool,
    /// What the document is called and who wrote it, as Word shows them among a file's properties.
    pub title: Option<&'a str>,
    pub author: Option<&'a str>,
}

impl core::fmt::Debug for Sources<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Sources")
    }
}

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const SPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" "#,
    r#"xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#,
);
const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const KINDS: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";

/// What a document starts from where it says nothing: its font if one is given, twelve points, lines
/// as tall as their font, no room between paragraphs.
fn styles(family: Option<&str>, complex: Option<&str>, loose_ends: bool) -> String {
    let mut out = format!(
        r#"{XML}<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr>"#
    );
    if let Some(family) = family {
        let complex = part::safe(complex.unwrap_or(family));
        let family = part::safe(family);
        let _ = write!(
            out,
            r#"<w:rFonts w:ascii="{family}" w:hAnsi="{family}" w:eastAsia="{family}" w:cs="{complex}"/>"#
        );
    }
    out.push_str(concat!(
        r#"<w:sz w:val="24"/><w:szCs w:val="24"/><w:lang w:val="en-US" w:bidi="ar-SA"/></w:rPr></w:rPrDefault>"#,
        "<w:pPrDefault><w:pPr>",
    ));
    if loose_ends {
        out.push_str(r#"<w:widowControl w:val="0"/>"#);
    }
    out.push_str(concat!(
        r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>"#,
        r#"</w:pPr></w:pPrDefault></w:docDefaults>"#,
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
    ));
    // Word's own titles, one style a level: they say only that they are titles — how each looks is
    // said by the title itself.
    for (deep, level) in (1..=9).enumerate() {
        let _ = write!(
            out,
            r#"<w:style w:type="paragraph" w:styleId="Heading{level}"><w:name w:val="heading {level}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:outlineLvl w:val="{deep}"/></w:pPr></w:style>"#
        );
    }
    out.push_str("</w:styles>");
    out
}

/// Word reads the file by Word 2010's rules, which justify a line by widening its spaces only, as the
/// editor does (ADR 0084); even pages have heads and feet of their own where the document says so.
fn settings(even_pages: bool, footnotes: bool) -> String {
    let even = if even_pages { "<w:evenAndOddHeaders/>" } else { "" };
    let feet = if footnotes {
        r#"<w:footnotePr><w:footnote w:id="0"/><w:footnote w:id="1"/></w:footnotePr>"#
    } else {
        ""
    };
    format!(
        r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{even}{feet}<w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="14"/></w:compat></w:settings>"#
    )
}

/// The links of one part, as the file that lists them.
fn links(part: &Part, more: &[(&str, &str, &str)]) -> String {
    let mut out = format!(
        r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#
    );
    for (id, kind, target) in more {
        let _ = write!(out, r#"<Relationship Id="{id}" Type="{RELS}/{kind}" Target="{target}"/>"#);
    }
    for (id, target) in &part.links {
        let _ = write!(out, r#"<Relationship Id="{id}" Type="{RELS}/image" Target="{target}"/>"#);
    }
    for (id, address) in &part.leads {
        let _ = write!(
            out,
            r#"<Relationship Id="{id}" Type="{RELS}/hyperlink" Target="{}" TargetMode="External"/>"#,
            part::safe(address)
        );
    }
    out.push_str("</Relationships>");
    out
}

/// What stands at one end of pages, as a part of its own.
fn end(book: &mut Book<'_>, pieces: &[Piece], tag: &str) -> Part {
    let mut part = Part::new(true);
    let _ = write!(part.xml, "{XML}<w:{tag} {SPACES}>");
    book.pieces(&mut part, pieces);
    // A part holds a paragraph at least.
    if pieces.is_empty() {
        part.xml.push_str("<w:p/>");
    }
    let _ = write!(part.xml, "</w:{tag}>");
    part
}

/// What is set at the foot of pages, as Word's own footnotes: the line over them, then each note's
/// words under the number Word counts.
fn footnotes(book: &mut Book<'_>, prose: &Prose) -> Part {
    const COUNTED: &str = r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> </w:t></w:r>"#;
    let mut part = Part::new(false);
    let _ = write!(
        part.xml,
        r#"{XML}<w:footnotes {SPACES}><w:footnote w:type="separator" w:id="0"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:type="continuationSeparator" w:id="1"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>"#
    );
    for (number, words) in prose.footnotes.iter().enumerate() {
        let mut pieces: Vec<Piece> = words.iter().filter_map(|at| prose.body.get(*at).cloned()).collect();
        if let Some(Piece::Text(first)) = pieces.first_mut() {
            first.label = None;
        }
        let _ = write!(part.xml, r#"<w:footnote w:id="{}">"#, number.saturating_add(2));
        let start = part.xml.len();
        book.pieces(&mut part, &pieces);
        match part.xml.get(start..).and_then(|xml| xml.find("</w:pPr>")) {
            Some(at) => part.xml.insert_str(start.saturating_add(at).saturating_add(8), COUNTED),
            None => {
                let _ = write!(part.xml, "<w:p>{COUNTED}</w:p>");
            }
        }
        part.xml.push_str("</w:footnote>");
    }
    part.xml.push_str("</w:footnotes>");
    part
}

/// What the file is called and who wrote it, as the part every reader of such files looks in;
/// `None` where neither is said.
fn about(sources: &Sources<'_>) -> Option<String> {
    let said = |said: Option<&str>| said.map(str::trim).filter(|said| !said.is_empty()).map(part::safe);
    let (title, author) = (said(sources.title), said(sources.author));
    (title.is_some() || author.is_some()).then(|| {
        let mut about = format!(
            r#"{XML}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">"#
        );
        if let Some(title) = &title {
            let _ = write!(about, "<dc:title>{title}</dc:title>");
        }
        if let Some(author) = &author {
            let _ = write!(about, "<dc:creator>{author}</dc:creator>");
        }
        about.push_str("</cp:coreProperties>");
        about
    })
}

/// The file's first part of names: where its text is, and — where the file says what it is called
/// or who wrote it — where that is said; the kind of that part is added to the kinds of parts.
fn root(about: bool, kinds: &mut String) -> String {
    let mut root = format!(
        r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{RELS}/officeDocument" Target="word/document.xml"/>"#
    );
    if about {
        kinds.push_str(
            r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#,
        );
        root.push_str(
            r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>"#,
        );
    }
    root.push_str("</Relationships>");
    root
}

/// Text set in columns is set so in Word: as many, as far apart, each as wide as the others.
fn columns(xml: &mut String, (count, gap): (usize, ed_base::Au)) {
    if count > 1 {
        let _ = write!(xml, r#"<w:cols w:num="{count}" w:space="{}" w:equalWidth="1"/>"#, twips(gap).max(0));
    }
}

/// The sections of prose: those it says, or its one section on its sheet.
fn sections_of(prose: &Prose) -> Vec<ProseSection> {
    if prose.sections.is_empty() {
        vec![ProseSection {
            at: 0,
            sheet: prose.sheet,
            first_number: None,
            numbers: None,
            head: None,
            foot: None,
        }]
    } else {
        prose.sections.clone()
    }
}

/// What a section's page numbers are written in, as Word names it.
fn number_format(digits: ed_inline::Digits) -> &'static str {
    match digits {
        ed_inline::Digits::Roman => "lowerRoman",
        ed_inline::Digits::RomanUpper => "upperRoman",
        ed_inline::Digits::Latin | ed_inline::Digits::Arabic => "decimal",
    }
}

/// A section's own properties: the parts at its ends, its sheet, its numbers and its columns.
fn section_xml(prose: &Prose, section: &ProseSection, ends: &SectionEnds) -> String {
    let mut xml = String::from("<w:sectPr>");
    xml.push_str(&ends.references);
    let sheet = section.sheet;
    let (left, right) = if sheet.rtl { (sheet.end, sheet.start) } else { (sheet.start, sheet.end) };
    let edge = |edge: Option<ed_base::Au>, margin| twips(edge.map_or(margin, |edge| edge.min(margin)));
    let orient = if sheet.width > sheet.height { r#" w:orient="landscape""# } else { "" };
    let _ = write!(
        xml,
        r#"<w:pgSz w:w="{}" w:h="{}"{orient}/><w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="{}" w:footer="{}" w:gutter="0"/>"#,
        twips(sheet.width),
        twips(sheet.height),
        twips(sheet.top),
        twips(right),
        twips(sheet.bottom),
        twips(left),
        edge(ends.edges[0], sheet.top),
        edge(ends.edges[1], sheet.bottom),
    );
    let format = section.numbers.as_ref().map(|numbers| number_format(numbers.digits));
    if format.is_some() || section.first_number.is_some() {
        xml.push_str("<w:pgNumType");
        if let Some(format) = format {
            let _ = write!(xml, r#" w:fmt="{format}""#);
        }
        if let Some(start) = section.first_number {
            let _ = write!(xml, r#" w:start="{start}""#);
        }
        xml.push_str("/>");
    }
    columns(&mut xml, prose.columns);
    if ends.title_page {
        xml.push_str("<w:titlePg/>");
    }
    if sheet.rtl {
        xml.push_str("<w:bidi/>");
    }
    xml.push_str("</w:sectPr>");
    xml
}

/// A part made for the file besides the document: its relation, kind, name and what it holds.
type Extra = (String, &'static str, String, Part);

/// The pages of a section a part stands on, as Word names them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Every,
    First,
    Even,
}

/// What a part at an end of pages holds: the words of a section's own (by its index; the
/// document's own is the first) of a kind, or none; and, where a section shows its numbers at
/// that end, a line with them (by that section's index).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Holds {
    head: bool,
    words: Option<(Kind, usize)>,
    numbers: Option<usize>,
}

impl Holds {
    /// The relation the part is named by and the name of its file.
    fn named(self) -> (String, String) {
        let (end, kind) = if self.head { ("Head", "header") } else { ("Foot", "footer") };
        let said = match (self.words, self.numbers) {
            (Some((Kind::Every, 0)), None) => return (format!("rId{end}"), format!("{kind}1.xml")),
            (Some((Kind::First, 0)), None) => return (format!("rId{end}First"), format!("{kind}2.xml")),
            (Some((Kind::Every, _)) | None, Some(at)) => {
                return (format!("rId{end}S{at}"), format!("{kind}{}.xml", at.saturating_add(3)));
            }
            (None, None) => return (format!("rId{end}None"), format!("{kind}9.xml")),
            (Some((Kind::Every, from)), None) => format!("Own{from}"),
            (Some((Kind::First, from)), None) => format!("First{from}"),
            (Some((Kind::Even, from)), None) => format!("Even{from}"),
            (Some((Kind::First, _)), Some(at)) => format!("FirstS{at}"),
            (Some((Kind::Even, _)), Some(at)) => format!("EvenS{at}"),
        };
        (format!("rId{end}{said}"), format!("{kind}-{said}.xml"))
    }
}

/// What a section names at the ends of its pages, written into its settings; how far each end
/// stands from the sheet's edge; whether its first page has ends of its own.
struct SectionEnds {
    references: String,
    edges: [Option<ed_base::Au>; 2],
    title_page: bool,
}

/// What a section shows at one end of its pages, of a kind: its own, or the section's before it;
/// a first page's only its own. With the section whose it is.
fn shown<'a>(
    prose: &'a Prose,
    sections: &'a [ProseSection],
    at: usize,
    head: bool,
    kind: Kind,
) -> Option<(&'a [Piece], usize)> {
    let document = if head { prose.head.as_ref() } else { prose.foot.as_ref() };
    let own = |index: usize| {
        let section = sections.get(index)?;
        let end = if head { section.head.as_ref() } else { section.foot.as_ref() }?;
        match kind {
            Kind::Every => end.every.as_deref(),
            Kind::First => end.first.as_deref(),
            Kind::Even => end.even.as_deref(),
        }
    };
    let from_document = || {
        let end = document?;
        match kind {
            Kind::Every => Some(end.pieces.as_slice()),
            Kind::First => end.first.as_deref(),
            Kind::Even => end.even.as_deref(),
        }
        .map(|pieces| (pieces, 0))
    };
    if kind == Kind::First {
        return if at == 0 { from_document() } else { own(at).map(|pieces| (pieces, at)) };
    }
    (1..=at).rev().find_map(|index| own(index).map(|pieces| (pieces, index))).or_else(from_document)
}

/// Whether a section's first page shows nothing of its own at one end.
fn skips_first(prose: &Prose, section: &ProseSection, at: usize, head: bool) -> bool {
    if at == 0 {
        let end = if head { prose.head.as_ref() } else { prose.foot.as_ref() };
        return end.is_some_and(|end| end.skip_first);
    }
    let end = if head { section.head.as_ref() } else { section.foot.as_ref() };
    end.is_some_and(|end| end.skip_first)
}

/// The parts at the ends of pages each section names, made where it is the first to name one; and
/// the parts made. A section names every part its pages show — its own, or the same again as the
/// section's before it — so that Word, which gives a section that names none the one before it,
/// shows what this editor does; a part with nothing in it where one end shows nothing that another
/// section shows something at.
fn section_ends(
    book: &mut Book<'_>,
    prose: &Prose,
    sections: &[ProseSection],
) -> (Vec<SectionEnds>, Vec<Extra>) {
    let mut named: Vec<Vec<(bool, Kind, Option<Holds>)>> = Vec::new();
    let mut title_pages = Vec::new();
    for (at, section) in sections.iter().enumerate() {
        let title_page = [true, false].into_iter().any(|head| {
            skips_first(prose, section, at, head) || shown(prose, sections, at, head, Kind::First).is_some()
        });
        title_pages.push(title_page);
        let mut parts = Vec::new();
        for head in [true, false] {
            let numbers = section.numbers.as_ref().is_some_and(|numbers| numbers.head == head).then_some(at);
            let kinds = [(Kind::Every, true), (Kind::First, title_page), (Kind::Even, prose.even_pages)];
            for (kind, _) in kinds.into_iter().filter(|(_, used)| *used) {
                let words = match kind {
                    Kind::First if !skips_first(prose, section, at, head) => {
                        shown(prose, sections, at, head, Kind::First)
                            .map(|(_, from)| (Kind::First, from))
                            .or_else(|| {
                                shown(prose, sections, at, head, Kind::Every)
                                    .map(|(_, from)| (Kind::Every, from))
                            })
                    }
                    Kind::First => None,
                    kind => shown(prose, sections, at, head, kind).map(|(_, from)| (kind, from)),
                };
                let holds = (words.is_some() || numbers.is_some()).then_some(Holds { head, words, numbers });
                parts.push((head, kind, holds));
            }
        }
        named.push(parts);
    }
    let [any_head, any_foot] = [true, false]
        .map(|head| named.iter().flatten().any(|(at_head, _, holds)| *at_head == head && holds.is_some()));
    let mut extra: Vec<(Holds, Extra)> = Vec::new();
    let mut all = Vec::new();
    for (at, names) in named.into_iter().enumerate() {
        let mut references = String::new();
        for (head, kind, holds) in names {
            // The document's own first and even pages show nothing where no part is named.
            let holds = match holds {
                Some(holds) => holds,
                None if (if head { any_head } else { any_foot }) && (at > 0 || kind == Kind::Every) => {
                    Holds { head, words: None, numbers: None }
                }
                None => continue,
            };
            if !extra.iter().any(|(made, _)| *made == holds) {
                let mut pieces = holds
                    .words
                    .and_then(|(kind, from)| shown(prose, sections, from, head, kind))
                    .map(|(pieces, _)| pieces.to_vec())
                    .unwrap_or_default();
                let line = holds.numbers.and_then(|index| sections.get(index)?.numbers.as_ref());
                if let Some(numbers) = line {
                    pieces.push(Piece::Text(numbers.line.clone()));
                }
                let (tag, kind_name) = if head { ("hdr", "header") } else { ("ftr", "footer") };
                let part = end(book, &pieces, tag);
                let (id, name) = holds.named();
                extra.push((holds, (id, kind_name, name, part)));
            }
            let (id, _) = holds.named();
            let element = if head { "headerReference" } else { "footerReference" };
            let kind = match kind {
                Kind::Every => "default",
                Kind::First => "first",
                Kind::Even => "even",
            };
            let _ = write!(references, r#"<w:{element} w:type="{kind}" r:id="{id}"/>"#);
        }
        let edges = [true, false].map(|head| {
            let own = (1..=at).rev().find_map(|index| {
                let section = sections.get(index)?;
                let end = if head { section.head.as_ref() } else { section.foot.as_ref() }?;
                end.edge
            });
            let document = if head { prose.head.as_ref() } else { prose.foot.as_ref() };
            own.or_else(|| document.map(|end| end.edge))
        });
        all.push(SectionEnds {
            references,
            edges,
            title_page: title_pages.get(at).copied().unwrap_or(false),
        });
    }
    (all, extra.into_iter().map(|(_, made)| made).collect())
}

/// The document as a Word file. Each section but the last ends with an empty paragraph that holds
/// its properties, as Word keeps them; the last's stand at the end of the body (ADR 0068).
pub fn export(prose: &Prose, sources: &Sources<'_>) -> Vec<u8> {
    export_with_complex_font(prose, sources, None)
}

/// Use the host's complex-script fallback for runs without an explicit font.
pub fn export_with_complex_font(prose: &Prose, sources: &Sources<'_>, complex: Option<&str>) -> Vec<u8> {
    // Headers and footers can be shared across sections with different directions.
    let needs_direction = prose.sheet.rtl || prose.sections.iter().any(|s| s.sheet.rtl);
    let mut book = Book::new(sources, needs_direction);
    let mut body = Part::new(false);
    let _ = write!(body.xml, "{XML}<w:document {SPACES}><w:body>");
    let sections = sections_of(prose);
    let (ends_of, extra) = section_ends(&mut book, prose, &sections);
    // The words of footnotes are written under their numbers, not where they stand.
    let feet: std::collections::BTreeSet<usize> = prose.footnotes.iter().flatten().copied().collect();
    for (index, (section, ends)) in sections.iter().zip(&ends_of).enumerate() {
        let to = sections.get(index.saturating_add(1)).map_or(prose.body.len(), |next| next.at);
        let pieces = prose.body.get(section.at..to).unwrap_or(&[]);
        if feet.is_empty() {
            book.pieces(&mut body, pieces);
        } else {
            let kept = pieces.iter().zip(section.at..).filter(|(_, at)| !feet.contains(at));
            book.pieces(&mut body, &kept.map(|(piece, _)| piece.clone()).collect::<Vec<_>>());
        }
        let xml = section_xml(prose, section, ends);
        if index.saturating_add(1) < sections.len() {
            let _ = write!(body.xml, "<w:p><w:pPr>{xml}</w:pPr></w:p>");
        } else {
            body.xml.push_str(&xml);
        }
    }
    body.xml.push_str("</w:body></w:document>");
    let feet = (!prose.footnotes.is_empty()).then(|| footnotes(&mut book, prose));

    let mut files_extra: Vec<(String, Vec<u8>)> = Vec::new();
    let mut kinds = format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="gif" ContentType="image/gif"/><Override PartName="/word/document.xml" ContentType="{KINDS}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{KINDS}.styles+xml"/><Override PartName="/word/settings.xml" ContentType="{KINDS}.settings+xml"/>"#
    );
    let mut more = vec![("rIdStyles", "styles", "styles.xml"), ("rIdSettings", "settings", "settings.xml")];
    for (id, kind, name, part) in &extra {
        let _ = write!(kinds, r#"<Override PartName="/word/{name}" ContentType="{KINDS}.{kind}+xml"/>"#);
        more.push((id.as_str(), kind, name.as_str()));
        files_extra.push((format!("word/{name}"), part.xml.clone().into_bytes()));
        if !part.links.is_empty() || !part.leads.is_empty() {
            files_extra.push((format!("word/_rels/{name}.rels"), links(part, &[]).into_bytes()));
        }
    }
    if let Some(feet) = &feet {
        let _ = write!(
            kinds,
            r#"<Override PartName="/word/footnotes.xml" ContentType="{KINDS}.footnotes+xml"/>"#
        );
        more.push(("rIdFootnotes", "footnotes", "footnotes.xml"));
        files_extra.push(("word/footnotes.xml".to_owned(), feet.xml.clone().into_bytes()));
        if !feet.links.is_empty() || !feet.leads.is_empty() {
            files_extra.push(("word/_rels/footnotes.xml.rels".to_owned(), links(feet, &[]).into_bytes()));
        }
    }
    // The notes, in a part of their own: each under the number its stretch is marked with.
    let noted = sources.review && !prose.notes.is_empty();
    if noted {
        let _ =
            write!(kinds, r#"<Override PartName="/word/comments.xml" ContentType="{KINDS}.comments+xml"/>"#);
        more.push(("rIdComments", "comments", "comments.xml"));
    }
    let text = |text: String| text.into_bytes();
    let files: Vec<(String, Vec<u8>)> = std::mem::take(&mut files_extra);
    // How the file's lists count, in a part of their own.
    let listed = !book.lists.is_empty();
    if listed {
        let _ = write!(
            kinds,
            r#"<Override PartName="/word/numbering.xml" ContentType="{KINDS}.numbering+xml"/>"#
        );
        more.push(("rIdNumbering", "numbering", "numbering.xml"));
    }
    let about = about(sources);
    let root = root(about.is_some(), &mut kinds);
    kinds.push_str("</Types>");
    let mut all = vec![
        ("[Content_Types].xml".to_owned(), text(kinds)),
        ("_rels/.rels".to_owned(), text(root)),
        ("word/document.xml".to_owned(), text(body.xml.clone())),
        ("word/_rels/document.xml.rels".to_owned(), text(links(&body, &more))),
        ("word/styles.xml".to_owned(), text(styles(sources.family, complex, prose.loose_ends))),
        (
            "word/settings.xml".to_owned(),
            text(format!("{XML}{}", settings(prose.even_pages, feet.is_some()))),
        ),
    ];
    if noted {
        all.push(("word/comments.xml".to_owned(), text(part::notes(&prose.notes))));
    }
    if listed {
        let lists = format!("{XML}<w:numbering {SPACES}>{}</w:numbering>", part::numbering(&book.lists));
        all.push(("word/numbering.xml".to_owned(), text(lists)));
    }
    if let Some(about) = about {
        all.push(("docProps/core.xml".to_owned(), text(about)));
    }
    all.extend(files);
    all.extend(book.media.into_iter().map(|(name, bytes)| (format!("word/{name}"), bytes)));
    zip::pack(&all)
}
