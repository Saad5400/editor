//! The bridge as the shell uses it: requests as bytes in, replies and pages as bytes out.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::needless_pass_by_value,
    reason = "test code"
)]

use std::sync::Arc;

use ed_api::display::{Color, Item, List, decode};
use ed_api::{Applied, Name, Plugin, RegisterError, Registrar};
use ed_base::Au;
use ed_bind_wasm::{DOC_CHANGED, NOWHERE, PAGES_COMPLETE, SELECTION_CHANGED, Session};
use ed_engine::{CARET, PICKED};
use ed_model::{AllowAll, Commit, Txn};
use ed_product_clm::{blank, editing, marks, paragraph, plugins};
use ed_sync::Sequencer;
use ed_testkit::text_blocks;

/// A request, built the way the shell builds it.
#[derive(Default)]
struct Request(Vec<u8>);

enum Arg<'a> {
    Yes(bool),
    Int(i64),
    Str(&'a str),
}

impl Request {
    fn word(mut self, value: u32) -> Self {
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }

    fn bytes(mut self, bytes: &[u8]) -> Self {
        self = self.word(bytes.len() as u32);
        self.0.extend_from_slice(bytes);
        while !self.0.len().is_multiple_of(4) {
            self.0.push(0);
        }
        self
    }

    fn click(self, page: u32, x: i32, y: i32, extend: bool) -> Self {
        let at = |points: i32| Au::points(points).0 as u32;
        self.word(1).word(page).word(at(x)).word(at(y)).word(u32::from(extend))
    }

    fn press(self, motion: u32, extend: bool) -> Self {
        self.word(2).word(motion).word(u32::from(extend))
    }

