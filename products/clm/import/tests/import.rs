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
use ed_product_clm::{
    clause, document, field, heading, image, languages, list, marks, paragraph, quote, rule, table,
};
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

/// Where what floats at a place of a block lands when the document is laid out: its page, and
/// how far its left side is from the page's left and its top from the page's top. `rtl` says
/// that the block's lines start at the right, and `wide` how wide the thing is.
fn landed(
    doc: &Document,
    block: NodeId,
    at: u64,
    names: (&str, &str),
    rtl: bool,
    wide: i64,
) -> (usize, i64, i64) {
    let stands = ed_clm_import::stands(doc, None);
    let (_, page, frame) = stands.iter().find(|(found, ..)| *found == block).unwrap();
    let said = |name: &str| match prop(doc, block, at, name, false) {
        Some(AttrValue::Int(units)) => units,
        other => panic!("{name}: {other:?}"),
    };
    let (across, down) = (said(names.0), said(names.1));
    let left = i64::from(frame.x.0);
    let left = if rtl { left + i64::from(frame.width.0) - across - wide } else { left + across };
    (*page, left, i64::from(frame.y.0) + down)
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
            {{"type":"image","attrs":{{"src":"/media/1/stamp.png","width":200,"height":"100px","alt":" The stamp "}}}}
          ]}},
          {{"type":"image","attrs":{{"src":"https://example.com/logo.png","alt":"two\nlines"}}}},
          {{"type":"image","attrs":{{"src":"javascript:alert(1)"}}}}
        ]}}"#,
        cell("tableHeader", "a"),
        cell("tableHeader", "b"),
        cell("tableCell", "c"),
        cell("tableCell", "e")
    );
    let (doc, report) = made(&json);
    // Three rows of three columns, as many as the widest row lies over; a cell nothing was in, or that
    // the old table did not have, keeps its empty block. The cell that lay over two columns still does:
    // the cell it lies over is there, and not shown.
    let expected = ["a", "b", "", "c", "d1", "d2", "e", "", "", "see \u{FFFC}", "\u{FFFC}", ""];
    assert_eq!(texts(&doc), expected);
    let unfetchable = "node image (an address no picture can be fetched from)";
    assert_eq!(report.left_out.get(unfetchable), Some(&1));
    assert_eq!(report.left_out.len(), 1);
    let blocks = text_blocks(&doc);
    let cell = |at: usize| doc.parent_of(blocks[at]).unwrap();
    let holder = doc.node(doc.parent_of(cell(0)).unwrap()).unwrap();
    assert_eq!(holder.kind(), kind_id(&Name::new(table::NODE)));
    assert_eq!(cell(4), cell(5), "two blocks of one cell");
    let ed_api::model::Body::Grid(grid) = holder.body() else { panic!("a table") };
    assert_eq!(grid.regions().count(), 1, "one merged cell");
    // The table has the room the old style sheet gave one: none above or below it of its own,
    // eleven pixels above and below what its cells hold.
    let room = |name: &str| attr(&doc, holder.id(), name);
    assert_eq!(room(table::PAD_DOWN), Some(AttrValue::Int(11 * 48)));
    assert_eq!(room(table::ROWS_WHOLE), Some(AttrValue::Bool(true)), "and its rows stay whole");
    assert_eq!(
        (room(table::SPACE_BEFORE), room(table::SPACE_AFTER)),
        (Some(AttrValue::Int(0)), Some(AttrValue::Int(0)))
    );
    // A cell of titles is on the grey the old editor showed it on, its words bold; a plain cell is not.
    let behind = |at: usize| attr(&doc, cell(at), table::FILL);
    assert_eq!(
        (behind(0), behind(1), behind(3)),
        (Some(AttrValue::Int(0xF5F5_F5FF)), Some(AttrValue::Int(0xF5F5_F5FF)), None)
    );
    let bold = |at: usize| prop(&doc, blocks[at], 0, marks::BOLD, true);
    assert_eq!((bold(0), bold(1), bold(3)), (Some(AttrValue::Bool(true)), Some(AttrValue::Bool(true)), None));
    // Pixels become points: 200 by 100 pixels are 150 by 75 points; a picture that says no size has one.
    let side = |points: i32| Some(AttrValue::Int(i64::from(Au::points(points).0)));
    assert_eq!(prop(&doc, blocks[9], 4, image::IMAGE, false), word("/media/1/stamp.png"));
    assert_eq!(
        (prop(&doc, blocks[9], 4, image::WIDTH, false), prop(&doc, blocks[9], 4, image::HEIGHT, false)),
        (side(150), side(75))
    );
    assert_eq!(prop(&doc, blocks[10], 0, image::WIDTH, false), side(150));
    // What the old editor said a picture shows comes over, a line of words; more than a line does not.
    assert_eq!(prop(&doc, blocks[9], 4, image::ALT, false), word("The stamp"));
    assert_eq!(prop(&doc, blocks[10], 0, image::ALT, false), None);
}

#[test]
fn what_has_no_like_here_is_left_out_and_counted_and_its_text_is_kept() {
    let json = r#"{"type":"doc","attrs":{"pageLayout":{"margins":{"top":10}}},"content":[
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
        [("mark link (an address that leads nowhere)", 1), ("node details", 1), ("node unknownInline", 1),]
    );
    assert_eq!(attr(&doc, doc.root().id(), document::MARGIN_TOP), Some(AttrValue::Int(480)));
    let blocks = text_blocks(&doc);
    assert_eq!(prop(&doc, blocks[0], 10, marks::LINK, true), None);
    assert_eq!(attr(&doc, blocks[2], quote::QUOTE), Some(AttrValue::Bool(true)), "a quote is a quote");
    // Text that was code is code, in a line and as a block of its own.
    let code = Some(AttrValue::Bool(true));
    assert_eq!(prop(&doc, blocks[0], 10, marks::CODE, true), code);
    assert_eq!(prop(&doc, blocks[0], 3, marks::CODE, true), None);
    assert_eq!(prop(&doc, blocks[3], 4, marks::CODE, true), code);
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
fn combined_answers_keep_the_longest_configured_choice_with_commas() {
    let (doc, report) = made(
        r#"{"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"variable","attrs":{"id":"scope","type":"multi","value":"Review,Design, delivery,Support",
            "settings":{"options":["Design","Design, delivery","Review","Support"]}}},
        {"type":"variable","attrs":{"id":"areas","type":"multi","value":"الشرق,الغرب,أخرى",
            "settings":{"options":["الشرق","الشرق,الغرب"],"allowOther":true}}},
        {"type":"variable","attrs":{"id":"partial","type":"multi","value":"a,bc,d",
            "settings":{"options":["a,b","a","bc","d"]}}}
    ]}]}"#,
    );
    assert!(report.left_out.is_empty());
    let node = text_blocks(&doc)[0];
    let said = |at, name| prop(&doc, node, at, name, false);
    assert_eq!(said(0, field::VALUE), word("Review|Design, delivery|Support"));
    assert_eq!(said(0, field::CHOICES), word("Design|Design, delivery|Review|Support"));
    assert_eq!(said(1, field::VALUE), word("الشرق,الغرب|أخرى"));
    assert_eq!(said(1, field::CHOICES), word("الشرق|الشرق,الغرب"));
    assert_eq!(said(2, field::VALUE), word("a|bc|d"));
}

#[test]
fn a_field_that_is_chosen_from_comes_over_with_its_choices_and_a_clause_with_what_it_is_for() {
    let json = r#"{"type":"doc","content":[
      {"type":"paragraph","content":[
        {"type":"variable","attrs":{"id":"one","type":"single","value":"نقداً",
          "settings":{"options":["نقداً"," تحويل ","نقداً","a|b",""],"allowOther":false}}},
        {"type":"variable","attrs":{"id":"many","type":"multi","value":"red, blue,red",
          "settings":{"options":[{"label":"red"},{"value":"green"},{"label":"blue","value":"b"},7]}}},
        {"type":"variable","attrs":{"id":"other","type":"choice","value":"by hand",
          "settings":{"options":["yes","no"],"allowOther":true}}},
        {"type":"variable","attrs":{"id":"comma","type":"multi","value":"one, two",
          "settings":{"options":["one, two","three"]}}},
        {"type":"variable","attrs":{"id":"none","type":"single","value":"kept"}},
        {"type":"variable","attrs":{"id":"stray","type":"single","value":"elsewhere","settings":{"options":["here"]}}},
        {"type":"variable","attrs":{"id":"when","type":"date","value":"1448-03-30","settings":{"calendarType":"hijri"}}},
        {"type":"variable","attrs":{"id":"words","type":"text","value":"a,b","settings":{"options":["x"]}}}
      ]},
      {"type":"clause","attrs":{"id":"c1","explanation":{"type":"doc","content":[
          {"type":"paragraph","content":[{"type":"text","text":"Why it "},{"type":"text","text":"is here."}]},
          {"type":"paragraph"},
          {"type":"paragraph","content":[{"type":"text","text":" Second\tline "}]}]}},
        "content":[{"type":"clauseTitle","content":[{"type":"text","text":"Pay"}]},
                   {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"now"}]}]}]}
    ]}"#;
    let (doc, report) = made(json);
    assert!(report.left_out.is_empty(), "{:?}", report.left_out);
    let blocks = text_blocks(&doc);
    let said = |at: u64, name: &str| prop(&doc, blocks[0], at, name, false);
    // Each choice once, without the room around it or the sign that stands between two.
    assert_eq!((said(0, field::CHOICES), said(0, field::VALUE)), (word("نقداً|تحويل|ab"), word("نقداً")));
    // Choices that are things say their words; several chosen are written as this editor writes them.
    assert_eq!((said(1, field::CHOICES), said(1, field::VALUE)), (word("red|green|blue"), word("red|blue")));
    // What was written in by hand where the field lets that be is no choice: the field still lets it.
    assert_eq!((said(2, field::CHOICES), said(2, field::VALUE)), (word("yes|no"), word("by hand")));
    assert_eq!((said(2, field::OTHER), said(1, field::OTHER)), (Some(AttrValue::Bool(true)), None));
    // A choice with a comma in it is one choice.
    assert_eq!((said(3, field::CHOICES), said(3, field::VALUE)), (word("one, two|three"), word("one, two")));
    // Without choices the value stays as it was; a field of words has none.
    assert_eq!((said(4, field::CHOICES), said(4, field::VALUE)), (None, word("kept")));
    // A value that is none of the choices of a field that takes only those is one more choice.
    assert_eq!((said(5, field::CHOICES), said(5, field::VALUE)), (word("here|elsewhere"), word("elsewhere")));
    // A date says whose months it is counted in.
    assert_eq!((said(6, field::CALENDAR), said(6, field::VALUE)), (word("hijri"), word("1448-03-30")));
    assert_eq!(
        (said(7, field::CHOICES), said(7, field::VALUE), said(7, field::CALENDAR)),
        (None, word("a,b"), None)
    );
    // The clause says what it is for in one line of words.
    let title = blocks[1];
    assert_eq!(attr(&doc, title, clause::EXPLANATION), word("Why it is here. Second line"));
    doc.check().unwrap();
}

#[test]
fn a_clause_shown_without_its_title_comes_over_so() {
    let json = r#"{"type":"doc","content":[
      {"type":"clause","attrs":{"id":"quiet","isTitleHidden":true},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"Unseen"}]},
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"seen"}]}]}
      ]},
      {"type":"clause","attrs":{"id":"plain","isTitleHidden":false,"optionalValue":false},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"Title"}]},
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"body"}]}]}
      ]}
    ]}"#;
    let (doc, report) = made(json);
    assert_eq!(texts(&doc), ["seen", "Title", "body"]);
    assert_eq!(report.clauses, 2);
    let names: Vec<String> = clause::clauses(&doc).iter().map(ToString::to_string).collect();
    assert_eq!(names, ["quiet", "plain"]);
    // The title is there, with its words, and counted: the clause after it is the second.
    let members = clause::members(&doc, "quiet");
    assert_eq!(members.len(), 2);
    assert_eq!(doc.text(members[0].id()).as_deref(), Some("Unseen"));
    assert_eq!(labels(&doc), ["", "2.", ""]);
    assert_eq!(attr(&doc, members[0].id(), clause::DATA), None);
    // A clause that may not be left was not left, whatever it says of being taken.
    let plain = clause::members(&doc, "plain");
    assert_eq!(attr(&doc, plain[1].id(), clause::LEFT_OUT), None);
    doc.check().unwrap();
}

