//! The server of documents written by several people at once: one room per document, where every
//! transaction is put in order, stored, and handed on to everyone in the room.
//!
//! Messages are 32-bit little-endian words; a run of bytes is its length, the bytes, zeros to a whole
//! word. From a client: `1, document name, actor (two words, low first; 0 for a new one), pass` to come
//! in — the pass may be left out where the server has no door — then `2, transaction` for each change.
//! After its connection was cut a client comes back with `4, document name, actor, pass, the number of
//! the last commit it has`. To a client: `1, actor, first counter, sequence number (two words each),
//! snapshot, seat` on coming in; `2, count, commit...` for what everyone must apply; `3, reason` when
//! something asked for is refused; on coming back `4, seat, the last transaction of the actor's the
//! server has taken (two words)` and then either `0, count, commit...` — what was missed — or `1,
//! sequence number, snapshot` when that is no longer kept commit by commit.
//!
//! Where each one's caret is goes round the room without being stored or put in order: a client says
//! `5, where` (bytes the server does not read) and the others are told `5, actor (two words), who,
//! where` — also those who come in later, told where everyone last was; when someone leaves the others
//! are told `6, actor (two words)`.
//!
//! Saved versions, for whoever is in the room: `7` asks for their list and is answered `7, count`,
//! then for each its sequence number and its time (two words each) and its name (empty for none); `9,
//! name` saves the document as it stands under a name and is answered the same list; `8, sequence
//! number` asks for one and is answered `8, sequence number, snapshot` — what an editor compares its
//! document with, or goes back to.

mod api;
pub mod pass;
mod serve;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use ed_api::{Args, CommitRepair, Name, Plugin, Registry, Told};
use ed_base::ActorId;
use ed_engine::{Editor, Ran, Replica};
use ed_model::{AllowAll, Document, Op, Policy, Txn};
use ed_sync::{FileStore, Sequencer};

pub use api::{record, serve_api, wanted_of};
pub use serve::{LONGEST_MESSAGE, Pace, serve};

/// The actor whose ids the server's own repairs are made of. No user is given this number.
pub const REPAIRER: u64 = 2;
/// The first actor number a user is given.
pub const FIRST_USER: u64 = 100;

const HELLO: u32 = 1;
const TXN: u32 = 2;
const WELCOME: u32 = 1;
const COMMITS: u32 = 2;
const REFUSED: u32 = 3;
const BACK: u32 = 4;
const WHERE: u32 = 5;
const GONE: u32 = 6;
const VERSIONS: u32 = 7;
const VERSION: u32 = 8;
const SAVE: u32 = 9;
/// To a connection: the seat it holds from now on.
const SEAT: u32 = 10;
/// A connection removed by the application must not automatically rejoin.
const REVOKED: u32 = 11;
/// The longest a client's word about where it is may be, in bytes.
const LONGEST_WHERE: usize = 64;
/// A room found empty and unasked for by this many sweeps in a row is closed.
const QUIET: u32 = 2;

struct In<'a>(&'a [u8]);

impl<'a> In<'a> {
    fn word(&mut self) -> Option<u32> {
        let (head, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        Some(u32::from_le_bytes(*head))
    }

    fn long(&mut self) -> Option<u64> {
        let (low, high) = (self.word()?, self.word()?);
        Some(u64::from(low) | u64::from(high) << 32)
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = usize::try_from(self.word()?).ok()?;
        let padded = len.div_ceil(4).checked_mul(4)?;
        let (data, rest) = self.0.split_at_checked(padded)?;
        self.0 = rest;
        data.get(..len)
    }
}

#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn word(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn long(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.word(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
        self.0.extend_from_slice(bytes);
        while !self.0.len().is_multiple_of(4) {
            self.0.push(0);
        }
    }
}

fn refused(reason: &str) -> Vec<u8> {
    let mut out = Out::default();
    out.word(REFUSED);
    out.bytes(reason.as_bytes());
    out.0
}

/// Why the application's own request was not done.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// Turned away at the door: no pass, or not a good one.
    Door(String),
    /// Let in, but what was asked could not be done.
    Room(String),
}

/// A saved version of a document: the commit it was cut after, its name if it has one, and when it
/// was saved, in seconds of Unix time (nothing on a server without a door, which has no clock).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Saved {
    pub seq: u64,
    pub name: Option<String>,
    pub time: u64,
}

/// How a document stands: see [`Hub::info`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Info {
    /// The access generation a newly issued room pass must name.
    pub epoch: u64,
    pub stored: bool,
    pub seq: u64,
    /// Who is in the room: each as the application named them, and their seat.
    pub people: Vec<(String, String)>,
    /// Everyone whose writing is in the document, from the pages or by a command run for them: the number their writing carries
    /// (what a difference between versions tells as `actor`) and who the application said they are.
    pub writers: Vec<(u64, String)>,
}

/// One piece of work the application has done on a document.
enum Work<'a> {
    Command(&'a str, &'a Args),
    Restore(&'a Document),
}

/// The door of every room: who is let in, and what each seat lets its holder do. A hub without a door
/// lets everyone in to do everything, which is for trying things out only.
#[derive(Clone, Debug)]
pub struct Door {
    /// What the application signs passes with (see [`pass`]).
    pub secret: Vec<u8>,
    /// Secrets passes may still be signed with, while the application moves from one to another:
    /// a pass under any of them is as good as one under the first.
    pub older: Vec<Vec<u8>>,
    /// The time now, in seconds of Unix time.
    pub now: fn() -> u64,
    /// Whether there is a seat of this name.
    pub known: fn(&str) -> bool,
    /// Whether the holder of a seat may apply an operation.
    pub allows: fn(&str, ActorId, &Op, &Document) -> bool,
    /// Whether the holder of a seat may make a document out of another, and take a document away.
    pub keeps: fn(&str) -> bool,
}

/// What makes a document into a file — a PDF, a Word file — for a server that was given one: it is
/// handed the document, the plugins' registry, and how the application wants the file — the pictures
/// it sent along, each by the address the document names it with — and says why if it cannot.
pub type Printer = dyn Fn(&Document, &Registry, &Wanted) -> Result<Vec<u8>, String> + Send + Sync;

/// What reads a document written some other way — an older editor's file — for a server that was
/// given one: the document, and what of the file had no place in it, each kind with how often it was
/// met; or why the file cannot be read.
pub type Reader = dyn Fn(&[u8]) -> Result<(Document, BTreeMap<String, usize>), String> + Send + Sync;

/// What writes a document out some other way — as an older editor stored its documents, in JSON —
/// for a server that was given one: for what of the application still reads documents so.
pub type Writer = dyn Fn(&Document) -> serde_json::Value + Send + Sync;

