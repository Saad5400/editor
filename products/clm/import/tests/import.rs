//! Documents of the old editor made into documents of this one.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code"
)]

use std::sync::Arc;

use ed_api::base::Au;
use ed_api::layout::{Geometry, Paginator, Policy};
use ed_api::model::{AttrValue, Document, NodeId};
use ed_api::{Name, attr_key, kind_id, prop_key};
use ed_clm_import::{ImportError, Report, import, registry};
use ed_product_clm::{heading, image, list, marks, paragraph, table};
use ed_testkit::text_blocks;

/// The document a JSON text makes, checked: sound, within the rules of the plugins, and laid out.
fn made(json: &str) -> (Document, Report) {
    let (doc, report) = import(json).unwrap();
    doc.check().unwrap();
    let registry = registry().unwrap();
    assert_eq!(registry.schema().problems(&doc), [], "the document keeps the rules");
    let sheet = Geometry {
        width: Au::points(400),
        height: Au::points(300),
        top: Au::points(20),
        bottom: Au::points(20),
        start: Au::points(20),
        end: Au::points(20),
        rtl: false,
    };
    let mut pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), sheet);
    pages.update(&doc);
    assert!(pages.run(usize::MAX) && !pages.gave_up());
    (doc, report)
}

fn texts(doc: &Document) -> Vec<String> {
    text_blocks(doc).into_iter().map(|block| doc.text(block).unwrap()).collect()
}

fn attr(doc: &Document, block: NodeId, name: &str) -> Option<AttrValue> {
    doc.node(block).unwrap().attr(attr_key(&Name::new(name))).cloned()
}

#[allow(clippy::unnecessary_wraps, reason = "compared with what a document may or may not hold")]
fn word(text: &str) -> Option<AttrValue> {
    Some(AttrValue::Str(Arc::from(text)))
}

/// The value of a property on one character of a block.
fn prop(doc: &Document, block: NodeId, offset: u64, name: &str, inherits: bool) -> Option<AttrValue> {
    let ids = doc.ids_between(block, offset, offset + 1).unwrap();
    let range = ids.iter().next().unwrap();
    doc.char_props(range)[0].1.get(prop_key(&Name::new(name), inherits)).cloned()
}

fn labels(doc: &Document) -> Vec<String> {
    let labels = registry().unwrap().layouts().labels(doc);
    text_blocks(doc)
        .iter()
        .map(|block| labels.get(block).map_or(String::new(), ToString::to_string))
        .collect()
}

