//! Documents written out as the old editor stored them, and read in again.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::print_stdout,
    reason = "test code"
)]

use std::collections::BTreeMap;

use ed_api::model::{AttrValue, Body, Document};
use ed_api::{Name, prop_key};
use ed_clm_export::export;
use ed_clm_import::import;
use ed_product_clm::{clause, document, field};
use serde_json::{Value, json};

/// The document a JSON text makes, checked to be sound.
fn made(json: &str) -> Document {
    let (doc, _) = import(json).unwrap();
    doc.check().unwrap();
    doc
}

/// An old document read in and written out again.
fn round(json: &str) -> Value {
    export(&made(json))
}

fn texts(doc: &Document) -> Vec<String> {
    ed_api::text_nodes(doc).into_iter().map(|block| doc.text(block).unwrap()).collect()
}

/// Every field of a document with what it is filled with, by its name.
fn fields(doc: &Document) -> BTreeMap<String, String> {
    let said = |props: &ed_api::model::Props, name: &str| match props.get(prop_key(&Name::new(name), false)) {
        Some(AttrValue::Str(text)) => Some(text.to_string()),
        _ => None,
    };
    let mut found = BTreeMap::new();
    for block in ed_api::text_blocks(doc) {
        let Body::Inline(runs) = block.body() else { continue };
        for run in runs.iter().filter(|run| run.is_live()) {
            if let Some(id) = said(run.props(), field::FIELD) {
                found.insert(id, said(run.props(), field::VALUE).unwrap_or_default());
            }
        }
    }
    found
}

/// Every node of a kind under an old node, in reading order.
fn nodes<'a>(old: &'a Value, kind: &str, into: &mut Vec<&'a Value>) {
    if old.get("type").and_then(Value::as_str) == Some(kind) {
        into.push(old);
    }
    for child in old.get("content").and_then(Value::as_array).into_iter().flatten() {
        nodes(child, kind, into);
    }
}

fn all<'a>(old: &'a Value, kind: &str) -> Vec<&'a Value> {
    let mut found = Vec::new();
    nodes(old, kind, &mut found);
    found
}

/// The words of an old block: its text, a line break as one, nothing for a field or a picture.
fn words(block: &Value) -> String {
    let mut out = String::new();
    for part in block.get("content").and_then(Value::as_array).into_iter().flatten() {
        match part.get("type").and_then(Value::as_str) {
            Some("text") => out.push_str(part.get("text").and_then(Value::as_str).unwrap_or("")),
            Some("hardBreak") => out.push('\n'),
            _ => {}
        }
    }
    out
}

/// Written out, read in and written out again, a document is as it was written first; and read
/// in again it has the words, the fields and the clauses it had.
fn holds(json: &str) -> Value {
    let first = made(json);
    let written = export(&first);
    let again = made(&written.to_string());
    assert_eq!(export(&again), written, "written twice, it is written the same");
    assert_eq!(texts(&again), texts(&first), "the same words in the same blocks");
    assert_eq!(fields(&again), fields(&first), "the same fields, filled the same");
    assert_eq!(clause::clauses(&again).len(), clause::clauses(&first).len(), "as many clauses");
    written
}

const TEXT: &str = r##"{"type":"doc","attrs":{"dir":"rtl","pageLayout":{"width":794,"height":1123,"margins":{"top":96,"bottom":80,"left":72,"right":48}}},"content":[
  {"type":"heading","attrs":{"id":"h-1","level":2,"textAlign":"center"},"content":[{"type":"text","text":"Title"}]},
  {"type":"paragraph","attrs":{"id":"p-1","dir":"rtl","textAlign":"left","indent":2},"content":[
    {"type":"text","text":"plain "},
    {"type":"text","marks":[{"type":"bold"},{"type":"italic"}],"text":"strong"},
    {"type":"hardBreak"},
    {"type":"text","marks":[{"type":"underline"},{"type":"strike"},{"type":"code"}],"text":"under"},
    {"type":"text","marks":[{"type":"link","attrs":{"href":"https://example.com/a"}}],"text":"link"},
    {"type":"text","marks":[{"type":"textStyle","attrs":{"color":"#ff0000","backgroundColor":"#00ff00","fontSize":"18px","fontFamily":"Amiri, serif"}}],"text":"styled"}]},
  {"type":"paragraph","content":[{"type":"text","text":"no name"}]},
  {"type":"horizontalRule"},
  {"type":"blockquote","content":[{"type":"paragraph","attrs":{"id":"q-1"},"content":[{"type":"text","text":"quoted"}]}]},
  {"type":"paragraph","attrs":{"id":"p-2"},"content":[
    {"type":"text","text":"see "},
    {"type":"image","attrs":{"src":"https://example.com/logo.png","width":120,"height":60,"alt":"logo"}}]}
]}"##;

