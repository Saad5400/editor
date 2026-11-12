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
    while turn(hub, &mut socket, &mut seat) {}
    if let Some(seat) = &seat {
        hub.leave(seat);
    }
}

/// Read what the client sent, if anything, then send what the room has. `false` when the connection is
/// over.
fn turn(hub: &Hub, socket: &mut WebSocket<TcpStream>, seat: &mut Option<crate::Seat>) -> bool {
    match socket.read() {
        Ok(Message::Binary(bytes)) => {
            if let Some(answer) = hub.handle(seat, &bytes)
                && socket.send(Message::Binary(answer.into())).is_err()
            {
                return false;
            }
        }
        Ok(Message::Close(_)) | Err(Error::ConnectionClosed | Error::AlreadyClosed) => return false,
        Ok(_) => {}
        Err(Error::Io(error)) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
        Err(_) => return false,
    }
    let waiting: Vec<Vec<u8>> = seat.as_ref().map_or_else(Vec::new, |seat| seat.inbox.try_iter().collect());
    for message in waiting {
        if socket.send(Message::Binary(message.into())).is_err() {
            return false;
        }
    }
    true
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
