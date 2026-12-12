//! The rooms over WebSocket connections: one thread per connection.

use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message, WebSocket};

use crate::Hub;

/// How long a connection waits for its client before it looks for what the room has for it.
const TURN: Duration = Duration::from_millis(20);
/// How often the rooms nobody is in are looked for.
const SWEEP: Duration = Duration::from_secs(60);
/// No message from a connection is longer: a change with a picture in it is the longest there is,
/// and the shell keeps pictures over about 3 MB out of the document.
pub const LONGEST_MESSAGE: usize = 8 << 20;

/// How much one connection may send: so many messages at once, and after that so many for every
/// turn it waits. Whoever sends more is not cut off and loses nothing: their messages are read
/// more slowly, and the others in the room are served meanwhile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pace {
    left: u32,
}

impl Pace {
    /// As many messages as are read without a wait.
    pub const BURST: u32 = 600;
    /// As many more for each turn waited: with a turn of a fiftieth of a second, five hundred a
    /// second for as long as one likes.
    pub const REFILL: u32 = 10;

    #[must_use]
    pub const fn new() -> Self {
        Self { left: Self::BURST }
    }

    /// Whether the next message must wait a turn before it is read.
    #[must_use]
    pub const fn spent(self) -> bool {
        self.left == 0
    }

    /// A message was read.
    pub const fn read(&mut self) {
        self.left = self.left.saturating_sub(1);
    }

    /// A turn went by with nothing read.
    pub fn waited(&mut self) {
        self.left = self.left.saturating_add(Self::REFILL).min(Self::BURST);
    }
}

impl Default for Pace {
    fn default() -> Self {
        Self::new()
    }
}

/// What a turn of a connection did.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    /// A message was read and handled.
    Read,
    /// Nothing came in the time a turn takes.
    Waited,
    /// The connection is over.
    Over,
}

fn connection(hub: &Hub, stream: TcpStream) {
    let limits = WebSocketConfig::default()
        .max_message_size(Some(LONGEST_MESSAGE))
        .max_frame_size(Some(LONGEST_MESSAGE));
    let Ok(mut socket) = tungstenite::accept_with_config(stream, Some(limits)) else {
        return;
    };
    if socket.get_ref().set_read_timeout(Some(TURN)).is_err() {
        return;
    }
    let mut seat = None;
    let mut pace = Pace::new();
    loop {
        // One who sent all they may waits a turn before more of it is read.
        if pace.spent() {
            std::thread::sleep(TURN);
            pace.waited();
            continue;
        }
        match turn(hub, &mut socket, &mut seat) {
            Turn::Read => pace.read(),
            Turn::Waited => pace.waited(),
            Turn::Over => break,
        }
    }
    if let Some(seat) = &seat {
        hub.leave(seat);
    }
}

/// Send a connection what the room has for it. `false` when the connection is over.
fn hand_over(socket: &mut WebSocket<TcpStream>, seat: Option<&crate::Seat>) -> bool {
    if seat.is_some_and(|seat| seat.revoked.load(std::sync::atomic::Ordering::Acquire)) {
        let _ = socket.send(Message::Binary(crate::REVOKED.to_le_bytes().to_vec().into()));
        let _ = socket.close(None);
        return false;
    }
    let waiting: Vec<Vec<u8>> = seat.map_or_else(Vec::new, |seat| seat.inbox.try_iter().collect());
    for message in waiting {
        if socket.send(Message::Binary(message.into())).is_err() {
            return false;
        }
    }
    true
}

/// Read what the client sent, if anything, then send what the room has.
fn turn(hub: &Hub, socket: &mut WebSocket<TcpStream>, seat: &mut Option<crate::Seat>) -> Turn {
    let mut did = Turn::Waited;
    match socket.read() {
        Ok(Message::Binary(bytes)) => {
            did = Turn::Read;
            if let Some(answer) = hub.handle(seat, &bytes)
                && socket.send(Message::Binary(answer.into())).is_err()
            {
                return Turn::Over;
            }
        }
        Ok(Message::Close(_)) | Err(Error::ConnectionClosed | Error::AlreadyClosed) => return Turn::Over,
        Ok(_) => did = Turn::Read,
        Err(Error::Io(error)) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
        Err(_) => return Turn::Over,
    }
    if hand_over(socket, seat.as_ref()) { did } else { Turn::Over }
}

/// Take connections until the listener fails. Each connection speaks the messages of [`Hub`].
/// Meanwhile the rooms nobody is in are closed now and then.
pub fn serve(listener: &TcpListener, hub: &Arc<Hub>) {
    let rooms = Arc::downgrade(hub);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(SWEEP);
            let Some(hub) = rooms.upgrade() else {
                return;
            };
            hub.sweep();
        }
    });
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            return;
        };
        let hub = Arc::clone(hub);
        std::thread::spawn(move || connection(&hub, stream));
    }
}
