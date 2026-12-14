//! `editor-cli --profile clm` run as the application runs it: one request on its input, the answer on its output, and
//! the same answer the printer, the reader and the writers give in the program itself.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use ed_api::{Args, Registry};
use ed_bind_server::pass::{base64, unbase64_usual};
use ed_bind_server::{FileKind, Pictures, Wanted};
use ed_clm_cli::product::plugins;
use ed_model::{AttrValue, Document};
use serde_json::{Value, json};

fn fonts() -> PathBuf {
    PathBuf::from(format!("{}/../../fixtures/fonts", env!("CARGO_MANIFEST_DIR")))
}

/// What the program answered and how it ended: its output, its exit code, its error line.
fn ed(args: &[&str], input: &[u8]) -> (Vec<u8>, i32, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_editor-cli"))
        .args(["--profile", "clm"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.stdout, out.status.code().unwrap(), String::from_utf8(out.stderr).unwrap())
}

/// The answer of a request that must succeed.
fn ok(args: &[&str], input: &[u8]) -> Vec<u8> {
    let (out, code, why) = ed(args, input);
    assert_eq!(code, 0, "{args:?}: {why}");
    out
}

fn json_of(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap()
}

fn fonts_arg() -> String {
    fonts().display().to_string()
}

const ARABIC: &str = r#"{"type":"doc","content":[
    {"type":"heading","attrs":{"level":1},"content":[{"type":"text","text":"عقد إيجار"}]},
    {"type":"paragraph","attrs":{"textAlign":"right"},"content":[
        {"type":"text","text":"المستأجر: "},
        {"type":"variable","attrs":{"id":"tenant","name":"اسم المستأجر","type":"text"}},
        {"type":"text","text":" يلتزم بالدفع."}]},
    {"type":"mystery"}]}"#;

const BILINGUAL: &str = r#"{"type":"doc","content":[
    {"type":"parallelRow","attrs":{"section":"s-1","gap":"lg"},"content":[
        {"type":"parallelCell","attrs":{"lang":"ar"},"content":[{"type":"paragraph","content":[{"type":"text","text":"يدفع المستأجر الأجرة"}]}]},
        {"type":"parallelCell","attrs":{"lang":"en"},"content":[{"type":"paragraph","content":[{"type":"text","text":"The tenant pays the rent"}]}]}]}]}"#;

const SHEETS: &str = r#"{"type":"doc","attrs":{"pdfSheets":[{"width":595,"height":842},{"width":842,"height":595}],
    "blockVariables":[{"id":"sign","name":"توقيع","type":"signature","x":255,"y":730,"width":250,"height":80,
        "settings":{"page":2,"widthPct":0.25,"heightPct":0.1,"relativeXPct":0.5,"relativeYPct":0.75}}]},
    "content":[{"type":"pdfPage","attrs":{"number":1}},{"type":"pdfPage","attrs":{"number":2}}]}"#;

/// The document the program itself makes of the old JSON, set in the fixtures' fonts.
fn read_in(old: &str) -> Document {
    let fonts = ed_bind_cli::fonts(&fonts()).unwrap();
    let written = serde_json::from_str::<Value>(old).unwrap().to_string();
    ed_clm_cli::reader_in(Some(fonts))(written.as_bytes()).unwrap().0
}

fn imported(old: &str, want: &str) -> (Vec<u8>, Value) {
    let said = json_of(&ok(&["import", "--fonts", &fonts_arg(), "--want", want], old.as_bytes()));
    (unbase64_usual(said["snapshot"].as_str().unwrap()).unwrap(), said)
}

#[test]
fn import_makes_the_snapshot_the_reader_makes_and_says_what_was_left_out() {
    let (snapshot, said) = imported(ARABIC, "text,fields");
    assert_eq!(snapshot, read_in(ARABIC).snapshot());
    assert_eq!(said["left_out"].as_object().unwrap().values().filter_map(Value::as_u64).sum::<u64>(), 1);
    let text = said["text"].as_str().unwrap();
    assert!(text.contains("عقد إيجار") && text.contains("يلتزم بالدفع"), "{text}");
    assert_eq!(said["fields"][0]["id"], "tenant");
    let (bilingual, said) = imported(BILINGUAL, "text");
    assert_eq!(bilingual, read_in(BILINGUAL).snapshot());
    let text = said["text"].as_str().unwrap();
    assert!(text.contains("يدفع المستأجر الأجرة") && text.contains("The tenant pays the rent"), "{text}");
}

