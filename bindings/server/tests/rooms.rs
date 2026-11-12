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

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ed_bind_server::{FIRST_USER, Hub, Seat, seed, serve};
use ed_bind_wasm::Session;
use ed_product_clm::{blank, plugins};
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
    let (seat, welcome) = hub.join(doc, 0).unwrap();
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
        let waiting: Vec<Vec<u8>> = member.seat.inbox.try_iter().collect();
        for message in waiting {
            apply(&mut member.session, &message);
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
        assert!(hub.join(name, 0).is_err(), "{name:?}");
    }
    assert!(hub.join("ok", 1).is_err(), "the founder's number is no user's");
    assert!(hub.join("ok", 2).is_err());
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
    ben_socket.send(tungstenite::Message::Binary(vec![7u8, 0, 0, 0].into())).unwrap();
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