#[test]
fn blocks_keep_their_names_their_text_and_their_looks() {
    let old = holds(TEXT);
    assert_eq!(old["type"], "doc");
    assert_eq!(old["attrs"]["dir"], "rtl");
    let layout = &old["attrs"]["pageLayout"];
    assert_eq!((&layout["width"], &layout["height"]), (&json!(794), &json!(1123)));
    assert_eq!(layout["margins"], json!({ "top": 96, "bottom": 80, "left": 72, "right": 48 }));
    let kinds: Vec<&str> =
        old["content"].as_array().unwrap().iter().map(|b| b["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["heading", "paragraph", "paragraph", "horizontalRule", "blockquote", "paragraph"]);
    let title = &old["content"][0];
    assert_eq!((&title["attrs"]["id"], &title["attrs"]["level"]), (&json!("h-1"), &json!(2)));
    assert_eq!(title["attrs"]["textAlign"], "center");
    assert_eq!(words(title), "Title");
    let first = &old["content"][1];
    assert_eq!(first["attrs"]["id"], "p-1");
    assert_eq!((&first["attrs"]["dir"], &first["attrs"]["textAlign"]), (&json!("rtl"), &json!("left")));
    assert_eq!(first["attrs"]["indent"], 2);
    assert_eq!(words(first), "plain strong\nunderlinkstyled");
    let parts = first["content"].as_array().unwrap();
    let marks = |at: usize| -> Vec<&str> {
        let marks = parts[at]["marks"].as_array().map_or(&[][..], Vec::as_slice);
        marks.iter().map(|mark| mark["type"].as_str().unwrap()).collect()
    };
    assert_eq!(parts[0].get("marks"), None);
    assert_eq!(marks(1), ["bold", "italic"]);
    assert_eq!(parts[2]["type"], "hardBreak");
    assert_eq!(marks(3), ["underline", "strike", "code"]);
    assert_eq!(parts[4]["marks"][0], json!({ "type": "link", "attrs": { "href": "https://example.com/a" } }));
    assert_eq!(
        parts[5]["marks"][0]["attrs"],
        json!({ "color": "#ff0000", "backgroundColor": "#00ff00", "fontSize": "18px", "fontFamily": "amiri" })
    );
    // A block nobody named is known by its own id, and stays known by it.
    let unnamed = old["content"][2]["attrs"]["id"].as_str().unwrap();
    assert_eq!(unnamed.len(), 36);
    assert_eq!(old["content"][4]["content"][0]["attrs"]["id"], "q-1");
    let picture = &old["content"][5]["content"][1];
    assert_eq!(picture["type"], "image");
    assert_eq!(picture["attrs"]["src"], "https://example.com/logo.png");
    assert_eq!((&picture["attrs"]["width"], &picture["attrs"]["height"]), (&json!(120), &json!(60)));
}

const FIELDS: &str = r##"{"type":"doc","content":[
  {"type":"paragraph","attrs":{"id":"p-1"},"content":[
    {"type":"text","text":"Name: "},
    {"type":"variable","attrs":{"id":"f-name","name":"Full name","type":"text","value":"Sara","participant_id":"party-7","description":"who signs","reference_id":"ref-3","settings":{"required":true,"color":"#112233"},"width":180,"height":24}},
    {"type":"text","text":" on "},
    {"type":"variable","attrs":{"id":"f-date","name":"Date","type":"date","value":"2026-01-31","settings":{"dateFormat":"dd/mm/yyyy","calendarType":"hijri"},"width":92,"height":24}},
    {"type":"variable","attrs":{"id":"f-many","name":"Colours","type":"multi","value":"red,blue","settings":{"options":["red","green","blue"]},"width":150,"height":24}},
    {"type":"variable","attrs":{"id":"f-empty","name":"Later","type":"signature","width":250,"height":80}}]}
]}"##;

#[test]
fn fields_keep_who_they_are_and_what_they_hold() {
    let old = holds(FIELDS);
    let fields = all(&old, "variable");
    let ids: Vec<&str> = fields.iter().map(|f| f["attrs"]["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["f-name", "f-date", "f-many", "f-empty"]);
    let name = &fields[0]["attrs"];
    assert_eq!(
        (&name["name"], &name["type"], &name["value"], &name["participant_id"]),
        (&json!("Full name"), &json!("text"), &json!("Sara"), &json!("party-7"))
    );
    assert_eq!((&name["description"], &name["reference_id"]), (&json!("who signs"), &json!("ref-3")));
    assert_eq!(name["settings"], json!({ "required": true, "color": "#112233" }));
    assert_eq!((&name["width"], &name["height"]), (&json!(180), &json!(24)));
    let date = &fields[1]["attrs"];
    assert_eq!((&date["type"], &date["value"]), (&json!("date"), &json!("2026-01-31")));
    assert_eq!(date["settings"], json!({ "dateFormat": "dd/mm/yyyy", "calendarType": "hijri" }));
    let many = &fields[2]["attrs"];
    assert_eq!(many["value"], "red,blue", "what was chosen of several stands with commas between");
    assert_eq!(many["settings"], json!({ "options": ["red", "green", "blue"] }));
    let empty = &fields[3]["attrs"];
    assert_eq!((&empty["value"], &empty["participant_id"]), (&json!(""), &Value::Null));
    assert_eq!((&empty["width"], &empty["height"]), (&json!(250), &json!(80)));
    assert_eq!(old["attrs"]["blockVariables"], json!([]));
}

#[test]
fn what_the_editor_says_now_is_written_over_the_kept_settings() {
    // A field the document says must be filled, whatever its kept settings said.
    let doc = made(FIELDS);
    let (node, from, to) = field::find(&doc, "f-date").unwrap();
    let ids = doc.ids_between(node, from, to).unwrap();
    let changes = vec![(prop_key(&Name::new(field::REQUIRED), false), Some(AttrValue::Bool(true)))];
    let edit = ed_api::model::Op::SetPropsOn { elems: ids, changes };
    let doc = doc.apply(&edit).unwrap().0;
    let old = export(&doc);
    let date = all(&old, "variable")[1]["attrs"].clone();
    assert_eq!(date["settings"]["required"], true);
    assert_eq!(date["settings"]["dateFormat"], "dd/mm/yyyy");
}

const FLOATING: &str = r#"{"type":"doc","attrs":{"blockVariables":[
    {"id":"sign-a","name":"Sign","type":"signature","value":"","participant_id":"party-1","x":120,"y":300,"width":200,"height":80,"settings":{"required":true}},
    {"id":"sign-b","name":"Stamp","type":"stamp","x":400,"y":1500,"width":100,"height":100,"settings":{"page":2,"relativeXPct":0.5,"relativeYPct":0.25}}],
  "floatingImages":[{"id":"f1","src":"https://example.com/stamp.png","x":300,"y":200,"width":140,"height":60}]},
  "content":[PARAGRAPHS]}"#;

