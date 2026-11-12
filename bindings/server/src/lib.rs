//! The server of documents written by several people at once: one room per document, where every
//! transaction is put in order, stored, and handed on to everyone in the room.
//!
//! Messages are 32-bit little-endian words; a run of bytes is its length, the bytes, zeros to a whole
//! word. From a client: `1, document name, actor (two words, low first; 0 for a new one)` to come in,
//! then `2, transaction` for each change. To a client: `1, actor, first counter, sequence number (two
//! words each), snapshot` on coming in; `2, count, commit...` for what everyone must apply; `3, reason`
//! when something asked for is refused.

mod serve;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use ed_api::{CommitRepair, Plugin, Registry};
use ed_base::ActorId;
use ed_model::{AllowAll, Document, Txn};
use ed_sync::{FileStore, Sequencer};

pub use serve::serve;

/// The actor whose ids the server's own repairs are made of. No user is given this number.
pub const REPAIRER: u64 = 2;
/// The first actor number a user is given.
pub const FIRST_USER: u64 = 100;

const HELLO: u32 = 1;
const TXN: u32 = 2;
const WELCOME: u32 = 1;
const COMMITS: u32 = 2;
const REFUSED: u32 = 3;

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

/// Everyone writing one document, and the document's log.
struct Room {
    sequencer: Sequencer,
    /// Each one in the room: the actor they write as and where what they must apply is sent.
    peers: BTreeMap<u64, (u64, Sender<Vec<u8>>)>,
    next_peer: u64,
    next_actor: u64,
    actors: PathBuf,
}

impl Room {
    /// A new actor number, never given before for this document, also across restarts.
    fn actor(&mut self) -> Result<u64, String> {
        let actor = self.next_actor;
        let next = actor.checked_add(1).ok_or("no actor numbers left")?;
        std::fs::write(&self.actors, next.to_le_bytes()).map_err(|error| error.to_string())?;
        self.next_actor = next;
        Ok(actor)
    }
}

/// One connection's place in a room.
#[derive(Debug)]
pub struct Seat {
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
    rooms: Mutex<BTreeMap<String, Arc<Mutex<Room>>>>,
}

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
/// stored under the name already: a document people may have written in is never replaced. The
/// document must be written by no user's number (below `FIRST_USER`), as the import writes: the first
/// user of its room is given the first user's number.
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
        Ok(Self { dir, registry: Arc::new(registry), blank, rooms: Mutex::new(BTreeMap::new()) })
    }

    /// The room of a document, opened from what is stored if nobody is in it.
    fn room(&self, doc: &str) -> Result<Arc<Mutex<Room>>, String> {
        let mut rooms = locked(&self.rooms);
        if let Some(room) = rooms.get(doc) {
            return Ok(Arc::clone(room));
        }
        let dir = self.dir.join(doc);
        let store = FileStore::open(&dir).map_err(|error| error.to_string())?;
        let repair = Arc::new(CommitRepair(Arc::clone(&self.registry)));
        let sequencer = Sequencer::new(self.blank.clone(), Arc::new(AllowAll))
            .with_repair(ActorId::new(REPAIRER), 1, repair)
            .with_store(Box::new(store))
            .map_err(|error| error.to_string())?;
        let actors = dir.join("actors");
        let stored = std::fs::read(&actors).ok().and_then(|bytes| bytes.first_chunk::<8>().copied());
        let next_actor = stored.map_or(FIRST_USER, u64::from_le_bytes).max(FIRST_USER);
        let room = Room { sequencer, peers: BTreeMap::new(), next_peer: 1, next_actor, actors };
        let room = Arc::new(Mutex::new(room));
        rooms.insert(doc.to_owned(), Arc::clone(&room));
        Ok(room)
    }

    /// Come into a document's room. The answer holds the first message for the connection: who it
    /// writes as and the document as it stands.
    pub fn join(&self, doc: &str, actor: u64) -> Result<(Seat, Vec<u8>), String> {
        if !named(doc) {
            return Err("a document's name is letters, digits, - and _".to_owned());
        }
        if actor != 0 && actor < FIRST_USER {
            return Err("that actor is not a user's".to_owned());
        }
        let room = self.room(doc)?;
        let mut room = locked(&room);
        let (actor, counter) = if actor == 0 { (room.actor()?, 1) } else { (actor, 0) };
        let (sender, inbox) = channel();
        let peer = room.next_peer;
        room.next_peer = peer.saturating_add(1);
        room.peers.insert(peer, (actor, sender));
        let mut out = Out::default();
        out.word(WELCOME);
        out.long(actor);
        out.long(counter);
        out.long(room.sequencer.seq());
        out.bytes(&room.sequencer.state().snapshot());
        Ok((Seat { doc: doc.to_owned(), peer, inbox }, out.0))
    }

    /// Take a transaction from a seat: put it in order, store it, and hand the commit to everyone in the
    /// room, the sender included. `Err` is the message to send back to the sender alone.
    pub fn submit(&self, seat: &Seat, txn: &[u8]) -> Result<(), Vec<u8>> {
        let room = self.room(&seat.doc).map_err(|reason| refused(&reason))?;
        let mut room = locked(&room);
        let Some((actor, _)) = room.peers.get(&seat.peer) else {
            return Err(refused("not in the room"));
        };
        let txn = Txn::decode(txn).map_err(|_| refused("a transaction that cannot be read"))?;
        if txn.actor.get() != *actor {
            return Err(refused("a transaction of another actor"));
        }
        let commit = room.sequencer.submit(&txn).map_err(|error| refused(&error.to_string()))?;
        let mut out = Out::default();
        out.word(COMMITS);
        out.word(1);
        out.bytes(&commit.encode());
        // Someone whose connection is gone is taken out when their seat is given up.
        for (_, sender) in room.peers.values() {
            let _ = sender.send(out.0.clone());
        }
        Ok(())
    }

    /// Give a seat up. The last one out leaves the document stored as one checkpoint. The room itself
    /// stays open for whoever comes next.
    pub fn leave(&self, seat: &Seat) {
        let Ok(room) = self.room(&seat.doc) else {
            return;
        };
        let mut room = locked(&room);
        room.peers.remove(&seat.peer);
        if room.peers.is_empty() {
            let _ = room.sequencer.checkpoint();
        }
    }

    /// What one message from a connection asks for. `seat` is the connection's place, if it has come
    /// in. The answer is a message for the connection alone, if there is one.
    pub fn handle(&self, seat: &mut Option<Seat>, message: &[u8]) -> Option<Vec<u8>> {
        let mut input = In(message);
        match (input.word(), seat.as_ref()) {
            (Some(HELLO), None) => {
                let name = input.bytes().and_then(|name| core::str::from_utf8(name).ok());
                let (Some(name), Some(actor)) = (name, input.long()) else {
                    return Some(refused("a message that cannot be read"));
                };
                match self.join(name, actor) {
                    Ok((taken, welcome)) => {
                        *seat = Some(taken);
                        Some(welcome)
                    }
                    Err(reason) => Some(refused(&reason)),
                }
            }
            (Some(HELLO), Some(_)) => Some(refused("already in a room")),
            (Some(TXN), Some(seat)) => match input.bytes() {
                Some(txn) => self.submit(seat, txn).err(),
                None => Some(refused("a message that cannot be read")),
            },
            (Some(TXN), None) => Some(refused("not in a room")),
            _ => Some(refused("a message that cannot be read")),
        }
    }
}
