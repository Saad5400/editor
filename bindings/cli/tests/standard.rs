//! `editor-cli` with no profile said: every plugin, any snapshot, no other editor's format.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "test code")]

use std::io::Write;
use std::process::{Command, Stdio};

use ed_api::base::{ActorId, ElemId};
use ed_api::model::{Document, NodePos, Op, Shape};
use ed_api::{Name, kind_id};
use ed_bind_server::pass::{base64, unbase64_usual};
use serde_json::{Value, json};

fn ed(args: &[&str], input: &[u8]) -> (Vec<u8>, i32) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_editor-cli"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.stdout, out.status.code().unwrap())
}

fn ok(args: &[&str], input: &[u8]) -> Vec<u8> {
    let (out, code) = ed(args, input);
    assert_eq!(code, 0, "{args:?}");
    out
}

/// A document of one empty paragraph.
fn blank() -> Vec<u8> {
    let founder = ActorId::new(1);
    let (root, first) = (ElemId::new(founder, 1).unwrap(), ElemId::new(founder, 2).unwrap());
    let doc = Document::new(root, kind_id(&Name::new(ed_plugin_document::NODE)));
    let op = Op::InsertNode {
        id: first,
        kind: kind_id(&Name::new(ed_plugin_paragraph::NODE)),
        shape: Shape::Inline,
        pos: NodePos::FirstIn(root),
    };
    doc.apply(&op).unwrap().0.snapshot()
}

#[test]
fn a_snapshot_is_changed_read_printed_and_copied_for_outsiders() {
    let run = |snapshot: &[u8], command: &str, args: Value, suggest: bool| {
        let body =
            json!({"snapshot": base64(snapshot), "command": command, "args": args, "suggest": suggest});
        ok(&["run"], body.to_string().as_bytes())
    };
    let written = run(&blank(), "add-block", json!({"text": "A plain paragraph"}), false);
    let suggested = run(&written, "add-block", json!({"text": "SECRET-SUGGESTION"}), true);
    let said: Value = serde_json::from_slice(&ok(&["read", "--want", "text,blocks"], &suggested)).unwrap();
    assert!(said["text"].as_str().unwrap().contains("A plain paragraph"), "{said}");
    let handed = ok(&["outsider"], json!({"snapshot": base64(&suggested)}).to_string().as_bytes());
    assert!(!handed.windows(17).any(|at| at == b"SECRET-SUGGESTION"));
    let fonts = format!("{}/../../fixtures/fonts", env!("CARGO_MANIFEST_DIR"));
    let body = json!({"snapshot": base64(&written)}).to_string();
    assert!(ok(&["print", "docx", "--fonts", &fonts], body.as_bytes()).starts_with(b"PK"));
    assert!(ok(&["print", "pdf", "--fonts", &fonts], body.as_bytes()).starts_with(b"%PDF-"));
    // Blocks named by their ids are made as another snapshot has them: the second one is new.
    let blocks: Value = serde_json::from_slice(&ok(&["read", "--want", "blocks"], &written)).unwrap();
    let names: Vec<&str> =
        blocks["blocks"].as_array().unwrap().iter().filter_map(|b| b["id"].as_str()).collect();
    let body = json!({"snapshot": base64(&blank()), "from": base64(&written), "blocks": names});
    let replaced: Value =
        serde_json::from_slice(&ok(&["replace-blocks", "--want", "text"], body.to_string().as_bytes()))
            .unwrap();
    assert!(replaced["text"].as_str().unwrap().contains("A plain paragraph"), "{replaced}");
    assert!(unbase64_usual(replaced["snapshot"].as_str().unwrap()).is_some());
    // No other editor's format, no question nobody answers, no profile of that name.
    assert_eq!(ed(&["import", "--fonts", &fonts], b"{}").1, 1);
    assert_eq!(ed(&["read", "--want", "old"], &written).1, 2);
    assert_eq!(ed(&["--profile", "no-such", "read", "--want", "text"], &written).1, 1);
}