#[test]
fn paragraphs_and_titles_come_over_with_their_text_and_looks() {
    let json = r##"{"type":"doc","content":[
      {"type":"heading","attrs":{"level":2,"textAlign":"center"},"content":[{"type":"text","text":"عقد خدمات"}]},
      {"type":"paragraph","attrs":{"textAlign":"right","indent":2},"content":[
        {"type":"text","text":"plain "},
        {"type":"text","text":"bold","marks":[{"type":"bold"},{"type":"italic"}]},
        {"type":"hardBreak"},
        {"type":"text","text":"styled","marks":[{"type":"textStyle","attrs":{"color":"#ff0000","fontSize":"16px","fontFamily":"\"Amiri\", serif"}},{"type":"underline"},{"type":"strike"}]},
        {"type":"text","text":"link","marks":[{"type":"link","attrs":{"href":"https://example.com/a"}},{"type":"highlight","attrs":{"color":"rgb(255, 238, 0)"}}]}
      ]},
      {"type":"paragraph","attrs":{"dir":"rtl","textAlign":"left"},"content":[{"type":"text","text":"يسار الصفحة"}]},
      {"type":"paragraph","attrs":{"textAlign":"right"},"content":[{"type":"text","text":"يمين الصفحة"}]},
      {"type":"paragraph","attrs":{"textAlign":"justify"}},
      {"type":"paragraph"},
      {"type":"paragraph","attrs":{"dir":"ltr","textAlign":"right"},"content":[{"type":"text","text":"عربي في فقرة من اليسار"}]},
      {"type":"paragraph","attrs":{"textAlign":"right"},"content":[{"type":"text","text":"12 ريال","marks":[{"type":"textStyle","attrs":{"color":"#f0a"}}]}]}
    ]}"##;
    let (doc, report) = made(json);
    assert_eq!(report, Report { blocks: 8, ..Report::default() });
    let all = texts(&doc);
    assert_eq!(all[..6], ["عقد خدمات", "plain bold\nstyledlink", "يسار الصفحة", "يمين الصفحة", "", ""]);
    let blocks = text_blocks(&doc);
    let title = doc.node(blocks[0]).unwrap();
    assert_eq!(title.kind(), kind_id(&Name::new(heading::NODE)));
    assert_eq!(attr(&doc, blocks[0], heading::LEVEL), Some(AttrValue::Int(2)));
    assert_eq!(attr(&doc, blocks[0], paragraph::ALIGN), word("center"));
    // Right in a block read from the left is the end of a line; two steps in are 48 points.
    assert_eq!(attr(&doc, blocks[1], paragraph::ALIGN), word("end"));
    assert_eq!(
        attr(&doc, blocks[1], paragraph::INDENT_START),
        Some(AttrValue::Int(i64::from(Au::points(48).0)))
    );
    let yes = Some(AttrValue::Bool(true));
    assert_eq!(prop(&doc, blocks[1], 0, marks::BOLD, true), None);
    assert_eq!(
        (prop(&doc, blocks[1], 6, marks::BOLD, true), prop(&doc, blocks[1], 6, marks::ITALIC, true)),
        (yes.clone(), yes.clone())
    );
    assert_eq!(prop(&doc, blocks[1], 11, marks::COLOR, true), Some(AttrValue::Int(0xFF00_00FF)));
    assert_eq!(
        prop(&doc, blocks[1], 11, marks::SIZE, true),
        Some(AttrValue::Int(i64::from(Au::points(12).0)))
    );
    assert_eq!(prop(&doc, blocks[1], 11, marks::FONT, true), word("amiri"));
    assert_eq!(
        (prop(&doc, blocks[1], 11, marks::UNDERLINE, true), prop(&doc, blocks[1], 11, marks::STRIKE, true)),
        (yes.clone(), yes)
    );
    assert_eq!(prop(&doc, blocks[1], 17, marks::LINK, true), word("https://example.com/a"));
    assert_eq!(prop(&doc, blocks[1], 17, marks::HIGHLIGHT, true), Some(AttrValue::Int(0xFFEE_00FF)));
    // In a block read from the right, the left of the page is the end of a line and the right its start.
    assert_eq!(attr(&doc, blocks[2], paragraph::DIRECTION), word("rtl"));
    assert_eq!(attr(&doc, blocks[2], paragraph::ALIGN), word("end"));
    assert_eq!(attr(&doc, blocks[3], paragraph::ALIGN), None, "Arabic at the right is at its start");
    assert_eq!(attr(&doc, blocks[3], paragraph::DIRECTION), None);
    assert_eq!(attr(&doc, blocks[4], paragraph::ALIGN), word("justify"));
    // The direction a block says decides, whatever its letters; digits and spaces say nothing.
    assert_eq!(attr(&doc, blocks[6], paragraph::ALIGN), word("end"));
    assert_eq!(attr(&doc, blocks[7], paragraph::ALIGN), None, "the first letter is Arabic");
    assert_eq!(prop(&doc, blocks[7], 0, marks::COLOR, true), Some(AttrValue::Int(0xFF00_AAFF)));
}

#[test]
fn lists_come_over_as_blocks_that_say_their_list_and_depth() {
    let item = |text: &str, more: &str| {
        format!(
            r#"{{"type":"listItem","content":[{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}{more}]}}"#
        )
    };
    let nested = format!(r#",{{"type":"bulletList","content":[{}]}}"#, item("deep", ""));
    let second = r#",{"type":"paragraph","content":[{"type":"text","text":"more of two"}]}"#;
    let json = format!(
        r#"{{"type":"doc","content":[
          {{"type":"orderedList","attrs":{{"start":3}},"content":[{},{},{}]}},
          {{"type":"paragraph","content":[{{"type":"text","text":"between"}}]}},
          {{"type":"orderedList","content":[{}]}}
        ]}}"#,
        item("one", &nested),
        item("two", second),
        item("three", ""),
        item("again", "")
    );
    let (doc, report) = made(&json);
    assert_eq!(report.left_out.len(), 0);
    assert_eq!(texts(&doc), ["one", "deep", "two", "more of two", "three", "between", "again"]);
    assert_eq!(labels(&doc), ["3.", "–", "4.", "", "5.", "", "1."]);
    let blocks = text_blocks(&doc);
    assert_eq!(attr(&doc, blocks[1], list::LEVEL), Some(AttrValue::Int(1)));
    // The second paragraph of an item stands under the first without a label.
    assert_eq!(attr(&doc, blocks[3], list::LIST), None);
    assert_eq!(attr(&doc, blocks[3], paragraph::INDENT_START), Some(AttrValue::Int(i64::from(list::STEP.0))));
}