#[test]
fn read_tells_the_old_json_the_places_and_what_plugins_answer_of_a_snapshot() {
    let registry = Registry::build(&plugins()).unwrap();
    let doc = read_in(ARABIC);
    let set_in = ed_bind_cli::fonts(&fonts()).unwrap();
    let said = json_of(&ok(
        &["read", "--fonts", &fonts_arg(), "--want", "old,places,html,images,clauses"],
        &doc.snapshot(),
    ));
    assert_eq!(said["old"], ed_clm_cli::writer_in(Some(std::sync::Arc::clone(&set_in)))(&doc));
    assert_eq!(said["places"], ed_bind_cli::placer(set_in, &plugins())(&doc));
    assert!(said["html"].as_str().unwrap().contains("عقد إيجار"));
    assert_eq!((said["images"].as_array().unwrap().len(), said["clauses"].as_array().unwrap().len()), (0, 0));
    // Read without fonts, what needs none is told; a page's place needs them.
    let words = json_of(&ok(&["read", "--want", "text,fields"], &doc.snapshot()));
    assert_eq!(words["fields"][0]["id"], "tenant");
    assert_eq!(ed(&["read", "--want", "places"], &doc.snapshot()).1, 1);
    // A contract of PDF pages: each page as large as its sheet, its field on the second.
    let sheets = read_in(SHEETS);
    let placed = json_of(&ok(&["read", "--fonts", &fonts_arg(), "--want", "places"], &sheets.snapshot()));
    let sizes: Vec<(f64, f64)> = placed["places"]["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|page| (page["width"].as_f64().unwrap(), page["height"].as_f64().unwrap()))
        .collect();
    assert_eq!(sizes, [(595.0, 842.0), (842.0, 595.0)]);
    assert_eq!(placed["places"]["fields"][0]["page"], 1);
    let blocks = registry.ask(&ed_api::Name::new("blocks"), &sheets, &Args::new()).unwrap();
    assert_eq!(
        json_of(&ok(&["read", "--want", "blocks"], &sheets.snapshot()))["blocks"].as_array().unwrap().len(),
        blocks.len()
    );
}

/// A Word letterhead: a picture over the whole sheet, behind the text, at the head of every page.
const LETTERHEAD: &str = r#"{"type":"doc","attrs":{"dir":"rtl","wordPageHeader":{"content":[{"type":"paragraph","attrs":{"dir":"rtl"},"content":[{"type":"text","text":"شركة الأمل"}]}],
    "images":[{"src":"/media/letterhead.png","width":595,"height":842,"x":0,"y":0,"page":true,"behind":true}]}},
  "content":[{"type":"paragraph","content":[{"type":"text","text":"نص فوق الترويسة"}]},{"type":"pageBreak"},{"type":"paragraph","content":[{"type":"text","text":"الصفحة الثانية"}]}]}"#;

