//! A contract made into a PDF file by the server's printer.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use std::path::PathBuf;
use std::sync::Arc;

use ed_api::{Args, Registry};
use ed_bind_server::{FileKind, Hub, Refusal};
use ed_clm_server::{named, printer};
use ed_model::{AttrValue, Document};
use ed_product_clm::{blank, plugins};

fn fonts() -> PathBuf {
    PathBuf::from(format!("{}/../../../fixtures/fonts", env!("CARGO_MANIFEST_DIR")))
}

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ed-print-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A document with these paragraphs, brought over as the old editor would have stored them.
fn written(paragraphs: &[&str]) -> Document {
    let blocks: Vec<String> = paragraphs
        .iter()
        .map(|text| format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#))
        .collect();
    let old = format!(r#"{{"type":"doc","content":[{}]}}"#, blocks.join(","));
    ed_clm_import::import(&old).unwrap().0
}

#[test]
fn a_font_file_s_name_says_its_family_and_its_weight() {
    let said = |file: &str| named(file);
    assert_eq!(said("amiri.ttf"), Some(("amiri".to_owned(), false, false)));
    assert_eq!(said("Amiri-Regular.ttf"), Some(("amiri".to_owned(), false, false)));
    assert_eq!(said("amiri-bold.otf"), Some(("amiri".to_owned(), true, false)));
    assert_eq!(said("Amiri-Italic.TTF"), Some(("amiri".to_owned(), false, true)));
    assert_eq!(said("amiri-bold-italic.ttf"), Some(("amiri".to_owned(), true, true)));
    assert_eq!(said("LiberationSans-BoldItalic.ttf"), Some(("liberationsans".to_owned(), true, true)));
    assert_eq!(said("amiri-italic-bold.ttf"), Some(("amiri".to_owned(), true, true)));
    for no_font in ["amiri", "amiri.txt", ".ttf", "-bold.ttf", "amiri-heavy.ttf", "notes.md", "amiri.ttf.bak"]
    {
        assert_eq!(said(no_font), None, "{no_font}");
    }
}

#[test]
fn a_contract_is_made_into_a_pdf_file_in_the_fonts_of_a_directory() {
    let print = printer(&fonts()).unwrap();
    let registry = Registry::build(&plugins()).unwrap();
    let none = ed_bind_server::Wanted::default();
    // A short contract.
    let short = print(&written(&["A contract.", "عقد قصير."]), &registry, &none).unwrap();
    assert!(short.starts_with(b"%PDF-"), "{:?}", &short[..8]);
    assert!(short.ends_with(b"%%EOF\n") || short.ends_with(b"%%EOF"), "a whole file");
    // A long one is a longer file; the same document twice is the same file; an empty document is
    // a file too. How many pages each has is counted by `cargo xtask sync-test`, with tools from
    // outside.
    let line = "This paragraph is long enough to take several lines of the page when it is set. ".repeat(6);
    let many: Vec<&str> = (0..40).map(|_| line.as_str()).collect();
    let long_doc = written(&many);
    let long = print(&long_doc, &registry, &none).unwrap();
    assert!(long.len() > short.len(), "{} {}", long.len(), short.len());
    assert_eq!(print(&long_doc, &registry, &none).unwrap(), long);
    assert!(print(&blank().unwrap(), &registry, &none).unwrap().starts_with(b"%PDF-"));
    // A picture the document only names the address of is in the file when the application sends it
    // along, and left out when it does not: the server fetches nothing.
    let pictured = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"image","attrs":{"src":"/files/logo.png","width":120,"height":80}}]}]}"#;
    let with_picture = ed_clm_import::import(pictured).unwrap().0;
    let without = print(&with_picture, &registry, &none).unwrap();
    let logo =
        std::fs::read(format!("{}/../../../fixtures/images/red.png", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let with_file = |address: &str, file: &[u8]| ed_bind_server::Wanted {
        pictures: ed_bind_server::Pictures::from([(address.to_owned(), file.to_vec())]),
        clean: false,
        ..ed_bind_server::Wanted::default()
    };
    let sent = with_file("/files/logo.png", &logo);
    let with = print(&with_picture, &registry, &sent).unwrap();
    assert!(with.len() > without.len() + 50, "{} {}", with.len(), without.len());
    let other = with_file("/files/another.png", &logo);
    assert_eq!(print(&with_picture, &registry, &other).unwrap(), without, "a picture for another address");
    // A clean file is without the colours that mark fields: of a document with a field, another
    // file; of one without, the same.
    let fielded = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Name: "},{"type":"variable","attrs":{"id":"who","type":"text","name":"Name","value":"Ali"}}]}]}"#;
    let with_field = ed_clm_import::import(fielded).unwrap().0;
    let clean = ed_bind_server::Wanted { clean: true, ..ed_bind_server::Wanted::default() };
    assert_ne!(print(&with_field, &registry, &clean).unwrap(), print(&with_field, &registry, &none).unwrap());
    let plain = written(&["No fields here."]);
    assert_eq!(print(&plain, &registry, &clean).unwrap(), print(&plain, &registry, &none).unwrap());
    // What the application calls the file, and who wrote it, are written in it.
    let about = |title: Option<&str>, author: Option<&str>| ed_bind_server::Wanted {
        title: title.map(str::to_owned),
        author: author.map(str::to_owned),
        ..ed_bind_server::Wanted::default()
    };
    let has = |file: &[u8], words: &str| file.windows(words.len()).any(|window| window == words.as_bytes());
    let named = print(&plain, &registry, &about(Some("Lease-of-2026"), Some("Qanoniah-Legal"))).unwrap();
    assert!(has(&named, "Lease-of-2026") && has(&named, "Qanoniah-Legal"));
    let unnamed = print(&plain, &registry, &none).unwrap();
    assert!(!has(&unnamed, "Lease-of-2026") && !has(&unnamed, "Qanoniah-Legal"));
    let authored = print(&plain, &registry, &about(None, Some("Qanoniah-Legal"))).unwrap();
    assert!(!has(&authored, "Lease-of-2026") && has(&authored, "Qanoniah-Legal"));
}

#[test]
fn a_file_of_secrets_holds_the_one_in_use_and_those_still_good() {
    use ed_clm_server::secrets;
    let (new, old) = ("n".repeat(32), "o".repeat(40));
    // One secret, with the line's end a file has.
    assert_eq!(secrets(format!("{new}\n").as_bytes()), Ok((new.clone().into_bytes(), vec![])));
    // The first line's is the one in use; those under it are still good. Empty lines and the room
    // around a secret are nothing.
    let both = format!("\n  {new} \r\n\n{old}\n");
    assert_eq!(secrets(both.as_bytes()), Ok((new.clone().into_bytes(), vec![old.clone().into_bytes()])));
    // None at all, or one too short to be a secret — whichever line it is on — is no file of secrets.
    assert!(secrets(b"").is_err() && secrets(b" \n\n").is_err());
    assert!(secrets("s".repeat(31).as_bytes()).is_err());
    assert!(secrets(format!("{new}\nshort").as_bytes()).is_err());
    assert!(secrets("s".repeat(32).as_bytes()).is_ok());
}

#[test]
fn the_file_to_sign_is_without_the_clauses_that_were_left() {
    let json = r#"{"type":"doc","content":[
      {"type":"paragraph","content":[{"type":"text","text":"Agreed opening."}]},
      {"type":"clause","attrs":{"id":"left","optional":true,"optionalValue":false},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"Left title"}]},
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"Left wording."}]}]}
      ]},
      {"type":"clause","attrs":{"id":"taken","optional":true,"optionalValue":true},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"Taken title"}]},
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"Taken wording."}]}]}
      ]},
      {"type":"clause","attrs":{"id":"open","optional":true},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"Unanswered title"}]},
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"Unanswered wording."}]}]}
      ]},
      {"type":"clause","attrs":{"id":"must","optionalValue":false},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"Fixed title"}]},
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"Fixed wording."}]}]}
      ]}
    ]}"#;
    let doc = ed_clm_import::import(json).unwrap().0;
    let registry = Registry::build(&plugins()).unwrap();
    let texts = |doc: &Document| -> Vec<String> {
        ed_api::text_nodes(doc).into_iter().map(|node| doc.text(node).unwrap_or_default()).collect()
    };
    let before = texts(&doc);
    assert!(before.contains(&"Left wording.".to_owned()) && before.len() == 9, "{before:?}");
    // The clause that may be left and was is gone, title and wording; one that was taken, one not
    // answered yet and one that may not be left at all stay. The document itself is as it was.
    let agreed = ed_clm_server::without_left(&doc, &registry);
    let expected = [
        "Agreed opening.",
        "Taken title",
        "Taken wording.",
        "Unanswered title",
        "Unanswered wording.",
        "Fixed title",
        "Fixed wording.",
    ];
    assert_eq!(texts(&agreed), expected);
    assert_eq!(texts(&doc), before);
    agreed.check().unwrap();
    // The titles after it count on without it.
    let numbers = |doc: &Document| -> Vec<String> {
        let labels = registry.layouts().labels(doc);
        ed_api::text_nodes(doc).iter().filter_map(|node| labels.get(node).map(ToString::to_string)).collect()
    };
    assert_eq!(numbers(&agreed), ["1.", "2.", "3."]);
    // A document with nothing left is itself; so the files are: clean and not, a contract without
    // such a clause differs only by its fields' colours, one with it by more.
    let plain = written(&["Nothing was left."]);
    assert_eq!(texts(&ed_clm_server::without_left(&plain, &registry)), ["Nothing was left."]);
    let print = printer(&fonts()).unwrap();
    let word = |clean: bool| ed_bind_server::Wanted {
        kind: FileKind::Word,
        clean,
        ..ed_bind_server::Wanted::default()
    };
    let (kept, signed) =
        (print(&doc, &registry, &word(false)).unwrap(), print(&doc, &registry, &word(true)).unwrap());
    assert!(signed.len() < kept.len(), "{} {}", signed.len(), kept.len());
    assert_eq!(print(&agreed, &registry, &word(true)).unwrap(), signed);
    let pdf = |clean: bool| ed_bind_server::Wanted { clean, ..ed_bind_server::Wanted::default() };
    assert_eq!(print(&agreed, &registry, &pdf(true)).unwrap(), print(&doc, &registry, &pdf(true)).unwrap());
    assert_ne!(print(&agreed, &registry, &pdf(false)).unwrap(), print(&doc, &registry, &pdf(false)).unwrap());
}

