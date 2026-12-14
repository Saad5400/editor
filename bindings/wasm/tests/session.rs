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
use ed_api::{Applied, Name, Plugin, PropSpec, RegisterError, Registrar, Scope, ValueType};
use ed_base::Au;
use ed_bind_wasm::{
    DOC_CHANGED, FOLDS_CHANGED, NOWHERE, PAGES_COMPLETE, SECTIONS, SELECTION_CHANGED, Session,
};
use ed_engine::{CARET, PICKED, PICKED_CELLS};
use ed_model::AttrValue;
use ed_model::{AllowAll, Commit, Document, Txn};
use ed_product_clm::{blank, document, editing, field, heading, marks, paragraph, plugins, table};
use ed_sync::Sequencer;
use ed_testkit::text_blocks;

/// A request, built the way the shell builds it.
#[derive(Default)]
struct Request(Vec<u8>);

#[derive(Clone, Copy)]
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

    /// A click that picks: 0 the word, 1 the block. `x` and `y` in 1/64 point.
    fn pick(self, page: u32, x: i32, y: i32, what: u32) -> Self {
        self.word(9).word(page).word(x.cast_unsigned()).word(y.cast_unsigned()).word(what)
    }
}

const LEFT: u32 = 0;
const RIGHT: u32 = 1;
const LINE_START: u32 = 4;
const LINE_END: u32 = 5;
const UP: u32 = 6;
const DOWN: u32 = 7;
const DOC_START: u32 = 8;
const DOC_END: u32 = 9;
const PAGE_UP: u32 = 10;
const PAGE_DOWN: u32 = 11;