#[test]
fn print_makes_the_same_files_byte_for_byte_as_the_printer() {
    let registry = Registry::build(&plugins()).unwrap();
    let print = ed_bind_cli::printer(&fonts(), ed_clm_cli::import::picture_bytes).unwrap();
    let page =
        std::fs::read(format!("{}/../../fixtures/images/red.png", env!("CARGO_MANIFEST_DIR"))).unwrap();
    for (old, pictures) in [
        (ARABIC, json!({})),
        (BILINGUAL, json!({})),
        (SHEETS, json!({"/pdf-page/1": base64(&page), "/pdf-page/2": base64(&page)})),
        (LETTERHEAD, json!({"/media/letterhead.png": base64(&page)})),
    ] {
        let doc = read_in(old);
        let values = if old == ARABIC { json!({"tenant": "شركة الأمل"}) } else { json!({}) };
        let body = json!({
            "snapshot": base64(&doc.snapshot()),
            "pictures": pictures,
            "clean": true,
            "title": "عقد",
            "values": values,
        });
        let sent: Pictures =
            pictures.as_object().unwrap().iter().map(|(src, _)| (src.clone(), page.clone())).collect();
        for (kind, file, magic) in
            [("pdf", FileKind::Pdf, b"%PDF-".as_slice()), ("docx", FileKind::Word, b"PK".as_slice())]
        {
            let made = ok(&["print", kind, "--fonts", &fonts_arg()], body.to_string().as_bytes());
            let wanted = Wanted {
                kind: file,
                pictures: sent.clone(),
                clean: true,
                title: Some("عقد".to_owned()),
                values: values
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(id, v)| (id.clone(), v.as_str().unwrap().to_owned()))
                    .collect(),
                ..Wanted::default()
            };
            assert!(made.starts_with(magic));
            if old == LETTERHEAD && kind == "pdf" {
                assert!(
                    made.windows(6).filter(|at| at == b"/Image").count() >= 2,
                    "the letterhead on both pages"
                );
            }
            assert!(made == print(&doc, &registry, &wanted).unwrap(), "{kind} of {old}");
        }
    }
    // A page of a contract that is a PDF whose picture was not sent along is refused, not printed empty.
    let doc = read_in(SHEETS);
    let (_, code, why) = ed(
        &["print", "pdf", "--fonts", &fonts_arg()],
        json!({"snapshot": base64(&doc.snapshot())}).to_string().as_bytes(),
    );
    assert_eq!((code, why.trim()), (2, "the picture /pdf-page/1 was not sent along"));
}

/// Whether bytes hold these words anywhere.
fn holds(bytes: &[u8], words: &str) -> bool {
    bytes.windows(words.len()).any(|at| at == words.as_bytes())
}

/// A clause that may be left and was, one that was taken, and a paragraph to comment on and suggest in.
const AGREED: &str = r#"{"type":"doc","content":[
    {"type":"paragraph","content":[
        {"type":"text","text":"المستأجر: "},
        {"type":"variable","attrs":{"id":"tenant","name":"اسم المستأجر","type":"text"}},
        {"type":"text","text":" يلتزم بالدفع."}]},
    {"type":"clause","attrs":{"id":"left","optional":true,"optionalValue":false},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"بند متروك"}]},
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"نص البند المتروك"}]}]}]},
    {"type":"clause","attrs":{"id":"taken","optional":true,"optionalValue":true},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"بند مقبول"}]},
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"نص البند المقبول"}]}]}]}]}"#;