fn floating() -> String {
    let lines: Vec<String> = (0..80)
        .map(|at| format!(r#"{{"type":"paragraph","attrs":{{"id":"p-{at}"}},"content":[{{"type":"text","text":"line {at}"}}]}}"#))
        .collect();
    FLOATING.replace("PARAGRAPHS", &lines.join(","))
}

#[test]
fn what_floats_is_written_among_the_documents_attributes() {
    let old = holds(&floating());
    assert_eq!(all(&old, "variable").len(), 0, "no field that floats stands in the text");
    let fields = old["attrs"]["blockVariables"].as_array().unwrap();
    let ids: Vec<&str> = fields.iter().map(|f| f["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["sign-a", "sign-b"]);
    let first = &fields[0];
    assert_eq!((&first["name"], &first["type"]), (&json!("Sign"), &json!("signature")));
    assert_eq!((&first["participant_id"], &first["value"]), (&json!("party-1"), &json!("")));
    assert_eq!((&first["width"], &first["height"]), (&json!(200), &json!(80)));
    // Where it stood: on the first page, as far from its corner.
    assert_eq!((&first["x"], &first["y"]), (&json!(120), &json!(300)));
    assert_eq!(first["settings"]["page"], 1);
    assert_eq!(first["settings"]["required"], true);
    // What the old editor measured on the pages themselves stays as it was kept.
    let second = &fields[1];
    assert_eq!(second["settings"], json!({ "page": 2, "relativeXPct": 0.5, "relativeYPct": 0.25 }));
    assert_eq!(second["x"], 397);
    let pictures = old["attrs"]["floatingImages"].as_array().unwrap();
    assert_eq!(pictures.len(), 1);
    assert_eq!(pictures[0]["src"], "https://example.com/stamp.png");
    assert_eq!((&pictures[0]["x"], &pictures[0]["y"]), (&json!(300), &json!(200)));
    assert_eq!((&pictures[0]["width"], &pictures[0]["height"]), (&json!(140), &json!(60)));
}

#[test]
fn a_letterhead_at_the_head_of_pages_is_written_and_read_again_from_the_sheet_s_corner_behind_the_text() {
    let json = r#"{"type":"doc","attrs":{"dir":"rtl","wordPageHeader":{"content":[{"type":"paragraph","attrs":{"dir":"rtl"},"content":[{"type":"text","text":"شركة"}]}],
        "images":[{"src":"https://example.com/letterhead.png","width":595,"height":842,"x":0,"y":0,"page":true,"behind":true}]}},
      "content":[{"type":"paragraph","content":[{"type":"text","text":"text"}]}]}"#;
    let once = round(json);
    let pictures = once["attrs"]["wordPageHeader"]["images"].as_array().unwrap();
    assert_eq!(pictures.len(), 1, "{once}");
    let letterhead = &pictures[0];
    assert_eq!(
        (&letterhead["x"], &letterhead["y"], &letterhead["page"], &letterhead["behind"]),
        (&json!(0), &json!(0), &json!(true), &json!(true))
    );
    assert_eq!((&letterhead["width"], &letterhead["height"]), (&json!(595), &json!(842)));
    assert_eq!(round(&once.to_string())["attrs"]["wordPageHeader"], once["attrs"]["wordPageHeader"]);
}

const PDF: &str = r#"{"type":"doc","attrs":{"blockVariables":[
    {"id":"on-two","name":"Sign","type":"signature","value":"","width":120,"height":40,"settings":{"page":2,"relativeXPct":0.25,"relativeYPct":0.5,"widthPct":0.2,"heightPct":0.05}},
    {"id":"on-one","name":"Name","type":"text","value":"Sara","width":120,"height":40,"settings":{"page":1,"relativeXPct":0.1,"relativeYPct":0.9,"widthPct":0.3,"heightPct":0.03}}]},
  "content":[{"type":"pdfPage","attrs":{"number":1}},{"type":"pdfPage","attrs":{"number":2}}]}"#;

