//! Several editors writing one document through the server's rooms, in memory and over real sockets.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "test code"
)]

use std::fmt::Write as _;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ed_api::Args;
use ed_bind_server::pass::{self, Pass};
use ed_bind_server::{Door, FIRST_USER, Hub, Refusal, Seat, seed, serve, serve_api};
use ed_bind_wasm::Session;
use ed_model::AttrValue;
use ed_product_clm::{blank, field, plugins, seat_allows, seat_keeps, seat_known};
use ed_testkit::text_blocks;

fn words(bytes: &[u8]) -> Vec<u32> {
    assert_eq!(bytes.len() % 4, 0);
    bytes.chunks(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect()
}

fn padded(bytes: &[u8]) -> Vec<u8> {
    let mut out = (bytes.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(bytes);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
    out
}

fn hello(doc: &str, actor: u64) -> Vec<u8> {
    let mut out = 1u32.to_le_bytes().to_vec();
    out.extend(padded(doc.as_bytes()));
    out.extend(actor.to_le_bytes());
    out
}

/// The actor and the editor a welcome makes.
fn welcomed(welcome: &[u8]) -> (u64, Session) {
    let all = words(welcome);
    assert_eq!(all[0], 1, "a welcome");
    let long = |at: usize| u64::from(all[at]) | u64::from(all[at + 1]) << 32;
    let (actor, counter, seq) = (long(1), long(3), long(5));
    let len = all[7] as usize;
    let session = Session::open(&plugins(), actor, counter, seq, &welcome[32..32 + len]).unwrap();
    (actor, session)
}

/// A request that types text, as the shell writes it.
fn typed(text: &str) -> Vec<u8> {
    let mut out = 3u32.to_le_bytes().to_vec();
    out.extend(padded(b"insert-text"));
    out.extend(1u32.to_le_bytes());
    out.extend(padded(b"text"));
    out.extend(3u32.to_le_bytes());
    out.extend(padded(text.as_bytes()));
    out
}

/// What an editor made since it was last asked, one message for the server each.
fn outbox(session: &mut Session) -> Vec<Vec<u8>> {
    let bytes = session.take_outbox();
    let mut messages = Vec::new();
    let mut rest = &bytes[..];
    while !rest.is_empty() {
        let len = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        let whole = 4 + len.div_ceil(4) * 4;
        let mut message = 2u32.to_le_bytes().to_vec();
        message.extend_from_slice(&rest[..whole]);
        messages.push(message);
        rest = &rest[whole..];
    }
    messages
}

/// Give an editor the commits of a message from the server.
fn apply(session: &mut Session, message: &[u8]) {
    assert_eq!(words(message)[0], 2, "commits");
    let mut request = 8u32.to_le_bytes().to_vec();
    request.extend(padded(&message[8..]));
    let reply = words(&session.dispatch(&request));
    assert_ne!(reply[12], 3, "the commits are taken");
}

fn texts(session: &Session) -> Vec<String> {
    let doc = session.view().editor().view();
    text_blocks(doc).into_iter().map(|block| doc.text(block).unwrap()).collect()
}

#[test]
fn a_room_nobody_is_in_is_closed_and_opened_again_from_what_is_stored() {
    let dir = fresh("quiet");
    let hub = hub(&dir);
    let mut ann = join(&hub, "kept");
    let ben = join(&hub, "other");
    ann.session.dispatch(&typed("kept words"));
    settle(&hub, core::slice::from_mut(&mut ann));
    assert_eq!(hub.open(), 2);
    // A room someone sits in is never closed, however often it is looked at.
    assert_eq!([hub.sweep(), hub.sweep(), hub.sweep()], [0, 0, 0]);
    hub.leave(&ann.seat);
    // Empty at one sweep it stays; empty at the next too, it is closed. The other is as it was.
    assert_eq!((hub.sweep(), hub.open()), (0, 2));
    assert_eq!((hub.sweep(), hub.open()), (1, 1));
    assert_eq!((hub.sweep(), hub.open()), (0, 1));
    // Whoever comes next finds what was written.
    let back = join(&hub, "kept");
    assert_eq!(texts(&back.session), ["kept words"]);
    hub.leave(&back.seat);
    // Asked about between two sweeps, an empty room is not quiet: it is closed two sweeps later.
    assert_eq!(hub.sweep(), 0);
    assert!(hub.ask("kept", &[], field::FIELDS, &Args::new()).unwrap().is_some());
    assert_eq!(hub.sweep(), 0);
    assert_eq!((hub.sweep(), hub.open()), (1, 1));
    hub.leave(&ben.seat);
    assert_eq!([hub.sweep(), hub.sweep(), hub.open()], [0, 1, 0]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn one_who_sends_more_than_may_be_sent_waits_and_loses_nothing() {
    use ed_bind_server::Pace;
    // So many at once; then each must wait a turn, and a turn waited allows so many more.
    let mut pace = Pace::new();
    for _ in 0..Pace::BURST {
        assert!(!pace.spent());
        pace.read();
    }
    assert!(pace.spent());
    pace.read();
    assert!(pace.spent(), "nothing is owed for what was not allowed");
    pace.waited();
    for _ in 0..Pace::REFILL {
        assert!(!pace.spent());
        pace.read();
    }
    assert!(pace.spent());
    // Waiting long allows no more than the first burst.
    for _ in 0..1000 {
        pace.waited();
    }
    let mut allowed = 0;
    while !pace.spent() {
        pace.read();
        allowed += 1;
    }
    assert_eq!(allowed, Pace::BURST);
    assert_eq!(Pace::default(), Pace::new());
    // Over a real connection: far more than the burst is sent at once; every message is answered,
    // in order, and the connection stays.
    let dir = fresh("pace");
    let hub = Arc::new(hub(&dir));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let serving = Arc::clone(&hub);
    std::thread::spawn(move || serve(&listener, &serving));
    let (mut socket, _) = tungstenite::connect(format!("ws://{address}/")).unwrap();
    socket.send(tungstenite::Message::Binary(hello("shared", 0).into())).unwrap();
    socket.read().unwrap();
    let many = Pace::BURST + 3 * Pace::REFILL + 1;
    for _ in 0..many {
        socket.send(tungstenite::Message::Binary(vec![77u8, 0, 0, 0].into())).unwrap();
    }
    for _ in 0..many {
        assert!(refusal(&socket.read().unwrap().into_data()).contains("cannot be read"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_message_longer_than_any_change_ends_the_connection() {
    let dir = fresh("long");
    let hub = Arc::new(hub(&dir));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let serving = Arc::clone(&hub);
    std::thread::spawn(move || serve(&listener, &serving));
    let connect = || {
        let (mut socket, _) = tungstenite::connect(format!("ws://{address}/")).unwrap();
        socket.send(tungstenite::Message::Binary(hello("shared", 0).into())).unwrap();
        socket.read().unwrap();
        socket
    };
    // A change with a picture of three megabytes in it is well within what may be sent.
    let mut socket = connect();
    socket.send(tungstenite::Message::Binary(vec![77u8; 4 << 20].into())).unwrap();
    assert!(refusal(&socket.read().unwrap().into_data()).contains("cannot be read"));
    // Just under the limit, nonsense is answered as nonsense and the connection stays.
    let long = vec![77u8; ed_bind_server::LONGEST_MESSAGE - 64];
    socket.send(tungstenite::Message::Binary(long.into())).unwrap();
    assert!(refusal(&socket.read().unwrap().into_data()).contains("cannot be read"));
    // Over it, the server reads no further: the connection is over, and others come in as before.
    let longer = vec![77u8; ed_bind_server::LONGEST_MESSAGE + 1];
    let _ = socket.send(tungstenite::Message::Binary(longer.into()));
    let mut over = false;
    for _ in 0..50 {
        match socket.read() {
            Ok(tungstenite::Message::Binary(_)) => panic!("an answer to a message that long"),
            Ok(_) => {}
            Err(_) => {
                over = true;
                break;
            }
        }
    }
    assert!(over);
    let _ = connect();
    let _ = std::fs::remove_dir_all(&dir);
}

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ed-rooms-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn hub(dir: &Path) -> Hub {
    Hub::new(dir.to_path_buf(), &plugins(), blank().unwrap()).unwrap()
}

fn refusal(message: &[u8]) -> String {
    let all = words(message);
    assert_eq!(all[0], 3, "a refusal");
    String::from_utf8(message[8..8 + all[1] as usize].to_vec()).unwrap()
}

struct Member {
    seat: Seat,
    session: Session,
    actor: u64,
}

fn join(hub: &Hub, doc: &str) -> Member {
    let (seat, welcome) = hub.join(doc, 0, &[]).unwrap();
    let (actor, session) = welcomed(&welcome);
    Member { seat, session, actor }
}

/// Send what a member made and let everyone apply what the room hands out.
fn settle(hub: &Hub, members: &mut [Member]) {
    for member in members.iter_mut() {
        for message in outbox(&mut member.session) {
            assert_eq!(hub.submit(&member.seat, &message[8..8 + words(&message)[1] as usize]), Ok(()));
        }
    }
    for member in members {
        // What is said about where the others are, and that they left, is not the document's.
        let waiting: Vec<Vec<u8>> = member.seat.inbox.try_iter().collect();
        for message in waiting.iter().filter(|message| words(message)[0] == 2) {
            apply(&mut member.session, message);
        }
    }
}

#[test]
fn two_people_in_a_room_write_one_document() {
    let dir = fresh("two");
    let hub = hub(&dir);
    let mut members = vec![join(&hub, "contract-1"), join(&hub, "contract-1")];
    assert_eq!((members[0].actor, members[1].actor), (FIRST_USER, FIRST_USER + 1));
    members[0].session.dispatch(&typed("Ann. "));
    members[1].session.dispatch(&typed("Ben. "));
    settle(&hub, &mut members);
    let both = texts(&members[0].session);
    assert_eq!(both, texts(&members[1].session));
    assert_eq!(both.concat().len(), 10);
    // Someone who comes in later is handed the document as it stands; another document is another room.
    let mut late = join(&hub, "contract-1");
    assert_eq!(texts(&late.session), both);
    assert_eq!(texts(&join(&hub, "contract-2").session), [""]);
    late.session.dispatch(&typed("Cat. "));
    members.push(late);
    settle(&hub, &mut members);
    for member in &members {
        assert_eq!(texts(&member.session), texts(&members[0].session));
    }
    assert_eq!(texts(&members[0].session).concat().len(), 15);
    // Everyone leaves and the server stops; started again, the document and the count of actors are
    // where they were.
    for member in &members {
        hub.leave(&member.seat);
    }
    drop(hub);
    let again = self::hub(&dir);
    let back = join(&again, "contract-1");
    assert_eq!(texts(&back.session), texts(&members[0].session));
    assert_eq!(back.actor, FIRST_USER + 3, "no actor number is given twice");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_cannot_be_done_is_refused_with_the_reason() {
    let dir = fresh("refusals");
    let hub = hub(&dir);
    for name in ["", "../etc", "a b", "a/b", &"x".repeat(65), "عقد"] {
        assert!(hub.join(name, 0, &[]).is_err(), "{name:?}");
    }
    assert!(hub.join("ok", 1, &[]).is_err(), "the founder's number is no user's");
    assert!(hub.join("ok", 2, &[]).is_err());
    let mut seat = None;
    assert!(refusal(&hub.handle(&mut seat, &[2, 0, 0, 0, 0, 0, 0, 0]).unwrap()).contains("not in a room"));
    assert!(refusal(&hub.handle(&mut seat, &[9, 9]).unwrap()).contains("cannot be read"));
    assert!(refusal(&hub.handle(&mut seat, &hello("../x", 0)).unwrap()).contains("name"));
    assert!(seat.is_none());
    let welcome = hub.handle(&mut seat, &hello("ok", 0)).unwrap();
    let (_, mut session) = welcomed(&welcome);
    assert!(refusal(&hub.handle(&mut seat, &hello("ok", 0)).unwrap()).contains("already"));
    // A transaction that cannot be read, and one written as somebody else.
    let mut junk = 2u32.to_le_bytes().to_vec();
    junk.extend(padded(&[1, 2, 3]));
    assert!(refusal(&hub.handle(&mut seat, &junk).unwrap()).contains("cannot be read"));
    let mut other = join(&hub, "ok");
    other.session.dispatch(&typed("x"));
    let stolen = outbox(&mut other.session).remove(0);
    assert!(refusal(&hub.handle(&mut seat, &stolen).unwrap()).contains("another actor"));
    // The owner's own is taken, and sent to both.
    session.dispatch(&typed("y"));
    assert_eq!(hub.handle(&mut seat, &outbox(&mut session).remove(0)), None);
    assert_eq!(seat.as_ref().unwrap().inbox.try_iter().count(), 1);
    assert_eq!(other.seat.inbox.try_iter().count(), 1);
    // One who has left has no seat: what they send is refused.
    other.session.dispatch(&typed("z"));
    let late = outbox(&mut other.session).remove(0);
    hub.leave(&other.seat);
    let after = hub.submit(&other.seat, &late[8..8 + words(&late)[1] as usize]);
    assert!(refusal(&after.unwrap_err()).contains("not in the room"));
    // Someone who says which actor they are is welcomed as that actor and told no counter: they know
    // their own. A newcomer is told to count from one.
    let mut returning = None;
    let known = words(&hub.handle(&mut returning, &hello("ok", FIRST_USER + 7)).unwrap());
    assert_eq!(known[..5], [1, (FIRST_USER + 7) as u32, 0, 0, 0]);
    let mut newcomer = None;
    let fresh = words(&hub.handle(&mut newcomer, &hello("ok", 0)).unwrap());
    assert_eq!((fresh[0], fresh[3], fresh[4]), (1, 1, 0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_people_write_one_document_over_real_connections() {
    let dir = fresh("sockets");
    let hub = Arc::new(hub(&dir));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let serving = Arc::clone(&hub);
    std::thread::spawn(move || serve(&listener, &serving));
    let connect = || {
        let (mut socket, _) = tungstenite::connect(format!("ws://{address}/")).unwrap();
        socket.send(tungstenite::Message::Binary(hello("shared", 0).into())).unwrap();
        let welcome = socket.read().unwrap().into_data();
        let (_, session) = welcomed(&welcome);
        (socket, session)
    };
    let (mut ann_socket, mut ann) = connect();
    let (mut ben_socket, mut ben) = connect();
    ann.dispatch(&typed("from Ann"));
    for message in outbox(&mut ann) {
        ann_socket.send(tungstenite::Message::Binary(message.into())).unwrap();
    }
    // The commit comes back to her and goes to him.
    apply(&mut ann, &ann_socket.read().unwrap().into_data());
    apply(&mut ben, &ben_socket.read().unwrap().into_data());
    assert_eq!((texts(&ann), texts(&ben)), (vec!["from Ann".to_owned()], vec!["from Ann".to_owned()]));
    // A message that makes no sense is answered and the connection stays.
    ben_socket.send(tungstenite::Message::Binary(vec![77u8, 0, 0, 0].into())).unwrap();
    assert!(refusal(&ben_socket.read().unwrap().into_data()).contains("cannot be read"));
    ben.dispatch(&typed(" and Ben"));
    for message in outbox(&mut ben) {
        ben_socket.send(tungstenite::Message::Binary(message.into())).unwrap();
    }
    apply(&mut ben, &ben_socket.read().unwrap().into_data());
    apply(&mut ann, &ann_socket.read().unwrap().into_data());
    assert_eq!(texts(&ann), texts(&ben));
    assert_eq!(texts(&ann).concat().len(), 16);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_document_made_elsewhere_is_put_under_a_name_once_and_served() {
    let dir = fresh("seed");
    // A document with text in it, written as the program that brings old documents over writes: by
    // the founder, whose number no user is given.
    let made = {
        let empty = blank().unwrap();
        let block = text_blocks(&empty)[0];
        let text = ed_model::Op::InsertText {
            id0: ed_base::ElemId::new(ed_base::ActorId::new(ed_product_clm::FOUNDER), 3).unwrap(),
            at: ed_model::Anchor::Start(block),
            text: Arc::from("brought over"),
            props: ed_model::TextProps::Inherit,
        };
        empty.apply(&text).unwrap().0
    };
    let docs = dir.join("docs");
    seed(&docs, "contract-7", made.clone()).unwrap();
    // A name that is taken is not written over, and what is no name is refused.
    assert!(seed(&docs, "contract-7", blank().unwrap()).unwrap_err().contains("stored already"));
    assert!(seed(&docs, "../outside", made.clone()).is_err());
    assert!(seed(&docs, "", made).is_err());
    // A hub opened on the directory serves it, and it can be written in.
    let served = hub(&docs);
    let mut members = vec![join(&served, "contract-7")];
    assert_eq!(texts(&members[0].session), ["brought over"]);
    members[0].session.dispatch(&typed("and written in, "));
    settle(&served, &mut members);
    let late = join(&served, "contract-7");
    assert_eq!(texts(&late.session).concat().len(), "and written in, brought over".len());
    // Started again on the same directory, the hub still has what was written.
    drop((members, late, served));
    let again = hub(&docs);
    assert_eq!(
        texts(&join(&again, "contract-7").session).concat().len(),
        "and written in, brought over".len()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

const SECRET: &[u8] = b"a secret of the application, long enough";
/// The time the door's clock shows in these tests.
const NOW: u64 = 1_000;

fn guarded(dir: &Path) -> Hub {
    let door = Door {
        secret: SECRET.to_vec(),
        older: vec![b"the secret the application had before, long".to_vec()],
        now: || NOW,
        known: seat_known,
        allows: seat_allows,
        keeps: seat_keeps,
    };
    hub(dir).with_door(door)
}

fn pass_for(doc: &str, who: &str, seat: &str) -> Vec<u8> {
    let pass = Pass { doc: doc.to_owned(), who: who.to_owned(), seat: seat.to_owned(), expires: NOW + 60 };
    pass::write(SECRET, &pass).unwrap().into_bytes()
}

fn hello_with(doc: &str, actor: u64, pass: &[u8]) -> Vec<u8> {
    let mut out = hello(doc, actor);
    out.extend(padded(pass));
    out
}

/// The seat a welcome names.
fn seat_of(welcome: &[u8]) -> String {
    let all = words(welcome);
    let snapshot = all[7] as usize;
    let at = 32 + snapshot.div_ceil(4) * 4;
    let len = all[at / 4] as usize;
    String::from_utf8(welcome[at + 4..at + 4 + len].to_vec()).unwrap()
}

fn come_in(hub: &Hub, doc: &str, actor: u64, who: &str, seat: &str) -> Result<Member, String> {
    let (taken, welcome) = hub.join(doc, actor, &pass_for(doc, who, seat))?;
    assert_eq!(seat_of(&welcome), seat);
    let (actor, session) = welcomed(&welcome);
    Ok(Member { seat: taken, session, actor })
}

/// A request that runs a command whose arguments are all words, as the shell writes it.
fn command(name: &str, args: &[(&str, &str)]) -> Vec<u8> {
    let mut out = 3u32.to_le_bytes().to_vec();
    out.extend(padded(name.as_bytes()));
    out.extend((args.len() as u32).to_le_bytes());
    for (key, value) in args {
        out.extend(padded(key.as_bytes()));
        out.extend(3u32.to_le_bytes());
        out.extend(padded(value.as_bytes()));
    }
    out
}

#[test]
fn a_pass_is_what_the_application_signed_and_nothing_else() {
    // Written by another language's HMAC-SHA256 and base64, read here.
    let known = "djEKY29udHJhY3QtNwp1c2VyOjE1CnBhcnR5OjQKMjAwMDAwMDAwMA.7be622fb6116cbd5566a0eb33d00782d160e6087ffdbeb946957f364f5452b0b";
    let said = Pass {
        doc: "contract-7".to_owned(),
        who: "user:15".to_owned(),
        seat: "party:4".to_owned(),
        expires: 2_000_000_000,
    };
    assert_eq!(pass::read(SECRET, known.as_bytes(), NOW), Ok(said.clone()));
    assert_eq!(pass::write(SECRET, &said).as_deref(), Some(known));
    let arabic =
        "djEK2LnZgtivCtiz2LnYrwplZGl0b3IKNQ.22a375262c655d007878e9380eaf8c39f1bc8b6dcbad19e5ac4d20adf0cf96e0";
    let read = pass::read(SECRET, arabic.as_bytes(), 5).unwrap();
    assert_eq!(
        (read.doc.as_str(), read.who.as_str(), read.seat.as_str(), read.expires),
        ("عقد", "سعد", "editor", 5)
    );
    assert_eq!(pass::write(SECRET, &read).as_deref(), Some(arabic));
    // Good to its last second, and no longer.
    assert_eq!(pass::read(SECRET, arabic.as_bytes(), 6), Err("a pass that is no longer good"));
    // Signed with another secret, or changed after it was signed: in what it says, in its signature.
    assert_eq!(pass::read(b"another secret", known.as_bytes(), NOW), Err("a pass nobody signed"));
    let (words, signature) = known.split_once('.').unwrap();
    let other = pass::write(SECRET, &Pass { seat: "owner".to_owned(), ..said.clone() }).unwrap();
    let forged = format!("{}.{signature}", other.split_once('.').unwrap().0);
    assert_eq!(pass::read(SECRET, forged.as_bytes(), NOW), Err("a pass nobody signed"));
    let mut bent = signature.to_owned();
    bent.replace_range(..1, if signature.starts_with('7') { "8" } else { "7" });
    assert_eq!(pass::read(SECRET, format!("{words}.{bent}").as_bytes(), NOW), Err("a pass nobody signed"));
    assert_eq!(
        pass::read(SECRET, format!("{words}.{}", &signature[..62]).as_bytes(), NOW),
        Err("a pass nobody signed")
    );
    // What is no pass at all.
    let unreadable = Err("a pass that cannot be read");
    let long = format!("{}.{signature}", "A".repeat(2048));
    for junk in ["", "no dot", "a.b", "djEK.zz", "dj EK.00", &format!("{words}.{signature}0"), "A.00", &long]
    {
        assert_eq!(pass::read(SECRET, junk.as_bytes(), NOW), unreadable, "{junk:?}");
    }
    assert_eq!(pass::read(SECRET, &[0xFF, 0xFE], NOW), unreadable);
    // The same words written another way — bits that say nothing set in the last letter — are no pass,
    // although the signature is theirs.
    assert!(words.ends_with('A'));
    let loose = format!("{}B.{signature}", &words[..words.len() - 1]);
    assert_eq!(pass::read(SECRET, loose.as_bytes(), NOW), unreadable);
    assert_eq!(pass::read(SECRET, b".", NOW), Err("a pass nobody signed"), "nothing, signed by nothing");
    // Signed by the application, but not five lines of the first version with a time at the end.
    let odd = [
        (
            "a pass of another version",
            "djIKY29udHJhY3QtNwp1c2VyOjE1CnBhcnR5OjQKMjAwMDAwMDAwMA.26122ccfb2861dd95d67921671b706bc13e935b92e3b21aad33592936b842475",
        ),
        (
            "a pass that cannot be read",
            "djEKY29udHJhY3QtNwp1c2VyOjE1CnBhcnR5OjQ.2e56c5cba0fcfb9f0453b1c090b107ad4f7b411fbc91fc0f819795df793c2c4d",
        ),
        (
            "a pass that cannot be read",
            "djEKY29udHJhY3QtNwp1c2VyOjE1CnBhcnR5OjQKMjAwMDAwMDAwMAptb3Jl.9bf0ad7f0e556278407edf307b621de26197947b3bfbbc80aa86649871023321",
        ),
        (
            "a pass that cannot be read",
            "djEKY29udHJhY3QtNwp1c2VyOjE1CnBhcnR5OjQKc29vbg.748a3db29a38e0979a7ec272688b258b378902fb1a24e7e8c66ffcae10831f3d",
        ),
        (
            "a pass that cannot be read",
            "djEKY29udHJhY3QtNwp1c2VyOjE1CnBhcnR5OjQKLTU.86e6a2a6fc3aee3d850c938b7a0c01c8af45a68c55d9c52a576a8aabf8ab0d87",
        ),
        (
            "a pass that cannot be read",
            "djEKY29udHJhY3QtNwr__gpwYXJ0eTo0CjIwMDAwMDAwMDA.d7cd71dd69a7a4636f8fd49cabb7ff159782adc142f20d9075c1cbafe75cf544",
        ),
    ];
    for (why, signed) in odd {
        assert_eq!(pass::read(SECRET, signed.as_bytes(), NOW), Err(why), "{signed}");
    }
    // A name with a line break, or nothing for a name, is not written.
    for bad in ["", "a\nb", "a\u{0}b"] {
        assert_eq!(pass::write(SECRET, &Pass { doc: bad.to_owned(), ..said.clone() }), None);
        assert_eq!(pass::write(SECRET, &Pass { who: bad.to_owned(), ..said.clone() }), None);
        assert_eq!(pass::write(SECRET, &Pass { seat: bad.to_owned(), ..said.clone() }), None);
    }
}

#[test]
fn a_seat_is_taken_away_while_its_holder_sits_in_it() {
    let dir = fresh("reseat");
    let hub = guarded(&dir);
    let keeper = pass_for("deal", "app", "owner");
    let mut ann = come_in(&hub, "deal", 0, "ann", "editor").unwrap();
    let ben = come_in(&hub, "deal", 0, "ben", "editor").unwrap();
    ann.session.dispatch(&typed("draft"));
    let mut both = [ann, ben];
    settle(&hub, &mut both);
    let [mut ann, mut ben] = both;
    assert_eq!(texts(&ben.session), ["draft"]);
    // The seats a connection is told of since it last looked.
    let told = |member: &Member| -> Vec<String> {
        let waiting: Vec<Vec<u8>> = member.seat.inbox.try_iter().collect();
        let seats = waiting.iter().filter(|message| words(message)[0] == 10);
        seats
            .map(|message| String::from_utf8(message[8..8 + words(message)[1] as usize].to_vec()).unwrap())
            .collect()
    };
    // Ann reads from now on: she is told at once, Ben is told nothing.
    assert_eq!(hub.reseat("deal", &keeper, Some("ann"), "reader"), Ok(1));
    assert_eq!((told(&ann), told(&ben)), (vec!["reader".to_owned()], vec![]));
    assert_eq!(hub.reseat("deal", &keeper, Some("ann"), "reader"), Ok(0), "she holds it already");
    assert_eq!(told(&ann), Vec::<String>::new());
    // Her page, told so, refuses her writing itself.
    ann.session.seat_as(ed_product_clm::seated("reader"));
    ann.session.dispatch(&typed("more"));
    assert_eq!(outbox(&mut ann.session), Vec::<Vec<u8>>::new());
    assert_eq!(texts(&ann.session), ["draft"]);
    // Everyone reads: Ben is the one who did not yet. A page that takes no notice still writes —
    // and the server refuses it.
    assert_eq!(hub.reseat("deal", &keeper, None, "reader"), Ok(1));
    assert_eq!((told(&ann), told(&ben)), (vec![], vec!["reader".to_owned()]));
    ben.session.dispatch(&typed("late"));
    assert_eq!(texts(&ben.session).concat().len(), 9, "his own page shows it for now");
    let mut both = [ann, ben];
    settle(&hub, &mut both);
    assert!(
        both.iter().all(|member| texts(&member.session) == ["draft"]),
        "refused: nobody has it, he neither"
    );
    let [ann, mut ben] = both;
    // Given a seat that writes again, he writes.
    assert_eq!(hub.reseat("deal", &keeper, Some("ben"), "editor"), Ok(1));
    assert_eq!(told(&ben), ["editor"]);
    // His caret went with what was refused: he puts it at the document's end and writes.
    let mut at_end = [2u32, 9, 0].iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>();
    at_end.extend(typed("late"));
    ben.session.dispatch(&at_end);
    let mut both = [ann, ben];
    settle(&hub, &mut both);
    assert!(
        both.iter().all(|member| texts(&member.session).concat().len() == 9),
        "{:?}",
        both.iter().map(|member| texts(&member.session)).collect::<Vec<_>>()
    );
    let [ann, ben] = both;
    // Only the application's keeper gives seats, known ones, in a document there is.
    let editor = pass_for("deal", "ben", "editor");
    assert!(matches!(hub.reseat("deal", &editor, None, "reader"), Err(Refusal::Door(_))));
    assert!(matches!(hub.reseat("deal", &[], None, "reader"), Err(Refusal::Door(_))));
    assert!(matches!(hub.reseat("deal", &keeper, None, "king"), Err(Refusal::Room(_))));
    let elsewhere = pass_for("nothing", "app", "owner");
    assert!(matches!(hub.reseat("nothing", &elsewhere, None, "reader"), Err(Refusal::Room(_))));
    assert!(!dir.join("nothing").exists());
    // After the server starts again the seat given stands: Ann, come back as herself with nothing
    // new said, is told nothing and is still refused.
    let was = ann.actor;
    hub.leave(&ann.seat);
    hub.leave(&ben.seat);
    drop(hub);
    let hub = guarded(&dir);
    let info = |hub: &Hub| hub.info("deal", &keeper).unwrap().people;
    assert_eq!(info(&hub), vec![]);
    let back = come_in(&hub, "deal", was, "ann", "reader").unwrap();
    assert_eq!(info(&hub), [("ann".to_owned(), "reader".to_owned())]);
    hub.leave(&back.seat);
    // A server without a door seats nobody.
    let open = Hub::new(fresh("reseat-open"), &plugins(), blank().unwrap()).unwrap();
    assert!(matches!(open.reseat("deal", &[], None, "reader"), Err(Refusal::Room(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_who_the_application_vouches_for_comes_in_to_do_what_their_seat_allows() {
    let dir = fresh("door");
    let hub = guarded(&dir);
    // At the door: no pass, a pass nobody signed, one for another document, for a seat nobody knows,
    // one that is no longer good.
    let refused = |pass: &[u8]| hub.join("deal", 0, pass).unwrap_err();
    assert!(refused(&[]).contains("cannot be read"));
    let stranger =
        Pass { doc: "deal".to_owned(), who: "u1".to_owned(), seat: "owner".to_owned(), expires: NOW };
    assert!(refused(pass::write(b"guessed", &stranger).unwrap().as_bytes()).contains("nobody signed"));
    assert!(refused(&pass_for("other", "u1", "owner")).contains("another document"));
    assert!(refused(&pass_for("deal", "u1", "king")).contains("seat nobody knows"));
    let late = Pass { expires: NOW - 1, ..stranger.clone() };
    assert!(refused(pass::write(SECRET, &late).unwrap().as_bytes()).contains("no longer good"));
    assert!(!dir.join("deal").exists(), "who is not let in leaves nothing behind");
    // While the application moves to a new secret, a pass under the one it had before is good too:
    // as good, and no better — its time runs out the same.
    let under_old = |pass: &Pass| pass::write(b"the secret the application had before, long", pass).unwrap();
    let (seat, welcome) = hub.join("deal", 0, under_old(&stranger).as_bytes()).unwrap();
    assert_eq!(seat_of(&welcome), "owner");
    hub.leave(&seat);
    assert!(refused(under_old(&late).as_bytes()).contains("nobody signed"));
    assert!(hub.remove("deal", under_old(&stranger).as_bytes()).unwrap());
    // Good to its last second; and through a message, as a connection sends it.
    let exact = pass::write(SECRET, &stranger).unwrap();
    let mut seat = None;
    let welcome = hub.handle(&mut seat, &hello_with("deal", 0, exact.as_bytes())).unwrap();
    assert_eq!((words(&welcome)[0], seat_of(&welcome).as_str()), (1, "owner"));
    hub.leave(seat.as_ref().unwrap());
    let mut shut = None;
    assert!(refusal(&hub.handle(&mut shut, &hello("deal", 0)).unwrap()).contains("cannot be read"));
    assert!(shut.is_none());
    // The owner writes the contract: words, and a field for the party the application calls 4.
    let mut owner = come_in(&hub, "deal", 0, "u1", "owner").unwrap();
    owner.session.dispatch(&typed("sold "));
    let field = [("id", "sign"), ("name", "Signature"), ("type", "signature"), ("party", "4")];
    owner.session.dispatch(&command(field::INSERT_FIELD, &field));
    let mut reader = come_in(&hub, "deal", 0, "u2", "reader").unwrap();
    let mut party = come_in(&hub, "deal", 0, "u3", "party:4").unwrap();
    let mut other = come_in(&hub, "deal", 0, "u4", "party:44").unwrap();
    let mut all = [owner, reader, party, other];
    settle(&hub, &mut all);
    let written = texts(&all[0].session);
    assert!(all.iter().all(|member| texts(&member.session) == written));
    // A reader's and a party's writing is refused: everyone, they too, still has what the owner wrote.
    [owner, reader, party, other] = all;
    reader.session.dispatch(&typed("mine"));
    party.session.dispatch(&typed("mine too"));
    // The other party fills a field that is not its own.
    other.session.dispatch(&command(field::SET_FIELD, &[("id", "sign"), ("value", "/files/forged.png")]));
    let mut all = [owner, reader, party, other];
    settle(&hub, &mut all);
    let waiting = |session: &Session| field::waiting(session.view().editor().view()).len();
    for member in &all {
        assert_eq!(
            (texts(&member.session), waiting(&member.session)),
            (written.clone(), 1),
            "{}",
            member.actor
        );
    }
    // The party fills its own field, and everyone has it filled.
    all[2].session.dispatch(&command(field::SET_FIELD, &[("id", "sign"), ("value", "/files/sign.png")]));
    settle(&hub, &mut all);
    assert!(all.iter().all(|member| waiting(&member.session) == 0));
    // Coming back as an actor: only who was that actor, and in the seat the pass shows now.
    let [owner, reader, party, other] = all;
    let was = owner.actor;
    for member in [&owner, &reader, &party, &other] {
        hub.leave(&member.seat);
    }
    assert!(come_in(&hub, "deal", was, "u2", "owner").err().unwrap().contains("someone else"));
    assert!(come_in(&hub, "deal", was + 50, "u1", "owner").err().unwrap().contains("someone else"));
    assert_eq!(come_in(&hub, "deal", was, "u1", "owner").map(|member| member.actor), Ok(was));
    // After the server starts again it still knows who each actor is.
    drop(hub);
    let hub = guarded(&dir);
    assert!(come_in(&hub, "deal", was, "u2", "owner").err().unwrap().contains("someone else"));
    assert!(come_in(&hub, "deal", party.actor, "u1", "owner").err().unwrap().contains("someone else"));
    // The owner comes back as a reader, the application having said so: no longer writes.
    let mut demoted = come_in(&hub, "deal", was, "u1", "reader").unwrap();
    let before = texts(&demoted.session);
    demoted.session.dispatch(&typed("still mine?"));
    let mut all = [demoted];
    settle(&hub, &mut all);
    assert_eq!(texts(&all[0].session), before);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Come back into a room as the member one was: take what the server answers — what was missed, or the
/// whole document — and send again what the server has not confirmed. The answer's kind: 0 for what
/// was missed, 1 for the whole document.
fn come_back(hub: &Hub, doc: &str, member: &mut Member, pass: &[u8]) -> u32 {
    let (seat, answer) = hub.rejoin(doc, member.actor, pass, member.session.seq()).unwrap();
    member.seat = seat;
    let all = words(&answer);
    assert_eq!(all[0], 4, "an answer to coming back");
    let mut at = 2 + (all[1] as usize).div_ceil(4);
    let acked = &answer[at * 4..at * 4 + 8];
    at += 2;
    let kind = all[at];
    at += 1;
    let request = if kind == 0 {
        let mut request = 8u32.to_le_bytes().to_vec();
        request.extend(padded(&answer[(at + 1) * 4..]));
        request
    } else {
        let mut request = 11u32.to_le_bytes().to_vec();
        request.extend_from_slice(&answer[at * 4..at * 4 + 8]);
        request.extend_from_slice(acked);
        request.extend_from_slice(&answer[(at + 2) * 4..]);
        request
    };
    let reply = words(&member.session.dispatch(&request));
    assert_ne!(reply[12], 3, "what the server answered is taken");
    let again = member.session.unconfirmed();
    let mut rest = &again[..];
    while !rest.is_empty() {
        let len = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        assert_eq!(hub.submit(&member.seat, &rest[4..4 + len]), Ok(()));
        rest = &rest[4 + len.div_ceil(4) * 4..];
    }
    assert_eq!(member.session.take_outbox(), [] as [u8; 0], "what was sent again does not wait to be sent");
    kind
}

#[test]
fn one_whose_connection_was_cut_comes_back_and_loses_nothing() {
    let dir = fresh("back");
    let hub = hub(&dir);
    let mut ann = join(&hub, "deal");
    let mut ben = join(&hub, "deal");
    ann.session.dispatch(&typed("ann. "));
    let mut both = [ann, ben];
    settle(&hub, &mut both);
    [ann, ben] = both;
    // Ben sends a word; it is committed, but his connection is cut before he hears so. He goes on
    // writing; so does Ann.
    ben.session.dispatch(&typed("sent. "));
    let posted = outbox(&mut ben.session).remove(0);
    assert_eq!(hub.submit(&ben.seat, &posted[8..8 + words(&posted)[1] as usize]), Ok(()));
    hub.leave(&ben.seat);
    ben.session.dispatch(&typed("offline. "));
    ann.session.dispatch(&typed("meanwhile. "));
    let mut alone = [ann];
    settle(&hub, &mut alone);
    [ann] = alone;
    assert_ne!(texts(&ann.session), texts(&ben.session));
    // He comes back: he is handed what he missed, his own commit among it, and sends the rest again.
    assert_eq!(come_back(&hub, "deal", &mut ben, &[]), 0);
    let mut both = [ann, ben];
    settle(&hub, &mut both);
    [ann, ben] = both;
    let whole = texts(&ann.session);
    assert_eq!(texts(&ben.session), whole);
    for part in ["ann. ", "sent. ", "offline. ", "meanwhile. "] {
        assert_eq!(whole.concat().matches(part).count(), 1, "{part:?} once in {whole:?}");
    }
    // A transaction posted again is committed once, and handed to nobody a second time.
    assert_eq!(hub.submit(&ben.seat, &posted[8..8 + words(&posted)[1] as usize]), Ok(()));
    assert_eq!((ann.seat.inbox.try_iter().count(), ben.seat.inbox.try_iter().count()), (0, 0));
    assert_eq!(ben.session.unconfirmed(), [] as [u8; 0], "nothing is left to confirm");
    // Away so long that the room was closed over what he missed: everyone left, and the document was
    // stored whole. He is handed the document, and what he wrote meanwhile is written into it.
    // Before he goes he sends one more word, committed without his hearing so.
    ben.session.dispatch(&typed("last heard. "));
    let unheard = outbox(&mut ben.session).remove(0);
    assert_eq!(hub.submit(&ben.seat, &unheard[8..8 + words(&unheard)[1] as usize]), Ok(()));
    hub.leave(&ben.seat);
    // Who is turned back at the door keeps no place in the room.
    assert!(hub.rejoin("deal", 0, &[], 0).unwrap_err().contains("new actor"));
    assert!(hub.rejoin("deal", ben.actor, &[], 9_999).unwrap_err().contains("never made"));
    ben.session.dispatch(&typed("far away. "));
    ann.session.dispatch(&typed("closing. "));
    let mut alone = [ann];
    settle(&hub, &mut alone);
    [ann] = alone;
    hub.leave(&ann.seat);
    assert_eq!(come_back(&hub, "deal", &mut ben, &[]), 1);
    let mut late = join(&hub, "deal");
    let mut both = [ben, late];
    settle(&hub, &mut both);
    [ben, late] = both;
    let whole = texts(&late.session);
    assert_eq!(texts(&ben.session), whole);
    for part in ["ann. ", "sent. ", "offline. ", "meanwhile. ", "last heard. ", "closing. ", "far away. "] {
        assert_eq!(whole.concat().matches(part).count(), 1, "{part:?} once in {whole:?}");
    }
    // Through a message it is the same, and a message cut short is not read.
    let message = |actor: u64, seq: u64| {
        let mut out = 4u32.to_le_bytes().to_vec();
        out.extend(padded(b"deal"));
        out.extend(actor.to_le_bytes());
        out.extend(padded(&[]));
        out.extend(seq.to_le_bytes());
        out
    };
    let mut seat = None;
    assert!(refusal(&hub.handle(&mut seat, &message(0, 0)).unwrap()).contains("new actor"));
    let cut = &message(ben.actor, 0)[..20];
    assert!(refusal(&hub.handle(&mut seat, cut).unwrap()).contains("cannot be read"));
    assert!(seat.is_none());
    hub.leave(&ben.seat);
    let answer = hub.handle(&mut seat, &message(ben.actor, ben.session.seq())).unwrap();
    assert_eq!((words(&answer)[0], seat.is_some()), (4, true));
    assert!(refusal(&hub.handle(&mut seat, &message(ben.actor, 0)).unwrap()).contains("already"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn where_each_one_is_goes_round_the_room_and_is_not_kept() {
    let dir = fresh("where");
    let hub = guarded(&dir);
    let ann = come_in(&hub, "deal", 0, "u1", "owner").unwrap();
    let ben = come_in(&hub, "deal", 0, "u2", "reader").unwrap();
    let told = |member: &Member| member.seat.inbox.try_iter().collect::<Vec<Vec<u8>>>();
    // What the others are told: who it is — the actor and the application's name for them — and the
    // bytes as they were said.
    let about = |actor: u64, who: &str, at: &[u8]| {
        let mut out = 5u32.to_le_bytes().to_vec();
        out.extend(actor.to_le_bytes());
        out.extend(padded(who.as_bytes()));
        out.extend(padded(at));
        out
    };
    assert_eq!(hub.tell(&ann.seat, b"at the start"), Ok(()));
    assert_eq!(told(&ben), [about(ann.actor, "u1", b"at the start")]);
    assert_eq!(told(&ann), Vec::<Vec<u8>>::new(), "nobody is told where they are themselves");
    // A reader's caret is seen too; the last word of each is what counts.
    assert_eq!(hub.tell(&ben.seat, b"reading"), Ok(()));
    assert_eq!(hub.tell(&ann.seat, b"further on"), Ok(()));
    assert_eq!(told(&ann), [about(ben.actor, "u2", b"reading")]);
    assert_eq!(told(&ben), [about(ann.actor, "u1", b"further on")]);
    // Who comes in later is told where everyone last was — not those who never said.
    let silent = come_in(&hub, "deal", 0, "u3", "editor").unwrap();
    let late = come_in(&hub, "deal", 0, "u4", "reader").unwrap();
    let mut first = told(&late);
    first.sort();
    let mut both = vec![about(ann.actor, "u1", b"further on"), about(ben.actor, "u2", b"reading")];
    both.sort();
    assert_eq!(first, both);
    // Through a message, as a connection sends it; too long a word is refused, and so is one from
    // outside the room.
    let message = |at: &[u8]| {
        let mut out = 5u32.to_le_bytes().to_vec();
        out.extend(padded(at));
        out
    };
    let mut seat = None;
    assert!(refusal(&hub.handle(&mut seat, &message(b"x")).unwrap()).contains("not in a room"));
    let welcome = hub.handle(&mut seat, &hello_with("deal", 0, &pass_for("deal", "u5", "editor"))).unwrap();
    let (fifth, _) = welcomed(&welcome);
    assert_eq!(hub.handle(&mut seat, &message(&[7; 64])), None);
    assert!(refusal(&hub.handle(&mut seat, &message(&[7; 65])).unwrap()).contains("too long"));
    assert!(refusal(&hub.handle(&mut seat, &5u32.to_le_bytes()).unwrap()).contains("cannot be read"));
    assert_eq!(told(&silent).last(), Some(&about(fifth, "u5", &[7; 64])));
    // Nothing of it is the document's: no commit was made.
    assert_eq!(words(&welcome)[5], 0, "the document is at its first state");
    // Who leaves is said to be gone, to everyone left; and who left is told nothing more.
    let _ = (told(&ann), told(&ben), told(&late));
    hub.leave(&ben.seat);
    let mut gone = 6u32.to_le_bytes().to_vec();
    gone.extend(ben.actor.to_le_bytes());
    assert_eq!((told(&ann), told(&late)), (vec![gone.clone()], vec![gone]));
    hub.leave(&ben.seat);
    assert_eq!(told(&ann), Vec::<Vec<u8>>::new(), "leaving twice is said once");
    assert!(refusal(&hub.tell(&ben.seat, b"back?").unwrap_err()).contains("not in the room"));
    assert_eq!(hub.tell(&ann.seat, b"alone"), Ok(()));
    assert_eq!(told(&ben), Vec::<Vec<u8>>::new());
    // After the server starts again nobody is anywhere: it was never stored.
    drop(hub);
    let hub = guarded(&dir);
    let again = come_in(&hub, "deal", 0, "u6", "reader").unwrap();
    assert_eq!(told(&again), Vec::<Vec<u8>>::new());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Send one request to the application's way in and read the answer: its status and its body. `None`
/// if the server hung up before answering in full, as it may on a request too long to read.
fn try_http(
    to: std::net::SocketAddr,
    method: &str,
    path: &str,
    pass: Option<&[u8]>,
    body: &str,
) -> Option<(u16, serde_json::Value)> {
    use std::io::{Read as _, Write as _};
    let mut stream = std::net::TcpStream::connect(to).unwrap();
    let pass = pass.map_or_else(String::new, |pass| {
        format!("Authorization: Bearer {}\r\n", String::from_utf8(pass.to_vec()).unwrap())
    });
    let head = format!("{method} {path} HTTP/1.1\r\nHost: x\r\n{pass}Content-Length: {}\r\n\r\n", body.len());
    stream.write_all(head.as_bytes()).ok()?;
    stream.write_all(body.as_bytes()).ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    let status = answer.split(' ').nth(1)?.parse().ok()?;
    let (_, body) = answer.split_once("\r\n\r\n")?;
    Some((status, serde_json::from_str(body).ok()?))
}

fn http(
    to: std::net::SocketAddr,
    method: &str,
    path: &str,
    pass: Option<&[u8]>,
    body: &str,
) -> (u16, serde_json::Value) {
    try_http(to, method, path, pass, body).unwrap()
}

/// How many of a document's writers the application named so.
fn wrote(hub: &Hub, doc: &str, pass: &[u8], who: &str) -> usize {
    hub.info(doc, pass).unwrap().writers.iter().filter(|(_, named)| named == who).count()
}

#[test]
fn the_application_asks_and_runs_commands_from_its_own_side() {
    let dir = fresh("api");
    let hub = Arc::new(guarded(&dir));
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    // A contract with a field for party 4 and a block the application knows by a name, written by
    // its owner, who stays in the room.
    let mut owner = come_in(&hub, "deal", 0, "u1", "owner").unwrap();
    owner.session.dispatch(&typed("sold "));
    let field = [("id", "sign"), ("name", "Signature"), ("type", "signature"), ("party", "4")];
    owner.session.dispatch(&command(field::INSERT_FIELD, &field));
    owner.session.dispatch(&command("set-ref", &[("value", "terms")]));
    let mut room = [owner];
    settle(&hub, &mut room);
    let seats = || std::fs::read_to_string(dir.join("deal").join("seats")).unwrap();
    let seated = seats();
    // Asked from the application's side: any seat may ask, nobody without a pass.
    let reader = pass_for("deal", "backend", "reader");
    let fields = hub.ask("deal", &reader, field::FIELDS, &Args::new()).unwrap().unwrap();
    assert_eq!(fields.len(), 1);
    assert_eq!(
        (fields[0].said.str("id"), fields[0].said.get("filled")),
        (Ok("sign"), Some(&AttrValue::Bool(false)))
    );
    let waiting = Args::new().with("waiting", AttrValue::Bool(true));
    assert_eq!(hub.ask("deal", &reader, field::FIELDS, &waiting).unwrap().unwrap().len(), 1);
    assert_eq!(hub.ask("deal", &reader, "weather", &Args::new()), Ok(None));
    assert!(matches!(hub.ask("deal", &[], field::FIELDS, &Args::new()), Err(Refusal::Door(_))));
    assert!(matches!(hub.ask("../x", &reader, field::FIELDS, &Args::new()), Err(Refusal::Room(_))));
    assert!(matches!(hub.ask("other", &reader, field::FIELDS, &Args::new()), Err(Refusal::Door(_))));
    assert!(!dir.join("other").exists());
    // A command run for a party: it fills its own field, and everyone in the room is handed the
    // change.
    let fill = Args::new().with("id", word("sign")).with("value", word("/files/sign.png"));
    let party = pass_for("deal", "signer", "party:4");
    assert_eq!(hub.run("deal", &party, field::SET_FIELD, &fill), Ok(true));
    settle(&hub, &mut room);
    assert_eq!(field::waiting(room[0].session.view().editor().view()).len(), 0);
    assert_eq!(hub.ask("deal", &reader, field::FIELDS, &waiting).unwrap().unwrap().len(), 0);
    // The actor that did it is seated no longer, and whose writing it was is kept all the same.
    assert_eq!((seats(), wrote(&hub, "deal", &reader, "signer")), (seated.clone(), 1));
    // What the seat does not allow is refused with the reason, and changes nothing.
    let other = pass_for("deal", "signer2", "party:44");
    let emptied = Args::new().with("id", word("sign")).with("value", word(""));
    assert!(
        matches!(hub.run("deal", &other, field::SET_FIELD, &emptied), Err(Refusal::Room(reason)) if reason.contains("Denied"))
    );
    let rewrite = Args::new().with("ref", word("terms")).with("text", word("given away \u{FFFC}"));
    assert!(matches!(hub.run("deal", &reader, "write-block", &rewrite), Err(Refusal::Room(_))));
    assert!(matches!(hub.run("deal", &[], "write-block", &rewrite), Err(Refusal::Door(_))));
    assert_eq!(seats(), seated);
    // With nothing to do, or needing a caret the application's side has not, a command does nothing;
    // one nobody knows, or with an argument amiss, is refused.
    let nobody = Args::new().with("id", word("nobody"));
    let owner_pass = pass_for("deal", "backend", "owner");
    assert_eq!(hub.run("deal", &owner_pass, field::REMOVE_FIELD, &nobody), Ok(false));
    assert_eq!(hub.run("deal", &owner_pass, "insert-text", &Args::new().with("text", word("x"))), Ok(false));
    assert!(matches!(hub.run("deal", &owner_pass, "fly", &Args::new()), Err(Refusal::Room(_))));
    assert!(matches!(hub.run("deal", &owner_pass, "write-block", &Args::new()), Err(Refusal::Room(_))));
    // The owner's side rewrites the block by its name: the one in the room sees it.
    assert_eq!(hub.run("deal", &owner_pass, "write-block", &rewrite), Ok(true));
    settle(&hub, &mut room);
    assert_eq!(texts(&room[0].session), ["given away \u{FFFC}"], "the field is kept");
    // Over HTTP, as the application's own side speaks.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let served = Arc::clone(&hub);
    std::thread::spawn(move || serve_api(&listener, &served));
    let ask = "/v1/docs/deal/ask";
    let (status, body) = http(address, "POST", ask, Some(&reader), r#"{"question":"fields"}"#);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["records"][0]["id"], "sign");
    assert_eq!(body["records"][0]["filled"], true);
    assert_eq!(body["records"][0]["value"], "/files/sign.png");
    let (status, body) =
        http(address, "POST", ask, Some(&reader), r#"{"question":"blocks","args":{"ref":"terms"}}"#);
    assert_eq!((status, &body["records"][0]["text"]), (200, &serde_json::json!("given away \u{FFFC}")));
    let run = "/v1/docs/deal/run";
    let emptied = r#"{"command":"set-field","args":{"id":"sign","value":""}}"#;
    assert_eq!(
        http(address, "POST", run, Some(&party), emptied),
        (200, serde_json::json!({ "changed": true }))
    );
    assert_eq!(
        http(address, "POST", run, Some(&party), emptied),
        (200, serde_json::json!({ "changed": false }))
    );
    settle(&hub, &mut room);
    assert_eq!(field::waiting(room[0].session.view().editor().view()).len(), 1);
    // What goes wrong, each with its own answer.
    let status_of = |method: &str, path: &str, pass: Option<&[u8]>, body: &str| {
        let (status, answer) = http(address, method, path, pass, body);
        assert!(answer["error"].is_string(), "{answer}");
        status
    };
    assert_eq!(status_of("POST", ask, None, r#"{"question":"fields"}"#), 401);
    let forged = r#"{"command":"set-field","args":{"id":"sign","value":"/files/forged.png"}}"#;
    assert_eq!(status_of("POST", run, Some(&other), forged), 422);
    assert_eq!(status_of("POST", ask, Some(&reader), r#"{"question":"weather"}"#), 404);
    assert_eq!(status_of("POST", "/v1/docs/deal/fly", Some(&reader), "{}"), 404);
    assert_eq!(status_of("POST", "/v2/docs/deal/ask", Some(&reader), "{}"), 404);
    assert_eq!(status_of("POST", "/v1/docs/deal/ask/more", Some(&reader), "{}"), 404);
    assert_eq!(status_of("GET", ask, Some(&reader), ""), 405);
    assert_eq!(status_of("POST", ask, Some(&reader), "not json"), 400);
    assert_eq!(status_of("POST", ask, Some(&reader), r#"["question"]"#), 400);
    assert_eq!(status_of("POST", ask, Some(&reader), "{}"), 400);
    assert_eq!(status_of("POST", run, Some(&party), r#"{"question":"fields"}"#), 400);
    assert_eq!(status_of("POST", ask, Some(&reader), r#"{"question":"fields","args":{"waiting":[1]}}"#), 400);
    assert_eq!(status_of("POST", ask, Some(&reader), r#"{"question":"fields","args":{"waiting":1.5}}"#), 400);
    assert_eq!(status_of("POST", ask, Some(&reader), r#"{"question":"fields","args":"all"}"#), 400);
    let long = format!(r#"{{"question":"fields","args":{{"x":"{}"}}}}"#, "y".repeat(33 << 20));
    // Too long to be read: refused, or the line is dropped; never taken.
    let cut = try_http(address, "POST", ask, Some(&reader), &long);
    assert!(cut.as_ref().is_none_or(|(status, _)| *status == 400), "{cut:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[allow(clippy::too_many_lines, reason = "one story, told in order")]
fn the_application_is_handed_a_document_as_a_file_over_http() {
    use std::io::{Read as _, Write as _};
    let dir = fresh("file");
    // A printer that says what it was handed: how many blocks of text the document has, and the
    // pictures sent along.
    let counting: Arc<ed_bind_server::Printer> = Arc::new(|doc, _, wanted| {
        let pictures = &wanted.pictures;
        let blocks = text_blocks(doc).len();
        let sent: Vec<String> = pictures
            .iter()
            .map(|(address, file)| format!(" {address}={}", String::from_utf8_lossy(file)))
            .collect();
        if blocks > 2 {
            Err("too many blocks to print".to_owned())
        } else {
            let kind = match wanted.kind {
                ed_bind_server::FileKind::Word => "WORD",
                ed_bind_server::FileKind::Html => "HTML",
                ed_bind_server::FileKind::Text => "TEXT",
                ed_bind_server::FileKind::Pdf => "%PDF",
            };
            let mut about: String = [("title", &wanted.title), ("author", &wanted.author)]
                .iter()
                .filter_map(|(name, said)| said.as_ref().map(|said| format!(" {name}={said}")))
                .collect();
            for (id, value) in &wanted.values {
                let _ = write!(about, " {id}:={value}");
            }
            for page in &wanted.appendix {
                let _ = write!(about, " +{page}");
            }
            Ok(format!(
                "{kind} {blocks}{}{}{about}",
                match (wanted.clean, wanted.as_before) {
                    (true, _) => " clean",
                    (false, true) => " before",
                    _ => "",
                },
                sent.concat()
            )
            .into_bytes())
        }
    });
    let hub = Arc::new(guarded(&dir).with_printer(counting));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let served = Arc::clone(&hub);
    std::thread::spawn(move || serve_api(&listener, &served));
    // The whole answer to a GET, head and body.
    let get = |path: &str, pass: Option<&[u8]>| {
        let mut stream = std::net::TcpStream::connect(address).unwrap();
        let pass = pass.map_or_else(String::new, |pass| {
            format!("Authorization: Bearer {}\r\n", String::from_utf8(pass.to_vec()).unwrap())
        });
        stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n{pass}\r\n").as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    };
    let reader = pass_for("deal", "backend", "reader");
    let file = get("/v1/docs/deal/pdf", Some(&reader));
    assert!(file.starts_with("HTTP/1.1 200 OK\r\n"), "{file}");
    assert!(
        file.contains("content-type: application/pdf\r\n") && file.contains("content-length: 6\r\n"),
        "{file}"
    );
    assert!(file.ends_with("\r\n\r\n%PDF 1"), "{file}");
    // The file is of the document as it stands: after a block is added, of two.
    let owner = pass_for("deal", "backend", "owner");
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let mut member = come_in(&hub, "deal", 0, "u1", "owner").unwrap();
    member.session.dispatch(&command("set-ref", &[("value", "first")]));
    let mut room = [member];
    settle(&hub, &mut room);
    let added = Args::new().with("after", word("first"));
    assert_eq!(hub.run("deal", &owner, "add-block", &added), Ok(true));
    assert!(get("/v1/docs/deal/pdf", Some(&reader)).ends_with("%PDF 2"));
    // Asked for as a Word file, it is one, and is called one; at the same door.
    let word_file = get("/v1/docs/deal/docx", Some(&reader));
    assert!(
        word_file.starts_with("HTTP/1.1 200 OK\r\n") && word_file.ends_with("\r\n\r\nWORD 2"),
        "{word_file}"
    );
    assert!(
        word_file.contains(
            "content-type: application/vnd.openxmlformats-officedocument.wordprocessingml.document\r\n"
        ),
        "{word_file}"
    );
    assert!(get("/v1/docs/deal/docx", None).starts_with("HTTP/1.1 401 "));
    assert!(get("/v1/docs/deal/docx/more", Some(&reader)).starts_with("HTTP/1.1 404 "));
    // As words alone and as HTML it is asked for the same way, and each is called what it is.
    for (path, kind, media) in
        [("text", "TEXT", "text/plain; charset=utf-8"), ("html", "HTML", "text/html; charset=utf-8")]
    {
        let file = get(&format!("/v1/docs/deal/{path}"), Some(&reader));
        assert!(
            file.starts_with("HTTP/1.1 200 OK\r\n") && file.ends_with(&format!("\r\n\r\n{kind} 2")),
            "{file}"
        );
        assert!(file.contains(&format!("content-type: {media}\r\n")), "{file}");
        assert!(get(&format!("/v1/docs/deal/{path}"), None).starts_with("HTTP/1.1 401 "));
    }
    // No pass, no file; a printer that cannot, says why; another path or way of asking leads nowhere.
    assert!(get("/v1/docs/deal/pdf", None).starts_with("HTTP/1.1 401 "));
    // Asked with POST, the pictures the application keeps go along, each under its address.
    let post = |body: &str| {
        let mut stream = std::net::TcpStream::connect(address).unwrap();
        let pass = String::from_utf8(reader.clone()).unwrap();
        let head = format!(
            "POST /v1/docs/deal/pdf HTTP/1.1\r\nAuthorization: Bearer {pass}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all(format!("{head}{body}").as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    };
    let sent = post(r#"{"pictures":{"/files/sign.png":"aGk=","/files/b.png":"/+8="}}"#);
    assert!(sent.starts_with("HTTP/1.1 200 ") && sent.contains("%PDF 2 /files/b.png="), "{sent}");
    assert!(sent.ends_with(" /files/sign.png=hi"), "{sent}");
    assert!(post("{}").ends_with("%PDF 2"));
    assert!(post(r#"{"clean":true}"#).ends_with("%PDF 2 clean"));
    assert!(post(r#"{"clean":false,"pictures":{"a":"aGk="}}"#).ends_with("%PDF 2 a=hi"));
    assert!(post(r#"{"clean":"yes"}"#).starts_with("HTTP/1.1 400 "));
    assert!(post(r#"{"as_before":true}"#).ends_with("%PDF 2 before"));
    assert!(post(r#"{"as_before":1}"#).starts_with("HTTP/1.1 400 "));
    // What the file is called and who wrote it go along, each a line of plain words.
    assert!(post(r#"{"title":"Lease","author":"Qanoniah"}"#).ends_with("%PDF 2 title=Lease author=Qanoniah"));
    assert!(post(r#"{"author":"عميل","title":null}"#).ends_with("%PDF 2 author=عميل"));
    assert!(post(r#"{"title":7}"#).starts_with("HTTP/1.1 400 "));
    assert!(post(r#"{"author":"two\nlines"}"#).starts_with("HTTP/1.1 400 "));
    let long = format!(r#"{{"title":"{}"}}"#, "t".repeat(501));
    assert!(post(&long).starts_with("HTTP/1.1 400 "));
    let longest = format!(r#"{{"title":"{}"}}"#, "t".repeat(500));
    assert!(post(&longest).starts_with("HTTP/1.1 200 "));
    assert!(post(r#"{"pictures":{}}"#).ends_with("%PDF 2"));
    // What to fill fields with for this file, and pages after its last.
    assert!(
        post(r#"{"values":{"buyer":"Acme","day":"2026-09-08"}}"#)
            .ends_with("%PDF 2 buyer:=Acme day:=2026-09-08")
    );
    assert!(
        post(r#"{"appendix":["/proof/1.png","/proof/2.png"],"values":null}"#)
            .ends_with("%PDF 2 +/proof/1.png +/proof/2.png")
    );
    for bad in [
        r#"{"values":["x"]}"#,
        r#"{"values":{"buyer":7}}"#,
        r#"{"appendix":"/proof/1.png"}"#,
        r#"{"appendix":[7]}"#,
    ] {
        assert!(post(bad).starts_with("HTTP/1.1 400 "), "{bad}");
    }
    let many = format!(r#"{{"appendix":[{}]}}"#, vec![r#""/p.png""#; 51].join(","));
    assert!(post(&many).starts_with("HTTP/1.1 400 "));
    for bad in [
        r#"{"pictures":{"a":"not base64!"}}"#,
        r#"{"pictures":["a"]}"#,
        r#"{"pictures":{"a":1}}"#,
        "not json",
    ] {
        assert!(post(bad).starts_with("HTTP/1.1 400 "), "{bad}");
    }
    assert_eq!(hub.run("deal", &owner, "add-block", &added), Ok(true));
    let failed = get("/v1/docs/deal/pdf", Some(&reader));
    assert!(failed.starts_with("HTTP/1.1 422 ") && failed.contains("too many blocks"), "{failed}");
    assert!(get("/v1/docs/deal/pdf/more", Some(&reader)).starts_with("HTTP/1.1 404 "));
    assert!(get("/v1/docs/deal/doc", Some(&reader)).starts_with("HTTP/1.1 405 "));
    assert_eq!(http(address, "PUT", "/v1/docs/deal/pdf", Some(&reader), "{}").0, 405);
    // A server that was given no printer says it makes no such files.
    let plain_dir = fresh("no-file");
    let plain = Arc::new(guarded(&plain_dir));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let plain_address = listener.local_addr().unwrap();
    std::thread::spawn(move || serve_api(&listener, &plain));
    let mut stream = std::net::TcpStream::connect(plain_address).unwrap();
    let pass = String::from_utf8(pass_for("deal", "backend", "reader")).unwrap();
    stream
        .write_all(
            format!("GET /v1/docs/deal/pdf HTTP/1.1\r\nAuthorization: Bearer {pass}\r\n\r\n").as_bytes(),
        )
        .unwrap();
    let mut none = String::new();
    stream.read_to_string(&mut none).unwrap();
    assert!(none.starts_with("HTTP/1.1 404 ") && none.contains("makes no files"), "{none}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&plain_dir);
}

#[test]
#[allow(clippy::too_many_lines, reason = "one story, told in order")]
fn the_application_makes_a_document_out_of_another_and_takes_one_away() {
    let dir = fresh("keep");
    let hub = Arc::new(guarded(&dir));
    // A model of a contract, written by its owner, who then leaves.
    let mut writer = come_in(&hub, "model", 0, "u1", "owner").unwrap();
    writer.session.dispatch(&typed("the model's words"));
    let mut room = [writer];
    settle(&hub, &mut room);
    let [writer] = room;
    hub.leave(&writer.seat);
    let owner = |doc: &str| pass_for(doc, "backend", "owner");
    // A contract made out of it holds its words, and is its own document from then on.
    assert_eq!(hub.copy("model", "deal-9", &owner("deal-9")), Ok(()));
    let mut signer = come_in(&hub, "deal-9", 0, "u2", "editor").unwrap();
    assert_eq!(texts(&signer.session), ["the model's words"]);
    assert!(
        signer.actor > writer.actor,
        "numbered after those who wrote the model: {} {}",
        signer.actor,
        writer.actor
    );
    signer.session.dispatch(&typed("the deal's: "));
    let mut room = [signer];
    settle(&hub, &mut room);
    let [signer] = room;
    signer.session.view().editor().view().check().unwrap();
    assert_eq!(texts(&signer.session), ["the deal's: the model's words"]);
    let model = come_in(&hub, "model", 0, "u1", "owner").unwrap();
    assert_eq!(texts(&model.session), ["the model's words"]);
    hub.leave(&model.seat);
    // Only a seat that keeps documents makes one; never over one that is stored, never out of none.
    let turned = |made: Result<(), Refusal>| match made {
        Err(Refusal::Door(reason) | Refusal::Room(reason)) => reason,
        Ok(()) => panic!("made"),
    };
    assert!(
        turned(hub.copy("model", "deal-10", &pass_for("deal-10", "u2", "editor")))
            .contains("keeps no documents")
    );
    assert!(matches!(hub.copy("model", "deal-10", &[]), Err(Refusal::Door(_))));
    assert!(
        matches!(hub.copy("model", "deal-10", &owner("model")), Err(Refusal::Door(_))),
        "a pass for the other"
    );
    assert!(!dir.join("deal-10").exists());
    assert!(turned(hub.copy("model", "deal-9", &owner("deal-9"))).contains("stored already"));
    assert!(turned(hub.copy("nothing", "deal-10", &owner("deal-10"))).contains("no such document"));
    assert!(turned(hub.copy("../model", "deal-10", &owner("deal-10"))).contains("no such document"));
    assert!(turned(hub.copy("", "deal-10", &owner("deal-10"))).contains("no such document"));
    assert!(matches!(hub.copy("model", "../x", &owner("../x")), Err(Refusal::Room(_))));
    assert!(!dir.join("nothing").exists() && !dir.join("deal-10").exists(), "asking makes nothing");
    // Taken away: not by who keeps no documents, not while anyone is in it; then for good.
    assert!(matches!(hub.remove("deal-9", &pass_for("deal-9", "u2", "editor")), Err(Refusal::Door(_))));
    assert!(matches!(hub.remove("deal-9", &[]), Err(Refusal::Door(_))));
    assert!(
        matches!(hub.remove("deal-9", &owner("deal-9")), Err(Refusal::Room(reason)) if reason.contains("people"))
    );
    hub.leave(&signer.seat);
    assert_eq!(hub.remove("deal-9", &owner("deal-9")), Ok(true));
    assert!(!dir.join("deal-9").exists());
    assert_eq!(hub.remove("deal-9", &owner("deal-9")), Ok(false));
    assert_eq!(hub.remove("never-was", &owner("never-was")), Ok(false));
    // Under the name a new document starts empty; the model is as it was.
    let fresh_one = come_in(&hub, "deal-9", 0, "u3", "owner").unwrap();
    assert_eq!(texts(&fresh_one.session), [""]);
    hub.leave(&fresh_one.seat);
    // Over HTTP.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let served = Arc::clone(&hub);
    std::thread::spawn(move || serve_api(&listener, &served));
    let made = http(address, "PUT", "/v1/docs/deal-11", Some(&owner("deal-11")), r#"{"copy_of":"model"}"#);
    assert_eq!(made, (200, serde_json::json!({ "made": true })));
    // A file written another way: read by what the server was given for it, and by nothing else.
    let old_file = r#"{"import":{"type":"doc"}}"#;
    assert_eq!(http(address, "PUT", "/v1/docs/deal-13", Some(&owner("deal-13")), old_file).0, 404);
    let reading: Arc<ed_bind_server::Reader> = Arc::new(|file: &[u8]| match file {
        br#"{"type":"doc"}"# | b"as a string" => Ok((blank().unwrap(), [("mystery".to_owned(), 2)].into())),
        _ => Err("not a file of that editor".to_owned()),
    });
    let reader_hub = Arc::new(guarded(&dir).with_reader(reading));
    let reader_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let reader_address = reader_listener.local_addr().unwrap();
    std::thread::spawn(move || serve_api(&reader_listener, &reader_hub));
    let brought = |doc: &str, pass: &[u8], body: &str| {
        http(reader_address, "PUT", &format!("/v1/docs/{doc}"), Some(pass), body)
    };
    let made = serde_json::json!({ "made": true, "left_out": { "mystery": 2 } });
    assert_eq!(brought("deal-13", &owner("deal-13"), old_file), (200, made.clone()));
    assert_eq!(brought("deal-14", &owner("deal-14"), r#"{"import":"as a string"}"#), (200, made));
    assert_eq!(brought("deal-13", &owner("deal-13"), old_file).0, 422, "stored already");
    assert_eq!(brought("deal-15", &owner("deal-15"), r#"{"import":[1]}"#).0, 422);
    // A file said as nothing is no file: the request is about what else it says.
    let both = r#"{"copy_of":"model","import":null}"#;
    assert_eq!(brought("deal-16", &owner("deal-16"), both), (200, serde_json::json!({ "made": true })));
    assert_eq!(hub.remove("deal-16", &owner("deal-16")), Ok(true));
    assert_eq!(brought("deal-15", &pass_for("deal-15", "u", "editor"), old_file).0, 401);
    assert!(dir.join("deal-13").is_dir() && dir.join("deal-14").is_dir() && !dir.join("deal-15").exists());
    for doc in ["deal-13", "deal-14"] {
        assert_eq!(hub.remove(doc, &owner(doc)), Ok(true));
    }
    let read =
        http(address, "POST", "/v1/docs/deal-11/ask", Some(&owner("deal-11")), r#"{"question":"blocks"}"#);
    assert_eq!(read.1["records"][0]["text"], "the model's words");
    // A document as an editor writes it out: handed over so, and one is made of it; any seat
    // reads it, only a keeper makes one, and what is no document is refused.
    let out =
        http(address, "GET", "/v1/docs/deal-11/snapshot", Some(&pass_for("deal-11", "u", "reader")), "");
    let written = out.1["snapshot"].as_str().expect("a snapshot in base64").to_owned();
    assert!(out.0 == 200 && written.len() > 20 && !written.contains(['-', '_']), "{out:?}");
    let of_it = format!(r#"{{"snapshot":"{written}"}}"#);
    let put = |doc: &str, pass: &[u8], body: &str| {
        http(address, "PUT", &format!("/v1/docs/{doc}"), Some(pass), body)
    };
    assert_eq!(put("deal-17", &owner("deal-17"), &of_it), (200, serde_json::json!({ "made": true })));
    let again =
        http(address, "POST", "/v1/docs/deal-17/ask", Some(&owner("deal-17")), r#"{"question":"blocks"}"#);
    assert_eq!(again.1["records"][0]["text"], "the model's words");
    assert_eq!(put("deal-17", &owner("deal-17"), &of_it).0, 422, "stored already");
    assert_eq!(put("deal-18", &pass_for("deal-18", "u", "editor"), &of_it).0, 401);
    assert_eq!(put("deal-18", &owner("deal-18"), r#"{"snapshot":"AAAA"}"#).0, 422);
    assert_eq!(put("deal-18", &owner("deal-18"), r#"{"snapshot":"not base64!"}"#).0, 400);
    assert_eq!(http(address, "GET", "/v1/docs/deal-18/snapshot", Some(&owner("deal-18")), "").0, 422);
    assert_eq!(http(address, "GET", "/v1/docs/deal-17/snapshot", None, "").0, 401);
    assert!(!dir.join("deal-18").exists());
    // A document written out another way: by what the server was given for it, and by nothing
    // else; any seat reads it so, nobody without a pass, and nothing where no document is.
    let old = |at: std::net::SocketAddr, doc: &str, pass: Option<&[u8]>| {
        http(at, "GET", &format!("/v1/docs/{doc}/old"), pass, "")
    };
    assert_eq!(old(address, "deal-17", Some(&owner("deal-17"))).0, 404);
    let writing: Arc<ed_bind_server::Writer> = Arc::new(|doc: &ed_model::Document| {
        let words: Vec<String> = text_blocks(doc).into_iter().filter_map(|block| doc.text(block)).collect();
        serde_json::json!({ "type": "doc", "words": words })
    });
    let placing: Arc<ed_bind_server::Writer> =
        Arc::new(|doc: &ed_model::Document| serde_json::json!({ "blocks": text_blocks(doc).len() }));
    let writer_hub = Arc::new(guarded(&dir).with_writer(writing).with_placer(placing));
    let writer_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let writer_address = writer_listener.local_addr().unwrap();
    std::thread::spawn(move || serve_api(&writer_listener, &writer_hub));
    let written = serde_json::json!({ "type": "doc", "words": ["the model's words"] });
    assert_eq!(old(writer_address, "deal-17", Some(&pass_for("deal-17", "u", "reader"))), (200, written));
    assert_eq!(old(writer_address, "deal-17", None).0, 401);
    assert_eq!(old(writer_address, "deal-17", Some(&owner("deal-18"))).0, 401);
    assert_eq!(old(writer_address, "deal-18", Some(&owner("deal-18"))).0, 422);
    // Where things stand on the pages of its file: told the same way, by what was given for it.
    let places = |at: std::net::SocketAddr, doc: &str, pass: Option<&[u8]>| {
        http(at, "GET", &format!("/v1/docs/{doc}/places"), pass, "")
    };
    assert_eq!(places(address, "deal-17", Some(&owner("deal-17"))).0, 404);
    let reader = pass_for("deal-17", "u", "reader");
    assert_eq!(places(writer_address, "deal-17", Some(&reader)), (200, serde_json::json!({ "blocks": 1 })));
    assert_eq!(places(writer_address, "deal-17", None).0, 401);
    assert_eq!(places(writer_address, "deal-18", Some(&owner("deal-18"))).0, 422);
    assert_eq!(hub.remove("deal-17", &owner("deal-17")), Ok(true));
    let status =
        |method: &str, path: &str, pass: Option<&[u8]>, body: &str| http(address, method, path, pass, body).0;
    assert_eq!(status("PUT", "/v1/docs/deal-11", Some(&owner("deal-11")), r#"{"copy_of":"model"}"#), 422);
    assert_eq!(status("PUT", "/v1/docs/deal-12", Some(&owner("deal-12")), "{}"), 422, "a copy of nothing");
    assert_eq!(status("PUT", "/v1/docs/deal-12", Some(&owner("deal-12")), r#"{"copy_of":"nothing"}"#), 422);
    assert!(!dir.join("deal-12").exists());
    assert_eq!(status("PUT", "/v1/docs/deal-12", Some(&owner("deal-12")), "not json"), 422);
    assert_eq!(status("PUT", "/v1/docs/deal-12", None, r#"{"copy_of":"model"}"#), 401);
    assert_eq!(
        status(
            "PUT",
            "/v1/docs/deal-12",
            Some(&pass_for("deal-12", "u", "reader")),
            r#"{"copy_of":"model"}"#
        ),
        401
    );
    assert_eq!(status("DELETE", "/v1/docs/deal-11", Some(&pass_for("deal-11", "u", "editor")), ""), 401);
    assert_eq!(
        http(address, "DELETE", "/v1/docs/deal-11", Some(&owner("deal-11")), ""),
        (200, serde_json::json!({ "removed": true }))
    );
    assert_eq!(
        http(address, "DELETE", "/v1/docs/deal-11", Some(&owner("deal-11")), ""),
        (200, serde_json::json!({ "removed": false }))
    );
    // How a document stands: nothing stored under a name, then the model with its commits and
    // whoever is in its room; asking makes nothing, and needs a pass.
    let reader = |doc: &str| pass_for(doc, "backend", "reader");
    assert_eq!(
        hub.info("deal-11", &reader("deal-11")),
        Ok(ed_bind_server::Info { epoch: 0, stored: false, seq: 0, people: vec![], writers: vec![] })
    );
    assert!(!dir.join("deal-11").exists());
    let before = hub.info("model", &reader("model")).unwrap();
    assert!(before.stored && before.seq > 0 && before.people.is_empty(), "{before:?}");
    let mut inside = come_in(&hub, "model", 0, "u9", "editor").unwrap();
    inside.session.dispatch(&typed("more"));
    let mut room = [inside];
    settle(&hub, &mut room);
    let after = hub.info("model", &reader("model")).unwrap();
    assert_eq!(
        (after.seq, after.people.clone()),
        (before.seq + 1, vec![("u9".to_owned(), "editor".to_owned())])
    );
    assert!(matches!(hub.info("model", &[]), Err(Refusal::Door(_))));
    assert!(matches!(hub.info("../model", &reader("../model")), Err(Refusal::Room(_))));
    let told = http(address, "GET", "/v1/docs/model", Some(&reader("model")), "");
    assert_eq!(
        told,
        (
            200,
            serde_json::json!({
                "stored": true,
                "seq": after.seq,
                "people": [{ "who": "u9", "seat": "editor" }],
                // Everyone who wrote in it, by the number their writing carries: not one who
                // came in and wrote nothing.
                "writers": [{ "actor": 100, "who": "u1" }, { "actor": 102, "who": "u9" }],
            })
        )
    );
    assert_eq!(after.writers.last(), Some(&(102, "u9".to_owned())));
    assert_eq!(http(address, "GET", "/v1/docs/deal-11", Some(&reader("deal-11")), "").1["stored"], false);
    assert_eq!(status("GET", "/v1/docs/model", None, ""), 401);
    assert_eq!(status("PATCH", "/v1/docs/model", Some(&reader("model")), ""), 404);
    // The documents stored, for a pass made out for all of them in a seat that keeps documents.
    let all = pass_for("*", "backend", "owner");
    assert_eq!(hub.list(&all), Ok(vec!["deal-9".to_owned(), "model".to_owned()]));
    assert!(matches!(hub.list(&pass_for("*", "backend", "editor")), Err(Refusal::Door(_))));
    assert!(matches!(hub.list(&owner("model")), Err(Refusal::Door(_))), "a pass for one document");
    assert!(matches!(hub.list(&[]), Err(Refusal::Door(_))));
    assert!(matches!(hub.info("model", &all), Err(Refusal::Door(_))), "a pass for all opens none");
    assert!(come_in(&hub, "model", 0, "u1", "owner").is_ok() && hub.join("model", 0, &all).is_err());
    std::fs::write(dir.join("a file"), "no document").unwrap();
    assert_eq!(
        http(address, "GET", "/v1/docs", Some(&all), ""),
        (200, serde_json::json!({ "documents": ["deal-9", "model"] }))
    );
    assert_eq!(status("GET", "/v1/docs", Some(&owner("model")), ""), 401);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[allow(clippy::too_many_lines, reason = "one story, told in order")]
fn the_application_saves_versions_of_a_document_and_goes_back_to_one() {
    let dir = fresh("versions");
    let counting: Arc<ed_bind_server::Printer> = Arc::new(|doc, _, _| {
        Ok(text_blocks(doc)
            .iter()
            .map(|block| doc.text(*block).unwrap())
            .collect::<Vec<_>>()
            .join("|")
            .into_bytes())
    });
    let hub = Arc::new(guarded(&dir).with_printer(counting));
    let owner = pass_for("deal", "backend", "owner");
    let reader = pass_for("deal", "backend", "reader");
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    // The owner writes, in the room; the application saves what stands as the first draft.
    let mut member = come_in(&hub, "deal", 0, "u1", "owner").unwrap();
    member.session.dispatch(&typed("first draft"));
    member.session.dispatch(&command("set-ref", &[("value", "body")]));
    let mut room = [member];
    settle(&hub, &mut room);
    assert_eq!(hub.versions("deal", &reader), Ok(vec![]));
    let first = hub.save("deal", &reader, Some("first draft")).unwrap().unwrap();
    assert_eq!((first.name.as_deref(), first.time), (Some("first draft"), NOW));
    // Saved under no name: only if the document reads otherwise than its last version.
    assert_eq!(hub.save("deal", &owner, None), Ok(None));
    let rewrite = Args::new().with("ref", word("body")).with("text", word("second draft"));
    assert_eq!(hub.run("deal", &owner, "write-block", &rewrite), Ok(true));
    let second = hub.save("deal", &owner, None).unwrap().unwrap();
    assert!(second.seq > first.seq && second.name.is_none());
    assert_eq!(hub.versions("deal", &reader), Ok(vec![first.clone(), second.clone()]));
    // The file of a version is of the document as it was then; of none, as it is now.
    let file = |version: Option<u64>| {
        String::from_utf8(
            hub.print_at("deal", &reader, version, &ed_bind_server::Wanted::default()).unwrap().unwrap(),
        )
        .unwrap()
    };
    assert_eq!(
        (file(Some(first.seq)), file(Some(second.seq)), file(None)),
        ("first draft".to_owned(), "second draft".to_owned(), "second draft".to_owned())
    );
    assert!(
        matches!(hub.print_at("deal", &reader, Some(9_999), &ed_bind_server::Wanted::default()), Err(Refusal::Room(reason)) if reason.contains("no such version"))
    );
    // Back to the first: the one in the room sees the old words; it is writing like any other, so a
    // reader cannot, and going back to where the document is changes nothing.
    assert!(matches!(hub.restore("deal", &reader, first.seq), Err(Refusal::Room(_))));
    assert!(matches!(hub.restore("deal", &[], first.seq), Err(Refusal::Door(_))));
    assert!(matches!(hub.restore("deal", &[], 9_999), Err(Refusal::Door(_))), "the door speaks first");
    assert!(
        matches!(hub.restore("deal", &owner, 9_999), Err(Refusal::Room(reason)) if reason.contains("no such version"))
    );
    assert_eq!(hub.restore("deal", &owner, first.seq), Ok(true));
    settle(&hub, &mut room);
    assert_eq!(texts(&room[0].session), ["first draft"]);
    assert_eq!(paragraph_named(&room[0].session), "first draft", "the block keeps its name");
    assert_eq!(hub.restore("deal", &owner, first.seq), Ok(false));
    assert_eq!(hub.restore("deal", &owner, second.seq), Ok(true));
    settle(&hub, &mut room);
    assert_eq!(texts(&room[0].session), ["second draft"]);
    // Names that are no names; no pass; and the versions are kept when the server starts again.
    for bad in ["", "two\nlines", &"x".repeat(257)] {
        assert!(matches!(hub.save("deal", &owner, Some(bad)), Err(Refusal::Room(_))), "{bad:?}");
    }
    assert!(matches!(hub.save("deal", &[], Some("x")), Err(Refusal::Door(_))));
    assert!(matches!(hub.versions("deal", &[]), Err(Refusal::Door(_))));
    // Over HTTP.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let served = Arc::clone(&hub);
    std::thread::spawn(move || serve_api(&listener, &served));
    let versions = "/v1/docs/deal/versions";
    let (status, listed) = http(address, "GET", versions, Some(&reader), "");
    assert_eq!((status, listed["versions"].as_array().map(Vec::len)), (200, Some(2)));
    assert_eq!(
        listed["versions"][0],
        serde_json::json!({ "seq": first.seq, "name": "first draft", "time": NOW })
    );
    assert_eq!(listed["versions"][1]["name"], serde_json::Value::Null);
    let (status, saved) = http(address, "POST", versions, Some(&owner), r#"{"name":"sent out"}"#);
    assert_eq!((status, &saved["saved"]["name"]), (200, &serde_json::json!("sent out")));
    assert_eq!(
        http(address, "POST", versions, Some(&owner), "{}"),
        (200, serde_json::json!({ "saved": null }))
    );
    let back = format!(r#"{{"seq":{}}}"#, first.seq);
    assert_eq!(
        http(address, "POST", "/v1/docs/deal/restore", Some(&owner), &back),
        (200, serde_json::json!({ "changed": true }))
    );
    assert_eq!(
        http(
            address,
            "POST",
            "/v1/docs/deal/restore",
            Some(&reader),
            &format!(r#"{{"seq":{}}}"#, second.seq)
        )
        .0,
        422
    );
    assert_eq!(http(address, "POST", "/v1/docs/deal/restore", Some(&owner), "{}").0, 400);
    assert_eq!(http(address, "POST", "/v1/docs/deal/restore", Some(&owner), r#"{"seq":"1"}"#).0, 400);
    assert_eq!(http(address, "GET", versions, None, "").0, 401);
    let get = |path: &str| {
        use std::io::{Read as _, Write as _};
        let mut stream = std::net::TcpStream::connect(address).unwrap();
        let pass = String::from_utf8(reader.clone()).unwrap();
        stream
            .write_all(format!("GET {path} HTTP/1.1\r\nAuthorization: Bearer {pass}\r\n\r\n").as_bytes())
            .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    };
    assert!(get(&format!("/v1/docs/deal/pdf?version={}", second.seq)).ends_with("\r\n\r\nsecond draft"));
    assert!(get("/v1/docs/deal/pdf").ends_with("\r\n\r\nfirst draft"));
    assert!(get("/v1/docs/deal/pdf?version=x").starts_with("HTTP/1.1 400 "));
    assert!(get("/v1/docs/deal/pdf?page=1").starts_with("HTTP/1.1 400 "));
    assert!(get("/v1/docs/deal/pdf?version=9999").starts_with("HTTP/1.1 422 "));
    // Whoever is in the room lists the versions, saves one by a name and is handed one: what an
    // editor compares its document with or goes back to.
    let long = |all: &[u32], at: usize| u64::from(all[at]) | u64::from(all[at + 1]) << 32;
    let mut seat = None;
    assert!(refusal(&hub.handle(&mut seat, &7u32.to_le_bytes()).unwrap()).contains("not in a room"));
    hub.handle(&mut seat, &hello_with("deal", 0, &pass_for("deal", "u7", "reader"))).unwrap();
    let listed = words(&hub.handle(&mut seat, &7u32.to_le_bytes()).unwrap());
    assert_eq!((listed[0], listed[1], long(&listed, 2), long(&listed, 4)), (7, 3, first.seq, NOW));
    let mut save = 9u32.to_le_bytes().to_vec();
    save.extend(padded("by a reader".as_bytes()));
    assert_eq!(words(&hub.handle(&mut seat, &save).unwrap())[..2], [7, 4]);
    let mut nameless = 9u32.to_le_bytes().to_vec();
    nameless.extend(padded(b""));
    assert!(refusal(&hub.handle(&mut seat, &nameless).unwrap()).contains("name"));
    let mut ask = 8u32.to_le_bytes().to_vec();
    ask.extend(second.seq.to_le_bytes());
    let handed = hub.handle(&mut seat, &ask).unwrap();
    let all = words(&handed);
    assert_eq!((all[0], long(&all, 1)), (8, second.seq));
    let old = ed_model::Document::from_snapshot(&handed[16..16 + all[3] as usize]).unwrap();
    assert_eq!(
        text_blocks(&old).iter().map(|block| old.text(*block).unwrap()).collect::<Vec<_>>(),
        ["second draft"]
    );
    let mut none = 8u32.to_le_bytes().to_vec();
    none.extend(9_999u64.to_le_bytes());
    assert!(refusal(&hub.handle(&mut seat, &none).unwrap()).contains("no such version"));
    assert!(refusal(&hub.handle(&mut seat, &8u32.to_le_bytes()).unwrap()).contains("cannot be read"));
    hub.leave(seat.as_ref().unwrap());
    drop(room);
    drop(hub);
    let again = guarded(&dir);
    let kept = again.versions("deal", &reader).unwrap();
    assert_eq!(
        kept.iter().map(|saved| saved.name.clone()).collect::<Vec<_>>(),
        [Some("first draft".to_owned()), None, Some("sent out".to_owned()), Some("by a reader".to_owned())]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The text of the block the application calls `body`, as an editor's document has it.
fn paragraph_named(session: &Session) -> String {
    let doc = session.view().editor().view();
    let block = ed_product_clm::paragraph::find(doc, "body").unwrap();
    doc.text(block).unwrap()
}

#[test]
fn whoever_listens_is_told_when_a_document_changes() {
    let dir = fresh("heard");
    let news: Arc<std::sync::Mutex<Vec<(String, u64)>>> = Arc::default();
    let kept = Arc::clone(&news);
    let hub =
        guarded(&dir).with_heard(Arc::new(move |doc, seq| kept.lock().unwrap().push((doc.to_owned(), seq))));
    let told = || std::mem::take(&mut *news.lock().unwrap());
    // Coming in changes nothing; what is written is told, with the number of its commit.
    let mut owner = come_in(&hub, "deal", 0, "u1", "owner").unwrap();
    let mut reader = come_in(&hub, "deal", 0, "u2", "reader").unwrap();
    assert_eq!(told(), []);
    owner.session.dispatch(&typed("a"));
    owner.session.dispatch(&command("set-ref", &[("value", "body")]));
    let mut room = [owner, reader];
    settle(&hub, &mut room);
    assert_eq!(told(), [("deal".to_owned(), 1), ("deal".to_owned(), 2)]);
    // What is refused changed nothing, and is not told; nor is where someone's caret is.
    [owner, reader] = room;
    reader.session.dispatch(&typed("no"));
    let mut room = [owner, reader];
    settle(&hub, &mut room);
    assert_eq!(hub.tell(&room[0].seat, b"here"), Ok(()));
    assert_eq!(told(), []);
    // What the application's own side writes is told too; what it only asks, saves or does not
    // change is not.
    let pass = pass_for("deal", "backend", "owner");
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    let rewrite = Args::new().with("ref", word("body")).with("text", word("b"));
    assert_eq!(hub.run("deal", &pass, "write-block", &rewrite), Ok(true));
    assert_eq!(told(), [("deal".to_owned(), 4)]);
    assert_eq!(hub.run("deal", &pass, "write-block", &rewrite), Ok(false));
    assert!(
        hub.ask("deal", &pass, "blocks", &Args::new()).is_ok() && hub.save("deal", &pass, Some("v")).is_ok()
    );
    assert_eq!(told(), []);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn earlier_room_passes_expire_when_access_changes_and_removed_tabs_lose_their_seat() {
    let dir = fresh("access-change");
    let hub = guarded(&dir);
    let keeper = pass_for("deal", "app", "owner");
    let editor = pass_for("deal", "ann", "editor");
    let (ann, _) = hub.join("deal", 0, &editor).unwrap();
    let (ben, _) = hub.join("deal", 0, &pass_for("deal", "ben", "editor")).unwrap();
    assert!(hub.restrict("deal", &editor, Some("ann"), false).is_err());
    assert_eq!(hub.restrict("deal", &keeper, Some("ann"), false), Ok(1));
    assert!(hub.join("deal", 0, &editor).is_err());
    let info = hub.info("deal", &keeper).unwrap();
    assert_eq!(info.people, vec![("ann".into(), "reader".into()), ("ben".into(), "editor".into())]);
    let reader = pass::write_room(
        SECRET,
        &Pass { doc: "deal".into(), who: "ann".into(), seat: "reader".into(), expires: NOW + 60 },
        info.epoch,
    )
    .unwrap();
    let (other, _) = hub.join("deal", 0, reader.as_bytes()).unwrap();
    assert_eq!(hub.restrict("deal", &keeper, Some("ann"), true), Ok(2));
    assert_eq!(hub.info("deal", &keeper).unwrap().people, vec![("ben".into(), "editor".into())]);
    assert!(hub.join("deal", 0, reader.as_bytes()).is_err());
    assert!(hub.tell(&other, &[]).is_err());
    assert!(hub.submit(&ann, &[]).is_err());
    assert!(hub.tell(&ben, &[]).is_ok());
    hub.leave(&ann);
    hub.leave(&other);
    hub.leave(&ben);
    drop(hub);
    let hub = guarded(&dir);
    assert!(hub.join("deal", 0, &editor).is_err());
    assert!(hub.join("deal", 0, reader.as_bytes()).is_err());
    hub.remove("deal", &keeper).unwrap();
    assert!(hub.join("deal", 0, &editor).is_err());
    assert!(!hub.info("deal", &keeper).unwrap().stored);
    assert!(hub.info("deal", reader.as_bytes()).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_room_rebuilt_from_an_edited_snapshot_allocates_new_writers() {
    let dir = fresh("take-actors");
    let owner = |doc: &str| pass_for(doc, "backend", "owner");
    let hub = guarded(&dir);
    let mut author = come_in(&hub, "source", 0, "sam", "editor").unwrap();
    author.session.dispatch(&typed("نسخة أولى"));
    settle(&hub, std::slice::from_mut(&mut author));
    let snapshot = hub.snapshot("source", &owner("source")).unwrap();
    hub.take("recovered", &owner("recovered"), &snapshot).unwrap();
    hub.take("copy", &owner("copy"), &snapshot).unwrap();
    hub.leave(&author.seat);
    drop(hub);
    let hub = guarded(&dir);
    let mut peer = come_in(&hub, "recovered", 0, "other", "editor").unwrap();
    assert!(peer.actor > author.actor, "an imported text run still owns its writer id");
    peer.session.dispatch(&typed("More "));
    settle(&hub, std::slice::from_mut(&mut peer));
    assert_eq!(texts(&peer.session), ["More نسخة أولى"]);
    let add = Args::new().with("text", AttrValue::Str(Arc::from("edited")));
    assert_eq!(hub.run("copy", &owner("copy"), "add-block", &add), Ok(true));
    let copied = come_in(&hub, "copy", 0, "another", "editor").unwrap();
    assert!(copied.actor > peer.actor);
    assert_eq!(texts(&copied.session), ["نسخة أولى", "edited"]);
    hub.leave(&peer.seat);
    hub.leave(&copied.seat);
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
}