#[test]
fn outsider_keeps_only_what_was_agreed_and_fills_the_values() {
    use ed_base::{ActorId, ElemId};
    use ed_model::{Op, Side, TextProps};
    let registry = Registry::build(&plugins()).unwrap();
    let doc = read_in(AGREED);
    let block = ed_api::text_blocks(&doc)[0].id();
    let word = |text: &str| AttrValue::Str(text.into());
    let mut tx =
        ed_api::Tx::new(registry.schema(), &[], ActorId::new(200), &doc, 1, None, None).within(&registry);
    let comment = Args::new()
        .with("ref", word(&block.to_string()))
        .with("quote", word("يلتزم"))
        .with("text", word("ملاحظة داخلية سرية"))
        .with("who", word("كاتب"));
    tx.run("add-comment", &comment).unwrap();
    // An open suggestion that would write words into the first paragraph.
    let (actor, at) = (ActorId::new(99), tx.doc().anchor_at(block, 3, Side::Before).unwrap());
    let id = ElemId::new(actor, 1).unwrap();
    let insert = Op::InsertText {
        id0: ElemId::new(actor, 2).unwrap(),
        at,
        text: "اقتراح لم يقبل".into(),
        props: TextProps::Inherit,
    };
    let noted = tx
        .doc()
        .apply_all(&[Op::OpenSuggestion { id, data: None }, Op::Suggest { id, op: Box::new(insert) }])
        .unwrap();
    let asked =
        |name: &str, doc: &Document| registry.ask(&ed_api::Name::new(name), doc, &Args::new()).unwrap().len();
    assert_eq!((asked("comments", &noted), asked("suggestions", &noted)), (1, 1));
    let all = noted.snapshot();
    for words in ["ملاحظة داخلية سرية", "اقتراح لم يقبل", "نص البند المتروك"]
    {
        assert!(holds(&all, words), "the working document holds {words}");
    }
    let body = json!({"snapshot": base64(&all), "values": {"tenant": {"value": "شركة الأمل", "reference_id": "ref-7"}, "gone-long-ago": "x"}});
    let handed = ok(&["outsider"], body.to_string().as_bytes());
    // A comment, an open suggestion, a clause that was left: not one word of them in the bytes.
    for words in ["ملاحظة داخلية سرية", "اقتراح لم يقبل", "نص البند المتروك", "بند متروك"]
    {
        assert!(!holds(&handed, words), "the copy handed over holds {words}");
    }
    let copy = Document::from_snapshot(&handed).unwrap();
    assert_eq!((asked("comments", &copy), asked("suggestions", &copy), copy.ranges().count()), (0, 0, 0));
    let text = json_of(&ok(&["read", "--want", "text"], &handed))["text"].as_str().unwrap().to_owned();
    assert!(
        text.contains("شركة الأمل") && text.contains("يلتزم بالدفع") && text.contains("نص البند المقبول"),
        "{text}"
    );
    let field = |bytes: &[u8]| json_of(&ok(&["read", "--want", "fields"], bytes))["fields"][0].clone();
    assert!(field(&handed)["data"].as_str().unwrap().contains("ref-7"), "{}", field(&handed));
    // A value the application keeps as none empties the field, as `inject` does.
    let emptied = json!({"snapshot": base64(&handed), "values": {"tenant": null}});
    assert_eq!(field(&ok(&["outsider"], emptied.to_string().as_bytes()))["value"], Value::Null);
}

#[test]
fn replace_blocks_changes_only_the_named_blocks_and_keeps_comments_elsewhere() {
    use ed_base::ActorId;
    let registry = Registry::build(&plugins()).unwrap();
    let doc = read_in(AGREED);
    let blocks = ed_api::text_blocks(&doc);
    let (first, kept) = (blocks[0].id(), blocks[2].id());
    let word = |text: &str| AttrValue::Str(text.into());
    let mut tx =
        ed_api::Tx::new(registry.schema(), &[], ActorId::new(200), &doc, 1, None, None).within(&registry);
    let comment = |on: ed_model::NodeId, quote: &str, text: &str| {
        Args::new()
            .with("ref", word(&on.to_string()))
            .with("quote", word(quote))
            .with("text", word(text))
            .with("who", word("كاتب"))
    };
    tx.run("add-comment", &comment(kept, "نص", "تعليق يبقى")).unwrap();
    let commented = tx.doc().clone();
    let old = json_of(&ok(&["read", "--fonts", &fonts_arg(), "--want", "old"], &commented.snapshot()))["old"]
        .clone();
    let name = old["content"][0]["attrs"]["id"].as_str().unwrap().to_owned();
    let mut changed = old.clone();
    changed["content"][0]["content"] = json!([{"type": "text", "text": "نص جديد كتبه المراجع"}]);
    let body = json!({"snapshot": base64(&commented.snapshot()), "old": changed, "blocks": [name]});
    let said = json_of(&ok(
        &["replace-blocks", "--fonts", &fonts_arg(), "--want", "text"],
        body.to_string().as_bytes(),
    ));
    let after =
        Document::from_snapshot(&unbase64_usual(said["snapshot"].as_str().unwrap()).unwrap()).unwrap();
    assert!(said["text"].as_str().unwrap().contains("نص جديد كتبه المراجع"), "{}", said["text"]);
    assert_eq!(after.text(first).unwrap(), "نص جديد كتبه المراجع");
    assert!(after.contains_node(kept) && after.ranges().filter(|(_, range)| range.is_live()).count() == 1);
    let missing =
        json!({"snapshot": base64(&commented.snapshot()), "old": changed, "blocks": ["no-such-block"]});
    assert_eq!(ed(&["replace-blocks", "--fonts", &fonts_arg()], missing.to_string().as_bytes()).1, 2);
}