/// What is told when a document changes: its name and the number of its new last commit. Called
/// with the room held: it must hand the news on and return at once.
pub type Heard = dyn Fn(&str, u64) + Send + Sync;

/// Pictures by the addresses a document names them with: their files' bytes.
pub type Pictures = BTreeMap<String, Vec<u8>>;

/// What kind of file is made of a document.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FileKind {
    /// Its pages, as they are printed.
    #[default]
    Pdf,
    /// Its text and tables, for Word to set and its reader to go on writing in.
    Word,
    /// Its text with its looks, lists and tables as HTML: what goes into an e-mail or a page.
    Html,
    /// Its words alone, a block a line: what a search or a reader of text is given.
    Text,
}

impl FileKind {
    /// What the file is called when it is sent.
    pub fn media(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Word => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Self::Html => "text/html; charset=utf-8",
            Self::Text => "text/plain; charset=utf-8",
        }
    }
}

/// How the application wants a file made.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Wanted {
    pub kind: FileKind,
    /// The pictures the application keeps for the document, sent along.
    pub pictures: Pictures,
    /// Without what only helps whoever fills the document in — the colours that mark its fields:
    /// the file that is signed and kept.
    pub clean: bool,
    /// As the document read before its open suggestions: what they would write left out and what
    /// they would take out kept, until they are answered. The file that is signed and kept is so too.
    pub as_before: bool,
    /// What the file is called and who wrote it, for a reader's window and a search of files.
    pub title: Option<String>,
    pub author: Option<String>,
    /// The address of a picture set behind every page of the file — a letterhead — and of one
    /// that is a page of its own before the first: a cover. Each as large as the sheet.
    pub backdrop: Option<String>,
    pub cover: Option<String>,
    /// Pictures that are each a page of their own after the last: what the application adds to
    /// the file it keeps — who signed, and how that is checked.
    pub appendix: Vec<String>,
    /// What to fill fields with for this file alone, each by the field's name for the
    /// application: the document itself is not changed.
    pub values: BTreeMap<String, String>,
}

/// Who each actor of a document is and the seat they hold: what the door's rule is asked with.
type Seated = Arc<Mutex<BTreeMap<u64, (String, String)>>>;

/// The policy of one room: each actor does what their seat allows; an actor nobody seated, nothing.
struct Gate {
    allows: fn(&str, ActorId, &Op, &Document) -> bool,
    seated: Seated,
}

impl Policy for Gate {
    fn allows(&self, actor: ActorId, op: &Op, state: &Document) -> bool {
        let seat = locked(&self.seated).get(&actor.get()).map(|(_, seat)| seat.clone());
        seat.is_some_and(|seat| (self.allows)(&seat, actor, op, state))
    }
}

/// One connection in a room.
struct Peer {
    revoked: Arc<AtomicBool>,
    /// The actor it writes as.
    actor: u64,
    /// Who that is, as the application names them; nothing where the server has no door.
    who: String,
    /// Where what the connection must be told is sent.
    sender: Sender<Vec<u8>>,
    /// Where its caret last was, as it said; nothing until it says.
    at: Vec<u8>,
}

impl Peer {
    /// The message that tells the others where this one is.
    fn whereabouts(&self) -> Vec<u8> {
        let mut out = Out::default();
        out.word(WHERE);
        out.long(self.actor);
        out.bytes(self.who.as_bytes());
        out.bytes(&self.at);
        out.0
    }
}

/// Everyone writing one document, and the document's log.
struct Room {
    epoch: u64,
    sequencer: Sequencer,
    /// Each one in the room: the actor they write as and where what they must apply is sent.
    peers: BTreeMap<u64, Peer>,
    next_peer: u64,
    next_actor: u64,
    actors: PathBuf,
    seated: Seated,
    seats: PathBuf,
    /// Everyone whose writing is in the document, by the actor it carries: kept though the
    /// actor's seat is given up, for a difference between versions tells whose writing it was.
    wrote: BTreeMap<u64, String>,
    writers: PathBuf,
}

impl Room {
    /// A new actor number, never given before for this document, also across restarts.
    fn actor(&mut self) -> Result<u64, String> {
        let actor = self.next_actor;
        if ActorId::new(actor).is_derived() {
            return Err("no actor numbers left".to_owned());
        }
        let next = actor.checked_add(1).ok_or("no actor numbers left")?;
        std::fs::write(&self.actors, next.to_le_bytes()).map_err(|error| error.to_string())?;
        self.next_actor = next;
        Ok(actor)
    }

    /// Keep who an actor is, once something they wrote is in the document: a line each, stored.
    fn wrote(&mut self, actor: u64, who: &str) {
        if self.wrote.contains_key(&actor) {
            return;
        }
        self.wrote.insert(actor, who.to_owned());
        let lines: Vec<String> = self.wrote.iter().map(|(actor, who)| format!("{actor}\t{who}\n")).collect();
        // Not stored, it is told until a restart and learnt again at the actor's next writing.
        if std::fs::write(&self.writers, lines.concat()).is_err() {
            self.wrote.remove(&actor);
        }
    }

    /// Seat an actor, for now and for after a restart: one line an actor — number, who, seat. No seat
    /// takes the actor's away: the number was used for one piece of work and is never used again.
    fn seat(&mut self, actor: u64, who: &str, seat: Option<&str>) -> Result<(), String> {
        let mut seated = locked(&self.seated);
        let before = match seat {
            Some(seat) => seated.insert(actor, (who.to_owned(), seat.to_owned())),
            None => seated.remove(&actor),
        };
        let lines: Vec<String> =
            seated.iter().map(|(actor, (who, seat))| format!("{actor}\t{who}\t{seat}\n")).collect();
        if let Err(error) = std::fs::write(&self.seats, lines.concat()) {
            // Not stored, not seated: after a restart the actor would hold a seat nobody knows of.
            match before {
                Some(before) => seated.insert(actor, before),
                None => seated.remove(&actor),
            };
            return Err(error.to_string());
        }
        Ok(())
    }
}

/// The actors seated in a document, as [`Room::seat`] stores them. Lines that cannot be read seat
/// nobody.
fn stored_seats(path: &std::path::Path) -> BTreeMap<u64, (String, String)> {
    let stored = std::fs::read_to_string(path).unwrap_or_default();
    let line = |line: &str| {
        let mut parts = line.splitn(3, '\t');
        let (actor, who, seat) = (parts.next()?, parts.next()?, parts.next()?);
        Some((actor.parse().ok()?, (who.to_owned(), seat.to_owned())))
    };
    stored.lines().filter_map(line).collect()
}

/// One connection's place in a room.
#[derive(Debug)]
pub struct Seat {
    revoked: Arc<AtomicBool>,
    doc: String,
    peer: u64,
    /// What the server has for this connection since it last looked.
    pub inbox: Receiver<Vec<u8>>,
}