#[test]
fn a_contract_that_is_a_pdf_keeps_its_pages_and_the_fields_on_them() {
    let old = holds(PDF);
    let pages: Vec<&Value> = all(&old, "pdfPage").iter().map(|page| &page["attrs"]["number"]).collect();
    assert_eq!(pages, [&json!(1), &json!(2)]);
    assert_eq!(old["content"].as_array().unwrap().len(), 2);
    let fields = old["attrs"]["blockVariables"].as_array().unwrap();
    let ids: Vec<&str> = fields.iter().map(|f| f["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["on-one", "on-two"], "page by page");
    assert_eq!(fields[0]["value"], "Sara");
    let kept =
        json!({ "page": 2, "relativeXPct": 0.25, "relativeYPct": 0.5, "widthPct": 0.2, "heightPct": 0.05 });
    assert_eq!(fields[1]["settings"], kept, "its shares of the page are as the application kept them");
}

/// A field put on a page of a PDF here, with no size said, is told as large as its kind
/// usually is: shares of the page that are more than nothing.
#[test]
fn a_field_put_on_a_pdf_page_with_no_size_said_has_its_usual_size() {
    let doc = made(PDF);
    let registry = ed_api::Registry::build(&ed_product_clm::plugins()).unwrap();
    let actor = ed_api::base::ActorId::new(900);
    let mut tx = ed_api::Tx::new(registry.schema(), &[], actor, &doc, 1, None, None).within(&registry);
    let page = ed_api::text_nodes(tx.doc())[0];
    tx.place_caret(page, 0).unwrap();
    let word = |text: &str| AttrValue::Str(text.into());
    let put = ed_api::Args::new()
        .with("id", word("dropped"))
        .with("name", word("Sign here"))
        .with("type", word("signature"))
        .with("x", AttrValue::Int(6400))
        .with("y", AttrValue::Int(6400));
    tx.run(field::INSERT_FIELD, &put).unwrap();
    let old = export(tx.doc());
    let fields = old["attrs"]["blockVariables"].as_array().unwrap();
    let dropped = fields.iter().find(|field| field["id"] == "dropped").expect("the field put in");
    let share = |name: &str| dropped["settings"][name].as_f64().unwrap();
    assert_eq!(dropped["settings"]["page"], 1);
    assert!(share("widthPct") > 0.1 && share("heightPct") > 0.03, "{dropped}");
    // Moved and made larger, it says its new place and size.
    let moved = ed_api::Args::new()
        .with("id", word("dropped"))
        .with("x", AttrValue::Int(12_800))
        .with("y", AttrValue::Int(3200))
        .with("width", AttrValue::Int(19_200));
    tx.run(field::SET_FIELD, &moved).unwrap();
    let again = export(tx.doc());
    let fields = again["attrs"]["blockVariables"].as_array().unwrap();
    let after = fields.iter().find(|field| field["id"] == "dropped").unwrap();
    let now = |name: &str| after["settings"][name].as_f64().unwrap();
    assert!((now("relativeXPct") / share("relativeXPct") - 2.0).abs() < 0.01, "{after}");
    assert!((now("relativeYPct") / share("relativeYPct") - 0.5).abs() < 0.01, "{after}");
    assert!(now("widthPct") > share("widthPct") * 1.5, "{after}");
    // One the application kept stays as kept until it is moved.
    let other = fields.iter().find(|field| field["id"] == "on-two").unwrap();
    assert_eq!(other["settings"]["relativeXPct"], 0.25);
}

const CLAUSES: &str = r#"{"type":"doc","content":[
  {"type":"paragraph","attrs":{"id":"before"},"content":[{"type":"text","text":"Before"}]},
  {"type":"clause","attrs":{"id":"c-1","order":1,"groupId":"g-1","activeVariantId":"v-2","ordered":false,"optional":true,"optionalValue":false,"isTitleHidden":true,"variantCount":2,"isDefaultVariant":false,"contentHash":"abc",
      "variants":[{"id":"v-1","title":"Other","bodyContent":[{"type":"paragraph","content":[{"type":"text","text":"other wording"}]}]}]},
    "content":[
      {"type":"clauseTitle","content":[{"type":"text","text":"Payment"}]},
      {"type":"clauseBody","content":[
        {"type":"paragraph","attrs":{"id":"c-1-a"},"content":[{"type":"text","text":"Pay "},{"type":"variable","attrs":{"id":"amount","name":"Amount","type":"number","value":"100","width":80,"height":24}}]},
        {"type":"table","content":[{"type":"tableRow","content":[{"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"in a cell"}]}]}]}]},
        {"type":"paragraph","attrs":{"id":"c-1-b"},"content":[{"type":"text","text":"on time"}]}]}]},
  {"type":"clause","attrs":{"id":"c-2","groupId":"g-2","activeVariantId":"v-9","ordered":true,"optional":false,"isTitleHidden":false,"variants":[]},
    "content":[
      {"type":"clauseTitle","content":[{"type":"text","text":"Term"}]},
      {"type":"clauseBody","content":[{"type":"paragraph","attrs":{"id":"c-2-a"},"content":[{"type":"text","text":"One year"}]}]}]},
  {"type":"paragraph","attrs":{"id":"after"},"content":[{"type":"text","text":"After"}]}
]}"#;

#[test]
fn clause_title_spacing_and_body_overrides_survive_round_trip() {
    let mut old: Value = serde_json::from_str(CLAUSES).unwrap();
    let parts = &mut old["content"][1]["content"];
    parts[0]["attrs"] = json!({"edSpaceAfter": 0, "edSpaceBefore": 321});
    parts[1]["content"][0]["attrs"]["edSpaceBefore"] = json!(777);
    let written = round(&round(&old.to_string()).to_string());
    let parts = &written["content"][1]["content"];
    assert_eq!(parts[0]["attrs"]["edSpaceAfter"], 0);
    assert_eq!(parts[0]["attrs"]["edSpaceBefore"], 321);
    assert_eq!(parts[1]["content"][0]["attrs"]["edSpaceBefore"], 777);
}

#[test]
fn clauses_keep_their_title_their_body_and_what_they_say() {
    let old = holds(CLAUSES);
    let kinds: Vec<&str> =
        old["content"].as_array().unwrap().iter().map(|b| b["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["paragraph", "clause", "clause", "paragraph"]);
    let first = &old["content"][1];
    let says = &first["attrs"];
    assert_eq!((&says["id"], &says["order"]), (&json!("c-1"), &json!(1)));
    assert_eq!((&says["groupId"], &says["activeVariantId"]), (&json!("g-1"), &json!("v-2")));
    assert_eq!(
        (&says["ordered"], &says["optional"], &says["optionalValue"]),
        (&json!(false), &json!(true), &json!(false))
    );
    assert_eq!(says["isTitleHidden"], true);
    assert_eq!(
        (&says["variantCount"], &says["isDefaultVariant"], &says["contentHash"]),
        (&json!(2), &json!(false), &json!("abc"))
    );
    let wording = &says["variants"][0];
    assert_eq!((&wording["id"], &wording["title"]), (&json!("v-1"), &json!("Other")));
    assert_eq!(wording["bodyContent"][0]["content"][0]["text"], "other wording");
    assert_eq!(wording.get("html"), None, "the old shape of a wording, and nothing else");
    assert_eq!(first["content"][0]["type"], "clauseTitle");
    assert_eq!(words(&first["content"][0]), "Payment");
    let body = &first["content"][1];
    assert_eq!(body["type"], "clauseBody");
    let inside: Vec<&str> =
        body["content"].as_array().unwrap().iter().map(|b| b["type"].as_str().unwrap()).collect();
    assert_eq!(inside, ["paragraph", "table", "paragraph"], "a table among a clause's blocks is in it");
    assert_eq!(body["content"][0]["attrs"]["id"], "c-1-a");
    assert_eq!(all(body, "variable")[0]["attrs"]["id"], "amount");
    let second = &old["content"][2]["attrs"];
    assert_eq!(
        (&second["id"], &second["order"], &second["ordered"]),
        (&json!("c-2"), &json!(2), &json!(true))
    );
    assert_eq!((&second["optional"], &second["isTitleHidden"]), (&json!(false), &json!(false)));
    assert_eq!(old["content"][3]["attrs"]["id"], "after");
}

const LISTS: &str = r#"{"type":"doc","content":[
  {"type":"orderedList","attrs":{"start":3},"content":[
    {"type":"listItem","content":[
      {"type":"paragraph","attrs":{"id":"i-1"},"content":[{"type":"text","text":"three"}]},
      {"type":"paragraph","attrs":{"id":"i-1b"},"content":[{"type":"text","text":"more of three"}]},
      {"type":"bulletList","content":[
        {"type":"listItem","content":[{"type":"paragraph","attrs":{"id":"i-2"},"content":[{"type":"text","text":"inner a"}]}]},
        {"type":"listItem","content":[{"type":"paragraph","attrs":{"id":"i-3"},"content":[{"type":"text","text":"inner b"}]}]}]}]},
    {"type":"listItem","content":[{"type":"paragraph","attrs":{"id":"i-4"},"content":[{"type":"text","text":"four"}]}]}]},
  {"type":"bulletList","content":[
    {"type":"listItem","content":[{"type":"paragraph","attrs":{"id":"i-5"},"content":[{"type":"text","text":"dot"}]}]}]},
  {"type":"paragraph","attrs":{"id":"end"},"content":[{"type":"text","text":"end"}]}
]}"#;

#[test]
fn lists_keep_their_kind_their_start_and_their_depth() {
    let old = holds(LISTS);
    let kinds: Vec<&str> =
        old["content"].as_array().unwrap().iter().map(|b| b["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["orderedList", "bulletList", "paragraph"]);
    let numbered = &old["content"][0];
    assert_eq!(numbered["attrs"]["start"], 3);
    let items = numbered["content"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|item| item["type"] == "listItem"));
    let first: Vec<&str> =
        items[0]["content"].as_array().unwrap().iter().map(|b| b["type"].as_str().unwrap()).collect();
    assert_eq!(first, ["paragraph", "paragraph", "bulletList"]);
    assert_eq!(items[0]["content"][0]["attrs"]["id"], "i-1");
    assert_eq!(items[0]["content"][1]["attrs"]["id"], "i-1b");
    assert_eq!(items[0]["content"][1]["attrs"]["indent"], 0, "set under its item, not set in");
    let inner = &items[0]["content"][2];
    let inner: Vec<String> =
        inner["content"].as_array().unwrap().iter().map(|item| words(&item["content"][0])).collect();
    assert_eq!(inner, ["inner a", "inner b"]);
    assert_eq!(words(&items[1]["content"][0]), "four");
    assert_eq!(words(&old["content"][1]["content"][0]["content"][0]), "dot");
}

const TABLE: &str = r##"{"type":"doc","content":[
  {"type":"table","attrs":{"dir":"rtl"},"content":[
    {"type":"tableRow","content":[
      {"type":"tableHeader","attrs":{"colspan":2,"rowspan":1,"colwidth":[100,150]},"content":[{"type":"paragraph","attrs":{"id":"t-1"},"content":[{"type":"text","text":"Head"}]}]},
      {"type":"tableHeader","attrs":{"colwidth":[80]},"content":[{"type":"paragraph","content":[{"type":"text","text":"Sum"}]}]}]},
    {"type":"tableRow","attrs":{"height":"60px"},"content":[
      {"type":"tableCell","attrs":{"rowspan":2,"backgroundColor":"#ffeecc","verticalAlign":"middle"},"content":[{"type":"paragraph","content":[{"type":"text","text":"tall"}]}]},
      {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"b"}]}]},
      {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"c"}]},{"type":"paragraph","content":[{"type":"text","text":"c2"}]}]}]},
    {"type":"tableRow","content":[
      {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"e"}]}]},
      {"type":"tableCell","content":[{"type":"paragraph"}]}]}]}
]}"##;