#[test]
fn tables_and_pictures_come_over() {
    let cell = |kind: &str, text: &str| {
        format!(
            r#"{{"type":"{kind}","content":[{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}]}}"#
        )
    };
    let json = format!(
        r#"{{"type":"doc","content":[
          {{"type":"table","content":[
            {{"type":"tableRow","content":[{},{}]}},
            {{"type":"tableRow","content":[{},{{"type":"tableCell","attrs":{{"colspan":2}},"content":[
               {{"type":"paragraph","content":[{{"type":"text","text":"d1"}}]}},
               {{"type":"paragraph","content":[{{"type":"text","text":"d2"}}]}}]}}]}},
            {{"type":"tableRow","content":[{},{{"type":"tableCell"}},{{"type":"tableCell","content":[]}}]}}
          ]}},
          {{"type":"paragraph","content":[
            {{"type":"text","text":"see "}},
            {{"type":"image","attrs":{{"src":"/media/1/stamp.png","width":200,"height":"100px"}}}}
          ]}},
          {{"type":"image","attrs":{{"src":"https://example.com/logo.png"}}}},
          {{"type":"image","attrs":{{"src":"data:image/png;base64,AAAA"}}}}
        ]}}"#,
        cell("tableHeader", "a"),
        cell("tableHeader", "b"),
        cell("tableCell", "c"),
        cell("tableCell", "e")
    );
    let (doc, report) = made(&json);
    // Three rows of three cells, as many as the longest row has; a cell nothing was in, or that the old
    // table did not have, keeps its empty block.
    let expected = ["a", "b", "", "c", "d1", "d2", "", "e", "", "", "see \u{FFFC}", "\u{FFFC}", ""];
    assert_eq!(texts(&doc), expected);
    let merged = "merged cells (each is written as one cell)";
    let unfetchable = "node image (an address no picture can be fetched from)";
    assert_eq!(report.left_out.get(merged), Some(&1));
    assert_eq!(report.left_out.get(unfetchable), Some(&1));
    assert_eq!(report.left_out.len(), 2);
    let blocks = text_blocks(&doc);
    let holder = doc.node(doc.parent_of(doc.parent_of(blocks[0]).unwrap()).unwrap()).unwrap();
    assert_eq!(holder.kind(), kind_id(&Name::new(table::NODE)));
    // Pixels become points: 200 by 100 pixels are 150 by 75 points; a picture that says no size has one.
    let side = |points: i32| Some(AttrValue::Int(i64::from(Au::points(points).0)));
    assert_eq!(prop(&doc, blocks[10], 4, image::IMAGE, false), word("/media/1/stamp.png"));
    assert_eq!(
        (prop(&doc, blocks[10], 4, image::WIDTH, false), prop(&doc, blocks[10], 4, image::HEIGHT, false)),
        (side(150), side(75))
    );
    assert_eq!(prop(&doc, blocks[11], 0, image::WIDTH, false), side(150));
}

#[test]
fn what_has_no_like_here_is_left_out_and_counted_and_its_text_is_kept() {
    let json = r#"{"type":"doc","attrs":{"pageLayout":{"margins":{"top":10}}},"content":[
      {"type":"clause","attrs":{"optional":true},"content":[
        {"type":"paragraph","content":[
          {"type":"text","text":"paid on "},
          {"type":"variable","attrs":{"id":"v1","type":"date"}},
          {"type":"text","text":" in full","marks":[{"type":"code"},{"type":"link","attrs":{"href":"javascript:alert(1)"}}]}
        ]}
      ]},
      {"type":"horizontalRule"},
      {"type":"blockquote","content":[{"type":"paragraph","content":[{"type":"text","text":"quoted"}]}]},
      {"type":"codeBlock","content":[{"type":"text","text":"let x = 1;"}]}
    ]}"#;
    let (doc, report) = made(json);
    assert_eq!(texts(&doc), ["paid on  in full", "quoted", "let x = 1;"]);
    let counted: Vec<(&str, usize)> =
        report.left_out.iter().map(|(what, count)| (what.as_str(), *count)).collect();
    assert_eq!(
        counted,
        [
            ("mark code", 1),
            ("mark link (an address that leads nowhere)", 1),
            ("node clause", 1),
            ("node horizontalRule", 1),
            ("node variable", 1),
            ("the page layout of the document", 1),
        ]
    );
    let blocks = text_blocks(&doc);
    assert_eq!(prop(&doc, blocks[0], 10, marks::LINK, true), None);
    assert_eq!(
        attr(&doc, blocks[1], paragraph::INDENT_START),
        Some(AttrValue::Int(i64::from(Au::points(24).0)))
    );
}

#[test]
fn what_is_no_document_is_refused_and_an_empty_one_has_a_block_to_write_in() {
    for json in ["", "not json", "[]", "{}", r#"{"type":"paragraph"}"#, r#"{"content":[]}"#] {
        assert_eq!(import(json).err(), Some(ImportError::NotADocument), "{json:?}");
    }
    let (doc, report) = made(r#"{"type":"doc"}"#);
    assert_eq!((texts(&doc), report.blocks), (vec![String::new()], 1));
    // The same old document gives the same new one, whoever makes it and when.
    let json = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"same"}]}]}"#;
    assert_eq!(made(json).0.state_hash(), made(json).0.state_hash());
    // Text with what a document may not hold: control characters go, the rest stays.
    let odd = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a\u0000b\u0007c\td"}]}]}"#;
    assert_eq!(texts(&made(odd).0), ["abc\td"]);
}