/// Every room of one server, and where their documents are kept.
pub struct Hub {
    dir: PathBuf,
    registry: Arc<Registry>,
    blank: Document,
    door: Option<Door>,
    printer: Option<Arc<Printer>>,
    reader: Option<Arc<Reader>>,
    writer: Option<Arc<Writer>>,
    placer: Option<Arc<Writer>>,
    heard: Option<Arc<Heard>>,
    rooms: Mutex<BTreeMap<String, Open>>,
}

/// An open room, and how many sweeps in a row found it empty and unasked for.
type Open = (Arc<Mutex<Room>>, u32);

impl core::fmt::Debug for Hub {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Hub").field("dir", &self.dir).finish_non_exhaustive()
    }
}

/// A name a document can be kept under: letters, digits, `-` and `_`, not too long.
fn named(doc: &str) -> bool {
    let ok = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !doc.is_empty() && doc.len() <= 64 && doc.chars().all(ok)
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Put a document that was made elsewhere — brought over from an older editor — under a name in a
/// directory of documents, so that a hub opened on the directory serves it. Refused if anything is
/// stored under the name already. The room reserves every existing writer's ids when
/// it opens the checkpoint, including those in an edited snapshot.
pub fn seed(dir: &std::path::Path, doc: &str, document: Document) -> Result<(), String> {
    if !named(doc) {
        return Err("a document's name is letters, digits, - and _".to_owned());
    }
    let place = dir.join(doc);
    if place.exists() {
        return Err(format!("{doc} is stored already"));
    }
    let store = FileStore::open(&place).map_err(|error| error.to_string())?;
    let mut sequencer = Sequencer::new(document, Arc::new(AllowAll))
        .with_store(Box::new(store))
        .map_err(|error| error.to_string())?;
    sequencer.checkpoint().map_err(|error| error.to_string())
}

impl Hub {
    /// `dir` holds one directory per document; `blank` is what a document nobody wrote yet starts as.
    pub fn new(dir: PathBuf, plugins: &[Arc<dyn Plugin>], blank: Document) -> Result<Self, String> {
        let registry = Registry::build(plugins).map_err(|error| format!("{error:?}"))?;
        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        Ok(Self {
            dir,
            registry: Arc::new(registry),
            blank,
            door: None,
            printer: None,
            reader: None,
            writer: None,
            placer: None,
            heard: None,
            rooms: Mutex::new(BTreeMap::new()),
        })
    }

    /// Tell this whenever a document changes: for the application to be told, so that it need not
    /// ask.
    #[must_use]
    pub fn with_heard(mut self, heard: Arc<Heard>) -> Self {
        self.heard = Some(heard);
        self
    }

    /// Make documents into files to print with this, when the application asks for one.
    #[must_use]
    pub fn with_printer(mut self, printer: Arc<Printer>) -> Self {
        self.printer = Some(printer);
        self
    }

    /// Read documents written some other way with this, when the application sends one.
    #[must_use]
    pub fn with_reader(mut self, reader: Arc<Reader>) -> Self {
        self.reader = Some(reader);
        self
    }

    /// Write documents out some other way with this, when the application asks for one so.
    #[must_use]
    pub fn with_writer(mut self, writer: Arc<Writer>) -> Self {
        self.writer = Some(writer);
        self
    }

    /// Give the server what tells where things stand on the pages of the file made of a
    /// document: what an application places its own boxes by.
    #[must_use]
    pub fn with_placer(mut self, placer: Arc<Writer>) -> Self {
        self.placer = Some(placer);
        self
    }

    /// Let in only who shows a pass the application signed, each to do what their seat allows.
    #[must_use]
    pub fn with_door(mut self, door: Door) -> Self {
        self.door = Some(door);
        self
    }

    /// The room of a document, opened from what is stored if nobody is in it.
    fn room(&self, doc: &str) -> Result<Arc<Mutex<Room>>, String> {
        self.room_for_epoch(doc, None)
    }

    fn room_for_epoch(&self, doc: &str, expected: Option<u64>) -> Result<Arc<Mutex<Room>>, String> {
        let mut rooms = locked(&self.rooms);
        if let Some((room, quiet)) = rooms.get_mut(doc) {
            *quiet = 0;
            return Ok(Arc::clone(room));
        }
        let epoch = match std::fs::read(self.dir.join(format!("{doc}.access"))) {
            Ok(bytes) => u64::from_le_bytes(bytes.try_into().map_err(|_| "invalid access generation")?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
            Err(error) => return Err(error.to_string()),
        };
        // Check before opening the store. A stale pass must never recreate a removed document.
        if expected.is_some_and(|value| value != epoch) {
            return Err("room access changed".to_owned());
        }
        let dir = self.dir.join(doc);
        let store = FileStore::open(&dir).map_err(|error| error.to_string())?;
        let repair = Arc::new(CommitRepair(Arc::clone(&self.registry)));
        let seats = dir.join("seats");
        let seated: Seated = Arc::new(Mutex::new(stored_seats(&seats)));
        let policy: Arc<dyn Policy> = match &self.door {
            Some(door) => Arc::new(Gate { allows: door.allows, seated: Arc::clone(&seated) }),
            None => Arc::new(AllowAll),
        };
        // A restored snapshot has its original ids, but may have no
        // actors file. Keep both sources of the high-water mark.
        let mut next_actor = FIRST_USER;
        let sequencer = Sequencer::new(self.blank.clone(), policy)
            .with_repair(ActorId::new(REPAIRER), 1, repair)
            .with_store_observing(Box::new(store), |actor| {
                if !actor.is_derived() {
                    next_actor = next_actor.max(actor.get().saturating_add(1));
                }
            })
            .map_err(|error| error.to_string())?;
        let actors = dir.join("actors");
        let stored = std::fs::read(&actors).ok().and_then(|bytes| bytes.first_chunk::<8>().copied());
        let next_actor = stored.map_or(next_actor, u64::from_le_bytes).max(next_actor);
        let writers = dir.join("writers");
        let wrote = std::fs::read_to_string(&writers).unwrap_or_default();
        let wrote = wrote.lines().filter_map(|line| line.split_once('\t'));
        let wrote = wrote.filter_map(|(actor, who)| Some((actor.parse().ok()?, who.to_owned()))).collect();
        let peers = BTreeMap::new();
        let room =
            Room { epoch, sequencer, peers, next_peer: 1, next_actor, actors, seated, seats, wrote, writers };
        let room = Arc::new(Mutex::new(room));
        rooms.insert(doc.to_owned(), (Arc::clone(&room), 0));
        Ok(room)
    }

    /// What a pass lets its bearer be in a document: who they are and their seat. A hub without a door
    /// asks for no pass and seats nobody.
    fn admitted(&self, doc: &str, pass: &[u8]) -> Result<Option<(String, String)>, String> {
        match self.checked_pass(doc, pass)? {
            Some((_, Some(_))) => Err("a room pass is only for a room".to_owned()),
            Some((pass, None)) => Ok(Some((pass.who, pass.seat))),
            None => Ok(None),
        }
    }

    fn checked_pass(&self, doc: &str, pass: &[u8]) -> Result<Option<(pass::Pass, Option<u64>)>, String> {
        let Some(door) = &self.door else {
            return Ok(None);
        };
        let now = (door.now)();
        // Why the first secret turned the pass away is what is said, if no other takes it.
        let (pass, epoch) = match pass::read_room(&door.secret, pass, now) {
            Ok(pass) => pass,
            Err(reason) => {
                door.older.iter().find_map(|secret| pass::read_room(secret, pass, now).ok()).ok_or(reason)?
            }
        };
        if pass.doc != doc {
            return Err("a pass for another document".to_owned());
        }
        if !(door.known)(&pass.seat) {
            return Err("a pass for a seat nobody knows".to_owned());
        }
        Ok(Some((pass, epoch)))
    }

    /// Come into a document's room. The answer holds the first message for the connection: who it
    /// writes as, the document as it stands, and the seat it holds (empty where there is no door).
    pub fn join(&self, doc: &str, actor: u64, pass: &[u8]) -> Result<(Seat, Vec<u8>), String> {
        self.enter(doc, actor, pass, None)
    }

    /// Come back into a room after the connection was cut, as the actor one was, having every commit
    /// up to `seq`. The answer holds what was missed, or the document as it stands if that is no longer
    /// kept commit by commit; either way nothing is handed to the seat twice.
    pub fn rejoin(&self, doc: &str, actor: u64, pass: &[u8], seq: u64) -> Result<(Seat, Vec<u8>), String> {
        if actor == 0 {
            return Err("nobody comes back as a new actor".to_owned());
        }
        self.enter(doc, actor, pass, Some(seq))
    }

    fn enter(
        &self,
        doc: &str,
        actor: u64,
        pass: &[u8],
        back: Option<u64>,
    ) -> Result<(Seat, Vec<u8>), String> {
        if !named(doc) {
            return Err("a document's name is letters, digits, - and _".to_owned());
        }
        if actor != 0 && actor < FIRST_USER {
            return Err("that actor is not a user's".to_owned());
        }
        // The pass is looked at before the room is: who has none learns nothing of the document.
        let checked = self.checked_pass(doc, pass)?;
        let expected = checked.as_ref().map(|(_, epoch)| epoch.unwrap_or(0));
        let room = self.room_for_epoch(doc, expected)?;
        let mut room = locked(&room);
        let admitted = match checked {
            Some((_, epoch)) if epoch.unwrap_or(0) != room.epoch => {
                return Err("room access changed".to_owned());
            }
            Some((pass, _)) => Some((pass.who, pass.seat)),
            None => None,
        };
        if let (Some((who, _)), true) = (&admitted, actor != 0) {
            // Coming back as an actor: only who was that actor before.
            let was = locked(&room.seated).get(&actor).map(|(who, _)| who.clone());
            if was.as_ref() != Some(who) {
                return Err("that actor is someone else".to_owned());
            }
        }
        let (actor, counter) = if actor == 0 { (room.actor()?, 1) } else { (actor, 0) };
        let seat = match &admitted {
            Some((who, seat)) => {
                room.seat(actor, who, Some(seat))?;
                seat.as_str()
            }
            None => "",
        };
        let (sender, inbox) = channel();
        let peer = room.next_peer;
        room.next_peer = peer.saturating_add(1);
        // The newcomer is told where everyone last said they were.
        for other in room.peers.values().filter(|other| !other.at.is_empty()) {
            let _ = sender.send(other.whereabouts());
        }
        let who = admitted.as_ref().map_or_else(String::new, |(who, _)| who.clone());
        let revoked = Arc::new(AtomicBool::new(false));
        room.peers.insert(peer, Peer { revoked: Arc::clone(&revoked), actor, who, sender, at: Vec::new() });
        let mut out = Out::default();
        if let Some(seq) = back {
            if seq > room.sequencer.seq() {
                room.peers.remove(&peer);
                return Err("commits the server never made".to_owned());
            }
            out.word(BACK);
            out.bytes(seat.as_bytes());
            out.long(room.sequencer.acked(ActorId::new(actor)));
            if let Some(missed) = room.sequencer.log_since(seq) {
                out.word(0);
                out.word(u32::try_from(missed.len()).unwrap_or(u32::MAX));
                for commit in missed {
                    out.bytes(&commit.encode());
                }
            } else {
                out.word(1);
                out.long(room.sequencer.seq());
                out.bytes(&room.sequencer.state().snapshot());
            }
        } else {
            out.word(WELCOME);
            out.long(actor);
            out.long(counter);
            out.long(room.sequencer.seq());
            out.bytes(&room.sequencer.state().snapshot());
            out.bytes(seat.as_bytes());
        }
        Ok((Seat { revoked, doc: doc.to_owned(), peer, inbox }, out.0))
    }

    /// Take a transaction from a seat: put it in order, store it, and hand the commit to everyone in the
    /// room, the sender included. `Err` is the message to send back to the sender alone.
    pub fn submit(&self, seat: &Seat, txn: &[u8]) -> Result<(), Vec<u8>> {
        let room = self.room(&seat.doc).map_err(|reason| refused(&reason))?;
        let mut room = locked(&room);
        if seat.revoked.load(Ordering::Acquire) {
            return Err(refused("not in the room"));
        }
        let Some(actor) = room.peers.get(&seat.peer).map(|peer| peer.actor) else {
            return Err(refused("not in the room"));
        };
        let txn = Txn::decode(txn).map_err(|_| refused("a transaction that cannot be read"))?;
        if txn.actor.get() != actor {
            return Err(refused("a transaction of another actor"));
        }
        let before = room.sequencer.seq();
        let commit = room.sequencer.submit(&txn).map_err(|error| refused(&error.to_string()))?;
        // A transaction sent again — after a connection was cut — was committed the first time:
        // everyone has that commit, or is handed it on coming back.
        if commit.seq <= before {
            return Ok(());
        }
        let mut out = Out::default();
        out.word(COMMITS);
        out.word(1);
        out.bytes(&commit.encode());
        // Someone whose connection is gone is taken out when their seat is given up.
        for peer in room.peers.values() {
            let _ = peer.sender.send(out.0.clone());
        }
        if let ed_model::CommitBody::Ops(_) = &commit.body {
            let who = locked(&room.seated).get(&actor).map(|(who, _)| who.clone());
            if let Some(who) = who {
                room.wrote(actor, &who);
            }
            if let Some(heard) = &self.heard {
                heard(&seat.doc, commit.seq);
            }
        }
        Ok(())
    }

    /// Take from a seat where its caret is — bytes only its fellows read — and tell the others in the
    /// room. Nothing is stored and nothing put in order; who comes in later is told the last of it.
    pub fn tell(&self, seat: &Seat, at: &[u8]) -> Result<(), Vec<u8>> {
        if at.len() > LONGEST_WHERE {
            return Err(refused("too long a word about where one is"));
        }
        let room = self.room(&seat.doc).map_err(|reason| refused(&reason))?;
        let mut room = locked(&room);
        if seat.revoked.load(Ordering::Acquire) {
            return Err(refused("not in the room"));
        }
        let Some(peer) = room.peers.get_mut(&seat.peer) else {
            return Err(refused("not in the room"));
        };
        at.clone_into(&mut peer.at);
        let message = peer.whereabouts();
        for (_, other) in room.peers.iter().filter(|(other, _)| **other != seat.peer) {
            let _ = other.sender.send(message.clone());
        }
        Ok(())
    }

    /// What a plugin says about a document, for the application asking from its own side: no room is
    /// come into and nothing changes. `Ok(None)` for a question nobody answers. Where the server has a
    /// door, the pass may be for any seat: whoever may be in the room may ask.
    pub fn ask(
        &self,
        doc: &str,
        pass: &[u8],
        question: &str,
        args: &Args,
    ) -> Result<Option<Vec<Told>>, Refusal> {
        if !named(doc) {
            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));
        }
        self.admitted(doc, pass).map_err(Refusal::Door)?;
        let room = self.room(doc).map_err(Refusal::Room)?;
        let room = locked(&room);
        Ok(self.registry.ask(&Name::new(question), room.sequencer.state(), args))
    }

    /// What the application shows to make or take away the document `doc`: where there is a door, a
    /// pass for it in a seat that keeps documents.
    fn keeper(&self, doc: &str, pass: &[u8]) -> Result<(), Refusal> {
        if !named(doc) {
            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));
        }
        let admitted = self.admitted(doc, pass).map_err(Refusal::Door)?;
        match (&self.door, admitted) {
            (Some(door), Some((_, seat))) if !(door.keeps)(&seat) => {
                Err(Refusal::Door("a pass for a seat that keeps no documents".to_owned()))
            }
            _ => Ok(()),
        }
    }

    /// Make the document `doc` as a copy of `from` as that one stands now: a contract from a model
    /// of one. Refused if anything is stored under the name already, or nothing under the other. The
    /// copy is its own document from then on; who sat in the other has no seat in it.
    pub fn copy(&self, from: &str, doc: &str, pass: &[u8]) -> Result<(), Refusal> {
        self.keeper(doc, pass)?;
        if !named(from) || !self.dir.join(from).is_dir() {
            return Err(Refusal::Room("no such document to copy".to_owned()));
        }
        let source = self.room(from).map_err(Refusal::Room)?;
        let (state, next_actor) = {
            let source = locked(&source);
            (source.sequencer.state().clone(), source.next_actor)
        };
        seed(&self.dir, doc, state).map_err(Refusal::Room)?;
        // The copy holds what the other's actors wrote: its own actors are numbered after them.
        std::fs::write(self.dir.join(doc).join("actors"), next_actor.to_le_bytes())
            .map_err(|error| Refusal::Room(error.to_string()))
    }

    /// Make the document `doc` from a file written some other way, and say what of the file had no
    /// place in it. Refused if anything is stored under the name already, or the file cannot be
    /// read. `Ok(None)` on a server that was given nothing to read such files with.
    pub fn bring(
        &self,
        doc: &str,
        pass: &[u8],
        file: &[u8],
    ) -> Result<Option<BTreeMap<String, usize>>, Refusal> {
        self.keeper(doc, pass)?;
        let Some(reader) = &self.reader else {
            return Ok(None);
        };
        let (document, left_out) = reader(file).map_err(Refusal::Room)?;
        seed(&self.dir, doc, document).map_err(Refusal::Room)?;
        Ok(Some(left_out))
    }

    /// Make the document `doc` from a document as an editor wrote it out (its snapshot). Refused
    /// if anything is stored under the name already, or the bytes are no sound document.
    pub fn take(&self, doc: &str, pass: &[u8], snapshot: &[u8]) -> Result<(), Refusal> {
        self.keeper(doc, pass)?;
        let unsound = || Refusal::Room("not a document as an editor writes it out".to_owned());
        let document = Document::from_snapshot(snapshot).map_err(|_| unsound())?;
        document.check().map_err(|_| unsound())?;
        seed(&self.dir, doc, document).map_err(Refusal::Room)
    }

    /// The document `doc` as it stands, written out as an editor opens it (its snapshot). Any
    /// seat may ask. Refused if nothing is stored under the name.
    pub fn snapshot(&self, doc: &str, pass: &[u8]) -> Result<Vec<u8>, Refusal> {
        if !named(doc) {
            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));
        }
        self.admitted(doc, pass).map_err(Refusal::Door)?;
        if !self.dir.join(doc).is_dir() {
            return Err(Refusal::Room("no such document".to_owned()));
        }
        let room = self.room(doc).map_err(Refusal::Room)?;
        let room = locked(&room);
        Ok(room.sequencer.state().snapshot())
    }

    /// The document `doc` as it stands, written out some other way: as an older editor stored
    /// its documents. Any seat may ask. Refused if nothing is stored under the name. `Ok(None)`
    /// on a server that was given nothing to write documents so with.
    pub fn old(&self, doc: &str, pass: &[u8]) -> Result<Option<serde_json::Value>, Refusal> {
        if !named(doc) {
            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));
        }
        self.written(doc, pass, self.writer.as_ref())
    }

    /// Where things stand on the pages of the file made of the document `doc`, as the server
    /// was given to tell it. Any seat may ask. `Ok(None)` on a server given nothing to tell it by.
    pub fn places(&self, doc: &str, pass: &[u8]) -> Result<Option<serde_json::Value>, Refusal> {
        if !named(doc) {
            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));
        }
        self.written(doc, pass, self.placer.as_ref())
    }

    fn written(
        &self,
        doc: &str,
        pass: &[u8],
        writer: Option<&Arc<Writer>>,
    ) -> Result<Option<serde_json::Value>, Refusal> {
        self.admitted(doc, pass).map_err(Refusal::Door)?;
        let Some(writer) = writer else {
            return Ok(None);
        };
        if !self.dir.join(doc).is_dir() {
            return Err(Refusal::Room("no such document".to_owned()));
        }
        let room = self.room(doc).map_err(Refusal::Room)?;
        let state = locked(&room).sequencer.state().clone();
        Ok(Some(writer(&state)))
    }

    /// Take the document `doc` away for good. Refused while anyone is in its room. `Ok(false)` if
    /// nothing was stored under the name.
    pub fn remove(&self, doc: &str, pass: &[u8]) -> Result<bool, Refusal> {
        self.keeper(doc, pass)?;
        // Held to the end: nobody opens the room while its document is taken away.
        let mut rooms = locked(&self.rooms);
        if let Some((room, _)) = rooms.get(doc) {
            if !locked(room).peers.is_empty() {
                return Err(Refusal::Room("people are in the document".to_owned()));
            }
            rooms.remove(doc);
        }
        let place = self.dir.join(doc);
        if !place.exists() {
            return Ok(false);
        }
        std::fs::remove_dir_all(&place).map(|()| true).map_err(|error| Refusal::Room(error.to_string()))
    }

    /// A document as a file to print, as it stands now, for the application asking from its own side.
    /// `Ok(None)` on a server that was given nothing to make such files with. Any seat may ask. The
    /// room is not held while the file is made: those writing go on writing.
    pub fn print(&self, doc: &str, pass: &[u8]) -> Result<Option<Vec<u8>>, Refusal> {
        self.print_at(doc, pass, None, &Wanted::default())
    }

    /// As [`Hub::print`], of the document as it was at a saved version if one is said, and with the
    /// pictures the application keeps — signatures, what was uploaded — handed along: the server
    /// fetches nothing a document names.
    pub fn print_at(
        &self,
        doc: &str,
        pass: &[u8],
        version: Option<u64>,
        wanted: &Wanted,
    ) -> Result<Option<Vec<u8>>, Refusal> {
        if !named(doc) {
            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));
        }
        self.admitted(doc, pass).map_err(Refusal::Door)?;
        let Some(printer) = &self.printer else {
            return Ok(None);
        };
        let state = if let Some(seq) = version {
            self.version(doc, seq)?
        } else {
            let room = self.room(doc).map_err(Refusal::Room)?;
            locked(&room).sequencer.state().clone()
        };
        printer(&state, &self.registry, wanted).map(Some).map_err(Refusal::Room)
    }

    /// Run a command on a document for the application, from its own side: as an editor with no
    /// caret would, so only commands that say what they are about — a field by its name, a block by
    /// its name — do anything. It is one transaction of an actor used this once, in the seat the pass
    /// names, put in order and handed to everyone in the room like any other. `Ok(false)` when the
    /// command had nothing to do; `Err` with the reason when it was refused.
    pub fn run(&self, doc: &str, pass: &[u8], command: &str, args: &Args) -> Result<bool, Refusal> {
        self.work(doc, pass, &Work::Command(command, args))
    }

    /// Do one piece of the application's work on a document, as an actor used this once.
    fn work(&self, doc: &str, pass: &[u8], work: &Work<'_>) -> Result<bool, Refusal> {
        if !named(doc) {
            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));
        }
        let admitted = self.admitted(doc, pass).map_err(Refusal::Door)?;
        let room = self.room(doc).map_err(Refusal::Room)?;
        let mut room = locked(&room);
        let actor = room.actor().map_err(Refusal::Room)?;
        if let Some((who, seat)) = &admitted {
            room.seat(actor, who, Some(seat)).map_err(Refusal::Room)?;
        }
        let done = self.run_as(doc, &mut room, actor, work);
        if let Some((who, _)) = &admitted {
            if done == Ok(true) {
                room.wrote(actor, who);
            }
            room.seat(actor, who, None).map_err(Refusal::Room)?;
        }
        done.map_err(Refusal::Room)
    }

    /// Give the people of a document another seat, at once: everyone the application names `who`,
    /// or with nobody named everyone who ever sat in it. From then on they do what that seat
    /// allows — the ones in the room are told, and whoever comes back as one of them holds it
    /// until a pass says otherwise. What the application does when a contract is signed: everyone
    /// reads. For a pass in a seat that keeps documents; how many actors were given the seat.
    pub fn reseat(&self, doc: &str, pass: &[u8], who: Option<&str>, seat: &str) -> Result<usize, Refusal> {
        self.keeper(doc, pass)?;
        let Some(door) = &self.door else {
            return Err(Refusal::Room("a server without a door seats nobody".to_owned()));
        };
        if !(door.known)(seat) {
            return Err(Refusal::Room("a seat nobody knows".to_owned()));
        }
        if !self.dir.join(doc).is_dir() {
            return Err(Refusal::Room("no such document".to_owned()));
        }
        let room = self.room(doc).map_err(Refusal::Room)?;
        let mut room = locked(&room);
        Self::move_seats(&mut room, who, seat)
    }

    fn move_seats(room: &mut Room, who: Option<&str>, seat: &str) -> Result<usize, Refusal> {
        let moved: Vec<(u64, String)> = locked(&room.seated)
            .iter()
            .filter(|(_, (named, held))| who.is_none_or(|who| who == named) && held != seat)
            .map(|(actor, (named, _))| (*actor, named.clone()))
            .collect();
        for (actor, named) in &moved {
            room.seat(*actor, named, Some(seat)).map_err(Refusal::Room)?;
        }
        let mut told = Out::default();
        told.word(SEAT);
        told.bytes(seat.as_bytes());
        for peer in room.peers.values().filter(|peer| moved.iter().any(|(actor, _)| *actor == peer.actor)) {
            let _ = peer.sender.send(told.0.clone());
        }
        Ok(moved.len())
    }

    /// Invalidate all outstanding connection passes without disturbing other live
    /// collaborators. Downgrade the affected actors or disconnect their tabs. Keep
    /// the generation outside the room so replacing its snapshot cannot reset it.
    pub fn restrict(
        &self,
        doc: &str,
        pass: &[u8],
        who: Option<&str>,
        remove: bool,
    ) -> Result<usize, Refusal> {
        self.keeper(doc, pass)?;
        let Some(door) = &self.door else { return Err(Refusal::Room("missing door".to_owned())) };
        if !(door.known)("reader") || remove && who.is_none() {
            return Err(Refusal::Room("invalid access change".to_owned()));
        }
        if !self.dir.join(doc).is_dir() {
            return Ok(0);
        }
        let room = self.room(doc).map_err(Refusal::Room)?;
        let mut room = locked(&room);
        let epoch = room
            .epoch
            .checked_add(1)
            .ok_or_else(|| Refusal::Room("no more access generations".to_owned()))?;
        let temp = self.dir.join(format!("{doc}.access.tmp"));
        std::fs::write(&temp, epoch.to_le_bytes())
            .and_then(|()| std::fs::rename(&temp, self.dir.join(format!("{doc}.access"))))
            .map_err(|error| Refusal::Room(error.to_string()))?;
        room.epoch = epoch;
        let moved = Self::move_seats(&mut room, who, "reader");
        if !remove && moved.is_ok() {
            return moved;
        }
        let ids: Vec<_> = room
            .peers
            .iter()
            .filter(|(_, peer)| who.is_none_or(|name| peer.who == name))
            .map(|(id, _)| *id)
            .collect();
        for id in &ids {
            if let Some(peer) = room.peers.get(id) {
                peer.revoked.store(true, Ordering::Release);
            }
            Self::depart(&mut room, *id);
        }
        moved.map(|_| ids.len())
    }

    /// The names of the documents stored, in order. Where there is a door: for a pass made out for
    /// all documents (`*` in place of a name), in a seat that keeps documents.
    pub fn list(&self, pass: &[u8]) -> Result<Vec<String>, Refusal> {
        let admitted = self.admitted("*", pass).map_err(Refusal::Door)?;
        if let (Some(door), Some((_, seat))) = (&self.door, admitted)
            && !(door.keeps)(&seat)
        {
            return Err(Refusal::Door("a pass for a seat that keeps no documents".to_owned()));
        }
        let entries = std::fs::read_dir(&self.dir).map_err(|error| Refusal::Room(error.to_string()))?;
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| named(name))
            .collect();
        names.sort();
        Ok(names)
    }

    /// How a document stands, for the application to know without opening it: whether anything is
    /// stored under the name, the number of its last commit — which grows with every change, so the
    /// application can tell whether it has changed since it last looked — and who is in its room now,
    /// each as the application named them, with their seat. Any seat may ask. Asking makes nothing.
    pub fn info(&self, doc: &str, pass: &[u8]) -> Result<Info, Refusal> {
        if !named(doc) {
            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));
        }
        self.admitted(doc, pass).map_err(Refusal::Door)?;
        if !self.dir.join(doc).is_dir() {
            return Ok(Info { epoch: 0, stored: false, seq: 0, people: Vec::new(), writers: Vec::new() });
        }
        let room = self.room(doc).map_err(Refusal::Room)?;
        let room = locked(&room);
        let seated = locked(&room.seated);
        let seat = |peer: &Peer| seated.get(&peer.actor).map_or_else(String::new, |(_, seat)| seat.clone());
        let people = room.peers.values().map(|peer| (peer.who.clone(), seat(peer))).collect();
        let writers = room.wrote.iter().map(|(actor, who)| (*actor, who.clone())).collect();
        Ok(Info { epoch: room.epoch, stored: true, seq: room.sequencer.seq(), people, writers })
    }

    /// The saved versions of a document, oldest first. Any seat may ask.
    pub fn versions(&self, doc: &str, pass: &[u8]) -> Result<Vec<Saved>, Refusal> {
        if !named(doc) {
            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));
        }
        self.admitted(doc, pass).map_err(Refusal::Door)?;
        let room = self.room(doc).map_err(Refusal::Room)?;
        let room = locked(&room);
        let saved = |version: &ed_sync::Version| Saved {
            seq: version.seq,
            name: version.name.as_ref().map(ToString::to_string),
            time: version.time,
        };
        Ok(room.sequencer.versions().iter().map(saved).collect())
    }

    /// Save a document as it stands as a version, under a name — kept until the application says
    /// otherwise — or under none: then it is saved only if it reads otherwise than the last version,
    /// and `Ok(None)` says it does not. Any seat may: saving changes nothing in the document.
    pub fn save(&self, doc: &str, pass: &[u8], name: Option<&str>) -> Result<Option<Saved>, Refusal> {
        if !named(doc) {
            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));
        }
        self.admitted(doc, pass).map_err(Refusal::Door)?;
        if name.is_some_and(|name| name.is_empty() || name.len() > 256 || name.chars().any(char::is_control))
        {
            return Err(Refusal::Room("a version's name is a line of words".to_owned()));
        }
        let room = self.room(doc).map_err(Refusal::Room)?;
        let mut room = locked(&room);
        let time = self.door.as_ref().map_or(0, |door| (door.now)());
        let saved =
            room.sequencer.save_version(name, time).map_err(|error| Refusal::Room(error.to_string()))?;
        Ok(saved.map(|version| Saved { seq: version.seq, name: name.map(str::to_owned), time: version.time }))
    }

    /// Make a document read again as it did at a saved version: one transaction in the seat the pass
    /// names, checked as that seat's writing is, handed to everyone in the room, and undone by
    /// restoring another version. `Ok(false)` when the document reads so already.
    pub fn restore(&self, doc: &str, pass: &[u8], seq: u64) -> Result<bool, Refusal> {
        if !named(doc) {
            return Err(Refusal::Room("a document's name is letters, digits, - and _".to_owned()));
        }
        self.admitted(doc, pass).map_err(Refusal::Door)?;
        let old = self.version(doc, seq)?;
        self.work(doc, pass, &Work::Restore(&old))
    }

    /// The saved versions of a seat's document, as a message for its connection.
    fn listed(&self, seat: &Seat) -> Vec<u8> {
        let Ok(room) = self.room(&seat.doc) else {
            return refused("no such room");
        };
        let room = locked(&room);
        let versions = room.sequencer.versions();
        let mut out = Out::default();
        out.word(VERSIONS);
        out.word(u32::try_from(versions.len()).unwrap_or(u32::MAX));
        for version in versions {
            out.long(version.seq);
            out.long(version.time);
            out.bytes(version.name.as_deref().unwrap_or("").as_bytes());
        }
        out.0
    }

    /// A document as it was at a saved version.
    fn version(&self, doc: &str, seq: u64) -> Result<Document, Refusal> {
        let room = self.room(doc).map_err(Refusal::Room)?;
        let mut room = locked(&room);
        let found = room.sequencer.version(seq).map_err(|error| Refusal::Room(format!("{error:?}")))?;
        found.ok_or_else(|| Refusal::Room("no such version".to_owned()))
    }

    fn run_as(&self, doc: &str, room: &mut Room, actor: u64, work: &Work<'_>) -> Result<bool, String> {
        let policy: Arc<dyn Policy> = match &self.door {
            Some(door) => Arc::new(Gate { allows: door.allows, seated: Arc::clone(&room.seated) }),
            None => Arc::new(AllowAll),
        };
        let state = room.sequencer.state().clone();
        let replica = Replica::new(ActorId::new(actor), state, room.sequencer.seq(), policy);
        let txn = match work {
            Work::Command(command, args) => {
                let mut editor = Editor::new(Arc::clone(&self.registry), replica, 1);
                match editor.run(&Name::new(command), args).map_err(|error| format!("{error:?}"))? {
                    Ran::Sent(txn) => txn,
                    Ran::NotApplicable | Ran::Selected => return Ok(false),
                }
            }
            Work::Restore(old) => {
                let mut session = ed_engine::Session::new(replica, 1);
                let now = room.sequencer.state();
                let ops = now.restore_ops(old, &mut |ids| session.fresh(ids));
                let ops = ops.ok_or("that version is not an earlier one of this document")?;
                if ops.is_empty() {
                    return Ok(false);
                }
                session.edit(ops).map_err(|(reason, _)| reason.to_string())?
            }
        };
        let commit = room.sequencer.submit(&txn).map_err(|error| error.to_string())?;
        if let ed_model::CommitBody::Refused { reason, .. } = &commit.body {
            return Err(reason.to_string());
        }
        let mut out = Out::default();
        out.word(COMMITS);
        out.word(1);
        out.bytes(&commit.encode());
        for peer in room.peers.values() {
            let _ = peer.sender.send(out.0.clone());
        }
        if let Some(heard) = &self.heard {
            heard(doc, commit.seq);
        }
        Ok(true)
    }

    /// Close the rooms nobody is in and nobody asked for since the sweep before: what they hold is
    /// stored, and a room is opened again from it by whoever comes next. Called now and then, so
    /// that a server does not keep in memory every document it was ever asked about. How many rooms
    /// were closed.
    pub fn sweep(&self) -> usize {
        let mut rooms = locked(&self.rooms);
        let before = rooms.len();
        rooms.retain(|_, (room, quiet)| {
            // Someone holds the room this moment, or sits in it: it is not quiet.
            if Arc::strong_count(room) > 1 || !locked(room).peers.is_empty() {
                *quiet = 0;
                return true;
            }
            *quiet = quiet.saturating_add(1);
            if *quiet < QUIET {
                return true;
            }
            let _ = locked(room).sequencer.checkpoint();
            false
        });
        before.saturating_sub(rooms.len())
    }

    /// How many rooms are open.
    pub fn open(&self) -> usize {
        locked(&self.rooms).len()
    }

    /// Give a seat up. The last one out leaves the document stored as one checkpoint. The room itself
    /// stays open for whoever comes next, until a sweep finds it quiet.
    pub fn leave(&self, seat: &Seat) {
        let Ok(room) = self.room(&seat.doc) else {
            return;
        };
        let mut room = locked(&room);
        if !seat.revoked.load(Ordering::Acquire) {
            Self::depart(&mut room, seat.peer);
        }
    }

    fn depart(room: &mut Room, peer: u64) {
        let Some(left) = room.peers.remove(&peer) else {
            return;
        };
        let mut gone = Out::default();
        gone.word(GONE);
        gone.long(left.actor);
        for other in room.peers.values() {
            let _ = other.sender.send(gone.0.clone());
        }
        if room.peers.is_empty() {
            let _ = room.sequencer.checkpoint();
        }
    }

    /// What one message from a connection asks for. `seat` is the connection's place, if it has come
    /// in. The answer is a message for the connection alone, if there is one.
    pub fn handle(&self, seat: &mut Option<Seat>, message: &[u8]) -> Option<Vec<u8>> {
        if seat.as_ref().is_some_and(|seat| seat.revoked.load(Ordering::Acquire)) {
            return Some(refused("not in the room"));
        }
        let mut input = In(message);
        match (input.word(), seat.as_ref()) {
            (Some(HELLO), None) => {
                let name = input.bytes().and_then(|name| core::str::from_utf8(name).ok());
                let (Some(name), Some(actor)) = (name, input.long()) else {
                    return Some(refused("a message that cannot be read"));
                };
                // A client that shows no pass shows an empty one.
                let pass = input.bytes().unwrap_or(&[]);
                match self.join(name, actor, pass) {
                    Ok((taken, welcome)) => {
                        *seat = Some(taken);
                        Some(welcome)
                    }
                    Err(reason) => Some(refused(&reason)),
                }
            }
            (Some(BACK), None) => {
                let name = input.bytes().and_then(|name| core::str::from_utf8(name).ok());
                let (Some(name), Some(actor)) = (name, input.long()) else {
                    return Some(refused("a message that cannot be read"));
                };
                let (Some(pass), Some(seq)) = (input.bytes(), input.long()) else {
                    return Some(refused("a message that cannot be read"));
                };
                match self.rejoin(name, actor, pass, seq) {
                    Ok((taken, back)) => {
                        *seat = Some(taken);
                        Some(back)
                    }
                    Err(reason) => Some(refused(&reason)),
                }
            }
            (Some(HELLO | BACK), Some(_)) => Some(refused("already in a room")),
            (Some(TXN), Some(seat)) => match input.bytes() {
                Some(txn) => self.submit(seat, txn).err(),
                None => Some(refused("a message that cannot be read")),
            },
            (Some(WHERE), Some(seat)) => match input.bytes() {
                Some(at) => self.tell(seat, at).err(),
                None => Some(refused("a message that cannot be read")),
            },
            (Some(VERSIONS), Some(seat)) => Some(self.listed(seat)),
            (Some(SAVE), Some(seat)) => {
                let name = input.bytes().and_then(|name| core::str::from_utf8(name).ok());
                let Some(name) = name.filter(|name| !name.is_empty() && name.len() <= 256) else {
                    return Some(refused("a version's name is a line of words"));
                };
                if name.chars().any(char::is_control) {
                    return Some(refused("a version's name is a line of words"));
                }
                let Ok(room) = self.room(&seat.doc) else {
                    return Some(refused("no such room"));
                };
                let time = self.door.as_ref().map_or(0, |door| (door.now)());
                if let Err(error) = locked(&room).sequencer.save_version(Some(name), time) {
                    return Some(refused(&error.to_string()));
                }
                Some(self.listed(seat))
            }
            (Some(VERSION), Some(seat)) => {
                let Some(seq) = input.long() else {
                    return Some(refused("a message that cannot be read"));
                };
                match self.version(&seat.doc, seq) {
                    Ok(old) => {
                        let mut out = Out::default();
                        out.word(VERSION);
                        out.long(seq);
                        out.bytes(&old.snapshot());
                        Some(out.0)
                    }
                    Err(Refusal::Door(reason) | Refusal::Room(reason)) => Some(refused(&reason)),
                }
            }
            (Some(TXN | WHERE | VERSIONS | VERSION | SAVE), None) => Some(refused("not in a room")),
            _ => Some(refused("a message that cannot be read")),
        }
    }
}