#[test]
fn a_table_of_one_cell_comes_over_and_is_written_as_a_table() {
    // One in the flow of the pages and one in a clause's body.
    let old = round(CLAUSES);
    let body = &old["content"][1]["content"][1]["content"];
    let kinds: Vec<&str> = body.as_array().unwrap().iter().map(|b| b["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["paragraph", "table", "paragraph"]);
    let alone = r#"{"type":"doc","content":[
      {"type":"paragraph","content":[{"type":"text","text":"Before"}]},
      {"type":"table","content":[{"type":"tableRow","content":[{"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"only"}]}]}]}]}]}"#;
    let doc = made(alone);
    let grids = |doc: &Document| match doc.root().body() {
        Body::Blocks(blocks) => {
            let live = blocks.iter().filter(|child| child.node().is_live());
            live.filter(|child| matches!(child.node().body(), Body::Grid(_))).count()
        }
        _ => 0,
    };
    assert_eq!(grids(&doc), 1);
    for table in [&body[1], &export(&doc)["content"][1]] {
        assert_eq!(table["type"], "table", "{table}");
        let rows = table["content"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{table}");
        let cells = rows[0]["content"].as_array().unwrap();
        assert_eq!(cells.len(), 1, "{table}");
        assert_eq!(cells[0]["content"][0]["type"], "paragraph", "{table}");
    }
    assert_eq!(words(&export(&doc)["content"][1]["content"][0]["content"][0]["content"][0]), "only");
}

#[test]
fn tables_keep_their_rows_their_cells_and_what_lies_over_what() {
    let old = holds(TABLE);
    let table = &old["content"][0];
    assert_eq!((&table["type"], &table["attrs"]["dir"]), (&json!("table"), &json!("rtl")));
    let rows = table["content"].as_array().unwrap();
    assert!(rows.iter().all(|row| row["type"] == "tableRow"));
    let shape: Vec<Vec<(&str, u64, u64, String)>> = rows
        .iter()
        .map(|row| {
            let cells = row["content"].as_array().unwrap().iter();
            cells
                .map(|cell| {
                    let spans = (
                        cell["attrs"]["colspan"].as_u64().unwrap(),
                        cell["attrs"]["rowspan"].as_u64().unwrap(),
                    );
                    (cell["type"].as_str().unwrap(), spans.0, spans.1, words(&cell["content"][0]))
                })
                .collect()
        })
        .collect();
    let cell = |kind: &'static str, over: u64, down: u64, text: &str| (kind, over, down, text.to_owned());
    assert_eq!(
        shape,
        [
            vec![cell("tableHeader", 2, 1, "Head"), cell("tableHeader", 1, 1, "Sum")],
            vec![cell("tableCell", 1, 2, "tall"), cell("tableCell", 1, 1, "b"), cell("tableCell", 1, 1, "c")],
            vec![cell("tableCell", 1, 1, "e"), cell("tableCell", 1, 1, "")],
        ]
    );
    // A cell's `colwidth` the old page never read is not brought, so it is not written back.
    assert_eq!(rows[0]["content"][0]["attrs"]["colwidth"], json!(null));
    assert_eq!(rows[0]["content"][1]["attrs"]["colwidth"], json!(null));
    assert_eq!(rows[0]["content"][0]["content"][0]["attrs"]["id"], "t-1");
    assert_eq!(rows[1]["attrs"]["height"], "60px");
    let tall = &rows[1]["content"][0]["attrs"];
    assert_eq!((&tall["backgroundColor"], &tall["verticalAlign"]), (&json!("#ffeecc"), &json!("middle")));
    assert_eq!(rows[1]["content"][2]["content"].as_array().unwrap().len(), 2);
}

#[test]
fn what_is_written_is_written_the_same_every_time() {
    for json in [TEXT, FIELDS, CLAUSES, LISTS, TABLE, PDF] {
        assert_eq!(round(json).to_string(), round(json).to_string());
    }
}

#[test]
fn text_a_suggestion_put_in_or_would_take_out_is_written_as_it_stands() {
    let doc = made(
        r#"{"type":"doc","content":[{"type":"paragraph","attrs":{"id":"p"},"content":[{"type":"text","text":"keep this"}]}]}"#,
    );
    let block = ed_api::text_nodes(&doc)[0];
    let actor = ed_api::base::ActorId::new(9);
    let id = |n: u64| ed_api::base::ElemId::new(actor, n).unwrap();
    let put = ed_api::model::Op::InsertText {
        id0: id(10),
        at: doc.anchor_at(block, 4, ed_api::model::Side::Before).unwrap(),
        text: " all".into(),
        props: ed_api::model::TextProps::Inherit,
    };
    let take = ed_api::model::Op::Delete { op: id(20), elems: doc.ids_between(block, 5, 9).unwrap() };
    let mut doc = doc.apply(&ed_api::model::Op::OpenSuggestion { id: id(1), data: None }).unwrap().0;
    for op in [put, take] {
        doc = doc.apply(&ed_api::model::Op::Suggest { id: id(1), op: Box::new(op) }).unwrap().0;
    }
    assert_eq!(doc.text(block).unwrap(), "keep all this");
    assert_eq!(words(&export(&doc)["content"][0]), "keep all this");
}

/// The words of every block of text of an old document as the import takes them: the text of a
/// paragraph, a title or a clause's title, and text that stands loose where blocks do. Blocks
/// without words are not counted.
fn old_texts(old: &Value, into: &mut Vec<String>) {
    let kind = |node: &Value| node.get("type").and_then(Value::as_str).unwrap_or("").to_owned();
    let clean = |text: &str| -> String { text.chars().filter(|c| !c.is_control() || *c == '\t').collect() };
    let children = old.get("content").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let mut text = String::new();
    let block = matches!(kind(old).as_str(), "paragraph" | "heading" | "clauseTitle" | "codeBlock");
    for child in children {
        match kind(child).as_str() {
            "text" => text.push_str(&clean(child.get("text").and_then(Value::as_str).unwrap_or(""))),
            "hardBreak" => text.push('\n'),
            "variable" => {}
            _ if block => {}
            _ => {
                into.extend(Some(core::mem::take(&mut text)).filter(|text| !text.is_empty()));
                old_texts(child, into);
            }
        }
    }
    into.extend(Some(text).filter(|text| !text.is_empty()));
}

/// How often each thing is among many.
fn counted(things: Vec<String>) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for thing in things {
        *found.entry(thing).or_insert(0usize) += 1;
    }
    found
}

fn field_ids(old: &Value) -> Vec<String> {
    let id =
        |attrs: &Value| attrs.get("id").map(|id| id.as_str().map_or_else(|| id.to_string(), str::to_owned));
    let mut found: Vec<String> =
        all(old, "variable").iter().filter_map(|field| id(&field["attrs"])).collect();
    let floating = old["attrs"]["blockVariables"].as_array().map_or(&[][..], Vec::as_slice);
    found.extend(floating.iter().filter_map(id));
    found
}

/// Every stored document, where a file of them is at hand (`ED_CONTRACTS`: one a line): written
/// out and read in again it is the same, and what is written has the fields and the words the
/// stored one had.
#[test]
fn stored_documents_come_back_as_they_were() {
    let Ok(path) = std::env::var("ED_CONTRACTS") else {
        return;
    };
    let lines = std::fs::read_to_string(&path).unwrap();
    let (mut read, mut skipped) = (0usize, 0usize);
    let (mut names, mut blocks, mut floating, mut clauses) = (0usize, 0usize, 0usize, 0usize);
    // Of what floats: how many are written where they were stored, to a pixel.
    let mut in_place = 0usize;
    let mut failed: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (number, line) in lines.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
        // A line may hold the document inside `content`, or as a text of JSON.
        let mut stored: Value = serde_json::from_str(line).unwrap();
        for _ in 0..3 {
            stored = match stored {
                Value::String(text) => serde_json::from_str(&text).unwrap(),
                Value::Object(ref held) if held.get("type").is_none() => {
                    held.get("content").cloned().unwrap()
                }
                other => other,
            };
        }
        let Ok((first, _)) = import(&stored.to_string()) else {
            skipped += 1;
            continue;
        };
        read += 1;
        let line = number + 1;
        let written = export(&first);
        let (again, _) = import(&written.to_string()).unwrap();
        let mut fail = |what: &'static str, how: String| {
            failed.entry(what).or_default().push(format!("line {line}: {how}"));
        };
        let twice = export(&again);
        if twice != written {
            fail("written twice, written otherwise", differs(&written, &twice));
        }
        if texts(&again) != texts(&first) {
            fail(
                "other words when read again",
                format!("{} blocks, then {}", texts(&first).len(), texts(&again).len()),
            );
        }
        if fields(&again) != fields(&first) {
            fail("other fields when read again", String::new());
        }
        if clause::clauses(&again).len() != clause::clauses(&first).len() {
            fail("other clauses when read again", String::new());
        }
        names += field_ids(&written).len();
        floating += written["attrs"]["blockVariables"].as_array().map_or(0, Vec::len);
        clauses += all(&written, "clause").len();
        in_place += placed_as_stored(&stored, &written);
        let (had, has) = (counted(field_ids(&stored)), counted(field_ids(&written)));
        if had != has {
            let gone: Vec<&String> = had.keys().filter(|id| had.get(*id) != has.get(*id)).collect();
            let come: Vec<&String> = has.keys().filter(|id| !had.contains_key(*id)).collect();
            fail("other names of fields than stored", format!("gone {gone:?}, come {come:?}"));
        }
        let (mut had, mut has) = (Vec::new(), Vec::new());
        old_texts(&stored, &mut had);
        old_texts(&written, &mut has);
        blocks += has.len();
        let (had, has) = (counted(had), counted(has));
        if had != has {
            let gone: Vec<&String> = had.keys().filter(|text| had.get(*text) != has.get(*text)).collect();
            let come: Vec<&String> = has.keys().filter(|text| has.get(*text) != had.get(*text)).collect();
            fail(
                "other words than stored",
                format!(
                    "{} gone or fewer, {} come or more: {:?} / {:?}",
                    gone.len(),
                    come.len(),
                    gone.first(),
                    come.first()
                ),
            );
        }
    }
    println!("{read} documents read, {skipped} the import refuses");
    println!(
        "{names} fields ({floating} that float, {in_place} of them where they were stored), {clauses} clauses, {blocks} blocks with words"
    );
    for (what, lines) in &failed {
        println!("{what}: {} documents", lines.len());
        for line in lines.iter().take(12) {
            println!("  {line}");
        }
    }
    assert!(
        failed.is_empty(),
        "{:?}",
        failed.iter().map(|(what, lines)| (what, lines.len())).collect::<Vec<_>>()
    );
}

/// How many of the fields that float are written as far from the first page's corner as they
/// were stored, to a pixel.
fn placed_as_stored(stored: &Value, written: &Value) -> usize {
    let floating = |old: &Value| old["attrs"]["blockVariables"].as_array().cloned().unwrap_or_default();
    let place = |field: &Value| field["x"].as_f64().zip(field["y"].as_f64());
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() <= 1.0 && (a.1 - b.1).abs() <= 1.0;
    let written = floating(written);
    let same = |was: &&Value| {
        let now = written.iter().find(|now| now["id"] == was["id"]);
        now.and_then(place).zip(place(was)).is_some_and(|(now, was)| near(now, was))
    };
    floating(stored).iter().filter(same).count()
}

/// Where two written documents first differ, in few words.
fn differs(a: &Value, b: &Value) -> String {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            for (name, value) in a {
                match b.get(name) {
                    Some(other) if other == value => {}
                    Some(other) => return format!(".{name}{}", differs(value, other)),
                    None => return format!(".{name} gone"),
                }
            }
            let come: Vec<&String> = b.keys().filter(|name| !a.contains_key(*name)).collect();
            format!(" come {come:?}")
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return format!(" {} then {}", a.len(), b.len());
            }
            let at = a.iter().zip(b).position(|(a, b)| a != b).unwrap_or(0);
            format!("[{at}]{}", differs(&a[at], &b[at]))
        }
        _ => format!(
            " {} then {}",
            a.to_string().chars().take(80).collect::<String>(),
            b.to_string().chars().take(80).collect::<String>()
        ),
    }
}

/// What a view folds of a clause is what this file nests in the clause's body: a table the old
/// document held in a clause's body is the clause's — among its blocks or last in it — and one
/// that stood after the clause is not.
#[test]
fn what_is_folded_of_a_clause_is_what_is_written_in_its_body() {
    let p = |text: &str| json!({"type": "paragraph", "content": [{"type": "text", "text": text}]});
    let cell = |text: &str| json!({"type": "tableCell", "content": [p(text)]});
    let table =
        |text: &str| json!({"type": "table", "content": [{"type": "tableRow", "content": [cell(text)]}]});
    let title = |text: &str| json!({"type": "clauseTitle", "content": [{"type": "text", "text": text}]});
    let clause = |id: &str, body: Vec<Value>| json!({"type": "clause", "attrs": {"id": id}, "content": [title(id), {"type": "clauseBody", "content": body}]});
    let old = json!({"type": "doc", "content": [
        p("before"),
        clause("among", vec![p("one"), table("inside"), p("two")]),
        table("outside"),
        clause("last", vec![p("three"), table("trailing")]),
        p("after"),
    ]});
    let doc = made(&old.to_string());
    let written = holds(&old.to_string());
    let top: Vec<&str> =
        written["content"].as_array().unwrap().iter().map(|part| part["type"].as_str().unwrap()).collect();
    assert_eq!(top, ["paragraph", "clause", "table", "clause", "paragraph"], "as the old document was");
    let registry = ed_api::Registry::build(&ed_product_clm::plugins()).unwrap();
    for (id, kinds) in
        [("among", vec!["paragraph", "table", "paragraph"]), ("last", vec!["paragraph", "table"])]
    {
        let found = all(&written, "clause");
        let nested = found.iter().find(|clause| clause["attrs"]["id"] == id).unwrap();
        let body: Vec<&str> = nested["content"][1]["content"]
            .as_array()
            .unwrap()
            .iter()
            .map(|part| part["type"].as_str().unwrap())
            .collect();
        assert_eq!(body, kinds, "the body of {id} as it is written");
        // The fold leaves out the same blocks, in the same order.
        let fold = registry.fold(&doc, id).unwrap();
        let folded: Vec<&str> =
            fold.left_out
                .iter()
                .map(|node| {
                    if matches!(doc.node(*node).unwrap().body(), Body::Grid(_)) {
                        "table"
                    } else {
                        "paragraph"
                    }
                })
                .collect();
        assert_eq!(folded, kinds, "the body of {id} as it is folded");
    }
}

#[test]
fn rows_of_languages_go_back_as_rows_of_languages() {
    let cell = |lang: &str, text: &str, extra: &str| {
        format!(
            r#"{{"type":"parallelCell","attrs":{{"lang":"{lang}"{extra}}},"content":[{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}]}}"#
        )
    };
    let json = format!(
        r#"{{"type":"doc","content":[
          {{"type":"parallelRow","attrs":{{"divider":true,"widths":"narrow-end","gap":"lg","section":"s-1","show":"en"}},"content":[{},{}]}},
          {{"type":"parallelRow","attrs":{{"divider":true,"widths":"narrow-end","gap":"lg","section":"s-1"}},"content":[{},{}]}},
          {{"type":"paragraph","content":[{{"type":"text","text":"after"}}]}}]}}"#,
        cell("ar", "أول", ""),
        cell("en", "First", r#","translatedFrom":"ar","sourceDigest":"a","ownDigest":"b""#),
        cell("ar", "ثان", ""),
        cell("en", "Second", "")
    );
    let written = round(&json);
    let top: Vec<&str> =
        written["content"].as_array().unwrap().iter().map(|node| node["type"].as_str().unwrap()).collect();
    assert_eq!(top, ["parallelRow", "parallelRow", "paragraph"]);
    let first = &written["content"][0];
    for (name, value) in [
        ("divider", json!(true)),
        ("widths", json!("narrow-end")),
        ("gap", json!("lg")),
        ("section", json!("s-1")),
        ("show", json!("en")),
    ] {
        assert_eq!(first["attrs"][name], value, "{name}");
    }
    assert_eq!(written["content"][1]["attrs"]["show"], Value::Null);
    let langs: Vec<&str> = first["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|cell| cell["attrs"]["lang"].as_str().unwrap())
        .collect();
    assert_eq!(langs, ["ar", "en"]);
    // Hidden columns still belong to the stored document.
    assert_eq!(words(&first["content"][0]["content"][0]), "أول");
    let english = &first["content"][1];
    assert_eq!(
        (
            &english["attrs"]["translatedFrom"],
            &english["attrs"]["sourceDigest"],
            &english["attrs"]["ownDigest"]
        ),
        (&json!("ar"), &json!("a"), &json!("b"))
    );
    assert_eq!(words(&english["content"][0]), "First");
}

#[test]
fn manual_field_size_survives_a_round_trip_and_missing_sizes_use_the_type_defaults() {
    let contract = r#"{"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"variable","attrs":{"id":"initial","name":"Initial","type":"initials","width":91,"height":39,"manuallyResized":true}},
        {"type":"variable","attrs":{"id":"sig","name":"Signature","type":"signature"}},
        {"type":"variable","attrs":{"id":"date","name":"Date","type":"date"}}
    ]}]}"#;
    let written = holds(contract);
    let fields = all(&written, "variable");
    let attrs = |n: usize| &fields[n]["attrs"];
    assert_eq!(attrs(0)["manuallyResized"], true);
    assert_eq!((attrs(0)["width"].as_i64(), attrs(0)["height"].as_i64()), (Some(91), Some(39)));
    assert_eq!((attrs(1)["width"].as_i64(), attrs(1)["height"].as_i64()), (Some(250), Some(80)));
    assert_eq!(attrs(2)["width"], 92);
    assert_ne!(attrs(2)["manuallyResized"], true);
}