/// A clause that was left is out of the file to sign with everything in its body: the tables
/// among its blocks and at its end, and a clause inside it, though that one was taken.
#[test]
fn the_file_to_sign_is_without_the_tables_and_the_clauses_inside_a_clause_that_was_left() {
    let p = |text: &str| format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#);
    let table = |text: &str| {
        let cell = format!(r#"{{"type":"tableCell","content":[{}]}}"#, p(text));
        format!(r#"{{"type":"table","content":[{{"type":"tableRow","content":[{cell}]}}]}}"#)
    };
    let clause = |attrs: &str, title: &str, body: &[String]| {
        let title = format!(r#"{{"type":"clauseTitle","content":[{{"type":"text","text":"{title}"}}]}}"#);
        let body = format!(r#"{{"type":"clauseBody","content":[{}]}}"#, body.join(","));
        format!(r#"{{"type":"clause","attrs":{{{attrs}}},"content":[{title},{body}]}}"#)
    };
    let inner =
        clause(r#""id":"inner","optional":true,"optionalValue":true"#, "Inner title", &[p("Inner wording.")]);
    let left = clause(
        r#""id":"left","optional":true,"optionalValue":false"#,
        "Left title",
        &[p("Left wording."), table("Left cell"), p("Left more."), inner, table("Left last cell")],
    );
    let kept = clause(r#""id":"kept""#, "Kept title", &[p("Kept wording."), table("Kept cell")]);
    let whole = |parts: &[String]| format!(r#"{{"type":"doc","content":[{}]}}"#, parts.join(","));
    let around = [p("Agreed opening."), table("Agreed cell"), p("Agreed end.")];
    let with = whole(&[around[0].clone(), left, around[1].clone(), kept.clone(), around[2].clone()]);
    let without = whole(&[around[0].clone(), around[1].clone(), kept, around[2].clone()]);
    let (doc, never) = (ed_clm_import::import(&with).unwrap().0, ed_clm_import::import(&without).unwrap().0);
    let registry = Registry::build(&plugins()).unwrap();
    let print = printer(&fonts()).unwrap();
    let asked = |doc: &Document, kind: FileKind, clean: bool| {
        let wanted = ed_bind_server::Wanted { kind, clean, ..ed_bind_server::Wanted::default() };
        print(doc, &registry, &wanted).unwrap()
    };
    let read =
        |doc: &Document, kind: FileKind, clean: bool| String::from_utf8(asked(doc, kind, clean)).unwrap();
    // Its words: nothing of the clause that was left, everything else, the kept clause counted first.
    let expected = "Agreed opening.\nAgreed cell\n1. Kept title\nKept wording.\nKept cell\nAgreed end.";
    assert_eq!(read(&doc, FileKind::Text, true), expected);
    for gone in [
        "Left title",
        "Left wording.",
        "Left cell",
        "Left more.",
        "Inner title",
        "Inner wording.",
        "Left last cell",
    ] {
        assert!(read(&doc, FileKind::Text, false).contains(gone), "{gone} is in the file under review");
        assert!(!read(&doc, FileKind::Html, true).contains(gone), "{gone} is in the HTML to sign");
    }
    // As HTML two tables are left of four, and its words are those of a contract that never
    // held the clause.
    assert_eq!(read(&doc, FileKind::Html, true).matches("<table").count(), 2);
    assert_eq!(read(&doc, FileKind::Html, false).matches("<table").count(), 4);
    assert_eq!(read(&doc, FileKind::Text, true), read(&never, FileKind::Text, true));
    // Every file to sign — the PDF and the Word file among them — is made of the document
    // without the clause: two tables in it, and none of the clause's blocks.
    let agreed = ed_clm_server::without_left(&doc, &registry);
    let tables = |doc: &Document| {
        let ed_api::model::Body::Blocks(children) = doc.root().body() else { panic!("blocks expected") };
        let live = children.iter().map(ed_api::model::Child::node).filter(|node| node.is_live());
        live.filter(|node| matches!(node.body(), ed_api::model::Body::Grid(_))).count()
    };
    assert_eq!((tables(&doc), tables(&agreed)), (4, 2));
    for kind in [FileKind::Pdf, FileKind::Word, FileKind::Html, FileKind::Text] {
        assert_eq!(asked(&doc, kind, true), asked(&agreed, kind, true), "{kind:?}");
        assert!(asked(&doc, kind, true).len() < asked(&doc, kind, false).len(), "{kind:?}");
    }
    agreed.check().unwrap();
}

#[test]
fn a_contract_is_handed_over_as_its_words_and_as_html() {
    let json = r#"{"type":"doc","content":[
      {"type":"heading","attrs":{"level":2},"content":[{"type":"text","text":"Sale"}]},
      {"type":"paragraph","content":[
        {"type":"text","text":"Between "},
        {"type":"variable","attrs":{"id":"p1","name":"Party","type":"text","value":"Acme <Ltd>"}},
        {"type":"text","text":" and ","marks":[{"type":"bold"}]},
        {"type":"image","attrs":{"src":"/media/1/logo.png","width":20,"height":20,"alt":"a logo"}}
      ]},
      {"type":"orderedList","content":[
        {"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"first"}]}]},
        {"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"second"}]}]}
      ]},
      {"type":"table","content":[
        {"type":"tableRow","content":[
          {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"a"}]},
                                         {"type":"paragraph","content":[{"type":"text","text":"b"}]}]},
          {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"c"}]}]}]},
        {"type":"tableRow","content":[
          {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"d"}]}]},
          {"type":"tableCell"}]}
      ]},
      {"type":"clause","attrs":{"id":"left","optional":true,"optionalValue":false},"content":[
        {"type":"clauseTitle","content":[{"type":"text","text":"Left title"}]},
        {"type":"clauseBody","content":[{"type":"paragraph","content":[{"type":"text","text":"Left wording."}]}]}
      ]}
    ]}"#;
    let doc = ed_clm_import::import(json).unwrap().0;
    let registry = Registry::build(&plugins()).unwrap();
    let print = printer(&fonts()).unwrap();
    let asked = |kind: FileKind, clean: bool| {
        let wanted = ed_bind_server::Wanted { kind, clean, ..ed_bind_server::Wanted::default() };
        String::from_utf8(print(&doc, &registry, &wanted).unwrap()).unwrap()
    };
    // A block a line: a field as the words it shows, a picture as what it is said to show, an item
    // after its number, a row a line with a tab between its cells.
    let words = asked(FileKind::Text, false);
    let expected =
        "Sale\nBetween Acme <Ltd> and a logo\n1. first\n2. second\na b\tc\nd\t\nLeft title\nLeft wording.";
    assert_eq!(words, expected);
    // The file to sign is without the clause that was left.
    assert_eq!(asked(FileKind::Text, true), expected.rsplitn(3, '\n').nth(2).unwrap());
    // As HTML: titles, lists and tables as such, looks kept, what is written made safe.
    let html = asked(FileKind::Html, true);
    // A title of the old editor's is not bold, and says so to whoever reads the HTML.
    let title = r#"<h2 dir="ltr"><span style="font-weight:normal;">Sale</span></h2>"#;
    assert!(html.contains(title) && html.contains("<ol") && html.contains("<table"), "{html}");
    assert!(html.contains("Acme &lt;Ltd&gt;") && !html.contains("<Ltd>"), "{html}");
    // What only makes a field a field again where it is pasted — its name for the application, who
    // fills it — is not sent to a reader.
    assert!(!html.contains("data-ed-") && !html.contains("p1") && !html.contains("Party"), "{html}");
    assert!(html.contains("<b>") || html.contains("font-weight"), "{html}");
    assert!(!html.contains("Left wording") && asked(FileKind::Html, false).contains("Left wording"));
    assert_eq!(FileKind::Html.media(), "text/html; charset=utf-8");
    assert_eq!(FileKind::Text.media(), "text/plain; charset=utf-8");
}