#[test]
fn two_documents_read_in_share_no_block_and_one_read_twice_is_the_same() {
    let json = |words: &str| {
        format!(
            r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{{"type":"text","text":"{words}"}}]}}]}}"#
        )
    };
    let (one, _) = made(&json("the first version"));
    let (other, _) = made(&json("the second version"));
    // Two versions the old editor stored are two documents: no block of the one is the other's,
    // so that they are never taken for two states of one document.
    assert!(text_blocks(&one).iter().all(|block| other.node(*block).is_none()));
    // The same old document read again is made of the same ids, to the byte.
    let (again, _) = made(&json("the first version"));
    assert_eq!(one.snapshot(), again.snapshot());
}

#[test]
fn the_fields_of_the_cover_are_handed_to_the_application() {
    let json = r#"{"type":"doc","attrs":{"blockVariables":[
        {"id":"on-cover","name":"Party","type":"text","surface":"cover","x":40,"y":60,"width":200,"height":24},
        {"id":"in-text","name":"Sign","type":"signature","x":10,"y":20}]},
        "content":[{"type":"paragraph","content":[{"type":"text","text":"Body"}]}]}"#;
    let (doc, report) = made(json);
    assert_eq!(report.left_out.get("a field on the cover (the cover is the application's)"), Some(&1));
    assert_eq!(texts(&doc), ["\u{FFFC}Body"], "the one of the text is in the document");
    let cover = ed_clm_import::cover_fields(json);
    assert_eq!(cover.len(), 1);
    assert_eq!(
        (cover[0]["id"].as_str(), cover[0]["x"].as_i64(), cover[0]["width"].as_i64()),
        (Some("on-cover"), Some(40), Some(200))
    );
    assert_eq!(ed_clm_import::cover_fields("no document"), Vec::<serde_json::Value>::new());
}