#[test]
fn a_margin_signature_round_trips_in_page_coordinates() {
    let old = holds(
        r#"{"type":"doc","attrs":{"dir":"rtl","pageLayout":{"width":800,"height":1100,"margins":{"bottom":140}},"blockVariables":[{"id":"sig","type":"signature","name":"Sign","x":150,"y":975,"width":120,"height":45,"settings":{}}]},"content":[{"type":"paragraph","content":[{"type":"text","text":"اتفاق"}]}]}"#,
    );
    let field = &old["attrs"]["blockVariables"][0];
    assert_eq!(field["x"], 150);
    assert_eq!(field["y"], 975);
}

#[test]
fn page_breaks_and_sections_round_trip_and_are_kept_only_where_a_command_would_set_them() {
    let old = holds(
        r#"{"type":"doc","attrs":{"pageLayout":{"width":794,"height":1123}},"content":[
        {"type":"paragraph","content":[{"type":"text","text":"one"}]},
        {"type":"paragraph","attrs":{"edSection":{"page-width":53904,"page-height":38112,"margin-top":2304,"page-numbers":"foot-center","margin-end":-5}},"content":[{"type":"text","text":"wide"}]},
        {"type":"paragraph","attrs":{"edPageBreak":true},"content":[{"type":"text","text":"next"}]},
        {"type":"table","attrs":{"edSection":{}},"content":[{"type":"tableRow","content":[{"type":"tableCell","content":[
            {"type":"paragraph","attrs":{"edSection":{"page-width":53904},"edPageBreak":true},"content":[{"type":"text","text":"cell"}]}]}]}]},
        {"type":"horizontalRule","attrs":{"edPageBreak":true}},
        {"type":"paragraph","attrs":{"edSection":[]},"content":[{"type":"text","text":"as PHP writes it"}]}
    ]}"#,
    );
    let content = old["content"].as_array().unwrap();
    assert_eq!(content[0]["attrs"].get("edSection"), None);
    assert_eq!(
        content[1]["attrs"]["edSection"],
        json!({"page-width":53904,"page-height":38112,"margin-top":2304,"page-numbers":"foot-center"})
    );
    assert_eq!(content[2]["attrs"]["edPageBreak"], true);
    assert_eq!(content[3]["attrs"]["edSection"], json!({}));
    let cell = &all(&old, "tableCell")[0]["content"][0]["attrs"];
    assert_eq!((cell.get("edSection"), cell.get("edPageBreak")), (None, None));
    assert_eq!(content[4]["attrs"]["edPageBreak"], true);
    assert_eq!(content[5]["attrs"]["edSection"], json!({}));
}

