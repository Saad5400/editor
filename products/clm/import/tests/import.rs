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
use ed_product_clm::{clause, document, field, heading, image, list, marks, paragraph, rule, table};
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
    let json = r#"{"type":"doc","attrs":{"pageLayout":{"margins":{"top":10}},"blockVariables":[{"id":"b1"},{"id":"b2"}]},"content":[
      {"type":"details","attrs":{"open":true},"content":[
        {"type":"paragraph","content":[
          {"type":"text","text":"paid on "},
          {"type":"unknownInline","attrs":{"id":"v1"}},
          {"type":"text","text":" in full","marks":[{"type":"code"},{"type":"link","attrs":{"href":"javascript:alert(1)"}}]}
        ]}
      ]},
      {"type":"horizontalRule"},
      {"type":"blockquote","content":[{"type":"paragraph","content":[{"type":"text","text":"quoted"}]}]},
      {"type":"codeBlock","content":[{"type":"text","text":"let x = 1;"}]},
      {"type":"tableRow","content":[{"type":"tableCell","content":[
        {"type":"paragraph","content":[{"type":"text","text":"a lone row"}]}]}]}
    ]}"#;
    let (doc, report) = made(json);
    assert_eq!(texts(&doc), ["paid on  in full", "", "quoted", "let x = 1;", "a lone row"]);
    // A rule across the page is an empty paragraph that says it is one.
    let rules: Vec<_> = text_blocks(&doc).iter().map(|block| attr(&doc, *block, rule::RULE)).collect();
    assert_eq!(rules, [None, Some(AttrValue::Bool(true)), None, None, None]);
    let counted: Vec<(&str, usize)> =
        report.left_out.iter().map(|(what, count)| (what.as_str(), *count)).collect();
    assert_eq!(
        counted,
        [
            ("a field that floats over the page", 2),
            ("mark code", 1),
            ("mark link (an address that leads nowhere)", 1),
            ("node details", 1),
            ("node unknownInline", 1),
        ]
    );
    assert_eq!(attr(&doc, doc.root().id(), document::MARGIN_TOP), Some(AttrValue::Int(480)));
    let blocks = text_blocks(&doc);
    assert_eq!(prop(&doc, blocks[0], 10, marks::LINK, true), None);
    assert_eq!(
        attr(&doc, blocks[2], paragraph::INDENT_START),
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

#[test]
fn fields_come_over_with_what_they_are_and_each_has_a_name_of_its_own() {
    let json = r#"{"type":"doc","content":[
      {"type":"paragraph","content":[
        {"type":"text","text":"من "},
        {"type":"variable","attrs":{"id":"v-1","name":"اسم الطرف","type":"text","description":"","settings":{},
          "participant_id":"","value":"شركة\u0007 المثال","reference_id":null,"width":200,"height":24,"x":10,"y":20}},
        {"type":"variable","attrs":{"id":"v-2","name":"التوقيع","type":"signature","description":"يوقع هنا",
          "settings":{"required":true},"participant_id":17,"value":"","reference_id":"r-9","width":"120px","height":80}},
        {"type":"variable","attrs":{"id":"field-4","name":"x"}},
        {"type":"variable","attrs":{"id":"v-1","type":"number","value":12}},
        {"type":"variable"},
        {"type":"variable","attrs":{"id":null}}
      ]}
    ]}"#;
    let (doc, report) = made(json);
    assert_eq!(texts(&doc), ["من \u{FFFC}\u{FFFC}\u{FFFC}\u{FFFC}\u{FFFC}\u{FFFC}"]);
    assert_eq!(report.fields, 6);
    let names: Vec<String> = field::fields(&doc).iter().map(ToString::to_string).collect();
    // A name met twice or not at all is replaced by one nobody has.
    assert_eq!(names, ["v-1", "v-2", "field-4", "field-5", "field-6", "field-7"]);
    let again = "the name of a field (missing, or another field has it)";
    assert_eq!(report.left_out.get(again), Some(&3));
    let block = text_blocks(&doc)[0];
    let said = |at: u64, name: &str| prop(&doc, block, at, name, false);
    let side = |points: i32| Some(AttrValue::Int(i64::from(Au::points(points).0)));
    assert_eq!(said(3, field::NAME), word("اسم الطرف"));
    assert_eq!(said(3, field::KIND), word("text"));
    assert_eq!(said(3, field::VALUE), word("شركة المثال"));
    assert_eq!((said(3, field::PARTY), said(3, field::DATA)), (None, None));
    assert_eq!((said(3, field::WIDTH), said(3, field::HEIGHT)), (side(150), side(18)));
    assert_eq!(said(4, field::KIND), word("signature"));
    assert_eq!((said(4, field::VALUE), said(4, field::PARTY)), (None, word("17")));
    let data = r#"{"description":"يوقع هنا","reference_id":"r-9","settings":{"required":true}}"#;
    assert_eq!(said(4, field::DATA), word(data));
    assert_eq!((said(4, field::WIDTH), said(4, field::HEIGHT)), (side(90), side(60)));
    // A kind nobody knows is text; a number filled in is its digits; no size is the usual size.
    assert_eq!((said(6, field::KIND), said(6, field::VALUE)), (word("text"), word("12")));
    assert_eq!((said(7, field::KIND), said(7, field::NAME)), (word("text"), None));
    assert_eq!((said(7, field::WIDTH), said(7, field::HEIGHT)), (side(150), side(18)));
    // Text beside a field is not part of it.
    assert_eq!(prop(&doc, block, 0, field::FIELD, false), None);
    doc.check().unwrap();
}