#[test]
fn run_makes_a_comment_and_a_suggestion_the_outsider_copy_has_none_of() {
    let doc = read_in(AGREED);
    let block = json_of(&ok(&["read", "--want", "blocks"], &doc.snapshot()))["blocks"][0]["id"].clone();
    let run = |snapshot: &[u8], command: &str, args: Value, suggest: bool| {
        let body =
            json!({"snapshot": base64(snapshot), "command": command, "args": args, "suggest": suggest});
        ok(&["run"], body.to_string().as_bytes())
    };
    let commented = run(
        &doc.snapshot(),
        "add-comment",
        json!({"ref": block, "quote": "يلتزم", "text": "SECRET-NOTE-7731", "who": "w"}),
        false,
    );
    let suggested = run(&commented, "add-block", json!({"text": "SECRET-SUGG-7731"}), true);
    let working = Document::from_snapshot(&suggested).unwrap();
    assert_eq!((working.ranges().count(), working.suggestions().count()), (1, 1));
    let handed = ok(&["outsider"], json!({"snapshot": base64(&suggested)}).to_string().as_bytes());
    assert!(!holds(&handed, "SECRET-NOTE-7731") && !holds(&handed, "SECRET-SUGG-7731"));
    assert_eq!(
        ed(
            &["run"],
            json!({"snapshot": base64(&suggested), "command": "no-such-command"}).to_string().as_bytes()
        )
        .1,
        2
    );
}

#[test]
fn what_is_no_request_is_refused_with_exit_two_and_a_reason() {
    let fonts = fonts_arg();
    let snapshot = read_in(ARABIC).snapshot();
    let refused: [(&[&str], &[u8]); 8] = [
        (&["read", "--want", "text"], b"garbage"),
        (&["read", "--want", "text"], &snapshot[..snapshot.len() / 2]),
        (&["read", "--want", "nothing-answers-this"], &snapshot),
        (&["import", "--fonts", &fonts], b"not json"),
        (&["import", "--fonts", &fonts], &[0xff, 0xfe]),
        (&["print", "pdf", "--fonts", &fonts], b"{\"snapshot\": \"\"}"),
        (&["print", "docx", "--fonts", &fonts], b"[1, 2]"),
        (&["outsider"], b"{\"snapshot\": \"bm90IGEgc25hcHNob3Q=\"}"),
    ];
    for (args, input) in refused {
        let (out, code, why) = ed(args, input);
        assert_eq!(code, 2, "{args:?}: {why}");
        assert!(out.is_empty() && why.lines().count() == 1, "{args:?}: {why}");
    }
    // What the program is asked wrongly is its caller's mistake, not the document's.
    for args in [&["print", "pdf"][..], &["import"], &["sing"], &[]] {
        assert_eq!(ed(args, &snapshot).1, 1, "{args:?}");
    }
}

#[test]
fn save_keeps_what_an_editor_wrote_and_drops_what_a_reader_wrote() {
    use ed_api::base::{ActorId, ElemId};
    use ed_model::{Anchor, Op, TextProps, Txn};
    let blank = ed_clm_cli::product::blank_by(5).unwrap();
    let paragraph = ElemId::new(ActorId::new(5), 2).unwrap();
    let typed = |actor: u64, words: &str| {
        let op = Op::InsertText {
            id0: ElemId::new(ActorId::new(actor), 10).unwrap(),
            at: Anchor::Start(paragraph),
            text: words.into(),
            props: TextProps::Inherit,
        };
        base64(&Txn { actor: ActorId::new(actor), id: 1, base_seq: 0, ops: vec![op].into() }.encode())
    };
    let body = json!({"snapshot": base64(&blank.snapshot()), "seq": 0, "term": 1,
        "seats": {"700": "editor", "900": "reader"}, "txns": [typed(700, "EDITOR-WROTE "), typed(900, "READER-WROTE ")]});
    let said = json_of(&ok(&["save", "--want", "text"], body.to_string().as_bytes()));
    let text = said["text"].as_str().unwrap();
    assert!(text.contains("EDITOR-WROTE") && !text.contains("READER-WROTE"), "{said}");
    assert_eq!(said["refused"], json!([2]));
}