#[test]
fn another_wording_of_a_clause_comes_over_also_as_html_this_editor_takes() {
    // Another wording that holds blocks is kept also as this editor takes a wording: HTML with
    // its looks, its list and its field.
    let body = serde_json::json!([
        {"type":"paragraph","content":[
            {"type":"text","text":"Pay "},
            {"type":"text","text":"now","marks":[{"type":"bold"}]},
            {"type":"variable","attrs":{"id":"sum","name":"Sum","type":"text"}}]},
        {"type":"bulletList","content":[{"type":"listItem","content":[
            {"type":"paragraph","content":[{"type":"text","text":"in full"}]}]}]}
    ]);
    let html = ed_clm_import::wording_html(&body).unwrap();
    assert!(html.contains("<b>now</b>") && html.contains("<li") && html.contains("in full"), "{html}");
    assert!(
        html.contains("insert-field") && html.contains("name=s:Sum"),
        "the field goes with its wording: {html}"
    );
    assert_eq!(ed_clm_import::wording_html(&serde_json::json!([])), None);
    assert_eq!(ed_clm_import::wording_html(&serde_json::json!("words")), None);
    let clause = serde_json::json!({"type":"doc","content":[{"type":"clause","attrs":{
        "id":"c-9","groupId":"g","variantId":"v","variants":[{"id":"v2","bodyContent":body}]},
        "content":[{"type":"clauseTitle","content":[{"type":"text","text":"Title"}]},
                   {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"Body"}]}]}]}]});
    let (doc, _) = made(&clause.to_string());
    let title =
        text_blocks(&doc).into_iter().find(|block| attr(&doc, *block, clause::DATA).is_some()).unwrap();
    let Some(AttrValue::Str(kept)) = attr(&doc, title, clause::DATA) else { panic!("data") };
    let kept: serde_json::Value = serde_json::from_str(&kept).unwrap();
    assert_eq!(kept["variants"][0]["html"], serde_json::json!(html), "{kept}");
    assert_eq!(kept["variants"][0]["bodyContent"], body, "and as it was, for whoever reads the old shape");
    // And the application reads it back with the clause, when it asks for the clauses.
    let registry = ed_clm_import::registry().unwrap();
    let told = registry.ask(&Name::new(clause::CLAUSES), &doc, &ed_api::Args::new()).unwrap();
    let data: serde_json::Value = serde_json::from_str(told[0].said.str("data").unwrap()).unwrap();
    assert_eq!(data["variants"][0]["html"], serde_json::json!(html));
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
    let data = r#"{"contentHash":"abc","isDefaultVariant":true,"variantCount":2,"variants":[{"bodyContent":[],"id":"var-1"}]}"#;
    assert_eq!(attr(&doc, blocks[1], clause::DATA), word(data));
    let flags = |at: usize| {
        [clause::NUMBERED, clause::OPTIONAL, clause::ACCEPTED].map(|name| attr(&doc, blocks[at], name))
    };
    let (yes, no) = (Some(AttrValue::Bool(true)), Some(AttrValue::Bool(false)));
    assert_eq!(flags(1), [None, None, None]);
    assert_eq!(flags(5), [no.clone(), yes.clone(), no]);
    assert_eq!(flags(8), [None, yes.clone(), yes]);
    assert_eq!(flags(9), [None, None, None]);
    // The blocks of the clause that was left say so; those of a clause that was taken, or that
    // may not be left, do not.
    let left_out = |at: usize| attr(&doc, blocks[at], clause::LEFT_OUT);
    assert_eq!([left_out(6), left_out(7)], [Some(AttrValue::Bool(true)), Some(AttrValue::Bool(true))]);
    assert_eq!([left_out(5), left_out(2), left_out(9), left_out(10)], [None, None, None, None]);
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
    // Its pages end as the old pages ended: a line may stand alone at a page's foot or head.
    assert_eq!(said(&doc, document::PAGE_ENDS), word("loose"));
    assert_eq!(
        (said(&doc, document::PAGE_WIDTH), said(&doc, document::PAGE_HEIGHT)),
        (au(793.733), au(1122.533))
    );
    assert_eq!((said(&doc, document::MARGIN_TOP), said(&doc, document::MARGIN_BOTTOM)), (au(80.0), au(96.0)));
    // In a sheet that starts at the right, lines start at the right margin.
    assert_eq!((said(&doc, document::MARGIN_START), said(&doc, document::MARGIN_END)), (au(40.0), au(120.0)));
    assert!(report.left_out.is_empty());
    let (landscape, report) = made(r#"{"type":"doc","attrs":{"pageLayout":{"orientation":"landscape"}}}"#);
    assert_eq!(said(&landscape, document::PAGE_WIDTH), au(1123.0));
    assert_eq!(said(&landscape, document::PAGE_HEIGHT), au(794.0));
    assert!(report.left_out.is_empty());
    let (partial, _) =
        made(r#"{"type":"doc","attrs":{"pageLayout":{"orientation":"landscape","width":"1000px"}}}"#);
    assert_eq!(said(&partial, document::PAGE_WIDTH), au(1000.0));
    assert_eq!(said(&partial, document::PAGE_HEIGHT), au(794.0));
    let (_, report) = made(r#"{"type":"doc","attrs":{"pageLayout":{"orientation":"other"}}}"#);
    assert_eq!(report.left_out.get("the page layout's orientation"), Some(&1));
    // One sheet for the whole document: on the root, and no block starts a section of its own
    // (ADR 0068).
    let json = r#"{"type":"doc","attrs":{"pageLayout":{"width":1122.533,"height":793.733,"orientation":"landscape"}},
      "content":[{"type":"paragraph","content":[{"type":"text","text":"a"}]},{"type":"paragraph","content":[{"type":"text","text":"b"}]}]}"#;
    let (doc, _) = made(json);
    assert_eq!(said(&doc, document::PAGE_WIDTH), au(1122.533));
    let blocks = ed_api::text_nodes(&doc);
    assert_eq!(blocks.len(), 2);
    for block in blocks {
        for name in std::iter::once(document::SECTION).chain(document::settings()) {
            assert_eq!(attr(&doc, block, name), None, "{name}");
        }
    }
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
    assert_eq!(counted, [("node tableCell", 1)]);
    // A table in a cell is a table in that cell, and a row in a cell a table of one row: each block
    // of theirs is in a cell of a table that is itself in a cell of the first table.
    let table = kind_id(&Name::new(table::NODE));
    let tables_over = |block: NodeId| {
        let mut count = 0;
        let mut at = doc.parent_of(block);
        while let Some(holder) = at {
            count += usize::from(doc.node(holder).unwrap().kind() == table);
            at = doc.parent_of(holder);
        }
        count
    };
    let depths: Vec<usize> = blocks.iter().map(|block| tables_over(*block)).collect();
    assert_eq!(depths, [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1]);
    let (row_in_cell, first_of_table) = (
        doc.parent_of(doc.parent_of(blocks[10]).unwrap()),
        doc.parent_of(doc.parent_of(blocks[11]).unwrap()),
    );
    assert_ne!(row_in_cell, first_of_table, "two tables in the one cell");
    assert_eq!(first_of_table, doc.parent_of(doc.parent_of(blocks[12]).unwrap()));
    // A list item that holds text without a paragraph keeps it too.
    let item =
        format!(r#"{{"type":"bulletList","content":[{{"type":"listItem","content":[{}]}}]}}"#, text("item"));
    let (doc, report) = made(&format!(r#"{{"type":"doc","content":[{item}]}}"#));
    assert_eq!((texts(&doc), labels(&doc)), (vec!["item".to_owned()], vec!["•".to_owned()]));
    assert!(report.left_out.is_empty());
}

#[test]
fn cells_that_lay_over_others_stand_where_they_stood_and_their_columns_share_the_room() {
    let cell = |attrs: &str, text: &str| {
        format!(
            r#"{{"type":"tableCell","attrs":{{{attrs}}},"content":[{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}]}}"#
        )
    };
    let row = |cells: &[String]| format!(r#"{{"type":"tableRow","content":[{}]}}"#, cells.join(","));
    // Four columns. The old editor wrote a cell that lay over several places once, and nothing for the
    // places it lay over.
    let rows = [
        row(&[
            cell(r#""colspan":2,"colwidth":[100,60]"#, "wide"),
            cell(r#""rowspan":2,"colwidth":[80]"#, "tall"),
            cell("", "d"),
        ]),
        row(&[
            cell(r#""colwidth":[999]"#, "a"),
            cell(r#""colspan":3"#, "b"),
            cell(r#""colwidth":[40]"#, "d2"),
        ]),
        row(&[cell(r#""colspan":3,"rowspan":9"#, "block"), cell("", "d3")]),
        row(&[cell("", "last")]),
    ];
    let json = format!(r#"{{"type":"doc","content":[{{"type":"table","content":[{}]}}]}}"#, rows.join(","));
    let (doc, report) = made(&json);
    // The cells that are shown, row by row: a cell that reached down or across is written once. A cell
    // is not let run into one that comes down from above ("b" said three columns and has one), nor
    // below the last row ("block" said nine rows and has two).
    let expected = ["wide", "tall", "d", "a", "b", "d2", "block", "d3", "last"];
    assert_eq!(texts(&doc), expected);
    let blocks = text_blocks(&doc);
    let cell_of = |at: usize| doc.parent_of(blocks[at]).unwrap();
    assert!(report.left_out.is_empty());
    // A cell's `colwidth` the old page never read: its columns shared the table's room, and here too.
    let width = |at: usize| attr(&doc, cell_of(at), table::WIDTH);
    assert!((0..9).all(|at| width(at).is_none()));
    // The second column's width is on the cell the first lies over, which is there and not shown.
    let table = doc.node(doc.parent_of(cell_of(0)).unwrap()).unwrap();
    let ed_api::model::Body::Grid(grid) = table.body() else { panic!("a table") };
    let rows: Vec<_> = grid.rows().map(ed_api::model::Line::id).collect();
    let cols: Vec<_> = grid.cols().map(ed_api::model::Line::id).collect();
    assert_eq!((rows.len(), cols.len()), (4, 4));
    let under = grid.cell(rows[0], cols[1]).unwrap();
    assert!(ed_api::is_hidden(under));
    assert_eq!(under.attr(attr_key(&Name::new(table::WIDTH))), None);
    let hidden =
        |r: usize| cols.iter().filter(|col| ed_api::is_hidden(grid.cell(rows[r], **col).unwrap())).count();
    assert_eq!([hidden(0), hidden(1), hidden(2), hidden(3)], [1, 1, 2, 3]);
    // Three merged cells, each from its first row and column to its last.
    let place = |line: ed_api::model::LineId, lines: &[ed_api::model::LineId]| {
        lines.iter().position(|found| *found == line).unwrap()
    };
    let mut merged: Vec<_> = grid
        .regions()
        .map(|(_, region)| {
            (
                place(region.r1, &rows),
                place(region.c1, &cols),
                place(region.r2, &rows),
                place(region.c2, &cols),
            )
        })
        .collect();
    merged.sort_unstable();
    assert_eq!(merged, [(0, 0, 0, 1), (0, 2, 1, 2), (2, 0, 3, 2)]);
}

#[test]
fn cells_merged_the_old_editor_s_own_way_and_columns_that_say_their_share_come_over() {
    let cell = |attrs: &str, text: &str| {
        format!(
            r#"{{"type":"tableCell","attrs":{{{attrs}}},"content":[{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}]}}"#
        )
    };
    let row = |cells: &[String]| format!(r#"{{"type":"tableRow","content":[{}]}}"#, cells.join(","));
    // Three columns, three rows, every place with its cell. "wide" lies over two columns and "tall"
    // over two rows; the cells they lie over say so and are empty. "lone" says it lies under a cell
    // that is not in the table, and "odd" says it reaches without being one that does: both are cells.
    let rows = [
        row(&[
            cell(r#""rmCellId":"A","rmMergeOrigin":true,"rmColspan":2,"rmRowspan":1"#, "wide"),
            cell(r#""rmCellId":"B","rmMergedTo":"A","rmHideMode":"none""#, "hidden words"),
            cell(r#""rmCellId":"C","colwidth":[70]"#, "c"),
        ]),
        row(&[
            cell(r#""rmCellId":"D","rmMergeOrigin":true,"rmColspan":1,"rmRowspan":2"#, "tall"),
            cell(r#""rmCellId":"E""#, "e"),
            cell(r#""rmCellId":"F","rmMergedTo":"gone""#, "lone"),
        ]),
        row(&[
            cell(r#""rmCellId":"G","rmMergedTo":"D","rmHideMode":"hidden""#, ""),
            cell(r#""rmCellId":"H","rmMergeOrigin":false,"rmColspan":3"#, "odd"),
            cell(r#""rmCellId":"I","rmMergedTo":null"#, "i"),
        ]),
    ];
    let json = format!(
        r#"{{"type":"doc","content":[{{"type":"table","attrs":{{"columnSize":[50,30,20],"borderColor":"rgb(204, 0, 0)","locked":true}},"content":[{}]}},
           {{"type":"table","attrs":{{"columnSize":[50,50]}},"content":[{}]}}]}}"#,
        rows.join(","),
        row(&[cell(r#""colwidth":[100]"#, "x"), cell("", "y"), cell("", "z")])
    );
    let (doc, report) = made(&json);
    assert_eq!(texts(&doc), ["wide", "c", "tall", "e", "lone", "odd", "i", "x", "y", "z"]);
    // The old editor left a cell that another lay over empty; one that still held words is told.
    assert_eq!(report.left_out.get("the words of a cell another cell lay over"), Some(&1));
    assert_eq!(report.left_out.len(), 1, "{:?}", report.left_out);
    let blocks = text_blocks(&doc);
    let cell_of = |at: usize| doc.parent_of(blocks[at]).unwrap();
    let table = doc.node(doc.parent_of(cell_of(0)).unwrap()).unwrap();
    let ed_api::model::Body::Grid(grid) = table.body() else { panic!("a table") };
    let rows: Vec<_> = grid.rows().map(ed_api::model::Line::id).collect();
    let cols: Vec<_> = grid.cols().map(ed_api::model::Line::id).collect();
    assert_eq!((rows.len(), cols.len()), (3, 3));
    let place = |line: ed_api::model::LineId, lines: &[ed_api::model::LineId]| {
        lines.iter().position(|found| *found == line).unwrap()
    };
    let mut merged: Vec<_> = grid
        .regions()
        .map(|(_, region)| {
            (
                place(region.r1, &rows),
                place(region.c1, &cols),
                place(region.r2, &rows),
                place(region.c2, &cols),
            )
        })
        .collect();
    merged.sort_unstable();
    assert_eq!(merged, [(0, 0, 0, 1), (1, 0, 2, 0)], "one cell over two columns, one over two rows");
    // The columns are half, three tenths and a fifth of the text's room on the page, 451 points,
    // whatever a cell says of its `colwidth`, as the old page laid them out.
    let width = |row: usize, col: usize| {
        grid.cell(rows[row], cols[col]).unwrap().attr(attr_key(&Name::new(table::WIDTH))).cloned()
    };
    let room = i64::from(ed_api::base::Au::points(595 - 144).0);
    let share = |hundredths: i64| Some(AttrValue::Int((room * hundredths + 50) / 100));
    assert_eq!([width(0, 0), width(0, 1), width(0, 2)], [share(50), share(30), share(20)]);
    // The colour of its lines and that its sizes were kept come over; the other table says neither.
    assert_eq!(table.attr(attr_key(&Name::new(table::LINE_COLOR))), Some(&AttrValue::Int(0xCC00_00FF)));
    assert_eq!(table.attr(attr_key(&Name::new(table::LOCKED))), Some(&AttrValue::Bool(true)));
    let second = doc.node(doc.parent_of(cell_of(7)).unwrap()).unwrap();
    assert_eq!(second.attr(attr_key(&Name::new(table::LINE_COLOR))), None);
    assert_eq!(second.attr(attr_key(&Name::new(table::LOCKED))), None);
    // A table whose shares are not one for each column says nothing of them: its columns share alike.
    let other = |at: usize| attr(&doc, cell_of(at), table::WIDTH);
    assert_eq!([other(7), other(8), other(9)], [None, None, None]);
}

#[test]
fn text_set_side_by_side_comes_over_as_a_table_without_lines() {
    let cell = |lang: &str, text: &str| {
        format!(
            r#"{{"type":"parallelCell","attrs":{{"lang":"{lang}"}},"content":[{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}]}}"#
        )
    };
    let row = |divider: bool, ar: &str, en: &str| {
        format!(
            r#"{{"type":"parallelRow","attrs":{{"divider":{divider}}},"content":[{},{}]}}"#,
            cell("ar", ar),
            cell("en", en)
        )
    };
    let para =
        |text: &str| format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#);
    // Two rows that follow one another, a paragraph, then one row with a line between its halves.
    let json = format!(
        r#"{{"type":"doc","content":[{},{},{},{}]}}"#,
        row(false, "البند الأول", "Clause one"),
        row(false, "البند الثاني", "Clause two"),
        para("between"),
        row(true, "الختام", "Closing")
    );
    let (doc, report) = made(&json);
    assert_eq!(
        texts(&doc),
        ["البند الأول", "Clause one", "البند الثاني", "Clause two", "between", "الختام", "Closing"]
    );
    assert!(report.left_out.is_empty(), "{:?}", report.left_out);
    let blocks = text_blocks(&doc);
    let table_of = |at: usize| doc.node(doc.parent_of(doc.parent_of(blocks[at]).unwrap()).unwrap()).unwrap();
    let (first, second) = (table_of(0), table_of(5));
    assert_eq!(first.kind(), kind_id(&Name::new(table::NODE)));
    assert_eq!(first.id(), table_of(3).id(), "rows that follow one another are one table");
    assert_ne!(first.id(), second.id());
    assert_eq!(attr(&doc, first.id(), table::LINES), word(table::NO_LINES));
    assert_eq!(attr(&doc, second.id(), table::LINES), word(table::LINES_BETWEEN));
    // An ordinary table says nothing about its lines.
    let plain = r#"{"type":"doc","content":[{"type":"table","content":[{"type":"tableRow","content":[{"type":"tableCell"}]}]}]}"#;
    let (doc, _) = made(plain);
    let table = doc.parent_of(doc.parent_of(text_blocks(&doc)[0]).unwrap()).unwrap();
    assert_eq!(attr(&doc, table, table::LINES), None);
}

#[test]
fn a_row_of_languages_keeps_its_widths_parts_and_the_way_each_language_reads() {
    let cell = |lang: &str, text: &str| {
        let content = if text.is_empty() {
            r#"{"type":"paragraph"}"#.to_owned()
        } else {
            format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#)
        };
        format!(r#"{{"type":"parallelCell","attrs":{{"lang":"{lang}"}},"content":[{content}]}}"#)
    };
    let row = |attrs: &str, cells: &[String]| {
        format!(r#"{{"type":"parallelRow","attrs":{{{attrs}}},"content":[{}]}}"#, cells.join(","))
    };
    let json = format!(
        r#"{{"type":"doc","attrs":{{"dir":"rtl"}},"content":[{},{},{},{}]}}"#,
        row(r#""widths":"narrow-end""#, &[cell("ar", "أولاً"), cell("en", "")]),
        row(r#""widths":"narrow-end""#, &[cell("ar", ""), cell("en", "Second")]),
        row(r#""widths":"even""#, &[cell("ar", "ثالثاً"), cell("en", "Third")]),
        row(r#""widths":"even""#, &[cell("ar", "1"), cell("en", "2"), cell("x-c1", "")]),
    );
    let (doc, report) = made(&json);
    assert!(report.left_out.is_empty(), "{:?}", report.left_out);
    let blocks = text_blocks(&doc);
    assert_eq!(blocks.len(), 9);
    let table_of = |at: usize| doc.parent_of(doc.parent_of(blocks[at]).unwrap()).unwrap();
    // Rows of other widths, or as many columns, are tables of their own.
    assert_eq!(table_of(0), table_of(3));
    assert_ne!(table_of(3), table_of(4));
    assert_ne!(table_of(4), table_of(6));
    // A narrower end column takes a third of the line.
    let width = |at: usize| match attr(&doc, doc.parent_of(blocks[at]).unwrap(), table::WIDTH) {
        Some(AttrValue::Int(units)) => units,
        other => panic!("{other:?}"),
    };
    assert!((width(0) - 2 * width(1)).abs() <= 1, "{} {}", width(0), width(1));
    // An empty English cell, and a figure with no letters, read as their language; a custom column says nothing.
    let dir = |at: usize| attr(&doc, blocks[at], paragraph::DIRECTION);
    assert_eq!(
        [dir(1), dir(2), dir(6), dir(7), dir(8)],
        [word("ltr"), word("rtl"), word("rtl"), word("ltr"), None]
    );
    assert_eq!(dir(0), None, "the letters say it");
}

#[test]
fn a_table_of_languages_says_its_languages_part_gap_what_each_row_shows_and_each_translation() {
    let json = r#"{"type":"doc","content":[
      {"type":"parallelRow","attrs":{"section":"s-1","gap":"lg","show":"en"},"content":[
        {"type":"parallelCell","attrs":{"lang":"ar"},"content":[{"type":"paragraph","content":[{"type":"text","text":"نص"}]}]},
        {"type":"parallelCell","attrs":{"lang":"en","translatedFrom":"ar","sourceDigest":"d1","ownDigest":"d2"},"content":[{"type":"paragraph","content":[{"type":"text","text":"Text"}]}]}]},
      {"type":"parallelRow","attrs":{"section":"s-1","gap":"lg"},"content":[
        {"type":"parallelCell","attrs":{"lang":"ar"},"content":[{"type":"paragraph"}]},
        {"type":"parallelCell","attrs":{"lang":"en"},"content":[{"type":"paragraph"}]}]}]}"#;
    let (doc, report) = made(json);
    assert!(report.left_out.is_empty(), "{:?}", report.left_out);
    let blocks = text_blocks(&doc);
    assert_eq!(blocks.len(), 3);
    assert_eq!(doc.text(blocks[0]).as_deref(), Some("Text"));
    let grid = doc.parent_of(doc.parent_of(blocks[0]).unwrap()).unwrap();
    let table = doc.node(grid).unwrap();
    let (rows, cols) = ed_product_clm::table::lines(&table);
    let cell = |at: usize| ed_api::model::cell_id(grid, rows[at / 2], cols[at % 2]);
    let hidden = doc.node(cell(0)).unwrap();
    assert!(ed_api::is_hidden(&hidden));
    assert_eq!(doc.text(ed_api::text_within(&hidden)[0]).as_deref(), Some("نص"));
    assert_eq!(grid, doc.parent_of(cell(3)).unwrap());
    assert_eq!(attr(&doc, grid, languages::LANGUAGES), word("ar en"));
    assert_eq!(attr(&doc, grid, languages::PART), word("s-1"));
    assert_eq!(attr(&doc, grid, languages::GAP), word("lg"));
    let langs: Vec<_> = (0..4).map(|at| attr(&doc, cell(at), languages::LANG)).collect();
    assert_eq!(langs, [word("ar"), word("en"), word("ar"), word("en")]);
    // What a row shows is said on its first cell.
    let shows: Vec<_> = (0..4).map(|at| attr(&doc, cell(at), languages::SHOW)).collect();
    assert_eq!(shows, [word("en"), None, None, None]);
    let said = |name: &str| attr(&doc, cell(1), name);
    assert_eq!(
        [said(languages::FROM), said(languages::SOURCE_DIGEST), said(languages::OWN_DIGEST)],
        [word("ar"), word("d1"), word("d2")]
    );
    assert_eq!(attr(&doc, cell(0), languages::FROM), None);
}

#[test]
fn the_colour_behind_a_cell_where_its_content_stands_and_the_height_of_its_row_come_over() {
    let cell = |attrs: &str, text: &str| {
        format!(
            r#"{{"type":"tableCell","attrs":{{{attrs}}},"content":[{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}]}}"#
        )
    };
    let rows = [
        format!(
            r#"{{"type":"tableRow","attrs":{{"height":"31.4px","heightRule":"atLeast"}},"content":[{},{},{}]}}"#,
            cell(r##""backgroundColor":"#E2EFDA","verticalAlign":"middle""##, "green"),
            cell(r##""backgroundColor":"#FFFFFF","verticalAlign":"bottom""##, "white"),
            cell(r#""backgroundColor":"rgb(249, 250, 251)","verticalAlign":"top""#, "grey")
        ),
        format!(
            r#"{{"type":"tableRow","attrs":{{"height":null}},"content":[{},{},{}]}}"#,
            cell(r#""backgroundColor":"not a colour""#, "a"),
            cell(r#""backgroundColor":null,"verticalAlign":null"#, "b"),
            cell("", "c")
        ),
    ];
    let json = format!(r#"{{"type":"doc","content":[{{"type":"table","content":[{}]}}]}}"#, rows.join(","));
    let (doc, report) = made(&json);
    assert!(report.left_out.is_empty(), "{:?}", report.left_out);
    let blocks = text_blocks(&doc);
    let said = |at: usize, name: &str| attr(&doc, doc.parent_of(blocks[at]).unwrap(), name);
    // The white of the page is no colour to keep.
    let fills: Vec<_> = (0..6).map(|at| said(at, table::FILL)).collect();
    let (green, grey) = (Some(AttrValue::Int(0xE2EF_DAFF)), Some(AttrValue::Int(0xF9FA_FBFF)));
    assert_eq!(fills, [green, None, grey, None, None, None]);
    let stands: Vec<_> = (0..6).map(|at| said(at, table::ALIGN)).collect();
    assert_eq!(stands, [word(table::MIDDLE), word(table::BOTTOM), None, None, None, None]);
    // 31.4 pixels are 23.55 points; the row that said nothing says nothing.
    let heights: Vec<_> = (0..6).map(|at| said(at, table::HEIGHT)).collect();
    assert_eq!(heights, [Some(AttrValue::Int(1507)), None, None, None, None, None]);
}

#[test]
fn what_a_block_says_for_all_its_text_and_the_name_it_is_known_by_come_over() {
    let json = r#"{"type":"doc","content":[
      {"type":"paragraph","attrs":{"id":"LONG"},"content":[{"type":"text","text":"long name"}]},
      {"type":"paragraph","attrs":{"id":"p-1","lineHeight":1.15,"fontSize":"16px","fontFamily":"Sakkal Majalla, serif"},"content":[
        {"type":"text","text":"plain "},
        {"type":"text","text":"small","marks":[{"type":"textStyle","attrs":{"fontSize":"12px","fontFamily":"Arial"}}]},
        {"type":"text","text":" bold","marks":[{"type":"bold"}]}
      ]},
      {"type":"heading","attrs":{"id":"p-1","level":1,"lineHeight":1},"content":[{"type":"text","text":"same name"}]},
      {"type":"paragraph","attrs":{"id":"p-3","lineHeight":1.7,"fontSize":"0px","fontFamily":""},"content":[{"type":"text","text":"loose"}]},
      {"type":"paragraph","attrs":{"id":null,"lineHeight":99},"content":[{"type":"text","text":"odd"}]},
      {"type":"bulletList","content":[{"type":"listItem","content":[
        {"type":"paragraph","attrs":{"id":"p-5","lineHeight":"tall"},"content":[{"type":"text","text":"item"}]}]}]}
    ]}"#
    .replace("LONG", &"n".repeat(129));
    let json = json.as_str();
    let (doc, report) = made(json);
    assert!(report.left_out.is_empty());
    let blocks = text_blocks(&doc);
    // A line height is a share of the size of the text, as the old editor counted it; a block that
    // says none, or one that makes no sense, has its kind's own: a paragraph's, a first title's.
    let lines: Vec<_> = blocks.iter().map(|block| attr(&doc, *block, paragraph::LINE_OF_SIZE)).collect();
    let share = |thousandths: i64| Some(AttrValue::Int(thousandths));
    assert_eq!(lines, [share(1714), share(1150), share(1000), share(1700), share(1714), share(1714)]);
    assert!(blocks.iter().all(|block| attr(&doc, *block, paragraph::LINE_PERCENT).is_none()));
    let blocks = &blocks[1..];
    // The size and font of the block are those of its text, where the text says no other.
    let size = |at: u64| prop(&doc, blocks[0], at, marks::SIZE, true);
    let font = |at: u64| prop(&doc, blocks[0], at, marks::FONT, true);
    let points = |points: i32| Some(AttrValue::Int(i64::from(Au::points(points).0)));
    assert_eq!((size(0), size(6), size(12)), (points(12), points(9), points(12)));
    assert_eq!((font(0), font(6), font(12)), (word("sakkal majalla"), word("arial"), word("sakkal majalla")));
    assert_eq!(prop(&doc, blocks[0], 12, marks::BOLD, true), Some(AttrValue::Bool(true)));
    assert_eq!(prop(&doc, blocks[2], 0, marks::SIZE, true), None, "a size that is none is not said");
    assert_eq!(prop(&doc, blocks[2], 0, marks::FONT, true), None);
    // The name a block is known by goes with the first block that has it.
    let names: Vec<_> = blocks.iter().map(|block| attr(&doc, *block, paragraph::REF)).collect();
    assert_eq!(names, [word("p-1"), None, word("p-3"), None, word("p-5")]);
    assert_eq!(attr(&doc, text_blocks(&doc)[0], paragraph::REF), None, "a name too long is no name");
    assert_eq!(paragraph::find(&doc, "p-3"), Some(blocks[2]));
    assert_eq!(paragraph::find(&doc, "p-1"), Some(blocks[0]));
    assert_eq!(paragraph::find(&doc, "p-9"), None);
}

#[test]
fn fields_that_floated_over_the_page_float_from_the_first_block() {
    let fields = r#"[
      {"id":"sig-1","name":"توقيع","type":"signature","value":"","x":320,"y":450,"width":250,"height":80,
       "display":"block","settings":{"required":true},"participant_id":"1","manuallyResized":false},
      {"id":"sig-1","name":"second","type":"text","x":"left","y":-10}
    ]"#;
    let para =
        |text: &str| format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#);
    let doc_of = |attrs: &str, first: &str, after: &str| {
        format!(
            r#"{{"type":"doc","attrs":{{"blockVariables":{fields}{attrs}}},"content":[{first},{}]}}"#,
            para(after)
        )
    };
    // The old editor kept how far a field stood from the corner of its page: it floats from the
    // block that starts above that place, and lands where it stood.
    let (doc, report) = made(&doc_of("", &para("first"), "after"));
    assert_eq!(texts(&doc), ["\u{FFFC}first", "\u{FFFC}after"]);
    assert_eq!((report.fields, report.floating), (2, 2));
    let blocks = text_blocks(&doc);
    let said = |doc: &Document, block: usize, name: &str| prop(doc, text_blocks(doc)[block], 0, name, false);
    let units = |pixels: i64| Some(AttrValue::Int(pixels * 48));
    let place = (field::X, field::Y);
    assert_eq!(landed(&doc, blocks[1], 0, place, false, 250 * 48), (0, 320 * 48, 450 * 48));
    assert_eq!((said(&doc, 1, field::WIDTH), said(&doc, 1, field::KIND)), (units(250), word("signature")));
    assert_eq!((said(&doc, 1, field::FIELD), said(&doc, 1, field::PARTY)), (word("sig-1"), word("1")));
    // A place that is no number floats from the first block's corner; a name met twice is
    // replaced; the text keeps no place.
    assert_eq!((said(&doc, 0, field::X), said(&doc, 0, field::Y)), (units(0), units(-10)));
    assert_eq!(said(&doc, 0, field::FIELD), word("field-2"));
    assert_eq!(prop(&doc, blocks[0], 1, field::X, false), None);
    // Blocks that start at the right: the field lands at the same place, measured from their
    // right edge; one with no place stands at the right edge of the text, which on a sheet that
    // says nothing is 595 points less an inch each side.
    let (doc, _) = made(&doc_of("", &para("أول"), "بعد"));
    let blocks = text_blocks(&doc);
    assert_eq!(landed(&doc, blocks[1], 0, place, true, 250 * 48), (0, 320 * 48, 450 * 48));
    let room = i64::from(Au::points(595 - 144).0);
    assert_eq!(said(&doc, 0, field::X), Some(AttrValue::Int(room - i64::from(Au::points(150).0))));
    // The direction the block says counts before its letters, and the sheet the document says.
    let stated = r#"{"type":"paragraph","attrs":{"dir":"ltr"},"content":[{"type":"text","text":"أول"}]}"#;
    let (doc, _) = made(&doc_of("", stated, "after"));
    assert_eq!(landed(&doc, text_blocks(&doc)[1], 0, place, false, 250 * 48), (0, 320 * 48, 450 * 48));
    let sheet = r#","dir":"rtl","pageLayout":{"width":800,"margins":{"left":100,"right":50}}"#;
    let (doc, _) = made(&doc_of(sheet, &para("أول"), "بعد"));
    assert_eq!(landed(&doc, text_blocks(&doc)[1], 0, place, true, 250 * 48), (0, 320 * 48, 450 * 48));
    // A field far down the old pages — which stood one under another, thirty pixels apart — is
    // on the page it stood on, as far down that page; one the old editor wrote a page and its
    // shares of it for stands by those.
    let lines: Vec<String> = (0..120).map(|line| para(&format!("line {line}"))).collect();
    let far = r#"[{"id":"low","name":"Low","type":"text","x":120,"y":2500,"width":100,"height":20},
      {"id":"sent","name":"Sent","type":"text","x":1,"y":2,"width":100,"height":20,
       "settings":{"page":2,"relativeXPct":0.5,"relativeYPct":0.25}}]"#;
    let json =
        format!(r#"{{"type":"doc","attrs":{{"blockVariables":{far}}},"content":[{}]}}"#, lines.join(","));
    let (doc, _) = made(&json);
    let held: Vec<(NodeId, String)> = text_blocks(&doc)
        .into_iter()
        .filter_map(|block| match prop(&doc, block, 0, field::FIELD, false) {
            Some(AttrValue::Str(id)) => Some((block, id.to_string())),
            _ => None,
        })
        .collect();
    let of = |id: &str| held.iter().find(|(_, found)| found == id).unwrap().0;
    assert_eq!(landed(&doc, of("low"), 0, place, false, 100 * 48), (2, 120 * 48, (2500 - 2 * 1153) * 48));
    assert_eq!(landed(&doc, of("sent"), 0, place, false, 100 * 48), (1, 397 * 48, 13_476));
    // Pages that lay on their side were 794 pixels tall: the second starts 824 pixels down.
    let lying = r#"[{"id":"side","name":"Side","type":"text","x":50,"y":900,"width":100,"height":20}]"#;
    let json = format!(
        r#"{{"type":"doc","attrs":{{"blockVariables":{lying},"pageLayout":{{"orientation":"landscape","width":1123,"height":794}}}},"content":[{}]}}"#,
        lines.join(",")
    );
    let (doc, _) = made(&json);
    let block = text_blocks(&doc)
        .into_iter()
        .find(|block| prop(&doc, *block, 0, field::FIELD, false).is_some())
        .unwrap();
    assert_eq!(landed(&doc, block, 0, place, false, 100 * 48), (1, 50 * 48, 76 * 48));
    // A place in the gap under a page is that page's foot; a page the document said the height
    // of was as tall as it said, and the pages after it start where they did.
    let one = |fields: &str, layout: &str, body: &str| {
        let json =
            format!(r#"{{"type":"doc","attrs":{{"blockVariables":{fields}{layout}}},"content":[{body}]}}"#);
        let (doc, report) = made(&json);
        let block = text_blocks(&doc)
            .into_iter()
            .find(|block| prop(&doc, *block, 0, field::FIELD, false).is_some())
            .unwrap();
        (landed(&doc, block, 0, place, false, 100 * 48), report, doc, block)
    };
    let field =
        |y: i64| format!(r#"[{{"id":"f","name":"F","type":"text","x":50,"y":{y},"width":100,"height":20}}]"#);
    assert_eq!(one(&field(1140), "", &lines.join(",")).0, (0, 50 * 48, 1122 * 48));
    let short = r#","pageLayout":{"height":1056}"#;
    let many: Vec<String> = (0..300).map(|line| para(&format!("line {line}"))).collect();
    assert_eq!(one(&field(3300), short, &many.join(",")).0, (3, 50 * 48, 42 * 48));
    // A page one long paragraph fills has no block to float from: the thing is set on the page
    // before, and that is counted.
    let breaks: Vec<String> =
        (0..150).map(|_| r#"{"type":"text","text":"x"},{"type":"hardBreak"}"#.to_owned()).collect();
    let long = format!(r#"{{"type":"paragraph","content":[{}]}},{}"#, breaks.join(","), para("end"));
    let (stood, report, ..) = one(&field(1400), "", &long);
    assert_eq!(stood.0, 0, "{stood:?}");
    assert_eq!(
        report.left_out.get("a thing that floated on a page where no block starts (set on the page before)"),
        Some(&1)
    );
    // A block of a clause that may be left is passed over for the block before it.
    let clause = r#"{"type":"clause","attrs":{"id":"c-1","optional":true},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"May go"}]},
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"its words"}]}]}]}"#;
    let (_, _, doc, block) = one(&field(600), "", &format!("{},{clause}", para("stays")));
    assert_eq!(doc.text(block).unwrap(), "\u{FFFC}stays");
}

#[test]
fn pictures_kept_in_the_document_by_a_file_s_name_and_floating_over_the_page_come_over() {
    let json = r#"{"type":"doc","attrs":{"floatingImages":[
        {"id":"f1","src":"0A1B2C3D-0000-4000-8000-00000000ABCD","alt":"stamp","x":560,"y":90,"width":140,"height":60,"locked":true},
        {"id":"f2","src":"https://example.com/logo.png","x":10,"y":20},
        {"id":"f3","src":"not a picture","x":1,"y":2}
      ]},"content":[
        {"type":"paragraph","content":[
          {"type":"text","text":"a"},
          {"type":"image","attrs":{"src":"data:image/png;base64,AAAA","width":10,"height":10}},
          {"type":"image","attrs":{"src":"0a1b2c3d-0000-4000-8000-00000000abcd","width":20,"height":20}},
          {"type":"image","attrs":{"src":"0a1b2c3d-0000-4000-8000-00000000abcg"}},
          {"type":"image","attrs":{"src":"data:text/html;base64,AAAA"}}
        ]}]}"#;
    let (doc, report) = made(json);
    // Two that float, then the text and the two that stand in it.
    assert_eq!(texts(&doc), ["\u{FFFC}\u{FFFC}a\u{FFFC}\u{FFFC}"]);
    assert_eq!(report.floating, 2);
    assert_eq!(report.left_out.get("node image (an address no picture can be fetched from)"), Some(&3));
    let said = |at: u64, name: &str| prop(&doc, text_blocks(&doc)[0], at, name, false);
    let units = |pixels: i64| Some(AttrValue::Int(pixels * 48));
    let kept = "/media/0a1b2c3d-0000-4000-8000-00000000abcd";
    assert_eq!((said(0, image::IMAGE), said(0, image::ALT)), (word(kept), word("stamp")));
    // One the old editor kept from being moved is kept so; another is not.
    assert_eq!((said(0, image::LOCKED), said(1, image::LOCKED)), (Some(AttrValue::Bool(true)), None));
    let block = text_blocks(&doc)[0];
    let place = (image::X, image::Y);
    assert_eq!(
        landed(&doc, block, 0, place, false, 140 * 48),
        (0, 560 * 48, 90 * 48),
        "where it stood on its page"
    );
    assert_eq!((said(0, image::WIDTH), said(0, image::HEIGHT)), (units(140), units(60)));
    // One that said no size is three hundred pixels each way, as the old editor showed it.
    assert_eq!(said(1, image::IMAGE), word("https://example.com/logo.png"));
    assert_eq!((said(1, image::WIDTH), said(1, image::HEIGHT)), (units(300), units(300)));
    assert_eq!(landed(&doc, block, 1, place, false, 300 * 48), (0, 10 * 48, 20 * 48));
    // In the text: the picture written into the document, and the one kept under a file's name.
    assert_eq!(said(3, image::IMAGE), word("data:image/png;base64,AAAA"));
    assert_eq!((said(4, image::IMAGE), said(4, image::X)), (word(kept), None));
    // Where lines start at the right, across is from the right edge of the text.
    let (doc, _) = made(&json.replace(r#"{"type":"text","text":"a"}"#, r#"{"type":"text","text":"أ"}"#));
    assert_eq!(landed(&doc, text_blocks(&doc)[0], 0, place, true, 140 * 48), (0, 560 * 48, 90 * 48));
}

#[test]
fn what_word_set_at_the_head_and_foot_of_pages_comes_over_outside_the_text() {
    let bar = "BAR";
    let drawing = "DRAWING";
    let picture = |src: &str, at: &str| {
        format!(
            r#"{{"x":-10,"y":6.5,"src":"{src}","width":100,"height":2,"paragraphIndex":{at},"verticalRelative":"paragraph","horizontalRelative":"column"}}"#
        )
    };
    let cell = r#"{"type":"tableCell","attrs":{"borderTop":"none","borderLeft":"none","borderRight":"none","borderBottom":"none"},"content":[{"type":"paragraph","attrs":{"wordParagraphIndex":1},"content":[{"type":"text","text":"in a cell"}]}]}"#;
    let head = format!(
        r#"{{"distance":47.2,"content":[
            {{"type":"paragraph","attrs":{{"dir":"rtl","wordParagraphIndex":0}},"content":[{{"type":"text","text":"رأس الصفحة"}}]}},
            {{"type":"table","content":[{{"type":"tableRow","content":[{cell},{cell}]}}]}},
            {{"type":"paragraph","attrs":{{"wordParagraphIndex":3}},"content":[{{"type":"text","text":"Page {{{{PAGE}}}} of {{{{NUMPAGES}}}}"}}]}}
          ],"images":[{},{},{},{},{}]}}"#,
        picture(&format!("data:image/svg+xml;base64,{bar}"), "3"),
        picture(bar, "0"),
        picture("data:image/png;base64,iVBORw0KGgo=", "99"),
        picture(drawing, "3"),
        picture("https://example.com/logo.png", "null")
    );
    let json = format!(
        r#"{{"type":"doc","attrs":{{"wordPageHeader":{head},"wordPageFooter":{{"content":[],"images":[]}},"wordSections":[{{}}]}},
           "content":[{{"type":"paragraph","content":[{{"type":"text","text":"The text has {{{{PAGE}}}} as it is."}}]}}]}}"#
    )
    .replace("BAR", "PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxIDEiIHByZXNlcnZlQXNwZWN0UmF0aW89Im5vbmUiPjxyZWN0IHdpZHRoPSIxIiBoZWlnaHQ9IjEiIGZpbGw9IiMwMDdBNTEiLz48L3N2Zz4=")
    .replace("DRAWING", "PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciPjxyZWN0IHdpZHRoPSIxIiBoZWlnaHQ9IjEiIGZpbGw9IiMwMDdBNTEiLz48c2NyaXB0PmFsZXJ0KDEpPC9zY3JpcHQ+PC9zdmc+");
    let (doc, report) = made(&json);
    // The text of the document is its own block alone, and only that is counted.
    assert_eq!(texts(&doc), ["The text has {{PAGE}} as it is."]);
    assert_eq!(report.blocks, 1);
    let counted: Vec<(&str, usize)> =
        report.left_out.iter().map(|(what, count)| (what.as_str(), *count)).collect();
    assert_eq!(counted, [("a picture at the head or foot of pages (of a kind that cannot be kept)", 1)]);
    // The head: a holder that is not shown, as far from the top as Word said, with the old blocks.
    let (head, foot) = (document::story(&doc, true).unwrap(), document::story(&doc, false).unwrap());
    assert!(ed_api::is_hidden(&head) && ed_api::is_hidden(&foot));
    assert_eq!(attr(&doc, head.id(), document::STORY_EDGE), Some(AttrValue::Int(2266)));
    assert_eq!(attr(&doc, foot.id(), document::STORY_EDGE), None);
    let inside = |holder: &ed_api::model::Node| -> Vec<NodeId> {
        let ed_api::model::Body::Blocks(children) = holder.body() else { panic!("a holder of blocks") };
        children.iter().map(|child| child.node().id()).collect()
    };
    let blocks = inside(&head);
    assert_eq!(blocks.len(), 3);
    assert_eq!(inside(&foot).len(), 1, "an empty foot still holds a block");
    // The number of the page is asked for the way this editor asks; a table whose cells said they
    // have no lines is drawn without.
    assert_eq!(doc.text(blocks[2]).unwrap(), "\u{FFFC}Page {page} of {pages}");
    assert_eq!(attr(&doc, blocks[1], table::LINES), word(table::NO_LINES));
    // Pictures float from the paragraph each belonged to, or from the first when that is not known.
    assert_eq!(doc.text(blocks[0]).unwrap(), "\u{FFFC}\u{FFFC}\u{FFFC}رأس الصفحة");
    let said = |block: NodeId, at: u64, name: &str| prop(&doc, block, at, name, false);
    // A drawing of one box of one colour is that colour; a picture is kept as it is.
    assert_eq!(said(blocks[2], 0, image::IMAGE), word("fill:007A51FF"));
    let source = |at: u64| match said(blocks[0], at, image::IMAGE) {
        Some(AttrValue::Str(src)) => src.to_string(),
        other => panic!("{other:?}"),
    };
    let mut first: Vec<String> = (0..3).map(source).collect();
    first.sort();
    assert_eq!(
        first,
        ["data:image/png;base64,iVBORw0KGgo=", "fill:007A51FF", "https://example.com/logo.png"]
    );
    // Pixels become points; in a block that starts at the right, across is from the right of the text
    // area, which on a sheet that says nothing is 451 points wide.
    assert_eq!(
        (said(blocks[2], 0, image::X), said(blocks[2], 0, image::Y)),
        (Some(AttrValue::Int(-480)), Some(AttrValue::Int(312)))
    );
    assert_eq!(
        (said(blocks[2], 0, image::WIDTH), said(blocks[2], 0, image::HEIGHT)),
        (Some(AttrValue::Int(4800)), Some(AttrValue::Int(96)))
    );
    let room = i64::from(Au::points(451).0);
    assert_eq!(said(blocks[0], 0, image::X), Some(AttrValue::Int(room + 480 - 4800)));
    // A picture kept in a document can be had back as bytes.
    assert_eq!(
        ed_clm_import::picture_bytes("data:image/png;base64,iVBORw0KGgo="),
        Some(vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10])
    );
    assert_eq!(ed_clm_import::picture_bytes("https://example.com/logo.png"), None);
    assert_eq!(ed_clm_import::picture_bytes("data:image/svg+xml;base64,AAAA"), None);
}

#[test]
fn a_contract_that_is_pdf_pages_is_a_block_a_page_with_its_fields_on_them() {
    let field = |id: &str, page: &str, shares: &str| {
        format!(
            r#"{{"id":"{id}","name":"توقيع","type":"signature","x":255,"y":730,"width":250,"height":80,
                "participant_id":"5","settings":{{"page":{page},"required":true{shares}}}}}"#
        )
    };
    let shares = r#","widthPct":0.25,"heightPct":0.1,"relativeXPct":0.5,"relativeYPct":0.75"#;
    let json = format!(
        r#"{{"type":"doc","attrs":{{"blockVariables":[{},{},{},{}]}},"content":[
            {{"type":"pdfPage","attrs":{{"number":1}}}},
            {{"type":"pdfPage","attrs":{{"number":2}}}},
            {{"type":"pdfPage"}}]}}"#,
        field("on-two", "2", shares),
        field("on-three", "3", r#","widthPct":2,"heightPct":0,"relativeXPct":-1,"relativeYPct":0.5"#),
        field("no-page", "9", shares),
        field("no-place", "1", "")
    );
    let (doc, report) = made(&json);
    // Three pages: three blocks, each holding the picture of its page; the second holds a field too.
    assert_eq!(texts(&doc), ["\u{FFFC}", "\u{FFFC}\u{FFFC}", "\u{FFFC}\u{FFFC}"]);
    assert_eq!((report.blocks, report.fields, report.floating), (3, 2, 2));
    let unknown = "a field on a PDF page (its page or its place is not known)";
    assert_eq!(report.left_out.get(unknown), Some(&2));
    assert_eq!(report.left_out.len(), 1);
    let blocks = text_blocks(&doc);
    let said = |block: usize, at: u64, name: &str| prop(&doc, blocks[block], at, name, false);
    // The picture is named by the page's number and floats over a whole A4 sheet without margins.
    let units = |points: i32| Some(AttrValue::Int(i64::from(Au::points(points).0)));
    for (block, number) in [(0, 1), (1, 2), (2, 3)] {
        assert_eq!(said(block, 0, image::IMAGE), word(&format!("{}{number}", ed_clm_import::PDF_PAGE)));
        assert_eq!(said(block, 0, image::LOCKED), Some(AttrValue::Bool(true)), "a page stays where it is");
        assert_eq!((said(block, 0, image::WIDTH), said(block, 0, image::HEIGHT)), (units(595), units(842)));
        assert_eq!((said(block, 0, image::X), said(block, 0, image::Y)), (units(0), units(0)));
    }
    let root = doc.root().id();
    for name in [document::MARGIN_TOP, document::MARGIN_BOTTOM, document::MARGIN_START, document::MARGIN_END]
    {
        assert_eq!(attr(&doc, root, name), Some(AttrValue::Int(0)), "{name}");
    }
    // Every page but the first starts a page.
    let breaks: Vec<_> = blocks.iter().map(|block| attr(&doc, *block, paragraph::PAGE_BREAK)).collect();
    assert_eq!(breaks, [None, Some(AttrValue::Bool(true)), Some(AttrValue::Bool(true))]);
    // A field stands at its shares of the sheet, after the picture so that it is drawn over it.
    let share = |of: i32, share: f64| {
        #[allow(clippy::cast_possible_truncation, reason = "a share of a sheet")]
        let units = (f64::from(Au::points(of).0) * share).round() as i64;
        Some(AttrValue::Int(units))
    };
    assert_eq!(said(1, 1, field::FIELD), word("on-two"));
    assert_eq!((said(1, 1, field::X), said(1, 1, field::Y)), (share(595, 0.5), share(842, 0.75)));
    assert_eq!((said(1, 1, field::WIDTH), said(1, 1, field::HEIGHT)), (share(595, 0.25), share(842, 0.1)));
    assert_eq!(said(1, 1, field::PARTY), word("5"));
    // Shares out of range are brought into it; a size of nothing is a point.
    assert_eq!((said(2, 1, field::X), said(2, 1, field::WIDTH)), (share(595, 0.0), share(595, 1.0)));
    assert_eq!(said(2, 1, field::HEIGHT), Some(AttrValue::Int(64)));
    // The pages lay out one to a sheet.
    let registry = registry().unwrap();
    let sheet = Geometry {
        width: Au::points(595),
        height: Au::points(842),
        top: Au::points(72),
        bottom: Au::points(72),
        start: Au::points(72),
        end: Au::points(72),
        rtl: false,
    };
    let mut pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), sheet);
    pages.update(&doc);
    assert!(pages.run(usize::MAX));
    assert_eq!(pages.pages().len(), 3);
    assert_eq!((pages.geometry().top, pages.geometry().start), (Au::ZERO, Au::ZERO));
}

#[test]
fn a_field_of_dates_comes_over_with_the_way_it_writes_its_date() {
    let field = |id: &str, kind: &str, settings: &str| {
        format!(
            r#"{{"type":"variable","attrs":{{"id":"{id}","type":"{kind}","value":"2026-09-08","settings":{settings}}}}}"#
        )
    };
    let json = format!(
        r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{},{},{},{}]}}]}}"#,
        field("a", "date", r#"{"calendarType":"gregorian","dateFormat":"mm/dd/yyyy","direction":"ltr"}"#),
        field("b", "date", r#"{"calendarType":"hijri","dateFormat":"dd.mm.yyyy","direction":"rtl"}"#),
        field("c", "date", "{}"),
        field("d", "text", r#"{"dateFormat":"yyyy-mm-dd","direction":"ltr"}"#)
    );
    let (doc, _) = made(&json);
    let block = text_blocks(&doc)[0];
    let said = |at: u64, name: &str| prop(&doc, block, at, name, false);
    assert_eq!((said(0, field::FORMAT), said(0, field::DIRECTION)), (word("mm/dd/yyyy"), word("ltr")));
    // An order nobody knows is not said, and from the right is what a field writes without saying.
    assert_eq!((said(1, field::FORMAT), said(1, field::DIRECTION)), (None, None));
    assert_eq!((said(2, field::FORMAT), said(2, field::DIRECTION)), (None, None));
    // Only a field of dates writes a date.
    assert_eq!((said(3, field::FORMAT), said(3, field::DIRECTION)), (None, None));
}

#[test]
fn a_field_comes_over_with_its_look_its_file_s_name_and_whether_it_must_be_filled() {
    let field = |id: &str, kind: &str, settings: &str| {
        format!(
            r#"{{"type":"variable","attrs":{{"id":"{id}","type":"{kind}","value":"v","settings":{settings}}}}}"#
        )
    };
    let json = format!(
        r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{},{},{},{}]}}]}}"#,
        field(
            "a",
            "attachment",
            r##"{"required":true,"attachmentFileName":"deed\u0007.pdf","color":"#ff0000","fontSize":"12pt","fontFamily":"Arial, sans-serif","fontWeight":"bold","fontStyle":"italic","textDecoration":"underline"}"##
        ),
        field(
            "b",
            "text",
            r#"{"required":"true","attachmentFileName":"other.pdf","fontWeight":"normal","fontStyle":"normal","textDecoration":"none","color":"none","fontSize":"big"}"#
        ),
        field("c", "text", r#"{"required":false}"#),
        field("d", "signature", "null")
    );
    let (doc, _) = made(&json);
    let block = text_blocks(&doc)[0];
    let said = |at: u64, name: &str| prop(&doc, block, at, name, false);
    let look = |at: u64, name: &str| prop(&doc, block, at, name, true);
    let yes = Some(AttrValue::Bool(true));
    assert_eq!((said(0, field::SHOWN), said(0, field::REQUIRED)), (word("deed.pdf"), yes.clone()));
    assert_eq!(look(0, marks::COLOR), Some(AttrValue::Int(0xFF00_00FF)));
    assert_eq!(look(0, marks::SIZE), Some(AttrValue::Int(12 * 64)));
    assert_eq!(look(0, marks::FONT), word("arial"));
    assert_eq!(
        (look(0, marks::BOLD), look(0, marks::ITALIC), look(0, marks::UNDERLINE)),
        (yes.clone(), yes.clone(), yes)
    );
    // Only a field of files shows a file's name; only yes is yes; a plain look says nothing.
    for at in 1..4 {
        assert_eq!((said(at, field::SHOWN), said(at, field::REQUIRED)), (None, None), "{at}");
        for name in [marks::COLOR, marks::SIZE, marks::FONT, marks::BOLD, marks::ITALIC, marks::UNDERLINE] {
            assert_eq!(look(at, name), None, "{at} {name}");
        }
    }
    assert_eq!(field::waiting(&doc), Vec::<Arc<str>>::new(), "all four are filled");
}

#[test]
fn a_field_of_the_cover_is_left_to_the_application_and_told() {
    let field = |id: &str, more: &str| {
        format!(r#"{{"id":"{id}","name":"Party","type":"text","x":40,"y":60,"width":120,"height":30{more}}}"#)
    };
    let json = format!(
        r#"{{"type":"doc","attrs":{{"blockVariables":[{},{}]}},"content":[
            {{"type":"paragraph","content":[{{"type":"text","text":"words"}}]}}]}}"#,
        field("on-cover", r#","surface":"cover""#),
        field("on-page", "")
    );
    let (doc, report) = made(&json);
    // The field of the page floats in the document; the cover's is not in it, and that is told.
    assert_eq!(texts(&doc), ["\u{FFFC}words"]);
    assert_eq!((report.fields, report.floating), (1, 1));
    assert_eq!(report.left_out.get("a field on the cover (the cover is the application's)"), Some(&1));
    assert_eq!(report.left_out.len(), 1);
}

#[test]
fn the_side_the_pages_start_at_is_what_the_document_says_or_shows() {
    let table = |dir: &str| {
        format!(
            r#"{{"type":"table","attrs":{{"dir":{dir}}},"content":[{{"type":"tableRow","content":[
                {{"type":"tableCell","content":[{{"type":"paragraph","content":[{{"type":"text","text":"c"}}]}}]}}]}}]}}"#
        )
    };
    let words =
        |text: &str| format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#);
    let side = |attrs: &str, blocks: &[String]| {
        let json = format!(r#"{{"type":"doc"{attrs},"content":[{}]}}"#, blocks.join(","));
        let (doc, report) = made(&json);
        let rtl = attr(&doc, doc.root().id(), document::PAGE_DIRECTION) == word("rtl");
        assert!(report.left_out.is_empty(), "{:?}", report.left_out);
        // The tables that say they start at the other side than the page, by their place among the blocks.
        let ed_api::model::Body::Blocks(children) = doc.root().body() else { panic!("blocks") };
        let others: Vec<usize> = children
            .iter()
            .map(ed_api::model::Child::node)
            .enumerate()
            .filter(|(_, child)| attr(&doc, child.id(), table::SIDE) == word(table::OTHER))
            .map(|(at, _)| at)
            .collect();
        (rtl, others)
    };
    let (rtl, ltr, none) = (table(r#""rtl""#), table(r#""ltr""#), table("null"));
    // What the document says stands, whatever is in it; a table that says the other side starts there.
    assert_eq!(side(r#","attrs":{"dir":"rtl"}"#, &[words("plain")]), (true, vec![]));
    assert_eq!(side(r#","attrs":{"dir":"ltr"}"#, &[words("عقد"), rtl.clone()]), (false, vec![1]));
    assert_eq!(side(r#","attrs":{"dir":"rtl"}"#, &[ltr.clone(), rtl.clone()]), (true, vec![0]));
    // A document that says nothing starts where its tables say, where they agree.
    assert_eq!(side("", &[words("plain"), rtl.clone(), none.clone()]), (true, vec![]));
    assert_eq!(side(r#","attrs":{}"#, &[words("عقد"), ltr.clone()]), (false, vec![]));
    // Where they do not, or say nothing, where its first letter reads from.
    assert_eq!(side("", &[words("12 عقد"), rtl.clone(), ltr.clone()]), (true, vec![2]));
    assert_eq!(side("", &[words("deal"), rtl, ltr]), (false, vec![1]));
    assert_eq!(side("", &[none.clone(), words("عقد")]), (false, vec![]), "the first letter is the cell's");
    assert_eq!(side("", &[words("عقد"), none]), (true, vec![]));
    assert_eq!(side("", &[words("12 ...")]), (false, vec![]));
}

#[test]
fn blocks_stand_and_are_set_as_the_old_style_sheet_had_them() {
    let words = |kind: &str, attrs: &str, text: &str| {
        format!(r#"{{"type":"{kind}","attrs":{{{attrs}}},"content":[{{"type":"text","text":"{text}"}}]}}"#)
    };
    let p = |text: &str| words("paragraph", "", text);
    let h = |level: u8, text: &str| words("heading", &format!(r#""level":{level}"#), text);
    let cell = format!(r#"{{"type":"tableCell","content":[{},{}]}}"#, p("c1"), p("c2"));
    let table = format!(r#"{{"type":"table","content":[{{"type":"tableRow","content":[{cell}]}}]}}"#);
    let clause = |title: &str, body: &str| {
        format!(
            r#"{{"type":"clause","attrs":{{"id":"{title}"}},"content":[
                {{"type":"clauseTitle","content":[{{"type":"text","text":"{title}"}}]}},
                {{"type":"clauseBody","content":[{},{}]}}]}}"#,
            p(body),
            p("more")
        )
    };
    let list = format!(
        r#"{{"type":"bulletList","content":[{{"type":"listItem","content":[{}]}},{{"type":"listItem","content":[{}]}}]}}"#,
        p("i1"),
        p("i2")
    );
    let blocks = [
        h(1, "one"),
        p("a"),
        p("b"),
        h(2, "two"),
        p("c"),
        h(3, "three"),
        h(2, "after three"),
        table,
        p("d"),
        clause("k1", "body one"),
        clause("k2", "body two"),
        p("e"),
        list,
        p("f"),
        r#"{"type":"horizontalRule"}"#.to_owned(),
        p("g"),
    ];
    let (doc, _) = made(&format!(r#"{{"type":"doc","content":[{}]}}"#, blocks.join(",")));
    let all = text_blocks(&doc);
    let pixels = |value: Option<AttrValue>| match value {
        Some(AttrValue::Int(units)) => units / 48,
        _ => -1,
    };
    let told: Vec<(String, i64, i64, i64, i64)> = all
        .iter()
        .map(|block| {
            let said = |name: &str| pixels(attr(&doc, *block, name));
            let share = match attr(&doc, *block, paragraph::LINE_OF_SIZE) {
                Some(AttrValue::Int(share)) => share,
                _ => -1,
            };
            (
                doc.text(*block).unwrap(),
                said(paragraph::SPACE_BEFORE),
                said(paragraph::TEXT_SIZE),
                share,
                said(paragraph::LINE_LEAST),
            )
        })
        .collect();
    let line = |text: &str, above: i64, size: i64, share: i64, least: i64| {
        (text.to_owned(), above, size, share, least)
    };
    // Each: how far under what is before it, in the old editor's pixels (none said where it is
    // none, but for a kind that has room of its own here); its text's size; its lines' share of
    // that; the least a line is tall.
    let expected = [
        line("one", 0, 30, 1200, 36),
        line("a", 24, 14, 1714, 24),
        line("b", 16, 14, 1714, 24),
        line("two", 32, 20, 1400, 28),
        line("c", 16, 14, 1714, 24),
        line("three", 28, 18, 1556, 28),
        line("after three", 8, 20, 1400, 28),
        line("c1", -1, 12, 1500, 18),
        line("c2", 16, 12, 1500, 18),
        line("d", 16, 14, 1714, 24),
        line("k1", 28, 20, 1400, 28),
        line("body one", -1, 14, 1714, 24),
        line("more", 16, 14, 1714, 24),
        line("k2", 57, 20, 1400, 28),
        line("body two", -1, 14, 1714, 24),
        line("more", 16, 14, 1714, 24),
        line("e", 49, 14, 1714, 24),
        line("i1", 16, 14, 1714, 24),
        line("i2", 16, 14, 1714, 24),
        line("f", 16, 14, 1714, 24),
        line("", 40, 14, 1714, 24),
        line("g", 40, 14, 1714, 24),
    ];
    assert_eq!(told, expected);
    // A title is not bold unless its text said so, and has no room of its own under it.
    assert_eq!(prop(&doc, all[0], 0, marks::BOLD, true), Some(AttrValue::Bool(false)));
    assert_eq!(attr(&doc, all[0], paragraph::SPACE_AFTER), Some(AttrValue::Int(0)));
    assert_eq!(prop(&doc, all[10], 0, marks::BOLD, true), Some(AttrValue::Bool(false)));
    assert_eq!(attr(&doc, all[10], paragraph::SPACE_AFTER), None);
    assert_eq!(prop(&doc, all[1], 0, marks::BOLD, true), None);
}

#[test]
fn rows_split_off_a_tall_cell_go_back_under_their_row_and_text_may_say_how_tall_its_lines_are() {
    let cell = |text: &str| {
        format!(
            r#"{{"type":"tableCell","content":[{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}]}}"#
        )
    };
    let row = |attrs: &str, cells: &[&str]| {
        let cells: Vec<String> = cells.iter().map(|text| cell(text)).collect();
        format!(r#"{{"type":"tableRow","attrs":{attrs},"content":[{}]}}"#, cells.join(","))
    };
    let json = format!(
        r#"{{"type":"doc","content":[
          {{"type":"paragraph","content":[
            {{"type":"text","text":"tall ","marks":[{{"type":"textStyle","attrs":{{"lineHeight":"2"}}}}]}},
            {{"type":"text","text":"taller","marks":[{{"type":"textStyle","attrs":{{"lineHeight":2.5}}}}]}},
            {{"type":"text","text":" none","marks":[{{"type":"textStyle","attrs":{{"lineHeight":""}}}}]}}]}},
          {{"type":"paragraph","attrs":{{"lineHeight":1.2}},"content":[
            {{"type":"text","text":"its own","marks":[{{"type":"textStyle","attrs":{{"lineHeight":"3"}}}}]}}]}},
          {{"type":"table","content":[{},{},{},{},{}]}}
        ]}}"#,
        row(r#"{"rmRowId":"r-1"}"#, &["a", "b"]),
        row(r#"{"rmLinkedTo":"r-1"}"#, &["a2", "b2"]),
        row(r#"{"rmLinkedTo":"r-1"}"#, &["a3", "b3"]),
        row(r#"{"rmLinkedTo":"gone"}"#, &["c", "d"]),
        row(r#"{"rmLinkedTo":"r-1"}"#, &["alone"]),
    );
    let (doc, report) = made(&json);
    assert!(report.left_out.is_empty(), "{:?}", report.left_out);
    assert_eq!(report.joined_rows, 2);
    let blocks = text_blocks(&doc);
    let lines: Vec<_> =
        blocks.iter().take(2).map(|block| attr(&doc, *block, paragraph::LINE_OF_SIZE)).collect();
    assert_eq!(lines, [Some(AttrValue::Int(2500)), Some(AttrValue::Int(1200))]);
    // The words of the rows that were split off stand under those of their row, cell by cell; a
    // row whose row is gone, and one that has other cells than its row, stay rows of their own.
    assert_eq!(
        texts(&doc)[2..],
        ["a", "a2", "a3", "b", "b2", "b3", "c", "d", "alone", ""].map(str::to_owned),
        "{:?}",
        texts(&doc)
    );
}

#[test]
fn a_contract_that_is_pdf_pages_of_another_size_is_set_on_a_sheet_of_that_size() {
    let field = r#"{"id":"sign","name":"Sign","type":"signature","settings":{"page":1,"widthPct":0.25,"heightPct":0.1,"relativeXPct":0.5,"relativeYPct":0.75}}"#;
    let json = |sheet: &str| {
        format!(
            r#"{{"type":"doc","attrs":{{"blockVariables":[{field}]{sheet}}},"content":[{{"type":"pdfPage","attrs":{{"number":1}}}}]}}"#
        )
    };
    let read = |sheet: &str| {
        let (doc, _) = made(&json(sheet));
        let root = doc.root().id();
        let block = text_blocks(&doc)[0];
        let int = |value: Option<AttrValue>| match value {
            Some(AttrValue::Int(units)) => Some(units),
            _ => None,
        };
        (
            (int(attr(&doc, root, document::PAGE_WIDTH)), int(attr(&doc, root, document::PAGE_HEIGHT))),
            (int(prop(&doc, block, 0, image::WIDTH, false)), int(prop(&doc, block, 0, image::HEIGHT, false))),
            (int(prop(&doc, block, 1, field::X, false)), int(prop(&doc, block, 1, field::WIDTH, false))),
        )
    };
    // A sheet of the letter size, as the application says it from the file's pages.
    let letter = read(r#","pdfSheet":{"width":612,"height":792}"#);
    assert_eq!(letter.0, (Some(612 * 64), Some(792 * 64)));
    assert_eq!(letter.1, (Some(612 * 64), Some(792 * 64)), "the page's picture covers the sheet");
    assert_eq!(letter.2, (Some(306 * 64), Some(153 * 64)), "shares of that sheet");
    // None said, or what is no size of a sheet: A4, and the document says no size of its own.
    for sheet in [
        "",
        r#","pdfSheet":{"width":612}"#,
        r#","pdfSheet":{"width":5,"height":792}"#,
        r#","pdfSheet":"letter""#,
    ] {
        let usual = read(sheet);
        assert_eq!(usual.0, (None, None), "{sheet}");
        assert_eq!(usual.1, (Some(595 * 64), Some(842 * 64)), "{sheet}");
    }
    // A page that is not as the sheet is — one that lies on its side — is a section of its own
    // size, its picture over the whole of it, and its field stands at its shares of that page
    // (ADR 0068).
    let lying = read(r#","pdfSheets":[{"width":842,"height":595}]"#);
    assert_eq!(lying.0, (None, None), "the document's own sheet is as it was");
    assert_eq!(lying.1, (Some(842 * 64), Some(595 * 64)));
    assert_eq!(lying.2, (Some(421 * 64), Some(842 * 16)), "half across the page, a quarter of it wide");
    let (doc, _) = made(&json(r#","pdfSheets":[{"width":842,"height":595}]"#));
    let block = text_blocks(&doc)[0];
    assert_eq!(attr(&doc, block, document::SECTION), Some(AttrValue::Bool(true)));
    assert_eq!(attr(&doc, block, document::PAGE_WIDTH), Some(AttrValue::Int(842 * 64)));
    // The page after one of its own size starts a section again, on the document's sheet.
    let two = r#"{"type":"doc","attrs":{"pdfSheets":[{"width":842,"height":595},{"width":595,"height":842}]},"content":[{"type":"pdfPage","attrs":{"number":1}},{"type":"pdfPage","attrs":{"number":2}}]}"#;
    let (doc, _) = made(two);
    let blocks = text_blocks(&doc);
    assert_eq!(attr(&doc, blocks[1], document::SECTION), Some(AttrValue::Bool(true)));
    assert_eq!(attr(&doc, blocks[1], document::PAGE_WIDTH), None);
    assert_eq!(read(r#","pdfSheets":[{"width":595,"height":842,"rotation":270}]"#), lying);
    assert_eq!(read(r#","pdfSheets":[{"width":5,"height":595}]"#).1, (Some(595 * 64), Some(842 * 64)));
}

#[test]
fn a_picture_among_the_blocks_floats_where_it_said_or_stands_in_a_paragraph_set_as_it_says() {
    let json = r#"{"type":"doc","content":[
        {"type":"paragraph","content":[{"type":"text","text":"first"}]},
        {"type":"image","attrs":{"src":"/media/1/a.png","width":100,"height":50,"textAlign":"center","dir":"rtl","lineHeight":2}},
        {"type":"image","attrs":{"src":"/media/1/b.png","floating":false,"align":"right","x":40,"y":80}},
        {"type":"image","attrs":{"src":"/media/1/c.png","floating":true}},
        {"type":"image","attrs":{"src":"/media/1/d.png","x":40,"y":-80,"width":200,"height":100}},
        {"type":"paragraph","content":[{"type":"text","text":"last"}]}]}"#;
    let (doc, report) = made(json);
    // Two stand in paragraphs of their own, where they stood; two float from the first block.
    assert_eq!(texts(&doc), ["\u{FFFC}\u{FFFC}first", "\u{FFFC}", "\u{FFFC}", "last"]);
    assert_eq!(report.floating, 2);
    assert_eq!(report.left_out.len(), 0, "{:?}", report.left_out);
    let blocks = text_blocks(&doc);
    let said = |block: usize, at: u64, name: &str| prop(&doc, blocks[block], at, name, false);
    assert_eq!(said(1, 0, image::IMAGE), word("/media/1/a.png"));
    assert_eq!(attr(&doc, blocks[1], paragraph::ALIGN), word("center"));
    assert_eq!(attr(&doc, blocks[1], paragraph::DIRECTION), word("rtl"));
    assert!(attr(&doc, blocks[1], paragraph::LINE_OF_SIZE).is_some());
    assert_eq!((said(1, 0, image::X), said(1, 0, image::Y)), (None, None));
    // The older `align` is where its paragraph's lines stand: right, in a block read from the left.
    assert_eq!(said(2, 0, image::IMAGE), word("/media/1/b.png"));
    assert_eq!(attr(&doc, blocks[2], paragraph::ALIGN), word("end"));
    assert_eq!((said(2, 0, image::X), said(2, 0, image::Y)), (None, None), "it says it does not float");
    // Floating: at its place in pixels as points, never above or before the page's corner; one
    // that says no size is three hundred pixels each way.
    let units = |pixels: i64| Some(AttrValue::Int(pixels * 48));
    assert_eq!(said(0, 0, image::IMAGE), word("/media/1/c.png"));
    assert_eq!((said(0, 0, image::X), said(0, 0, image::Y)), (units(0), units(0)));
    assert_eq!((said(0, 0, image::WIDTH), said(0, 0, image::HEIGHT)), (units(300), units(300)));
    assert_eq!(said(0, 1, image::IMAGE), word("/media/1/d.png"));
    assert_eq!((said(0, 1, image::X), said(0, 1, image::Y)), (units(40), units(0)));
    assert_eq!((said(0, 1, image::WIDTH), said(0, 1, image::HEIGHT)), (units(200), units(100)));
}

#[test]
fn a_field_in_the_text_that_said_it_stood_over_the_page_floats_there() {
    let json = r#"{"type":"doc","attrs":{"blockVariables":[{"id":"later","name":"Later","type":"text","x":10,"y":20}]},"content":[
        {"type":"paragraph","content":[
            {"type":"text","text":"Signed "},
            {"type":"variable","attrs":{"id":"old","name":"Sign","type":"signature","display":"block","x":100,"y":200,"width":250,"height":80}},
            {"type":"variable","attrs":{"id":"line","name":"Name","type":"text","display":"inline","x":5,"y":5}},
            {"type":"variable","attrs":{"id":"nowhere","name":"Where","type":"text","display":"block"}},
            {"type":"text","text":" here"}]}]}"#;
    let (doc, report) = made(json);
    // Two float from the first block — the later shape's, then the older one's; two stand in the line.
    assert_eq!(texts(&doc), ["\u{FFFC}\u{FFFC}Signed \u{FFFC}\u{FFFC} here"]);
    assert_eq!((report.fields, report.floating), (4, 2));
    let block = text_blocks(&doc)[0];
    let said = |at: u64, name: &str| prop(&doc, block, at, name, false);
    let units = |pixels: i64| Some(AttrValue::Int(pixels * 48));
    assert_eq!(said(0, field::FIELD), word("later"));
    assert_eq!(said(1, field::FIELD), word("old"));
    assert_eq!((said(1, field::X), said(1, field::Y)), (units(100), units(200)));
    assert_eq!((said(1, field::WIDTH), said(1, field::HEIGHT)), (units(250), units(80)));
    // One that said it stands in the line, and one that said no place, stand in the line.
    assert_eq!((said(9, field::FIELD), said(9, field::X)), (word("line"), None));
    assert_eq!((said(10, field::FIELD), said(10, field::X)), (word("nowhere"), None));
    // At the head of pages such a field stays in its line: nothing of the head floats from the text.
    let json = r#"{"type":"doc","attrs":{"wordPageHeader":{"content":[{"type":"paragraph","content":[
            {"type":"text","text":"Head "},
            {"type":"variable","attrs":{"id":"top","name":"Top","type":"text","display":"block","x":100,"y":200}}]}],"images":[]}},
        "content":[{"type":"paragraph","content":[{"type":"text","text":"Body"}]}]}"#;
    let (doc, report) = made(json);
    assert_eq!((texts(&doc), report.floating), (vec!["Body".to_owned()], 0));
    let ed_api::model::Body::Blocks(head) = document::story(&doc, true).unwrap().body().clone() else {
        panic!("a holder of blocks")
    };
    let head = head.iter().next().unwrap().node().id();
    assert_eq!(doc.text(head).unwrap(), "Head \u{FFFC}", "the field is in the head's line still");
}

/// A clause that was left is left with everything in its body: the text in the cells of its
/// tables and a clause inside it are marked as left and its titles are not counted — until the
/// outer clause is taken after all, when the inner one says of itself again.
#[test]
fn what_stands_in_a_clause_that_was_left_is_left_with_it() {
    let json = r#"{"type":"doc","content":[
      {"type":"clause","attrs":{"id":"outer","optional":true,"optionalValue":false},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"Outer"}]},
        {"type":"clauseBody","content":[
          {"type":"paragraph","content":[{"type":"text","text":"outer words"}]},
          {"type":"table","content":[{"type":"tableRow","content":[
            {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"cell"}]}]}]}]},
          {"type":"clause","attrs":{"id":"inner","optional":true,"optionalValue":true},"content":[
            {"type":"clauseTitle","content":[{"type":"text","text":"Inner"}]},
            {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"inner words"}]}]}]},
          {"type":"table","content":[{"type":"tableRow","content":[
            {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"last cell"}]}]}]}]}
        ]}]},
      {"type":"clause","attrs":{"id":"next"},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"Next"}]},
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"next words"}]}]}]}
    ]}"#;
    let (doc, _) = made(json);
    assert_eq!(
        texts(&doc),
        ["Outer", "outer words", "cell", "Inner", "inner words", "last cell", "Next", "next words"]
    );
    let registry = registry().unwrap();
    let marked = |doc: &Document| -> Vec<bool> {
        let left = |block: &NodeId| attr(doc, *block, clause::LEFT_OUT) == Some(AttrValue::Bool(true));
        text_blocks(doc).iter().map(left).collect()
    };
    let numbers = |doc: &Document| -> Vec<String> {
        let labels = registry.layouts().labels(doc);
        text_blocks(doc)
            .iter()
            .map(|node| labels.get(node).map_or(String::new(), ToString::to_string))
            .collect()
    };
    // Everything under the outer title is marked; neither it nor the inner title is counted.
    assert_eq!(marked(&doc), [false, true, true, true, true, true, false, false]);
    assert_eq!(numbers(&doc), ["", "", "", "", "", "", "1.", ""]);
    // Both tables say the outer clause, and the whole body is what a view folds of it.
    let body = clause::body(&doc, "outer");
    let said: Vec<Option<&str>> = body
        .iter()
        .map(|node| {
            doc.node(*node)
                .unwrap()
                .attr(attr_key(&Name::new(clause::CLAUSE)))
                .and_then(|value| match value {
                    AttrValue::Str(name) => Some(&**name),
                    _ => None,
                })
                .map(|name| if name == "outer" { "outer" } else { "inner" })
        })
        .collect();
    assert_eq!(said, [Some("outer"), Some("outer"), Some("inner"), Some("inner"), Some("outer")]);
    let run = |doc: &Document, name: &str, args: ed_api::Args| -> Document {
        let actor = ed_api::base::ActorId::new(77);
        let mut tx = ed_api::Tx::new(registry.schema(), &[], actor, doc, 1, None, None).within(&registry);
        assert_eq!(tx.run(name, &args), Ok(ed_api::Applied::Yes), "{name}");
        tx.doc().clone()
    };
    let about = |id: &str| ed_api::Args::new().with("id", AttrValue::Str(Arc::from(id)));
    // The outer clause taken after all: nothing is marked, and both titles are counted.
    let taken = run(&doc, clause::SET_CLAUSE, about("outer").with("accepted", AttrValue::Bool(true)));
    assert_eq!(marked(&taken), [false; 8]);
    assert_eq!(numbers(&taken), ["1.", "", "", "2.", "", "", "3.", ""]);
    // Left again, everything in it is marked as before, the inner clause though it was taken.
    let again = run(&taken, clause::SET_CLAUSE, about("outer").with("accepted", AttrValue::Bool(false)));
    assert_eq!((marked(&again), numbers(&again)), (marked(&doc), numbers(&doc)));
    // The inner one left while the outer is taken: its own words only; and when the outer is
    // left again and then made plain blocks, the inner clause is as it says of itself.
    let inner = run(&taken, clause::SET_CLAUSE, about("inner").with("accepted", AttrValue::Bool(false)));
    assert_eq!(marked(&inner), [false, false, false, false, true, false, false, false]);
    let both = run(&inner, clause::SET_CLAUSE, about("outer").with("accepted", AttrValue::Bool(false)));
    assert_eq!(marked(&both), [false, true, true, true, true, true, false, false]);
    let plain = run(&both, clause::UNWRAP_CLAUSE, about("outer"));
    assert_eq!(marked(&plain), [false, false, false, false, true, false, false, false]);
    assert_eq!(clause::clauses(&plain), [Arc::from("inner"), Arc::from("next")]);
    // Taken out, the outer clause goes with its tables and the clause inside it.
    let gone = run(&doc, clause::REMOVE_CLAUSE, about("outer"));
    assert_eq!(texts(&gone), ["Next", "next words"]);
    gone.check().unwrap();
}