#[test]
fn a_picture_behind_every_page_and_a_cover_before_the_first_are_in_the_file() {
    let registry = Registry::build(&plugins()).unwrap();
    let print = printer(&fonts()).unwrap();
    let doc = written(&["A contract of one page."]);
    let logo =
        std::fs::read(format!("{}/../../../fixtures/images/red.png", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let sent = |backdrop: Option<&str>, cover: Option<&str>| ed_bind_server::Wanted {
        pictures: ed_bind_server::Pictures::from([("/brand/paper.png".to_owned(), logo.clone())]),
        backdrop: backdrop.map(str::to_owned),
        cover: cover.map(str::to_owned),
        ..ed_bind_server::Wanted::default()
    };
    let pages = |file: &[u8]| {
        let text = String::from_utf8_lossy(file);
        let at = text.find("/Count ").unwrap();
        text[at + 7..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<usize>().unwrap()
    };
    let plain = print(&doc, &registry, &sent(None, None)).unwrap();
    let behind = print(&doc, &registry, &sent(Some("/brand/paper.png"), None)).unwrap();
    let covered = print(&doc, &registry, &sent(None, Some("/brand/paper.png"))).unwrap();
    let both = print(&doc, &registry, &sent(Some("/brand/paper.png"), Some("/brand/paper.png"))).unwrap();
    assert_eq!([pages(&plain), pages(&behind), pages(&covered), pages(&both)], [1, 1, 2, 2]);
    assert!(behind.len() > plain.len() + 50 && covered.len() > plain.len() + 50);
    assert!(both.len() > covered.len(), "the picture is behind the page after the cover too");
    // A picture that was not sent along is said, not left out in silence.
    let missing = print(&doc, &registry, &sent(Some("/brand/other.png"), None));
    assert_eq!(missing, Err("the picture /brand/other.png was not sent along".to_owned()));
    assert!(print(&doc, &registry, &sent(None, Some("/brand/other.png"))).is_err());
    if let Ok(dir) = std::env::var("ED_KEEP_FILES") {
        std::fs::write(format!("{dir}/both.pdf"), &both).unwrap();
    }
}

/// The cases of the old editor's PDF accuracy suite that are about the file itself: a contract
/// that is a PDF comes out a page for a page, each as large as the file's own pages and not made
/// smaller, with a cover before them where one is asked for.
#[test]
fn a_contract_that_is_a_pdf_comes_out_a_page_for_a_page_as_large_as_its_own() {
    let registry = Registry::build(&plugins()).unwrap();
    let print = printer(&fonts()).unwrap();
    let logo =
        std::fs::read(format!("{}/../../../fixtures/images/red.png", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let pages: Vec<String> =
        (1..=3).map(|number| format!(r#"{{"type":"pdfPage","attrs":{{"number":{number}}}}}"#)).collect();
    let json =
        |sheet: &str| format!(r#"{{"type":"doc","attrs":{{{sheet}}},"content":[{}]}}"#, pages.join(","));
    let sent = |cover: bool| {
        let mut pictures = ed_bind_server::Pictures::new();
        for number in 1..=3 {
            pictures.insert(format!("{}{number}", ed_clm_import::PDF_PAGE), logo.clone());
        }
        pictures.insert("/brand/cover.png".to_owned(), logo.clone());
        ed_bind_server::Wanted {
            pictures,
            cover: cover.then(|| "/brand/cover.png".to_owned()),
            ..ed_bind_server::Wanted::default()
        }
    };
    // Every page's size, as the file says it, in whole points.
    let sizes = |file: &[u8]| -> Vec<(i64, i64)> {
        let text = String::from_utf8_lossy(file);
        let boxes = text.match_indices("/MediaBox").map(|(at, _)| {
            let inside = text[at..].split('[').nth(1).unwrap().split(']').next().unwrap();
            let sides: Vec<f64> = inside.split_whitespace().map(|side| side.parse().unwrap()).collect();
            #[allow(clippy::cast_possible_truncation, reason = "a page's sides in points")]
            let whole = |side: f64| side.round() as i64;
            (whole(sides[2] - sides[0]), whole(sides[3] - sides[1]))
        });
        boxes.collect()
    };
    for (sheet, size) in [("", (595, 842)), (r#""pdfSheet":{"width":612,"height":792}"#, (612, 792))] {
        let (doc, _) = ed_clm_import::import(&json(sheet)).unwrap();
        let file = print(&doc, &registry, &sent(false)).unwrap();
        assert_eq!(sizes(&file), vec![size; 3], "a page for a page, as large as the file's: {sheet}");
        let covered = print(&doc, &registry, &sent(true)).unwrap();
        assert_eq!(sizes(&covered), vec![size; 4], "a cover before them, as large as they are");
    }
    // A file whose second page lay on its side: on the screen it is fitted to the sheet; in the
    // file made of the document it is as large as it was, and the others as they were.
    let mixed = r#""pdfSheets":[{"width":595,"height":842},{"width":842,"height":595},{"width":595,"height":842,"rotation":90}]"#;
    let signed = r#""blockVariables":[{"id":"sign","name":"Sign here","type":"text","value":"SIGNED",
        "settings":{"page":2,"relativeXPct":0.5,"relativeYPct":0.5,"widthPct":0.25,"heightPct":0.1}}],"#;
    let (doc, _) = ed_clm_import::import(&json(&format!("{signed}{mixed}"))).unwrap();
    let file = print(&doc, &registry, &sent(false)).unwrap();
    assert_eq!(sizes(&file), [(595, 842), (842, 595), (842, 595)]);
    if let Ok(dir) = std::env::var("ED_KEEP_FILES") {
        std::fs::write(format!("{dir}/mixed.pdf"), &file).unwrap();
    }
    assert_eq!(
        sizes(&print(&doc, &registry, &sent(true)).unwrap()),
        [(595, 842), (595, 842), (842, 595), (842, 595)]
    );
    // The picture behind every page is as large as each page, the ones of another size too.
    let mut behind = sent(false);
    behind.backdrop = Some("/brand/cover.png".to_owned());
    let papered = print(&doc, &registry, &behind).unwrap();
    assert_eq!(sizes(&papered), [(595, 842), (842, 595), (842, 595)]);
    if let Ok(dir) = std::env::var("ED_KEEP_FILES") {
        std::fs::write(format!("{dir}/mixed-behind.pdf"), &papered).unwrap();
    }
    // A contract of words on a sheet of its own size: its pages, the cover before them and the
    // picture behind them are all as large as that sheet — none is set on A4 and none made smaller.
    let lines: Vec<String> = (0..90)
        .map(|line| format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"line {line}"}}]}}"#))
        .collect();
    let words = format!(
        r#"{{"type":"doc","attrs":{{"pageLayout":{{"width":816,"height":1056}}}},"content":[{}]}}"#,
        lines.join(",")
    );
    let (doc, _) = ed_clm_import::import(&words).unwrap();
    let plain = sizes(&print(&doc, &registry, &ed_bind_server::Wanted::default()).unwrap());
    assert!(plain.len() >= 2 && plain.iter().all(|size| *size == (612, 792)), "{plain:?}");
    let dressed = ed_bind_server::Wanted {
        pictures: ed_bind_server::Pictures::from([("/brand/paper.png".to_owned(), logo.clone())]),
        backdrop: Some("/brand/paper.png".to_owned()),
        cover: Some("/brand/paper.png".to_owned()),
        ..ed_bind_server::Wanted::default()
    };
    let dressed = sizes(&print(&doc, &registry, &dressed).unwrap());
    assert_eq!(dressed, vec![(612, 792); plain.len() + 1], "a cover more, every page the sheet's size");
    // A page whose picture was not sent along is said, not printed empty.
    let (doc, _) = ed_clm_import::import(&json("")).unwrap();
    let mut short = sent(false);
    short.pictures.remove(&format!("{}2", ed_clm_import::PDF_PAGE));
    assert!(print(&doc, &registry, &short).is_err());
}

/// Where an application places its own boxes — a signature's, a form's — is told by where the
/// fields stand on the pages of the file: the page, and the box in points on a page as large
/// as the file's.
#[test]
fn the_fields_of_a_contract_are_told_where_they_stand_on_the_pages_of_its_file() {
    let place = ed_clm_server::placer(ed_clm_server::fonts(&fonts()).unwrap());
    let field = |id: &str| {
        format!(
            r#"{{"type":"variable","attrs":{{"id":"{id}","name":"{id}","type":"text","width":120,"height":20}}}}"#
        )
    };
    let line = |text: &str, more: &str| {
        format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}{more}]}}"#)
    };
    let mut blocks = vec![line("Signed by ", &format!(",{}", field("first")))];
    blocks.extend((0..70).map(|at| line(&format!("line {at}"), "")));
    blocks.push(line("And by ", &format!(",{}", field("last"))));
    let json = format!(r#"{{"type":"doc","content":[{}]}}"#, blocks.join(","));
    let (doc, _) = ed_clm_import::import(&json).unwrap();
    let told = place(&doc);
    let pages = told["pages"].as_array().unwrap();
    assert!(pages.len() >= 2, "{told}");
    assert_eq!((pages[0]["width"].as_f64(), pages[0]["height"].as_f64()), (Some(595.0), Some(842.0)));
    let fields = told["fields"].as_array().unwrap();
    let of = |id: &str| fields.iter().find(|field| field["id"] == id).unwrap();
    let number = |field: &serde_json::Value, name: &str| field[name].as_f64().unwrap();
    let (first, last) = (of("first"), of("last"));
    assert_eq!((first["page"].as_u64(), last["page"].as_u64()), (Some(0), Some(pages.len() as u64 - 1)));
    // On the first line of the text's room, after the words before it, as wide as it was said.
    assert!((72.0..90.0).contains(&number(first, "y")), "{first}");
    assert!(number(first, "x") > 72.0 && number(first, "x") + number(first, "width") <= 595.0 - 72.0);
    assert!((number(first, "width") - 90.0).abs() < 1.0, "120 pixels are 90 points: {first}");
    // The file has as many pages as were told.
    let print = printer(&fonts()).unwrap();
    let registry = Registry::build(&plugins()).unwrap();
    let file = print(&doc, &registry, &ed_bind_server::Wanted::default()).unwrap();
    assert_eq!(String::from_utf8_lossy(&file).matches("/MediaBox").count(), pages.len());

    // A page of a contract that is a PDF, as large as it was: what stands on it is told on that size.
    let sheets = r#""pdfSheets":[{"width":842,"height":595}]"#;
    let signed = r#""blockVariables":[{"id":"sign","name":"Sign","type":"signature",
        "settings":{"page":1,"relativeXPct":0.5,"relativeYPct":0.5,"widthPct":0.25,"heightPct":0.1}}],"#;
    let json = format!(
        r#"{{"type":"doc","attrs":{{{signed}{sheets}}},"content":[{{"type":"pdfPage","attrs":{{"number":1}}}}]}}"#
    );
    let (doc, _) = ed_clm_import::import(&json).unwrap();
    let told = place(&doc);
    assert_eq!(told["pages"], serde_json::json!([{ "width": 842.0, "height": 595.0 }]));
    let sign = &told["fields"][0];
    let near = |name: &str, wanted: f64| (number(sign, name) - wanted).abs() < 2.0;
    assert!(sign["id"] == "sign" && near("x", 421.0) && near("y", 297.5), "{sign}");
    assert!(near("width", 210.5) && near("height", 59.5), "{sign}");
}

