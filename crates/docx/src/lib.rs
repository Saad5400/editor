//! A document as a Word file (`.docx`): its prose written in the words Word reads — paragraphs, runs
//! of text in a look, tables, pictures, what stands at the head and the foot of pages. Word sets its
//! own lines and pages, in the fonts it has: the file says what the document says, not where each
//! letter stands.

mod part;
mod zip;

use core::fmt::Write;

use ed_display::Color;
use ed_inline::{End, Prose};

use crate::part::{Book, Part, twips};

/// Where the bytes of pictures come from, and what is left out.
pub struct Sources<'a> {
    /// A picture's file by the address the document names it with. PNG, JPEG and GIF are written;
    /// any other kind is left out, for Word reads no other.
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
fn styles(family: Option<&str>) -> String {
    let mut out = format!(
        r#"{XML}<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr>"#
    );
    if let Some(family) = family {
        let family = part::safe(family);
        let _ = write!(
            out,
            r#"<w:rFonts w:ascii="{family}" w:hAnsi="{family}" w:eastAsia="{family}" w:cs="{family}"/>"#
        );
    }
    out.push_str(concat!(
        r#"<w:sz w:val="24"/><w:szCs w:val="24"/><w:lang w:val="en-US" w:bidi="ar-SA"/></w:rPr></w:rPrDefault>"#,
        r#"<w:pPrDefault><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>"#,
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

/// Word reads the file as one of its own day, not as an old one it must stay close to.
const SETTINGS: &str = concat!(
    r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:compat><w:compatSetting w:name="compatibilityMode" "#,
    r#"w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#,
);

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

/// What stands at one end of every page, as a part of its own.
fn end(book: &mut Book<'_>, end: &End, tag: &str) -> Part {
    let mut part = Part::new(true);
    let _ = write!(part.xml, "{XML}<w:{tag} {SPACES}>");
    book.pieces(&mut part, &end.pieces);
    // A part holds a paragraph at least.
    if end.pieces.is_empty() {
        part.xml.push_str("<w:p/>");
    }
    let _ = write!(part.xml, "</w:{tag}>");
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

/// Which parts stand at the ends of a section's pages — there is a head, a foot, a head and a foot
/// of the first page's own — written into the section's settings. Where one end is left off the
/// first page, or has other words there, that page is a title's page with ends of its own: its own
/// words, none for an end that is left off, the same again for an end that says nothing of it.
/// Whether the first page is such a page.
fn references(out: &mut String, prose: &Prose, [head, foot, first_head, first_foot]: [bool; 4]) -> bool {
    let skips = |end: &Option<End>| end.as_ref().is_some_and(|end| end.skip_first);
    let title_page = skips(&prose.head) || skips(&prose.foot) || first_head || first_foot;
    if head {
        out.push_str(r#"<w:headerReference w:type="default" r:id="rIdHead"/>"#);
        if first_head {
            out.push_str(r#"<w:headerReference w:type="first" r:id="rIdHeadFirst"/>"#);
        } else if title_page && !skips(&prose.head) {
            out.push_str(r#"<w:headerReference w:type="first" r:id="rIdHead"/>"#);
        }
    }
    if foot {
        out.push_str(r#"<w:footerReference w:type="default" r:id="rIdFoot"/>"#);
        if first_foot {
            out.push_str(r#"<w:footerReference w:type="first" r:id="rIdFootFirst"/>"#);
        } else if title_page && !skips(&prose.foot) {
            out.push_str(r#"<w:footerReference w:type="first" r:id="rIdFoot"/>"#);
        }
    }
    title_page
}

/// Text set in columns is set so in Word: as many, as far apart, each as wide as the others.
fn columns(xml: &mut String, (count, gap): (usize, ed_base::Au)) {
    if count > 1 {
        let _ = write!(xml, r#"<w:cols w:num="{count}" w:space="{}" w:equalWidth="1"/>"#, twips(gap).max(0));
    }
}

/// The document as a Word file.
pub fn export(prose: &Prose, sources: &Sources<'_>) -> Vec<u8> {
    let mut book = Book::new(sources);
    let mut body = Part::new(false);
    let _ = write!(body.xml, "{XML}<w:document {SPACES}><w:body>");
    book.pieces(&mut body, &prose.body);
    let head = prose.head.as_ref().map(|head| end(&mut book, head, "hdr"));
    let foot = prose.foot.as_ref().map(|foot| end(&mut book, foot, "ftr"));
    // Other words for the first page, where an end has them: a part of their own.
    let mut own = |found: &Option<End>, tag: &str| {
        let pieces = found.as_ref()?.first.clone()?;
        Some(end(&mut book, &End { edge: ed_base::Au::ZERO, skip_first: false, pieces, first: None }, tag))
    };
    let (first_head, first_foot) = (own(&prose.head, "hdr"), own(&prose.foot, "ftr"));
    let sheet = prose.sheet;
    body.xml.push_str("<w:sectPr>");
    let has = [head.is_some(), foot.is_some(), first_head.is_some(), first_foot.is_some()];
    let title_page = references(&mut body.xml, prose, has);
    let (left, right) = if sheet.rtl { (sheet.end, sheet.start) } else { (sheet.start, sheet.end) };
    let edge = |end: Option<&End>, margin| twips(end.map_or(margin, |end| end.edge).min(margin));
    let _ = write!(
        body.xml,
        r#"<w:pgSz w:w="{}" w:h="{}"/><w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="{}" w:footer="{}" w:gutter="0"/>"#,
        twips(sheet.width),
        twips(sheet.height),
        twips(sheet.top),
        twips(right),
        twips(sheet.bottom),
        twips(left),
        edge(prose.head.as_ref(), sheet.top),
        edge(prose.foot.as_ref(), sheet.bottom),
    );
    columns(&mut body.xml, prose.columns);
    if title_page {
        body.xml.push_str("<w:titlePg/>");
    }
    if sheet.rtl {
        body.xml.push_str("<w:bidi/>");
    }
    body.xml.push_str("</w:sectPr></w:body></w:document>");

    let mut kinds = format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="gif" ContentType="image/gif"/><Override PartName="/word/document.xml" ContentType="{KINDS}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{KINDS}.styles+xml"/><Override PartName="/word/settings.xml" ContentType="{KINDS}.settings+xml"/>"#
    );
    let mut more = vec![("rIdStyles", "styles", "styles.xml"), ("rIdSettings", "settings", "settings.xml")];
    // The notes, in a part of their own: each under the number its stretch is marked with.
    let noted = sources.review && !prose.notes.is_empty();
    if noted {
        let _ =
            write!(kinds, r#"<Override PartName="/word/comments.xml" ContentType="{KINDS}.comments+xml"/>"#);
        more.push(("rIdComments", "comments", "comments.xml"));
    }
    let text = |text: String| text.into_bytes();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for (part, id, kind, name) in [
        (&head, "rIdHead", "header", "header1.xml"),
        (&foot, "rIdFoot", "footer", "footer1.xml"),
        (&first_head, "rIdHeadFirst", "header", "header2.xml"),
        (&first_foot, "rIdFootFirst", "footer", "footer2.xml"),
    ] {
        let Some(part) = part else { continue };
        let _ = write!(kinds, r#"<Override PartName="/word/{name}" ContentType="{KINDS}.{kind}+xml"/>"#);
        more.push((id, kind, name));
        files.push((format!("word/{name}"), text(part.xml.clone())));
        if !part.links.is_empty() || !part.leads.is_empty() {
            files.push((format!("word/_rels/{name}.rels"), text(links(part, &[]))));
        }
    }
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
        ("word/styles.xml".to_owned(), text(styles(sources.family))),
        ("word/settings.xml".to_owned(), text(format!("{XML}{SETTINGS}"))),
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