#[derive(PartialEq, Eq, Debug)]
struct Reply {
    flags: u32,
    pages: u32,
    /// The width and height of the sheet, in 1/64 point.
    sheet: (i32, i32),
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
    assert_eq!(all[..2], [0x5244_4445, 2]);
    let mut results = Vec::new();
    let mut at = 12;
    for _ in 0..all[11] {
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
    let caret = [all[7], all[8], all[9], all[10]].map(u32::cast_signed);
    let sheet = (all[4].cast_signed(), all[5].cast_signed());
    Reply { flags: all[2], pages: all[3], sheet, caret: (all[6], caret), results }
}

fn font(file: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../fixtures/fonts/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn open(actor: u64) -> Session {
    open_on(actor, &blank().unwrap().snapshot())
}

/// An editor on a document someone else may have written in.
fn open_on(actor: u64, snapshot: &[u8]) -> Session {
    let mut session = Session::open(&plugins(), actor, 1, 0, snapshot).unwrap();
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
        Item::Fill { .. } | Item::Image { .. } => 0,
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
            Item::Glyphs { .. } | Item::Image { .. } => None,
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
    let bad_motion = send(&mut session, Request::default().press(14, false));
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
            Item::Fill { .. } | Item::Image { .. } => None,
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
    // The page keys go to the same place one page on or back, and to the ends when there is none.
    let down = send(&mut session, Request::default().press(DOC_START, false).press(PAGE_DOWN, false));
    assert_eq!((down.caret.0, down.caret.1[1]), (1, top.caret.1[1]));
    let further = send(&mut session, Request::default().press(PAGE_DOWN, true).press(PAGE_UP, true));
    assert_eq!((further.caret, further.results), (down.caret, vec![Ok(1), Ok(1)]));
    let first = send(&mut session, Request::default().press(PAGE_UP, false).press(PAGE_UP, false));
    assert_eq!((first.caret, first.results), (top.caret, vec![Ok(1), Ok(0)]));
    let last = send(&mut session, Request::default().press(DOC_END, false).press(PAGE_DOWN, false));
    assert_eq!((last.caret.0, last.results), (made.pages - 1, vec![Ok(1), Ok(0)]));
    send(&mut session, Request::default().press(DOC_START, false).press(RIGHT, false));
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
fn the_two_ends_of_what_is_picked_are_told_and_taken_hold_of() {
    let mut session = open(7);
    send(
        &mut session,
        Request::default().typed("one two three").run(editing::SPLIT_BLOCK, &[]).typed("next line"),
    );
    // A caret alone has no two ends.
    assert_eq!(session.ends(), Vec::<u8>::new());
    let turn = || Request::default().word(13);
    assert_eq!(send(&mut session, turn()).results, [Ok(0)], "nothing picked, nothing to turn");
    // Where the caret stands after so many steps from the start.
    let at = |session: &mut Session, steps: usize| {
        let mut request = Request::default().press(DOC_START, false);
        for _ in 0..steps {
            request = request.press(RIGHT, false);
        }
        send(session, request).caret
    };
    let (start, end) = (at(&mut session, 4), at(&mut session, 7));
    // "two" picked from its start to its end: the end that stays is told first, then the one that moves.
    let mut pick = Request::default().press(DOC_START, false);
    for step in 0..7 {
        pick = pick.press(RIGHT, step >= 4);
    }
    let picked = send(&mut session, pick);
    assert_eq!(session.picked_text(), "two");
    let ends = words(&session.ends()).into_iter().map(u32::cast_signed).collect::<Vec<_>>();
    let told = |caret: (u32, [i32; 4])| [caret.0.cast_signed(), caret.1[0], caret.1[1], caret.1[3]];
    assert_eq!(ends, [told(start), told(end)].concat());
    assert_eq!(picked.caret, end, "the caret is the end that moves");
    // Turned round, the same text is picked and the other end moves: stretching it goes backwards.
    let turned = send(&mut session, turn());
    assert_eq!((turned.results, turned.caret), (vec![Ok(1)], start));
    assert_eq!(session.picked_text(), "two");
    let ends = words(&session.ends()).into_iter().map(u32::cast_signed).collect::<Vec<_>>();
    assert_eq!(ends, [told(end), told(start)].concat());
    send(&mut session, Request::default().press(LEFT, true).press(LEFT, true));
    assert_eq!(session.picked_text(), "e two");
    // A click that stretches — what a finger on a handle sends — moves that end to another block.
    let [x, y, _, height] = at(&mut session, 18).1;
    send(
        &mut session,
        Request::default().press(DOC_START, false).press(RIGHT, true).click(
            0,
            x / 64,
            (y + height / 2) / 64,
            true,
        ),
    );
    assert_eq!(session.picked_text(), "one two three\nnext");
    let ends = words(&session.ends());
    assert_eq!(ends.len(), 8);
    assert!(
        ends[6].cast_signed() > ends[2].cast_signed(),
        "the end that moves is on a line further down: {ends:?}"
    );
    // Each end is told on the page it stands on: the second block on a page of its own.
    let own_page = Request::default().run(paragraph::SET_KEEP, &[(paragraph::PAGE_BREAK, Arg::Yes(true))]);
    send(&mut session, Request::default().press(DOC_END, false));
    send(&mut session, own_page.layout(8).press(DOC_START, false).press(DOC_END, true));
    let ends = words(&session.ends());
    assert_eq!((ends[0], ends[4]), (0, 1), "{ends:?}");
}

#[test]
fn cells_picked_from_corner_to_corner_are_covered_whole_and_copied_cell_by_cell() {
    let mut session = open(7);
    let table = Request::default()
        .typed("before")
        .run(table::INSERT_TABLE, &[("rows", Arg::Int(2)), ("cols", Arg::Int(2))]);
    let next = |request: Request| request.run(editing::TAB, &[]);
    let cells = next(next(next(table.typed("a")).typed("b")).typed("c")).typed("d");
    send(&mut session, cells.layout(4));
    let covered = |session: &Session| -> Vec<[i32; 4]> {
        marks(session)
            .0
            .into_iter()
            .filter(|(color, _)| *color == PICKED || *color == PICKED_CELLS)
            .map(|(_, rect)| rect)
            .collect()
    };
    // The caret's column: the second cell of each row, and not the first cell of the second row
    // though it lies between them in reading order.
    send(&mut session, Request::default().run(table::PICK_COLUMN, &[]));
    assert_eq!(session.picked_text(), "b\nd");
    let column = covered(&session);
    assert_eq!(column.len(), 2, "{column:?}");
    // Cells picked whole have a colour of their own, which a page may say otherwise than picked text's.
    assert_eq!(marks(&session).0.iter().filter(|(color, _)| *color == PICKED_CELLS).count(), 2);
    assert_eq!(marks(&session).1, [], "no caret among cells picked whole");
    assert_eq!((column[0][0], column[0][2]), (column[1][0], column[1][2]), "one under the other, as wide");
    // Each covers its cell from the line above it to the line under it: the cells touch.
    assert_eq!(column[1][1], column[0][1] + column[0][3], "{column:?}");
    // Each cell is covered whole, far wider than its one letter.
    assert!(column[0][2] > Au::points(100).0, "{column:?}");
    // The caret's row: side by side.
    send(&mut session, Request::default().run(table::PICK_ROW, &[]));
    assert_eq!(session.picked_text(), "c\nd");
    let row = covered(&session);
    assert_eq!(row.len(), 2);
    assert_eq!((row[0][1], row[0][3]), (row[1][1], row[1][3]), "side by side, as tall");
    assert_ne!(row[0][0], row[1][0]);
    // The whole table is its four cells; from outside it into it, text is covered line by line.
    send(&mut session, Request::default().run(table::PICK_TABLE, &[]));
    assert_eq!((session.picked_text(), covered(&session).len()), ("a\nb\nc\nd".to_owned(), 4));
    send(&mut session, Request::default().press(DOC_START, false).press(DOWN, true));
    let mixed = covered(&session);
    assert!(mixed.iter().all(|rect| rect[2] < Au::points(100).0), "{mixed:?}");
}

#[test]
fn a_clause_is_copied_with_what_makes_it_a_clause_again() {
    use ed_product_clm::clause;
    let mut session = open(7);
    let made = [("id", Arg::Str("pay")), ("optional", Arg::Yes(true))];
    let clause = Request::default().run(clause::INSERT_CLAUSE, &made).typed("Pay").press(DOWN, false);
    send(&mut session, clause.typed("now"));
    send(&mut session, Request::default().press(DOC_START, false).press(DOC_END, true));
    assert_eq!(
        session.picked_html(),
        concat!(
            r#"<h2 dir="ltr" data-ed-block="clause?of=s:pay&amp;title=b:1&amp;optional=b:1">Pay</h2>"#,
            r#"<p dir="ltr" data-ed-block="clause?of=s:pay">now</p>"#
        )
    );
}

#[test]
fn a_table_of_one_cell_is_copied_as_a_table_and_words_picked_in_it_as_words() {
    use ed_product_clm::paste;
    let mut session = open(7);
    let table = Request::default()
        .typed("before")
        .run(table::INSERT_TABLE, &[("rows", Arg::Int(1)), ("cols", Arg::Int(1))]);
    send(&mut session, table.typed("cell"));
    let grid = r#"<table><tr><td><p dir="ltr">cell</p></td></tr></table>"#;
    // The whole document holds the table as one.
    assert_eq!(session.html(), format!(r#"<p dir="ltr">before</p>{grid}<p dir="ltr"><br></p>"#));
    // Picked from outside it, the table is among what is picked: it is copied as a table.
    send(&mut session, Request::default().press(DOC_START, false).press(DOC_END, true));
    assert_eq!(session.picked_html(), format!(r#"<p dir="ltr">before</p>{grid}"#));
    // From the end of the block before it — none of that block's words — it is a table too.
    send(
        &mut session,
        Request::default().press(DOC_START, false).press(LINE_END, false).press(DOC_END, true),
    );
    assert_eq!(session.picked_html(), format!(r#"<p dir="ltr"><br></p>{grid}"#));
    // Words picked inside its cell — some of them, or all — are words, as in any cell.
    let end = Request::default().press(DOC_END, false).press(LEFT, false);
    send(&mut session, end.press(LEFT, true).press(LEFT, true));
    assert_eq!(session.picked_html(), r#"<p dir="ltr">ll</p>"#);
    let end = Request::default().press(DOC_END, false).press(LEFT, false);
    send(&mut session, end.press(LINE_START, true));
    assert_eq!(session.picked_html(), r#"<p dir="ltr">cell</p>"#);
    send(
        &mut session,
        Request::default().press(DOC_END, false).press(LEFT, false).run(table::PICK_TABLE, &[]),
    );
    assert_eq!(session.picked_html(), r#"<p dir="ltr">cell</p>"#);
    // From inside the cell to the block after the table, the table is among what is picked.
    let end = Request::default().press(DOC_END, false).typed("after").press(LINE_START, false);
    send(&mut session, end.press(LEFT, false).press(LEFT, false).press(LEFT, false).press(DOC_END, true));
    let part = r#"<table><tr><td><p dir="ltr">ll</p></td></tr></table><p dir="ltr">after</p>"#;
    assert_eq!(session.picked_html(), part);
    // One cell of a table of more is words where what is picked reaches no other of its cells,
    // from outside too: only a table that is one cell is a table whole.
    let mut wide = open(8);
    let two = Request::default()
        .typed("before")
        .run(table::INSERT_TABLE, &[("rows", Arg::Int(1)), ("cols", Arg::Int(2))]);
    send(&mut wide, two.typed("first").run(editing::TAB, &[]).typed("second"));
    let reach = Request::default().press(DOC_START, false).press(RIGHT, true);
    send(&mut wide, (0..8).fold(reach, |reach, _| reach.press(RIGHT, true)));
    assert_eq!(wide.picked_html(), r#"<p dir="ltr">before</p><p dir="ltr">fi</p>"#);
    // Brought as a reader of the HTML says it — a table of one row and one column — it is a
    // table of one cell again, and is written as it was.
    let brought = [
        ("n", Arg::Int(2)),
        ("0.n", Arg::Int(1)),
        ("0.0.text", Arg::Str("before")),
        ("1.kind", Arg::Str("table")),
        ("1.rows", Arg::Int(1)),
        ("1.cols", Arg::Int(1)),
        ("1.0.0.n", Arg::Int(1)),
        ("1.0.0.0.n", Arg::Int(1)),
        ("1.0.0.0.0.text", Arg::Str("cell")),
    ];
    let mut other = open(9);
    let reply = send(&mut other, Request::default().run(paste::PASTE, &brought));
    assert_eq!(reply.results, [Ok(2)]);
    assert!(other.html().starts_with(&format!(r#"<p dir="ltr">before</p>{grid}"#)), "{}", other.html());
}

#[test]
fn cells_are_cleared_and_a_tables_lines_keep_their_colour_through_html() {
    use ed_product_clm::paste;
    let mut session = open(7);
    let table = Request::default()
        .run(table::INSERT_TABLE, &[("rows", Arg::Int(2)), ("cols", Arg::Int(2))])
        .typed("a")
        .run(editing::SPLIT_BLOCK, &[])
        .typed("more")
        .run(editing::TAB, &[])
        .typed("b")
        .run(editing::TAB, &[])
        .typed("keep")
        .press(UP, false);
    send(&mut session, table);
    // The caret's row: both its cells are erased, each down to one empty line; the rest stays.
    send(&mut session, Request::default().run(table::PICK_ROW, &[]).run(table::CLEAR_CELLS, &[]));
    let texts = |session: &Session| -> Vec<String> {
        ask(session, paragraph::BLOCKS, &[])
            .unwrap()
            .iter()
            .map(|record| {
                record
                    .iter()
                    .find(|(name, _)| name == "text")
                    .map(|(_, text)| text.clone())
                    .unwrap_or_default()
            })
            .collect()
    };
    assert_eq!(texts(&session), ["", "", "", "keep", "", ""], "{:?}", session.html());
    let cleared = send(&mut session, Request::default().run(table::CLEAR_CELLS, &[]));
    assert_eq!(cleared.results, [Ok(0)], "nothing left to erase");
    // Lines between the columns only, in red: written out so, and brought again so.
    let red = 0xC000_00FF_i64;
    send(
        &mut session,
        Request::default()
            .typed("x")
            .run(table::SET_TABLE_LINES, &[("value", Arg::Str("between")), ("color", Arg::Int(red))]),
    );
    let html = session.html();
    assert!(html.contains(r#"<table style="border-color:#c00000" data-ed-lines="between">"#), "{html}");
    let brought = [
        ("n", Arg::Int(1)),
        ("0.kind", Arg::Str("table")),
        ("0.rows", Arg::Int(1)),
        ("0.cols", Arg::Int(1)),
        ("0.line-color", Arg::Int(red)),
        ("0.lines", Arg::Str("between")),
        ("0.0.0.n", Arg::Int(1)),
        ("0.0.0.0.n", Arg::Int(1)),
        ("0.0.0.0.0.text", Arg::Str("y")),
    ];
    let mut other = open(8);
    assert_eq!(send(&mut other, Request::default().run(paste::PASTE, &brought)).results, [Ok(2)]);
    assert!(
        other.html().contains(r#"<table style="border-color:#c00000" data-ed-lines="between">"#),
        "{}",
        other.html()
    );
}

#[test]
fn a_block_tells_its_whole_box_and_a_view_keeps_room_after_a_block_for_itself() {
    let mut session = open(7);
    let long = "words that run on ".repeat(20);
    let three = Request::default()
        .typed("first")
        .run(editing::SPLIT_BLOCK, &[])
        .typed(&long)
        .run(editing::SPLIT_BLOCK, &[])
        .typed("third");
    send(&mut session, three);
    // Each block's parts: `page x y width height`, of the whole block and not its first line.
    let frames = |session: &Session| -> Vec<(String, Vec<i64>)> {
        ask_all(session, paragraph::BLOCKS, &[])
            .unwrap()
            .into_iter()
            .map(|record| {
                let get = |name: &str| {
                    record.iter().find(|(said, _)| said == name).map(|(_, value)| value.clone()).unwrap()
                };
                let parts: Vec<i64> =
                    get("frames").split([' ', ';']).map(|part| part.parse().unwrap()).collect();
                (get("id"), parts)
            })
            .collect()
    };
    let before = frames(&session);
    assert_eq!(
        before.iter().map(|(_, parts)| parts.len()).collect::<Vec<_>>(),
        [5, 5, 5],
        "one part each, on one page"
    );
    let line = before[0].1[4];
    assert!(before[1].1[4] > line * 2, "the long block is as tall as its lines: {before:?}");
    assert!(before[2].1[2] >= before[1].1[2] + before[1].1[4], "the third stands under the whole second");
    // Room kept after the first block, in this view: the others stand that much lower; nothing
    // in the document changes, and taken away they stand where they stood.
    let snapshot = session.snapshot();
    let room = |id: &str, length: u32| Request::default().word(20).bytes(id.as_bytes()).word(length);
    let kept = send(&mut session, room(&before[0].0, 50 * 64));
    assert_eq!(kept.flags & DOC_CHANGED, 0);
    let lower = frames(&session);
    assert_eq!(lower[1].1[2] - before[1].1[2], 50 * 64);
    assert_eq!(lower[2].1[2] - before[2].1[2], 50 * 64);
    assert_eq!(lower[0].1, before[0].1, "the block itself stays where it is");
    assert_eq!(session.snapshot(), snapshot);
    assert_eq!(words(&session.rooms_after())[0], 1);
    send(&mut session, room(&before[0].0, 0));
    assert_eq!(frames(&session), before);
    assert_eq!(words(&session.rooms_after()), [0]);
    // A block that is not one keeps nothing.
    send(&mut session, room("nobody", 64));
    assert_eq!(words(&session.rooms_after()), [0]);
}

#[test]
fn a_look_is_turned_by_how_the_text_is_seen_and_the_look_says_how_it_is_seen() {
    let mut session = open(7);
    let seen = |session: &Session| -> Vec<String> {
        let attrs = look_all(session).attrs;
        ["bold-seen", "italic-seen", "underline-seen", "strike-seen"]
            .iter()
            .map(|name| {
                attrs
                    .iter()
                    .find(|(said, _)| said == name)
                    .map_or("missing".to_owned(), |(_, value)| value.clone())
            })
            .collect()
    };
    let all = |request: Request| request.press(LINE_START, false).press(LINE_END, true);
    // A title is bold of itself: seen bold, though its text says nothing of it.
    let title = Request::default().typed("Head").run(heading::SET_HEADING, &[("level", Arg::Int(1))]);
    send(&mut session, all(title));
    assert_eq!(seen(&session), ["true", "false", "false", "false"]);
    // Made plain, it says so; made bold again it says nothing, and is seen bold.
    send(&mut session, Request::default().run(marks::TOGGLE_BOLD, &[]));
    assert_eq!(seen(&session)[0], "false");
    assert!(session.html().contains("font-weight:normal"), "{}", session.html());
    send(&mut session, Request::default().run(marks::TOGGLE_BOLD, &[]));
    assert_eq!((seen(&session)[0].as_str(), session.html().contains("font-weight")), ("true", false));
    // At the caret in a title: what is typed next is plain, then bold again.
    send(&mut session, Request::default().press(LINE_END, false).run(marks::TOGGLE_BOLD, &[]));
    assert_eq!(seen(&session)[0], "false");
    send(&mut session, Request::default().typed(" plain"));
    assert!(
        session.html().contains(r#"<span style="font-weight:normal;"> plain</span>"#),
        "{}",
        session.html()
    );
    // Italic, underlined and struck through: on over the whole title, then off, each by how it is seen.
    for (which, toggle) in
        [(1, marks::TOGGLE_ITALIC), (2, marks::TOGGLE_UNDERLINE), (3, marks::TOGGLE_STRIKE)]
    {
        send(&mut session, all(Request::default()).run(toggle, &[]));
        let on = seen(&session)[which].clone();
        send(&mut session, Request::default().run(toggle, &[]));
        assert_eq!((on.as_str(), seen(&session)[which].as_str()), ("true", "false"), "{toggle}");
    }
    // Part bold and part not: neither.
    send(&mut session, Request::default().press(LINE_START, false).press(LINE_END, true));
    assert_eq!(seen(&session)[0], "null");
}

#[test]
fn text_of_a_title_that_says_it_is_not_bold_is_copied_and_brought_so() {
    use ed_product_clm::{clause, paste};
    let mut session = open(7);
    let bold = |request: Request| request.run(marks::TOGGLE_BOLD, &[]);
    // A title whose last word was made plain, and a clause whose whole title was.
    let title = Request::default().typed("Head rest").run(heading::SET_HEADING, &[("level", Arg::Int(1))]);
    let mut title = title.press(LINE_END, false);
    for _ in 0..4 {
        title = title.press(LEFT, true);
    }
    let after = bold(title).press(LINE_END, false).run(editing::SPLIT_BLOCK, &[]);
    let clause = after.run(clause::INSERT_CLAUSE, &[("id", Arg::Str("pay"))]).typed("Pay");
    let plain = bold(clause.press(LINE_START, false).press(LINE_END, true));
    send(&mut session, plain.press(DOWN, false).typed("now"));
    send(&mut session, Request::default().press(DOC_START, false).press(DOC_END, true));
    let regular = |words: &str| format!(r#"<span style="font-weight:normal;">{words}</span>"#);
    let head = format!(r#"<h1 dir="ltr">Head {}</h1>"#, regular("rest"));
    let written = |of: &str| {
        format!(
            r#"{head}<h2 dir="ltr" data-ed-block="clause?of=s:{of}&amp;title=b:1">{}</h2><p dir="ltr" data-ed-block="clause?of=s:{of}">now</p>"#,
            regular("Pay"),
        )
    };
    assert_eq!(session.picked_html(), written("pay"), "what is not bold in a title says so");
    // Brought as a reader of that HTML says it — text that is not bold says `bold` is not so —
    // it is the same again: plain in the two titles. A paragraph's text, said not to be bold as
    // foreign HTML says it of everything, says nothing of it: it is plain by itself.
    let no = Arg::Yes(false);
    let brought = [
        ("n", Arg::Int(3)),
        ("0.kind", Arg::Str("h")),
        ("0.level", Arg::Int(1)),
        ("0.n", Arg::Int(2)),
        ("0.0.text", Arg::Str("Head ")),
        ("0.1.text", Arg::Str("rest")),
        ("0.1.bold", no),
        ("0.1.italic", no),
        ("1.kind", Arg::Str("h")),
        ("1.level", Arg::Int(2)),
        ("1.block", Arg::Str("clause?of=s:pay&title=b:1")),
        ("1.n", Arg::Int(1)),
        ("1.0.text", Arg::Str("Pay")),
        ("1.0.bold", no),
        ("2.block", Arg::Str("clause?of=s:pay")),
        ("2.n", Arg::Int(1)),
        ("2.0.text", Arg::Str("now")),
        ("2.0.bold", no),
        ("2.0.italic", no),
    ];
    let mut other = open(8);
    let reply = send(&mut other, Request::default().run(paste::PASTE, &brought));
    assert_eq!(reply.results, [Ok(2)]);
    send(&mut other, Request::default().press(DOC_START, false).press(DOC_END, true));
    let html = other.picked_html();
    let of =
        html.split("of=s:").nth(1).and_then(|rest| rest.split('&').next()).unwrap_or_default().to_owned();
    assert_eq!(html, written(&of));
    // In the document, only the text of the two titles says anything of being bold.
    let doc = other.view().editor().view();
    let said: Vec<bool> = text_blocks(doc)
        .into_iter()
        .map(|block| {
            let len = doc.text_len(block).unwrap();
            let ids = doc.ids_between(block, 0, len).unwrap();
            ids.iter().any(|range| doc.char_props(range).iter().any(|(_, props)| !props.is_empty()))
        })
        .collect();
    assert_eq!(said, [true, true, false]);
}

#[test]
fn quotes_that_follow_one_another_are_copied_as_one_quote() {
    use ed_product_clm::quote;
    let mut session = open(7);
    let split = |request: Request| request.run(editing::SPLIT_BLOCK, &[]);
    let first = split(Request::default().typed("plain")).typed("said").run(quote::TOGGLE_QUOTE, &[]);
    let second = split(first).typed("more");
    // The key that starts a block twice: an empty quote, then the end of the quote.
    let after = split(split(second)).typed("after");
    send(&mut session, after.press(DOC_START, false).press(DOC_END, true));
    assert_eq!(
        session.picked_html(),
        concat!(
            r#"<p dir="ltr">plain</p>"#,
            r#"<blockquote><p dir="ltr">said</p><p dir="ltr">more</p></blockquote>"#,
            r#"<p dir="ltr">after</p>"#
        )
    );
    // A quote at the end of what is copied is closed.
    send(&mut session, Request::default().press(DOC_START, false).press(DOWN, false).press(DOWN, true));
    assert_eq!(session.picked_html(), r#"<blockquote><p dir="ltr">said</p></blockquote>"#);
}

#[test]
fn a_row_column_or_table_picked_whose_last_cell_is_empty_has_all_its_cells_coloured() {
    let mut session = open(7);
    let table = Request::default()
        .typed("before")
        .run(table::INSERT_TABLE, &[("rows", Arg::Int(2)), ("cols", Arg::Int(3))])
        .typed("a");
    send(&mut session, table);
    let filled = |session: &Session| -> usize {
        ask(session, table::CELLS, &[])
            .unwrap()
            .iter()
            .filter(|cell| cell.iter().any(|(name, _)| name == "fill"))
            .count()
    };
    let paint = [("value", Arg::Int(0xE2EF_DAFF))];
    for (pick, cells) in [(table::PICK_ROW, 3), (table::PICK_COLUMN, 2), (table::PICK_TABLE, 6)] {
        send(&mut session, Request::default().run(pick, &[]).run(table::SET_CELL_FILL, &paint));
        assert_eq!(filled(&session), cells, "{pick}");
        send(&mut session, Request::default().run(table::PICK_TABLE, &[]).run(table::SET_CELL_FILL, &[]));
        assert_eq!(filled(&session), 0);
    }
}

#[test]
fn of_a_table_the_cells_picked_are_copied_and_no_more() {
    let mut session = open(7);
    let mut table =
        Request::default().run(table::INSERT_TABLE, &[("rows", Arg::Int(3)), ("cols", Arg::Int(3))]);
    for (at, text) in ["a", "b", "c", "d", "e", "f", "g", "h", "i"].into_iter().enumerate() {
        if at > 0 {
            table = table.run(editing::TAB, &[]);
        }
        table = table.typed(text);
    }
    send(&mut session, table);
    let cell = |text: &str| format!(r#"<td><p dir="ltr">{text}</p></td>"#);
    // The caret's row, and its column: a table of those cells.
    send(&mut session, Request::default().run(table::PICK_ROW, &[]));
    assert_eq!(
        session.picked_html(),
        format!("<table><tr>{}{}{}</tr></table>", cell("g"), cell("h"), cell("i"))
    );
    send(&mut session, Request::default().run(table::PICK_COLUMN, &[]));
    let column = format!("<table><tr>{}</tr><tr>{}</tr><tr>{}</tr></table>", cell("c"), cell("f"), cell("i"));
    assert_eq!(session.picked_html(), column);
    // Words picked inside one cell are words, not a table.
    send(&mut session, Request::default().press(DOC_END, false).press(LEFT, false).press(LEFT, true));
    assert_eq!(session.picked_html(), r#"<p dir="ltr">i</p>"#);
    // A cell with nothing in it is a cell of what is copied all the same.
    let emptied =
        Request::default().press(DOC_END, false).press(LEFT, false).run(editing::DELETE_BACKWARD, &[]);
    send(&mut session, emptied.run(table::PICK_ROW, &[]));
    let empty = r#"<td><p dir="ltr"><br></p></td>"#;
    assert_eq!(session.picked_html(), format!("<table><tr>{}{}{empty}</tr></table>", cell("g"), cell("h")));
    send(&mut session, Request::default().press(DOC_END, false).press(LEFT, false).typed("i"));
    // A column that says how wide it is says so where it is copied.
    let wide = Request::default().run(table::SET_COLUMN_WIDTH, &[("width", Arg::Int(50 * 64))]);
    send(&mut session, wide.run(table::PICK_ROW, &[]));
    let columns = r#"<colgroup><col><col><col style="width:50pt"></colgroup>"#;
    assert_eq!(
        session.picked_html(),
        format!("<table>{columns}<tr>{}{}{}</tr></table>", cell("g"), cell("h"), cell("i"))
    );
}

#[test]
fn what_is_picked_is_copied_as_html_with_its_looks_titles_lists_and_tables() {
    use ed_product_clm::list;
    let mut session = open(7);
    let split = |request: Request| request.run(editing::SPLIT_BLOCK, &[]);
    let title = Request::default().typed("Title").run(heading::SET_HEADING, &[("level", Arg::Int(1))]);
    let bold = |request: Request| request.run(marks::TOGGLE_BOLD, &[]);
    let words = bold(bold(split(title).typed("plain ")).typed("bold")).typed(" ");
    let link = words.run(marks::SET_LINK, &[("value", Arg::Str("https://example.com/a?b&c"))]).typed("link");
    let listed =
        split(link.run(marks::SET_LINK, &[])).run(list::TOGGLE_LIST, &[("kind", Arg::Str("bullet"))]);
    let items = split(split(listed.typed("one")).typed("two <2>"));
    let after = items.run(list::TOGGLE_LIST, &[("kind", Arg::Str("bullet"))]).typed("end");
    let table = after.run(table::INSERT_TABLE, &[("rows", Arg::Int(1)), ("cols", Arg::Int(2))]);
    send(&mut session, table.typed("a").run(editing::TAB, &[]).typed("b"));
    assert_eq!(session.picked_html(), "", "nothing is picked");
    send(&mut session, Request::default().press(DOC_START, false).press(DOC_END, true));
    let html = session.picked_html();
    let expected = concat!(
        r#"<h1 dir="ltr">Title</h1>"#,
        r#"<p dir="ltr">plain <b>bold</b> <a href="https://example.com/a?b&amp;c">link</a></p>"#,
        r#"<ul><li dir="ltr">one</li><li dir="ltr">two &lt;2&gt;</li></ul>"#,
        r#"<p dir="ltr">end</p>"#,
        r#"<table><tr><td><p dir="ltr">a</p></td><td><p dir="ltr">b</p></td></tr></table>"#,
    );
    assert_eq!(html, expected);
    // Part of a block is copied as that part, in the block's kind; a list's item without its start
    // is a paragraph.
    send(&mut session, Request::default().press(DOC_START, false).press(RIGHT, false).press(RIGHT, true));
    assert_eq!(session.picked_html(), r#"<h1 dir="ltr">i</h1>"#);
    // A picture is copied as a picture, with its size in pixels and what it shows in words.
    let pictured = [
        ("src", Arg::Str("/files/seal.png")),
        ("width", Arg::Int(i64::from(Au::points(30).0))),
        ("height", Arg::Int(i64::from(Au::points(15).0))),
        ("alt", Arg::Str("The \"seal\"")),
    ];
    let at_start =
        Request::default().press(DOC_START, false).run(ed_product_clm::image::INSERT_IMAGE, &pictured);
    send(&mut session, at_start.press(DOC_START, false).press(RIGHT, true).press(RIGHT, true));
    assert_eq!(
        session.picked_html(),
        r#"<h1 dir="ltr"><img src="/files/seal.png" width="40" height="20" alt="The &quot;seal&quot;">T</h1>"#
    );
    // A field is copied as itself: the words it shows, and what its plugin wrote of it.
    let made = [("id", Arg::Str("who")), ("name", Arg::Str("Name <1>")), ("type", Arg::Str("text"))];
    let with_field = Request::default().press(DOC_START, false).run(field::INSERT_FIELD, &made);
    send(&mut session, with_field.press(DOC_START, false).press(RIGHT, true));
    assert_eq!(
        session.picked_html(),
        concat!(
            r#"<h1 dir="ltr"><span data-ed-object="insert-field?was=s:who&amp;type=s:text&amp;name=s:Name &lt;1&gt;">"#,
            "Name &lt;1&gt;</span></h1>"
        )
    );
    send(&mut session, Request::default().press(DOC_START, false).run(editing::DELETE_FORWARD, &[]));
    // Cells picked from corner to corner are the table with those cells.
    send(&mut session, Request::default().press(DOC_END, false).press(LEFT, false).run(table::PICK_ROW, &[]));
    assert_eq!(
        session.picked_html(),
        r#"<table><tr><td><p dir="ltr">a</p></td><td><p dir="ltr">b</p></td></tr></table>"#
    );
}

#[test]
fn lists_are_copied_by_what_they_count_with_and_how_deep_they_are() {
    use ed_product_clm::list;
    let mut session = open(7);
    let split = |request: Request| request.run(editing::SPLIT_BLOCK, &[]);
    let kind =
        |request: Request, kind: &'static str| request.run(list::TOGGLE_LIST, &[("kind", Arg::Str(kind))]);
    let deeper = |request: Request| request.run(list::INDENT_LIST, &[]);
    // Letters; under the second, two of numbers a level down; then a third letter; then dots.
    let letters = split(split(kind(Request::default(), "alpha").typed("a")).typed("b"));
    let numbers = split(split(kind(deeper(letters), "decimal").typed("one")).typed("two"));
    let back = kind(numbers.run(list::OUTDENT_LIST, &[]), "alpha").typed("c");
    let dots = kind(split(back), "bullet").typed("dot");
    send(&mut session, dots);
    send(&mut session, Request::default().press(DOC_START, false).press(DOC_END, true));
    let expected = concat!(
        r#"<ol type="a" data-list="alpha"><li dir="ltr">a</li><li dir="ltr">b</li>"#,
        r#"<ol><li dir="ltr">one</li><li dir="ltr">two</li></ol>"#,
        r#"<li dir="ltr">c</li></ol>"#,
        r#"<ul><li dir="ltr">dot</li></ul>"#,
    );
    assert_eq!(session.picked_html(), expected);
    // An item picked from its start is an item; picked from inside, it is words of a paragraph.
    send(&mut session, Request::default().press(DOC_START, false).press(RIGHT, true));
    assert_eq!(session.picked_html(), r#"<ol type="a" data-list="alpha"><li dir="ltr">a</li></ol>"#);
    send(&mut session, Request::default().press(DOC_END, false).press(LEFT, true).press(LEFT, true));
    assert_eq!(session.picked_html(), r#"<p dir="ltr">ot</p>"#);
}

#[test]
fn an_address_typed_out_leads_where_it_says_once_a_space_follows() {
    let mut session = open(7);
    let linked = |session: &Session| -> Vec<(String, String)> {
        look(session).props.into_iter().filter(|(name, _)| name == "link").collect()
    };
    send(&mut session, Request::default().typed("see https://example.com/terms").typed(" "));
    assert_eq!(texts(&session), ["see https://example.com/terms "]);
    // The caret after the space is in no link; a step left it is, and so is the whole address.
    assert_eq!(linked(&session), vec![]);
    send(&mut session, Request::default().press(LEFT, false).press(LEFT, false));
    assert_eq!(linked(&session), [("link".to_owned(), "https://example.com/terms".to_owned())]);
    send(&mut session, Request::default().press(LINE_START, false).press(RIGHT, false));
    assert_eq!(linked(&session), vec![], "the word before the address is no link");
    // One step back takes the link and the space together.
    send(&mut session, Request::default().word(4));
    assert_eq!(texts(&session), ["see https://example.com/terms"]);
    send(&mut session, Request::default().press(DOC_END, false).press(LEFT, false));
    assert_eq!(linked(&session), vec![]);
    // What is no address stays words: a word, an address that leads nowhere, one in the middle of
    // a word; and an address that is a link already is left as it is.
    send(&mut session, Request::default().press(DOC_END, false).typed(" plain").typed(" "));
    send(&mut session, Request::default().typed("javascript:alert(1)").typed(" "));
    send(&mut session, Request::default().typed("https://").typed(" "));
    send(&mut session, Request::default().press(LEFT, false).press(LEFT, false));
    assert_eq!(linked(&session), vec![]);
    assert!(texts(&session)[0].ends_with("plain javascript:alert(1) https:// "));
    // The session says whether the document has nothing in it, and whether a command would do anything.
    assert!(!session.is_empty());
    let fresh = open(8);
    assert!(fresh.is_empty());
    let asked = |name: &str| Request::default().bytes(name.as_bytes()).word(0).0;
    assert!(fresh.can(&asked(marks::TOGGLE_BOLD)));
    assert!(!fresh.can(&asked(table::PICK_ROW)), "no table to pick a row of");
    assert!(!fresh.can(&asked("no-such-command")));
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
        })?;
        // A number that needs all its 64 bits, carried by the caret.
        let spec = PropSpec {
            name: Name::new("depth"),
            value: ValueType::Int,
            inherits: true,
            on: Scope::Everywhere,
        };
        let depth = r.prop(spec)?;
        r.command(&Name::new("dive"), move |tx, _| {
            tx.carry(vec![(depth, Some(AttrValue::Int(-5)))]);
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
    assert_eq!(send(&mut session, Request::default().run("dive", &[])).results, [Ok(1)]);
    assert_eq!(look(&session).props, [pair("depth", "-5")]);
}

/// What `look` says, read the way the shell reads it: flags, shared properties, mixed ones, attributes.
#[derive(PartialEq, Eq, Debug, Default)]
struct Shown {
    flags: u32,
    kind: String,
    props: Vec<(String, String)>,
    mixed: Vec<String>,
    attrs: Vec<(String, String)>,
}

/// What `look` says without how the text is seen (`bold-seen` and the like), which `look_all` keeps.
fn look(session: &Session) -> Shown {
    let mut shown = look_all(session);
    shown.attrs.retain(|(name, _)| !name.ends_with("-seen"));
    shown
}

fn look_all(session: &Session) -> Shown {
    let bytes = session.look();
    let all = words(&bytes);
    let mut at = 1;
    let text = |at: &mut usize| {
        let len = all[*at] as usize;
        let start = (*at + 1) * 4;
        *at += 1 + len.div_ceil(4);
        String::from_utf8(bytes[start..start + len].to_vec()).unwrap()
    };
    let value = |at: &mut usize| {
        *at += 1;
        match all[*at - 1] {
            0 => "null".to_owned(),
            1 => {
                *at += 1;
                (all[*at - 1] != 0).to_string()
            }
            2 => {
                *at += 2;
                (u64::from(all[*at - 2]) | u64::from(all[*at - 1]) << 32).cast_signed().to_string()
            }
            _ => text(at),
        }
    };
    let pairs = |at: &mut usize| {
        let count = all[*at];
        *at += 1;
        (0..count).map(|_| (text(at), value(at))).collect::<Vec<_>>()
    };
    let kind = text(&mut at);
    let mut props = pairs(&mut at);
    props.sort();
    let count = all[at];
    at += 1;
    let mixed = (0..count).map(|_| text(&mut at)).collect();
    let mut attrs = pairs(&mut at);
    assert_eq!(at, all.len());
    // The size the block gives its text is told beside what the block says: 12 points in a
    // paragraph, more in a title. The tests that list what a block says do not list it.
    let shown = attrs.iter().position(|(name, _)| name == "size-shown").map(|at| attrs.remove(at));
    let size = shown.and_then(|(_, size)| size.parse::<i64>().ok()).unwrap_or(0);
    // Where the caret stands is told the same way: its block's id, as long as an id is written,
    // and how far into the block's text. Not listed by those tests either.
    let block = attrs.iter().position(|(name, _)| name == "block-id").map(|at| attrs.remove(at));
    let offset = attrs.iter().position(|(name, _)| name == "offset").map(|at| attrs.remove(at));
    assert_eq!(block.is_some(), offset.is_some());
    assert!(block.is_none_or(|(_, id)| id.len() == 36), "an id");
    assert!(offset.is_none_or(|(_, offset)| offset.parse::<u64>().is_ok()), "an offset");
    assert!(
        kind.is_empty() || (kind == "paragraph" && size == 768) || (kind != "paragraph" && size >= 640),
        "{kind} {size}"
    );
    Shown { flags: all[0], kind, props, mixed, attrs }
}

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_owned(), value.to_owned())
}

#[test]
fn a_look_chosen_with_nothing_picked_shows_in_the_next_text_typed() {
    let mut session = open(7);
    assert_eq!(look(&session), Shown { kind: "paragraph".to_owned(), ..Shown::default() });
    let bold = || Request::default().run(marks::TOGGLE_BOLD, &[]);
    let chosen = send(&mut session, bold());
    assert_eq!((chosen.results, chosen.flags & DOC_CHANGED), (vec![Ok(1)], 0), "nothing is written yet");
    assert_eq!(look(&session).props, [pair("bold", "true")]);
    send(&mut session, Request::default().typed("ab"));
    let typed = Shown {
        flags: 1,
        kind: "paragraph".to_owned(),
        props: vec![pair("bold", "true")],
        ..Shown::default()
    };
    assert_eq!(look(&session), typed);
    // Chosen again it is let go of, and the next letter is plain although it follows bold ones.
    send(&mut session, bold());
    assert_eq!(look(&session).props, []);
    send(&mut session, Request::default().typed("c").press(LEFT, true));
    assert_eq!((session.picked_text(), look(&session).props), ("c".to_owned(), vec![]));
    send(&mut session, Request::default().press(DOC_START, true));
    assert_eq!((look(&session).props, look(&session).mixed), (vec![], vec!["bold".to_owned()]));
    // Two looks are carried together, and a value too.
    let size = Arg::Int(i64::from(Au::points(30).0));
    let both = Request::default().press(DOC_END, false).run(marks::TOGGLE_ITALIC, &[]);
    send(&mut session, both.run(marks::SET_SIZE, &[("value", size)]));
    assert_eq!(look(&session).props, [pair("italic", "true"), pair("size", "1920")]);
    // Moving the caret lets go of what it carried, and so does taking a step back.
    send(
        &mut session,
        Request::default().press(LEFT, false).press(RIGHT, false).typed("d").press(LEFT, true),
    );
    assert_eq!((session.picked_text(), look(&session).props), ("d".to_owned(), vec![]));
    send(&mut session, Request::default().press(DOC_END, false).run(marks::TOGGLE_ITALIC, &[]).word(4));
    assert_eq!(look(&session).props, []);
    assert_eq!(look(&session).flags, 3, "something to undo and something to redo");
}

#[test]
fn a_new_block_carries_on_in_the_look_of_the_text_before_it() {
    let mut session = open(7);
    let write = Request::default().run(marks::TOGGLE_BOLD, &[]).typed("title");
    send(&mut session, write.run(editing::SPLIT_BLOCK, &[]));
    assert_eq!(look(&session).props, [pair("bold", "true")]);
    send(&mut session, Request::default().typed("x").press(LEFT, true));
    assert_eq!((session.picked_text(), look(&session).props), ("x".to_owned(), vec![pair("bold", "true")]));
    // What the caret carried and the text does not have goes into the new block too.
    let slanted = Request::default().press(DOC_END, false).run(marks::TOGGLE_ITALIC, &[]);
    send(&mut session, slanted.run(editing::SPLIT_BLOCK, &[]));
    assert_eq!(look(&session).props, [pair("bold", "true"), pair("italic", "true")]);
    // A block split off with text in it takes its look from that text, not from where it was split.
    let plain = Request::default().run(marks::TOGGLE_BOLD, &[]).run(marks::TOGGLE_ITALIC, &[]).typed("plain");
    send(&mut session, plain);
    let split = Request::default().press(DOC_START, false).press(RIGHT, false).press(RIGHT, false);
    send(&mut session, split.run(editing::SPLIT_BLOCK, &[]).press(DOC_END, false));
    for _ in 0..5 {
        send(&mut session, Request::default().press(LEFT, false));
    }
    assert_eq!(look(&session).props, []);
    send(&mut session, Request::default().run(editing::SPLIT_BLOCK, &[]));
    assert_eq!(look(&session).props, [], "split between bold x and plain text: the new block is plain");
    // The block's own settings are shown beside the look of its text.
    let align = [("value", Arg::Str("center"))];
    send(&mut session, Request::default().run(paragraph::SET_ALIGN, &align));
    assert_eq!(look(&session).attrs, [pair("align", "center")]);
    send(&mut session, Request::default().press(DOC_START, false));
    assert_eq!(look(&session).attrs, []);
}

#[test]
fn a_second_click_picks_the_word_and_a_third_the_block() {
    let mut session = open(7);
    send(
        &mut session,
        Request::default().typed("one two  three").run(editing::SPLIT_BLOCK, &[]).typed("next"),
    );
    let at = |session: &mut Session, steps: usize| {
        let mut request = Request::default().press(DOC_START, false);
        for _ in 0..steps {
            request = request.press(RIGHT, false);
        }
        let [x, y, _, height] = send(session, request).caret.1;
        (x, y + height / 2)
    };
    for (steps, word) in [(5, "two"), (4, "two"), (0, "one"), (2, "one"), (13, "three"), (14, "three")] {
        let (x, y) = at(&mut session, steps);
        let picked = send(&mut session, Request::default().pick(0, x, y, 0));
        assert_eq!((picked.results, session.picked_text()), (vec![Ok(1)], word.to_owned()), "{steps}");
    }
    let (x, y) = at(&mut session, 5);
    send(&mut session, Request::default().pick(0, x, y, 1));
    assert_eq!(session.picked_text(), "one two  three");
    assert_eq!(send(&mut session, Request::default().pick(5, x, y, 1)).results, [Ok(0)], "no such page");
    assert!(send(&mut session, Request::default().pick(0, x, y, 3)).results[0].is_err());
    // Held after a second click, the mouse picks on from the word that click picked: to the end
    // of a word further on, to the start of one before it; with no word picked before, nothing.
    let (x, y) = at(&mut session, 5);
    send(&mut session, Request::default().pick(0, x, y, 0));
    assert_eq!(session.picked_text(), "two");
    let (far_x, _) = at(&mut session, 11);
    send(&mut session, Request::default().pick(0, x, y, 0));
    assert_eq!(send(&mut session, Request::default().pick(0, far_x, y, 2)).results, [Ok(1)]);
    assert_eq!(session.picked_text(), "two  three");
    let (near_x, _) = at(&mut session, 1);
    send(&mut session, Request::default().pick(0, x, y, 0));
    send(&mut session, Request::default().pick(0, near_x, y, 2));
    assert_eq!(session.picked_text(), "one two");
    // By blocks: to the start of the caret's block, then to the start of the one before.
    send(&mut session, Request::default().press(DOC_END, false).press(12, false).typed("<"));
    send(&mut session, Request::default().press(12, false).press(12, false).typed("^"));
    assert_eq!(texts(&session), ["^one two  three", "<next"]);
    send(&mut session, Request::default().press(13, false).typed(">"));
    assert_eq!(texts(&session), ["^one two  three", "><next"]);
}

#[test]
fn the_look_of_picked_text_is_what_all_of_it_shares() {
    let mut session = open(7);
    let size = |points: i32| [("value", Arg::Int(i64::from(Au::points(points).0)))];
    let write = Request::default().run(marks::TOGGLE_BOLD, &[]).typed("ab").run(marks::SET_SIZE, &size(20));
    send(&mut session, write.typed("cd").run(editing::SPLIT_BLOCK, &[]).typed("ef"));
    send(&mut session, Request::default().run(marks::TOGGLE_ITALIC, &[]).typed("gh"));
    // "ab" bold, "cd" bold and large; in the next block "ef" bold and large, "gh" italic as well.
    let pick = |session: &mut Session, from: usize, to: usize| {
        let mut request = Request::default().press(DOC_START, false);
        for step in 0..to {
            request = request.press(RIGHT, step >= from);
        }
        send(session, request);
        let shown = look(session);
        (session.picked_text(), shown.props, shown.mixed)
    };
    let (bold, large, italic) = (pair("bold", "true"), pair("size", "1280"), pair("italic", "true"));
    let none: Vec<String> = Vec::new();
    assert_eq!(pick(&mut session, 0, 2), ("ab".to_owned(), vec![bold.clone()], none.clone()));
    assert_eq!(pick(&mut session, 1, 3), ("bc".to_owned(), vec![bold.clone()], vec!["size".to_owned()]));
    assert_eq!(pick(&mut session, 2, 4), ("cd".to_owned(), vec![bold.clone(), large.clone()], none.clone()));
    // Across the two blocks: from "cd" to "ef" all is bold and large; with "gh" the slant is in part only.
    assert_eq!(pick(&mut session, 2, 7), ("cd\nef".to_owned(), vec![bold.clone(), large.clone()], none));
    let (text, props, mixed) = pick(&mut session, 0, 9);
    assert_eq!((text, props), ("abcd\nefgh".to_owned(), vec![bold.clone()]));
    assert_eq!(mixed.len(), 2, "{mixed:?}");
    // The other way round it is the same text and the same look.
    send(&mut session, Request::default().press(DOC_END, false).press(LEFT, true).press(LEFT, true));
    assert_eq!((session.picked_text(), look(&session).props), ("gh".to_owned(), vec![bold, italic, large]));
}

#[test]
fn the_page_keys_keep_to_where_they_set_out_from() {
    let mut session = open(7);
    let mut request = Request::default();
    for _ in 0..40 {
        request = request.typed("a long line of text").run(editing::SPLIT_BLOCK, &[]);
    }
    send(&mut session, request);
    let pt = |points: i32| Au::points(points).0 as u32;
    let sheet = Request::default().word(7).word(pt(300)).word(pt(200)).word(pt(20)).word(pt(20)).word(pt(20));
    send(&mut session, sheet.word(pt(20)).word(0));
    // How many lines a page holds: the first step down that changes the page.
    let mut lines = 0;
    send(&mut session, Request::default().press(DOC_START, false));
    while send(&mut session, Request::default().press(DOWN, false)).caret.0 == 0 {
        lines += 1;
        assert!(lines < 40, "the first page never ends");
    }
    assert!(lines > 3);
    // The third line of the second page becomes a short one.
    let shorten = Request::default().press(DOWN, false).press(DOWN, false).press(LINE_END, true).typed("x");
    send(&mut session, shorten);
    // From the end of the third line of the first page: down a page to the end of the short line, down
    // another to the end of a long one again, at the same height on each page.
    let third = Request::default().press(DOC_START, false).press(DOWN, false).press(DOWN, false);
    let from = send(&mut session, third.press(LINE_END, false)).caret;
    let short = send(&mut session, Request::default().press(PAGE_DOWN, false)).caret;
    let long = send(&mut session, Request::default().press(PAGE_DOWN, false)).caret;
    assert_eq!((short.0, long.0), (1, 2));
    assert!(short.1[0] < from.1[0] - 1000, "{short:?} {from:?}");
    assert_eq!((short.1[1], long.1), (from.1[1], from.1));
    assert!(from.1[1] > pt(40).cast_signed(), "not the first line");
    let back = send(&mut session, Request::default().press(PAGE_UP, false).press(PAGE_UP, false)).caret;
    assert_eq!(back, from);
    // With no page to go to, the keys go to the two ends of the document.
    let top = send(&mut session, Request::default().press(PAGE_UP, false));
    assert_eq!((top.results, top.caret.1[..2].to_vec()), (vec![Ok(1)], vec![pt(20).cast_signed(); 2]));
    let more = Request::default().press(DOC_END, false).typed("z").run(editing::SPLIT_BLOCK, &[]).typed("z");
    let last = send(&mut session, more).caret;
    let up = send(&mut session, Request::default().press(UP, false));
    assert_eq!((up.results, up.caret.0), (vec![Ok(1)], last.0), "one line up on the last page");
    let end = send(&mut session, Request::default().press(PAGE_DOWN, false).press(PAGE_DOWN, false));
    assert_eq!((end.results, end.caret), (vec![Ok(1), Ok(0)], last));
}

#[test]
fn a_block_split_off_with_text_in_it_looks_like_that_text() {
    let mut session = open(7);
    let write = Request::default().run(marks::TOGGLE_BOLD, &[]).typed("ab").run(marks::TOGGLE_BOLD, &[]);
    send(&mut session, write.typed("cd"));
    let middle = Request::default().press(DOC_START, false).press(RIGHT, false).press(RIGHT, false);
    send(&mut session, middle);
    assert_eq!(look(&session).props, [pair("bold", "true")], "after the bold letters");
    send(&mut session, Request::default().run(editing::SPLIT_BLOCK, &[]));
    assert_eq!(texts(&session), ["ab", "cd"]);
    assert_eq!(look(&session).props, [], "before the plain letters of the new block");
    send(&mut session, Request::default().typed("x").press(LEFT, true));
    assert_eq!((session.picked_text(), look(&session).props), ("x".to_owned(), vec![]));
}

#[test]
fn a_title_is_set_larger_and_the_block_after_it_is_a_paragraph_again() {
    let mut session = open(7);
    let level = |level: i64| [("level", Arg::Int(level))];
    send(&mut session, Request::default().typed("Title"));
    let plain = send(&mut session, Request::default()).caret.1[3];
    let made = send(&mut session, Request::default().run(heading::SET_HEADING, &level(1)));
    assert_eq!(made.results, [Ok(2)]);
    let shown = look(&session);
    assert_eq!((shown.kind.as_str(), shown.attrs), ("heading", vec![pair("level", "1")]));
    assert!(made.caret.1[3] > plain * 3 / 2, "a taller caret: {} then {}", plain, made.caret.1[3]);
    // A smaller title is smaller; a level there is not is refused.
    let second = send(&mut session, Request::default().run(heading::SET_HEADING, &level(2)));
    assert!(second.caret.1[3] < made.caret.1[3] && second.caret.1[3] > plain);
    assert!(send(&mut session, Request::default().run(heading::SET_HEADING, &level(7))).results[0].is_err());
    // A new block at the end of a title is a paragraph without the title's level, in the plain look.
    let next = send(&mut session, Request::default().run(editing::SPLIT_BLOCK, &[]).typed("text"));
    let shown = look(&session);
    assert_eq!((shown.kind.as_str(), shown.attrs, shown.props), ("paragraph", vec![], vec![]));
    assert_eq!(next.caret.1[3], plain);
    // Split in the middle, both halves stay titles.
    let middle = Request::default().press(DOC_START, false).press(RIGHT, false).press(RIGHT, false);
    send(&mut session, middle.run(editing::SPLIT_BLOCK, &[]));
    assert_eq!(texts(&session), ["Ti", "tle", "text"]);
    assert_eq!(look(&session).kind, "heading");
    send(&mut session, Request::default().press(DOC_START, false));
    assert_eq!(look(&session).kind, "heading");
    // Back to a paragraph: the level goes with the kind, and undo brings both back.
    assert_eq!(send(&mut session, Request::default().run(heading::SET_HEADING, &[])).results, [Ok(2)]);
    let shown = look(&session);
    assert_eq!((shown.kind.as_str(), shown.attrs), ("paragraph", vec![]));
    send(&mut session, Request::default().word(4));
    let shown = look(&session);
    assert_eq!((shown.kind.as_str(), shown.attrs), ("heading", vec![pair("level", "2")]));
}

#[test]
fn the_sheet_a_document_asks_for_is_the_sheet_it_is_shown_on() {
    let mut session = open(7);
    let a4 = (Au::points(595).0, Au::points(842).0);
    assert_eq!(send(&mut session, Request::default()).sheet, a4);
    let length = |points: i32| Arg::Int(i64::from(Au::points(points).0));
    let small = [(document::PAGE_WIDTH, length(300)), (document::MARGIN_START, length(30))];
    let set = send(&mut session, Request::default().run(document::SET_PAGE, &small));
    assert_eq!((set.results, set.sheet), (vec![Ok(2)], (Au::points(300).0, a4.1)));
    assert_eq!(set.caret.1[0], Au::points(30).0);
    // A sheet set from outside is for what the document does not say: its own width stays.
    let pt = |points: i32| Au::points(points).0 as u32;
    let outside =
        Request::default().word(7).word(pt(400)).word(pt(500)).word(pt(20)).word(pt(20)).word(pt(20));
    let other = send(&mut session, outside.word(pt(20)).word(0));
    assert_eq!(other.sheet, (Au::points(300).0, Au::points(500).0));
    // A line at the foot of the page is part of what the page shows, and of its digest.
    let before = (session.page(0), session.digests(0, 1));
    let foot = [("text", Arg::Str("page {page} of {pages}")), ("align", Arg::Str("center"))];
    assert_eq!(send(&mut session, Request::default().run(document::SET_FOOTER, &foot)).results, [Ok(2)]);
    assert_eq!(glyphs(&shown(&session, 0)), 11, "page 1 of 1");
    assert_ne!(session.digests(0, 1), before.1);
    send(&mut session, Request::default().word(4));
    assert_eq!((session.page(0), session.digests(0, 1)), before);
    // Another user's copy follows, and undo brings the old sheet back.
    let mut copy = Session::open(&plugins(), 9, 1, 0, &session.snapshot()).unwrap();
    assert_eq!(send(&mut copy, Request::default()).sheet, (Au::points(300).0, a4.1));
    assert_eq!(send(&mut session, Request::default().word(4)).sheet, (Au::points(400).0, Au::points(500).0));
}

#[test]
fn letters_typed_one_after_another_are_undone_together() {
    let mut session = open(7);
    let undo = |session: &mut Session| {
        send(session, Request::default().word(4));
        texts(session).join("|")
    };
    // Each letter is a request of its own, as keys are.
    for letter in ["o", "n", "e", " ", "t", "w", "o"] {
        send(&mut session, Request::default().typed(letter));
    }
    assert_eq!(undo(&mut session), "");
    assert_eq!(send(&mut session, Request::default().word(5)).results, [Ok(2)]);
    assert_eq!(texts(&session), ["one two"], "and done again together");
    // A pause, a move of the caret, another kind of change and an undo each end the run.
    send(&mut session, Request::default().typed("a").word(10).typed("b"));
    assert_eq!(undo(&mut session), "one twoa", "after a pause");
    send(&mut session, Request::default().typed("b").press(LEFT, false).press(RIGHT, false).typed("c"));
    assert_eq!(undo(&mut session), "one twoab", "after the caret moved");
    send(&mut session, Request::default().typed("c").run(editing::SPLIT_BLOCK, &[]).typed("d").typed("e"));
    assert_eq!(undo(&mut session), "one twoabc|", "the new block is a step of its own");
    assert_eq!(undo(&mut session), "one twoabc");
    send(&mut session, Request::default().typed("d"));
    assert_eq!(undo(&mut session), "one twoabc", "typing after an undo starts again");
    assert_eq!(undo(&mut session), "one twoab");
    // Erasing goes together with erasing the same way, not with typing; a line break and a tab stand
    // alone.
    let back = || Request::default().run(editing::DELETE_BACKWARD, &[]);
    send(&mut session, back());
    send(&mut session, back());
    send(&mut session, Request::default().typed("x").typed("y"));
    assert_eq!(texts(&session), ["one twoxy"]);
    assert_eq!(undo(&mut session), "one two");
    assert_eq!(undo(&mut session), "one twoab");
    let forward = Request::default().press(DOC_START, false).run(editing::DELETE_FORWARD, &[]);
    send(&mut session, forward.run(editing::DELETE_FORWARD, &[]).run(editing::DELETE_BACKWARD, &[]));
    assert_eq!(texts(&session), ["e twoab"], "nothing before the start to erase");
    send(&mut session, Request::default().typed("z").run(editing::TAB, &[]).typed("q"));
    assert_eq!(undo(&mut session), "z\te twoab");
    assert_eq!(undo(&mut session), "ze twoab");
    assert_eq!(undo(&mut session), "e twoab");
    assert_eq!(undo(&mut session), "one twoab");
    // A line break between letters is a step of its own, and so is each way of erasing.
    send(
        &mut session,
        Request::default().press(DOC_END, false).typed("p").run(editing::INSERT_LINE_BREAK, &[]),
    );
    send(&mut session, Request::default().typed("q"));
    assert_eq!(undo(&mut session), "one twoabp\n");
    assert_eq!(undo(&mut session), "one twoabp");
    send(
        &mut session,
        Request::default().press(LEFT, false).press(LEFT, false).run(editing::DELETE_BACKWARD, &[]),
    );
    send(&mut session, Request::default().run(editing::DELETE_FORWARD, &[]));
    assert_eq!(texts(&session), ["one twop"]);
    assert_eq!(undo(&mut session), "one twobp", "the letter erased forwards comes back alone");
    assert_eq!(undo(&mut session), "one twoabp");
    assert_eq!(undo(&mut session), "one twoab");
    // Typed over picked text, the text taken and the letters that follow are one step.
    send(&mut session, Request::default().press(DOC_START, false).press(DOC_END, true).typed("n").typed("o"));
    assert_eq!(texts(&session), ["no"]);
    assert_eq!(undo(&mut session), "one twoab");
}

#[test]
fn what_another_user_writes_between_two_letters_is_not_undone_with_them() {
    let mut server = Sequencer::new(blank().unwrap(), Arc::new(AllowAll));
    let (mut ann, mut ben) = (open(7), open(8));
    send(&mut ann, Request::default().typed("a"));
    send(&mut ben, Request::default().typed("B"));
    let mut all = commit(&mut server, &mut ann);
    all.extend(commit(&mut server, &mut ben));
    deliver(&mut ann, &all);
    send(&mut ann, Request::default().typed("c"));
    let together = texts(&ann).concat();
    assert_eq!(together.len(), 3);
    send(&mut ann, Request::default().word(4));
    assert_eq!(texts(&ann), ["B"], "both of her letters go in one step, his stays");
}

/// Where on the pages the binding says a record's object stands.
const PLACE: [&str; 5] = ["height", "page", "width", "x", "y"];

/// What a question is answered with: the records, each its names and values in the order they came,
/// without where each stands.
fn ask(session: &Session, name: &str, args: &[(&str, Arg<'_>)]) -> Option<Vec<Vec<(String, String)>>> {
    let mut records = ask_all(session, name, args)?;
    for record in &mut records {
        record.retain(|(name, _)| !PLACE.contains(&name.as_str()) && name != "frames");
    }
    Some(records)
}

fn ask_all(session: &Session, name: &str, args: &[(&str, Arg<'_>)]) -> Option<Vec<Vec<(String, String)>>> {
    let request = Request::default().run(name, args).0;
    told(&session.ask(&request[4..]))
}

/// Records as the binding writes an answer.
fn told(bytes: &[u8]) -> Option<Vec<Vec<(String, String)>>> {
    let all = words(bytes);
    if all[0] == 0 {
        assert_eq!(all.len(), 1);
        return None;
    }
    let mut at = 2;
    let text = |at: &mut usize| {
        let len = all[*at] as usize;
        let start = (*at + 1) * 4;
        *at += 1 + len.div_ceil(4);
        String::from_utf8(bytes[start..start + len].to_vec()).unwrap()
    };
    let mut records = Vec::new();
    for _ in 0..all[1] {
        let count = all[at];
        at += 1;
        let mut record = Vec::new();
        for _ in 0..count {
            let name = text(&mut at);
            at += 1;
            let value = match all[at - 1] {
                1 => {
                    at += 1;
                    (all[at - 1] != 0).to_string()
                }
                2 => {
                    at += 2;
                    (u64::from(all[at - 2]) | u64::from(all[at - 1]) << 32).cast_signed().to_string()
                }
                3 => text(&mut at),
                other => panic!("a value of type {other}"),
            };
            record.push((name, value));
        }
        records.push(record);
    }
    assert_eq!(at, all.len(), "nothing follows the last record");
    Some(records)
}

#[test]
fn the_application_asks_a_plugin_about_the_document_and_is_told() {
    let mut session = open(7);
    assert_eq!(ask(&session, field::FIELDS, &[]), Some(vec![]), "a document without fields");
    let put = |id, name, kind| {
        let said = [("id", Arg::Str(id)), ("name", Arg::Str(name)), ("type", Arg::Str(kind))];
        Request::default().run(field::INSERT_FIELD, &said)
    };
    send(
        &mut session,
        put("who", "Buyer", "text").typed(" and ").run(
            field::INSERT_FIELD,
            &[
                ("id", Arg::Str("sign")),
                ("name", Arg::Str("Signature")),
                ("type", Arg::Str("signature")),
                ("party", Arg::Str("4")),
            ],
        ),
    );
    let filled = [("id", Arg::Str("who")), ("value", Arg::Str("Ali"))];
    send(&mut session, Request::default().run(field::SET_FIELD, &filled));
    let record =
        |pairs: &[(&str, &str)]| pairs.iter().map(|(name, value)| pair(name, value)).collect::<Vec<_>>();
    let who = record(&[
        ("filled", "true"),
        ("floats", "false"),
        ("flows", "true"),
        ("id", "who"),
        ("kind", "paragraph"),
        ("name", "Buyer"),
        ("required", "false"),
        ("said-height", "1152"),
        ("type", "text"),
        ("value", "Ali"),
    ]);
    let sign = record(&[
        ("filled", "false"),
        ("floats", "false"),
        ("id", "sign"),
        ("kind", "paragraph"),
        ("name", "Signature"),
        ("party", "4"),
        ("required", "true"),
        ("said-height", "3840"),
        ("type", "signature"),
    ]);
    assert_eq!(ask(&session, field::FIELDS, &[]), Some(vec![who.clone(), sign.clone()]));
    assert_eq!(ask(&session, field::FIELDS, &[("waiting", Arg::Yes(true))]), Some(vec![sign.clone()]));
    let all = ask(&session, field::FIELDS, &[("waiting", Arg::Yes(false))]);
    assert_eq!(all, Some(vec![who, sign]), "waiting said as no");
    // A question whose arguments are cut off is not one.
    let cut = Request::default().bytes(field::FIELDS.as_bytes()).0;
    assert_eq!(words(&session.ask(&cut)), [0]);
    // Each field is told with where its box is drawn: the page, and the box in 1/64 point.
    let boxes: Vec<Vec<(String, String)>> = shown(&session, 0)
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Fill { rect, color }
                if [field::EMPTY, field::FILLED, field::WAITED_FOR].contains(color) =>
            {
                Some(record(&[
                    ("height", &rect.height.0.to_string()),
                    ("page", "0"),
                    ("width", &rect.width.0.to_string()),
                    ("x", &rect.x.0.to_string()),
                    ("y", &rect.y.0.to_string()),
                ]))
            }
            _ => None,
        })
        .collect();
    assert_eq!(boxes.len(), 2);
    let mut places = ask_all(&session, field::FIELDS, &[]).unwrap();
    for record in &mut places {
        record.retain(|(name, _)| PLACE.contains(&name.as_str()));
    }
    assert_eq!(places, boxes);
    // Asking changes nothing, and a question nobody answers has no answer.
    let before = session.snapshot();
    assert_eq!(ask(&session, "weather", &[]), None);
    assert_eq!(words(&session.ask(&[1, 2, 3])), [0], "a request that cannot be read");
    assert_eq!(words(&session.ask(&[])), [0]);
    assert_eq!(session.snapshot(), before);
}

#[test]
fn an_editor_opened_in_a_seat_refuses_at_once_what_the_seat_does_not_allow() {
    let snapshot = blank().unwrap().snapshot();
    let open_as = |seat: &str| {
        let may = ed_product_clm::seated(seat);
        let mut session = Session::open_as(&plugins(), may, 7, 1, 0, &snapshot).unwrap();
        assert!(session.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
        session
    };
    // A reader: typing is refused with the reason, nothing is written and nothing is sent.
    let mut reader = open_as("reader");
    let refused = send(&mut reader, Request::default().typed("mine"));
    assert!(
        matches!(refused.results.as_slice(), [Err(reason)] if reason.contains("Denied")),
        "{:?}",
        refused.results
    );
    assert_eq!(refused.flags & DOC_CHANGED, 0);
    assert_eq!(reader.snapshot(), snapshot);
    assert_eq!(reader.take_outbox(), [] as [u8; 0]);
    // The caret still moves, and a question is still answered.
    assert!(matches!(send(&mut reader, Request::default().press(DOC_START, false)).results[..], [Ok(_)]));
    assert_eq!(ask(&reader, field::FIELDS, &[]), Some(vec![]));
    // An editor, and one opened where no seat is named, write.
    for seat in ["editor", ""] {
        let mut writer = open_as(seat);
        assert_eq!(send(&mut writer, Request::default().typed("ours")).results, [Ok(2)], "{seat:?}");
        assert_ne!(writer.take_outbox(), [] as [u8; 0]);
    }
}

/// Fills: the colour and the box of each.
type Fills = Vec<(Color, [i32; 4])>;

/// The fills of an overlay: under the page's content, and over it. Each its colour and its box.
fn marks(session: &Session) -> (Fills, Fills) {
    let overlay = session.overlay(0);
    let behind_len = words(&overlay)[0] as usize;
    let fills = |bytes: &[u8]| -> Fills {
        let fill = |item: &Item| match item {
            Item::Fill { rect, color } => Some((*color, [rect.x.0, rect.y.0, rect.width.0, rect.height.0])),
            Item::Glyphs { .. } | Item::Image { .. } => None,
        };
        decode(bytes).unwrap().items.iter().filter_map(fill).collect()
    };
    (fills(&overlay[4..4 + behind_len]), fills(&overlay[8 + behind_len..]))
}

/// A document that is only read shows no caret waiting to be written at; what is picked in it
/// still shows.
#[test]
fn a_document_that_is_only_read_shows_no_caret() {
    let mut session = open(7);
    send(&mut session, Request::default().typed("one two three"));
    send(&mut session, Request::default().press(LINE_START, false));
    let solid = |session: &Session| marks(session).1.iter().filter(|(color, _)| color.0 & 0xFF != 0).count();
    assert_eq!(solid(&session), 1, "the caret");
    session.show_caret(false);
    assert_eq!(solid(&session), 0);
    send(&mut session, Request::default().press(RIGHT, true).press(RIGHT, true));
    assert_eq!((session.picked_text().as_str(), marks(&session).0.len(), solid(&session)), ("on", 1, 0));
    session.show_caret(true);
    assert_eq!(solid(&session), 1);
}

#[test]
fn the_others_carets_and_what_they_picked_show_on_the_pages() {
    let mut ann = open(7);
    send(&mut ann, Request::default().typed("one two three").layout(4));
    // Ben has the same document, and his own caret at its start.
    let mut ben = open_on(8, &ann.snapshot());
    send(&mut ben, Request::default().press(DOC_START, false).layout(4));
    let (red, pale) = (Color(0xFF00_00FF), Color(0xFF00_0040));
    let alone = marks(&ben);
    assert_eq!((alone.0.len(), alone.1.len()), (0, 1), "his own caret only");
    assert_eq!(words(&ben.others(0)), [0]);
    // Ann's caret, after "one two three", shows in Ben's pages where it stands in hers: with the
    // page, in her colour, not among what blinks.
    let hers = send(&mut ann, Request::default().press(DOC_END, false)).caret.1;
    assert!(ben.show_other(70, &ann.selection(), red.0));
    let (behind, front) = marks(&ben);
    assert_eq!(behind, [(red, hers)]);
    assert_eq!(front, alone.1, "his own is as it was");
    let told = words(&ben.others(0));
    assert_eq!(told[..3], [1, 70, 0]);
    assert_eq!(told[3..].iter().map(|side| side.cast_signed()).collect::<Vec<_>>(), hers);
    assert_eq!(words(&ben.others(1)), [0], "not on a page that is not there");
    // She picks the last word: it is laid over in her colour, pale, as wide as her own shows it.
    let moved = send(&mut ann, Request::default().press(3 - 1, true)).caret.1;
    assert_ne!(moved, hers, "her caret is now before the word");
    let her_own = marks(&ann).0;
    assert_eq!(her_own.len(), 1);
    assert!(ben.show_other(70, &ann.selection(), red.0));
    let behind = marks(&ben).0;
    assert_eq!(behind.len(), 2);
    assert_eq!((behind[0].0, behind[0].1), (pale, her_own[0].1));
    // Her caret is at the end she moves, not the one she started from; and so it is told.
    assert_eq!(behind[1], (red, moved));
    let told = words(&ben.others(0));
    assert_eq!(told[3..].iter().map(|side| side.cast_signed()).collect::<Vec<_>>(), moved);
    // Shown again she is shown once; a second one beside her; one taken away is gone.
    assert!(ben.show_other(70, &ann.selection(), red.0));
    assert!(ben.show_other(71, &ben.selection(), 0x0000_FFFF));
    assert_eq!(marks(&ben).0.len(), 3);
    assert_eq!(words(&ben.others(0))[0], 2);
    assert!(ben.show_other(70, &[], 0));
    assert_eq!(marks(&ben).0, [(Color(0x0000_FFFF), alone.1[0].1)]);
    assert!(ben.show_other(71, &[], 0));
    // What cannot be read shows nothing, and takes away what was shown.
    assert!(ben.show_other(70, &ann.selection(), red.0));
    let good = ann.selection();
    for junk in [&good[..39], &[good.clone(), vec![0; 4]].concat()[..], &[9; 40][..], &[0][..]] {
        assert!(!ben.show_other(70, junk, red.0), "{junk:?}");
        assert_eq!(marks(&ben).0, []);
    }
    // A place Ben's document does not have — she wrote on — is shown nowhere, and is no fault.
    send(&mut ann, Request::default().press(DOC_END, false).typed(" four"));
    assert!(ben.show_other(70, &ann.selection(), red.0));
    assert_eq!((marks(&ben).0, words(&ben.others(0))), (vec![], vec![0]));
    // With no caret there is nothing to tell.
    assert_eq!(ann.selection().len(), 40);
}

#[test]
fn the_application_reads_the_blocks_by_their_names_and_where_they_stand() {
    let mut session = open(7);
    let name = |value| Request::default().run(paragraph::SET_REF, &[("value", Arg::Str(value))]);
    let made = send(
        &mut session,
        Request::default()
            .typed("Title")
            .run(heading::SET_HEADING, &[("level", Arg::Int(1))])
            .run(paragraph::SET_REF, &[("value", Arg::Str("head"))])
            .run(editing::SPLIT_BLOCK, &[])
            .typed("first words")
            .run(editing::SPLIT_BLOCK, &[])
            .typed("second words")
            .layout(4),
    );
    assert!(made.results.iter().all(Result::is_ok), "{:?}", made.results);
    send(&mut session, name("tail"));
    let record =
        |pairs: &[(&str, &str)]| pairs.iter().map(|(name, value)| pair(name, value)).collect::<Vec<_>>();
    // Each tells an id of its own besides: left out here, where the records are read whole.
    let plain = |told: Option<Vec<Vec<(String, String)>>>| {
        let mut told = told?;
        for record in &mut told {
            record.retain(|(name, _)| name != "id");
        }
        Some(told)
    };
    let all = plain(ask(&session, paragraph::BLOCKS, &[])).unwrap();
    let head = record(&[("kind", "heading"), ("ref", "head"), ("text", "Title")]);
    let middle = record(&[("kind", "paragraph"), ("text", "first words")]);
    let tail = record(&[("kind", "paragraph"), ("ref", "tail"), ("text", "second words")]);
    assert_eq!(all, [head, middle, tail.clone()]);
    // By name: that block alone; a name no block has, none.
    assert_eq!(plain(ask(&session, paragraph::BLOCKS, &[("ref", Arg::Str("tail"))])), Some(vec![tail]));
    assert_eq!(ask(&session, paragraph::BLOCKS, &[("ref", Arg::Str("nobody"))]), Some(vec![]));
    // Each is told with where it starts: the box of a caret before its first letter.
    let places: Vec<Vec<(String, String)>> = ask_all(&session, paragraph::BLOCKS, &[])
        .unwrap()
        .into_iter()
        .map(|mut record| {
            record.retain(|(name, _)| PLACE.contains(&name.as_str()));
            record
        })
        .collect();
    let mut carets = Vec::new();
    for block in 0..3 {
        // The start of each block: from the start of the document, down a block at a time.
        let mut request = Request::default().press(DOC_START, false);
        for _ in 0..block {
            request = request.press(7, false);
        }
        let caret = send(&mut session, request.press(LINE_START, false)).caret;
        carets.push(record(&[
            ("height", &caret.1[3].to_string()),
            ("page", &caret.0.to_string()),
            ("width", "0"),
            ("x", &caret.1[0].to_string()),
            ("y", &caret.1[1].to_string()),
        ]));
    }
    assert_eq!(places, carets);
}

/// A request to lay colours over stretches of text: the group, then each stretch's block, ends and
/// colour.
fn mark_request(group: &str, stretches: &[(&str, u32, u32, u32)]) -> Vec<u8> {
    let mut request = Request::default().bytes(group.as_bytes()).word(stretches.len() as u32);
    for (name, from, to, color) in stretches {
        request = request.bytes(name.as_bytes()).word(*from).word(*to).word(*color);
    }
    request.0
}

#[test]
fn the_application_lays_colours_over_text_that_are_no_part_of_the_document() {
    let mut session = open(7);
    send(
        &mut session,
        Request::default()
            .typed("one two three")
            .run(paragraph::SET_REF, &[("value", Arg::Str("a"))])
            .run(editing::SPLIT_BLOCK, &[])
            .typed("four")
            .layout(4),
    );
    let before = session.snapshot();
    let _ = session.take_outbox();
    let (yellow, green) = (0xFFE0_66FF, 0x69DB_7CFF);
    let laid = |session: &Session, color: u32| -> Fills {
        marks(session).0.into_iter().filter(|(found, _)| *found == Color(color)).collect()
    };
    // The word "two" of the block the application calls `a`: as wide as the user's own picking of it.
    assert_eq!(session.mark(&mark_request("notes", &[("a", 4, 7, yellow)])), 1);
    let two = laid(&session, yellow);
    assert_eq!(two.len(), 1);
    let picked = Request::default().press(DOC_START, false).press(3, false).press(3, true);
    send(&mut session, picked);
    assert_eq!(session.picked_text(), "two ");
    send(&mut session, Request::default().press(LEFT, true));
    assert_eq!(session.picked_text(), "two");
    let own: Fills = marks(&session).0.into_iter().filter(|(found, _)| *found != Color(yellow)).collect();
    assert_eq!((own.len(), own[0].1), (1, two[0].1));
    // It is no part of the document: nothing is written, nothing is sent.
    assert_eq!((session.snapshot(), session.take_outbox()), (before, vec![]));
    // It stays on its text: a letter typed before the block's first moves it along; one typed at its
    // edge is not taken into it.
    send(&mut session, Request::default().press(DOC_START, false).typed("W"));
    let moved = laid(&session, yellow);
    assert!(moved[0].1[0] > two[0].1[0], "{moved:?} {two:?}");
    assert_eq!(moved[0].1[2], two[0].1[2], "as wide as it was");
    // Where the caret stands in it is told by where it is now, not where it was asked for: the
    // caret after the letter typed is outside it, five letters on it is inside.
    assert_eq!(session.marked_at("notes"), Vec::<u32>::new());
    let mut on = Request::default();
    for _ in 0..5 {
        on = on.press(RIGHT, false);
    }
    send(&mut session, on);
    assert_eq!((session.marked_at("notes"), session.marked_at("nobody's")), (vec![0], vec![]));
    send(&mut session, Request::default().press(DOC_START, false).press(3, false).typed("x"));
    assert_eq!(laid(&session, yellow)[0].1[2], two[0].1[2], "what is typed before it is not in it");
    // A group is shown in place of what it showed; another group beside it; no stretches, no group.
    let two_groups = [("a", 0, 3, green), ("a", 9, 99, green)];
    assert_eq!(session.mark(&mark_request("search", &two_groups)), 2);
    assert_eq!((laid(&session, green).len(), laid(&session, yellow).len()), (2, 1));
    assert_eq!(session.mark(&mark_request("notes", &[("a", 0, 1, green)])), 1);
    assert_eq!((laid(&session, green).len(), laid(&session, yellow).len()), (3, 0));
    assert_eq!(session.mark(&mark_request("search", &[])), 0);
    assert_eq!(laid(&session, green).len(), 1);
    // A block that is not there, and a stretch that holds nothing, are not shown; the rest is.
    let some = [("nobody", 0, 3, yellow), ("a", 5, 5, yellow), ("a", 7, 4, yellow), ("a", 2, 4, yellow)];
    assert_eq!(session.mark(&mark_request("notes", &some)), 1);
    assert_eq!((laid(&session, yellow).len(), laid(&session, green).len()), (1, 0));
    // The one shown is told as the fourth that was asked for.
    send(
        &mut session,
        Request::default()
            .press(DOC_START, false)
            .press(RIGHT, false)
            .press(RIGHT, false)
            .press(RIGHT, false),
    );
    assert_eq!(session.marked_at("notes"), vec![3]);
    // A request that cannot be read changes nothing.
    let good = mark_request("notes", &[("a", 0, 1, green)]);
    assert_eq!(session.mark(&good[..good.len() - 4]), 0);
    assert_eq!(session.mark(&[]), 0);
    assert_eq!(laid(&session, yellow).len(), 1);
    // When its text is erased it is seen no longer, and is no fault.
    send(&mut session, Request::default().press(DOC_START, false).press(DOC_END, true).typed("gone"));
    assert_eq!(laid(&session, yellow).len(), 0);
}

#[test]
fn the_cells_of_a_table_are_told_with_the_boxes_they_take() {
    let mut session = open(7);
    let made = Request::default()
        .typed("before")
        .run(table::INSERT_TABLE, &[("rows", Arg::Int(2)), ("cols", Arg::Int(2))])
        .layout(4);
    assert!(send(&mut session, made).results.iter().all(Result::is_ok));
    let number = |record: &[(String, String)], name: &str| -> i64 {
        record
            .iter()
            .find(|(key, _)| key == name)
            .unwrap_or_else(|| panic!("{name} in {record:?}"))
            .1
            .parse()
            .unwrap()
    };
    let cells = ask_all(&session, table::CELLS, &[]).unwrap();
    let places: Vec<(i64, i64, i64)> =
        cells.iter().map(|cell| (number(cell, "table"), number(cell, "row"), number(cell, "col"))).collect();
    assert_eq!(places, [(0, 0, 0), (0, 0, 1), (0, 1, 0), (0, 1, 1)]);
    assert!(cells.iter().all(|cell| cell.contains(&pair("kind", "table-cell")) && number(cell, "page") == 0));
    // Two columns of one width side by side, two rows one under the other, no width said.
    let (x, y, width, height) = (
        |at: usize| number(&cells[at], "x"),
        |at: usize| number(&cells[at], "y"),
        |at: usize| number(&cells[at], "width"),
        |at: usize| number(&cells[at], "height"),
    );
    assert_eq!((width(0), x(1)), (width(1), x(0) + width(0)));
    assert_eq!((y(0), x(2)), (y(1), x(0)));
    assert!(y(2) >= y(0) + height(0), "the second row is under the first");
    // A column told to be 100 points wide: its cells say so and take that much; the other the rest.
    let whole = width(0) + width(1);
    let narrow = Request::default().run(table::SET_COLUMN_WIDTH, &[("width", Arg::Int(100 * 64))]).layout(4);
    assert!(send(&mut session, narrow).results.iter().all(Result::is_ok));
    let cells = ask_all(&session, table::CELLS, &[]).unwrap();
    // Only the column told a width says one; no cell of the other does.
    let said: Vec<Option<i64>> = cells
        .iter()
        .map(|cell| cell.iter().find(|(key, _)| key == "width-said").map(|(_, width)| width.parse().unwrap()))
        .collect();
    assert_eq!(said.iter().filter(|said| **said == Some(100 * 64)).count(), 2, "{said:?}");
    assert_eq!(said.iter().filter(|said| said.is_none()).count(), 2, "{said:?}");
    let box_width = |at: usize| number(&cells[at], "width");
    let columns: Vec<i64> = (0..4).map(box_width).collect();
    assert!(columns.contains(&(100 * 64)), "{columns:?}");
    assert_eq!(columns[0] + columns[1], whole, "{columns:?}");
    assert_eq!((columns[0], columns[1]), (columns[2], columns[3]));
    // A cell with two blocks of text is one cell; a second table is counted after the first.
    let more = Request::default()
        .run(editing::SPLIT_BLOCK, &[])
        .press(DOC_END, false)
        .run(table::INSERT_TABLE, &[("rows", Arg::Int(1)), ("cols", Arg::Int(1))])
        .layout(4);
    assert!(send(&mut session, more).results.iter().all(Result::is_ok));
    let cells = ask_all(&session, table::CELLS, &[]).unwrap();
    let tables: Vec<i64> = cells.iter().map(|cell| number(cell, "table")).collect();
    assert_eq!(tables, [0, 0, 0, 0, 1]);
    // A document without tables has no cells.
    assert_eq!(ask(&open(8), table::CELLS, &[]), Some(vec![]));
}

/// The texts the runs of a page were set from: for a paragraph, its whole text.
fn words_on(session: &Session, page: u32) -> Vec<String> {
    let list = session.view().pages().show(page as usize).unwrap();
    list.texts.iter().map(|run| run.text.to_string()).collect()
}

#[test]
fn the_head_of_the_pages_is_written_in_where_it_stands() {
    let mut session = open(7);
    let mut made = Request::default().run(document::ADD_PAGE_HEAD, &[("text", Arg::Str("Head"))]);
    for _ in 0..70 {
        made = made.typed("a line of the contract's own text").run(editing::SPLIT_BLOCK, &[]);
    }
    let laid = send(&mut session, made.layout(8));
    assert!(laid.results.iter().all(Result::is_ok) && laid.pages >= 2, "{:?}", laid.pages);
    let body = texts(&session);
    let at = |points: i32| Au::points(points).0;
    // A click on the head's words on the second page: the caret is there, on that page.
    let clicked = send(&mut session, Request::default().pick(1, at(80), at(42), 0));
    assert_eq!(session.picked_text(), "Head");
    assert_eq!(clicked.caret.0, 1, "on the page that was clicked");
    assert!(clicked.caret.1[1] < at(72), "above the text of the page: {:?}", clicked.caret);
    // What is typed there is the head's, on every page, and none of it the document's own text.
    let typed = send(&mut session, Request::default().press(RIGHT, false).typed("ing").layout(8));
    assert_eq!(typed.results.get(1), Some(&Ok(2)), "{:?}", typed.results);
    assert_eq!(typed.caret.0, 1, "the caret stays on the page being written on");
    for page in 0..2 {
        let mut seen = words_on(&session, page);
        seen.dedup();
        assert!(seen.contains(&"Heading".to_owned()), "page {page}: {seen:?}");
    }
    assert_eq!(texts(&session), body);
    // Also when the pages after the first are only made later: the caret is not sent back to the
    // first page while they are remade.
    let alone = send(&mut session, Request::default().typed("s"));
    assert_eq!(alone.caret.0, 1, "{:?}", alone.caret);
    send(&mut session, Request::default().word(4).layout(8));
    // A new line in the head makes it taller, and the page's text gives way.
    let first_line = |session: &mut Session| {
        send(session, Request::default().click(0, 80, 200, false).press(DOC_START, false)).caret.1[1]
    };
    let before = first_line(&mut session);
    // A click on the head of the second page, after a word was picked on the first: the caret is
    // on the page that was clicked.
    send(&mut session, Request::default().pick(0, at(80), at(200), 0));
    let there = send(&mut session, Request::default().click(1, 80, 42, false));
    assert_eq!(there.caret.0, 1, "{:?}", there.caret);
    let split =
        send(&mut session, Request::default().run(editing::SPLIT_BLOCK, &[]).typed("second").layout(8));
    assert!(split.results.iter().all(Result::is_ok));
    let mut seen = words_on(&session, 0);
    seen.dedup();
    assert!(seen.iter().any(|run| run.starts_with("second")), "{seen:?} {:?}", split.results);
    assert!(first_line(&mut session) > before, "the text starts lower under a taller head");
    assert_eq!(texts(&session), body);
    // Undone, the head is as it was; a click on the page's text is in the text.
    send(&mut session, Request::default().word(4).word(4).word(4).layout(8));
    assert!(words_on(&session, 1).contains(&"Head".to_owned()), "{:?}", &words_on(&session, 1)[..3]);
    let below = send(&mut session, Request::default().click(1, 80, 300, false));
    assert!(below.caret.1[1] > at(72));
    send(&mut session, Request::default().typed("x"));
    assert_ne!(texts(&session), body);
}

#[test]
fn a_version_read_against_an_earlier_one_shows_what_was_taken_out_struck_where_it_was() {
    let mut session = open(7);
    let split = |request: Request| request.run(editing::SPLIT_BLOCK, &[]);
    let bold = |request: Request| request.run(marks::TOGGLE_BOLD, &[]);
    let first = bold(bold(Request::default().typed("one ")).typed("two")).typed(" three");
    let second = bold(bold(split(first).typed("gone ")).typed("whole"));
    let second = second.run(heading::SET_HEADING, &[("level", Arg::Int(3))]);
    let third = split(second).run(heading::SET_HEADING, &[]).typed("last");
    assert!(send(&mut session, third.layout(4)).results.iter().all(Result::is_ok));
    assert_eq!(texts(&session), ["one two three", "gone whole", "last"]);
    let then = session.snapshot();
    // Since then, by someone else: a word taken out of the first block and one written at its
    // end; the second block taken out whole; the last made bold.
    let mut session = open_on(9, &then);
    let word = Request::default().press(DOC_START, false).press(3, false).press(3, true);
    let end = word.run(editing::DELETE_BACKWARD, &[]).press(5, false).typed(" four");
    let whole = end.press(DOWN, false).press(LINE_START, false).press(5, true);
    // Emptied, the title is made a paragraph by the erase key, and by the next joined to the first.
    let gone = whole.run(editing::DELETE_BACKWARD, &[]).run(editing::DELETE_BACKWARD, &[]);
    let gone = gone.run(editing::DELETE_BACKWARD, &[]);
    let last = gone.press(DOC_END, false).press(LINE_START, true).run(marks::TOGGLE_BOLD, &[]);
    assert!(send(&mut session, last.layout(4)).results.iter().all(Result::is_ok));
    assert_eq!(texts(&session), ["one three four", "last"]);
    let now = session.snapshot();
    // Read against the earlier version, what went is in the text again where it was, and the block
    // that went whole stands under the block it stood under.
    let mut against = Session::open_against(&plugins(), Arc::new(AllowAll), &now, &then).unwrap();
    assert!(against.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
    against.fall_back_to("crimson");
    send(&mut against, Request::default().layout(4));
    assert_eq!(texts(&against), ["one two three four", "gone whole", "last"]);
    // What went looks as it did, and a block that went is what it was: a title of its level.
    send(
        &mut against,
        (0..5).fold(Request::default().press(DOC_START, false), |request, _| request.press(RIGHT, false)),
    );
    assert_eq!(look(&against).props, [pair("bold", "true")]);
    send(&mut against, Request::default().press(DOC_START, false).press(DOWN, false));
    let title = look(&against);
    assert_eq!(
        (title.kind.as_str(), title.attrs.contains(&pair("level", "3"))),
        ("heading", true),
        "{title:?}"
    );
    // Each is told where it stands now: what went, where it is drawn struck.
    let differs = told(&against.differences()).unwrap();
    let about = |what: &str| -> Vec<(String, i64, i64)> {
        let is = |record: &&Vec<(String, String)>| record.contains(&pair("what", what));
        let said = |record: &Vec<(String, String)>, key: &str| {
            record.iter().find(|(found, _)| found == key).unwrap().1.clone()
        };
        let place = |record: &Vec<(String, String)>| {
            (said(record, "text"), said(record, "x").parse().unwrap(), said(record, "y").parse().unwrap())
        };
        differs.iter().filter(is).map(place).collect()
    };
    let (deleted, inserted, restyled) = (about("deleted"), about("inserted"), about("restyled"));
    // What was written says whose writing it is — the number its letters carry — and what went
    // says who took it out, whether letters went or their whole block.
    let actors = |what: &str| -> Vec<Option<String>> {
        let is = |record: &&Vec<(String, String)>| record.contains(&pair("what", what));
        let actor = |record: &Vec<(String, String)>| {
            record.iter().find(|(found, _)| found == "actor").map(|(_, actor)| actor.clone())
        };
        differs.iter().filter(is).map(actor).collect()
    };
    assert!(!actors("inserted").is_empty() && actors("inserted").iter().all(Option::is_some));
    assert_eq!(actors("inserted"), vec![Some("9".to_owned())]);
    assert_eq!(actors("deleted"), vec![Some("9".to_owned()); 4], "not who wrote it: who took it out");
    let words_of = |all: &[(String, i64, i64)]| all.iter().map(|(text, ..)| text.clone()).collect::<Vec<_>>();
    assert_eq!(words_of(&deleted), ["two", " ", "gone ", "whole"]);
    assert_eq!(
        (words_of(&inserted), words_of(&restyled)),
        (vec![" four".to_owned()], vec!["last".to_owned()])
    );
    assert!(deleted[0].1 < inserted[0].1 && deleted[0].2 == inserted[0].2, "{differs:?}");
    assert!(deleted[0].1 < deleted[1].1 && deleted[1].1 < inserted[0].1, "{differs:?}");
    assert!(deleted[0].2 < deleted[2].2 && deleted[2].2 < restyled[0].2, "{differs:?}");
    // On the page: a red line through each stretch that went, as wide as its words; green behind
    // what was written.
    let (red, green) = (0xE031_31FF, 0x2F9E_4455);
    let (behind, front) = marks(&against);
    let lines: Vec<[i32; 4]> =
        front.iter().filter(|(color, _)| *color == Color(red)).map(|found| found.1).collect();
    assert_eq!(lines.len(), 4, "{front:?}");
    let mut starts: Vec<i64> = lines.iter().map(|line| i64::from(line[0])).collect();
    starts.sort_unstable();
    let mut told_at: Vec<i64> = deleted.iter().map(|found| found.1).collect();
    told_at.sort_unstable();
    assert_eq!(starts, told_at);
    assert!(lines.iter().map(|line| line[2]).max() > Some(64 * 30), "{lines:?}");
    assert_eq!(behind.iter().filter(|(color, _)| *color == Color(green)).count(), 1);
    // The document that is written in is as it was, and one opened by itself tells nothing.
    assert_eq!(session.snapshot(), now);
    assert_eq!(told(&session.differences()), Some(vec![]));
    // Against itself nothing was taken out; what is no document is refused.
    let same = Session::open_against(&plugins(), Arc::new(AllowAll), &now, &now).unwrap();
    assert_eq!((texts(&same), told(&same.differences())), (texts(&session), Some(vec![])));
    assert!(Session::open_against(&plugins(), Arc::new(AllowAll), &now, &[1, 2, 3]).is_err());
    assert!(Session::open_against(&plugins(), Arc::new(AllowAll), &[1, 2, 3], &then).is_err());
}

#[test]
fn how_the_document_differs_from_an_earlier_version_is_shown_and_told_and_it_goes_back() {
    let mut session = open(7);
    send(&mut session, Request::default().typed("one two three").layout(4));
    let (then, seen_then) = (session.snapshot(), session.visible_hash());
    // Since then: a word written at the end, one taken out, one made bold, the block made a title.
    let changes = Request::default()
        .typed(" four")
        .press(DOC_START, false)
        .press(3, false)
        .press(3, true)
        .run(editing::DELETE_BACKWARD, &[])
        .press(DOC_START, false)
        .press(3, true)
        .run(marks::TOGGLE_BOLD, &[])
        .run(heading::SET_HEADING, &[("level", Arg::Int(2))])
        .layout(4);
    assert!(send(&mut session, changes).results.iter().all(Result::is_ok));
    assert_eq!(texts(&session), ["one three four"]);
    let before = (session.snapshot(), marks(&session).0.len());
    let differs = told(&session.compare(&then)).unwrap();
    let of = |what: &str| -> Vec<String> {
        let is = |record: &&Vec<(String, String)>| record.contains(&pair("what", what));
        let text =
            |record: &Vec<(String, String)>| record.iter().find(|(key, _)| key == "text").unwrap().1.clone();
        differs.iter().filter(is).map(text).collect()
    };
    assert_eq!(of("inserted"), [" four"]);
    assert_eq!(of("deleted"), ["two "]);
    assert_eq!(of("restyled"), ["one "]);
    assert_eq!(of("changed"), ["one three four"]);
    assert_eq!(of("moved"), Vec::<String>::new());
    // Each is told with where it stands, the deleted one where it was: between the words left.
    let x = |what: &str| -> i64 {
        let record = differs.iter().find(|record| record.contains(&pair("what", what))).unwrap();
        record.iter().find(|(key, _)| key == "x").unwrap().1.parse().unwrap()
    };
    assert!(x("restyled") < x("deleted") && x("deleted") < x("inserted"), "{differs:?}");
    // On the page: green behind what was written, yellow behind what was restyled, blue behind the
    // block that changed, a red stroke where something was taken out.
    let laid = |session: &Session, color: u32| -> Fills {
        marks(session).0.into_iter().filter(|(found, _)| *found == Color(color)).collect()
    };
    let (green, yellow, blue, red) = (0x2F9E_4455, 0xF59F_0055, 0x1C7E_D633, 0xE031_31FF);
    assert_eq!([green, yellow, blue, red].map(|color| laid(&session, color).len()), [1, 1, 1, 1]);
    let stroke = laid(&session, red)[0].1;
    assert_eq!(i64::from(stroke[0]), x("deleted"));
    assert_eq!(stroke[2], 128, "two points wide");
    // Showing it changed nothing of the document; shown no longer, the page is as it was.
    assert_eq!(session.snapshot(), before.0);
    assert_eq!(told(&session.compare(&[])), Some(vec![]));
    assert_eq!(marks(&session).0.len(), before.1);
    // Against itself there is nothing to tell; what is no document is refused and shows nothing.
    assert_eq!(told(&session.compare(&before.0)), Some(vec![]));
    assert_eq!(words(&session.compare(&[1, 2, 3])), [0]);
    assert_eq!(marks(&session).0.len(), before.1);
    // It goes back to the version: one change, sent to the others, undone by one step.
    let mut back = 12u32.to_le_bytes().to_vec();
    back.extend((then.len() as u32).to_le_bytes());
    back.extend_from_slice(&then);
    while !back.len().is_multiple_of(4) {
        back.push(0);
    }
    // What going back would do, told before it is done: what comes back, what goes; nothing done.
    assert_ne!(session.visible_hash(), seen_then);
    let ahead = told(&session.restore_preview(&then, "", "")).unwrap();
    let ahead_of =
        |what: &str| ahead.iter().filter(|record| record.contains(&pair("what", what))).collect::<Vec<_>>();
    assert!(
        matches!(ahead_of("inserted").as_slice(), [one] if one.contains(&pair("text", "two "))),
        "{ahead:?}"
    );
    assert!(
        matches!(ahead_of("deleted").as_slice(), [one] if one.contains(&pair("text", " four"))),
        "{ahead:?}"
    );
    assert_eq!(session.snapshot(), before.0);
    let _ = session.take_outbox();
    // A seat that may not write is told so: refused, not "already reads so".
    session.seat_as(ed_product_clm::seated("reader"));
    assert!(matches!(reply(&session.dispatch(&back)).results.as_slice(), [Err(_)]));
    session.seat_as(ed_product_clm::seated("owner"));
    let restored = reply(&session.dispatch(&back));
    assert_eq!(restored.results, [Ok(2)]);
    assert_eq!(texts(&session), ["one two three"]);
    assert_eq!(session.visible_hash(), seen_then);
    assert_eq!(told(&session.compare(&then)), Some(vec![]));
    assert_ne!(session.take_outbox(), [] as [u8; 0]);
    send(&mut session, Request::default().word(4));
    assert_eq!(texts(&session), ["one three four"]);
    let mut junk = 12u32.to_le_bytes().to_vec();
    junk.extend(4u32.to_le_bytes());
    junk.extend([9, 9, 9, 9]);
    assert!(matches!(reply(&session.dispatch(&junk)).results.as_slice(), [Err(_)]));
}

#[test]
fn one_clause_goes_back_to_an_earlier_version_and_the_rest_of_the_document_stays() {
    use ed_product_clm::clause;
    let mut session = open(7);
    let clause = |id: &str, title: &str, body: &str| {
        Request::default()
            .run(clause::INSERT_CLAUSE, &[("id", Arg::Str(id))])
            .typed(title)
            .press(DOWN, false)
            .typed(body)
    };
    send(&mut session, clause("pay", "Pay", "in ten days").press(DOC_END, false));
    send(&mut session, clause("end", "End", "at once").layout(4));
    let then = session.snapshot();
    let before = texts(&session);
    // Since then: the first clause written in and a block added to it, and the second taken out whole.
    let mut edits = Request::default().press(DOC_START, false).press(DOWN, false).press(LINE_END, false);
    edits = edits.typed(" or later").run(editing::SPLIT_BLOCK, &[]).typed("and more");
    edits = edits.run(clause::REMOVE_CLAUSE, &[("id", Arg::Str("end"))]).layout(4);
    assert!(send(&mut session, edits).results.iter().all(Result::is_ok));
    let now = texts(&session);
    assert_eq!(now, ["Pay", "in ten days or later", "and more"]);
    let within = |code: u32, snapshot: &[u8], value: &str| {
        let mut bytes = code.to_le_bytes().to_vec();
        for part in [snapshot, b"clause".as_slice(), value.as_bytes()] {
            bytes.extend((part.len() as u32).to_le_bytes());
            bytes.extend_from_slice(part);
            while !bytes.len().is_multiple_of(4) {
                bytes.push(0);
            }
        }
        bytes
    };
    // What it would bring back is told first: the clause alone, nothing done.
    let ahead = told(&session.restore_preview(&then, "clause", "end")).unwrap();
    let texts_of = |what: &str| -> Vec<String> {
        let is = |record: &&Vec<(String, String)>| record.contains(&pair("what", what));
        ahead
            .iter()
            .filter(is)
            .filter_map(|record| record.iter().find(|(key, _)| key == "text"))
            .map(|(_, text)| text.clone())
            .collect()
    };
    assert_eq!(texts_of("inserted").concat(), "Endat once", "{ahead:?}");
    assert_eq!(texts_of("deleted"), Vec::<String>::new(), "{ahead:?}");
    assert_eq!(texts(&session), now);
    // It comes back where it stood, as it read; the other clause keeps what was written since.
    assert_eq!(before, ["Pay", "in ten days", "End", "at once"]);
    let restored = reply(&session.dispatch(&within(22, &then, "end")));
    assert_eq!(restored.results, [Ok(2)]);
    let wanted = ["Pay", "in ten days or later", "and more", "End", "at once"];
    assert_eq!(texts(&session), wanted);
    // Going back the other clause too reads as then; one step back undoes one clause.
    assert_eq!(reply(&session.dispatch(&within(22, &then, "pay"))).results, [Ok(2)]);
    assert_eq!(texts(&session), before);
    assert_eq!(told(&session.compare(&then)), Some(vec![]));
    send(&mut session, Request::default().word(4));
    assert_eq!(texts(&session), wanted);
    // A clause that already reads so changes nothing.
    assert_eq!(reply(&session.dispatch(&within(22, &then, "end"))).results, [Ok(0)]);
}

#[test]
fn a_field_a_setting_and_a_row_that_differ_from_an_earlier_version_are_told_by_name() {
    let mut session = open(7);
    let made = [
        ("id", Arg::Str("who")),
        ("name", Arg::Str("Buyer")),
        ("type", Arg::Str("text")),
        ("party", Arg::Str("4")),
    ];
    let start = Request::default()
        .typed("Name ")
        .run(field::INSERT_FIELD, &made)
        .run(editing::SPLIT_BLOCK, &[])
        .run(table::INSERT_TABLE, &[("rows", Arg::Int(2)), ("cols", Arg::Int(2))])
        .layout(4);
    send(&mut session, start);
    let then = session.snapshot();
    // Since then: the field filled and handed to another party, a row added, the sheet narrower, a word bold.
    let filled = [("id", Arg::Str("who")), ("value", Arg::Str("Ali")), ("party", Arg::Str("5"))];
    let narrow = [(document::PAGE_WIDTH, Arg::Int(i64::from(Au::points(300).0)))];
    let changes = Request::default()
        .run(field::SET_FIELD, &filled)
        .run(table::ADD_ROW, &[])
        .run(document::SET_PAGE, &narrow)
        .press(DOC_START, false)
        .press(3, true)
        .run(marks::TOGGLE_BOLD, &[])
        .layout(4);
    assert!(send(&mut session, changes).results.iter().all(Result::is_ok));
    let differs = told(&session.compare(&then)).unwrap();
    let find = |what: &str| differs.iter().find(|record| record.contains(&pair("what", what))).cloned();
    let object = find("object").unwrap_or_else(|| panic!("{differs:?}"));
    for said in [("field", "who"), ("field-name", "Buyer"), ("keys", "field-party field-value")] {
        assert!(object.contains(&pair(said.0, said.1)), "{object:?}");
    }
    for said in [("field-party", "5"), ("was-field-party", "4"), ("field-value", "Ali")] {
        assert!(object.contains(&pair(said.0, said.1)), "{object:?}");
    }
    let settings = find("settings").unwrap_or_else(|| panic!("{differs:?}"));
    assert!(settings.contains(&pair("keys", "page-width")), "{settings:?}");
    let row = find("row").unwrap_or_else(|| panic!("{differs:?}"));
    assert!(row.contains(&pair("how", "inserted")), "{row:?}");
    assert!(find("restyled").is_some(), "{differs:?}");
    // Looks left out: what only changed its look is neither told nor marked; the field still is.
    let yellow =
        |session: &Session| marks(session).0.iter().filter(|(found, _)| *found == Color(0xF59F_0055)).count();
    assert_eq!(yellow(&session), 1);
    session.show_looks(false);
    let plain = told(&session.compare(&then)).unwrap();
    assert!(plain.iter().all(|record| !record.contains(&pair("what", "restyled"))), "{plain:?}");
    assert!(plain.iter().any(|record| record.contains(&pair("what", "object"))), "{plain:?}");
    assert_eq!(yellow(&session), 0);
    let against = Session::open_against(&plugins(), Arc::new(AllowAll), &session.snapshot(), &then).unwrap();
    let mut against = against;
    assert!(
        told(&against.differences()).unwrap().iter().any(|record| record.contains(&pair("what", "restyled")))
    );
    against.show_looks(false);
    assert!(
        told(&against.differences())
            .unwrap()
            .iter()
            .all(|record| !record.contains(&pair("what", "restyled")))
    );
}

#[test]
fn a_step_that_may_not_be_undone_now_waits_until_it_may() {
    let may = ed_product_clm::seated("owner");
    let mut session = Session::open_as(&plugins(), may, 7, 1, 0, &blank().unwrap().snapshot()).unwrap();
    send(&mut session, Request::default().typed("one").run(editing::SPLIT_BLOCK, &[]).typed("two"));
    let undo = |session: &mut Session| send(session, Request::default().word(4));
    let redo = |session: &mut Session| send(session, Request::default().word(5));
    undo(&mut session);
    assert_eq!(texts(&session), ["one", ""]);
    // Shown to be read only: neither key does anything, and neither loses its step.
    session.seat_as(ed_product_clm::seated("reader"));
    undo(&mut session);
    redo(&mut session);
    undo(&mut session);
    assert_eq!(texts(&session), ["one", ""]);
    session.seat_as(ed_product_clm::seated("owner"));
    redo(&mut session);
    assert_eq!(texts(&session), ["one", "two"], "what was undone before is done again");
    for _ in 0..3 {
        undo(&mut session);
    }
    assert_eq!(texts(&session), [""], "and every step is still there to take back");
}

#[test]
fn several_commands_are_made_one_step_to_take_back() {
    let mut session = open(7);
    let undo = |session: &mut Session| send(session, Request::default().word(4));
    send(&mut session, Request::default().typed("first"));
    // Three commands, each a step of its own, joined: one press takes all three back and no more.
    let mark = session.steps();
    send(&mut session, Request::default().run(editing::SPLIT_BLOCK, &[]));
    send(&mut session, Request::default().run(heading::SET_HEADING, &[("level", Arg::Int(2))]));
    send(&mut session, Request::default().typed("title"));
    assert_eq!(session.steps(), mark + 3);
    session.join_since(mark);
    assert_eq!(session.steps(), mark + 1);
    undo(&mut session);
    assert_eq!(texts(&session), ["first"]);
    // Done again together, and what is typed after joining is a step of its own.
    send(&mut session, Request::default().word(5));
    assert_eq!(texts(&session), ["first", "title"]);
    send(&mut session, Request::default().typed("!"));
    undo(&mut session);
    assert_eq!(texts(&session), ["first", "title"]);
    // A mark with one step or none after it joins nothing; one past the end neither.
    let now = session.steps();
    session.join_since(now);
    session.join_since(now.saturating_sub(1));
    session.join_since(now + 5);
    assert_eq!(session.steps(), now);
    undo(&mut session);
    undo(&mut session);
    assert_eq!(texts(&session), [""]);
}

#[test]
fn a_step_that_is_refused_waits_with_the_steps_before_it() {
    use ed_product_clm::comment;
    let may = ed_product_clm::seated("owner");
    let mut session = Session::open_as(&plugins(), may, 7, 1, 0, &blank().unwrap().snapshot()).unwrap();
    assert!(session.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
    session.fall_back_to("crimson");
    let undo = |session: &mut Session| send(session, Request::default().word(4));
    let notes = |session: &Session| ask_all(session, comment::COMMENTS, &[]).unwrap().len();
    // Words, then a note about them, then more words: three steps.
    send(&mut session, Request::default().typed("one").layout(2));
    let picked = Request::default().press(DOC_START, false).press(DOC_END, true);
    let remark = picked.run(comment::ADD_COMMENT, &[("text", Arg::Str("why")), ("who", Arg::Str("Ann"))]);
    assert!(send(&mut session, remark).results.iter().all(Result::is_ok));
    send(&mut session, Request::default().press(DOC_END, false).typed(" two"));
    assert_eq!((texts(&session), notes(&session)), (vec!["one two".to_owned()], 1));
    // In a seat that may write notes and no words, the words written last are not hers to take
    // back, and the note under them waits with them: a step is taken back in the state the steps
    // after it left, never from under one that still stands.
    session.seat_as(ed_product_clm::seated("commenter"));
    undo(&mut session);
    undo(&mut session);
    assert_eq!((texts(&session), notes(&session)), (vec!["one two".to_owned()], 1));
    // In her own seat again every step is there, last first.
    session.seat_as(ed_product_clm::seated("owner"));
    undo(&mut session);
    assert_eq!((texts(&session), notes(&session)), (vec!["one".to_owned()], 1));
    undo(&mut session);
    assert_eq!((texts(&session), notes(&session)), (vec!["one".to_owned()], 0));
    undo(&mut session);
    assert_eq!(texts(&session), [""]);
}

#[test]
fn a_step_that_no_longer_applies_does_not_stand_in_the_way_of_those_before_it() {
    let mut server = Sequencer::new(blank().unwrap(), Arc::new(AllowAll));
    let (mut ann, mut ben) = (open(7), open(8));
    send(&mut ann, Request::default().typed("one").run(editing::SPLIT_BLOCK, &[]).typed("two"));
    let all = commit(&mut server, &mut ann);
    deliver(&mut ann, &all);
    deliver(&mut ben, &all);
    // Ben takes her second block away, with what she typed in it.
    let mut back = Request::default().layout(2).press(DOC_END, false);
    for _ in 0..3 {
        back = back.press(LEFT, true);
    }
    send(&mut ben, back.run(editing::DELETE_BACKWARD, &[]).run(editing::DELETE_BACKWARD, &[]));
    assert_eq!(texts(&ben), ["one"]);
    let gone = commit(&mut server, &mut ben);
    deliver(&mut ann, &gone);
    assert_eq!(texts(&ann), ["one"]);
    let can_undo = |session: &Session| words(&session.look())[0] & 1 == 1;
    let mut presses = 0;
    while can_undo(&ann) && presses < 10 {
        send(&mut ann, Request::default().word(4));
        presses += 1;
    }
    // What she typed in the block that went is no step any more and takes no press of the key:
    // one for the block she made, one for her first word.
    assert_eq!(presses, 2);
    assert_eq!(texts(&ann), [""], "her first word is still hers to take back");
    assert!(!can_undo(&ann), "the steps that no longer apply are gone");
}

#[test]
fn a_caret_whose_block_is_taken_away_goes_to_the_text_nearest_it() {
    use ed_product_clm::clause;
    let mut server = Sequencer::new(blank().unwrap(), Arc::new(AllowAll));
    let (mut ann, mut ben) = (open(7), open(8));
    let made = [("id", Arg::Str("c1"))];
    send(&mut ann, Request::default().typed("before").run(editing::SPLIT_BLOCK, &[]));
    send(&mut ann, Request::default().run(clause::INSERT_CLAUSE, &made).typed("Pay"));
    let all = commit(&mut server, &mut ann);
    deliver(&mut ann, &all);
    deliver(&mut ben, &all);
    // Ben's caret is in the clause's title when Ann takes the clause away.
    send(&mut ben, Request::default().layout(2).press(DOC_END, false));
    let last = texts(&ben).len();
    send(&mut ann, Request::default().run(clause::REMOVE_CLAUSE, &[]));
    let rest = texts(&ann);
    assert!(rest.len() < last && !rest.contains(&"Pay".to_owned()), "{rest:?}");
    // Her own caret was in it too: what she types next is in the text that is left, and seen.
    send(&mut ann, Request::default().typed("A"));
    assert_eq!(texts(&ann).concat(), "beforeA");
    let gone = commit(&mut server, &mut ann);
    deliver(&mut ann, &gone);
    deliver(&mut ben, &gone);
    send(&mut ben, Request::default().typed("B"));
    let seen = texts(&ben).concat();
    assert!(
        seen.contains('B') && seen.contains("beforeA"),
        "his letter is in the text that is shown: {seen}"
    );
    // Taking the clause away and her letter are hers to take back, the clause with its title.
    send(&mut ann, Request::default().word(4));
    send(&mut ann, Request::default().word(4));
    assert!(texts(&ann).contains(&"Pay".to_owned()));
}

/// The names a session says it has folded.
fn folded(session: &Session) -> Vec<String> {
    let bytes = session.folded();
    let all = words(&bytes);
    let (mut at, mut names) = (1, Vec::new());
    for _ in 0..all[0] {
        let len = all[at] as usize;
        names.push(String::from_utf8(bytes[(at + 1) * 4..(at + 1) * 4 + len].to_vec()).unwrap());
        at += 1 + len.div_ceil(4);
    }
    assert_eq!(at, all.len(), "nothing follows the names");
    names
}

#[test]
fn a_clause_folded_whole_takes_no_room_title_and_all_and_the_caret_passes_over_it() {
    use ed_product_clm::clause;
    let whole = |name: &str, on: bool| Request::default().word(21).bytes(name.as_bytes()).word(u32::from(on));
    let fold = |name: &str, on: bool| Request::default().word(19).bytes(name.as_bytes()).word(u32::from(on));
    let mut ann = open(7);
    send(&mut ann, Request::default().typed("before").run(editing::SPLIT_BLOCK, &[]));
    let made = [("id", Arg::Str("c1"))];
    let clause = Request::default().run(clause::INSERT_CLAUSE, &made).typed("Pay").press(DOWN, false);
    send(&mut ann, clause.typed("now").run(editing::SPLIT_BLOCK, &[]).typed("x").layout(8));
    let all = glyphs(&shown(&ann, 0));
    let (html, snapshot) = (ann.html(), ann.snapshot());
    // Folded to its title, the body's four letters go; folded whole, the title's three and its number's two too.
    send(&mut ann, fold("c1", true).layout(8));
    assert_eq!(glyphs(&shown(&ann, 0)), all - 4);
    let done = send(&mut ann, whole("c1", true).layout(8));
    assert_eq!(done.flags & (FOLDS_CHANGED | DOC_CHANGED), FOLDS_CHANGED, "the same fold, now whole");
    assert_eq!(glyphs(&shown(&ann, 0)), all - 9);
    let wholly = words(&ann.folded_whole());
    assert_eq!((folded(&ann), wholly[0]), (vec!["c1".to_owned()], 1));
    assert_eq!((ann.html(), ann.snapshot()), (html.clone(), snapshot.clone()));
    // The caret goes from the block before it down past it, to the block after the clause.
    send(&mut ann, Request::default().press(DOC_START, false).press(DOWN, false));
    let at = look(&ann).attrs;
    assert!(!at.iter().any(|(name, _)| name == "clause-of"), "{at:?}");
    // Shown again, all of it is there.
    send(&mut ann, whole("c1", false).layout(8));
    assert_eq!(
        (glyphs(&shown(&ann, 0)), folded(&ann), words(&ann.folded_whole())),
        (all, Vec::<String>::new(), vec![0])
    );
}

#[test]
fn a_clause_folded_on_one_page_is_whole_for_everyone_else_and_stays_folded_while_they_write_in_it() {
    use ed_product_clm::clause;
    let fold = |name: &str, on: bool| Request::default().word(19).bytes(name.as_bytes()).word(u32::from(on));
    let mut server = Sequencer::new(blank().unwrap(), Arc::new(AllowAll));
    let (mut ann, mut ben) = (open(7), open(8));
    let made = [("id", Arg::Str("c1"))];
    send(&mut ann, Request::default().typed("before").run(editing::SPLIT_BLOCK, &[]));
    let clause = Request::default().run(clause::INSERT_CLAUSE, &made).typed("Pay").press(DOWN, false);
    send(&mut ann, clause.typed("now").layout(8));
    let all = commit(&mut server, &mut ann);
    deliver(&mut ann, &all);
    deliver(&mut ben, &all);
    send(&mut ben, Request::default().layout(8));
    let whole = glyphs(&shown(&ann, 0));
    let (html, text, snapshot) = (ann.html(), ann.text(), ann.snapshot());
    // Ann folds the clause: her page shows three letters fewer, the reply says the folds
    // changed and the document did not, and nothing is there to send.
    let done = send(&mut ann, fold("c1", true).layout(8));
    assert_eq!(
        (done.results, done.flags & (FOLDS_CHANGED | DOC_CHANGED)),
        (vec![Ok(0), Ok(0)], FOLDS_CHANGED)
    );
    assert_eq!(folded(&ann), ["c1"]);
    assert_eq!(glyphs(&shown(&ann, 0)), whole - 3);
    assert_eq!((ann.html(), ann.text(), ann.snapshot()), (html, text, snapshot));
    assert_eq!(ann.take_outbox(), [0_u8; 0]);
    let again = send(&mut ann, fold("c1", true).word(19).bytes(b"nobody").word(1));
    assert_eq!(again.flags & FOLDS_CHANGED, 0, "folded already, and a name nobody knows");
    // Ben sees the clause whole, and writes in its body: a letter, and a new block.
    assert_eq!((folded(&ben), glyphs(&shown(&ben, 0))), (Vec::new(), whole));
    let more = Request::default().press(DOC_END, false).typed("!").run(editing::SPLIT_BLOCK, &[]);
    send(&mut ben, more.typed("more").layout(8));
    let his = commit(&mut server, &mut ben);
    deliver(&mut ben, &his);
    // With Ann it is in the document and off her page: the clause stays folded.
    let told = deliver(&mut ann, &his);
    send(&mut ann, Request::default().layout(8));
    assert_eq!(told.flags & (FOLDS_CHANGED | DOC_CHANGED), DOC_CHANGED);
    assert_eq!(texts(&ann), ["before", "Pay", "now!", "more"]);
    assert_eq!((folded(&ann), glyphs(&shown(&ann, 0))), (vec!["c1".to_owned()], whole - 3));
    assert_eq!(glyphs(&shown(&ben, 0)), whole + 5);
    // Who only reads folds and unfolds as well: it is no change to the document.
    let mut reader =
        Session::open_as(&plugins(), ed_product_clm::seated("reader"), 9, 1, 0, &ann.snapshot()).unwrap();
    assert_eq!(send(&mut reader, fold("c1", true)).flags & FOLDS_CHANGED, FOLDS_CHANGED);
    assert_eq!(folded(&reader), ["c1"]);
    assert_eq!(send(&mut reader, fold("c1", false)).flags & FOLDS_CHANGED, FOLDS_CHANGED);
    // What Ann herself does to the body opens it: erasing forwards at the end of the title.
    let erased = Request::default().press(DOC_END, false).run(editing::DELETE_FORWARD, &[]).layout(8);
    let done = send(&mut ann, erased);
    assert_eq!(done.flags & (FOLDS_CHANGED | DOC_CHANGED), FOLDS_CHANGED | DOC_CHANGED);
    assert_eq!((texts(&ann), folded(&ann)), (vec!["before".into(), "Paynow!".into(), "more".into()], vec![]));
    assert_eq!(glyphs(&shown(&ann, 0)), whole + 5);
    // Folded again, the step she takes back changes the body: it is opened again.
    send(&mut ann, fold("c1", true));
    let back = send(&mut ann, Request::default().word(4).layout(8));
    assert_eq!(back.flags & (FOLDS_CHANGED | DOC_CHANGED), FOLDS_CHANGED | DOC_CHANGED);
    assert_eq!(
        (texts(&ann), folded(&ann)),
        (vec!["before".into(), "Pay".into(), "now!".into(), "more".into()], vec![])
    );
    // Folded again, and Ben takes the clause away: there is nothing left to be folded.
    let hers = commit(&mut server, &mut ann);
    deliver(&mut ann, &hers);
    deliver(&mut ben, &hers);
    send(&mut ann, fold("c1", true));
    send(&mut ben, Request::default().run(clause::REMOVE_CLAUSE, &made));
    let gone = commit(&mut server, &mut ben);
    let told = deliver(&mut ann, &gone);
    assert_eq!((told.flags & FOLDS_CHANGED, folded(&ann)), (FOLDS_CHANGED, vec![]));
}

#[test]
fn an_editor_that_keeps_plugins_quiet_makes_only_what_it_offers_and_shows_everything() {
    let mut session = open(7);
    // A table made while nothing is quiet: it stays, is shown and is written in afterwards.
    let made = Request::default().typed("top").run(editing::SPLIT_BLOCK, &[]);
    send(&mut session, made.run(table::INSERT_TABLE, &[("rows", Arg::Int(1)), ("cols", Arg::Int(2))]));
    let cells = texts(&session).len();
    session.keep_quiet("table heading list quote rule");
    let table = [("rows", Arg::Int(1)), ("cols", Arg::Int(1))];
    let refused = send(&mut session, Request::default().run(table::INSERT_TABLE, &table));
    assert!(matches!(refused.results.as_slice(), [Err(_)]), "{:?}", refused.results);
    let level = [("level", Arg::Int(1))];
    assert!(matches!(
        send(&mut session, Request::default().run(heading::SET_HEADING, &level)).results.as_slice(),
        [Err(_)]
    ));
    assert_eq!(texts(&session).len(), cells);
    // What is typed is what is written: no sign makes a title, a list, a quote or a line across.
    let typed = |session: &mut Session, signs: &str| {
        let mut request = Request::default().press(DOC_START, false);
        for letter in signs.chars() {
            let mut bytes = [0; 4];
            request = request.typed(letter.encode_utf8(&mut bytes));
        }
        send(session, request.run(editing::SPLIT_BLOCK, &[]));
    };
    for signs in ["# ", "- ", "> ", "1. "] {
        typed(&mut session, signs);
    }
    let now = texts(&session);
    assert_eq!(now[..4], ["1. ", "> ", "- ", "# "], "{now:?}");
    // Looks are still given: the plugin for them is not quiet.
    send(&mut session, Request::default().press(DOC_START, false).typed("*").typed("i").typed("*"));
    assert_eq!(texts(&session)[0], "i1. ");
    // What is in the table is still text to write in.
    send(&mut session, Request::default().press(DOC_END, false).typed("z"));
    assert!(texts(&session).concat().contains('z'));
    // Quiet no longer, everything is offered again.
    session.keep_quiet("");
    let again =
        send(&mut session, Request::default().press(DOC_START, false).run(heading::SET_HEADING, &level));
    assert!(matches!(again.results.as_slice(), [Ok(_), Ok(_)]), "{:?}", again.results);
}

#[test]
fn where_a_suggestion_would_join_two_blocks_a_stroke_stands() {
    use ed_product_clm::suggest;
    let may = ed_product_clm::seated("owner");
    let mut owner = Session::open_as(&plugins(), may, 7, 1, 0, &blank().unwrap().snapshot()).unwrap();
    assert!(owner.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
    owner.fall_back_to("crimson");
    send(&mut owner, Request::default().typed("one").run(editing::SPLIT_BLOCK, &[]).typed("two"));
    send(&mut owner, suggesting(true, "Ann").layout(2));
    let strokes = |session: &Session| -> Fills {
        let (behind, front) = marks(session);
        behind.into_iter().chain(front).filter(|(color, _)| color.0 == suggest::JOINS).collect()
    };
    assert_eq!(strokes(&owner), vec![]);
    // Backspace at the start of the second block: nothing is joined yet, the join is proposed.
    let mut back = Request::default().press(DOC_END, false);
    for _ in 0..3 {
        back = back.press(LEFT, false);
    }
    send(&mut owner, back.run(editing::DELETE_BACKWARD, &[]));
    assert_eq!(texts(&owner), ["one", "two"]);
    let told = ask_all(&owner, suggest::SUGGESTIONS, &[]).unwrap();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains(&("joins".to_owned(), "1".to_owned())), "{told:?}");
    assert_eq!(strokes(&owner).len(), 1, "{:?}", marks(&owner));
    // Rejected, the stroke is gone.
    send(&mut owner, Request::default().run(suggest::REJECT, &[]));
    assert_eq!(strokes(&owner), vec![]);
}

/// Turn suggesting on under a name, or off.
fn suggesting(on: bool, who: &str) -> Request {
    Request::default().word(14).word(u32::from(on)).bytes(who.as_bytes())
}

#[test]
#[allow(clippy::too_many_lines, reason = "one story, told in order")]
fn what_is_suggested_is_seen_told_and_accepted_or_rejected() {
    use ed_product_clm::suggest;
    let snapshot = blank().unwrap().snapshot();
    let open_as = |seat: &str, actor: u64, snapshot: &[u8]| {
        let may = ed_product_clm::seated(seat);
        let mut session = Session::open_as(&plugins(), may, actor, 1, 0, snapshot).unwrap();
        assert!(session.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
        session.fall_back_to("crimson");
        session
    };
    let mut owner = open_as("owner", 7, &snapshot);
    send(&mut owner, Request::default().typed("The price is high today"));
    assert_eq!(ask(&owner, suggest::SUGGESTIONS, &[]), Some(vec![]));
    // A suggester's plain writing is refused; once they suggest, it goes in as a suggestion.
    let mut ann = open_as("suggester", 9, &owner.snapshot());
    let refused = send(&mut ann, Request::default().press(DOC_END, false).typed("!"));
    assert!(matches!(refused.results.as_slice(), [_, Err(reason)] if reason.contains("Denied")));
    send(&mut ann, suggesting(true, "Ann"));
    // A command that changes nothing leaves a suggestion with nothing in it: none is told.
    let nothing =
        send(&mut ann, Request::default().press(DOC_START, false).run(editing::DELETE_BACKWARD, &[]));
    assert_eq!(nothing.results.last(), Some(&Ok(0)));
    assert_eq!(ask(&ann, suggest::SUGGESTIONS, &[]), Some(vec![]));
    let wrote = send(&mut ann, Request::default().press(DOC_END, false).typed(" and tomorrow"));
    assert_eq!(wrote.results.last(), Some(&Ok(2)), "{:?}", wrote.results);
    assert_eq!(texts(&ann), ["The price is high today and tomorrow"]);
    // What it would read as with the suggestion taken, and with it left: looked at, nothing answered.
    let looked_at = |snapshot: &[u8]| texts(&open_as("reader", 11, snapshot));
    let (taken, left) = (
        Session::answered(&plugins(), &ann.snapshot(), true).unwrap(),
        Session::answered(&plugins(), &ann.snapshot(), false).unwrap(),
    );
    assert_eq!(looked_at(&taken), ["The price is high today and tomorrow"]);
    assert_eq!(looked_at(&left), ["The price is high today"]);
    assert_eq!(ask(&open_as("reader", 11, &taken), suggest::SUGGESTIONS, &[]), Some(vec![]));
    assert_eq!(ask(&open_as("reader", 11, &left), suggest::SUGGESTIONS, &[]), Some(vec![]));
    assert_eq!(ask(&ann, suggest::SUGGESTIONS, &[]).map(|open| open.len()), Some(1), "still open");
    assert!(Session::answered(&plugins(), b"no document", true).is_err());
    // What a change sets right is set right in the look too: a note whose number a suggestion
    // takes out is gone with it once the suggestion is taken, and there while it is left.
    {
        use ed_product_clm::note;
        let mut owner = open_as("owner", 7, &snapshot);
        send(&mut owner, Request::default().typed("ab").run(note::INSERT_NOTE, &[]).typed("the note"));
        let notes = |snapshot: &[u8]| {
            ask(&open_as("reader", 11, snapshot), note::NOTES, &[]).map(|notes| notes.len())
        };
        assert_eq!(notes(&owner.snapshot()), Some(1));
        let mut ann = open_as("suggester", 9, &owner.snapshot());
        send(&mut ann, suggesting(true, "Ann"));
        let at_number = Request::default()
            .press(DOC_START, false)
            .press(RIGHT, false)
            .press(RIGHT, false)
            .press(RIGHT, false);
        let out = send(&mut ann, at_number.run(editing::DELETE_BACKWARD, &[]));
        assert!(matches!(out.results.last(), Some(Ok(changed)) if *changed > 0), "{:?}", out.results);
        let answered = |taken| Session::answered(&plugins(), &ann.snapshot(), taken).unwrap();
        assert_eq!((notes(&answered(true)), notes(&answered(false))), (Some(0), Some(1)));
        let said = |snapshot: &[u8]| texts(&open_as("reader", 11, snapshot)).concat().contains("the note");
        assert_eq!(
            (said(&answered(true)), said(&answered(false))),
            (false, true),
            "the note's words go with it"
        );
    }
    // What they take out stays, proposed: the word "high " by five steps back from its end.
    let mut back = Request::default().press(DOC_START, false);
    for _ in 0..18 {
        back = back.press(RIGHT, false);
    }
    send(&mut ann, back);
    let mut erase = Request::default();
    for _ in 0..5 {
        erase = erase.run(editing::DELETE_BACKWARD, &[]);
    }
    send(&mut ann, erase);
    assert_eq!(texts(&ann), ["The price is high today and tomorrow"], "nothing is gone yet");
    // Two suggestions, each told with its words, who made it and where it stands.
    send(&mut ann, Request::default().layout(2));
    let told = ask_all(&ann, suggest::SUGGESTIONS, &[]).unwrap();
    assert_eq!(told.len(), 2, "{told:?}");
    let said = |record: &[(String, String)], key: &str| {
        record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap_or_default()
    };
    assert_eq!(
        (said(&told[0], "inserted"), said(&told[0], "deleted")),
        (" and tomorrow".to_owned(), String::new())
    );
    assert_eq!((said(&told[1], "inserted"), said(&told[1], "deleted")), (String::new(), "high ".to_owned()));
    assert!(
        told.iter().all(|record| said(record, "who") == "Ann" && said(record, "page") == "0"),
        "{told:?}"
    );
    assert!(
        said(&told[0], "x").parse::<i32>().unwrap() > said(&told[1], "x").parse::<i32>().unwrap(),
        "{told:?}"
    );
    let (first, second) = (said(&told[0], "id"), said(&told[1], "id"));
    assert_ne!(first, second);
    let one = ask(&ann, suggest::SUGGESTIONS, &[("id", Arg::Str(&second))]).unwrap();
    assert_eq!(one.len(), 1);
    assert_eq!(said(&one[0], "deleted"), "high ");
    // On the page: the maker's colour behind what was written, fainter behind what would go. The
    // colour is the one the suggestion is told with, and another name has another.
    let own = suggest::tint("Ann") & !0xFF;
    assert_eq!(
        [suggest::tint("Ann"), suggest::tint("Bob"), suggest::tint("")],
        [0x1C7E_D6FF, 0xD633_6CFF, 0x7048_E8FF]
    );
    assert!(told.iter().all(|record| said(record, "color") == (own | 0xFF).to_string()), "{told:?}");
    let colours = |session: &Session| -> Vec<u32> {
        let mut seen: Vec<u32> = marks(session).0.iter().map(|(color, _)| color.0).collect();
        seen.sort_unstable();
        seen.dedup();
        seen
    };
    let mut both = [own | 0x55, own | 0x44];
    both.sort_unstable();
    assert_eq!(colours(&ann), both);
    // What would go has a line through it, a point thick, as wide as its words; what was written
    // has none.
    let (behind, front) = marks(&ann);
    let struck: Vec<_> = front.iter().filter(|(color, _)| color.0 == own | 0xFF).collect();
    let red = behind.iter().find(|(color, _)| color.0 == own | 0x44).unwrap().1;
    assert_eq!(struck.len(), 1, "{front:?}");
    assert_eq!(
        front.iter().filter(|(color, _)| color.0 >> 8 == own >> 8).count(),
        1,
        "no line through what was written"
    );
    let line = struck[0].1;
    assert_eq!((line[0], line[2], line[3]), (red[0], red[2], 64));
    assert!(line[1] > red[1] && line[1] < red[1] + red[3], "inside the words' box: {line:?} {red:?}");
    // The suggester may take their own suggestion back, and not accept one.
    let accept = |id: &str| Request::default().run(suggest::ACCEPT, &[("id", Arg::Str(id))]);
    let reject = |id: &str| Request::default().run(suggest::REJECT, &[("id", Arg::Str(id))]);
    let denied = send(&mut ann, accept(&first));
    assert!(
        matches!(denied.results.as_slice(), [Err(reason)] if reason.contains("Denied")),
        "{:?}",
        denied.results
    );
    // The owner, with the document as the suggester left it, accepts the one and rejects the other.
    let mut owner = open_as("owner", 8, &ann.snapshot());
    assert_eq!(ask(&owner, suggest::SUGGESTIONS, &[]).unwrap().len(), 2);
    send(&mut owner, Request::default().layout(2));
    let taken = send(&mut owner, accept(&second));
    assert_eq!(taken.results, [Ok(2)]);
    assert_eq!(texts(&owner), ["The price is today and tomorrow"]);
    let dropped = send(&mut owner, reject(&first));
    assert_eq!(dropped.results, [Ok(2)]);
    assert_eq!(texts(&owner), ["The price is today"]);
    assert_eq!(ask(&owner, suggest::SUGGESTIONS, &[]), Some(vec![]));
    assert_eq!(colours(&owner), [] as [u32; 0], "nothing is marked once nothing is open");
    // Answered again, a suggestion that is closed is left alone; a name that is none's is refused.
    assert_eq!(send(&mut owner, accept(&first)).results, [Ok(0)]);
    assert!(send(&mut owner, accept("9.999999")).results[0].is_err());
    assert!(send(&mut owner, accept("nonsense")).results[0].is_err());
    // Asked for all, answered ones are told too: how, by whom, and the commit that answered them.
    let mut server = Sequencer::new(Document::from_snapshot(&ann.snapshot()).unwrap(), Arc::new(AllowAll));
    let mut reader = open_as("reader", 12, &ann.snapshot());
    deliver(&mut reader, &commit(&mut server, &mut owner));
    let all = ask(&reader, suggest::SUGGESTIONS, &[("all", Arg::Yes(true))]).unwrap();
    let keys = ["answered", "by", "seq", "inserted", "deleted"];
    let answered: Vec<[String; 5]> = all.iter().map(|record| keys.map(|key| said(record, key))).collect();
    assert_eq!(
        answered,
        [["rejected", "8", "2", " and tomorrow", ""], ["accepted", "8", "1", "", "high "]]
            .map(|one| one.map(str::to_owned))
    );
    // Opened again, an answered suggestion is as it was before it was answered.
    let reopen = |id: &str| Request::default().run(suggest::REOPEN, &[("id", Arg::Str(id))]);
    assert_eq!(send(&mut owner, reopen(&first)).results, [Ok(2)]);
    assert_eq!(texts(&owner), ["The price is today and tomorrow"]);
    assert_eq!(ask(&owner, suggest::SUGGESTIONS, &[]).unwrap().len(), 1);
    assert_eq!(send(&mut owner, reopen(&first)).results, [Ok(0)], "open already");
    assert!(send(&mut owner, reopen("nonsense")).results[0].is_err());
    send(&mut owner, Request::default().word(4));
    assert_eq!(texts(&owner), ["The price is today"]);
    // One step back opens the rejected suggestion again, with its words.
    send(&mut owner, Request::default().word(4));
    assert_eq!(texts(&owner), ["The price is today and tomorrow"]);
    assert_eq!(ask(&owner, suggest::SUGGESTIONS, &[]).unwrap().len(), 1);
    // With no id, every open suggestion is answered at once.
    assert_eq!(send(&mut owner, Request::default().run(suggest::ACCEPT, &[])).results, [Ok(2)]);
    assert_eq!(ask(&owner, suggest::SUGGESTIONS, &[]), Some(vec![]));
    assert_eq!(texts(&owner), ["The price is today and tomorrow"]);
    assert_eq!(colours(&owner), [] as [u32; 0], "what was accepted is text like any other");
    // Suggesting turned off, an editor writes as before; while it is on, their writing is suggested too.
    let mut editor = open_as("editor", 11, &owner.snapshot());
    send(&mut editor, suggesting(true, ""));
    // What one suggestion wrote in two looks is told as one text.
    send(&mut editor, Request::default().press(DOC_END, false).typed("?"));
    send(&mut editor, Request::default().run(marks::TOGGLE_BOLD, &[]).typed("!"));
    let theirs = ask(&editor, suggest::SUGGESTIONS, &[]).unwrap();
    assert_eq!(
        (theirs.len(), said(&theirs[0], "inserted"), said(&theirs[0], "who")),
        (1, "?!".to_owned(), String::new())
    );
    send(&mut editor, suggesting(false, ""));
    send(&mut editor, Request::default().typed("."));
    let theirs = ask(&editor, suggest::SUGGESTIONS, &[]).unwrap();
    assert_eq!((theirs.len(), said(&theirs[0], "inserted")), (1, "?!".to_owned()), "the full stop is none");
    assert_eq!(texts(&editor), ["The price is today and tomorrow?!."]);
}

#[test]
#[allow(clippy::too_many_lines, reason = "one story, told in order")]
fn comments_are_written_about_text_answered_changed_and_taken_away() {
    use ed_product_clm::comment;
    let mut session = open(7);
    send(
        &mut session,
        Request::default().typed("The price is high").run(editing::SPLIT_BLOCK, &[]).typed("Second block"),
    );
    let said = |record: &[(String, String)], key: &str| {
        record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap_or_default()
    };
    let add = |text: &str, who: &str| {
        Request::default().run(comment::ADD_COMMENT, &[("text", Arg::Str(text)), ("who", Arg::Str(who))])
    };
    // With nothing picked there is nothing to write about; words are needed, and no signs that steer.
    assert_eq!(send(&mut session, add("why?", "Ann")).results, [Ok(0)]);
    send(&mut session, Request::default().press(DOC_START, false).press(RIGHT, false));
    assert_eq!(
        send(&mut session, add("why?", "Ann")).results,
        [Ok(0)],
        "a caret between two letters picks none"
    );
    let mut pick = Request::default().press(DOC_START, false);
    for step in 0..9 {
        pick = pick.press(RIGHT, step >= 4);
    }
    send(&mut session, pick);
    assert_eq!(session.picked_text(), "price");
    assert!(send(&mut session, add("  ", "Ann")).results[0].is_err());
    assert!(send(&mut session, add("x", "A\nnn")).results[0].is_err());
    assert!(send(&mut session, Request::default().run(comment::ADD_COMMENT, &[])).results[0].is_err());
    // A comment about the picked word: told with who wrote it, its words, what it is about and where.
    assert_eq!(send(&mut session, add("Too high?\nSay why.", "Ann")).results, [Ok(2)]);
    assert_eq!(texts(&session), ["The price is high", "Second block"], "the text is as it was");
    send(&mut session, Request::default().layout(2));
    let told = ask_all(&session, comment::COMMENTS, &[]).unwrap();
    assert_eq!(told.len(), 1);
    let first = said(&told[0], "id");
    assert_eq!(
        (said(&told[0], "who"), said(&told[0], "text"), said(&told[0], "about"), said(&told[0], "re")),
        ("Ann".to_owned(), "Too high?\nSay why.".to_owned(), "price".to_owned(), String::new())
    );
    assert_eq!(said(&told[0], "page"), "0");
    assert!(
        said(&told[0], "x").parse::<i32>().unwrap() > Au::points(72).0,
        "at the word, not at the line's start"
    );
    // The word it is about has the comment's colour behind it.
    let about =
        |session: &Session| marks(session).0.iter().filter(|(color, _)| *color == comment::ABOUT).count();
    assert_eq!(about(&session), 1);
    // An answer, and an answer to the answer: both answer the first, about the same word.
    let reply = |to: &str, text: &str, who: &str| {
        let args = [("id", Arg::Str(to)), ("text", Arg::Str(text)), ("who", Arg::Str(who))];
        Request::default().run(comment::REPLY_COMMENT, &args)
    };
    assert_eq!(send(&mut session, reply(&first, "Market rate.", "Ben")).results, [Ok(2)]);
    let told = ask(&session, comment::COMMENTS, &[]).unwrap();
    let second = said(&told[1], "id");
    assert_eq!(send(&mut session, reply(&second, "Fine.", "Ann")).results, [Ok(2)]);
    let told = ask(&session, comment::COMMENTS, &[]).unwrap();
    let thread: Vec<(String, String, String)> =
        told.iter().map(|record| (said(record, "who"), said(record, "text"), said(record, "re"))).collect();
    assert_eq!(
        thread,
        [
            ("Ann".to_owned(), "Too high?\nSay why.".to_owned(), String::new()),
            ("Ben".to_owned(), "Market rate.".to_owned(), first.clone()),
            ("Ann".to_owned(), "Fine.".to_owned(), first.clone())
        ]
    );
    assert!(told.iter().all(|record| said(record, "about") == "price"));
    assert_eq!(about(&session), 1, "answers lay no colour of their own");
    // A second comment, in the other block; asked for one, that one and its answers are told.
    send(&mut session, Request::default().press(DOC_END, false).press(LINE_START, true));
    assert_eq!(send(&mut session, add("Rename.", "")).results, [Ok(2)]);
    assert_eq!(ask(&session, comment::COMMENTS, &[]).unwrap().len(), 4);
    let one = ask(&session, comment::COMMENTS, &[("id", Arg::Str(&first))]).unwrap();
    assert_eq!(one.len(), 3);
    let other = ask(&session, comment::COMMENTS, &[]).unwrap();
    let other = other.iter().find(|record| said(record, "text") == "Rename.").unwrap().clone();
    assert_eq!((said(&other, "about"), said(&other, "who")), ("Second block".to_owned(), String::new()));
    // The comment stays on its words while the text before them changes.
    send(&mut session, Request::default().press(DOC_START, false).typed("Now: "));
    let told = ask(&session, comment::COMMENTS, &[("id", Arg::Str(&first))]).unwrap();
    assert_eq!(said(&told[0], "about"), "price");
    // Its words are changed; the same words again change nothing.
    let edit = |id: &str, text: &str| {
        Request::default().run(comment::EDIT_COMMENT, &[("id", Arg::Str(id)), ("text", Arg::Str(text))])
    };
    assert_eq!(send(&mut session, edit(&first, "Too high.")).results, [Ok(2)]);
    assert_eq!(send(&mut session, edit(&first, "Too high.")).results, [Ok(0)]);
    let told = ask(&session, comment::COMMENTS, &[("id", Arg::Str(&first))]).unwrap();
    assert_eq!((said(&told[0], "text"), said(&told[0], "who")), ("Too high.".to_owned(), "Ann".to_owned()));
    // A thread is settled, asked by any of its comments: it is still told, as settled, its words are
    // coloured no longer, and changing its words keeps it settled. Opened again, it is as before.
    let settle = |id: &str| Request::default().run(comment::SETTLE_COMMENT, &[("id", Arg::Str(id))]);
    let reopen = |id: &str| Request::default().run(comment::REOPEN_COMMENT, &[("id", Arg::Str(id))]);
    assert_eq!(send(&mut session, settle(&second)).results, [Ok(2)]);
    assert_eq!(send(&mut session, settle(&first)).results, [Ok(0)], "settled already");
    let told = ask(&session, comment::COMMENTS, &[("id", Arg::Str(&first))]).unwrap();
    assert_eq!(told.len(), 3);
    let settled: Vec<String> = told.iter().map(|record| said(record, "settled")).collect();
    assert_eq!(settled, ["true", "", ""]);
    assert_eq!((said(&told[1], "re"), said(&told[0], "who")), (first.clone(), "Ann".to_owned()));
    assert_eq!(about(&session), 1, "only the other thread is coloured");
    assert_eq!(send(&mut session, edit(&first, "Too high!")).results, [Ok(2)]);
    let told = ask(&session, comment::COMMENTS, &[("id", Arg::Str(&first))]).unwrap();
    assert_eq!(
        (said(&told[0], "text"), said(&told[0], "settled")),
        ("Too high!".to_owned(), "true".to_owned())
    );
    assert_eq!(send(&mut session, reopen(&first)).results, [Ok(2)]);
    assert_eq!(send(&mut session, reopen(&first)).results, [Ok(0)]);
    assert_eq!(about(&session), 2);
    assert_eq!(send(&mut session, edit(&first, "Too high.")).results, [Ok(2)]);
    // Taken away, a comment goes with its answers and its colour; the other stands. One step back
    // brings the thread back.
    let remove = |id: &str| Request::default().run(comment::REMOVE_COMMENT, &[("id", Arg::Str(id))]);
    assert_eq!(send(&mut session, remove(&first)).results, [Ok(2)]);
    let left = ask(&session, comment::COMMENTS, &[]).unwrap();
    assert_eq!((left.len(), said(&left[0], "text")), (1, "Rename.".to_owned()));
    assert_eq!(about(&session), 1);
    assert!(send(&mut session, remove(&first)).results[0].is_err(), "it is gone");
    assert!(send(&mut session, remove("nonsense")).results[0].is_err());
    assert!(send(&mut session, reply(&first, "late", "Ben")).results[0].is_err());
    send(&mut session, Request::default().word(4));
    assert_eq!(ask(&session, comment::COMMENTS, &[]).unwrap().len(), 4);
    assert_eq!(about(&session), 2);
    // A comment about words in two blocks lies over both.
    send(&mut session, Request::default().press(DOC_START, false).press(RIGHT, false).press(DOC_END, true));
    assert_eq!(send(&mut session, add("All of it.", "Ann")).results, [Ok(2)]);
    assert_eq!(about(&session), 4, "one more box in each block");
    let all = ask(&session, comment::COMMENTS, &[]).unwrap();
    let all = all.iter().find(|record| said(record, "text") == "All of it.").unwrap().clone();
    assert_eq!(
        said(&all, "about"),
        "ow: The price is high\nSecond block",
        "told with the words of both, a line each"
    );
    send(&mut session, Request::default().word(4));
    // A document opened with comments in it shows them from the start; a reader writes none, one
    // who may only suggest does.
    let snapshot = session.snapshot();
    let open_as = |seat: &str, actor: u64| {
        let may = ed_product_clm::seated(seat);
        let mut session = Session::open_as(&plugins(), may, actor, 1, 0, &snapshot).unwrap();
        assert!(session.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
        session.fall_back_to("crimson");
        session
    };
    let mut reader = open_as("reader", 20);
    send(&mut reader, Request::default().layout(2));
    assert_eq!(about(&reader), 2);
    send(&mut reader, Request::default().press(DOC_START, false).press(RIGHT, true).press(RIGHT, true));
    assert!(
        matches!(send(&mut reader, add("mine", "R")).results.as_slice(), [Err(reason)] if reason.contains("Denied"))
    );
    // One seated to comment writes comments, answers, changes and takes away their own — and no
    // letter of the text, nor another's comment.
    let mut commenter = open_as("commenter", 22);
    send(&mut commenter, Request::default().press(DOC_START, false).press(RIGHT, true).press(RIGHT, true));
    assert_eq!(send(&mut commenter, add("a reader's note", "C")).results, [Ok(2)]);
    let theirs = ask(&commenter, comment::COMMENTS, &[]).unwrap();
    let theirs = said(theirs.iter().find(|record| said(record, "who") == "C").unwrap(), "id");
    assert_eq!(send(&mut commenter, edit(&theirs, "changed")).results, [Ok(2)]);
    assert_eq!(send(&mut commenter, reply(&first, "I agree.", "C")).results, [Ok(2)]);
    let denied =
        |results: &[Result<u32, String>]| matches!(results, [Err(reason)] if reason.contains("Denied"));
    assert!(denied(&send(&mut commenter, edit(&first, "not mine")).results));
    assert!(denied(&send(&mut commenter, remove(&first)).results));
    assert!(denied(&send(&mut commenter, Request::default().typed("x")).results));
    // Nor with nothing picked: a letter put in is no comment.
    let plain = send(&mut commenter, Request::default().press(DOC_END, false).typed("x"));
    assert!(denied(&plain.results[1..]), "{:?}", plain.results);
    assert_eq!(send(&mut commenter, remove(&theirs)).results, [Ok(2)]);
    let mut suggester = open_as("suggester", 21);
    send(&mut suggester, Request::default().press(DOC_START, false).press(RIGHT, true).press(RIGHT, true));
    assert_eq!(send(&mut suggester, add("mine", "S")).results, [Ok(2)]);
    assert_eq!(ask(&suggester, comment::COMMENTS, &[]).unwrap().len(), 5);
}

#[test]
#[allow(clippy::too_many_lines, reason = "one story, told in order")]
fn an_anchor_carries_only_its_thread_and_never_moves_to_other_words() {
    use ed_product_clm::comment;
    let mut server = Sequencer::new(blank().unwrap(), Arc::new(AllowAll));
    let mut session = open(7);
    send(
        &mut session,
        Request::default()
            .typed("The price is high")
            .run(editing::SPLIT_BLOCK, &[])
            .typed("Second block with price"),
    );
    let said = |record: &[(String, String)], key: &str| {
        record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap_or_default()
    };
    let blocks: Vec<String> =
        ask(&session, "blocks", &[]).unwrap().iter().map(|block| said(block, "id")).collect();
    let anchor = |args: &[(&str, Arg<'_>)]| Request::default().run(comment::ADD_ANCHOR, args);
    let one = |session: &Session, thread: &str| {
        let told = ask(session, comment::ANCHORS, &[("thread", Arg::Str(thread))]).unwrap();
        assert!(told.len() <= 1, "{told:?}");
        let keys = ["detached", "quote", "seq", "block", "from", "to"];
        told.first().map(|record| keys.map(|key| said(record, key)))
    };
    let placed = |block: &str, from: u64, to: u64, quote: &str, seq: &str| {
        Some(["false", quote, seq, block, &from.to_string(), &to.to_string()].map(str::to_owned))
    };
    let detached = |quote: &str, seq: &str| Some(["true", quote, seq, "", "", ""].map(str::to_owned));
    // Placed by a block's name and its words: told with its thread, the words and the number it was
    // made at, and where it stands. It is no comment and lays no colour.
    let first = [
        ("thread", Arg::Str("t-1")),
        ("ref", Arg::Str(&blocks[0])),
        ("quote", Arg::Str("price")),
        ("seq", Arg::Int(3)),
    ];
    assert_eq!(send(&mut session, anchor(&first)).results, [Ok(2)]);
    assert_eq!(one(&session, "t-1"), placed(&blocks[0], 4, 9, "price", "3"));
    assert_eq!(ask(&session, comment::COMMENTS, &[]), Some(vec![]));
    send(&mut session, Request::default().layout(2));
    assert!(marks(&session).0.iter().all(|(color, _)| *color != comment::ABOUT));
    assert_eq!(send(&mut session, anchor(&first)).results, [Ok(0)], "a thread is placed once");
    assert!(send(&mut session, anchor(&first[1..])).results[0].is_err(), "a thread is needed");
    // Placed on picked words.
    send(&mut session, Request::default().press(DOC_END, false).press(LINE_START, false));
    let pick = (0..6).fold(Request::default(), |pick, _| pick.press(RIGHT, true));
    send(&mut session, pick);
    assert_eq!(send(&mut session, anchor(&[("thread", Arg::Str("t-2"))])).results, [Ok(2)]);
    assert_eq!(one(&session, "t-2"), placed(&blocks[1], 0, 6, "Second", ""));
    // It follows its words while the text before them changes and their block moves.
    send(&mut session, Request::default().press(DOC_START, false).typed("Now: "));
    send(&mut session, Request::default().run(paragraph::MOVE_BLOCK_DOWN, &[]));
    assert_eq!(texts(&session), ["Second block with price", "Now: The price is high"]);
    assert_eq!(one(&session, "t-1"), placed(&blocks[0], 9, 14, "price", "3"));
    // Its words taken out, it is detached and keeps them; one step back puts it on them again.
    let pick = |from: i64, to: i64| {
        let at = [("ref", Arg::Str(&blocks[0])), ("from", Arg::Int(from)), ("to", Arg::Int(to))];
        Request::default().run(paragraph::PICK_BLOCK, &at)
    };
    send(&mut session, pick(9, 14).run(editing::DELETE_BACKWARD, &[]));
    assert_eq!(texts(&session)[1], "Now: The  is high");
    assert_eq!(one(&session, "t-1"), detached("price", "3"));
    send(&mut session, Request::default().word(4));
    assert_eq!(one(&session, "t-1"), placed(&blocks[0], 9, 14, "price", "3"));
    // The same words written again in their place are other words: it stays detached.
    send(&mut session, pick(9, 14).run(editing::DELETE_BACKWARD, &[]).typed("price"));
    assert_eq!(texts(&session)[1], "Now: The price is high");
    assert_eq!(one(&session, "t-1"), detached("price", "3"));
    // Cut and brought in again, words are new letters: the anchor does not go with them.
    send(&mut session, Request::default().press(DOC_START, false).press(LINE_START, false));
    let cut = (0..6).fold(Request::default(), |pick, _| pick.press(RIGHT, true));
    send(&mut session, cut.run(editing::DELETE_BACKWARD, &[]).press(DOC_END, false).typed(" Second"));
    assert_eq!(one(&session, "t-2"), detached("Second", ""));
    // Once what was taken out is dropped for good, both stay detached, on no other words.
    let mut commits = commit(&mut server, &mut session);
    deliver(&mut session, &commits);
    commits = vec![server.purge(server.seq() + 1).unwrap()];
    deliver(&mut session, &commits);
    let moved = session.view().editor().view().ranges().filter(|(_, range)| range.detached).count();
    assert_eq!(moved, 2, "the purge moved both onto what is left");
    assert_eq!(
        (one(&session, "t-1"), one(&session, "t-2")),
        (detached("price", "3"), detached("Second", ""))
    );
    // A live anchor is placed on its block's words or nowhere; only bringing old notes over looks
    // for them elsewhere, and then only where one block alone holds them.
    let elsewhere = |thread: &str, quote: &str, migrate: bool, before: &str| {
        let args = [
            ("thread", Arg::Str(thread)),
            ("ref", Arg::Str("gone")),
            ("quote", Arg::Str(quote)),
            ("migrate", Arg::Yes(migrate)),
            ("before", Arg::Str(before)),
        ];
        Request::default().run(comment::ADD_ANCHOR, &args)
    };
    assert_eq!(send(&mut session, elsewhere("t-3", "block", false, "")).results, [Ok(0)]);
    assert_eq!(
        send(&mut session, elsewhere("t-3", "price", true, "")).results,
        [Ok(0)],
        "two blocks hold it"
    );
    assert_eq!(send(&mut session, elsewhere("t-3", "price", true, "with")).results, [Ok(2)]);
    assert_eq!(one(&session, "t-3"), placed(&blocks[1], 12, 17, "price", ""));
    // Its block taken out whole, it is detached; one step back, it is on its words again.
    send(&mut session, Request::default().run(paragraph::REMOVE_BLOCK, &[("ref", Arg::Str(&blocks[1]))]));
    assert_eq!(one(&session, "t-3"), detached("price", ""));
    send(&mut session, Request::default().word(4));
    assert_eq!(one(&session, "t-3"), placed(&blocks[1], 12, 17, "price", ""));
    // One seated to comment places anchors, and takes its own away as a comment.
    let may = ed_product_clm::seated("commenter");
    let mut commenter = Session::open_as(&plugins(), may, 22, 1, 0, &session.snapshot()).unwrap();
    let at = [
        ("thread", Arg::Str("t-4")),
        ("ref", Arg::Str(&blocks[1])),
        ("from", Arg::Int(0)),
        ("to", Arg::Int(3)),
    ];
    assert_eq!(send(&mut commenter, anchor(&at)).results, [Ok(2)]);
    let id = said(&ask(&commenter, comment::ANCHORS, &[("thread", Arg::Str("t-4"))]).unwrap()[0], "id");
    let answer = [("id", Arg::Str(&id)), ("text", Arg::Str("no")), ("who", Arg::Str("C"))];
    let answer = Request::default().run(comment::REPLY_COMMENT, &answer);
    assert_eq!(send(&mut commenter, answer).results, [Ok(0)], "an anchor is answered by no comment");
    let remove = Request::default().run(comment::REMOVE_COMMENT, &[("id", Arg::Str(&id))]);
    assert_eq!(send(&mut commenter, remove).results, [Ok(2)]);
    assert_eq!(one(&commenter, "t-4"), None);
    // A field is a character of its block: picked whole, an anchor on it goes with its block, and is
    // detached once the field is taken out.
    let made = [("id", Arg::Str("f-1")), ("name", Arg::Str("Party")), ("type", Arg::Str("text"))];
    send(&mut session, Request::default().press(DOC_START, false).run(field::INSERT_FIELD, &made));
    let pick = Request::default().run(field::PICK_FIELD, &[("id", Arg::Str("f-1"))]);
    send(&mut session, pick.run(comment::ADD_ANCHOR, &[("thread", Arg::Str("t-5"))]));
    let on = one(&session, "t-5").unwrap();
    assert_eq!([&*on[0], &*on[1], &*on[4], &*on[5]], ["false", "\u{FFFC}", "0", "1"]);
    send(&mut session, Request::default().run(paragraph::MOVE_BLOCK_DOWN, &[]));
    assert_eq!(one(&session, "t-5").unwrap()[0], "false");
    send(&mut session, Request::default().run(field::REMOVE_FIELD, &[("id", Arg::Str("f-1"))]));
    assert_eq!(one(&session, "t-5"), detached("\u{FFFC}", ""));
}

#[test]
fn prose_says_what_suggestions_did_and_where_comments_stand() {
    use ed_api::inline::{Change, Piece};
    use ed_product_clm::comment;
    let mut session = open(7);
    send(
        &mut session,
        Request::default().typed("The price is high").run(editing::SPLIT_BLOCK, &[]).typed("Second"),
    );
    // A comment about "price", then a suggestion that takes "high" out and writes "fair".
    let mut pick = Request::default().press(DOC_START, false);
    for step in 0..9 {
        pick = pick.press(RIGHT, step >= 4);
    }
    send(&mut session, pick);
    send(
        &mut session,
        Request::default()
            .run(comment::ADD_COMMENT, &[("text", Arg::Str("Which?")), ("who", Arg::Str("Ben"))]),
    );
    send(&mut session, suggesting(true, "Ann"));
    let mut erase = Request::default().press(DOC_START, false).press(LINE_END, false);
    for _ in 0..4 {
        erase = erase.run(editing::DELETE_BACKWARD, &[]);
    }
    send(&mut session, erase.typed("fair"));
    let registry = session.view().editor().registry();
    let prose = registry.prose(session.view().editor().view(), session.view().pages().geometry());
    let Piece::Text(first) = &prose.body[0] else { panic!() };
    let told: Vec<(&str, Option<(Change, &str)>)> = first
        .text
        .iter()
        .map(|stretch| (&*stretch.text, stretch.change.as_ref().map(|(change, who)| (*change, &**who))))
        .collect();
    assert_eq!(
        told,
        [
            ("The ", None),
            ("price", None),
            (" is ", None),
            ("fair", Some((Change::Written, "Ann"))),
            ("high", Some((Change::TakenOut, "Ann")))
        ]
    );
    // The note starts before "price" and ends after it.
    let marks: Vec<(usize, usize, bool)> =
        first.marks.iter().map(|mark| (mark.before, mark.note, mark.end)).collect();
    assert_eq!(marks, [(1, 0, false), (2, 0, true)]);
    assert_eq!(prose.notes.len(), 1);
    assert_eq!((&*prose.notes[0].who, &*prose.notes[0].text), ("Ben", "Which?"));
    let Piece::Text(second) = &prose.body[1] else { panic!() };
    assert!(second.marks.is_empty() && second.text.iter().all(|stretch| stretch.change.is_none()));
    // Once the suggestion is accepted its words are text like any other: no change is told.
    send(&mut session, suggesting(false, ""));
    send(&mut session, Request::default().run(ed_product_clm::suggest::ACCEPT, &[]));
    let registry = session.view().editor().registry();
    let prose = registry.prose(session.view().editor().view(), session.view().pages().geometry());
    let Piece::Text(first) = &prose.body[0] else { panic!() };
    let whole: String = first.text.iter().map(|stretch| &*stretch.text).collect();
    assert_eq!(whole, "The price is fair");
    assert!(first.text.iter().all(|stretch| stretch.change.is_none()), "{:?}", first.text);
}

#[test]
fn asked_about_one_page_only_what_stands_on_it_is_told_with_its_number_among_all() {
    let mut session = open(7);
    let own_page = Request::default().run(paragraph::SET_KEEP, &[(paragraph::PAGE_BREAK, Arg::Yes(true))]);
    let typed = Request::default()
        .typed("first")
        .run(editing::SPLIT_BLOCK, &[])
        .typed("second")
        .run(editing::SPLIT_BLOCK, &[])
        .typed("third");
    send(&mut session, typed);
    send(
        &mut session,
        own_page.run(table::INSERT_TABLE, &[("rows", Arg::Int(1)), ("cols", Arg::Int(2))]).layout(8),
    );
    let all = ask_all(&session, "blocks", &[]).unwrap();
    assert!(all.len() >= 5, "three blocks and two cells: {all:?}");
    assert!(all.iter().all(|record| !record.iter().any(|(name, _)| name == "index")), "{all:?}");
    let value = |record: &[(String, String)], name: &str| {
        record.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone())
    };
    for page in 0..2_i64 {
        let here = ask_all(&session, "blocks", &[("on-page", Arg::Int(page))]).unwrap();
        let wanted: Vec<_> = all
            .iter()
            .enumerate()
            .filter(|(_, record)| value(record, "page") == Some(page.to_string()))
            .collect();
        assert_eq!(here.len(), wanted.len(), "page {page}: {here:?}");
        assert!(!here.is_empty(), "page {page}");
        for (told, (index, whole)) in here.iter().zip(wanted) {
            assert_eq!(value(told, "index"), Some(index.to_string()), "{told:?}");
            assert_eq!(value(told, "text"), value(whole, "text"));
            assert_eq!(value(told, "y"), value(whole, "y"));
        }
    }
    assert_eq!(ask_all(&session, "cells", &[("on-page", Arg::Int(0))]).unwrap().len(), 0);
    assert_eq!(ask_all(&session, "cells", &[("on-page", Arg::Int(1))]).unwrap().len(), 2);
    assert_eq!(ask_all(&session, "blocks", &[("on-page", Arg::Int(40))]).unwrap().len(), 0, "no such page");
    assert_eq!(ask_all(&session, "blocks", &[("on-page", Arg::Int(-1))]).unwrap().len(), all.len());
}

#[test]
fn words_are_looked_for_and_a_place_found_is_picked_and_stays_on_its_words() {
    let mut session = open(7);
    send(
        &mut session,
        Request::default().typed("one party, two parties").run(editing::SPLIT_BLOCK, &[]).typed("the Party"),
    );
    let find = |session: &mut Session, words: &str, flags: u32| {
        session.find(&Request::default().bytes(words.as_bytes()).word(flags).word(0xFFD4_3B66).0)
    };
    assert_eq!(find(&mut session, "part", 0), 3);
    assert_eq!(find(&mut session, "party", 0), 2);
    assert_eq!(find(&mut session, "party", 1), 1, "capitals kept");
    assert_eq!(find(&mut session, "part", 2), 0, "whole words");
    assert_eq!(find(&mut session, "party", 0), 2);
    // A place is picked by its number; one that is not there picks nothing.
    let picked = send(&mut session, Request::default().word(16).word(1));
    assert_eq!(picked.results, [Ok(1)]);
    assert_eq!(session.picked_text(), "Party");
    assert_eq!(send(&mut session, Request::default().word(16).word(2)).results, [Ok(0)]);
    // Text written before a place leaves it on its words; typing over it takes it away.
    send(&mut session, Request::default().press(DOC_START, false).typed("And "));
    send(&mut session, Request::default().word(16).word(0));
    assert_eq!(session.picked_text(), "party");
    send(&mut session, Request::default().typed("side"));
    assert_eq!(texts(&session), ["And one side, two parties", "the Party"]);
    assert_eq!(
        send(&mut session, Request::default().word(16).word(0)).results,
        [Ok(0)],
        "its words are gone"
    );
    assert_eq!(find(&mut session, "", 0), 0);
    assert_eq!(session.find(&[1, 2, 3]), 0, "a request that cannot be read");
}

#[test]
fn a_line_is_drawn_under_stretches_of_text_and_no_colour_over_them() {
    let mut session = open(7);
    send(
        &mut session,
        Request::default()
            .typed("one agrement here")
            .run(editing::SPLIT_BLOCK, &[])
            .typed("second bindng")
            .layout(4),
    );
    let red = 0xE031_31FF_u32;
    let under = |session: &mut Session, stretches: &[(u32, u32, u32)]| {
        let mut request = Request::default().bytes(b"spelt").word(red).word(stretches.len() as u32);
        for (block, from, to) in stretches {
            request = request.word(*block).word(*from).word(*to);
        }
        session.underline(&request.0)
    };
    let own = |fills: &Fills| -> Vec<[i32; 4]> {
        fills.iter().filter(|(color, _)| color.0 >> 8 == red >> 8).map(|(_, rect)| *rect).collect()
    };
    // Two words, each in its block; a block that is not there and a stretch of nothing are left out.
    assert_eq!(under(&mut session, &[(0, 4, 12), (1, 7, 13), (9, 0, 3), (0, 5, 5)]), 2);
    let (behind, front) = marks(&session);
    assert!(own(&behind).is_empty(), "no colour is laid over the words: {behind:?}");
    let lines = own(&front);
    assert_eq!(lines.len(), 2, "{front:?}");
    assert!(lines.iter().all(|[_, _, wide, tall]| *tall <= 64 && *wide > 64 * 20), "{lines:?}");
    assert!(lines[1][1] > lines[0][1], "each under its own line of text");
    // Text written before a word leaves the line under the word; the group shown anew replaces it.
    send(&mut session, Request::default().press(DOC_START, false).typed("And "));
    let moved = own(&marks(&session).1);
    assert!(moved[0][0] > lines[0][0] && moved[0][2] == lines[0][2], "{moved:?} {lines:?}");
    assert_eq!(under(&mut session, &[]), 0);
    assert_eq!(own(&marks(&session).1).len(), 0);
    assert_eq!(session.underline(&[1, 2, 3]), 0, "a request that cannot be read");
}

/// The cases of the old editor's review suites that are about the document itself — what a
/// reviewer's change does to the words around it, to fields and to another reviewer's change, and
/// where a note stays — told for suggestions and comments as they are here.
#[test]
#[allow(clippy::too_many_lines, reason = "one story, told in order")]
fn the_old_editor_s_review_cases_hold_for_suggestions_and_comments() {
    use ed_product_clm::{comment, suggest};
    let open_as = |seat: &str, actor: u64, snapshot: &[u8]| {
        let may = ed_product_clm::seated(seat);
        let mut session = Session::open_as(&plugins(), may, actor, 1, 0, snapshot).unwrap();
        assert!(session.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
        session.fall_back_to("crimson");
        session
    };
    let said = |record: &[(String, String)], key: &str| {
        record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap_or_default()
    };
    let pick = |session: &mut Session, block: usize, from: usize, to: usize| {
        let ids = ask_all(session, paragraph::BLOCKS, &[]).unwrap();
        let id = said(&ids[block], "id");
        let (from, to) = (i64::try_from(from).unwrap(), i64::try_from(to).unwrap());
        let place = [("ref", Arg::Str(&id)), ("from", Arg::Int(from)), ("to", Arg::Int(to))];
        let done = send(session, Request::default().run(paragraph::PICK_BLOCK, &place));
        assert!(done.results[0].is_ok(), "{:?}", done.results);
    };
    // Where words stand in a block, in the units places are told in.
    let find = |session: &Session, block: usize, words: &str| {
        let text = texts(session)[block].clone();
        let at = text.find(words).unwrap_or_else(|| panic!("{words} in {text}"));
        let from = text[..at].encode_utf16().count();
        (from, from + words.encode_utf16().count())
    };
    let over = |session: &mut Session, block: usize, words: &str, with: &str| {
        let (from, to) = find(session, block, words);
        pick(session, block, from, to);
        let done = send(session, Request::default().typed(with));
        assert!(done.results.iter().all(Result::is_ok), "{:?}", done.results);
    };
    let open = |session: &Session| ask(session, suggest::SUGGESTIONS, &[]).unwrap();
    let answer = |session: &mut Session, id: &str, taken: bool| {
        let command = if taken { suggest::ACCEPT } else { suggest::REJECT };
        let done = send(session, Request::default().run(command, &[("id", Arg::Str(id))]));
        assert!(done.results.iter().all(Result::is_ok), "{:?}", done.results);
    };
    let of = |session: &Session, inserted: &str, deleted: &str| {
        let found = open(session)
            .into_iter()
            .find(|record| said(record, "inserted") == inserted && said(record, "deleted") == deleted);
        said(&found.unwrap_or_else(|| panic!("{inserted}/{deleted} among {:#?}", open(session))), "id")
    };

    // The contract: Arabic words, words with a bold one, words round a field, words with a space
    // that does not break.
    let mut owner = open_as("owner", 7, &blank().unwrap().snapshot());
    let bold = |request: Request| request.run(marks::TOGGLE_BOLD, &[]);
    let split = |request: Request| request.run(editing::SPLIT_BLOCK, &[]);
    let first = Request::default().typed("خلال المدة المتفق عليها");
    let second = bold(bold(split(first).typed("The fee is ")).typed("ten")).typed(" days after the month");
    let third = split(second).typed("Between  and the company");
    let fourth = split(third).typed("Between us\u{A0}and  the company");
    assert!(send(&mut owner, fourth).results.iter().all(Result::is_ok));
    pick(&mut owner, 2, 8, 8);
    let made = [("id", Arg::Str("v-1")), ("name", Arg::Str("Party")), ("type", Arg::Str("text"))];
    assert!(send(&mut owner, Request::default().run(field::INSERT_FIELD, &made)).results[0].is_ok());
    let contract = texts(&owner);
    assert_eq!(contract[2], "Between \u{FFFC} and the company");

    // One reviewer: other words in the Arabic clause, a word added after the bold one, words on
    // both sides of the field, one space of two taken out.
    let mut ann = open_as("suggester", 9, &owner.snapshot());
    send(&mut ann, suggesting(true, "Ann"));
    over(&mut ann, 0, "المدة المتفق عليها", "ثلاثين يومًا من التوقيع");
    let (_, after_ten) = find(&ann, 1, "ten ");
    pick(&mut ann, 1, after_ten, after_ten);
    send(&mut ann, Request::default().typed("working "));
    over(&mut ann, 2, "company", "firm");
    pick(&mut ann, 2, 8, 8);
    send(&mut ann, Request::default().typed("us"));
    let (spaces, _) = find(&ann, 3, "  the");
    pick(&mut ann, 3, spaces, spaces + 1);
    send(&mut ann, Request::default().run(editing::DELETE_BACKWARD, &[]));
    // Nothing is gone yet: what would go stands beside what was written in its place.
    assert_eq!(texts(&ann)[1], "The fee is ten working days after the month");
    assert_eq!(texts(&ann)[2], "Between us\u{FFFC} and the companyfirm");
    assert_eq!(texts(&ann)[3], contract[3]);
    // Another reviewer, on the same paragraph as the first.
    let mut bob = open_as("suggester", 10, &ann.snapshot());
    send(&mut bob, suggesting(true, "Bob"));
    over(&mut bob, 1, "month", "quarter");
    assert_eq!(open(&bob).len(), 6, "{:#?}", open(&bob));

    // The owner takes the second reviewer's change: the first reviewer's on that paragraph is
    // open still, and is taken after it. The bold word is bold, the word beside it is not.
    let mut owner = open_as("owner", 8, &bob.snapshot());
    let id = of(&owner, "quarter", "month");
    assert_eq!(
        said(&open(&owner).into_iter().find(|record| said(record, "id") == id).unwrap(), "who"),
        "Bob"
    );
    answer(&mut owner, &id, true);
    assert_eq!(texts(&owner)[1], "The fee is ten working days after the quarter");
    assert_eq!(open(&owner).len(), 5);
    let id = of(&owner, "working ", "");
    answer(&mut owner, &id, true);
    assert_eq!(texts(&owner)[1], "The fee is ten working days after the quarter");
    let looks_at = |session: &mut Session, block: usize, words: &str| {
        let (from, _) = find(session, block, words);
        pick(session, block, from + 1, from + 1);
        look(session).props
    };
    assert_eq!(looks_at(&mut owner, 1, "ten"), [pair("bold", "true")]);
    assert_eq!(looks_at(&mut owner, 1, "working"), []);
    // The Arabic clause reads as the reviewer wrote it, and no more.
    let id = of(&owner, "ثلاثين يومًا من التوقيع", "المدة المتفق عليها");
    answer(&mut owner, &id, true);
    assert_eq!(texts(&owner)[0], "خلال ثلاثين يومًا من التوقيع");
    // Round the field: what was written before it is left, what changed after it is taken; the
    // field is where it was, itself.
    let id = of(&owner, "us", "");
    answer(&mut owner, &id, false);
    let id = of(&owner, "firm", "company");
    answer(&mut owner, &id, true);
    assert_eq!(texts(&owner)[2], "Between \u{FFFC} and the firm");
    let fields = ask(&owner, field::FIELDS, &[]).unwrap();
    assert_eq!((fields.len(), said(&fields[0], "id")), (1, "v-1".to_owned()));
    // One space of the two goes; the space that does not break, which nobody touched, stays.
    let id = of(&owner, "", " ");
    answer(&mut owner, &id, true);
    assert_eq!(texts(&owner)[3], "Between us\u{A0}and the company");
    assert_eq!(open(&owner), Vec::<Vec<(String, String)>>::new());

    // Words written and taken out again leave no suggestion; words only added, and words only
    // taken out, are each one.
    let mut ann = open_as("suggester", 11, &owner.snapshot());
    send(&mut ann, suggesting(true, "Ann"));
    pick(&mut ann, 1, 3, 3);
    send(&mut ann, Request::default().typed("x").run(editing::DELETE_BACKWARD, &[]));
    assert_eq!(
        (open(&ann).len(), texts(&ann)[1].as_str()),
        (0, "The fee is ten working days after the quarter"),
        "{:#?}",
        open(&ann)
    );
    // A paragraph cut in two by a reviewer is one again when that is left, its bold word bold.
    let (cut, _) = find(&ann, 1, " is ten");
    pick(&mut ann, 1, cut, cut);
    send(&mut ann, Request::default().run(editing::SPLIT_BLOCK, &[]));
    assert_eq!(texts(&ann)[1..3], ["The fee", " is ten working days after the quarter"]);
    // Words with their field picked and taken out: there until it is answered.
    let end = texts(&ann)[3].encode_utf16().count();
    pick(&mut ann, 3, 0, end);
    send(&mut ann, Request::default().run(editing::DELETE_BACKWARD, &[]));
    assert_eq!(texts(&ann)[3], "Between \u{FFFC} and the firm");
    let mut owner = open_as("owner", 12, &ann.snapshot());
    let told = open(&owner);
    assert_eq!(told.len(), 2, "{told:#?}");
    let (cut, gone) = if said(&told[0], "deleted").is_empty() { (0, 1) } else { (1, 0) };
    assert_eq!(said(&told[gone], "deleted"), "Between \u{FFFC} and the firm");
    answer(&mut owner, &said(&told[cut], "id"), false);
    assert_eq!(texts(&owner)[1], "The fee is ten working days after the quarter");
    assert_eq!(looks_at(&mut owner, 1, "ten"), [pair("bold", "true")]);
    // Left, the words and their field are as they were; taken, both are gone.
    let before = owner.snapshot();
    answer(&mut owner, &said(&told[gone], "id"), false);
    assert_eq!(
        (texts(&owner)[2].as_str(), ask(&owner, field::FIELDS, &[]).unwrap().len()),
        ("Between \u{FFFC} and the firm", 1)
    );
    let mut taking = open_as("owner", 13, &before);
    answer(&mut taking, &said(&told[gone], "id"), true);
    assert_eq!((texts(&taking)[2].as_str(), ask(&taking, field::FIELDS, &[]).unwrap().len()), ("", 0));

    // Notes. One about the second of two like stretches of words stays on those very words when
    // words before them go — the first stretch among them — and when blocks are written above.
    let mut session = open_as("owner", 14, &blank().unwrap().snapshot());
    let words = Request::default().typed("Payment terms");
    let words = split(words).typed("the month, then the month");
    send(&mut session, split(words).typed("The fee is ten days"));
    let note = |session: &mut Session, text: &str| {
        let args = [("text", Arg::Str(text)), ("who", Arg::Str("Ann"))];
        assert_eq!(send(session, Request::default().run(comment::ADD_COMMENT, &args)).results, [Ok(2)]);
    };
    let about = |session: &Session| -> Vec<(String, String)> {
        let notes = ask(session, comment::COMMENTS, &[]).unwrap();
        notes.iter().map(|record| (said(record, "text"), said(record, "about"))).collect()
    };
    let pair_of = |text: &str, about: &str| (text.to_owned(), about.to_owned());
    pick(&mut session, 1, 16, 25);
    note(&mut session, "second");
    pick(&mut session, 1, 0, 16);
    send(&mut session, Request::default().run(editing::DELETE_BACKWARD, &[]));
    pick(&mut session, 0, 0, 0);
    send(&mut session, split(Request::default().typed("A new opening line")));
    assert_eq!(texts(&session)[2], "the month");
    assert_eq!(about(&session), [pair_of("second", "the month")]);
    // A note about words of two paragraphs is about both.
    let end = texts(&session)[1].encode_utf16().count();
    pick(&mut session, 1, 0, end);
    send(&mut session, Request::default().press(DOWN, true).press(LINE_END, true));
    note(&mut session, "both");
    let both = pair_of("both", "Payment terms\nthe month");
    assert_eq!(about(&session), [pair_of("second", "the month"), both.clone()]);
    // A note about words a reviewer would change: about what stands there while that is open,
    // about the new words once it is taken, about its own words again where it is left.
    let (from, to) = find(&session, 3, "ten days");
    pick(&mut session, 3, from, to);
    note(&mut session, "how long");
    let mut ann = open_as("suggester", 15, &session.snapshot());
    send(&mut ann, suggesting(true, "Ann"));
    over(&mut ann, 3, "ten", "five");
    assert_eq!(about(&ann)[2], pair_of("how long", "tenfive days"));
    let id = of(&ann, "five", "ten");
    let mut taken = open_as("owner", 16, &ann.snapshot());
    answer(&mut taken, &id, true);
    assert_eq!(about(&taken)[2], pair_of("how long", "five days"));
    let mut left = open_as("owner", 17, &ann.snapshot());
    answer(&mut left, &id, false);
    assert_eq!(about(&left)[2], pair_of("how long", "ten days"));
    // A note whose words are all taken out is told still, about nothing: the application says
    // what becomes of it. The others are about their words as before.
    let (from, to) = find(&left, 3, "ten days");
    pick(&mut left, 3, from, to);
    send(&mut left, Request::default().run(editing::DELETE_BACKWARD, &[]));
    assert_eq!(about(&left), [pair_of("second", "the month"), both, pair_of("how long", "")]);

    // A block another writer took out whole: its words say who took them out.
    let then = session.snapshot();
    let mut other = open_as("owner", 19, &then);
    let last = said(&ask_all(&other, paragraph::BLOCKS, &[]).unwrap()[3], "id");
    assert_eq!(
        send(&mut other, Request::default().run(paragraph::REMOVE_BLOCK, &[("ref", Arg::Str(&last))]))
            .results,
        [Ok(2)]
    );
    let against = Session::open_against(&plugins(), Arc::new(AllowAll), &other.snapshot(), &then).unwrap();
    let went = self::told(&against.differences()).unwrap();
    let went: Vec<_> = went.iter().filter(|record| said(record, "what") == "deleted").collect();
    assert!(!went.is_empty() && went.iter().all(|record| said(record, "actor") == "19"), "{went:?}");

    // A row of a table another writer took out: the words of its cells say who took them out.
    let mut session = open_as("owner", 20, &blank().unwrap().snapshot());
    let table = [("rows", Arg::Int(2)), ("cols", Arg::Int(1))];
    send(&mut session, Request::default().typed("Before").run(table::INSERT_TABLE, &table));
    send(&mut session, Request::default().typed("first row").press(DOWN, false).typed("second row"));
    let then = session.snapshot();
    let mut other = open_as("owner", 21, &then);
    pick(&mut other, 2, 0, 0);
    assert_eq!(send(&mut other, Request::default().run(table::DELETE_ROW, &[])).results, [Ok(2)]);
    let against = Session::open_against(&plugins(), Arc::new(AllowAll), &other.snapshot(), &then).unwrap();
    let went = self::told(&against.differences()).unwrap();
    let row: Vec<_> = went
        .iter()
        .map(|record| (said(record, "what"), said(record, "text"), said(record, "actor")))
        .collect();
    let told_row = ("row".to_owned(), String::new(), String::new());
    assert_eq!(row, [("deleted".to_owned(), "second row".to_owned(), "21".to_owned()), told_row]);
    // And they are shown: under the table they were taken out of, where a reader looks for them.
    assert_eq!(texts(&against), ["Before", "first row", "second row", ""]);

    // Notes kept elsewhere by their words are found again in the block they were about: by the
    // words around them, or by where they stood, where the words stand there more than once.
    let mut session = open_as("owner", 18, &blank().unwrap().snapshot());
    let words = split(Request::default().typed("Payment terms")).typed("x the fee 1 the fee 2 the fee 3");
    send(&mut session, split(words).typed("Between  and the company"));
    pick(&mut session, 2, 8, 8);
    send(&mut session, Request::default().run(field::INSERT_FIELD, &made));
    let ids: Vec<String> =
        ask_all(&session, paragraph::BLOCKS, &[]).unwrap().iter().map(|block| said(block, "id")).collect();
    let quote = |session: &mut Session, text: &str, block: &str, more: &[(&str, Arg<'_>)]| {
        let mut args = vec![("text", Arg::Str(text)), ("who", Arg::Str("Ann")), ("ref", Arg::Str(block))];
        args.extend(more.iter().copied());
        send(session, Request::default().run(comment::ADD_COMMENT, &args)).results
    };
    let fee = ("quote", Arg::Str("the fee"));
    assert_eq!(quote(&mut session, "last", &ids[1], &[fee, ("near", Arg::Int(22))]), [Ok(2)]);
    let around =
        [fee, ("before", Arg::Str("x the fee 1")), ("after", Arg::Str("2 the fee 3")), ("near", Arg::Int(0))];
    assert_eq!(quote(&mut session, "middle", &ids[1], &around), [Ok(2)]);
    assert_eq!(quote(&mut session, "first", &ids[1], &[fee]), [Ok(2)]);
    send(&mut session, Request::default().layout(2));
    let across = |session: &Session, text: &str| -> i64 {
        let notes = ask_all(session, comment::COMMENTS, &[]).unwrap();
        said(notes.iter().find(|note| said(note, "text") == text).unwrap(), "x").parse().unwrap()
    };
    assert!(across(&session, "first") < across(&session, "middle"), "{:?}", about(&session));
    assert!(across(&session, "middle") < across(&session, "last"));
    assert!(about(&session).iter().all(|(_, about)| about == "the fee"));
    // Words of several paragraphs, as they were kept with a line each; and words said by where
    // they stand.
    let lines = [("quote", Arg::Str("terms\nx the fee 1 the fee 2 the fee 3\nBetween"))];
    assert_eq!(quote(&mut session, "three", &ids[0], &lines), [Ok(2)]);
    assert_eq!(
        quote(&mut session, "placed", &ids[0], &[("from", Arg::Int(0)), ("to", Arg::Int(7))]),
        [Ok(2)]
    );
    let told = about(&session);
    assert!(told.contains(&pair_of("three", "terms\nx the fee 1 the fee 2 the fee 3\nBetween")), "{told:?}");
    assert!(told.contains(&pair_of("placed", "Payment")));
    // Words that are not in the block, words a field stands in the middle of, and lines that do
    // not follow each other make no note; a block nobody knows is refused.
    let notes = about(&session).len();
    assert_eq!(quote(&mut session, "gone", &ids[0], &[("quote", Arg::Str("words nobody wrote"))]), [Ok(0)]);
    assert_eq!(quote(&mut session, "apart", &ids[0], &[("quote", Arg::Str("terms\nBetween"))]), [Ok(0)]);
    let not_the_end = [("quote", Arg::Str("Payment\nx the fee 1 the fee 2 the fee 3\nBetween"))];
    assert_eq!(quote(&mut session, "inside", &ids[0], &not_the_end), [Ok(0)]);
    let other_words = [("quote", Arg::Str("terms\nother words\nBetween"))];
    assert_eq!(quote(&mut session, "others", &ids[0], &other_words), [Ok(0)]);
    assert_eq!(quote(&mut session, "none", &ids[0], &[("from", Arg::Int(3)), ("to", Arg::Int(3))]), [Ok(0)]);
    assert!(quote(&mut session, "lost", "nobody", &[("from", Arg::Int(0)), ("to", Arg::Int(2))])[0].is_err());
    assert_eq!(about(&session).len(), notes);
    // Words that left their block — or whose block is gone — are found where they are now, and
    // the note says the block and the places its words stand at.
    assert_eq!(quote(&mut session, "moved", &ids[0], &[("quote", Arg::Str("the company"))]), [Ok(2)]);
    assert_eq!(
        quote(&mut session, "unhoused", "a block that is gone", &[("quote", Arg::Str("Payment"))]),
        [Ok(2)]
    );
    let told = ask(&session, comment::COMMENTS, &[]).unwrap();
    let stands = |text: &str| {
        let note = told.iter().find(|note| said(note, "text") == text).unwrap();
        (said(note, "block"), said(note, "from"), said(note, "to-block"), said(note, "to"))
    };
    assert_eq!(stands("moved"), (ids[2].clone(), "14".to_owned(), ids[2].clone(), "25".to_owned()));
    assert_eq!(stands("unhoused"), (ids[0].clone(), "0".to_owned(), ids[0].clone(), "7".to_owned()));
    assert_eq!(stands("three"), (ids[0].clone(), "8".to_owned(), ids[2].clone(), "7".to_owned()));
    // Words the old editor kept as they read over a field are found over it: the note is about
    // the words and the field between them.
    assert_eq!(quote(&mut session, "over", &ids[2], &[("quote", Arg::Str("Between and"))]), [Ok(2)]);
    let told = ask(&session, comment::COMMENTS, &[]).unwrap();
    let note = told.iter().find(|note| said(note, "text") == "over").unwrap();
    assert_eq!(
        (said(note, "from"), said(note, "to"), said(note, "about")),
        ("0".to_owned(), "13".to_owned(), "Between \u{FFFC} and".to_owned())
    );
    // Lines that read over a field in their last block are found over it.
    let over_lines = [("quote", Arg::Str("fee 3\nBetween and the"))];
    assert_eq!(quote(&mut session, "lines over", &ids[1], &over_lines), [Ok(2)]);
    let told = ask(&session, comment::COMMENTS, &[]).unwrap();
    let note = told.iter().find(|note| said(note, "text") == "lines over").unwrap();
    assert_eq!(
        (said(note, "from"), said(note, "to-block"), said(note, "to")),
        ("26".to_owned(), ids[2].clone(), "17".to_owned())
    );
    // Lines that start at a block's end, or end at the start of the next, are found so.
    let from_end = [("quote", Arg::Str("\nx the fee 1"))];
    assert_eq!(quote(&mut session, "from the end", &ids[0], &from_end), [Ok(2)]);
    assert_eq!(quote(&mut session, "to the start", &ids[1], &[("quote", Arg::Str("fee 3\n"))]), [Ok(2)]);
    let told = ask(&session, comment::COMMENTS, &[]).unwrap();
    let ends = |text: &str| {
        let note = told.iter().find(|note| said(note, "text") == text).unwrap();
        (said(note, "block"), said(note, "from"), said(note, "to-block"), said(note, "to"))
    };
    let four = |block: &str, from: &str, to_block: &str, to: &str| {
        (block.to_owned(), from.to_owned(), to_block.to_owned(), to.to_owned())
    };
    assert_eq!(ends("from the end"), four(&ids[0], "13", &ids[1], "11"));
    assert_eq!(ends("to the start"), four(&ids[1], "26", &ids[2], "0"));
    // Words that are nothing but a field make no note; a quote that was kept cut short says
    // how long its words were, and the note is about as many.
    assert_eq!(quote(&mut session, "bare", &ids[0], &[("quote", Arg::Str("\u{FFFC}"))]), [Ok(0)]);
    let cut = [("quote", Arg::Str("x the fee")), ("length", Arg::Int(19))];
    assert_eq!(quote(&mut session, "long", &ids[1], &cut), [Ok(2)]);
    let told = ask(&session, comment::COMMENTS, &[]).unwrap();
    let note = told.iter().find(|note| said(note, "text") == "long").unwrap();
    assert_eq!((said(note, "from"), said(note, "to")), ("0".to_owned(), "19".to_owned()));
    // Lines of several blocks whose first block is gone are found from the block they start in;
    // words around that are only like those said still choose their stand.
    let lines = [("quote", Arg::Str("fee 3\nBetween"))];
    assert_eq!(quote(&mut session, "lines", "a block that is gone", &lines), [Ok(2)]);
    let nearly = [fee, ("before", Arg::Str("and then the fee 1")), ("after", Arg::Str("2 and so on"))];
    assert_eq!(quote(&mut session, "nearly", &ids[1], &nearly), [Ok(2)]);
    let told = ask(&session, comment::COMMENTS, &[]).unwrap();
    let from = |text: &str| said(told.iter().find(|note| said(note, "text") == text).unwrap(), "from");
    assert_eq!((from("lines"), from("nearly")), ("26".to_owned(), "12".to_owned()));
    // Of several blocks that hold the words, the one where the words said to stand around them
    // stand too is taken, not the first.
    let beside = [("quote", Arg::Str("the")), ("after", Arg::Str("company"))];
    assert_eq!(quote(&mut session, "beside", "a block that is gone", &beside), [Ok(2)]);
    let told = ask(&session, comment::COMMENTS, &[]).unwrap();
    let note = told.iter().find(|note| said(note, "text") == "beside").unwrap();
    assert_eq!((said(note, "block"), said(note, "from")), (ids[2].clone(), "14".to_owned()));
}

/// More of the old editor's review cases, for what a reviewer does to a field, to lines and to
/// the items of a list, and for a decision that is taken back.
#[test]
#[allow(clippy::too_many_lines, reason = "one story, told in order")]
fn a_reviewer_s_changes_to_fields_lines_and_items_are_answered_and_taken_back() {
    use ed_product_clm::{list, suggest};
    let open_as = |seat: &str, actor: u64, snapshot: &[u8]| {
        let may = ed_product_clm::seated(seat);
        let mut session = Session::open_as(&plugins(), may, actor, 1, 0, snapshot).unwrap();
        assert!(session.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
        session.fall_back_to("crimson");
        session
    };
    let said = |record: &[(String, String)], key: &str| {
        record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap_or_default()
    };
    let open = |session: &Session| ask(session, suggest::SUGGESTIONS, &[]).unwrap();
    let answer = |session: &mut Session, id: &str, taken: bool| {
        let command = if taken { suggest::ACCEPT } else { suggest::REJECT };
        let done = send(session, Request::default().run(command, &[("id", Arg::Str(id))]));
        assert!(done.results.iter().all(Result::is_ok), "{:?}", done.results);
    };
    let field_says = |session: &Session, key: &str| said(&ask(session, field::FIELDS, &[]).unwrap()[0], key);
    let mut owner = open_as("owner", 7, &blank().unwrap().snapshot());
    let made = [("id", Arg::Str("v-1")), ("name", Arg::Str("Party")), ("type", Arg::Str("text"))];
    let split = |request: Request| request.run(editing::SPLIT_BLOCK, &[]);
    let words = Request::default().typed("Between ").run(field::INSERT_FIELD, &made).typed(" and us");
    let words = split(words).typed("The fee is ten days after the month");
    let item = [("kind", Arg::Str(list::DECIMAL))];
    send(&mut owner, split(words).typed("First item of two").run(list::TOGGLE_LIST, &item));
    assert_eq!(
        texts(&owner),
        ["Between \u{FFFC} and us", "The fee is ten days after the month", "First item of two"]
    );

    // A field's name and what it holds, changed by a reviewer: each is a suggestion; left, the
    // field is as it was; taken, it is as the reviewer made it.
    let mut ann = open_as("suggester", 9, &owner.snapshot());
    send(&mut ann, suggesting(true, "Ann"));
    let named = [("id", Arg::Str("v-1")), ("name", Arg::Str("Buyer"))];
    assert_eq!(send(&mut ann, Request::default().run(field::SET_FIELD, &named)).results, [Ok(2)]);
    assert_eq!((open(&ann).len(), field_says(&ann, "name")), (1, "Buyer".to_owned()));
    let id = said(&open(&ann)[0], "id");
    let mut left = open_as("owner", 10, &ann.snapshot());
    answer(&mut left, &id, false);
    assert_eq!((open(&left).len(), field_says(&left, "name")), (0, "Party".to_owned()));
    let mut taken = open_as("owner", 11, &ann.snapshot());
    answer(&mut taken, &id, true);
    assert_eq!((open(&taken).len(), field_says(&taken, "name")), (0, "Buyer".to_owned()));
    assert_eq!(texts(&taken)[0], "Between \u{FFFC} and us", "the field is where it was");
    // A decision taken back: the suggestion is open again, and the field as the reviewer left it.
    send(&mut taken, Request::default().word(4));
    assert_eq!((open(&taken).len(), field_says(&taken, "name")), (1, "Buyer".to_owned()));
    answer(&mut taken, &id, false);
    assert_eq!(field_says(&taken, "name"), "Party");

    // Its kind and whose it is to fill, suggested in one change: left, both are as they were;
    // taken, both are as the reviewer said.
    let mut dana = open_as("suggester", 18, &owner.snapshot());
    send(&mut dana, suggesting(true, "Dana"));
    let turned = [("id", Arg::Str("v-1")), ("type", Arg::Str("date")), ("party", Arg::Str("2"))];
    assert_eq!(send(&mut dana, Request::default().run(field::SET_FIELD, &turned)).results, [Ok(2)]);
    let both = |session: &Session| (field_says(session, "type"), field_says(session, "party"));
    assert_eq!((open(&dana).len(), both(&dana)), (1, ("date".to_owned(), "2".to_owned())));
    let id = said(&open(&dana)[0], "id");
    let mut left = open_as("owner", 19, &dana.snapshot());
    answer(&mut left, &id, false);
    assert_eq!(both(&left), ("text".to_owned(), String::new()));
    let mut taken = open_as("owner", 20, &dana.snapshot());
    answer(&mut taken, &id, true);
    assert_eq!(both(&taken), ("date".to_owned(), "2".to_owned()));

    // Changes in two cells of a table's row are two suggestions, each answered by itself.
    let mut maker = open_as("owner", 21, &blank().unwrap().snapshot());
    let grid = [("rows", Arg::Int(1)), ("cols", Arg::Int(2))];
    send(&mut maker, Request::default().run(table::INSERT_TABLE, &grid));
    let cells = ask_all(&maker, paragraph::BLOCKS, &[]).unwrap();
    let (one, two) = (said(&cells[0], "id"), said(&cells[1], "id"));
    let into = |id: &str| Request::default().run(paragraph::PICK_BLOCK, &[("ref", Arg::Str(id))]);
    send(&mut maker, into(&one).typed("Term"));
    send(&mut maker, into(&two).typed("Meaning"));
    let mut eve = open_as("suggester", 22, &maker.snapshot());
    send(&mut eve, suggesting(true, "Eve"));
    let end = |id: &str, at: i64| {
        Request::default().run(
            paragraph::PICK_BLOCK,
            &[("ref", Arg::Str(id)), ("from", Arg::Int(at)), ("to", Arg::Int(at))],
        )
    };
    send(&mut eve, end(&one, 4).typed("s"));
    send(&mut eve, end(&two, 7).typed(" here"));
    let told = open(&eve);
    assert_eq!(told.len(), 2, "{told:#?}");
    let of = |words: &str| said(told.iter().find(|record| said(record, "inserted") == words).unwrap(), "id");
    let mut judge = open_as("owner", 23, &eve.snapshot());
    answer(&mut judge, &of("s"), false);
    answer(&mut judge, &of(" here"), true);
    assert_eq!(texts(&judge)[..2], ["Term", "Meaning here"]);
    assert_eq!(open(&judge).len(), 0);

    // A new line inside a paragraph, and a paragraph cut in two: taken, they stay; left, the
    // words are one line of one paragraph again.
    let mut bob = open_as("suggester", 12, &owner.snapshot());
    send(&mut bob, suggesting(true, "Bob"));
    let ids = ask_all(&bob, paragraph::BLOCKS, &[]).unwrap();
    let fee = said(&ids[1], "id");
    let at = |place: i64| [("ref", Arg::Str(&fee)), ("from", Arg::Int(place)), ("to", Arg::Int(place))];
    send(
        &mut bob,
        Request::default().run(paragraph::PICK_BLOCK, &at(19)).run(editing::INSERT_LINE_BREAK, &[]),
    );
    assert_eq!(texts(&bob)[1], "The fee is ten days\n after the month");
    let line = said(&open(&bob)[0], "id");
    let mut owner_two = open_as("owner", 13, &bob.snapshot());
    answer(&mut owner_two, &line, false);
    assert_eq!(texts(&owner_two)[1], "The fee is ten days after the month");
    let mut owner_three = open_as("owner", 14, &bob.snapshot());
    answer(&mut owner_three, &line, true);
    assert_eq!(texts(&owner_three)[1], "The fee is ten days\n after the month");

    // An item of a list cut in two by a reviewer: taken, there are two items of the list; left,
    // one, with its words whole.
    let mut cara = open_as("suggester", 15, &owner.snapshot());
    send(&mut cara, suggesting(true, "Cara"));
    let item_id = said(&ask_all(&cara, paragraph::BLOCKS, &[]).unwrap()[2], "id");
    let cut = [("ref", Arg::Str(&item_id)), ("from", Arg::Int(10)), ("to", Arg::Int(10))];
    send(&mut cara, Request::default().run(paragraph::PICK_BLOCK, &cut).run(editing::SPLIT_BLOCK, &[]));
    assert_eq!(texts(&cara)[2..], ["First item", " of two"]);
    let cutting = said(&open(&cara)[0], "id");
    // Whether each block of text is an item of a numbered list.
    let lists = |session: &mut Session| -> Vec<bool> {
        let blocks = ask_all(session, paragraph::BLOCKS, &[]).unwrap();
        let mut items = Vec::new();
        for block in &blocks {
            let id = said(block, "id");
            send(session, Request::default().run(paragraph::PICK_BLOCK, &[("ref", Arg::Str(&id))]));
            items.push(look(session).attrs.contains(&pair("list", list::DECIMAL)));
        }
        items
    };
    let mut took = open_as("owner", 16, &cara.snapshot());
    answer(&mut took, &cutting, true);
    assert_eq!(texts(&took)[2..], ["First item", " of two"]);
    assert_eq!(lists(&mut took), [false, false, true, true]);
    let mut kept = open_as("owner", 17, &cara.snapshot());
    answer(&mut kept, &cutting, false);
    assert_eq!(texts(&kept)[2..], ["First item of two"]);
}

/// Two documents that share no history — two versions the old editor stored, each read in by
/// itself — are read against each other by their words.
#[test]
#[allow(clippy::too_many_lines, reason = "one story, told in order")]
fn two_documents_that_share_no_history_are_read_against_each_other_by_their_words() {
    // Each is written by itself, and the block they were both opened with is taken out: no block
    // of the one is a block of the other.
    let written = |actor: u64, lines: &[&str]| {
        let mut session = open(actor);
        let first = ask_all(&session, paragraph::BLOCKS, &[]).unwrap()[0].clone();
        let id = first.iter().find(|(name, _)| name == "id").unwrap().1.clone();
        let mut request = Request::default();
        for line in lines {
            request = request.run(paragraph::ADD_BLOCK, &[("text", Arg::Str(line))]);
        }
        request = request.run(paragraph::REMOVE_BLOCK, &[("ref", Arg::Str(&id))]);
        assert!(send(&mut session, request).results.iter().all(Result::is_ok));
        assert_eq!(texts(&session), lines);
        session.snapshot()
    };
    let then = written(7, &["The fee is ten days", "Second stays", "Gone later", "Last stays"]);
    let now = written(
        9,
        &["The fee is five working days", "Second stays", "A new block", "Last stays", "Added at the end"],
    );
    let mut against = Session::open_against(&plugins(), Arc::new(AllowAll), &now, &then).unwrap();
    assert!(against.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
    against.fall_back_to("crimson");
    send(&mut against, Request::default().layout(4));
    // What the earlier one had stands before what this one has in its place; a block with other
    // words altogether is two blocks, the earlier one's first.
    assert_eq!(
        texts(&against),
        [
            "The fee is tenfive working days",
            "Second stays",
            "Gone later",
            "A new block",
            "Last stays",
            "Added at the end"
        ]
    );
    let told = told(&against.differences()).unwrap();
    let said: Vec<(String, String)> = told
        .iter()
        .map(|record| {
            let of = |key: &str| {
                record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap()
            };
            (of("what"), of("text"))
        })
        .collect();
    let pair = |what: &str, text: &str| (what.to_owned(), text.to_owned());
    assert_eq!(
        said,
        [
            pair("deleted", "ten"),
            pair("inserted", "five working"),
            pair("deleted", "Gone later"),
            pair("inserted", "A new block"),
            pair("inserted", "Added at the end"),
        ]
    );
    // What went is struck through in red, and what came is laid over in green.
    let (behind, front) = marks(&against);
    assert_eq!(front.iter().filter(|(color, _)| color.0 == 0xE031_31FF).count(), 2, "{front:?}");
    assert!(behind.iter().filter(|(color, _)| color.0 == 0x2F9E_4455).count() >= 3, "{behind:?}");
    // The same document against itself, read in twice, differs in nothing.
    let same = Session::open_against(&plugins(), Arc::new(AllowAll), &now, &now).unwrap();
    assert_eq!(self::told(&same.differences()).unwrap().len(), 0);

    // Blocks that read the same are told where they are another kind of block or look otherwise;
    // what went comes back as it was — a title a title, a bold word bold — and a block that stood
    // among the document's own blocks comes back among them, not inside the table before it.
    let dressed = |actor: u64, lines: &[&str], dress: &dyn Fn(&mut Session, &[String])| {
        // Another writer than the one that wrote the lines: its ids are its own.
        let mut session = open_on(actor + 100, &written(actor, lines));
        let ids: Vec<String> = ask_all(&session, paragraph::BLOCKS, &[])
            .unwrap()
            .iter()
            .map(|block| block.iter().find(|(name, _)| name == "id").unwrap().1.clone())
            .collect();
        dress(&mut session, &ids);
        session.snapshot()
    };
    let pick = |session: &mut Session, id: &str, from: i64, to: i64| {
        let place = [("ref", Arg::Str(id)), ("from", Arg::Int(from)), ("to", Arg::Int(to))];
        send(session, Request::default().run(paragraph::PICK_BLOCK, &place));
    };
    let lines = ["A title", "Words with a bold one", "Plain words", "In the table's place", "Gone after it"];
    let then = dressed(7, &lines, &|session, ids| {
        pick(session, &ids[0], 0, 0);
        send(session, Request::default().run(heading::SET_HEADING, &[("level", Arg::Int(2))]));
        pick(session, &ids[4], 5, 10);
        send(session, Request::default().run(marks::TOGGLE_BOLD, &[]));
        pick(session, &ids[4], 0, 0);
        send(session, Request::default().run(heading::SET_HEADING, &[("level", Arg::Int(3))]));
        send(session, Request::default().run(paragraph::SET_REF, &[("value", Arg::Str("named"))]));
    });
    let now = dressed(9, &lines[..4], &|session, ids| {
        pick(session, &ids[1], 13, 17);
        send(session, Request::default().run(marks::TOGGLE_BOLD, &[]));
        // What a block is called, and the room it keeps from the one before it, are of where it
        // stands: no change to the block.
        pick(session, &ids[2], 0, 0);
        let called =
            send(session, Request::default().run(paragraph::SET_REF, &[("value", Arg::Str("named"))]));
        let spaced =
            send(session, Request::default().run(paragraph::SET_SPACING, &[("space-before", Arg::Int(640))]));
        assert!(called.results[0].is_ok() && spaced.results[0].is_ok());
        pick(session, &ids[3], 0, 0);
        let made = send(
            session,
            Request::default().run(table::INSERT_TABLE, &[("rows", Arg::Int(1)), ("cols", Arg::Int(2))]),
        );
        assert!(made.results.iter().all(Result::is_ok), "{:?} {:?}", made.results, texts(session));
        let blocks = ask_all(session, paragraph::BLOCKS, &[]).unwrap();
        assert!(
            blocks.iter().any(|block| block.iter().any(|(name, value)| name == "text" && value.is_empty())),
            "{:?}",
            texts(session)
        );
        let of = |block: &Vec<(String, String)>, key: &str| {
            block.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap_or_default()
        };
        let cell =
            blocks.iter().find(|block| of(block, "text").is_empty()).map(|block| of(block, "id")).unwrap();
        pick(session, &cell, 0, 0);
        send(session, Request::default().typed("In a cell"));
        assert!(texts(session).contains(&"In a cell".to_owned()), "{:?}", texts(session));
    });
    let mut against = Session::open_against(&plugins(), Arc::new(AllowAll), &now, &then).unwrap();
    assert!(against.add_font("crimson", false, false, font("CrimsonText-Regular.ttf")));
    against.fall_back_to("crimson");
    send(&mut against, Request::default().layout(4));
    let all = texts(&against);
    let gone = all.iter().position(|text| text == "Gone after it").expect("the block that went is shown");
    // Where it stood: after the block it followed, before the table that came since.
    assert_eq!(all[gone - 1], "In the table's place", "{all:?}");
    assert_eq!(all[gone + 1], "In a cell", "{all:?}");
    let ids: Vec<Vec<(String, String)>> = ask_all(&against, paragraph::BLOCKS, &[]).unwrap();
    let id_of = |at: usize| ids[at].iter().find(|(name, _)| name == "id").unwrap().1.clone();
    // It comes back without its name: a block of the document shown is called so now.
    let named = ids.iter().filter(|block| block.contains(&pair("ref", "named")));
    assert_eq!(named.map(|block| block.contains(&pair("text", "Plain words"))).collect::<Vec<_>>(), [true]);
    // It is a title of its level again, its bold word bold, and it is no part of the table.
    pick(&mut against, &id_of(gone), 6, 6);
    let shown = look(&against);
    assert_eq!(
        (shown.kind.as_str(), shown.attrs.contains(&pair("level", "3"))),
        ("heading", true),
        "{shown:?}"
    );
    assert_eq!(shown.props, [pair("bold", "true")]);
    assert_eq!(ask_all(&against, table::CELLS, &[]).unwrap().len(), 2, "the table has its two cells still");
    let told = self::told(&against.differences()).unwrap();
    let what = |text: &str| -> Vec<String> {
        let of = |record: &Vec<(String, String)>, key: &str| {
            record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap_or_default()
        };
        told.iter().filter(|record| of(record, "text") == text).map(|record| of(record, "what")).collect()
    };
    assert_eq!(what("A title"), ["changed"], "a title then, a paragraph now");
    assert_eq!(what("Words with a bold one"), ["restyled"]);
    assert_eq!(what("Plain words"), Vec::<String>::new());
    assert_eq!(what("Gone after it"), ["deleted"]);

    // A block that went after a table's last words comes back after the table, not in its cell.
    let then = dressed(7, &["Before it", "In a cell", "Gone at the end"], &|_, _| {});
    let now = dressed(9, &["Before it"], &|session, ids| {
        pick(session, &ids[0], 0, 0);
        let size = [("rows", Arg::Int(1)), ("cols", Arg::Int(2))];
        assert!(send(session, Request::default().run(table::INSERT_TABLE, &size)).results[0].is_ok());
        let blocks = ask_all(session, paragraph::BLOCKS, &[]).unwrap();
        let of = |block: &Vec<(String, String)>, key: &str| {
            block.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap_or_default()
        };
        let cell =
            blocks.iter().find(|block| of(block, "text").is_empty()).map(|block| of(block, "id")).unwrap();
        pick(session, &cell, 0, 0);
        send(session, Request::default().typed("In a cell"));
    });
    let against = Session::open_against(&plugins(), Arc::new(AllowAll), &now, &then).unwrap();
    let all = texts(&against);
    let cell = all.iter().position(|text| text == "In a cell").unwrap();
    assert_eq!((all[cell + 1].as_str(), all[cell + 2].as_str()), ("", "Gone at the end"), "{all:?}");
    assert_eq!(ask_all(&against, table::CELLS, &[]).unwrap().len(), 2);

    // A field put in the place of another, with the words around it as they were, is told: the
    // one that went and the one that came, though both stand as one sign among the words.
    let with_field = |actor: u64, last: &str, name: &str| {
        dressed(actor, &[&format!("Signed by:  {last}")], &|session, ids| {
            pick(session, &ids[0], 11, 11);
            let made = [("id", Arg::Str(name)), ("name", Arg::Str(name)), ("type", Arg::Str("text"))];
            assert!(send(session, Request::default().run(field::INSERT_FIELD, &made)).results[0].is_ok());
        })
    };
    let (then, now) = (with_field(7, "today", "Party"), with_field(9, "now", "Buyer"));
    let against = Session::open_against(&plugins(), Arc::new(AllowAll), &now, &then).unwrap();
    let told = self::told(&against.differences()).unwrap();
    let said: Vec<(String, String)> = told
        .iter()
        .map(|record| {
            let of = |key: &str| {
                record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap()
            };
            (of("what"), of("text"))
        })
        .collect();
    assert_eq!(
        said,
        [
            pair("deleted", "\u{FFFC}"),
            pair("inserted", "\u{FFFC}"),
            pair("deleted", "today"),
            pair("inserted", "now")
        ]
    );

    // A field that says another value, its words as they were, is told by its name and what
    // changed, and not as looks; a block that reads as one the earlier had elsewhere moved.
    let filled = |actor: u64, lines: &[&str], value: &str| {
        dressed(actor, lines, &|session, ids| {
            pick(session, &ids[0], 11, 11);
            let made = [("id", Arg::Str("who")), ("name", Arg::Str("Party")), ("type", Arg::Str("text"))];
            assert!(send(session, Request::default().run(field::INSERT_FIELD, &made)).results[0].is_ok());
            let set = [("id", Arg::Str("who")), ("value", Arg::Str(value))];
            assert!(send(session, Request::default().run(field::SET_FIELD, &set)).results[0].is_ok());
        })
    };
    let then = filled(7, &["Signed by:  today", "Moved", "Stays"], "Ali");
    let now = filled(9, &["Signed by:  today", "Stays", "Moved"], "Omar");
    let against = Session::open_against(&plugins(), Arc::new(AllowAll), &now, &then).unwrap();
    let told = self::told(&against.differences()).unwrap();
    let of = |record: &Vec<(String, String)>, key: &str| {
        record.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()).unwrap_or_default()
    };
    let said: Vec<_> = told.iter().map(|record| (of(record, "what"), of(record, "text"))).collect();
    assert_eq!(said, [pair("object", "\u{FFFC}"), pair("moved", "Moved")], "{told:?}");
    for said in
        [("field", "who"), ("keys", "field-value"), ("field-value", "Omar"), ("was-field-value", "Ali")]
    {
        assert!(told[0].contains(&pair(said.0, said.1)), "{told:?}");
    }
    assert_eq!(
        texts(&against),
        ["Signed by: \u{FFFC} today", "Stays", "Moved"],
        "nothing put back of what moved"
    );
    // Read on a page of the later one alone, the same is told.
    let mut alone = open_on(11, &now);
    let again = self::told(&alone.compare(&then)).unwrap();
    assert_eq!(again.iter().map(|record| (of(record, "what"), of(record, "text"))).collect::<Vec<_>>(), said);
}

/// A request to show words in place of stretches of blocks: each stretch's block, ends, words,
/// ink, the colour behind them and whether they are struck through.
fn stand_in_request(stretches: &[(&str, u32, u32, &str, u32, u32, bool)]) -> Vec<u8> {
    let mut request = Request::default().word(stretches.len() as u32);
    for (name, from, to, words, ink, behind, struck) in stretches {
        request = request
            .bytes(name.as_bytes())
            .word(*from)
            .word(*to)
            .bytes(words.as_bytes())
            .word(*ink)
            .word(*behind)
            .word(u32::from(*struck));
    }
    request.0
}

/// The text the runs of a page were shaped from, one after another.
fn page_text(session: &Session) -> String {
    let list = session.view().show(0).unwrap();
    let text = list.texts.iter().map(|run| run.text.to_string()).collect::<Vec<_>>().join("|");
    text.replace('\u{200B}', "")
}

#[test]
fn a_view_shows_other_words_in_place_of_a_stretch_and_the_document_is_not_changed() {
    let mut session = open(7);
    send(
        &mut session,
        Request::default()
            .typed("one two three")
            .run(paragraph::SET_REF, &[("value", Arg::Str("a"))])
            .layout(4),
    );
    let before = session.snapshot();
    let _ = session.take_outbox();
    assert!(page_text(&session).contains("one two three"), "{}", page_text(&session));
    let (green, red) = (0x1E7F_4EFF, 0xC920_2AFF);
    // "two" stands hidden with "four five" in its place; "zero " is put in before the first word,
    // and " six", struck through, after the last.
    let list = [
        ("a", 4, 7, "four five", green, 0, false),
        ("a", 0, 0, "zero ", 0, 0, false),
        ("a", 13, 13, " six", red, 0, true),
    ];
    assert_eq!(session.stand_in(&stand_in_request(&list)), 3);
    send(&mut session, Request::default().layout(4));
    let text = page_text(&session);
    assert!(text.contains("zero one four five"), "{text}");
    assert!(text.contains("three six"), "{text}");
    assert!(!text.contains("two"), "{text}");
    let page = shown(&session, 0);
    let inked = |color: u32| {
        page.items
            .iter()
            .any(|item| matches!(item, Item::Glyphs { color: found, .. } if *found == Color(color)))
    };
    assert!(inked(green) && inked(red));
    let struck =
        page.items.iter().any(|item| matches!(item, Item::Fill { color, .. } if *color == Color(red)));
    assert!(struck, "the words put in after the last are struck through");
    // Nothing of it is the document's.
    assert_eq!((session.snapshot(), session.take_outbox()), (before, vec![]));
    // The caret still counts the document's own characters: eight steps from the start stand after
    // "two ", where a letter typed goes in.
    let mut walk = Request::default().press(DOC_START, false);
    for _ in 0..8 {
        walk = walk.press(RIGHT, false);
    }
    send(&mut session, walk.typed("X"));
    assert_eq!(texts(&session), vec!["one two Xthree".to_owned()]);
    // A font given later keeps them; none asked for shows the text as it is.
    assert!(session.add_font("amiri", true, false, font("Amiri-Regular.ttf")));
    send(&mut session, Request::default().layout(4));
    assert!(page_text(&session).contains("four five"));
    // A block not there, a stretch over another and nothing put in where nothing is taken out are
    // not shown.
    let some = [
        ("a", 0, 3, "uno", 0, 0, false),
        ("a", 1, 2, "x", 0, 0, false),
        ("nobody", 0, 1, "y", 0, 0, false),
        ("a", 5, 5, "", 0, 0, false),
    ];
    assert_eq!(session.stand_in(&stand_in_request(&some)), 1);
    send(&mut session, Request::default().layout(4));
    assert!(page_text(&session).contains("uno two Xthree"), "{}", page_text(&session));
    assert_eq!(session.stand_in(&stand_in_request(&[])), 0);
    send(&mut session, Request::default().layout(4));
    assert!(page_text(&session).contains("one two Xthree"));
    assert_eq!(session.stand_in(&[1, 0]), 0, "a request that cannot be read");
}

#[test]
fn the_lines_of_a_table_are_told_page_by_page_where_they_are_drawn() {
    let mut session = open(7);
    let made = Request::default()
        .typed("before")
        .run(table::INSERT_TABLE, &[("rows", Arg::Int(2)), ("cols", Arg::Int(3))])
        .run(table::SET_ROW_HEIGHT, &[("height", Arg::Int(80 * 64))])
        .layout(4);
    assert!(send(&mut session, made).results.iter().all(Result::is_ok));
    let told: Vec<i32> = words(&session.grids(0)).into_iter().map(u32::cast_signed).collect();
    assert_eq!(told[0], 1, "{told:?}");
    let [x, y, width, _height, lines] = told[1..6] else { panic!() };
    assert_eq!(lines, 3, "{told:?}");
    let tops = &told[6..9];
    let rows = &told[9..11];
    assert_eq!(
        (tops[0], tops[1] - tops[0]),
        (0, 80 * 64),
        "the row told 80 points is as tall from line to line"
    );
    assert_eq!(rows, [0, 1]);
    let first = &told[11..16];
    assert_eq!(first[0], 3 + 1, "{told:?}");
    assert!(first[1] == 0 && (first[4] - width).abs() <= 1, "{told:?}");
    // The cells stand between the lines: each cell's box starts at a line down and below a line across.
    let cells = ask_all(&session, table::CELLS, &[]).unwrap();
    let number = |cell: &[(String, String)], name: &str| -> i32 {
        cell.iter().find(|(key, _)| key == name).unwrap().1.parse().unwrap()
    };
    assert_eq!(number(&cells[1], "x"), x + first[2]);
    assert!(number(&cells[0], "y") > y + tops[0] && number(&cells[0], "y") < y + tops[1]);
    assert_eq!(words(&session.grids(5)), [0], "a page not made has none");
    // Another row and column of the caret's table are told by their number; the caret stays.
    let other = Request::default()
        .run(table::SET_ROW_HEIGHT, &[("height", Arg::Int(60 * 64)), ("row", Arg::Int(1))])
        .run(table::SET_COLUMN_WIDTH, &[("width", Arg::Int(50 * 64)), ("col", Arg::Int(2))])
        .layout(4);
    assert_eq!(send(&mut session, other).results[..2], [Ok(2), Ok(2)], "both applied");
    let told: Vec<i32> = words(&session.grids(0)).into_iter().map(u32::cast_signed).collect();
    assert_eq!(told[8] - told[7], 60 * 64, "{told:?}");
    assert_eq!(told[15] - told[14], 50 * 64, "{told:?}");
    let wrong = Request::default()
        .run(table::SET_COLUMN_WIDTH, &[("width", Arg::Int(50 * 64)), ("col", Arg::Int(3))]);
    assert!(send(&mut session, wrong).results[0].is_err(), "no fourth column");
}

/// Each page's record of `page_sheets`, as `name` → the JSON value written for it.
fn page_records(session: &Session) -> Vec<std::collections::BTreeMap<String, String>> {
    let told = session.page_sheets();
    let inner = told.trim_start_matches("[{").trim_end_matches("}]");
    inner
        .split("},{")
        .filter(|record| !record.is_empty())
        .map(|record| {
            record
                .split(',')
                .filter_map(|pair| pair.split_once(':'))
                .map(|(name, value)| (name.trim_matches('"').to_owned(), value.trim_matches('"').to_owned()))
                .collect()
        })
        .collect()
}

/// Pages of other sheets (ADR 0068): each page tells its own sheet, the number it shows and where its
/// section and its text start, and a reply says the document has sections; what one user sets up is
/// another's too, two users who set other things of one section both keep theirs, and undo takes back
/// one's own.
#[test]
fn pages_of_other_sheets_are_told_and_two_users_setting_one_section_keep_both() {
    let mut server = Sequencer::new(blank().unwrap(), Arc::new(AllowAll));
    let (mut ann, mut ben) = (open(7), open(8));
    let plain = send(&mut ann, Request::default().typed("one"));
    assert_eq!(plain.flags & SECTIONS, 0, "one sheet: no sections");
    let three = Request::default()
        .run(editing::SPLIT_BLOCK, &[])
        .typed("two")
        .run(editing::SPLIT_BLOCK, &[])
        .typed("three")
        .press(LINE_START, false)
        .run(document::INSERT_SECTION, &[])
        .press(UP, false)
        .press(LINE_START, false)
        .run(document::INSERT_SECTION, &[])
        .layout(10);
    let made = send(&mut ann, three);
    assert_eq!((made.pages, made.flags & SECTIONS), (3, SECTIONS), "{made:?}");
    let pages = page_records(&ann);
    assert_eq!(pages.len(), 3);
    let [a4, second, third] = [&pages[0], &pages[1], &pages[2]];
    assert_eq!(
        (a4["width"].as_str(), a4["height"].as_str(), a4["section"].as_str()),
        ("38080", "53888", "null")
    );
    assert_eq!(
        (a4["next"].as_str(), second["section"].as_str()),
        (second["first"].as_str(), second["first"].as_str())
    );
    assert_eq!(
        (third["continues"].as_str(), third["next"].as_str(), third["shown"].as_str()),
        ("false", "null", "3")
    );
    // The second page alone is turned on its side.
    let (from, until) = (second["first"].clone(), third["first"].clone());
    let wide = Request::default().run(
        document::SET_SECTION,
        &[
            ("from", Arg::Str(&from)),
            ("until", Arg::Str(&until)),
            (document::PAGE_WIDTH, Arg::Int(842 * 64)),
            (document::PAGE_HEIGHT, Arg::Int(595 * 64)),
        ],
    );
    assert_eq!(send(&mut ann, wide.layout(10)).results, [Ok(2), Ok(0)]);
    let sides = |session: &Session| -> Vec<(String, String)> {
        page_records(session).iter().map(|page| (page["width"].clone(), page["height"].clone())).collect()
    };
    let turned = vec![
        ("38080".to_owned(), "53888".to_owned()),
        ("53888".to_owned(), "38080".to_owned()),
        ("38080".to_owned(), "53888".to_owned()),
    ];
    assert_eq!(sides(&ann), turned);
    let first = commit(&mut server, &mut ann);
    deliver(&mut ann, &first);
    deliver(&mut ben, &first);
    let got = send(&mut ben, Request::default().layout(10));
    assert_eq!((got.pages, got.flags & SECTIONS), (3, SECTIONS));
    assert_eq!(page_records(&ben), page_records(&ann), "the other user sees the same pages");
    // At once: Ann gives the last section another top margin, Ben has it count its pages from 5.
    let top = Request::default().run(
        document::SET_SECTION,
        &[("from", Arg::Str(&until)), (document::MARGIN_TOP, Arg::Int(100 * 64))],
    );
    assert_eq!(send(&mut ann, top).results[0], Ok(2));
    let numbers = Request::default().run(
        document::SET_SECTION,
        &[
            ("from", Arg::Str(&until)),
            (document::PAGE_NUMBER_START, Arg::Int(5)),
            (document::PAGE_NUMBERS, Arg::Str("foot-center")),
        ],
    );
    assert_eq!(send(&mut ben, numbers).results, [Ok(2)]);
    let mut both = commit(&mut server, &mut ann);
    both.extend(commit(&mut server, &mut ben));
    deliver(&mut ann, &both);
    deliver(&mut ben, &both);
    send(&mut ann, Request::default().layout(10));
    send(&mut ben, Request::default().layout(10));
    for session in [&ann, &ben] {
        let last = &page_records(session)[2];
        assert_eq!((last["top"].as_str(), last["shown"].as_str()), ("6400", "5"), "{last:?}");
    }
    assert_eq!(ann.page(2), ben.page(2), "the number is drawn alike");
    // Ann takes back her margin; Ben's numbers stay.
    assert_eq!(send(&mut ann, Request::default().word(4).layout(10)).results, [Ok(2), Ok(0)]);
    let undone = commit(&mut server, &mut ann);
    deliver(&mut ben, &undone);
    send(&mut ben, Request::default().layout(10));
    for session in [&ann, &ben] {
        let last = &page_records(session)[2];
        assert_eq!((last["top"].as_str(), last["shown"].as_str()), ("4608", "5"), "{last:?}");
    }
}

#[test]
fn notes_on_preview_words_have_their_own_colour_and_hit_target() {
    let mut session = open(7);
    send(
        &mut session,
        Request::default().typed("ten days").run(paragraph::SET_REF, &[("value", Arg::Str("a"))]).layout(4),
    );
    let before = session.snapshot();
    let _ = session.take_outbox();
    let yellow = 0xFAE2_60FF;
    let request = |start, end| {
        Request::default()
            .word(1)
            .bytes(b"a")
            .word(4)
            .word(4)
            .bytes(b"new working ")
            .word(0)
            .word(0)
            .word(2)
            .word(1)
            .word(start)
            .word(end)
            .word(yellow)
            .word(9)
            .0
    };
    assert_eq!(session.stand_in(&request(4, 11)), 1);
    send(&mut session, Request::default().layout(4));
    let page = shown(&session, 0);
    let rect = page
        .items
        .iter()
        .find_map(|item| match item {
            Item::Fill { rect, color } if color.0 == yellow => Some(rect),
            _ => None,
        })
        .expect("highlight the word working");
    assert!(rect.width.0 > 0);
    assert_eq!(session.preview_target(0, rect.x.0, rect.y.0), 9);
    assert_eq!(session.preview_target(0, rect.x.0 - 1, rect.y.0), 0);
    assert_eq!(session.stand_in(&request(11, 4)), 0);
    assert!(page_text(&session).contains("ten new working days"));
    assert_eq!((session.snapshot(), session.take_outbox()), (before, vec![]));
}

#[test]
fn block_positions_match_full_records_even_with_mixed_text_and_a_split_block() {
    let mut session = open(7);
    let long = "words that wrap ".repeat(600);
    send(
        &mut session,
        Request::default().typed("عقد 😀").run(editing::SPLIT_BLOCK, &[]).typed(&long).layout(100),
    );
    let full = ask_all(&session, paragraph::BLOCKS, &[]).unwrap();
    let bytes = session.block_positions("paragraph");
    let all = words(&bytes);
    assert_eq!(all[0] as usize, full.len());
    let mut at = 1;
    let text = |at: &mut usize| {
        let len = all[*at] as usize;
        let start = (*at + 1) * 4;
        *at += 1 + len.div_ceil(4);
        std::str::from_utf8(&bytes[start..start + len]).unwrap()
    };
    let get = |row: &[(String, String)], name: &str| row.iter().find(|(k, _)| k == name).unwrap().1.clone();
    for row in full {
        let id = text(&mut at);
        assert_eq!(id, get(&row, "id"));
        assert_eq!(text(&mut at), get(&row, "kind"));
        let length = get(&row, "text").encode_utf16().count();
        assert_eq!((all[at] as usize, all[at + 1]), (length, 0));
        at += 2;
        let end = ask_all(
            &session,
            paragraph::BLOCKS,
            &[("ref", Arg::Str(id)), ("offset", Arg::Int(i64::try_from(length).unwrap()))],
        )
        .unwrap();
        for point in [&end[0], &row] {
            for key in ["page", "x", "y", "width", "height"] {
                assert_eq!(all[at].cast_signed().to_string(), get(point, key));
                at += 1;
            }
        }
        let frames = get(&row, "frames");
        assert_eq!(all[at] as usize, frames.split(';').count());
        at += 1;
        for part in frames.split([' ', ';']) {
            assert_eq!(all[at].cast_signed().to_string(), part);
            at += 1;
        }
    }
    assert_eq!(at, all.len());
}