#[test]
fn a_file_carries_the_notes_and_the_suggestions_the_application_gives() {
    use ed_api::{Args, Registry};
    use ed_bind_cli::{Profile, Standard};
    let run = |snapshot: &[u8], command: &str, args: Value| {
        let body = json!({"snapshot": base64(snapshot), "command": command, "args": args});
        ok(&["run"], body.to_string().as_bytes())
    };
    let written = run(&blank(), "add-block", json!({"text": "The price is high"}));
    let written = run(&written, "add-block", json!({"text": "Its cost is low"}));
    let blocks: Value = serde_json::from_slice(&ok(&["read", "--want", "blocks"], &written)).unwrap();
    let id = blocks["blocks"].as_array().unwrap().iter().find(|b| b["text"] == "The price is high").unwrap()
        ["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Suggested as another snapshot has the block: only the words that differ are taken out and written.
    let wanted = run(&written, "write-block", json!({"ref": id, "text": "The price is fair"}));
    let body =
        json!({"snapshot": base64(&written), "from": base64(&wanted), "blocks": [id], "suggested_by": "Ann"});
    let said: Value = serde_json::from_slice(&ok(
        &["replace-blocks", "--want", "suggestions,text"],
        body.to_string().as_bytes(),
    ))
    .unwrap();
    let told = &said["suggestions"][0];
    assert_eq!(
        (&told["who"], &told["inserted"], &told["deleted"]),
        (&json!("Ann"), &json!("fair"), &json!("high")),
        "{said}"
    );
    // Notes: on their words in their own block, with their answers; one whose words are not there
    // but in another block, and one about no words, on the first words, saying what they were about.
    let notes = json!([
        {"ref": id, "quote": "price", "who": "Ben", "text": "Which price?", "answers": [{"who": "Ann", "text": "The rent"}]},
        {"ref": id, "quote": "cost", "who": "Cy", "text": "Too much", "unplaced": "«cost» Too much"},
        {"who": "Dee", "text": "On the whole"},
    ]);
    let registry = Registry::build(&Standard.plugins()).unwrap();
    let commented = ed_bind_cli::run::noted(
        &Document::from_snapshot(&written).unwrap(),
        &registry,
        notes.as_array().unwrap(),
    )
    .unwrap();
    let comments = registry.ask(&Name::new("comments"), &commented, &Args::new()).unwrap();
    let word = |told: &ed_api::Told, key: &str| match told.said.get(key) {
        Some(ed_api::model::AttrValue::Str(said)) => said.to_string(),
        _ => String::new(),
    };
    let said: Vec<[String; 3]> =
        comments.iter().map(|one| ["who", "text", "about"].map(|key| word(one, key))).collect();
    let about = |who: &str, text: &str, about: &str| [who, text, about].map(str::to_owned);
    assert_eq!(
        said,
        [
            about("Ben", "Which price?", "price"),
            about("Ann", "The rent", "price"),
            about("Cy", "«cost» Too much", "The price is high"),
            about("Dee", "On the whole", "The price is high"),
        ]
    );
    let fonts = format!("{}/../../fixtures/fonts", env!("CARGO_MANIFEST_DIR"));
    let body = json!({"snapshot": base64(&written), "notes": notes}).to_string();
    let file = ok(&["print", "docx", "--fonts", &fonts], body.as_bytes());
    assert!(file.windows(17).any(|at| at == b"word/comments.xml"));
}

#[test]
fn a_save_keeps_what_writers_did_drops_what_others_did_and_takes_nothing_twice() {
    use ed_api::model::{Anchor, TextProps, Txn};
    let paragraph = ElemId::new(ActorId::new(1), 2).unwrap();
    let typed = |actor: u64, txn: u64, words: &str| {
        let op = Op::InsertText {
            id0: ElemId::new(ActorId::new(actor), txn * 100).unwrap(),
            at: Anchor::Start(paragraph),
            text: words.into(),
            props: TextProps::Inherit,
        };
        base64(&Txn { actor: ActorId::new(actor), id: txn, base_seq: 0, ops: vec![op].into() }.encode())
    };
    let txns = [typed(7, 1, "WRITER-ONE "), typed(9, 1, "READER-TRIED "), typed(7, 2, "WRITER-TWO ")];
    let save = |seats: Value, hash: Option<&str>, acked: Value, rebase: bool| -> Value {
        let body = json!({"snapshot": base64(&blank()), "seq": 40, "term": 3, "acked": acked,
            "seats": seats, "txns": txns, "hash": hash, "rebase": rebase});
        serde_json::from_slice(&ok(&["save", "--want", "text"], body.to_string().as_bytes())).unwrap()
    };
    let all = save(json!({"7": "writer", "9": "writer"}), None, json!({}), false);
    assert_eq!((all["seq"].as_u64(), all["same"].as_bool()), (Some(43), Some(false)));
    // The host's own state hash said back: the save is the same document the host holds.
    let host = all["state_hash"].as_str().unwrap();
    assert_eq!(
        save(json!({"7": "writer", "9": "writer"}), Some(host), json!({}), false)["same"],
        json!(true)
    );
    // A reader, or an actor nobody seated, keeps its place and writes nothing; the rest is kept.
    for seats in [json!({"7": "writer", "9": "reader"}), json!({"7": "writer"})] {
        let saved = save(seats, Some(host), json!({}), false);
        let text = saved["text"].as_str().unwrap();
        assert!(text.contains("WRITER-ONE") && text.contains("WRITER-TWO"), "{saved}");
        assert!(!text.contains("READER-TRIED"), "{saved}");
        assert_eq!(
            (saved["refused"].clone(), saved["seq"].clone(), saved["same"].clone()),
            (json!([42]), json!(43), json!(false))
        );
        assert_eq!(saved["acked"], json!({"7": 2, "9": 1}));
    }
    // Saved before: a writer's transaction is not taken again, and none is put where it was not.
    let again = save(json!({"7": "writer", "9": "writer"}), None, json!({"7": 1}), true);
    assert_eq!((again["stale"].clone(), again["seq"].clone()), (json!([0]), json!(42)));
    assert_eq!(again["text"].as_str().unwrap().matches("WRITER-ONE").count(), 0);
    assert_eq!(ed(&["save"], br#"{"snapshot": "AAAA", "seq": 0, "term": 1, "txns": []}"#).1, 2);
}