#[test]
fn clauses_come_over_as_a_title_and_blocks_that_say_their_clause() {
    let json = r#"{"type":"doc","content":[
      {"type":"paragraph","content":[{"type":"text","text":"before"}]},
      {"type":"clause","attrs":{"id":"clause-2","order":7,"ordered":true,"isTitleHidden":false,"groupId":"grp-1",
        "activeVariantId":"var-1","contentHash":"abc","variantCount":2,"isDefaultVariant":true,
        "variants":[{"id":"var-1","bodyContent":[]}],"optional":false,"optionalValue":null,"explanation":null},
       "content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"المدة"}]},
        {"type":"clauseBody","content":[
          {"type":"paragraph","content":[{"type":"text","text":"سنة واحدة"}]},
          {"type":"bulletList","content":[{"type":"listItem","content":[
            {"type":"paragraph","content":[{"type":"text","text":"تتجدد"}]}]}]},
          {"type":"heading","attrs":{"level":3},"content":[{"type":"text","text":"فرع"}]}
        ]}
      ]},
      {"type":"clause","attrs":{"id":"clause-2","ordered":false,"optional":true,"optionalValue":false},"content":[
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"body first"}]}]},
        {"type":"clauseTitle","content":[{"type":"text","text":"Late title"}]},
        {"type":"clauseTitle","content":[{"type":"text","text":"Second title"}]},
        {"type":"paragraph","content":[{"type":"text","text":"stray"}]}
      ]},
      {"type":"clause","attrs":{"optional":true,"optionalValue":true},"content":[
        {"type":"clauseBody","content":[
          {"type":"clause","attrs":{"id":"clause-3"},"content":[
            {"type":"clauseTitle","content":[{"type":"text","text":"inner"}]}]}
        ]}
      ]},
      {"type":"clauseTitle","content":[{"type":"text","text":"lone title"}]},
      {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"lone body"}]}]},
      {"type":"paragraph","content":[{"type":"text","text":"after"}]}
    ]}"#;
    let (doc, report) = made(json);
    let expected = [
        "before",
        "المدة",
        "سنة واحدة",
        "تتجدد",
        "فرع",
        "Late title",
        "body first",
        "stray",
        "",
        "inner",
        "lone title",
        "lone body",
        "after",
    ];
    assert_eq!(texts(&doc), expected);
    assert_eq!(report.clauses, 4);
    // A name met twice or not at all is replaced by one nobody has, also not a clause met later.
    let names: Vec<String> = clause::clauses(&doc).iter().map(ToString::to_string).collect();
    assert_eq!(names, ["clause-2", "clause-3", "clause-4", "clause-5"]);
    assert_eq!(report.left_out.get("the name of a clause (missing, or another clause has it)"), Some(&3));
    assert_eq!(report.left_out.get("a second title in a clause"), Some(&1));
    let blocks = text_blocks(&doc);
    let of = |at: usize| match attr(&doc, blocks[at], clause::CLAUSE) {
        Some(AttrValue::Str(name)) => name.to_string(),
        _ => String::new(),
    };
    let said: Vec<String> = (0..blocks.len()).map(of).collect();
    let expected = [
        "", "clause-2", "clause-2", "clause-2", "clause-2", "clause-3", "clause-3", "clause-3", "clause-4",
        "clause-5", "", "", "",
    ];
    assert_eq!(said, expected);
    let title = kind_id(&Name::new(clause::TITLE));
    let titles: Vec<usize> =
        (0..blocks.len()).filter(|at| doc.node(blocks[*at]).unwrap().kind() == title).collect();
    assert_eq!(titles, [1, 5, 8, 9]);
    assert_eq!(labels(&doc)[..10], ["", "1.", "", "•", "", "", "", "", "2.", "3."]);
    // What the title carries: the library's names, and what only the application reads.
    assert_eq!(attr(&doc, blocks[1], clause::GROUP), word("grp-1"));
    assert_eq!(attr(&doc, blocks[1], clause::VARIANT), word("var-1"));
    let data = r#"{"contentHash":"abc","isDefaultVariant":true,"isTitleHidden":false,"variantCount":2,"variants":[{"bodyContent":[],"id":"var-1"}]}"#;
    assert_eq!(attr(&doc, blocks[1], clause::DATA), word(data));
    let flags = |at: usize| {
        [clause::NUMBERED, clause::OPTIONAL, clause::ACCEPTED].map(|name| attr(&doc, blocks[at], name))
    };
    let (yes, no) = (Some(AttrValue::Bool(true)), Some(AttrValue::Bool(false)));
    assert_eq!(flags(1), [None, None, None]);
    assert_eq!(flags(5), [no.clone(), yes.clone(), no]);
    assert_eq!(flags(8), [None, yes.clone(), yes]);
    assert_eq!(flags(9), [None, None, None]);
    assert_eq!(report.left_out.get("node clauseBody"), None);
    assert_eq!(report.left_out.get("node clauseTitle"), None);
    assert_eq!(attr(&doc, blocks[5], clause::DATA), None);
    // Blocks of the clause carry its name and nothing of its title.
    assert_eq!(attr(&doc, blocks[2], clause::GROUP), None);
    assert_eq!(attr(&doc, blocks[4], heading::LEVEL), Some(AttrValue::Int(3)));
}