#[test]
fn the_heads_and_feet_of_sections_first_and_even_pages_are_written_and_read_again() {
    let p = |text: &str| {
        format!(r#"{{"content":[{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}]"#)
    };
    let json = format!(
        r#"{{"type":"doc","attrs":{{"edEvenPages":true,"wordPageHeader":{}, "edSkipFirst":true}},"edPageEnds":[
            {}, "end":"head","pages":"first"}},
            {}, "end":"foot","pages":"even"}},
            {}, "end":"head","pages":"every","section":1,"distance":20}},
            {}, "end":"foot","pages":"first","section":0}},
            {}, "end":"head","pages":"even","section":7}}]}},
        "content":[{{"type":"paragraph","content":[{{"type":"text","text":"one"}}]}},
            {{"type":"paragraph","attrs":{{"edSection":{{}}}},"content":[{{"type":"text","text":"two"}}]}},
            {{"type":"paragraph","attrs":{{"edSection":{{}}}},"content":[{{"type":"text","text":"three"}}]}}]}}"#,
        p("own"),
        p("title page"),
        p("even"),
        p("third"),
        p("second's first"),
        p("nowhere"),
    );
    let doc = made(&json);
    let starts: Vec<_> = ed_api::text_nodes(&doc)
        .into_iter()
        .filter(|block| doc.text(*block).is_some_and(|text| text == "two" || text == "three"))
        .collect();
    let text = |head: bool, kind: document::Which, section: Option<ed_api::model::NodeId>| {
        document::own_story(&doc, head, kind, section).map(|story| texts_of(&doc, &story))
    };
    assert_eq!(text(true, document::Which::Every, None).as_deref(), Some("own"));
    assert_eq!(text(true, document::Which::First, None).as_deref(), Some("title page"));
    assert_eq!(text(false, document::Which::Even, None).as_deref(), Some("even"));
    assert_eq!(text(true, document::Which::Every, Some(starts[1])).as_deref(), Some("third"));
    assert_eq!(text(false, document::Which::First, Some(starts[0])).as_deref(), Some("second's first"));
    assert!(document::even_pages(&doc));
    let written = holds(&json);
    let attrs = &written["attrs"];
    assert_eq!(
        (attrs["edEvenPages"].clone(), attrs["wordPageHeader"]["edSkipFirst"].clone()),
        (json!(true), json!(true))
    );
    let ends: Vec<_> = attrs["edPageEnds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|end| {
            (
                end["end"].clone(),
                end["pages"].clone(),
                end.get("section").cloned(),
                end["content"][0]["content"][0]["text"].clone(),
            )
        })
        .collect();
    assert_eq!(
        ends,
        [
            (json!("head"), json!("first"), None, json!("title page")),
            (json!("head"), json!("every"), Some(json!(1)), json!("third")),
            (json!("foot"), json!("even"), None, json!("even")),
            (json!("foot"), json!("first"), Some(json!(0)), json!("second's first")),
        ]
    );
    // A document with none of them says nothing new: what the old editor reads is as it was.
    let plain =
        round(&format!(r#"{{"type":"doc","attrs":{{"wordPageHeader":{}}}}},"content":[]}}"#, p("own")));
    assert_eq!((plain["attrs"].get("edPageEnds"), plain["attrs"].get("edEvenPages")), (None, None));
    assert_eq!(plain["attrs"]["wordPageHeader"].get("edSkipFirst"), None);
}

fn texts_of(doc: &Document, story: &ed_api::model::Node) -> String {
    let Body::Blocks(children) = story.body() else { return String::new() };
    children
        .iter()
        .map(ed_api::model::Child::node)
        .filter_map(|child| doc.text(child.id()))
        .collect::<Vec<_>>()
        .join("\n")
}