    fn run(self, name: &str, args: &[(&str, Arg<'_>)]) -> Self {
        let mut request = self.word(3).bytes(name.as_bytes()).word(args.len() as u32);
        for (key, value) in args {
            request = request.bytes(key.as_bytes());
            request = match value {
                Arg::Yes(yes) => request.word(1).word(u32::from(*yes)),
                Arg::Int(int) => request.word(2).word(*int as u32).word((*int >> 32) as u32),
                Arg::Str(text) => request.word(3).bytes(text.as_bytes()),
            };
        }
        request
    }

    fn typed(self, text: &str) -> Self {
        self.run(editing::INSERT_TEXT, &[("text", Arg::Str(text))])
    }

    fn layout(self, pages: u32) -> Self {
        self.word(6).word(pages)
    }
}

const LEFT: u32 = 0;
const RIGHT: u32 = 1;
const LINE_START: u32 = 4;
const DOC_START: u32 = 8;
const DOC_END: u32 = 9;

#[derive(PartialEq, Eq, Debug)]
struct Reply {
    flags: u32,
    pages: u32,
    /// The page the caret is on and its box, in 1/64 point.
    caret: (u32, [i32; 4]),
    /// Per record: 0 nothing, 1 selection, 2 document, or the reason it was refused.
    results: Vec<Result<u32, String>>,
}

fn words(bytes: &[u8]) -> Vec<u32> {
    assert_eq!(bytes.len() % 4, 0);
    bytes.chunks(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect()
}

fn reply(bytes: &[u8]) -> Reply {
    let all = words(bytes);
    assert_eq!(all[..2], [0x5244_4445, 1]);
    let mut results = Vec::new();
    let mut at = 10;
    for _ in 0..all[9] {
        let code = all[at];
        at += 1;
        if code == 3 {
            let len = all[at] as usize;
            let start = (at + 1) * 4;
            results.push(Err(String::from_utf8(bytes[start..start + len].to_vec()).unwrap()));
            at += 1 + len.div_ceil(4);
        } else {
            results.push(Ok(code));
        }
    }
    assert_eq!(at, all.len(), "nothing follows the results");
    let caret = [all[5], all[6], all[7], all[8]].map(u32::cast_signed);
    Reply { flags: all[2], pages: all[3], caret: (all[4], caret), results }
}

fn font(file: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../fixtures/fonts/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn open(actor: u64) -> Session {
    let snapshot = blank().unwrap().snapshot();
    let mut session = Session::open(&plugins(), actor, 1, 0, &snapshot).unwrap();
    assert!(session.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
    assert!(session.add_font("amiri", false, false, font("Amiri-Regular.ttf")));
    session.fall_back_to("crimson");
    session.fall_back_to("amiri");
    session
}

fn send(session: &mut Session, request: Request) -> Reply {
    reply(&session.dispatch(&request.0))
}

fn texts(session: &Session) -> Vec<String> {
    let doc = session.view().editor().view();
    text_blocks(doc).into_iter().map(|block| doc.text(block).unwrap()).collect()
}

fn shown(session: &Session, page: u32) -> List {
    decode(&session.page(page)).unwrap()
}

fn glyphs(list: &List) -> usize {
    let count = |item: &Item| match item {
        Item::Glyphs { glyphs, .. } => glyphs.len(),
        Item::Fill { .. } => 0,
    };
    list.items.iter().map(count).sum()
}

#[test]
fn a_new_document_has_a_caret_at_its_start_and_one_empty_page() {
    let mut session = open(7);
    let first = send(&mut session, Request::default());
    assert_eq!(first.results, []);
    assert_eq!((first.pages, first.caret.0), (1, 0));
    // An inch from the left and the top of the sheet, one point wide and as tall as a line.
    let [x, y, width, height] = first.caret.1;
    assert_eq!((x, y, width), (Au::points(72).0, Au::points(72).0, Au::points(1).0));
    assert!(height > Au::points(10).0 && height < Au::points(20).0);
    assert_eq!(first.flags, PAGES_COMPLETE);
    assert_eq!(shown(&session, 0).items, []);
    assert_eq!(session.page(1), [0_u8; 0]);
}

#[test]
fn typing_changes_the_document_the_page_and_the_caret() {
    let mut session = open(7);
    assert_eq!(session.digests(0, 5), [0_u8; 0], "no page is made before the first request");
    send(&mut session, Request::default());
    let before = session.digests(0, 5);
    assert_eq!(before.len(), 16);
    let typed = send(&mut session, Request::default().typed("Hello ").typed("عقد"));
    assert_eq!(typed.results, [Ok(2), Ok(2)]);
    assert_eq!(typed.flags, DOC_CHANGED | SELECTION_CHANGED | PAGES_COMPLETE);
    assert_eq!(texts(&session), ["Hello عقد"]);
    assert_eq!(glyphs(&shown(&session, 0)), 9);
    assert_ne!(session.digests(0, 1), before);
    // Arabic after Latin in a left-to-right line: the caret stands at the left of the Arabic word.
    assert!(typed.caret.1[0] > Au::points(72).0);
    let end = send(&mut session, Request::default().press(DOC_END, false));
    assert_eq!((end.results, end.flags), (vec![Ok(0)], PAGES_COMPLETE));
}

#[test]
fn clicks_and_keys_move_the_caret_and_pick_text() {
    let mut session = open(7);
    send(&mut session, Request::default().typed("one two three"));
    let home = send(&mut session, Request::default().press(LINE_START, false));
    assert_eq!((home.results, home.flags), (vec![Ok(1)], SELECTION_CHANGED | PAGES_COMPLETE));
    assert_eq!(home.caret.1[0], Au::points(72).0);
    assert_eq!(decode(&session.overlay(0)[4..]).map(|list| list.items.len()), None, "two lists, not one");
    let picked =
        send(&mut session, Request::default().press(RIGHT, true).press(RIGHT, true).press(RIGHT, true));
    assert_eq!(picked.results, [Ok(1), Ok(1), Ok(1)]);
    assert_eq!(session.picked_text(), "one");
    let overlay = session.overlay(0);
    let behind_len = words(&overlay)[0] as usize;
    let behind = decode(&overlay[4..4 + behind_len]).unwrap();
    let front = decode(&overlay[8 + behind_len..]).unwrap();
    let colours = |list: &List| -> Vec<(Color, Au)> {
        let fill = |item: &Item| match item {
            Item::Fill { rect, color } => Some((*color, rect.width)),
            Item::Glyphs { .. } => None,
        };
        list.items.iter().filter_map(fill).collect()
    };
    assert!(matches!(colours(&behind)[..], [(PICKED, width)] if width > Au::points(10)));
    assert_eq!(colours(&front), [(Color::BLACK, CARET)]);
    // A click far right on the first line goes to its end; with shift it picks up to there.
    let click = send(&mut session, Request::default().click(0, 500, 80, false));
    assert_eq!(click.results, [Ok(1)]);
    assert_eq!(session.picked_text(), "");
    let reach = send(&mut session, Request::default().click(0, 72, 80, true));
    assert_eq!(reach.results, [Ok(1)]);
    assert_eq!(session.picked_text(), "one two three");
    let again = send(&mut session, Request::default().click(0, 72, 80, true).press(LEFT, true));
    assert_eq!(again.results, [Ok(1), Ok(0)], "a click that picks the same and a key with nowhere to go");
    assert_eq!(send(&mut session, Request::default().click(9, 72, 80, false)).results, [Ok(0)]);
}

#[test]
fn a_request_that_cannot_be_read_stops_there_and_says_so() {
    let mut session = open(7);
    let unknown = send(&mut session, Request::default().typed("a").word(99).typed("b"));
    assert_eq!(unknown.results.len(), 2);
    assert_eq!(unknown.results[0], Ok(2));
    assert!(unknown.results[1].is_err());
    assert_eq!(texts(&session), ["a"]);
    let cut = Request::default().typed("b").0;
    let short = reply(&session.dispatch(&cut[..cut.len() - 4]));
    assert!(short.results[0].is_err());
    let odd = reply(&session.dispatch(&[1, 2, 3]));
    assert!(odd.results[0].is_err());
    let bad_motion = send(&mut session, Request::default().press(10, false));
    assert!(bad_motion.results[0].is_err());
    // A command nobody has and an argument of the wrong kind are refused with the reason.
    let none = send(&mut session, Request::default().run("no-such", &[]).typed("c"));
    assert!(none.results[0].as_ref().is_err_and(|reason| reason.contains("no-such")), "{none:?}");
    assert_eq!(none.results[1], Ok(2), "a refused command does not stop the ones after it");
    let wrong = send(&mut session, Request::default().run(editing::INSERT_TEXT, &[("text", Arg::Int(4))]));
    assert!(wrong.results[0].is_err());
    assert_eq!(texts(&session), ["ac"]);
}

#[test]
fn commands_take_their_arguments_and_undo_takes_them_back() {
    let mut session = open(7);
    send(&mut session, Request::default().typed("bold"));
    let size = Arg::Int(i64::from(Au::points(30).0));
    let look = Request::default()
        .press(DOC_START, false)
        .press(DOC_END, true)
        .run(marks::SET_SIZE, &[("value", size)])
        .run(marks::TOGGLE_BOLD, &[]);
    let before = shown(&session, 0);
    assert_eq!(send(&mut session, look).results, [Ok(1), Ok(1), Ok(2), Ok(2)]);
    let after = shown(&session, 0);
    let sizes = |list: &List| -> Vec<Au> {
        let size = |item: &Item| match item {
            Item::Glyphs { size, .. } => Some(*size),
            Item::Fill { .. } => None,
        };
        list.items.iter().filter_map(size).collect()
    };
    assert_eq!((sizes(&before), sizes(&after)), (vec![Au::points(12)], vec![Au::points(30)]));
    let undone = send(&mut session, Request::default().word(4).word(4));
    assert_eq!(undone.results, [Ok(2), Ok(2)]);
    assert_eq!(shown(&session, 0), before);
    let redone = send(&mut session, Request::default().word(5).word(5).word(5));
    assert_eq!(redone.results, [Ok(2), Ok(2), Ok(0)]);
    assert_eq!(shown(&session, 0), after);
    let yes = send(&mut session, Request::default().run(marks::TOGGLE_BOLD, &[("on", Arg::Yes(true))]));
    assert_eq!(yes.results.len(), 1);
}

#[test]
fn a_new_sheet_makes_the_pages_again_and_pages_are_made_in_steps() {
    let mut session = open(7);
    let mut request = Request::default();
    for _ in 0..40 {
        request = request.typed("a line of text").run(editing::SPLIT_BLOCK, &[]);
    }
    let typed = send(&mut session, request);
    assert_eq!(typed.pages, 1);
    let pt = |points: i32| Au::points(points).0 as u32;
    let small = Request::default().word(7).word(pt(300)).word(pt(200)).word(pt(20)).word(pt(20)).word(pt(20));
    let made = send(&mut session, small.word(pt(40)).word(1));
    // Only as far as the caret needs: it is at the end, so every page is made.
    assert_eq!(made.results, [Ok(2)]);
    assert!(made.pages > 3 && made.caret.0 == made.pages - 1, "{made:?}");
    assert_eq!(made.flags & PAGES_COMPLETE, PAGES_COMPLETE);
    // On a right-to-left sheet the margin at the end of a line, the wider one here, is the left one.
    assert_eq!(made.caret.1[0], pt(40).cast_signed());
    let top = send(&mut session, Request::default().press(DOC_START, false));
    assert_eq!(top.caret.0, 0);
    assert_eq!(session.digests(0, 99).len(), 16 * made.pages as usize);
    // After typing at the top one page is made again and the rest are taken over as they were.
    let again = send(&mut session, Request::default().typed("x"));
    assert_eq!((again.pages, again.flags & PAGES_COMPLETE), (1, 0));
    let step = send(&mut session, Request::default().layout(1));
    assert_eq!((step.pages, step.flags & PAGES_COMPLETE), (made.pages, PAGES_COMPLETE));
    let (two, second) = (session.digests(0, 2), session.digests(1, 1));
    assert_eq!((two.len(), second.len()), (32, 16));
    assert_eq!(two[16..], second[..]);
    assert_ne!(two[..16], second[..], "the first page has the x, the second has not");
    assert_ne!(session.overlay(0), session.overlay(1), "the caret is on the first page only");
    assert_eq!(session.overlay(1), session.overlay(2));
    // After a new sheet nothing can be taken over: pages come as many as are asked for.
    let wide = Request::default().word(7).word(pt(310)).word(pt(200)).word(pt(20)).word(pt(20)).word(pt(20));
    let fresh = send(&mut session, wide.word(pt(40)).word(0));
    assert_eq!((fresh.pages, fresh.flags & PAGES_COMPLETE), (1, 0));
    let x = fresh.caret.1[0];
    assert!(x > pt(20).cast_signed() && x < pt(30).cast_signed(), "left margin, after the x: {x}");
    let step = send(&mut session, Request::default().layout(2));
    assert_eq!((step.pages, step.flags & PAGES_COMPLETE), (3, 0));
    let rest = send(&mut session, Request::default().layout(1000));
    assert_eq!((rest.pages, rest.flags & PAGES_COMPLETE), (made.pages, PAGES_COMPLETE));
}

#[test]
fn glyph_shapes_are_handed_out_by_font_and_glyph() {
    let mut session = open(7);
    send(&mut session, Request::default().typed("l ل"));
    let list = shown(&session, 0);
    let mut asked = 0;
    for item in &list.items {
        let Item::Glyphs { font, glyphs, .. } = item else {
            continue;
        };
        let mut request = Request::default();
        for shift in [0, 32, 64, 96] {
            request = request.word((*font >> shift) as u32);
        }
        for glyph in glyphs {
            request = request.word(glyph.id);
        }
        let reply = words(&session.outlines(&request.0));
        assert!(reply[0] == 1024 || reply[0] == 1000, "units per em: {}", reply[0]);
        let mut at = 1;
        let mut inked = 0;
        for _ in glyphs {
            let len = reply[at] as usize;
            let steps = &reply[at + 1..at + 1 + len];
            at += 1 + len;
            if len > 0 {
                inked += 1;
                assert_eq!((steps[0], steps[len - 1]), (0, 4), "starts with a move and ends closed");
                // Each step is its kind and as many numbers as that kind has; they fill the count exactly.
                let (mut step, mut curves) = (0, 0);
                while step < len {
                    let numbers = [2, 2, 4, 6, 0][steps[step] as usize];
                    curves += usize::from(steps[step] == 2);
                    for number in &steps[step + 1..=step + numbers] {
                        assert!(f32::from_bits(*number).abs() < 4000.0);
                    }
                    step += 1 + numbers;
                }
                assert_eq!(step, len);
                assert!(curves > 0, "both letters have a bend");
            }
        }
        assert_eq!(at, reply.len());
        asked += inked;
    }
    assert_eq!(asked, 2, "an l and a lam; the space has no shape");
    assert_eq!(session.outlines(&Request::default().word(1).word(2).word(3).word(4).word(5).0), [0_u8; 0]);
    assert_eq!(session.outlines(&[1, 2]), [0_u8; 0]);
    assert!(!session.add_font("broken", false, false, vec![1, 2, 3]));
}

/// What a server does with one user's outbox: commit each transaction and give back the commits.
fn commit(server: &mut Sequencer, session: &mut Session) -> Vec<Commit> {
    let outbox = session.take_outbox();
    let mut commits = Vec::new();
    let mut rest = &outbox[..];
    while !rest.is_empty() {
        let len = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        let txn = Txn::decode(&rest[4..4 + len]).unwrap();
        commits.push(server.submit(&txn).unwrap());
        rest = &rest[4 + len.div_ceil(4) * 4..];
    }
    assert_eq!(session.take_outbox(), [0_u8; 0], "an outbox is handed over once");
    commits
}

fn deliver(session: &mut Session, commits: &[Commit]) -> Reply {
    let mut inner = Request::default();
    for commit in commits {
        inner = inner.bytes(&commit.encode());
    }
    send(session, Request::default().word(8).bytes(&inner.0))
}

#[test]
fn two_users_see_each_others_typing_through_a_server() {
    let mut server = Sequencer::new(blank().unwrap(), Arc::new(AllowAll));
    let (mut ann, mut ben) = (open(7), open(8));
    send(&mut ann, Request::default().typed("Ann. "));
    send(&mut ben, Request::default().typed("Ben. "));
    let mut all = commit(&mut server, &mut ann);
    all.extend(commit(&mut server, &mut ben));
    assert_eq!(all.len(), 2);
    let got = deliver(&mut ann, &all);
    assert_eq!((got.results, got.flags & DOC_CHANGED), (vec![Ok(2)], DOC_CHANGED));
    deliver(&mut ben, &all);
    assert_eq!(texts(&ann), texts(&ben));
    assert_eq!(texts(&ann).concat().len(), 10);
    assert_eq!(ann.page(0), ben.page(0));
    // Each caret stays after its own words.
    assert_ne!(ann.overlay(0), ben.overlay(0));
    // A third user opens what the first one sees and is shown the same page.
    let mut cat = Session::open(&plugins(), 9, 1, 2, &ann.snapshot()).unwrap();
    cat.add_font("crimson", false, false, font("CrimsonText-Regular.ttf"));
    cat.fall_back_to("crimson");
    assert_eq!(texts(&cat), texts(&ann));
    assert_eq!(send(&mut cat, Request::default()).caret.0, 0);
    // It carries on from the commit the snapshot was taken at.
    send(&mut ann, Request::default().typed("More."));
    let more = commit(&mut server, &mut ann);
    assert_eq!(deliver(&mut cat, &more).results, [Ok(2)]);
    assert_eq!(deliver(&mut cat, &[]).results, [Ok(0)], "no commits, no change");
    // What a user sees is what a snapshot holds, confirmed or not; and a user who comes back carries on
    // from the first id not used before.
    let unconfirmed = Session::open(&plugins(), 9, 1, 0, &ann.snapshot()).unwrap();
    assert_eq!(texts(&unconfirmed), texts(&ann));
    let mut back = Session::open(&plugins(), 7, 1000, 0, &ann.snapshot()).unwrap();
    assert_eq!(send(&mut back, Request::default().typed("x")).results, [Ok(2)]);
    let garbage = Request::default().bytes(&[9, 9, 9]);
    let refused = send(&mut cat, Request::default().word(8).bytes(&garbage.0));
    assert!(refused.results[0].is_err(), "a commit that cannot be read: {refused:?}");
    // Commits out of order are refused and change nothing.
    let late = deliver(&mut cat, &all[1..]);
    assert!(late.results[0].is_err(), "{late:?}");
    assert!(send(&mut cat, Request::default().word(8).bytes(&[9, 9, 9, 9, 9])).results[0].is_err());
}

#[test]
fn a_document_that_cannot_be_read_is_not_opened() {
    assert!(Session::open(&plugins(), 7, 1, 0, &[1, 2, 3]).is_err());
    let mut empty = Session::open(&plugins(), 7, 1, 0, &blank().unwrap().snapshot()).unwrap();
    // No fonts yet: there is still a caret, and typing works.
    let typed = send(&mut empty, Request::default().typed("x"));
    assert_eq!(typed.results, [Ok(2)]);
    assert_ne!(typed.caret.0, NOWHERE);
}

#[test]
fn picked_text_is_what_lies_between_the_two_ends_block_by_block() {
    let mut session = open(7);
    let split = |request: Request| request.run(editing::SPLIT_BLOCK, &[]);
    let write = split(split(Request::default().typed("a😀b")).typed("second")).typed("third");
    send(&mut session, write);
    send(&mut session, Request::default().press(DOC_START, false).press(RIGHT, true).press(RIGHT, true));
    assert_eq!(session.picked_text(), "a😀", "a face is two units and one sign");
    send(&mut session, Request::default().press(DOC_END, true));
    assert_eq!(session.picked_text(), "a😀b\nsecond\nthird");
    // The other way round: from the end back into the second block.
    let back = Request::default().press(DOC_END, false).press(LINE_START, true).press(LEFT, true);
    send(&mut session, back.press(LEFT, true));
    assert_eq!(session.picked_text(), "d\nthird");
}

#[test]
fn arguments_arrive_each_under_its_own_name_and_with_its_own_value() {
    let mut session = open(7);
    send(&mut session, Request::default().typed("one").run(editing::SPLIT_BLOCK, &[]).typed("two"));
    let length = |points: i32| Arg::Int(i64::from(Au::points(points).0));
    let indent = [(paragraph::INDENT_START, length(30)), (paragraph::FIRST_LINE, length(10))];
    let moved =
        send(&mut session, Request::default().press(LINE_START, false).run(paragraph::SET_INDENT, &indent));
    assert_eq!(moved.caret.1[0], Au::points(72 + 30 + 10).0);
    // A flag that is set and then taken back: a new page before the second block, then none.
    let flag =
        |on: bool| Request::default().run(paragraph::SET_KEEP, &[(paragraph::PAGE_BREAK, Arg::Yes(on))]);
    assert_eq!(send(&mut session, flag(true)).pages, 2);
    assert_eq!(send(&mut session, flag(false)).pages, 1);
    let far = Request::default().run(paragraph::SET_INDENT, &[(paragraph::INDENT_START, Arg::Int(-1))]);
    assert!(send(&mut session, far).results[0].is_err(), "a length below nothing");
}

#[test]
fn fonts_that_arrive_late_are_used_from_then_on() {
    let snapshot = blank().unwrap().snapshot();
    let mut session = Session::open(&plugins(), 7, 1, 0, &snapshot).unwrap();
    send(&mut session, Request::default().typed("late"));
    assert_eq!(glyphs(&shown(&session, 0)), 0);
    session.fall_back_to("crimson");
    send(&mut session, Request::default());
    assert_eq!(glyphs(&shown(&session, 0)), 0);
    assert!(session.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
    send(&mut session, Request::default());
    assert_eq!(glyphs(&shown(&session, 0)), 4);
}

/// A plugin of the test's own with a command that changes nothing but what is picked.
struct LetGo;

impl Plugin for LetGo {
    fn id(&self) -> Name {
        Name::new("let-go")
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        r.command(&Name::new("let-go"), |tx, _| {
            tx.select(None);
            Ok(Applied::Yes)
        })
    }
}

#[test]
fn a_command_that_only_changes_what_is_picked_says_so_and_a_caret_can_be_nowhere() {
    let mut all = plugins();
    all.push(Arc::new(LetGo));
    let mut session = Session::open(&all, 7, 1, 0, &blank().unwrap().snapshot()).unwrap();
    assert!(session.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
    session.fall_back_to("crimson");
    let gone = send(&mut session, Request::default().run("let-go", &[]));
    assert_eq!((gone.results, gone.flags & SELECTION_CHANGED), (vec![Ok(1)], SELECTION_CHANGED));
    assert_eq!(gone.caret, (NOWHERE, [0; 4]));
    assert_eq!(session.picked_text(), "");
    // With no caret a key that moves from where the caret is does nothing; the ends can be gone to.
    assert_eq!(send(&mut session, Request::default().press(RIGHT, false)).results, [Ok(0)]);
    let typed = send(&mut session, Request::default().press(DOC_START, false).typed("ab").run("let-go", &[]));
    assert_eq!((typed.results, texts(&session)), (vec![Ok(1), Ok(2), Ok(1)], vec!["ab".to_owned()]));
    let end = send(&mut session, Request::default().press(DOC_END, false));
    assert_eq!(end.results, [Ok(1)]);
    let start = send(&mut session, Request::default().run("let-go", &[]).press(DOC_START, false));
    assert!(start.caret.1[0] < end.caret.1[0], "{start:?} {end:?}");
}