#[test]
fn the_sheet_the_old_document_said_comes_over() {
    let json = r#"{"type":"doc","attrs":{"dir":"rtl","pageLayout":{"width":793.733,"height":"1122.533px",
      "margins":{"top":80,"bottom":96,"left":120,"right":40},"orientation":"portrait"}},"content":[]}"#;
    let (doc, report) = made(json);
    let root = doc.root().id();
    let said = |doc: &Document, name: &str| attr(doc, root, name);
    #[allow(clippy::cast_possible_truncation, reason = "small numbers of pixels")]
    let au = |pixels: f64| Some(AttrValue::Int((pixels * 48.0).round() as i64));
    assert_eq!(said(&doc, document::PAGE_DIRECTION), word("rtl"));
    assert_eq!(
        (said(&doc, document::PAGE_WIDTH), said(&doc, document::PAGE_HEIGHT)),
        (au(793.733), au(1122.533))
    );
    assert_eq!((said(&doc, document::MARGIN_TOP), said(&doc, document::MARGIN_BOTTOM)), (au(80.0), au(96.0)));
    // In a sheet that starts at the right, lines start at the right margin.
    assert_eq!((said(&doc, document::MARGIN_START), said(&doc, document::MARGIN_END)), (au(40.0), au(120.0)));
    let counted: Vec<(&str, usize)> =
        report.left_out.iter().map(|(what, count)| (what.as_str(), *count)).collect();
    assert_eq!(counted, [("the page layout's orientation", 1)]);
    // Without a direction the sheet starts at the left; what is not said is not set.
    let json = r#"{"type":"doc","attrs":{"dir":"ltr","pageLayout":{"width":0,"margins":{"left":120,"right":"x","bottom":0}}}}"#;
    let (doc, report) = made(json);
    assert_eq!(said(&doc, document::MARGIN_START), au(120.0));
    assert_eq!(said(&doc, document::MARGIN_BOTTOM), au(0.0), "a margin may be nothing");
    for name in [document::MARGIN_END, document::MARGIN_TOP, document::PAGE_WIDTH, document::PAGE_DIRECTION] {
        assert_eq!(said(&doc, name), None, "{name}");
    }
    assert!(report.left_out.is_empty());
    let (doc, _) = made(r#"{"type":"doc","attrs":{"pageLayout":null}}"#);
    assert_eq!(said(&doc, document::PAGE_WIDTH), None);
    // A document that says no direction starts at the left.
    let (doc, _) = made(r#"{"type":"doc","attrs":{"pageLayout":{"margins":{"left":120}}}}"#);
    assert_eq!((said(&doc, document::MARGIN_START), said(&doc, document::PAGE_DIRECTION)), (au(120.0), None));
}

#[test]
fn a_table_that_is_not_built_as_one_keeps_all_its_text() {
    let text = |text: &str| format!(r#"{{"type":"text","text":"{text}"}}"#);
    let para = |inner: &str| format!(r#"{{"type":"paragraph","content":[{}]}}"#, text(inner));
    let title =
        |inner: &str| format!(r#"{{"type":"heading","attrs":{{"level":2}},"content":[{}]}}"#, text(inner));
    let cell = |inner: &str| format!(r#"{{"type":"tableCell","content":[{inner}]}}"#);
    let row = |inner: &str| format!(r#"{{"type":"tableRow","content":[{inner}]}}"#);
    let table = |inner: &str| format!(r#"{{"type":"table","content":[{inner}]}}"#);
    let rows = [
        // A title where a row should be; text, a line break and a title where cells should be.
        title("no row"),
        row(&format!(
            r#"{},{{"type":"hardBreak"}},{},{},{},{}"#,
            text("loose "),
            text("text"),
            cell(&para("a cell")),
            title("no cell"),
            text("tail")
        )),
        // In a cell: text without a paragraph, a cell, a row, and a whole table.
        row(&cell(&format!(
            "{},{},{},{}",
            text("bare"),
            cell(&para("cell in cell")),
            row(&cell(&para("row in cell"))),
            table(&row(&format!("{},{}", cell(&para("t1")), cell(&para("t2")))))
        ))),
    ];
    let after = table(&row(&cell(&para("after"))));
    let json = format!(r#"{{"type":"doc","content":[{},{after}]}}"#, table(&rows.join(",")));
    let (doc, report) = made(&json);
    // Three rows of four cells, then a table of one; nothing that was written is gone.
    let expected = [
        "no row",
        "",
        "",
        "",
        "loose \ntext",
        "a cell",
        "no cell",
        "tail",
        "bare",
        "cell in cell",
        "row in cell",
        "t1",
        "t2",
        "",
        "",
        "",
        "after",
    ];
    assert_eq!(texts(&doc), expected);
    // What stood where a row or a cell should is still what it was.
    let blocks = text_blocks(&doc);
    assert_eq!(attr(&doc, blocks[0], heading::LEVEL), Some(AttrValue::Int(2)));
    assert_eq!(attr(&doc, blocks[6], heading::LEVEL), Some(AttrValue::Int(2)));
    let counted: Vec<(&str, usize)> =
        report.left_out.iter().map(|(what, count)| (what.as_str(), *count)).collect();
    let inside = "a table inside a table (written as the blocks of its cells)";
    assert_eq!(counted, [(inside, 2), ("node tableCell", 1)], "the table after the first is a table");
    // A list item that holds text without a paragraph keeps it too.
    let item =
        format!(r#"{{"type":"bulletList","content":[{{"type":"listItem","content":[{}]}}]}}"#, text("item"));
    let (doc, report) = made(&format!(r#"{{"type":"doc","content":[{item}]}}"#));
    assert_eq!((texts(&doc), labels(&doc)), (vec!["item".to_owned()], vec!["•".to_owned()]));
    assert!(report.left_out.is_empty());
}
