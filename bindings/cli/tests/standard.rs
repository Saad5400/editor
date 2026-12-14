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