/// The file to sign keeps the words around a field that waits, and only the field's own
/// name is gone from the page.
#[test]
fn the_file_to_sign_keeps_the_words_beside_a_field_that_waits() {
    let registry = Registry::build(&plugins()).unwrap();
    let print = printer(&fonts()).unwrap();
    let json = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Name: "},
        {"type":"variable","attrs":{"id":"f","name":"Wanted","type":"text","width":160,"height":20}}]},
        {"type":"paragraph","content":[{"type":"text","text":"الاسم: "},
        {"type":"variable","attrs":{"id":"g","name":"Other","type":"text","width":160,"height":20}},
        {"type":"text","text":" after"}]}]}"#;
    let (doc, _) = ed_clm_import::import(json).unwrap();
    let texts = |clean: bool| -> Vec<String> {
        let wanted = ed_bind_server::Wanted { clean, ..ed_bind_server::Wanted::default() };
        let file = print(&doc, &registry, &wanted).unwrap();
        let dir = fresh(if clean { "clean-words" } else { "all-words" });
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("file.pdf");
        std::fs::write(&path, &file).unwrap();
        let read = std::process::Command::new("pdftotext").arg("-layout").arg(&path).arg("-").output();
        let Ok(read) = read else { return vec!["no pdftotext".to_owned()] };
        String::from_utf8_lossy(&read.stdout).split_whitespace().map(str::to_owned).collect()
    };
    let (all, clean) = (texts(false), texts(true));
    if all == ["no pdftotext"] {
        return;
    }
    let latin =
        |words: &[String]| -> Vec<String> { words.iter().filter(|word| word.is_ascii()).cloned().collect() };
    assert_eq!(latin(&all), ["Name:", "Wanted", "after", "Other"], "{all:?}");
    assert_eq!(latin(&clean), ["Name:", "after"], "{clean:?}");
    // The words in Arabic beside the second field are on the page both times.
    assert_eq!(all.len() - latin(&all).len(), clean.len() - latin(&clean).len());
    assert!(clean.len() > latin(&clean).len(), "{clean:?}");
}

