//! The server of contracts written by several people at once.
//! `ed-clm-server <address> <directory> <secret file> [application's address [fonts [address to tell]]]`: listens for
//! WebSocket connections on the address and keeps one directory per document under the directory.
//! With a second address it also takes the application's own questions and commands there over HTTP
//! (see `ed_bind_server::serve_api`): an address only the application's own machines should reach.
//! With a directory of fonts after it, it also answers there with a contract as a PDF file, set in
//! those fonts (see `ed_bind_cli::printer`); and with an address of the application's after that
//! (`http://host:port/path`) it tells the application there when contracts change
//! (`ed_clm_server::notifier`).
//! Only who shows a pass the application
//! signed with the secret in the file comes in, to do what the pass's seat allows: `owner`, `editor`,
//! `suggester`, `reader`, or `party:` and a party's name. With `--open` in place of the file everyone
//! comes in and does everything: for trying things out on one's own machine.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a program that says where it listens and why it stopped"
)]

use std::net::TcpListener;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use ed_bind_server::{Door, Hub, serve, serve_api};

#[allow(clippy::disallowed_types, reason = "the door of the server reads the clock; the core never does")]
fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// The door the third argument asks for: none for `--open`, else one that checks passes against the
/// secrets in the file: the first line's, and — while the application moves to a new secret — those
/// of the lines after it.
fn door(asked: &str) -> Result<Option<Door>, String> {
    if asked == "--open" {
        return Ok(None);
    }
    let stored =
        std::fs::read(asked).map_err(|error| format!("cannot read the secret in {asked}: {error}"))?;
    let (secret, older) =
        ed_clm_server::secrets(&stored).map_err(|why| format!("the secret in {asked}: {why}"))?;
    Ok(Some(Door {
        secret,
        older,
        now,
        known: ed_product_clm::seat_known,
        allows: ed_product_clm::seat_allows,
        keeps: ed_product_clm::seat_keeps,
    }))
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(address), Some(dir), Some(secret)) = (args.next(), args.next(), args.next()) else {
        eprintln!(
            "usage: ed-clm-server <address> <directory> <secret file | --open> [application's address [fonts [address to tell]]]"
        );
        return ExitCode::FAILURE;
    };
    let door = match door(&secret) {
        Ok(door) => door,
        Err(reason) => {
            eprintln!("{reason}");
            return ExitCode::FAILURE;
        }
    };
    let Some(blank) = ed_product_clm::blank() else {
        eprintln!("no empty document can be made");
        return ExitCode::FAILURE;
    };
    let (api_address, fonts, tell) = (args.next(), args.next(), args.next());
    // What the application is told is sealed under the secret it shares with the server.
    let seal_with = door.as_ref().map(|door| door.secret.clone());
    let told = |address: String| ed_clm_server::notifier_sealed(&address, ed_clm_server::GATHERED, seal_with);
    let heard = match tell.map(told).transpose() {
        Ok(heard) => heard,
        Err(reason) => {
            eprintln!("{reason}");
            return ExitCode::FAILURE;
        }
    };
    // An old document is read in the fonts its files are made in, where a directory of them is given.
    let set_in = match fonts.as_ref().map(|fonts| ed_bind_cli::fonts(&PathBuf::from(fonts))).transpose() {
        Ok(fonts) => fonts,
        Err(reason) => {
            eprintln!("{reason}");
            return ExitCode::FAILURE;
        }
    };
    let print =
        |fonts: String| ed_bind_cli::printer(&PathBuf::from(fonts), ed_clm_cli::import::picture_bytes);
    let printer = match fonts.map(print).transpose() {
        Ok(printer) => printer,
        Err(reason) => {
            eprintln!("{reason}");
            return ExitCode::FAILURE;
        }
    };
    let hub = match Hub::new(PathBuf::from(dir), &ed_product_clm::plugins(), blank) {
        Ok(hub) => {
            // And written out as the old editor stored it, for what of the application reads it so.
            let hub = hub.with_writer(ed_clm_cli::writer_in(set_in.clone()));
            // And where its fields stand on the pages of its file, for boxes the application places.
            let hub = match set_in.clone() {
                Some(fonts) => hub.with_placer(ed_bind_cli::placer(fonts, &ed_product_clm::plugins())),
                None => hub,
            };
            let hub = hub.with_reader(ed_clm_cli::reader_in(set_in));
            let hub = match printer {
                Some(printer) => hub.with_printer(printer),
                None => hub,
            };
            let hub = match heard {
                Some(heard) => hub.with_heard(heard),
                None => hub,
            };
            Arc::new(if let Some(door) = door {
                hub.with_door(door)
            } else {
                eprintln!("open to everyone: no passes are asked for");
                hub
            })
        }
        Err(reason) => {
            eprintln!("{reason}");
            return ExitCode::FAILURE;
        }
    };
    let listener = match TcpListener::bind(&address) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("cannot listen on {address}: {error}");
            return ExitCode::FAILURE;
        }
    };
    match listener.local_addr() {
        Ok(bound) => println!("listening on {bound}"),
        Err(_) => println!("listening"),
    }
    if let Some(address) = api_address {
        let api = match TcpListener::bind(&address) {
            Ok(api) => api,
            Err(error) => {
                eprintln!("cannot listen on {address}: {error}");
                return ExitCode::FAILURE;
            }
        };
        match api.local_addr() {
            Ok(bound) => println!("the application is heard on {bound}"),
            Err(_) => println!("the application is heard"),
        }
        let hub = Arc::clone(&hub);
        std::thread::spawn(move || serve_api(&api, &hub));
    }
    serve(&listener, &hub);
    ExitCode::SUCCESS
}
