//! The Word file, read back: the zip it is, and what its parts say.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::panic,
    clippy::too_many_lines,
    reason = "tests: each a story told in order, over files small enough to count in"
)]

use std::collections::BTreeMap;
use std::io::Read;
use std::sync::Arc;

use ed_base::Au;
use ed_display::Color;
use ed_docx::{Sources, export};
use ed_inline::{
    Align, BlockStyle, End, Grid, GridCell, GridLines, GridRow, Leading, Object, Passage, Piece, Prose,
    Shown, Stand, Stretch, TextStyle,
};
use ed_layout::{Geometry, Keep, Rules};

fn number(bytes: &[u8], at: usize, len: usize) -> usize {
    bytes[at..at + len].iter().rev().fold(0, |sum, byte| sum * 256 + usize::from(*byte))
}

/// The files of a zip file by name, each checked against the sum the file keeps of it.
fn unpack(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
    let end = zip.len() - 22;
    assert_eq!(&zip[end..end + 4], b"PK\x05\x06", "the file ends with its index's end");
    let (count, mut at) = (number(zip, end + 10, 2), number(zip, end + 16, 4));
    assert_eq!(at + number(zip, end + 12, 4), end, "the index ends where its end says");
    let mut found = Vec::new();
    for _ in 0..count {
        assert_eq!(&zip[at..at + 4], b"PK\x01\x02");
        let (method, sum) = (number(zip, at + 10, 2), number(zip, at + 16, 4));
        let (packed, whole) = (number(zip, at + 20, 4), number(zip, at + 24, 4));
        let (name_len, local) = (number(zip, at + 28, 2), number(zip, at + 42, 4));
        let name = String::from_utf8(zip[at + 46..at + 46 + name_len].to_vec()).unwrap();
        assert_eq!(&zip[local..local + 4], b"PK\x03\x04");
        assert_eq!(&zip[local + 30..local + 30 + name_len], name.as_bytes(), "named the same in both places");
        let data = &zip[local + 30 + name_len..local + 30 + name_len + packed];
        let bytes = match method {
            0 => data.to_vec(),
            8 => {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(data).read_to_end(&mut out).unwrap();
                out
            }
            other => panic!("method {other}"),
        };
        assert_eq!(bytes.len(), whole, "{name}");
        let mut check = flate2::Crc::new();
        check.update(&bytes);
        assert_eq!(usize::try_from(check.sum()).unwrap(), sum, "{name}");
        found.push((name, bytes));
        at += 46 + name_len;
    }
    found
}

fn a4(rtl: bool) -> Geometry {
    let inch = Au::points(72);
    Geometry {
        width: Au::points(595),
        height: Au::points(842),
        top: inch,
        bottom: Au::points(60),
        start: inch,
        end: Au::points(50),
        rtl,
    }
}

fn plain(text: &str) -> Passage {
    Passage {
        block: BlockStyle::default(),
        rtl: false,
        room: Au::points(400),
        look: TextStyle::default(),
        label: None,
        list: None,
        title: None,
        carried: None,
        set: None,
        marks: Vec::new(),
        text: vec![Stretch {
            text: Arc::from(text),
            look: TextStyle::default(),
            link: None,
            change: None,
            foot: None,
        }],
    }
}