/// A family given as one regular file has its bold and italic drawn from that file — heavier,
/// leaning — and not left plain; the words are in the file once all the same. A file of many
/// weights still gives its own bold.
#[test]
fn bold_and_italic_of_a_family_with_one_file_are_drawn_in_the_pdf() {
    let dir = fresh("one-file");
    std::fs::copy(fonts().join("CrimsonText-Regular.ttf"), dir.join("crimsontext.ttf")).unwrap();
    let registry = Registry::build(&plugins()).unwrap();
    let print = printer(&dir).unwrap();
    let file = |marks: &str| {
        let json = format!(
            r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{{"type":"text","text":"Whereas the parties agree","marks":[{marks}]}}]}}]}}"#
        );
        let (doc, _) = ed_clm_import::import(&json).unwrap();
        print(&doc, &registry, &ed_bind_server::Wanted::default()).unwrap()
    };
    let (plain, bold) = (file(""), file(r#"{"type":"bold"}"#));
    let (italic, both) = (file(r#"{"type":"italic"}"#), file(r#"{"type":"bold"},{"type":"italic"}"#));
    assert!(bold.starts_with(b"%PDF-"));
    let all = [&plain, &bold, &italic, &both];
    for (at, one) in all.iter().enumerate() {
        for other in &all[at + 1..] {
            assert!(one != other, "plain, bold, italic and both are four files");
        }
    }
    // One font is in each file: the heavier letters are the same file's, not another's.
    assert!(bold.len() < plain.len() + plain.len() / 4, "{} {}", bold.len(), plain.len());
    for (name, file) in [("plain", &plain), ("bold", &bold), ("italic", &italic), ("both", &both)] {
        let path = dir.join(format!("{name}.pdf"));
        std::fs::write(&path, file).unwrap();
        let Ok(read) = std::process::Command::new("pdftotext").arg(&path).arg("-").output() else {
            break;
        };
        let words: Vec<String> =
            String::from_utf8_lossy(&read.stdout).split_whitespace().map(str::to_owned).collect();
        assert_eq!(words, ["Whereas", "the", "parties", "agree"], "{name}");
    }
    // The fonts of the directory say which are drawn so, for whoever writes the file.
    let held = ed_clm_server::fonts(&dir).unwrap();
    let crimson = [Arc::<str>::from("crimsontext")];
    let heavy = Arc::clone(&held.chain(&crimson, true, false)[0]);
    let usual = Arc::clone(&held.chain(&crimson, false, false)[0]);
    let look = heavy.look().unwrap();
    assert_eq!((look.of, look.heavy, look.slanted), (usual.digest(), true, false));
    assert_eq!(usual.look(), None);
    // A file of many weights has a bold of its own: it wins, and only its italic leans.
    std::fs::copy(fonts().join("ReadexPro-Variable.ttf"), dir.join("readexpro.ttf")).unwrap();
    let held = ed_clm_server::fonts(&dir).unwrap();
    let readex = [Arc::<str>::from("Readex Pro")];
    let own = Arc::clone(&held.chain(&readex, true, false)[0]);
    assert_eq!((own.look(), own.weight()), (None, Some(700)));
    let leaning = held.chain(&readex, true, true)[0].look().unwrap();
    assert_eq!((leaning.of, leaning.heavy, leaning.slanted), (own.digest(), false, true));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A field with a colour of its own is cleaned like any other: the file to sign is without its
/// colour, and without its name where nobody filled it; what it was filled with stays.
#[test]
fn the_file_to_sign_is_without_a_field_s_own_colour() {
    let registry = Registry::build(&plugins()).unwrap();
    let print = printer(&fonts()).unwrap();
    let json = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Name: "},
        {"type":"variable","attrs":{"id":"f","name":"Wanted","type":"text","width":160,"height":20}},
        {"type":"text","text":" then "},
        {"type":"variable","attrs":{"id":"g","name":"Other","type":"text","value":"Given","participant_id":"p","width":160,"height":20}}]}]}"#;
    let (doc, _) = ed_clm_import::import(json).unwrap();
    let tinted = |doc: &Document, color: i64| {
        let actor = ed_base::ActorId::new(9);
        let mut tx = ed_api::Tx::new(registry.schema(), &[], actor, doc, 1, None, None).within(&registry);
        for id in ["f", "g"] {
            let args = ed_api::Args::new()
                .with("id", AttrValue::Str(Arc::from(id)))
                .with("tint", AttrValue::Int(color));
            tx.run(ed_product_clm::field::SET_FIELD, &args).unwrap();
        }
        tx.doc().clone()
    };
    let (blue, green) = (tinted(&doc, 0xA5D8_FFFF), tinted(&doc, 0xB2F2_BBFF));
    let file = |doc: &Document, clean: bool| {
        let wanted = ed_bind_server::Wanted { clean, ..ed_bind_server::Wanted::default() };
        print(doc, &registry, &wanted).unwrap()
    };
    // The colour is on the page as it is worked on, and is no part of the file to sign: cleaned,
    // the two colours are one file, and the file of the document with the usual colours.
    let same = |one: &[u8], other: &[u8]| one == other;
    assert!(!same(&file(&blue, false), &file(&green, false)), "a field's own colour is drawn");
    assert!(!same(&file(&blue, false), &file(&doc, false)));
    assert!(same(&file(&blue, true), &file(&green, true)), "and is not in the file to sign");
    assert!(same(&file(&blue, true), &file(&doc, true)));
    assert!(ed_product_clm::field::colours(&blue).contains(&ed_api::display::Color(0xA5D8_FFFF)));
    let dir = fresh("tinted");
    let path = dir.join("file.pdf");
    std::fs::write(&path, file(&blue, true)).unwrap();
    if let Ok(read) = std::process::Command::new("pdftotext").arg("-layout").arg(&path).arg("-").output() {
        let words: Vec<String> =
            String::from_utf8_lossy(&read.stdout).split_whitespace().map(str::to_owned).collect();
        assert_eq!(words, ["Name:", "then", "Given"]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A long table — forty rows, as in the old suite — is on as many pages in the file as on the
/// pages a reader sees, and each page of the file holds the rows that page holds on the screen.
#[test]
fn a_long_table_has_the_same_rows_on_each_page_of_the_file_as_on_the_screen() {
    let registry = Registry::build(&plugins()).unwrap();
    let cell = |text: &str| {
        format!(
            r#"{{"type":"tableCell","content":[{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}]}}"#
        )
    };
    let rows: Vec<String> = (1..=40)
        .map(|row| {
            format!(
                r#"{{"type":"tableRow","content":[{},{}]}}"#,
                cell(&format!("row {row}")),
                cell("words of the row")
            )
        })
        .collect();
    let json = format!(r#"{{"type":"doc","content":[{{"type":"table","content":[{}]}}]}}"#, rows.join(","));
    let (doc, _) = ed_clm_import::import(&json).unwrap();
    // The pages as the editor lays them out, in the fonts of the directory.
    let set_in = ed_clm_server::fonts(&fonts()).unwrap();
    let on_screen = ed_clm_import::stands(&doc, Some(&set_in));
    let pages = on_screen.iter().map(|(_, page, _)| *page).max().unwrap() + 1;
    assert!(pages >= 2, "forty rows are more than a page");
    let file = printer(&fonts()).unwrap()(&doc, &registry, &ed_bind_server::Wanted::default()).unwrap();
    let text = String::from_utf8_lossy(&file);
    let at = text.find("/Count ").unwrap();
    let counted: usize = text[at + 7..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
    assert_eq!(counted, pages, "as many pages in the file as on the screen");
    // Every row starts on one page, in order, and no page but the last is left with few rows.
    let per_page: Vec<usize> = (0..pages)
        .map(|page| {
            on_screen
                .iter()
                .filter(|(block, on, _)| *on == page && doc.text(*block).unwrap().starts_with("row "))
                .count()
        })
        .collect();
    assert_eq!(per_page.iter().sum::<usize>(), 40, "{per_page:?}");
    assert!(per_page.iter().take(pages - 1).all(|rows| *rows >= 10), "{per_page:?}");
}

#[test]
fn a_printer_needs_a_directory_with_fonts_in_it() {
    let reason = |dir: &std::path::Path| printer(dir).err().unwrap();
    let missing = std::env::temp_dir().join("ed-print-no-such-directory");
    assert!(reason(&missing).contains("cannot read"));
    let empty = fresh("empty");
    assert!(reason(&empty).contains("no fonts"));
    // Files that are no fonts by their names are passed over; one that is by its name and is not is
    // said.
    std::fs::write(empty.join("notes.txt"), "not a font").unwrap();
    assert!(reason(&empty).contains("no fonts"));
    std::fs::write(empty.join("broken.ttf"), "not a font").unwrap();
    assert!(reason(&empty).contains("is no font"));
    let _ = std::fs::remove_dir_all(&empty);
}

#[test]
fn a_contract_is_made_into_a_word_file() {
    let print = printer(&fonts()).unwrap();
    let registry = Registry::build(&plugins()).unwrap();
    let word = ed_bind_server::Wanted { kind: FileKind::Word, ..ed_bind_server::Wanted::default() };
    let short_doc = written(&["A contract.", "عقد قصير."]);
    let short = print(&short_doc, &registry, &word).unwrap();
    // A zip file that says the kinds of its parts first: what Word looks for.
    assert!(short.starts_with(b"PK\x03\x04"), "{:?}", &short[..8]);
    let named = |file: &[u8], name: &str| file.windows(name.len()).any(|window| window == name.as_bytes());
    assert!(named(&short, "[Content_Types].xml") && named(&short, "word/document.xml"));
    assert_eq!(print(&short_doc, &registry, &word).unwrap(), short, "the same document, the same file");
    assert_ne!(print(&written(&["Another contract."]), &registry, &word).unwrap(), short);
    assert!(print(&short_doc, &registry, &ed_bind_server::Wanted::default()).unwrap().starts_with(b"%PDF-"));
    // A picture the application sends along is carried in the file; one it does not send is not.
    let pictured = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"image","attrs":{"src":"/files/logo.png","width":120,"height":80}}]}]}"#;
    let with_picture = ed_clm_import::import(pictured).unwrap().0;
    let logo =
        std::fs::read(format!("{}/../../../fixtures/images/red.png", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let sent = ed_bind_server::Wanted {
        pictures: ed_bind_server::Pictures::from([("/files/logo.png".to_owned(), logo)]),
        ..word.clone()
    };
    let (with, without) =
        (print(&with_picture, &registry, &sent).unwrap(), print(&with_picture, &registry, &word).unwrap());
    assert!(named(&with, "word/media/image1.png") && !named(&without, "word/media/"));
    // A clean file is without the colours that mark fields.
    let fielded = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Name: "},{"type":"variable","attrs":{"id":"who","type":"text","name":"Name","value":"Ali"}}]}]}"#;
    let with_field = ed_clm_import::import(fielded).unwrap().0;
    let clean = ed_bind_server::Wanted { clean: true, ..word.clone() };
    assert_ne!(print(&with_field, &registry, &clean).unwrap(), print(&with_field, &registry, &word).unwrap());
    assert_eq!(print(&short_doc, &registry, &clean).unwrap(), short);
    // What the application calls the file, and who wrote it, make another file of it.
    let about = ed_bind_server::Wanted {
        title: Some("Lease".to_owned()),
        author: Some("Qanoniah".to_owned()),
        ..word.clone()
    };
    let titled = print(&short_doc, &registry, &about).unwrap();
    assert!(named(&titled, "docProps/core.xml") && !named(&short, "docProps/core.xml"));
    // Either alone is written; the two together make a longer file than one.
    let only = |title: Option<&str>, author: Option<&str>| {
        let about = ed_bind_server::Wanted {
            title: title.map(str::to_owned),
            author: author.map(str::to_owned),
            ..word.clone()
        };
        print(&short_doc, &registry, &about).unwrap()
    };
    let (by_title, by_author) = (only(Some("Lease"), None), only(None, Some("Qanoniah")));
    assert!(named(&by_title, "docProps/core.xml") && named(&by_author, "docProps/core.xml"));
    assert!(titled.len() > by_title.len() && titled.len() > by_author.len());
}

#[test]
fn the_server_hands_the_application_a_document_as_a_file() {
    let dir = fresh("hub");
    let plain = Hub::new(dir.clone(), &plugins(), blank().unwrap()).unwrap();
    assert_eq!(plain.print("deal", &[]), Ok(None), "a server given no printer makes no file");
    drop(plain);
    let hub =
        Hub::new(dir.clone(), &plugins(), blank().unwrap()).unwrap().with_printer(printer(&fonts()).unwrap());
    let file = hub.print("deal", &[]).unwrap().unwrap();
    assert!(file.starts_with(b"%PDF-"));
    // What the application writes from its own side is in the next file.
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let typed = Args::new().with("text", word("x"));
    assert_eq!(hub.run("deal", &[], "insert-text", &typed), Ok(false), "no caret on this side");
    assert!(matches!(hub.print("../x", &[]), Err(Refusal::Room(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_application_is_told_that_documents_changed_once_for_what_a_moment_gathers() {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/editor/changed", listener.local_addr().unwrap());
    let heard = ed_clm_server::notifier(&address, std::time::Duration::from_millis(150)).unwrap();
    // Three changes in a moment, of two documents: one message, each document's last commit.
    heard("deal", 3);
    heard("other", 9);
    heard("deal", 4);
    let (mut stream, _) = listener.accept().unwrap();
    let mut seen = Vec::new();
    let mut chunk = [0_u8; 1024];
    while !String::from_utf8_lossy(&seen).contains("]}") {
        let got = stream.read(&mut chunk).unwrap();
        assert!(got > 0, "{}", String::from_utf8_lossy(&seen));
        seen.extend_from_slice(&chunk[..got]);
    }
    stream.write_all(b"HTTP/1.1 204 No Content\r\ncontent-length: 0\r\n\r\n").unwrap();
    drop(stream);
    let message = String::from_utf8(seen).unwrap();
    assert!(message.starts_with("POST /editor/changed HTTP/1.1\r\n"), "{message}");
    assert!(message.contains("content-type: application/json\r\n"), "{message}");
    assert!(
        message.ends_with(r#"{"documents":[{"doc":"deal","seq":4},{"doc":"other","seq":9}]}"#),
        "{message}"
    );
    // A later change is a later message.
    heard("deal", 5);
    let (mut stream, _) = listener.accept().unwrap();
    let mut later = [0_u8; 1024];
    let got = stream.read(&mut later).unwrap();
    assert!(String::from_utf8_lossy(&later[..got]).contains(r#"{"doc":"deal","seq":5}"#));
    // An address that is none is refused when the server starts; one nobody listens at loses the
    // message and nothing else.
    for bad in ["https://x/y", "x:1/y", "http://", "http://:80/x", ""] {
        assert!(ed_clm_server::notifier(bad, std::time::Duration::ZERO).is_err(), "{bad}");
    }
    let nobody = ed_clm_server::notifier("http://127.0.0.1:9/x", std::time::Duration::ZERO).unwrap();
    nobody("deal", 1);
    assert!(
        ed_clm_server::notifier("http://localhost/x", std::time::Duration::ZERO).is_ok(),
        "port 80 when none is said"
    );
}

#[test]
fn what_the_application_is_told_is_sealed_and_told_again_when_it_is_not_taken() {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/changed", listener.local_addr().unwrap());
    let secret = b"a secret of thirty-two bytes, or more".to_vec();
    let gathered = std::time::Duration::from_millis(60);
    let heard = ed_clm_server::notifier_sealed(&address, gathered, Some(secret.clone())).unwrap();
    heard("deal", 7);
    // The whole of one message as it arrives, answered with a status.
    // A message that never comes fails the test instead of holding it for ever.
    listener.set_nonblocking(true).unwrap();
    let take = |status: &str| {
        // Five seconds, in waits of five milliseconds.
        let mut waits = 0;
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(_) if waits < 1000 => {
                    waits += 1;
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(error) => panic!("no message came: {error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let mut seen = Vec::new();
        let mut chunk = [0_u8; 1024];
        while !String::from_utf8_lossy(&seen).contains("]}") {
            let got = stream.read(&mut chunk).unwrap();
            assert!(got > 0);
            seen.extend_from_slice(&chunk[..got]);
        }
        stream.write_all(format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\n\r\n").as_bytes()).unwrap();
        String::from_utf8(seen).unwrap()
    };
    // Refused once, the same message comes again; taken, it comes no more.
    let first = take("500 Internal Server Error");
    let second = take("204 No Content");
    assert_eq!(first, second);
    let body = r#"{"documents":[{"doc":"deal","seq":7}]}"#;
    assert!(first.ends_with(body), "{first}");
    // Its seal is the body's HMAC-SHA256 under the secret, as the application works it out itself.
    let seal = ed_bind_server::pass::seal(&secret, body.as_bytes()).unwrap();
    // The value PHP's `hash_hmac('sha256', $body, $secret)` gives for the same body and secret.
    assert_eq!(seal, "b2094cb77f664ec336dc1aaff8b7ea0aea37cdfedb1094cddf881062997cadd4");
    assert!(first.contains(&format!("\r\nx-editor-signature: {seal}\r\n")), "{first}");
    assert_ne!(
        ed_bind_server::pass::seal(b"another secret of thirty-two bytes!!", body.as_bytes()).unwrap(),
        seal
    );
    assert_ne!(ed_bind_server::pass::seal(&secret, b"another body").unwrap(), seal);
    // Nothing more arrives for that change: the next message is the next change's.
    heard("deal", 8);
    let next = take("200 OK");
    assert!(next.ends_with(r#"{"documents":[{"doc":"deal","seq":8}]}"#), "{next}");
    // Never taken, a message is tried three times and then given up.
    heard("deal", 9);
    for _ in 0..3 {
        assert!(take("503 Service Unavailable").contains(r#""seq":9"#));
    }
    heard("deal", 10);
    assert!(take("200 OK").contains(r#""seq":10"#), "the fourth message is the next change");
    // Without a secret nothing is sealed.
    let plain = ed_clm_server::notifier(&address, gathered).unwrap();
    plain("x", 1);
    assert!(!take("200 OK").contains("x-editor-signature"));
}

#[test]
fn the_server_makes_a_document_of_a_file_the_old_editor_stored() {
    let dir = fresh("brought");
    let old = r#"{"type":"doc","content":[{"type":"paragraph","attrs":{"id":"p-1"},"content":[{"type":"text","text":"the first party"}]},{"type":"mystery"},{"type":"heading","attrs":{"level":2},"content":[{"type":"text","text":"Terms"}]}]}"#;
    let plain = Hub::new(dir.clone(), &plugins(), blank().unwrap()).unwrap();
    assert_eq!(plain.bring("deal", &[], old.as_bytes()), Ok(None), "a server given no reader reads no file");
    assert!(!dir.join("deal").exists());
    drop(plain);
    let hub =
        Hub::new(dir.clone(), &plugins(), blank().unwrap()).unwrap().with_reader(ed_clm_server::reader());
    let left_out = hub.bring("deal", &[], old.as_bytes()).unwrap().unwrap();
    assert_eq!(left_out.values().sum::<usize>(), 1, "{left_out:?}");
    let blocks = hub.ask("deal", &[], "blocks", &Args::new()).unwrap().unwrap();
    let texts: Vec<&str> = blocks.iter().map(|told| told.said.str("text").unwrap()).collect();
    assert_eq!(texts, ["the first party", "Terms"]);
    assert_eq!(blocks[0].said.str("ref"), Ok("p-1"));
    // Never over a document that is stored, and not from what is no such file.
    assert!(matches!(hub.bring("deal", &[], old.as_bytes()), Err(Refusal::Room(_))));
    assert!(matches!(hub.bring("other", &[], b"not json"), Err(Refusal::Room(_))));
    assert!(matches!(hub.bring("other", &[], &[0xff, 0xfe]), Err(Refusal::Room(_))));
    assert!(matches!(hub.bring("../x", &[], old.as_bytes()), Err(Refusal::Room(_))));
    assert!(!dir.join("other").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_is_made_with_fields_filled_for_it_alone_and_pages_after_its_last() {
    let json = r#"{"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"text","text":"Sold to "},
        {"type":"variable","attrs":{"id":"buyer","name":"Buyer","type":"text"}},
        {"type":"text","text":" on "},
        {"type":"variable","attrs":{"id":"day","name":"Day","type":"date"}}]}]}"#;
    let (doc, _) = ed_clm_import::import(json).unwrap();
    let registry = Registry::build(&plugins()).unwrap();
    let print = printer(&fonts()).unwrap();
    let logo =
        std::fs::read(format!("{}/../../../fixtures/images/red.png", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let asked = |kind, values: &[(&str, &str)], appendix: &[&str]| ed_bind_server::Wanted {
        kind,
        pictures: ed_bind_server::Pictures::from([("/proof/1.png".to_owned(), logo.clone())]),
        values: values.iter().map(|(id, value)| ((*id).to_owned(), (*value).to_owned())).collect(),
        appendix: appendix.iter().map(|src| (*src).to_owned()).collect(),
        ..ed_bind_server::Wanted::default()
    };
    let words = |values: &[(&str, &str)]| {
        String::from_utf8(print(&doc, &registry, &asked(FileKind::Text, values, &[])).unwrap()).unwrap()
    };
    // The values are in the file, each in its field; the document handed over is as it was.
    assert_eq!(words(&[]).trim_end(), "Sold to Buyer on Day");
    assert_eq!(words(&[("buyer", "Acme Ltd")]).trim_end(), "Sold to Acme Ltd on Day");
    let both = words(&[("buyer", "Acme Ltd"), ("day", "2026-09-08")]);
    assert!(
        both.starts_with("Sold to Acme Ltd on ") && both.contains("2026") && !both.contains("Day"),
        "{both}"
    );
    assert_eq!(words(&[]).trim_end(), "Sold to Buyer on Day");
    // A field there is none of, and a value its field does not take, are said.
    let refused =
        |values: &[(&str, &str)]| print(&doc, &registry, &asked(FileKind::Text, values, &[])).unwrap_err();
    assert!(refused(&[("nobody", "x")]).contains("the field nobody cannot be filled"));
    assert!(refused(&[("day", "tomorrow")]).contains("the field day cannot be filled"));
    // Pages after the last: each a picture the application sent along.
    let pages = |file: &[u8]| {
        let text = String::from_utf8_lossy(file);
        let at = text.find("/Count ").unwrap();
        text[at + 7..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<usize>().unwrap()
    };
    let plain = print(&doc, &registry, &asked(FileKind::Pdf, &[], &[])).unwrap();
    let proved = print(
        &doc,
        &registry,
        &asked(FileKind::Pdf, &[("buyer", "Acme Ltd")], &["/proof/1.png", "/proof/1.png"]),
    )
    .unwrap();
    assert_eq!([pages(&plain), pages(&proved)], [1, 3]);
    let missing = print(&doc, &registry, &asked(FileKind::Pdf, &[], &["/proof/2.png"]));
    assert_eq!(missing, Err("the picture /proof/2.png was not sent along".to_owned()));
}

#[test]
fn a_family_stands_in_for_another_and_names_are_one_whatever_their_spaces() {
    let dir = fresh("stand-ins");
    std::fs::create_dir_all(&dir).unwrap();
    for file in ["Amiri-Regular.ttf", "CrimsonText-Regular.ttf"] {
        std::fs::copy(fonts().join(file), dir.join(file)).unwrap();
    }
    let registry = Registry::build(&plugins()).unwrap();
    let json = |family: &str| {
        format!(
            r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{{"type":"text","text":"Sold to the buyer named here","marks":[{{"type":"textStyle","attrs":{{"fontFamily":"{family}"}}}}]}}]}}]}}"#
        )
    };
    let made = |family: &str| {
        let (doc, _) = ed_clm_import::import(&json(family)).unwrap();
        printer(&dir).unwrap()(&doc, &registry, &ed_bind_server::Wanted::default()).unwrap()
    };
    // The first family of the directory sets text that names none it has; one named in other
    // letters, with a space or without, is the same family.
    let (first, crimson) = (made("Nobody's"), made("crimsontext"));
    assert_ne!(first, crimson, "two families set the same words differently");
    assert_eq!(made("Crimson Text"), crimson);
    assert_eq!(made("CRIMSON-TEXT"), crimson);
    let order = dir.join("fallbacks.txt");
    std::fs::write(&order, "# Use the browser order\nCrimson Text\nAmiri\n").unwrap();
    assert_eq!(made("Nobody's"), crimson);
    assert_eq!(made("Amiri"), first);
    for invalid in ["Missing", "Amiri\namiri"] {
        std::fs::write(&order, invalid).unwrap();
        assert!(printer(&dir).err().is_some_and(|why| why.contains("fallbacks.txt")));
    }
    std::fs::remove_file(order).unwrap();
    // A family that stands in: text that asks for Arial is set in it.
    assert_eq!(made("Arial"), first);
    std::fs::write(dir.join(ed_clm_server::STAND_INS), "# what stands in\nArial = Crimson Text\n\n").unwrap();
    assert_eq!(made("Arial"), crimson);
    assert_eq!(made("arial"), crimson);
    // What names no family of the directory, or a family that has fonts of its own, is said.
    for bad in ["Arial = Nobody", "Arial", "Amiri = crimsontext"] {
        std::fs::write(dir.join(ed_clm_server::STAND_INS), bad).unwrap();
        assert!(printer(&dir).err().is_some_and(|why| why.contains("stand-ins.txt")), "{bad}");
    }
    // One file for many weights is known by the table that says so.
    let mut many = vec![0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0];
    many.extend(b"cmap");
    many.extend([0; 12]);
    many.extend(b"fvar");
    many.extend([0; 12]);
    assert!(ed_clm_server::of_many_weights(&many));
    let one = std::fs::read(fonts().join("Amiri-Regular.ttf")).unwrap();
    assert!(!ed_clm_server::of_many_weights(&one) && !ed_clm_server::of_many_weights(b"short"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_font_file_of_many_weights_is_read_at_the_weights_said_for_its_family() {
    let dir = fresh("weights");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(fonts().join("ReadexPro-Variable.ttf"), dir.join("readexpro.ttf")).unwrap();
    let bytes = std::fs::read(dir.join("readexpro.ttf")).unwrap();
    assert_eq!(ed_text::Font::weights(&bytes), Some((160, 400, 700)));
    assert_eq!(ed_text::Font::weights(&std::fs::read(fonts().join("Amiri-Regular.ttf")).unwrap()), None);
    // At the weight it starts from it is the file as it is; at another, another font; held to what the file has.
    let at = |weight| ed_text::Font::at_weight(bytes.clone(), weight).unwrap();
    assert_eq!((at(None).weight(), at(Some(400)).weight(), at(Some(300)).weight()), (None, None, Some(300)));
    assert_eq!(at(Some(400)).digest(), at(None).digest());
    assert_ne!(at(Some(300)).digest(), at(None).digest());
    assert_eq!((at(Some(900)).weight(), at(Some(1)).weight()), (Some(700), Some(160)));
    // A file that says its heaviest weight before its lightest is read all the same.
    let word = |at: usize| usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]));
    let table = (0..word(4)).map(|n| 12 + 16 * n).find(|at| &bytes[*at..at + 4] == b"fvar").unwrap();
    let table = (word(table + 8) << 16) | word(table + 10);
    let fvar = table + word(table + 4);
    assert_eq!(&bytes[fvar..fvar + 4], b"wght");
    let mut turned = bytes.clone();
    let (lightest, heaviest) = (bytes[fvar + 4..fvar + 8].to_vec(), bytes[fvar + 12..fvar + 16].to_vec());
    turned[fvar + 4..fvar + 8].copy_from_slice(&heaviest);
    turned[fvar + 12..fvar + 16].copy_from_slice(&lightest);
    assert_eq!(ed_text::Font::weights(&turned), Some((160, 400, 700)));
    assert_eq!(ed_text::Font::at_weight(turned, Some(900)).unwrap().weight(), Some(700));
    let registry = Registry::build(&plugins()).unwrap();
    let words = "Whereas the Client wishes to subscribe to the platform and use its services for its internal purposes only";
    let json = |bold: bool| {
        let marks = if bold { r#",{"type":"bold"}"# } else { "" };
        format!(
            r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{{"type":"text","text":"{words}","marks":[{{"type":"textStyle","attrs":{{"fontFamily":"Readex Pro","fontSize":"12px"}}}}{marks}]}}]}}]}}"#
        )
    };
    // How many lines the words take on the page, by where the letters of the file stand.
    let lines = |bold: bool| {
        let (doc, _) = ed_clm_import::import(&json(bold)).unwrap();
        let file = printer(&dir).unwrap()(&doc, &registry, &ed_bind_server::Wanted::default()).unwrap();
        assert!(file.starts_with(b"%PDF-"));
        let mut pages = ed_api::layout::Paginator::new(
            Arc::clone(registry.layouts()),
            ed_api::layout::Policy::default(),
            a4_for_test(),
        );
        let mut held = ed_api::inline::Fonts::new();
        let said = std::fs::read_to_string(dir.join(ed_clm_server::WEIGHTS)).unwrap_or_default();
        let mut weights = said.split_whitespace().filter_map(|word| word.parse::<u16>().ok());
        let (plain, heavy) = (weights.next(), weights.next().unwrap_or(700));
        held.add("readexpro", false, false, at(plain));
        held.add("readexpro", true, false, at(Some(heavy)));
        held.fall_back_to("readexpro");
        pages.set_resources(ed_api::layout::Resources::new().with(Arc::new(held)));
        pages.update(&doc);
        assert!(pages.run(usize::MAX));
        let list = pages.show(0).unwrap();
        let mut tops: Vec<i32> = list
            .items
            .iter()
            .filter_map(|item| match item {
                ed_api::display::Item::Glyphs { y, .. } => Some(y.0),
                _ => None,
            })
            .collect();
        tops.sort_unstable();
        tops.dedup();
        (tops.len(), file.len())
    };
    // Lighter letters are narrower: at 300 the words take a line less than at 700.
    let usual = lines(false);
    let heavy_usual = lines(true);
    std::fs::write(dir.join(ed_clm_server::WEIGHTS), "# plain, then bold\nReadex Pro = 160 300\n").unwrap();
    let light = lines(false);
    let heavy_light = lines(true);
    assert!(usual.0 >= 1 && heavy_usual.0 >= usual.0, "{usual:?} {heavy_usual:?}");
    assert!(heavy_light.0 <= heavy_usual.0 && light.0 <= usual.0);
    assert_ne!(usual.1, light.1, "another weight is another file");
    assert_ne!(heavy_usual.1, heavy_light.1);
    // What is no pair of weights is said.
    for bad in [
        "readexpro = 300",
        "readexpro = light bold",
        "readexpro 300 600",
        "readexpro = 300 600 700",
        "readexpro = 0 600",
    ] {
        std::fs::write(dir.join(ed_clm_server::WEIGHTS), bad).unwrap();
        assert!(printer(&dir).err().is_some_and(|why| why.contains("weights.txt")), "{bad}");
    }
    // A family is the same family however its name is written; one that is not here, or whose
    // file has one weight, is said and not passed over.
    std::fs::copy(fonts().join("Amiri-Regular.ttf"), dir.join("amiri.ttf")).unwrap();
    for (line, sound) in [
        ("readex-pro = 300 600", true),
        ("READEX_PRO = 300 600", true),
        ("Nobody = 300 600", false),
        ("Amiri = 300 600", false),
    ] {
        std::fs::write(dir.join(ed_clm_server::WEIGHTS), line).unwrap();
        let why = printer(&dir).err();
        assert_eq!(why.is_none(), sound, "{line}: {why:?}");
        assert!(why.is_none_or(|why| why.contains("weights.txt")), "{line}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn a4_for_test() -> ed_api::layout::Geometry {
    let inch = ed_api::base::Au::points(72);
    ed_api::layout::Geometry {
        width: ed_api::base::Au::points(595),
        height: ed_api::base::Au::points(842),
        top: inch,
        bottom: inch,
        start: inch,
        end: inch,
        rtl: false,
    }
}

#[test]
fn a_file_asked_as_before_the_open_suggestions_leaves_out_what_they_would_write() {
    use ed_base::{ActorId, ElemId};
    use ed_model::{Op, Side, TextProps};
    let doc = written(&["Agreed price."]);
    let block = ed_api::text_blocks(&doc)[0].id();
    let actor = ActorId::new(99);
    let id = ElemId::new(actor, 1).unwrap();
    let at = doc.anchor_at(block, 7, Side::Before).unwrap();
    let insert = Op::InsertText {
        id0: ElemId::new(actor, 2).unwrap(),
        at,
        text: Arc::from("FAIR "),
        props: TextProps::Inherit,
    };
    let ops = [Op::OpenSuggestion { id, data: None }, Op::Suggest { id, op: Box::new(insert) }];
    let suggested = doc.apply_all(&ops).unwrap();
    let registry = Registry::build(&plugins()).unwrap();
    let print = printer(&fonts()).unwrap();
    let read = |doc: &Document, clean: bool, as_before: bool| {
        let wanted = ed_bind_server::Wanted {
            kind: FileKind::Text,
            clean,
            as_before,
            ..ed_bind_server::Wanted::default()
        };
        String::from_utf8(print(doc, &registry, &wanted).unwrap()).unwrap()
    };
    assert_eq!(read(&suggested, false, false), "Agreed FAIR price.");
    assert_eq!(read(&suggested, false, true), "Agreed price.");
    assert_eq!(read(&suggested, true, false), "Agreed price.", "the file to sign is without it too");
    assert_eq!(read(&doc, false, true), "Agreed price.", "a document with none reads as it is");
    let html = |as_before: bool| {
        let wanted =
            ed_bind_server::Wanted { kind: FileKind::Html, as_before, ..ed_bind_server::Wanted::default() };
        String::from_utf8(print(&suggested, &registry, &wanted).unwrap()).unwrap()
    };
    assert!(html(false).contains("FAIR") && !html(true).contains("FAIR"));
    let pdf = |as_before: bool| {
        let wanted = ed_bind_server::Wanted { as_before, ..ed_bind_server::Wanted::default() };
        print(&suggested, &registry, &wanted).unwrap()
    };
    assert_ne!(pdf(false), pdf(true));
    let plain = ed_bind_server::Wanted::default();
    assert_eq!(pdf(true), print(&doc, &registry, &plain).unwrap());
}

/// A contract of an A4 page, a landscape A4 page and a Letter page, each with a field: every page of
/// the file is its own size, and every field is told on its own page, within that page (ADR 0068).
#[test]
fn fields_on_pages_of_other_sizes_are_told_on_their_own_page() {
    let field = |id: &str| {
        format!(
            r#"{{"type":"variable","attrs":{{"id":"{id}","name":"{id}","type":"text","width":120,"height":20}}}}"#
        )
    };
    let line = |text: &str, id: &str| {
        format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text} "}},{}]}}"#, field(id))
    };
    let json = format!(
        r#"{{"type":"doc","content":[{},{},{}]}}"#,
        line("Portrait", "a4"),
        line("Landscape", "wide"),
        line("Letter", "letter")
    );
    let (doc, _) = ed_clm_import::import(&json).unwrap();
    let registry = Registry::build(&plugins()).unwrap();
    let blocks = ed_api::text_nodes(&doc);
    let mut tx = ed_api::Tx::new(registry.schema(), &[], ed_api::base::ActorId::new(5), &doc, 1, None, None)
        .within(&registry);
    let points = |value: i64| AttrValue::Int(value * 64);
    let id = |at: usize| AttrValue::Str(Arc::from(blocks[at].to_string()));
    let wide = Args::new().with("from", id(1)).with("until", id(2));
    tx.run("set-section", &wide.with("page-width", points(842)).with("page-height", points(595))).unwrap();
    let letter = Args::new().with("from", id(2));
    tx.run("set-section", &letter.with("page-width", points(612)).with("page-height", points(792))).unwrap();
    let doc = tx.doc().clone();
    let told = ed_clm_server::placer(ed_clm_server::fonts(&fonts()).unwrap())(&doc);
    let size = |page: &serde_json::Value| (page["width"].as_f64().unwrap(), page["height"].as_f64().unwrap());
    let pages: Vec<(f64, f64)> = told["pages"].as_array().unwrap().iter().map(size).collect();
    assert_eq!(pages, [(595.0, 842.0), (842.0, 595.0), (612.0, 792.0)], "{told}");
    for (page, name) in ["a4", "wide", "letter"].into_iter().enumerate() {
        let found = told["fields"].as_array().unwrap().iter().find(|field| field["id"] == name).unwrap();
        assert_eq!(found["page"].as_u64(), Some(page as u64), "{found}");
        let at = |key: &str| found[key].as_f64().unwrap();
        // On the first line of its page, after the words before it, inside the page's margins.
        assert!((72.0..95.0).contains(&at("y")), "{found}");
        assert!(at("x") > 72.0 && at("x") + at("width") <= pages[page].0 - 72.0 + 0.5, "{found}");
    }
    let print = printer(&fonts()).unwrap();
    let file = print(&doc, &registry, &ed_bind_server::Wanted::default()).unwrap();
    let text = String::from_utf8_lossy(&file);
    let boxes: Vec<String> = text
        .match_indices("/MediaBox")
        .map(|(at, _)| text[at..].split('[').nth(1).unwrap().split(']').next().unwrap().trim().to_owned())
        .collect();
    assert_eq!(boxes, ["0 0 595 842", "0 0 842 595", "0 0 612 792"], "{boxes:?}");
}

#[test]
fn restoring_an_import_that_ended_with_a_table_does_not_add_an_empty_paragraph() {
    let dir = fresh("restore-table");
    let original = r#"{"type":"doc","content":[
        {"type":"table","content":[{"type":"tableRow","content":[
            {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"المبلغ"}]}]},
            {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"100 SAR"}]}]}
        ]}]}
    ]}"#;
    let hub =
        Hub::new(dir.clone(), &plugins(), blank().unwrap()).unwrap().with_reader(ed_clm_server::reader());
    assert!(hub.bring("deal", &[], original.as_bytes()).unwrap().unwrap().is_empty());
    let texts = || {
        hub.ask("deal", &[], "blocks", &Args::new())
            .unwrap()
            .unwrap()
            .iter()
            .map(|b| b.said.str("text").unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(texts(), ["المبلغ", "100 SAR"]);
    let start = hub.save("deal", &[], Some("قبل التعديل")).unwrap().unwrap();
    let add = Args::new().with("text", AttrValue::Str(Arc::from("due next month")));
    assert_eq!(hub.run("deal", &[], "add-block", &add), Ok(true));
    let later = hub.save("deal", &[], Some("after")).unwrap().unwrap();
    assert_eq!(hub.restore("deal", &[], start.seq), Ok(true));
    assert_eq!(texts(), ["المبلغ", "100 SAR"]);
    assert_eq!(hub.restore("deal", &[], start.seq), Ok(false));
    assert_eq!(hub.restore("deal", &[], later.seq), Ok(true));
    assert_eq!(texts(), ["المبلغ", "100 SAR", "due next month"]);
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
}