#[test]
fn a_clause_and_its_translations_beside_it_have_one_number() {
    let clause = |id: &str, title: &str| {
        format!(
            r#"{{"type":"clause","attrs":{{"id":"{id}","ordered":true}},"content":[{{"type":"clauseTitle","content":[{{"type":"text","text":"{title}"}}]}},{{"type":"clauseBody","content":[{{"type":"paragraph","content":[{{"type":"text","text":"{title} body"}}]}}]}}]}}"#
        )
    };
    let cell = |lang: &str, inner: &str| {
        format!(r#"{{"type":"parallelCell","attrs":{{"lang":"{lang}"}},"content":[{inner}]}}"#)
    };
    let row = |ar: &str, en: &str| {
        format!(r#"{{"type":"parallelRow","content":[{},{}]}}"#, cell("ar", ar), cell("en", en))
    };
    let json = format!(
        r#"{{"type":"doc","content":[{},{},{},{}]}}"#,
        clause("c0", "Before"),
        row(&format!("{},{}", clause("a1", "AR one"), clause("a2", "AR two")), &clause("e1", "EN one")),
        row(&clause("a3", "AR three"), &clause("e3", "EN three")),
        clause("c9", "After")
    );
    let (doc, report) = made(&json);
    assert!(report.left_out.is_empty(), "{:?}", report.left_out);
    let labels = registry().unwrap().layouts().labels(&doc);
    let numbered: Vec<(String, String)> = text_blocks(&doc)
        .into_iter()
        .filter_map(|block| Some((doc.text(block).unwrap(), labels.get(&block)?.to_string())))
        .collect();
    let expected = [
        ("Before", "1."),
        ("AR one", "2."),
        ("AR two", "3."),
        ("EN one", "2."),
        ("AR three", "4."),
        ("EN three", "4."),
        ("After", "5."),
    ];
    let expected: Vec<(String, String)> =
        expected.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect();
    assert_eq!(numbered, expected);
}

#[test]
fn labels_do_not_recount_all_preceding_tables_for_each_parallel_row() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let row = r#"{"type":"parallelRow","content":[{"type":"parallelCell","attrs":{"lang":"en"},"content":[{"type":"paragraph"}]},{"type":"parallelCell","attrs":{"lang":"ar"},"content":[{"type":"paragraph"}]}]}"#;
    let children = [row; 12].join(",");
    let (doc, _) = made(&format!(r#"{{"type":"doc","content":[{children}]}}"#));
    let mut layouts = registry().unwrap().layouts().as_ref().clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&calls);
    layouts.label(Arc::new(move |nodes| {
        count.fetch_add(1, Ordering::Relaxed);
        vec![Some(Arc::from("label")); nodes.len()]
    }));
    let labels = layouts.labels(&doc);
    assert_eq!(labels.len(), 24);
    assert_eq!(calls.load(Ordering::Relaxed), 25, "one labelling per cell and one for the holder");
}

#[test]
fn only_fields_in_a_declared_bottom_margin_take_page_coordinates() {
    let (doc, report) = made(
        r#"{"type":"doc","attrs":{"dir":"rtl","pageLayout":{"width":800,"height":1100,"margins":{"bottom":140}},"blockVariables":[{"id":"sig","type":"signature","name":"Sign","x":150,"y":975,"width":120,"height":45},{"id":"inline","type":"text","name":"Buyer","x":150,"y":400}]},"content":[{"type":"paragraph","content":[{"type":"text","text":"اتفاق"}]}]}"#,
    );
    assert!(report.left_out.is_empty());
    let block = text_blocks(&doc)[0];
    assert_eq!(prop(&doc, block, 0, field::PAGE_RELATIVE, false), Some(AttrValue::Bool(true)));
    assert_eq!(prop(&doc, block, 0, field::X, false), Some(AttrValue::Int(150 * 48)));
    assert_eq!(prop(&doc, block, 0, field::Y, false), Some(AttrValue::Int(975 * 48)));
    assert_eq!(prop(&doc, block, 1, field::PAGE_RELATIVE, false), None);
}