fn prose(body: Vec<Piece>) -> Prose {
    Prose {
        sheet: a4(false),
        loose_ends: false,
        body,
        notes: Vec::new(),
        head: None,
        foot: None,
        even_pages: false,
        columns: (1, Au::ZERO),
        sections: Vec::new(),
        footnotes: Vec::new(),
    }
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n and the rest of a picture";

fn picture(src: &str) -> Option<Vec<u8>> {
    match src {
        "/logo.png" => Some(PNG.to_vec()),
        "/photo.jpg" => Some(b"\xFF\xD8\xFF a photograph".to_vec()),
        "/moving.gif" => Some(b"GIF89a moving".to_vec()),
        "/new.webp" => Some(b"RIFF....WEBP".to_vec()),
        _ => None,
    }
}

/// The parts of the file as text, by name.
fn parts_with(prose: &Prose, plain: &[Color], family: Option<&str>) -> BTreeMap<String, String> {
    let file =
        export(prose, &Sources { image: &picture, plain, family, review: true, title: None, author: None });
    unpack(&file)
        .into_iter()
        .map(|(name, bytes)| (name, String::from_utf8_lossy(&bytes).into_owned()))
        .collect()
}

fn parts(prose: &Prose) -> BTreeMap<String, String> {
    parts_with(prose, &[], None)
}

fn body(prose: &Prose) -> String {
    let document = parts(prose).remove("word/document.xml").unwrap();
    let (from, to) = (document.find("<w:body>").unwrap(), document.find("<w:sectPr>").unwrap());
    document[from + 8..to].to_owned()
}

fn only(passage: Passage) -> String {
    body(&prose(vec![Piece::text(passage)]))
}

/// How often one text is in another.
fn times(whole: &str, piece: &str) -> usize {
    whole.matches(piece).count()
}

#[test]
fn a_word_file_says_what_it_is_called_and_who_wrote_it() {
    let prose = prose(vec![Piece::text(plain("Hello."))]);
    let about = |title: Option<&str>, author: Option<&str>| {
        let sources = Sources { image: &picture, plain: &[], family: None, review: true, title, author };
        let named = |(name, bytes): (String, Vec<u8>)| (name, String::from_utf8_lossy(&bytes).into_owned());
        unpack(&export(&prose, &sources)).into_iter().map(named).collect::<BTreeMap<String, String>>()
    };
    // Said, they are in the part readers of such files look in, which the file's first parts name.
    let both = about(Some("Lease & <more>"), Some("شركة"));
    let core = &both["docProps/core.xml"];
    assert!(core.contains("<dc:title>Lease &amp; &lt;more&gt;</dc:title>"), "{core}");
    assert!(core.contains("<dc:creator>شركة</dc:creator>"), "{core}");
    assert!(both["[Content_Types].xml"].contains(r#"PartName="/docProps/core.xml""#));
    assert!(both["_rels/.rels"].contains(r#"Target="docProps/core.xml""#));
    assert!(both["_rels/.rels"].contains(r#"Target="word/document.xml""#));
    // One of the two is written without the other.
    let titled = about(Some("Lease"), None);
    assert!(titled["docProps/core.xml"].contains("<dc:title>Lease</dc:title>"));
    assert!(!titled["docProps/core.xml"].contains("dc:creator"));
    let written = about(None, Some("Ali"));
    assert!(!written["docProps/core.xml"].contains("dc:title"));
    // Neither, or only blanks: no such part, and nothing names one.
    for nothing in [about(None, None), about(Some("  "), Some(""))] {
        assert!(!nothing.contains_key("docProps/core.xml"));
        assert!(!nothing["[Content_Types].xml"].contains("docProps"));
        assert!(!nothing["_rels/.rels"].contains("docProps"));
    }
}

#[test]
fn a_word_file_is_a_zip_file_of_its_parts() {
    let prose = prose(vec![Piece::text(plain("Hello."))]);
    let file = export(
        &prose,
        &Sources { image: &picture, plain: &[], family: None, review: true, title: None, author: None },
    );
    let names: Vec<String> = unpack(&file).into_iter().map(|(name, _)| name).collect();
    assert_eq!(
        names,
        [
            "[Content_Types].xml",
            "_rels/.rels",
            "word/document.xml",
            "word/_rels/document.xml.rels",
            "word/styles.xml",
            "word/settings.xml"
        ]
    );
    // The same document is the same file, byte for byte: nothing of the day it was made is in it.
    assert_eq!(
        export(
            &prose,
            &Sources { image: &picture, plain: &[], family: None, review: true, title: None, author: None }
        ),
        file
    );
    let parts = parts(&prose);
    let kinds = &parts["[Content_Types].xml"];
    for part in ["/word/document.xml", "/word/styles.xml", "/word/settings.xml"] {
        assert!(kinds.contains(&format!(r#"PartName="{part}""#)), "{part}");
    }
    assert!(!kinds.contains("header") && !kinds.contains("footer"), "no ends, none named");
    assert!(parts["_rels/.rels"].contains(r#"Target="word/document.xml""#));
    let links = &parts["word/_rels/document.xml.rels"];
    assert!(links.contains(r#"Target="styles.xml""#) && links.contains(r#"Target="settings.xml""#));
    assert_eq!(times(links, "<Relationship "), 2);
    // Word 2010's rules: from Word 2013 on, Word and LibreOffice shrink the spaces of justified lines.
    let mode = r#"w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="14""#;
    assert!(parts["word/settings.xml"].contains(mode), "{}", parts["word/settings.xml"]);
    // Long text is squeezed: the file is far smaller than what it holds.
    let long = prose_of_many();
    let packed = export(
        &long,
        &Sources { image: &picture, plain: &[], family: None, review: true, title: None, author: None },
    );
    let whole: usize = unpack(&packed).iter().map(|(_, bytes)| bytes.len()).sum();
    assert!(packed.len() * 4 < whole, "{} {whole}", packed.len());
    // A font for text that names none is said once, for the whole document, if one is given.
    assert!(!parts["word/styles.xml"].contains("w:rFonts"));
    let with_font = parts_with(&prose, &[], Some("Amiri & Co"));
    assert!(with_font["word/styles.xml"].contains(r#"w:cs="Amiri &amp; Co""#));
}

fn prose_of_many() -> Prose {
    prose((0..200).map(|_| Piece::text(plain("The same words again and again."))).collect())
}

#[test]
fn the_sheet_is_said_with_its_sides_where_they_are() {
    let document = parts(&prose(vec![]))["word/document.xml"].clone();
    // A4 is 595 by 842 points; Word counts in twentieths of a point.
    assert!(document.contains(r#"<w:pgSz w:w="11900" w:h="16840"/>"#), "{document}");
    assert!(document.contains(r#"w:top="1440" w:right="1000" w:bottom="1200" w:left="1440""#), "{document}");
    assert!(!document.contains("<w:bidi/>"));
    // On a sheet that starts at the right the margin where lines start is the right one.
    let from_right = Prose { sheet: a4(true), ..prose(vec![]) };
    let document = parts(&from_right)["word/document.xml"].clone();
    assert!(document.contains(r#"w:right="1440" w:bottom="1200" w:left="1000""#), "{document}");
    assert!(document.contains("<w:bidi/></w:sectPr>"), "{document}");
}

#[test]
fn a_block_of_text_is_a_paragraph_set_as_it_says() {
    let said = only(plain("Hello."));
    assert!(said.starts_with("<w:p><w:pPr>") && said.ends_with("</w:p>"), "{said}");
    assert!(said.contains(r#"<w:t xml:space="preserve">Hello.</w:t>"#));
    assert!(said.contains(r#"<w:spacing w:before="0" w:after="0"/>"#), "{said}");
    assert!(said.contains(r#"<w:ind w:left="0" w:right="0"/>"#), "{said}");
    assert!(said.contains(r#"<w:jc w:val="left"/>"#));
    for absent in ["keepNext", "keepLines", "pageBreakBefore", "w:bidi", "w:pBdr", "w:line="] {
        assert!(!said.contains(absent), "{absent}");
    }
    let keep = Keep { with_next: true, together: true, break_before: true };
    let rules = Rules { keep, space_before: Au::points(12), space_after: Au::points(6) };
    let block = BlockStyle {
        align: Align::Justify,
        indent_start: Au::points(36),
        indent_end: Au::points(18),
        first_line: Au::points(9),
        leading: Leading::Percent(150),
        rules,
        ruled: Some(Color(0x1122_33FF)),
        ..BlockStyle::default()
    };
    let said = only(Passage { block, rtl: true, ..plain("x") });
    assert!(said.contains("<w:keepNext/><w:keepLines/><w:pageBreakBefore/><w:pBdr>"), "{said}");
    assert!(said.contains(r#"w:color="112233"/></w:pBdr><w:bidi/>"#), "{said}");
    // A block that starts a page stands at its top, as the editor sets it; Word 2010's rules keep the room.
    assert!(
        said.contains(r#"<w:spacing w:before="0" w:after="120" w:line="360" w:lineRule="auto"/>"#),
        "{said}"
    );
    assert!(said.contains(r#"<w:ind w:left="720" w:right="360" w:firstLine="180"/>"#), "{said}");
    assert!(said.contains(r#"<w:jc w:val="both"/>"#));
    // Lines after the first further in is a hanging indent; an exact line height is said in length.
    let block = BlockStyle {
        align: Align::End,
        indent_start: Au::points(10),
        hanging: Au::points(20),
        leading: Leading::Exact(Au::points(14)),
        ..BlockStyle::default()
    };
    let said = only(Passage { block, ..plain("x") });
    assert!(said.contains(r#"<w:ind w:left="600" w:right="0" w:hanging="400"/>"#), "{said}");
    assert!(said.contains(r#"w:line="280" w:lineRule="exact""#), "{said}");
    // However large its indents, a line keeps some room, as the editor keeps it: in a narrow cell they shrink.
    let narrow =
        BlockStyle { indent_start: Au::points(24), indent_end: Au::points(10), ..BlockStyle::default() };
    let cramped = only(Passage { block: narrow, room: Au::points(40), ..plain("x") });
    assert!(cramped.contains(r#"<w:ind w:left="80" w:right="0"/>"#), "{cramped}");
    assert!(said.contains(r#"<w:jc w:val="right"/>"#));
    // The stops its tabs go to, each with what text does there and whether dots lead up to it.
    let stops = [
        ed_inline::Stop { at: Au::points(100), kind: ed_inline::TabKind::Start, dots: false },
        ed_inline::Stop { at: Au::points(200), kind: ed_inline::TabKind::Center, dots: false },
        ed_inline::Stop { at: Au::points(400), kind: ed_inline::TabKind::End, dots: true },
    ];
    let tabbed = BlockStyle { tabs: ed_inline::Tabs::new(&stops).unwrap(), ..BlockStyle::default() };
    let said = only(Passage { block: tabbed, ..plain("a\tb") });
    assert!(
        said.contains(concat!(
            r#"<w:tabs><w:tab w:val="left" w:pos="2000"/><w:tab w:val="center" w:pos="4000"/>"#,
            r#"<w:tab w:val="right" w:leader="dot" w:pos="8000"/></w:tabs><w:spacing"#
        )),
        "{said}"
    );
    assert!(!only(plain("x")).contains("<w:tabs>"));
    // A colour behind the block is its shading; lines along its edges are its borders, the side
    // its lines start at on the left or on the right as the block reads.
    let boxed = BlockStyle {
        fill: Some(Color(0xEEEE_EEFF)),
        edges: Some((Color(0xCC00_00FF), ed_inline::EDGE_TOP | ed_inline::EDGE_START)),
        ..BlockStyle::default()
    };
    let said = only(Passage { block: boxed, ..plain("x") });
    assert!(
        said.contains(concat!(
            r#"<w:pBdr><w:top w:val="single" w:sz="6" w:space="1" w:color="CC0000"/>"#,
            r#"<w:left w:val="single" w:sz="6" w:space="1" w:color="CC0000"/></w:pBdr>"#,
            r#"<w:shd w:val="clear" w:color="auto" w:fill="EEEEEE"/>"#
        )),
        "{said}"
    );
    let said = only(Passage { block: boxed, rtl: true, ..plain("x") });
    assert!(
        said.contains(r#"<w:right w:val="single" w:sz="6" w:space="1" w:color="CC0000"/></w:pBdr>"#),
        "{said}"
    );
    // A line down the block is a border at the side its lines start at.
    let quote = BlockStyle { barred: Some((Color(0xB4B4_B4FF), Au::points(4))), ..BlockStyle::default() };
    let said = only(Passage { block: quote, ..plain("x") });
    assert!(
        said.contains(r#"<w:pBdr><w:left w:val="single" w:sz="12" w:space="8" w:color="B4B4B4"/></w:pBdr>"#),
        "{said}"
    );
    let said = only(Passage { block: quote, rtl: true, ..plain("x") });
    assert!(
        said.contains(r#"<w:pBdr><w:right w:val="single" w:sz="12" w:space="8" w:color="B4B4B4"/></w:pBdr>"#),
        "{said}"
    );
    let middle = BlockStyle { align: Align::Center, ..BlockStyle::default() };
    assert!(only(Passage { block: middle, ..plain("x") }).contains(r#"<w:jc w:val="center"/>"#));
    // A title is one of Word's own titles of its level, said first; its look is still its own.
    let said = only(Passage { title: Some(2), ..plain("Terms") });
    assert!(said.starts_with(r#"<w:p><w:pPr><w:pStyle w:val="Heading2"/><w:spacing"#), "{said}");
    assert!(!only(Passage { title: Some(0), ..plain("x") }).contains("pStyle"));
    assert!(!only(plain("x")).contains("pStyle"));
    let styles = parts(&prose(vec![]))["word/styles.xml"].clone();
    assert_eq!(times(&styles, "<w:style "), 10);
    assert!(styles.contains(r#"w:styleId="Heading2"><w:name w:val="heading 2"/>"#), "{styles}");
    assert!(styles.contains(r#"<w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:outlineLvl w:val="1"/>"#), "{styles}");
    // An empty block is a paragraph in its look: its line is as tall as its text would be.
    let large = TextStyle { size: Au::points(20), ..TextStyle::default() };
    let said = only(Passage { look: large, text: vec![], ..plain("") });
    assert!(said.contains(r#"<w:sz w:val="40"/>"#) && !said.contains("<w:r>"), "{said}");
}

#[test]
fn text_keeps_its_look() {
    let look = TextStyle {
        families: vec![Arc::from("Amiri"), Arc::from("Other")],
        size: Au::points(14),
        bold: true,
        italic: true,
        color: Color(0x00A0_30FF),
        underline: true,
        strike: true,
        highlight: Some(Color(0xFFFF_00FF)),
        rise: Au::ZERO,
        object: None,
        kern: false,
    };
    let said = only(Passage {
        text: vec![Stretch { text: Arc::from("x"), look, link: None, change: None, foot: None }],
        ..plain("")
    });
    let run = &said[said.find("<w:r>").unwrap()..];
    assert!(
        run.starts_with(concat!(
            r#"<w:r><w:rPr><w:rFonts w:ascii="Amiri" w:hAnsi="Amiri" w:eastAsia="Amiri" w:cs="Amiri"/>"#,
            r#"<w:b/><w:bCs/><w:i/><w:iCs/><w:strike/><w:color w:val="00A030"/>"#,
            r#"<w:sz w:val="28"/><w:szCs w:val="28"/><w:u w:val="single"/>"#,
            r#"<w:shd w:val="clear" w:color="auto" w:fill="FFFF00"/></w:rPr>"#
        )),
        "{run}"
    );
    // Text that leads somewhere is a link, to an address the part names once however often it leads
    // there; the address is written with its signs made safe.
    let to = |text: &str, address: &str| Stretch {
        text: Arc::from(text),
        look: TextStyle::default(),
        link: Some(Arc::from(address)),
        change: None,
        foot: None,
    };
    let linked = Passage {
        text: vec![
            to("terms", "https://example.com/?a=1&b=2"),
            to(" عربي", "https://example.com/?a=1&b=2"),
            to("mail", "mailto:a@b.c"),
        ],
        ..plain("")
    };
    let prose = prose(vec![Piece::text(linked)]);
    let said = body(&prose);
    assert_eq!(times(&said, r#"<w:hyperlink r:id="rIdLink1" w:history="1"><w:r>"#), 2, "{said}");
    assert!(said.contains(r#"terms</w:t></w:r></w:hyperlink><w:hyperlink r:id="rIdLink1""#), "{said}");
    assert!(said.contains(r#"<w:hyperlink r:id="rIdLink2" w:history="1">"#), "{said}");
    let links = parts(&prose)["word/_rels/document.xml.rels"].clone();
    assert!(links.contains(r#"<Relationship Id="rIdLink1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/?a=1&amp;b=2" TargetMode="External"/>"#), "{links}");
    assert_eq!(times(&links, "/hyperlink\""), 2);
    // A link at the head of pages is named by that part.
    let head = End {
        edge: Au::points(30),
        skip_first: false,
        first: None,
        pieces: vec![Piece::text(Passage { text: vec![to("x", "https://h.example")], ..plain("") })],
        even: None,
    };
    let parts = parts(&Prose { head: Some(head), ..self::prose(vec![]) });
    assert!(
        parts["word/_rels/header1.xml.rels"].contains(r#"Target="https://h.example" TargetMode="External""#)
    );
    assert!(!parts["word/_rels/document.xml.rels"].contains("hyperlink"));
    // Plain text says only its colour, that it is kerned and its size; a colour that cannot be seen is not laid.
    let unseen = TextStyle { highlight: Some(Color(0xFFFF_0000)), ..TextStyle::default() };
    let said = only(Passage {
        text: vec![Stretch { text: Arc::from("x"), look: unseen, link: None, change: None, foot: None }],
        ..plain("")
    });
    let run = &said[said.find("<w:r>").unwrap()..];
    assert!(
        run.starts_with(
            r#"<w:r><w:rPr><w:color w:val="000000"/><w:kern w:val="2"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr>"#
        ),
        "{run}"
    );
    // Signs the file reads as its own are written out; what no such file may hold is left out; a
    // line's end and a tab are a break and a tab.
    let said = only(plain("a<b & \"c\">\u{1}d\ne\tf"));
    assert!(said.contains(r#">a&lt;b &amp; &quot;c&quot;&gt;d</w:t><w:br/><w:t xml:space="preserve">e</w:t><w:tab/><w:t xml:space="preserve">f</w:t>"#), "{said}");
}

/// The runs of a paragraph: each one's text and whether it runs from the right.
fn runs(said: &str) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    for run in said.split("<w:r>").skip(1) {
        let text: String = run
            .split(r#"<w:t xml:space="preserve">"#)
            .skip(1)
            .map(|rest| rest.split("</w:t>").next().unwrap_or(""))
            .collect();
        let props = run.split("</w:rPr>").next().unwrap_or("");
        found.push((text, props.contains("<w:rtl/>")));
    }
    found
}

#[test]
fn text_above_or_below_its_line_is_words_own_raised_and_lowered_text() {
    // Eight points a third of twelve up: Word is told raised text of twelve points and makes it
    // smaller itself.
    let raised = TextStyle { size: Au::points(8), rise: Au::points(4), ..TextStyle::default() };
    let stretch =
        |look: TextStyle| Stretch { text: Arc::from("2"), look, link: None, change: None, foot: None };
    let said = only(Passage { text: vec![stretch(raised)], ..plain("") });
    assert!(
        said.contains(r#"<w:sz w:val="24"/><w:szCs w:val="24"/><w:vertAlign w:val="superscript"/>"#),
        "{said}"
    );
    let lowered = TextStyle { size: Au::points(8), rise: Au::points(-2), ..TextStyle::default() };
    let said = only(Passage { text: vec![stretch(lowered)], ..plain("") });
    assert!(said.contains(r#"<w:vertAlign w:val="subscript"/>"#), "{said}");
    assert!(!only(plain("x")).contains("vertAlign"));
}

#[test]
fn text_is_cut_where_its_direction_turns() {
    let arabic = Passage { rtl: true, ..plain("عقد (Second Party) بمبلغ 12,500 ريال.") };
    let cut = runs(&only(arabic));
    let said: Vec<(&str, bool)> = cut.iter().map(|(text, rtl)| (text.as_str(), *rtl)).collect();
    // Signs between letters of two directions run as the block does; digits go on with the Arabic.
    assert_eq!(said, [("عقد (", true), ("Second Party", false), (") بمبلغ 12,500 ريال.", true)]);
    // In a block from the left the same signs run from the left, and digits after Arabic still go on
    // with it.
    let latin = plain("Sum: مبلغ 500 only, 30 days (net).");
    let cut = runs(&only(latin));
    let said: Vec<(&str, bool)> = cut.iter().map(|(text, rtl)| (text.as_str(), *rtl)).collect();
    assert_eq!(said, [("Sum: ", false), ("مبلغ 500", true), (" only, 30 days (net).", false)]);
    // The two ends of a block count as the block: a sign between an end and a word of the other
    // direction runs as the block does.
    let cut = runs(&only(Passage { rtl: true, ..plain("(one)") }));
    let said: Vec<(&str, bool)> = cut.iter().map(|(text, rtl)| (text.as_str(), *rtl)).collect();
    assert_eq!(said, [("(", true), ("one", false), (")", true)]);
    // Digits alone run as their block does.
    assert_eq!(runs(&only(Passage { rtl: true, ..plain("2024") })), [("2024".to_owned(), true)]);
    assert_eq!(runs(&only(plain("2024"))), [("2024".to_owned(), false)]);
    // Signs between letters of one direction go with them, whatever the block.
    assert_eq!(runs(&only(Passage { rtl: true, ..plain("one, two") })), [("one, two".to_owned(), false)]);
    assert_eq!(runs(&only(plain("واحد، اثنان"))), [("واحد، اثنان".to_owned(), true)]);
    // Digits go on as the letters before them run, in either kind of block, with the space between.
    let cut = runs(&only(Passage { rtl: true, ..plain("راجع Windows 11 الآن") }));
    let said: Vec<(&str, bool)> = cut.iter().map(|(text, rtl)| (text.as_str(), *rtl)).collect();
    assert_eq!(said, [("راجع ", true), ("Windows 11", false), (" الآن", true)]);
    let cut = runs(&only(Passage { rtl: true, ..plain("الإصدار iPhone 15") }));
    assert_eq!(cut.last().unwrap(), &("iPhone 15".to_owned(), false));
    // The direction is read over the whole block, not stretch by stretch: a space between two
    // Latin words runs from the left though one of them is bold, and the same for Arabic words.
    let bold = TextStyle { bold: true, ..TextStyle::default() };
    let stretch = |text: &str, look: &TextStyle| Stretch {
        text: Arc::from(text),
        look: look.clone(),
        link: None,
        change: None,
        foot: None,
    };
    let (normal, mixed) =
        (TextStyle::default(), |text: Vec<Stretch>, rtl| Passage { text, rtl, ..plain("") });
    let cut = runs(&only(mixed(
        vec![stretch("قال the ", &normal), stretch("quick", &bold), stretch(" fox هنا", &normal)],
        true,
    )));
    let said: Vec<(&str, bool)> = cut.iter().map(|(text, rtl)| (text.as_str(), *rtl)).collect();
    assert_eq!(said, [("قال ", true), ("the ", false), ("quick", false), (" fox", false), (" هنا", true)]);
    let cut = runs(&only(mixed(
        vec![stretch("see عقد ", &normal), stretch("البيع", &bold), stretch(" الجديد here", &normal)],
        false,
    )));
    let said: Vec<(&str, bool)> = cut.iter().map(|(text, rtl)| (text.as_str(), *rtl)).collect();
    assert_eq!(said, [("see ", false), ("عقد ", true), ("البيع", true), (" الجديد", true), (" here", false)]);
    // A field between two Arabic words: the spaces at its sides run as the words do.
    let field = one_line(object(
        Shown::Boxed { text: Arc::from("علي"), fill: Color(0xE4EC_F7FF), flows: false, fits: false },
        None,
    ));
    let cut = runs(&only(mixed(
        vec![stretch("السيد ", &normal), stretch("\u{FFFC}", &field), stretch(" المحترم", &normal)],
        false,
    )));
    assert!(cut.iter().all(|(_, rtl)| *rtl), "{cut:?}");
    // A field counts as the first letter of what it says: an Arabic name after Latin words runs
    // from the right, colour and all, and an empty one runs as the words beside it.
    let cut = runs(&only(mixed(vec![stretch("Name: ", &normal), stretch("\u{FFFC}", &field)], false)));
    assert_eq!(cut, [("Name: ".to_owned(), false), ("\u{A0}علي\u{A0}".to_owned(), true)]);
    let blank = one_line(object(
        Shown::Boxed { text: Arc::from(""), fill: Color(0xFFF1_C2FF), flows: false, fits: false },
        None,
    ));
    let cut = runs(&only(mixed(
        vec![stretch("السيد ", &normal), stretch("\u{FFFC}", &blank), stretch(" المحترم", &normal)],
        false,
    )));
    assert!(cut.iter().all(|(_, rtl)| *rtl) && cut.len() == 3, "{cut:?}");
}

#[test]
fn items_of_lists_are_word_s_own_lists_that_count_on_and_start_again() {
    use ed_inline::{Counted, Listed};
    let item = |counted: Counted, depth: u8, number: u64, label: &str, text: &str| {
        let list = Some(Listed { counted, depth, number, bracket: false });
        Piece::text(Passage { label: Some(Arc::from(label)), list, ..plain(text) })
    };
    let numbers = Counted::Numbers;
    let prose = prose(vec![
        item(numbers, 0, 1, "1.", "a"),
        item(numbers, 0, 2, "2.", "b"),
        item(numbers, 1, 1, "1.", "under b"),
        item(numbers, 0, 3, "3.", "c"),
        item(numbers, 1, 1, "1.", "under c, counted from one again"),
        Piece::text(plain("between")),
        item(numbers, 0, 4, "4.", "d goes on"),
        item(numbers, 0, 1, "1.", "starts again"),
        item(Counted::Dots, 0, 0, "•", "dot"),
        item(Counted::Dots, 1, 0, "–", "dash"),
        item(Counted::Letters, 0, 3, "c.", "from the third letter"),
        item(Counted::Abjad, 1, 2, "ب.", "from the second, a level down"),
        item(Counted::Levels, 1, 2, "1.2", "levels with nothing counted above stay written"),
        item(Counted::Levels, 0, 1, "1.", "levels"),
        item(Counted::Levels, 1, 1, "1.1", "under it"),
        item(Counted::Levels, 1, 2, "1.2", "and on"),
        Piece::text(Passage {
            title: Some(2),
            label: Some(Arc::from("7.")),
            list: Some(Listed { counted: numbers, depth: 0, number: 7, bracket: false }),
            ..plain("a title keeps its number")
        }),
    ]);
    let parts = parts(&prose);
    let document = &parts["word/document.xml"];
    // Which list of the file and which depth each paragraph says, in order; none for the others.
    let said: Vec<Option<(String, String)>> = document
        .split("<w:p>")
        .skip(1)
        .map(|paragraph| {
            let at = paragraph.find("<w:numPr>")?;
            let found = &paragraph[at..paragraph.find("</w:numPr>")?];
            let value = |name: &str| {
                found.split(&format!(r#"<w:{name} w:val=""#)).nth(1)?.split('"').next().map(str::to_owned)
            };
            Some((value("numId")?, value("ilvl")?))
        })
        .collect();
    let of = |list: &str, depth: &str| Some((list.to_owned(), depth.to_owned()));
    assert_eq!(
        said,
        [
            of("1", "0"),
            of("1", "0"),
            of("1", "1"),
            of("1", "0"),
            of("1", "1"),
            None,
            of("1", "0"),
            of("2", "0"),
            of("3", "0"),
            of("3", "1"),
            of("4", "0"),
            of("5", "1"),
            None,
            of("6", "0"),
            of("6", "1"),
            of("6", "1"),
            None,
        ]
    );
    // Word writes their numbers: the labels are not in the text; those it does not count are.
    let texts: Vec<&str> = document
        .split("<w:t xml:space=\"preserve\">")
        .skip(1)
        .map(|run| run.split("</w:t>").next().unwrap())
        .collect();
    assert!(!texts.contains(&"2.") && !texts.contains(&"•") && !texts.contains(&"c."), "{texts:?}");
    assert!(!texts.contains(&"1.1") && !texts.contains(&"1."), "{texts:?}");
    assert_eq!(texts.iter().filter(|text| **text == "1.2").count(), 1, "{texts:?}");
    assert!(texts.contains(&"7."), "{texts:?}");
    // The part that says how they count: a shape for each kind used, each list as its shape, and
    // where one starts if not at one.
    let numbering = &parts["word/numbering.xml"];
    assert_eq!(times(numbering, "<w:abstractNum "), 5, "numbers, dots, letters, abjad, levels");
    assert_eq!(times(numbering, "<w:num "), 6);
    assert!(numbering.contains(
        r#"<w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2.%3"/>"#
    ));
    for (format, shapes) in [("decimal", 2), ("bullet", 1), ("lowerLetter", 1), ("arabicAbjad", 1)] {
        assert_eq!(
            times(numbering, &format!(r#"<w:numFmt w:val="{format}"/>"#)),
            9 * shapes,
            "{format}: nine depths"
        );
    }
    assert!(numbering.contains(
        r#"<w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%3."/>"#
    ));
    assert!(
        numbering.contains(r#"<w:lvlText w:val="•"/>"#) && numbering.contains(r#"<w:lvlText w:val="–"/>"#)
    );
    assert!(numbering.contains(r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#), "{numbering}");
    assert!(numbering.contains(r#"<w:num w:numId="2"><w:abstractNumId w:val="0"/></w:num>"#));
    assert!(numbering.contains(r#"<w:num w:numId="3"><w:abstractNumId w:val="1"/></w:num>"#));
    let third = r#"<w:num w:numId="4"><w:abstractNumId w:val="2"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="3"/></w:lvlOverride></w:num>"#;
    assert!(numbering.contains(third), "{numbering}");
    let second = r#"<w:num w:numId="5"><w:abstractNumId w:val="3"/><w:lvlOverride w:ilvl="1"><w:startOverride w:val="2"/></w:lvlOverride></w:num>"#;
    assert!(numbering.contains(second), "{numbering}");
    assert!(parts["[Content_Types].xml"].contains(r#"PartName="/word/numbering.xml""#));
    assert!(parts["word/_rels/document.xml.rels"].contains(r#"Target="numbering.xml""#));
    // Numbers closed by a bracket are written as they read: no list of Word's, the label in the text.
    let closed = Listed { counted: numbers, depth: 0, number: 1, bracket: true };
    let closed = Piece::text(Passage { label: Some(Arc::from("1)")), list: Some(closed), ..plain("closed") });
    let bracket_parts = self::parts(&self::prose(vec![closed]));
    let written = &bracket_parts["word/document.xml"];
    assert!(!written.contains("<w:numPr>") && written.contains(">1)</w:t>"), "{written}");
    assert!(!bracket_parts.contains_key("word/numbering.xml"));
    // A file without lists has no such part.
    let plain_parts = self::parts(&self::prose(vec![Piece::text(plain("no lists"))]));
    assert!(!plain_parts.contains_key("word/numbering.xml"));
    assert!(!plain_parts["[Content_Types].xml"].contains("numbering"));
}

#[test]
fn notes_at_the_foot_of_pages_are_word_s_own_footnotes() {
    let sign = Stretch { text: Arc::from("1"), foot: Some(0), ..plain("").text[0].clone() };
    let mut noted = plain("The price is fixed");
    noted.text.push(sign);
    let words = Passage { label: Some(Arc::from("1")), ..plain("Paid in riyals.") };
    let prose = Prose {
        footnotes: vec![vec![2]],
        ..prose(vec![Piece::text(noted), Piece::text(plain("after")), Piece::text(words)])
    };
    let parts = parts(&prose);
    let document = &parts["word/document.xml"];
    // Its sign is Word's reference to it; its words are not in the text.
    assert!(document.contains(r#"<w:footnoteReference w:id="2"/>"#), "{document}");
    assert!(!document.contains("Paid in riyals.") && document.contains(">after<"), "{document}");
    // They are under the number Word counts, without the number written as text, after the lines
    // Word draws over its notes.
    let feet = &parts["word/footnotes.xml"];
    assert!(feet.contains(r#"<w:footnote w:type="separator" w:id="0">"#), "{feet}");
    let note = &feet[feet.find(r#"<w:footnote w:id="2">"#).unwrap()..];
    assert!(note.find("<w:footnoteRef/>").unwrap() < note.find("Paid in riyals.").unwrap(), "{note}");
    assert!(!note.contains(">1<"), "{note}");
    assert!(parts["[Content_Types].xml"].contains(r#"PartName="/word/footnotes.xml""#));
    assert!(parts["word/_rels/document.xml.rels"].contains(r#"Target="footnotes.xml""#));
    assert!(parts["word/settings.xml"].contains("<w:footnotePr>"));
    // A document with none has no such part.
    let plain_parts = self::parts(&self::prose(vec![Piece::text(plain("no notes"))]));
    assert!(!plain_parts.contains_key("word/footnotes.xml"));
}

#[test]
fn a_label_stands_before_the_first_line() {
    let block = BlockStyle { indent_start: Au::points(48), ..BlockStyle::default() };
    let bold = TextStyle { bold: true, ..TextStyle::default() };
    let item = Passage { block, look: bold, label: Some(Arc::from("1.2")), ..plain("An item.") };
    let said = only(item);
    // The lines start where the block says; the label hangs before the first, in at most half an inch.
    assert!(said.contains(r#"<w:ind w:left="960" w:right="0" w:hanging="720"/>"#), "{said}");
    let after = &said[said.find("</w:pPr>").unwrap()..];
    assert!(after.contains(r"1.2</w:t></w:r><w:r><w:tab/></w:r><w:r>"), "{after}");
    // The label is in the look the block's text starts from, not that of its first words.
    let label = after.split("</w:r>").next().unwrap();
    assert!(label.contains("<w:b/>"), "{label}");
    // A first line that starts further in than the others: the others start where they say, the
    // label hangs before the first line's text, and that text starts at a stop of its own.
    let deep =
        BlockStyle { indent_start: Au::points(48), first_line: Au::points(20), ..BlockStyle::default() };
    let said = only(Passage { block: deep, label: Some(Arc::from("1.")), ..plain("x") });
    assert!(said.contains(r#"<w:tabs><w:tab w:val="left" w:pos="1360"/></w:tabs>"#), "{said}");
    assert!(said.contains(r#"<w:ind w:left="960" w:right="0" w:hanging="320"/>"#), "{said}");
    assert!(said.find("<w:tabs>").unwrap() < said.find("<w:spacing").unwrap());
    let near = BlockStyle { indent_start: Au::points(24), ..BlockStyle::default() };
    let said = only(Passage { block: near, label: Some(Arc::from("•")), ..plain("x") });
    assert!(said.contains(r#"<w:ind w:left="480" w:right="0" w:hanging="480"/>"#), "{said}");
}

fn cell(col: usize, cols: usize, rows: usize, text: &str) -> GridCell {
    GridCell { col, cols, rows, fill: None, stand: Stand::Top, pieces: vec![Piece::text(plain(text))] }
}

fn grid(rows: Vec<GridRow>) -> Grid {
    Grid {
        columns: vec![Au::points(100), Au::points(150), Au::points(50)],
        asked: Vec::new(),
        rows,
        lines: GridLines::All,
        rtl: false,
        header: 0,
        pad: Au::points(5),
        pad_down: Au::points(3),
        whole: false,
        line: None,
        default_line: Color::BLACK,
        rule_inset: Au::ZERO,
        space_before: Au::ZERO,
        space_after: Au::ZERO,
    }
}

#[test]
fn text_set_in_columns_is_set_so_in_word() {
    let two = Prose { columns: (2, Au::points(18)), ..prose(vec![Piece::text(plain("x"))]) };
    let said = parts(&two)["word/document.xml"].clone();
    assert!(said.contains(r#"<w:cols w:num="2" w:space="360" w:equalWidth="1"/>"#), "{said}");
    let at = |part: &str| said.find(part).unwrap();
    assert!(at("<w:pgMar") < at("<w:cols") && at("<w:cols") < at("</w:sectPr>"));
    assert!(!parts(&prose(vec![Piece::text(plain("x"))]))["word/document.xml"].contains("<w:cols"));
}

#[test]
fn a_table_whose_rows_stay_whole_tells_word_not_to_break_them() {
    let rows = || {
        vec![
            GridRow { height: None, cells: vec![cell(0, 3, 1, "a")] },
            GridRow { height: Some(Au::points(40)), cells: vec![cell(0, 3, 1, "b")] },
        ]
    };
    let said = body(&prose(vec![Piece::Grid(Grid { whole: true, header: 1, ..grid(rows()) })]));
    let found: Vec<&str> = said.split("<w:tr>").skip(1).collect();
    assert!(found[0].starts_with("<w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>"), "{}", found[0]);
    assert!(
        found[1].starts_with(r#"<w:trPr><w:cantSplit/><w:trHeight w:val="800" w:hRule="atLeast"/></w:trPr>"#),
        "{}",
        found[1]
    );
    // Lines that are not black are written in their colour.
    let red = body(&prose(vec![Piece::Grid(Grid { line: Some(Color(0xCC00_00FF)), ..grid(rows()) })]));
    assert!(red.contains(r#"<w:insideV w:val="single" w:sz="6" w:space="0" w:color="CC0000"/>"#), "{red}");
    let plain = body(&prose(vec![Piece::Grid(grid(rows()))]));
    assert!(!plain.contains("cantSplit") && plain.split("<w:tr>").nth(1).unwrap().starts_with("<w:tc>"));
}

#[test]
fn a_table_of_one_cell_is_written_as_a_table() {
    let one = Grid {
        columns: vec![Au::points(100)],
        ..grid(vec![GridRow { height: None, cells: vec![cell(0, 1, 1, "only")] }])
    };
    let said = body(&prose(vec![Piece::Grid(one)]));
    assert!(said.starts_with("<w:tbl>"), "{said}");
    assert_eq!((times(&said, "<w:tr>"), times(&said, "<w:tc>")), (1, 1), "{said}");
    assert!(said.contains(r#"<w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid>"#), "{said}");
    let cell = said.split("<w:tc>").nth(1).unwrap();
    assert!(cell.contains("<w:t>only</w:t>") || cell.contains(">only</w:t>"), "{said}");
    // The editor sets a cell's first block at its top and its last at its bottom, whatever room they ask.
    let spaced = |text: &str, before: i32, after: i32| {
        let rules =
            Rules { space_before: Au::points(before), space_after: Au::points(after), ..Rules::default() };
        Piece::text(Passage { block: BlockStyle { rules, ..BlockStyle::default() }, ..plain(text) })
    };
    for (pieces, expected) in [
        (vec![spaced("one", 12, 6)], vec![(0, 0)]),
        (vec![spaced("one", 12, 6), spaced("two", 4, 8)], vec![(0, 120), (80, 0)]),
    ] {
        let mut lone = crate::cell(0, 1, 1, "");
        lone.pieces = pieces;
        let grid = Grid {
            columns: vec![Au::points(100)],
            ..grid(vec![GridRow { height: None, cells: vec![lone] }])
        };
        let said = body(&prose(vec![Piece::Grid(grid)]));
        let number = |from: &str, name: &str| {
            let at = from.find(name).unwrap() + name.len();
            from[at..at + from[at..].find('"').unwrap()].parse::<i32>().unwrap()
        };
        let found: Vec<(i32, i32)> = said
            .split("<w:spacing ")
            .skip(1)
            .filter(|spacing| spacing.starts_with("w:before"))
            .map(|spacing| (number(spacing, r#"w:before=""#), number(spacing, r#"w:after=""#)))
            .collect();
        assert_eq!(found, expected, "{said}");
    }
}

#[test]
fn a_table_is_written_with_its_columns_and_its_merged_cells() {
    let rows = vec![
        GridRow { height: None, cells: vec![cell(0, 1, 2, "tall"), cell(1, 2, 1, "wide")] },
        GridRow { height: Some(Au::points(40)), cells: vec![cell(1, 1, 1, "b"), cell(2, 1, 1, "c")] },
        GridRow { height: None, cells: vec![cell(0, 1, 1, "d"), cell(1, 1, 1, "e"), cell(2, 1, 1, "f")] },
    ];
    let said = body(&prose(vec![Piece::Grid(grid(rows))]));
    assert!(said.starts_with(r#"<w:tbl><w:tblPr><w:tblW w:w="6000" w:type="dxa"/><w:tblBorders>"#), "{said}");
    assert!(said.contains(
        r#"<w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="3000"/><w:gridCol w:w="1000"/></w:tblGrid>"#
    ));
    assert!(said.contains(r#"<w:tblCellMar><w:top w:w="60" w:type="dxa"/><w:left w:w="100" w:type="dxa"/>"#));
    assert_eq!(times(&said, "<w:tr>"), 3);
    let rows: Vec<&str> = said.split("<w:tr>").skip(1).collect();
    // A cell over two rows starts in the first and goes on, holding nothing, in the second.
    assert!(
        rows[0].starts_with(
            r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:vMerge w:val="restart"/></w:tcPr>"#
        ),
        "{}",
        rows[0]
    );
    assert!(
        rows[0].contains(r#"<w:tcW w:w="4000" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr>"#),
        "{}",
        rows[0]
    );
    assert_eq!(times(rows[0], "<w:tc>"), 2);
    assert!(
        rows[1].starts_with(concat!(
            r#"<w:trPr><w:trHeight w:val="800" w:hRule="atLeast"/></w:trPr>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc>"#
        )),
        "{}",
        rows[1]
    );
    assert_eq!(times(rows[1], "<w:tc>"), 3);
    // After that it lies over nothing more.
    assert_eq!(times(rows[2], "<w:tc>"), 3);
    assert!(!rows[2].contains("vMerge"), "{}", rows[2]);
    // A cell over three rows in the last column: it goes on in both rows under it, each time after
    // the cells of that row that stand before it, and no further.
    let rows = vec![
        GridRow { height: None, cells: vec![cell(0, 2, 1, "a"), cell(2, 1, 3, "tall")] },
        GridRow { height: None, cells: vec![cell(0, 1, 1, "b"), cell(1, 1, 1, "c")] },
        GridRow { height: None, cells: vec![cell(0, 1, 1, "d"), cell(1, 1, 1, "e")] },
        GridRow { height: None, cells: vec![cell(0, 3, 1, "f")] },
    ];
    let said = body(&prose(vec![Piece::Grid(grid(rows))]));
    let rows: Vec<&str> = said.split("<w:tr>").skip(1).collect();
    let goes_on = r#"<w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/><w:vMerge/></w:tcPr><w:p/></w:tc></w:tr>"#;
    for (row, first) in [(rows[1], ">b<"), (rows[2], ">d<")] {
        assert!(row.ends_with(goes_on) && times(row, "<w:tc>") == 3 && row.contains(first), "{row}");
    }
    assert!(!rows[3].contains("vMerge") && times(rows[3], "<w:tc>") == 1, "{}", rows[3]);
    // The rows at a table's head are rows Word shows again on every page; the others are not.
    let rows = (0..3)
        .map(|n| GridRow { height: (n == 1).then_some(Au::points(20)), cells: vec![cell(0, 3, 1, "x")] });
    let headed = Grid { header: 2, ..grid(rows.collect()) };
    let said = body(&prose(vec![Piece::Grid(headed)]));
    let rows: Vec<&str> = said.split("<w:tr>").skip(1).collect();
    assert!(rows[0].starts_with("<w:trPr><w:tblHeader/></w:trPr><w:tc>"), "{}", rows[0]);
    assert!(
        rows[1].starts_with(r#"<w:trPr><w:trHeight w:val="400" w:hRule="atLeast"/><w:tblHeader/></w:trPr>"#),
        "{}",
        rows[1]
    );
    assert!(rows[2].starts_with("<w:tc>"), "{}", rows[2]);
    // A row has a cell for every column: a place no cell stands at is an empty one, and a cell that
    // would lie over one before it, or past the last column, is not written twice.
    let rows = vec![
        GridRow { height: None, cells: vec![cell(0, 1, 1, "a"), cell(2, 1, 1, "c")] },
        GridRow { height: None, cells: vec![] },
        GridRow {
            height: None,
            cells: vec![cell(0, 2, 1, "wide"), cell(1, 2, 1, "over"), cell(2, 4, 1, "long")],
        },
    ];
    let holed = body(&prose(vec![Piece::Grid(grid(rows))]));
    let rows: Vec<&str> = holed.split("<w:tr>").skip(1).collect();
    let empty =
        |wide: u32| format!(r#"<w:tc><w:tcPr><w:tcW w:w="{wide}" w:type="dxa"/></w:tcPr><w:p/></w:tc>"#);
    assert_eq!(times(rows[0], "<w:tc>"), 3);
    assert!(rows[0].contains(&format!("a</w:t></w:r></w:p></w:tc>{}<w:tc>", empty(3000))), "{}", rows[0]);
    assert_eq!(rows[1], format!("{}{}{}</w:tr>", empty(2000), empty(3000), empty(1000)));
    assert_eq!(times(rows[2], "<w:tc>"), 2);
    assert!(!rows[2].contains("over") && rows[2].contains("long"), "{}", rows[2]);
    assert!(rows[2].contains(r#"<w:tcW w:w="1000" w:type="dxa"/></w:tcPr><w:p>"#), "{}", rows[2]);
    // A table left with no rows, or no columns, is not written at all.
    let none = body(&prose(vec![Piece::Grid(grid(vec![])), Piece::text(plain("after"))]));
    assert!(!none.contains("<w:tbl>") && none.contains("after"), "{none}");
    let no_columns = Grid { columns: vec![], ..grid(vec![GridRow { height: None, cells: vec![] }]) };
    assert_eq!(body(&prose(vec![Piece::Grid(no_columns)])), "");
    // No part ends in a table, and two tables do not touch: a paragraph of no height follows each.
    assert!(
        said.ends_with(r#"</w:tbl><w:p><w:pPr><w:spacing w:line="20" w:lineRule="exact"/></w:pPr></w:p>"#),
        "{said}"
    );
    let one = || Piece::Grid(grid(vec![GridRow { height: None, cells: vec![cell(0, 3, 1, "x")] }]));
    assert_eq!(times(&body(&prose(vec![one(), one()])), "<w:spacing w:line=\"20\""), 2);
    let then_text = body(&prose(vec![one(), Piece::text(plain("after"))]));
    assert_eq!(times(&then_text, "<w:spacing w:line=\"20\""), 0, "text after a table needs nothing between");
}

#[test]
fn a_table_says_its_lines_its_side_and_its_cells_colours() {
    let row = |cells| vec![GridRow { height: None, cells }];
    let all = body(&prose(vec![Piece::Grid(grid(row(vec![cell(0, 3, 1, "x")])))]));
    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        assert!(all.contains(&format!(r#"<w:{side} w:val="single""#)), "{side}");
    }
    assert!(!all.contains("bidiVisual"));
    let between = Grid { lines: GridLines::Between, rtl: true, ..grid(row(vec![cell(0, 3, 1, "x")])) };
    let said = body(&prose(vec![Piece::Grid(between)]));
    assert!(said.starts_with("<w:tbl><w:tblPr><w:bidiVisual/><w:tblW"), "{said}");
    assert!(said.contains(r#"<w:tblBorders><w:insideV w:val="single" w:sz="6" w:space="0" w:color="000000"/></w:tblBorders>"#), "{said}");
    let none = Grid { lines: GridLines::None, ..grid(row(vec![cell(0, 3, 1, "x")])) };
    assert!(!body(&prose(vec![Piece::Grid(none)])).contains("tblBorders"));
    // A cell's colour and where its content stands; an empty cell still holds a paragraph, and a
    // table inside a cell is followed by one.
    let filled = GridCell { fill: Some(Color(0xEEEE_EEFF)), stand: Stand::Middle, ..cell(0, 1, 1, "x") };
    let low = GridCell { stand: Stand::Bottom, pieces: vec![], ..cell(1, 1, 1, "") };
    let inner = Piece::Grid(grid(row(vec![cell(0, 3, 1, "inside")])));
    let nested = GridCell { pieces: vec![inner], ..cell(2, 1, 1, "") };
    let said = body(&prose(vec![Piece::Grid(grid(row(vec![filled, low, nested])))]));
    assert!(
        said.contains(
            r#"<w:shd w:val="clear" w:color="auto" w:fill="EEEEEE"/><w:vAlign w:val="center"/></w:tcPr>"#
        ),
        "{said}"
    );
    assert!(said.contains(r#"<w:vAlign w:val="bottom"/></w:tcPr><w:p/></w:tc>"#), "{said}");
    assert!(
        said.contains(
            r#"</w:tbl><w:p><w:pPr><w:spacing w:line="20" w:lineRule="exact"/></w:pPr></w:p></w:tc>"#
        ),
        "{said}"
    );
}

#[test]
fn what_stands_at_the_ends_of_pages_is_in_parts_of_its_own() {
    let foot = End {
        edge: Au::points(30),
        skip_first: false,
        first: None,
        pieces: vec![Piece::text(plain("Page {page} of {pages}."))],
        even: None,
    };
    let head = End { edge: Au::points(100), skip_first: false, pieces: vec![], first: None, even: None };
    let prose = Prose { head: Some(head), foot: Some(foot), ..prose(vec![Piece::text(plain("{page}"))]) };
    let parts = parts(&prose);
    let kinds = &parts["[Content_Types].xml"];
    assert!(kinds.contains(r#"PartName="/word/header1.xml""#) && kinds.contains("header+xml"));
    assert!(kinds.contains(r#"PartName="/word/footer1.xml""#) && kinds.contains("footer+xml"));
    let links = &parts["word/_rels/document.xml.rels"];
    assert!(links.contains(r#"Id="rIdHead" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml""#), "{links}");
    assert!(links.contains(r#"Id="rIdFoot""#) && links.contains(r#"Target="footer1.xml""#));
    let document = &parts["word/document.xml"];
    assert!(document.contains(r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdHead"/><w:footerReference w:type="default" r:id="rIdFoot"/><w:pgSz"#), "{document}");
    // Each stands as far from the sheet's edge as it says, and no further than its margin.
    assert!(document.contains(r#"w:header="1440" w:footer="600""#), "{document}");
    // In Arabic words the numbers run as the words do, and the spaces around them too.
    let arabic = End {
        edge: Au::points(30),
        skip_first: false,
        first: None,
        pieces: vec![Piece::text(plain("صفحة {page} من {pages}"))],
        even: None,
    };
    let said = self::parts(&Prose { foot: Some(arabic), ..self::prose(vec![]) })["word/footer1.xml"].clone();
    assert_eq!(
        times(&said, "<w:rtl/>"),
        times(&said, "<w:rPr>") - 1,
        "every run but the paragraph's own mark: {said}"
    );
    // The numbers of pages are counted by Word, in order, between the words around them.
    let foot = &parts["word/footer1.xml"];
    assert!(
        foot.starts_with(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:ftr xmlns:w="#),
        "{foot}"
    );
    let (page, pages) = (foot.find(" PAGE ").unwrap(), foot.find(" NUMPAGES ").unwrap());
    let (before, between, after) =
        (foot.find(">Page <").unwrap(), foot.find("> of <").unwrap(), foot.find(">.<").unwrap());
    assert!(before < page && page < between && between < pages && pages < after, "{foot}");
    assert_eq!(times(foot, r#"w:fldCharType="begin""#), 2);
    assert_eq!(times(foot, r#"w:fldCharType="end""#), 2);
    assert!(!foot.contains("{page"), "{foot}");
    // An end left off the first page: that page is a title's page, with no such end of its own and
    // the other end again; without any left off there is no title's page.
    assert!(!document.contains("titlePg") && !document.contains(r#"w:type="first""#));
    let without_head =
        Prose { head: prose.head.clone().map(|head| End { skip_first: true, ..head }), ..prose.clone() };
    let said = self::parts(&without_head)["word/document.xml"].clone();
    assert!(said.contains(r#"<w:headerReference w:type="default" r:id="rIdHead"/><w:footerReference w:type="default" r:id="rIdFoot"/><w:footerReference w:type="first" r:id="rIdFoot"/><w:pgSz"#), "{said}");
    assert!(said.contains("<w:titlePg/></w:sectPr>"), "{said}");
    // Other words for the first page: a part of their own, which that page's head is; the foot, which
    // says nothing of the first page, is the same again there.
    let cover = vec![Piece::text(plain("Cover head"))];
    let own =
        Prose { head: prose.head.clone().map(|head| End { first: Some(cover), ..head }), ..prose.clone() };
    let own = self::parts(&own);
    let said = &own["word/document.xml"];
    assert!(said.contains(r#"<w:headerReference w:type="default" r:id="rIdHead"/><w:headerReference w:type="first" r:id="rIdHeadFirst"/><w:footerReference w:type="default" r:id="rIdFoot"/><w:footerReference w:type="first" r:id="rIdFoot"/><w:pgSz"#), "{said}");
    assert!(said.contains("<w:titlePg/></w:sectPr>"), "{said}");
    assert!(
        own["word/header2.xml"].contains("Cover head") && !own["word/header1.xml"].contains("Cover head")
    );
    assert!(own["word/_rels/document.xml.rels"].contains(r#"Id="rIdHeadFirst""#));
    assert!(own["word/_rels/document.xml.rels"].contains(r#"Target="header2.xml""#));
    assert!(own["[Content_Types].xml"].contains(r#"PartName="/word/header2.xml""#));
    assert!(!own.contains_key("word/footer2.xml") && !parts.contains_key("word/header2.xml"));
    // An end with nothing in it is still a part with a paragraph.
    assert!(parts["word/header1.xml"].ends_with("<w:p/></w:hdr>"));
    // In the document's own text the same words are only words.
    assert!(document.contains(">{page}</w:t>") && !document.contains("fldChar"), "{document}");
}

fn object(shown: Shown, float: Option<(Au, Au)>) -> TextStyle {
    let object = Object {
        shown,
        width: Au::points(120),
        height: Au::points(60),
        float,
        page_relative: false,
        sheet_index: None,
        wrap: false,
        clear: false,
        behind: false,
        said: None,
        carried: None,
        middle: false,
    };
    TextStyle { object: Some(object), ..TextStyle::default() }
}

/// As tall as a line of its text, as a field of one line is.
fn one_line(mut look: TextStyle) -> TextStyle {
    if let Some(object) = look.object.as_mut() {
        object.height = Au::points(17);
    }
    look
}

fn with_objects(look: TextStyle, count: usize) -> Passage {
    Passage {
        text: vec![Stretch {
            text: Arc::from("\u{FFFC}".repeat(count)),
            look,
            link: None,
            change: None,
            foot: None,
        }],
        ..plain("")
    }
}

#[test]
fn a_picture_keeps_the_words_that_say_what_it_shows() {
    let mut seal = object(Shown::Picture(Arc::from("/logo.png")), None);
    seal.object.as_mut().unwrap().said = Some(Arc::from(r#"Seal "of" <the> company & co"#));
    let mut floating = object(Shown::Picture(Arc::from("/photo.jpg")), Some((Au::points(10), Au::points(5))));
    floating.object.as_mut().unwrap().said = Some(Arc::from("صورة"));
    let prose = prose(vec![
        Piece::text(with_objects(seal, 1)),
        Piece::text(with_objects(floating, 1)),
        Piece::text(with_objects(object(Shown::Picture(Arc::from("/moving.gif")), None), 1)),
    ]);
    let said = body(&prose);
    assert!(
        said.contains(
            r#"<wp:docPr id="1" name="Shape 1" descr="Seal &quot;of&quot; &lt;the&gt; company &amp; co"/>"#
        ),
        "{said}"
    );
    assert!(said.contains(r#"<wp:docPr id="2" name="Shape 2" descr="صورة"/>"#), "{said}");
    // A picture nothing is said of says nothing.
    assert!(said.contains(r#"<wp:docPr id="3" name="Shape 3"/>"#), "{said}");
    assert_eq!(times(&said, "descr="), 2);
}

#[test]
fn pictures_are_carried_in_the_file() {
    let logo = object(Shown::Picture(Arc::from("/logo.png")), None);
    let prose = prose(vec![
        Piece::text(with_objects(logo.clone(), 2)),
        Piece::text(with_objects(object(Shown::Picture(Arc::from("/photo.jpg")), None), 1)),
        Piece::text(with_objects(object(Shown::Picture(Arc::from("/moving.gif")), None), 1)),
        Piece::text(with_objects(object(Shown::Picture(Arc::from("/new.webp")), None), 1)),
        Piece::text(with_objects(object(Shown::Picture(Arc::from("/nowhere.png")), None), 1)),
    ]);
    let file = export(
        &prose,
        &Sources { image: &picture, plain: &[], family: None, review: true, title: None, author: None },
    );
    let files = unpack(&file);
    let media: Vec<&str> =
        files.iter().map(|(name, _)| name.as_str()).filter(|name| name.starts_with("word/media/")).collect();
    // One file for each picture there is a file of, of a kind Word reads; the same picture once.
    assert_eq!(media, ["word/media/image1.png", "word/media/image2.jpeg", "word/media/image3.gif"]);
    assert_eq!(files.iter().find(|(name, _)| name == "word/media/image1.png").unwrap().1, PNG);
    let parts = parts(&prose);
    let links = &parts["word/_rels/document.xml.rels"];
    assert!(links.contains(r#"<Relationship Id="rIdPicture1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>"#), "{links}");
    assert_eq!(times(links, "/image\""), 3);
    let said = body(&prose);
    // Each one drawn has a number of its own; the two of the same picture share its file. One
    // there is no file of keeps its room, as an empty box as large.
    assert_eq!(times(&said, "<w:drawing>"), 6);
    assert_eq!(times(&said, "<pic:pic>"), 4);
    assert_eq!(times(&said, "<a:noFill/><a:ln><a:noFill/></a:ln>"), 2, "{said}");
    assert_eq!(times(&said, r#"r:embed="rIdPicture1""#), 2);
    for number in 1..=6 {
        assert_eq!(times(&said, &format!(r#"<wp:docPr id="{number}" "#)), 1, "{number}");
    }
    // In its line, as large as it says: 120 by 60 points.
    assert!(
        said.contains(
            r#"<wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="1524000" cy="762000"/>"#
        ),
        "{said}"
    );
    // No wider than its lines have room, and still in its shape.
    let narrow = Passage { room: Au::points(60), ..with_objects(logo.clone(), 1) };
    assert!(only(narrow).contains(r#"<wp:extent cx="762000" cy="381000"/>"#));
    // One that floats is anchored to its paragraph, counted from the left of the column whichever
    // side the block starts at, and as large as it says whatever the room.
    let floating = object(Shown::Picture(Arc::from("/logo.png")), Some((Au::points(30), Au::points(10))));
    let said = only(Passage { room: Au::points(60), ..with_objects(floating.clone(), 1) });
    assert!(
        said.contains(r#"<wp:positionH relativeFrom="column"><wp:posOffset>381000</wp:posOffset>"#),
        "{said}"
    );
    assert!(
        said.contains(r#"<wp:positionV relativeFrom="paragraph"><wp:posOffset>127000</wp:posOffset>"#),
        "{said}"
    );
    assert!(said.contains(r#"<wp:extent cx="1524000" cy="762000"/>"#) && said.contains("<wp:wrapNone/>"));
    // The text going round it, at its sides or only above and under it.
    for (clear, wrapped) in
        [(false, r#"<wp:wrapSquare wrapText="bothSides"/>"#), (true, "<wp:wrapTopAndBottom/>")]
    {
        let mut round = floating.clone();
        if let Some(object) = &mut round.object {
            (object.wrap, object.clear) = (true, clear);
        }
        let said = only(Passage { room: Au::points(60), ..with_objects(round, 1) });
        assert!(said.contains(wrapped) && !said.contains("<wp:wrapNone/>"), "{said}");
    }
    let from_right = only(Passage { rtl: true, room: Au::points(400), ..with_objects(floating.clone(), 1) });
    // 400 - 30 - 120 points from the left.
    assert!(from_right.contains("<wp:posOffset>3175000</wp:posOffset></wp:positionH>"), "{from_right}");
    assert!(said.contains(r#"behindDoc="0""#), "{said}");
    // A letterhead: counted from the sheet's corner and lying behind the text, whichever side.
    let mut sheet = floating.clone();
    if let Some(object) = &mut sheet.object {
        (object.page_relative, object.behind) = (true, true);
    }
    let letterhead = only(Passage { rtl: true, room: Au::points(400), ..with_objects(sheet, 1) });
    assert!(letterhead.contains(r#"behindDoc="1""#), "{letterhead}");
    assert!(
        letterhead.contains(r#"<wp:positionH relativeFrom="page"><wp:posOffset>381000</wp:posOffset>"#),
        "{letterhead}"
    );
    // A picture in what stands at the head of pages is linked from that part.
    let head = End {
        edge: Au::points(30),
        skip_first: false,
        pieces: vec![Piece::text(with_objects(logo, 1))],
        first: None,
        even: None,
    };
    let parts = self::parts(&Prose { head: Some(head), ..self::prose(vec![]) });
    assert!(parts["word/_rels/header1.xml.rels"].contains(r#"Id="rIdPicture1""#));
    assert!(parts["word/_rels/header1.xml.rels"].contains(r#"Target="media/image1.png""#));
    assert!(!parts["word/_rels/document.xml.rels"].contains("image"));
}

#[test]
fn a_field_is_its_text_on_its_colour() {
    let (empty, filled) = (Color(0xFFF1_C2FF), Color(0xE4EC_F7FF));
    let boxed = |text: &str, fill| {
        one_line(object(Shown::Boxed { text: Arc::from(text), fill, flows: false, fits: false }, None))
    };
    let said = only(with_objects(boxed("Ali", filled), 1));
    assert_eq!(runs(&said), [("\u{A0}Ali\u{A0}".to_owned(), false)], "{said}");
    assert!(said.contains(r#"<w:shd w:val="clear" w:color="auto" w:fill="E4ECF7"/>"#), "{said}");
    // An empty one is room to write in, as wide as its box at its text's size.
    let said = only(with_objects(boxed("", empty), 1));
    assert_eq!(runs(&said), [("\u{A0}".repeat(30), false)], "{said}");
    assert!(said.contains(r#"w:fill="FFF1C2""#));
    // One taller than its line is a box in its line as large as it is, and the line is at least as tall.
    let mut tall = boxed("", empty);
    tall.object.as_mut().unwrap().height = Au::points(60);
    let lines = BlockStyle { leading: Leading::OfSize(1500), ..BlockStyle::default() };
    let said = only(Passage { block: lines, ..with_objects(tall, 1) });
    assert!(
        said.contains(
            r#"<wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="1524000" cy="762000"/>"#
        ),
        "{said}"
    );
    assert!(said.contains(r#"w:lineRule="atLeast""#) && !said.contains("\u{A0}"), "{said}");
    // The file that is kept leaves the colours that mark fields out, and the text reads as text.
    let clean = |passage: Passage| {
        let prose = prose(vec![Piece::text(passage)]);
        parts_with(&prose, &[empty, filled], None).remove("word/document.xml").unwrap()
    };
    let said = clean(with_objects(boxed("Ali", filled), 1));
    assert!(said.contains(">Ali</w:t>") && !said.contains("w:shd"), "{said}");
    // Another colour stays.
    let other = Color(0x0000_FFFF);
    assert!(clean(with_objects(boxed("x", other), 1)).contains(r#"w:fill="0000FF""#));
    // A field that floats is a box over the page with its text in it.
    let floating = object(
        Shown::Boxed { text: Arc::from("توقيع"), fill: empty, flows: false, fits: false },
        Some((Au::ZERO, Au::points(20))),
    );
    let said = only(Passage { rtl: true, ..with_objects(floating.clone(), 1) });
    assert!(said.contains("<wp:anchor ") && said.contains(r#"<wps:cNvSpPr txBox="1"/>"#), "{said}");
    assert!(said.contains(r#"<a:solidFill><a:srgbClr val="FFF1C2"/></a:solidFill>"#), "{said}");
    assert!(
        said.contains(r#"<w:txbxContent><w:p><w:pPr><w:bidi/><w:jc w:val="center"/></w:pPr><w:r>"#),
        "{said}"
    );
    assert!(said.contains(">توقيع</w:t></w:r></w:p></w:txbxContent>"), "{said}");
    assert!(clean(Passage { rtl: true, ..with_objects(floating, 1) }).contains("<a:noFill/><a:ln>"));
}

#[test]
fn a_flowing_value_keeps_its_own_direction_between_the_label_and_reference() {
    let render = |rtl: bool, value: &str| {
        let field = Shown::Boxed { text: Arc::from(value), fill: Color(0), flows: true, fits: false };
        let mut passage = with_objects(object(field, None), 1);
        passage.rtl = rtl;
        passage.text.splice(0..0, plain("الخدمات  ").text);
        passage.text.extend(plain("  / SA-9-851").text);
        runs(&only(passage)).into_iter().map(|(s, _)| s).collect::<Vec<_>>()
    };
    for (rtl, value) in [(false, "تدريب، تدقيق"), (true, "Cedar Works 92"), (true, "اسم A")] {
        let parts = render(rtl, value);
        let start = parts.iter().position(|s| s == "\u{2068}").unwrap();
        let end = parts.iter().position(|s| s == "\u{2069}").unwrap();
        assert_eq!(parts[..start].concat(), "الخدمات  ");
        assert_eq!(parts[start + 1..end].concat(), value);
        assert_eq!(parts[end + 1..].concat(), "  / SA-9-851");
    }
    assert_eq!(render(true, "تدريب").concat(), "الخدمات  تدريب  / SA-9-851");
    assert_eq!(render(false, "ACME731").concat(), "الخدمات  ACME731  / SA-9-851");
}

#[test]
fn a_flowing_value_cannot_end_its_isolate_or_start_another_one() {
    let field = Shown::Boxed {
        text: Arc::from("س\u{2069}A\u{2068}B\u{202E}C\tD\nE"),
        fill: Color(0xABCD_EFFF),
        flows: true,
        fits: false,
    };
    let xml = only(with_objects(object(field, None), 1));
    let words = runs(&xml).into_iter().map(|(s, _)| s).collect::<String>();
    assert_eq!(words, "\u{2068}\u{A0}س A B C D E\u{A0}\u{2069}");
    assert!(!xml.contains("<w:br/>") && !xml.contains("<w:tab/>"));
}

#[test]
fn a_floating_field_centres_its_value_without_centring_its_host() {
    let value = Shown::Boxed { text: Arc::from("Annual"), fill: Color::BLACK, flows: false, fits: false };
    let field = object(value, Some((Au::points(100), Au::points(120))));
    let xml = only(with_objects(field, 1));
    let (host, value) = xml.split_once("<w:txbxContent>").unwrap();
    assert!(host.contains(r#"<w:jc w:val="left"/>"#));
    assert!(value.starts_with(r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr>"#));
    assert!(value.contains(">Annual</w:t>"));
}

#[test]
fn what_is_under_review_is_written_as_word_shows_it() {
    use ed_inline::{Change, Note, NoteMark};
    let stretch = |text: &str, change: Option<(Change, &str)>| Stretch {
        text: Arc::from(text),
        look: TextStyle::default(),
        link: None,
        change: change.map(|(change, who)| (change, Arc::from(who))),
        foot: None,
    };
    let text = vec![
        stretch("The price is ", None),
        stretch("high ", Some((Change::TakenOut, "Ann & Co"))),
        stretch("fair", Some((Change::Written, "Ann & Co"))),
        stretch(" today", None),
    ];
    // One note about "price is high", one that starts in this block and ends in the next.
    let marks = vec![
        NoteMark { before: 0, note: 0, end: false },
        NoteMark { before: 2, note: 0, end: true },
        NoteMark { before: 3, note: 1, end: false },
    ];
    let first = Passage { text, marks, ..plain("") };
    let second = Passage { marks: vec![NoteMark { before: 1, note: 1, end: true }], ..plain("Next block.") };
    let notes = vec![
        Note { who: Arc::from("Ben"), text: Arc::from("Why <high>?\nSay.") },
        Note { who: Arc::from(""), text: Arc::from("Both.") },
    ];
    let prose = Prose { notes, ..prose(vec![Piece::text(first), Piece::text(second)]) };
    let said = body(&prose);
    // What a suggestion would take out is text Word shows struck, what it wrote is text Word shows
    // as new, each under its maker's name and a number of its own.
    assert!(said.contains(r#"<w:del w:id="1" w:author="Ann &amp; Co"><w:r>"#), "{said}");
    assert!(said.contains(r#"<w:delText xml:space="preserve">high </w:delText></w:r></w:del>"#), "{said}");
    assert!(said.contains(r#"<w:ins w:id="2" w:author="Ann &amp; Co"><w:r>"#), "{said}");
    assert!(said.contains(r#"<w:t xml:space="preserve">fair</w:t></w:r></w:ins>"#), "{said}");
    assert_eq!(times(&said, "<w:delText"), 1);
    // A note's stretch is marked where it starts and ends, between runs, and the note named after.
    let at = |piece: &str| said.find(piece).unwrap_or_else(|| panic!("{piece} in {said}"));
    assert!(at(r#"<w:commentRangeStart w:id="0"/>"#) < at("The price is "));
    assert!(at("high ") < at(r#"<w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r>"#));
    assert!(at(r#"<w:commentRangeEnd w:id="0"/>"#) < at("fair"));
    assert!(at("fair") < at(r#"<w:commentRangeStart w:id="1"/>"#));
    assert!(
        at("Next block.")
            < at(r#"<w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p>"#)
    );
    // The notes are in a part of their own, named in the file's list and linked from the document.
    let parts = parts(&prose);
    let notes = &parts["word/comments.xml"];
    assert!(notes.contains(r#"<w:comment w:id="0" w:author="Ben"><w:p><w:r><w:t xml:space="preserve">Why &lt;high&gt;?</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Say.</w:t></w:r></w:p></w:comment>"#), "{notes}");
    assert!(notes.contains(r#"<w:comment w:id="1" w:author="">"#) && notes.ends_with("</w:comments>"));
    assert!(parts["[Content_Types].xml"].contains(r#"PartName="/word/comments.xml""#));
    assert!(
        parts["word/_rels/document.xml.rels"].contains(r#"relationships/comments" Target="comments.xml""#)
    );
    // To look at the file in a word processor: `ED_DOCX_OUT=/tmp/review.docx cargo test -p ed-docx`.
    if let Ok(path) = std::env::var("ED_DOCX_OUT") {
        let whole = export(
            &prose,
            &Sources { image: &picture, plain: &[], family: None, review: true, title: None, author: None },
        );
        std::fs::write(path, whole).unwrap();
    }
    // Not under review — the file to sign — the text reads as it reads now, without notes.
    let file = export(
        &prose,
        &Sources { image: &picture, plain: &[], family: None, review: false, title: None, author: None },
    );
    let files = unpack(&file);
    assert!(!files.iter().any(|(name, _)| name == "word/comments.xml"));
    let document =
        String::from_utf8_lossy(&files.iter().find(|(name, _)| name == "word/document.xml").unwrap().1)
            .into_owned();
    for absent in ["w:ins", "w:del", "comment", "delText"] {
        assert!(!document.contains(absent), "{absent}");
    }
    assert!(document.contains(">high </w:t>") && document.contains(">fair</w:t>"));
    // A document without notes has no part for them.
    assert!(!self::parts(&self::prose(vec![Piece::text(plain("x"))])).contains_key("word/comments.xml"));
}

fn section(
    at: usize,
    sheet: Geometry,
    first_number: Option<usize>,
    numbers: Option<ed_inline::SectionNumbers>,
) -> ed_inline::ProseSection {
    ed_inline::ProseSection { at, sheet, first_number, numbers, head: None, foot: None }
}

#[test]
fn each_section_is_a_sect_pr_of_its_own() {
    let landscape = Geometry { width: Au::points(842), height: Au::points(595), ..a4(false) };
    let letter = Geometry { width: Au::points(612), height: Au::points(792), ..a4(false) };
    let numbers = ed_inline::SectionNumbers {
        head: false,
        line: Box::new(plain("{page} / {pages}")),
        digits: ed_inline::Digits::Roman,
    };
    let sections = vec![
        section(0, a4(false), None, None),
        section(1, landscape, Some(1), Some(numbers)),
        section(2, letter, None, None),
    ];
    let body = vec![Piece::text(plain("one")), Piece::text(plain("two")), Piece::text(plain("three"))];
    let said = parts(&Prose { sections, ..prose(body) });
    let document = &said["word/document.xml"];
    assert_eq!(document.matches("<w:sectPr>").count(), 3, "{document}");
    let at = |text: &str| document.find(text).unwrap();
    // A section ends with an empty paragraph that holds its properties, after its last block.
    assert!(at(">one<") < at(r#"<w:pgSz w:w="11900" w:h="16840"/>"#));
    assert!(at(r#"<w:pgSz w:w="11900" w:h="16840"/>"#) < at(">two<"));
    assert!(document.contains("<w:p><w:pPr><w:sectPr>"), "{document}");
    let second = &document[at(">two<")..at(">three<")];
    assert!(second.contains(r#"<w:footerReference w:type="default" r:id="rIdFootS1"/>"#), "{second}");
    assert!(second.contains(r#"<w:pgSz w:w="16840" w:h="11900" w:orient="landscape"/>"#), "{second}");
    assert!(second.contains(r#"<w:pgNumType w:fmt="lowerRoman" w:start="1"/>"#), "{second}");
    // The last section names an empty foot, or Word would give it the numbers of the one before.
    let last = &document[at(">three<")..];
    assert!(last.contains(r#"<w:footerReference w:type="default" r:id="rIdFootNone"/>"#), "{last}");
    assert!(last.contains(r#"<w:pgSz w:w="12240" w:h="15840"/>"#), "{last}");
    assert!(last.ends_with("</w:sectPr></w:body></w:document>"), "{last}");
    let foot = &said["word/footer4.xml"];
    assert!(foot.contains(" PAGE ") && foot.contains(" NUMPAGES "), "{foot}");
    assert!(said["word/_rels/document.xml.rels"].contains(r#"Id="rIdFootS1""#));
    assert!(said["[Content_Types].xml"].contains("/word/footer9.xml"));
    // A document of one section is written as before: one at the end of the body.
    let one = parts(&prose(vec![Piece::text(plain("one"))]));
    assert_eq!(one["word/document.xml"].matches("<w:sectPr>").count(), 1);
}

#[test]
fn a_section_s_own_ends_and_even_pages_are_parts_each_section_names() {
    let words = |text: &str| vec![Piece::text(plain(text))];
    let head = End {
        edge: Au::points(30),
        skip_first: false,
        pieces: words("every head"),
        first: None,
        even: Some(words("even head")),
    };
    let own = ed_inline::OwnEnd { every: Some(words("second head")), ..ed_inline::OwnEnd::default() };
    let cover = ed_inline::OwnEnd { first: Some(words("third cover")), ..ed_inline::OwnEnd::default() };
    let sections = vec![
        section(0, a4(false), None, None),
        ed_inline::ProseSection { head: Some(own), ..section(1, a4(false), None, None) },
        ed_inline::ProseSection { head: Some(cover), ..section(2, a4(false), None, None) },
    ];
    let body = vec![Piece::text(plain("one")), Piece::text(plain("two")), Piece::text(plain("three"))];
    let prose = Prose { head: Some(head), even_pages: true, sections, ..prose(body) };
    let said = parts(&prose);
    assert!(
        said["word/settings.xml"].contains("<w:evenAndOddHeaders/><w:compat>"),
        "{}",
        said["word/settings.xml"]
    );
    let document = &said["word/document.xml"];
    let at = |text: &str| document.find(text).unwrap();
    let (first, second, third) =
        (&document[..at(">two<")], &document[at(">two<")..at(">three<")], &document[at(">three<")..]);
    // Each section names every part its pages show, its own or the one before it again, so that
    // Word gives none the one before it on its own.
    let refs = |part: &str| part.matches("<w:headerReference").count();
    assert!(first.contains(r#"<w:headerReference w:type="default" r:id="rIdHead"/><w:headerReference w:type="even" r:id="rIdHeadEven0"/><w:pgSz"#), "{first}");
    assert!(second.contains(r#"<w:headerReference w:type="default" r:id="rIdHeadOwn1"/><w:headerReference w:type="even" r:id="rIdHeadEven0"/>"#), "{second}");
    assert!(third.contains(r#"<w:headerReference w:type="default" r:id="rIdHeadOwn1"/><w:headerReference w:type="first" r:id="rIdHeadFirst2"/><w:headerReference w:type="even" r:id="rIdHeadEven0"/>"#), "{third}");
    assert_eq!((refs(first), refs(second), refs(third)), (2, 2, 3));
    // Only the third has a title's page; the first section's says nothing of one.
    assert!(!first.contains("titlePg") && !second.contains("titlePg") && third.contains("<w:titlePg/>"));
    assert!(
        said["word/header-Own1.xml"].contains("second head")
            && said["word/header-Even0.xml"].contains("even head")
    );
    assert!(
        said["word/header-First2.xml"].contains("third cover")
            && said["word/header1.xml"].contains("every head")
    );
    let links = &said["word/_rels/document.xml.rels"];
    for id in ["rIdHead", "rIdHeadEven0", "rIdHeadOwn1", "rIdHeadFirst2"] {
        assert_eq!(links.matches(&format!(r#"Id="{id}""#)).count(), 1, "{links}");
    }
    // No foot anywhere: none is named.
    assert!(!document.contains("footerReference") && !said.keys().any(|name| name.contains("footer")));
    // Without even pages of their own, none is named and the file says nothing of them.
    let odd = parts(&Prose { even_pages: false, ..prose.clone() });
    assert!(
        !odd["word/document.xml"].contains(r#"w:type="even""#)
            && !odd["word/settings.xml"].contains("evenAndOdd")
    );
}

#[test]
fn uniform_size_leading_does_not_grow_with_the_readers_default_font_metrics() {
    let mut passage = plain("اتفاق | Contract");
    passage.block.leading = Leading::OfSize(1500);
    passage.look.size = Au::points(12);
    passage.text[0].look.size = passage.look.size;
    let said = body(&prose(vec![Piece::text(passage.clone())]));
    assert!(said.contains(r#"w:line="360" w:lineRule="exact""#), "{said}");
    passage.text[0].look.size = Au::points(24);
    let said = body(&prose(vec![Piece::text(passage)]));
    assert!(said.contains(r#"w:line="360" w:lineRule="atLeast""#), "{said}");
}

#[test]
fn a_table_keeps_its_gaps_rule_and_inset_between_paragraphs() {
    let table = Grid {
        default_line: Color(0xE5E7_EBFF),
        rule_inset: Au(24),
        space_before: Au::points(12),
        space_after: Au::points(5),
        ..grid(vec![GridRow { height: None, cells: vec![cell(0, 1, 1, "due")] }])
    };
    let said = body(&prose(vec![Piece::text(plain("a")), Piece::Grid(table), Piece::text(plain("b"))]));
    assert!(said.contains(r#"w:after="240""#), "{said}");
    assert!(said.contains(r#"w:before="100""#), "{said}");
    assert!(said.contains(r#"w:color="E5E7EB""#), "{said}");
    assert!(said.contains(r#"<w:tblCellMar><w:top w:w="52""#), "{said}");
}

#[test]
fn complex_script_default_does_not_change_the_latin_family() {
    let sources = Sources {
        image: &picture,
        plain: &[],
        family: Some("Latin"),
        review: false,
        title: None,
        author: None,
    };
    let bytes = ed_docx::export_with_complex_font(
        &prose(vec![Piece::text(plain("عقد"))]),
        &sources,
        Some("Arabic & Co"),
    );
    let parts: BTreeMap<_, _> = unpack(&bytes).into_iter().collect();
    let styles = String::from_utf8_lossy(&parts["word/styles.xml"]);
    assert!(styles.contains(r#"w:ascii="Latin""#));
    assert!(styles.contains(r#"w:cs="Arabic &amp; Co""#));
}

#[test]
fn a_field_written_as_letters_keeps_the_line_but_a_picture_can_raise_it() {
    let line = |shown| {
        let mut passage = with_objects(one_line(object(shown, None)), 1);
        passage.block.leading = Leading::OfSize(1500);
        body(&prose(vec![Piece::text(passage)]))
    };
    let word = Shown::Boxed { text: Arc::from("ACME731"), fill: Color::BLACK, flows: false, fits: false };
    assert!(line(word).contains(r#"w:lineRule="exact""#));
    assert!(line(Shown::Picture(Arc::from("/logo.png"))).contains(r#"w:lineRule="atLeast""#));
}

#[test]
fn transparent_webp_is_embedded_once_as_a_lossless_png() {
    let pixels = [12, 34, 56, 255, 98, 76, 54, 127];
    let mut webp = Vec::new();
    image_webp::WebPEncoder::new(&mut webp).encode(&pixels, 2, 1, image_webp::ColorType::Rgba8).unwrap();
    let photo = object(Shown::Picture(Arc::from("/signature")), None);
    let doc = prose(vec![Piece::text(with_objects(photo, 2))]);
    let sources = Sources {
        image: &|_| Some(webp.clone()),
        plain: &[],
        family: None,
        review: false,
        title: None,
        author: None,
    };
    let media: Vec<_> = unpack(&export(&doc, &sources))
        .into_iter()
        .filter(|(name, _)| name.starts_with("word/media/"))
        .collect();
    assert_eq!(media.len(), 1);
    assert_eq!(media[0].0, "word/media/image1.png");
    let mut reader = png::Decoder::new(std::io::Cursor::new(&media[0].1)).read_info().unwrap();
    let mut decoded = [0; 8];
    let info = reader.next_frame(&mut decoded).unwrap();
    assert_eq!((info.width, info.height, info.color_type), (2, 1, png::ColorType::Rgba));
    assert_eq!(decoded, pixels);
}

#[test]
fn a_page_anchored_signature_uses_sheet_coordinates_in_word() {
    let mut look = object(Shown::Picture(Arc::from("/logo.png")), Some((Au::points(18), Au::points(655))));
    look.object.as_mut().unwrap().page_relative = true;
    let doc = body(&prose(vec![Piece::text(with_objects(look, 1))]));
    assert!(doc.contains(r#"<wp:positionH relativeFrom="page"><wp:posOffset>228600<"#));
    assert!(doc.contains(r#"<wp:positionV relativeFrom="page"><wp:posOffset>8318500<"#));
}

#[test]
fn a_picture_is_centred_inside_each_box_without_changing_the_line_or_the_anchor() {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 1, 1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(&[0, 100, 200, 255]).unwrap();
    let seal = object(Shown::Picture(Arc::from("/seal")), None);
    let mut tall = object(Shown::Picture(Arc::from("/seal")), Some((Au::points(30), Au::points(5))));
    tall.object.as_mut().unwrap().width = Au::points(30);
    let mut square = seal.clone();
    square.object.as_mut().unwrap().width = Au::points(60);
    let doc = prose(vec![
        Piece::text(with_objects(seal, 1)),
        Piece::text(with_objects(tall, 1)),
        Piece::text(with_objects(square, 1)),
    ]);
    let sources = Sources {
        image: &|_| Some(png.clone()),
        plain: &[],
        family: None,
        review: false,
        title: None,
        author: None,
    };
    let parts = unpack(&export(&doc, &sources));
    let xml = std::str::from_utf8(&parts.iter().find(|(k, _)| k == "word/document.xml").unwrap().1).unwrap();
    assert_eq!(times(xml, r#"<a:srcRect l="-50000" r="-50000"/>"#), 1);
    assert_eq!(times(xml, r#"<a:srcRect t="-50000" b="-50000"/>"#), 1);
    assert_eq!(times(xml, "<a:srcRect"), 2);
    assert!(xml.contains(r#"<wp:extent cx="1524000" cy="762000"/>"#));
    assert!(xml.contains(r#"<wp:extent cx="381000" cy="762000"/>"#));
    assert_eq!(parts.iter().filter(|(k, _)| k.starts_with("word/media/")).count(), 1);
    assert_eq!(parts.iter().find(|(k, _)| k == "word/media/image1.png").unwrap().1, png);
}

#[test]
fn an_anchor_does_not_raise_the_line_it_is_attached_to() {
    let mut anchor = object(Shown::Picture(Arc::from("/logo.png")), Some((Au::points(10), Au::points(20))));
    anchor.size = Au::points(30);
    let mut passage = with_objects(anchor, 1);
    passage.look.size = Au::points(12);
    passage.block.leading = Leading::OfSize(1500);
    let said = body(&prose(vec![Piece::text(passage)]));
    assert!(said.contains(r#"w:line="360" w:lineRule="exact""#));
    assert!(said.contains("<wp:anchor"));
}

#[test]
fn margin_artwork_and_text_are_never_clipped_by_their_table_cell() {
    let anchored = |shown| {
        let mut look = object(shown, Some((Au::points(100), Au::points(700))));
        look.object.as_mut().unwrap().page_relative = true;
        Piece::text(with_objects(look, 1))
    };
    let seal = || Shown::Picture(Arc::from("/logo.png"));
    let mut c = cell(0, 3, 1, "inside");
    c.pieces.extend([
        anchored(seal()),
        anchored(Shown::Boxed { text: Arc::from("margin"), fill: Color::BLACK, flows: false, fits: false }),
        Piece::text(with_objects(object(seal(), None), 1)),
    ]);
    let table = grid(vec![GridRow { height: None, cells: vec![c] }]);
    let xml = body(&prose(vec![Piece::Grid(table)]));
    let (before, inside) = xml.split_once("<w:tbl>").unwrap();
    assert_eq!(times(before, "<wp:anchor "), 2);
    assert!(before.contains("margin"));
    assert!(before.contains("<w:keepNext/>"));
    assert!(inside.contains("inside"));
    assert!(inside.contains("<wp:inline "));
    assert!(!inside.contains("<wp:anchor "));
}

#[test]
fn loose_page_ends_are_preserved_without_disabling_keep_rules() {
    let mut passage = plain("An editable heading");
    passage.block.rules.keep.with_next = true;
    let mut doc = prose(vec![Piece::text(passage)]);
    assert!(!parts(&doc)["word/styles.xml"].contains("widowControl"));
    doc.loose_ends = true;
    let file = parts(&doc);
    assert!(file["word/styles.xml"].contains(r#"<w:pPrDefault><w:pPr><w:widowControl w:val="0"/>"#));
    assert!(file["word/document.xml"].contains("<w:keepNext/>"));
}

#[test]
fn a_font_change_that_still_has_ample_room_does_not_expand_a_line() {
    let mut p = plain("Terms");
    p.block.leading = Leading::OfSize(1800);
    p.look.size = Au::points(10);
    p.text[0].look.size = Au::points(12);
    assert!(body(&prose(vec![Piece::text(p.clone())])).contains(r#"w:line="360" w:lineRule="exact""#));
    p.text[0].look.size = Au::points(13);
    assert!(body(&prose(vec![Piece::text(p.clone())])).contains(r#"w:line="360" w:lineRule="atLeast""#));
    p.text[0].look.size = Au::points(10);
    p.text[0].look.rise = Au::points(2);
    assert!(body(&prose(vec![Piece::text(p)])).contains(r#"w:line="360" w:lineRule="atLeast""#));
}

#[test]
fn two_tables_keep_both_halves_of_the_gap_in_the_separator() {
    let row = GridRow { height: None, cells: vec![cell(0, 3, 1, "contents")] };
    let first = Grid { space_after: Au::points(5), ..grid(vec![row.clone()]) };
    let second = Grid { space_before: Au::points(7), ..grid(vec![row]) };
    let xml = body(&prose(vec![Piece::Grid(first), Piece::Grid(second)]));
    assert!(xml.contains(
        r#"</w:tbl><w:p><w:pPr><w:spacing w:line="240" w:lineRule="exact"/></w:pPr></w:p><w:tbl>"#
    ));
}

#[test]
fn a_minimum_row_height_includes_the_padding_once_and_stays_editable() {
    let row =
        GridRow { height: Some(Au::points(40)), cells: (0..3).map(|i| cell(i, 1, 1, "editable")).collect() };
    let table =
        grid(vec![row, GridRow { height: Some(Au::points(40)), cells: vec![cell(0, 3, 1, "merged")] }]);
    let xml = body(&prose(vec![Piece::Grid(table)]));
    assert_eq!(times(&xml, r#"w:val="800" w:hRule="atLeast""#), 2);
    assert_eq!(times(&xml, "<w:tcMar>"), 3);
    assert_eq!(times(&xml, r#"w:before="60" w:after="60""#), 3);
    assert!(xml.contains("merged"));
}

#[test]
fn a_uniform_cell_uses_its_text_size_for_relative_leading() {
    let mut p = plain("العقد");
    p.block.leading = Leading::OfSize(1500);
    p.look.size = Au::points(9);
    p.text[0].look.size = Au::points(11);
    let c = GridCell { pieces: vec![Piece::text(p)], ..cell(0, 3, 1, "") };
    let table = grid(vec![GridRow { height: None, cells: vec![c] }]);
    let xml = body(&prose(vec![Piece::Grid(table)]));
    assert!(xml.contains(r#"w:line="330" w:lineRule="exact""#));
}

#[test]
fn a_paragraph_anchor_starts_after_its_spacing_but_page_anchors_do_not() {
    let look = object(Shown::Picture(Arc::from("/logo.png")), Some((Au::points(3), Au::points(10))));
    let mut p = with_objects(look, 1);
    p.block.rules.space_before = Au::points(12);
    let xml = body(&prose(vec![Piece::text(p.clone())]));
    assert!(xml.contains(r#"<wp:positionV relativeFrom="paragraph"><wp:posOffset>279400</wp:posOffset>"#));
    p.text[0].look.object.as_mut().unwrap().page_relative = true;
    let xml = body(&prose(vec![Piece::text(p)]));
    assert!(xml.contains(r#"<wp:positionV relativeFrom="page"><wp:posOffset>127000</wp:posOffset>"#));
}

#[test]
fn a_vertical_merge_takes_its_top_inset_once_in_the_starting_row() {
    let rows = vec![
        GridRow {
            height: Some(Au::points(42)),
            cells: vec![cell(0, 1, 2, "service"), cell(1, 2, 1, "terms")],
        },
        GridRow { height: None, cells: vec![cell(1, 1, 1, "a"), cell(2, 1, 1, "b")] },
    ];
    let xml = body(&prose(vec![Piece::Grid(grid(rows))]));
    assert_eq!(times(&xml, "<w:tcMar>"), 1);
    assert!(xml.contains(r#"w:before="60" w:after="0""#));
    assert!(xml.contains("<w:vMerge/></w:tcPr><w:p/>"));
}

#[test]
fn a_sized_row_with_multiple_paragraphs_counts_the_top_inset_only_once() {
    let mut first = cell(0, 1, 1, "first");
    first.pieces.push(Piece::text(plain("second")));
    let table =
        grid(vec![GridRow { height: Some(Au::points(42)), cells: vec![first, cell(1, 2, 1, "joint")] }]);
    let xml = body(&prose(vec![Piece::Grid(table)]));
    assert_eq!(times(&xml, "<w:tcMar>"), 1);
    assert_eq!(times(&xml, r#"w:before="60" w:after="0""#), 1);
    assert!(xml.contains(r#"<w:bottom w:w="60" w:type="dxa"/></w:tcMar>"#));
}

#[test]
fn an_english_table_on_an_arabic_sheet_keeps_its_leftmost_column() {
    let table = grid(vec![GridRow {
        height: None,
        cells: vec![cell(0, 1, 1, "Service"), cell(1, 2, 1, "Billing period")],
    }]);
    let document = Prose { sheet: a4(true), ..prose(vec![Piece::Grid(table)]) };
    let xml = body(&document);
    assert!(xml.contains(r#"<w:tblPr><w:bidiVisual w:val="0"/><w:tblW"#));
    assert!(xml.find("Service").unwrap() < xml.find("Billing period").unwrap());
}
