//! The server of contracts written by several people at once.
//! `ed-clm-server <address> <directory>`: listens for WebSocket connections on the address and keeps one
//! directory per document under the directory.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a program that says where it listens and why it stopped"
)]

use std::net::TcpListener;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use ed_bind_server::{Hub, serve};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(address), Some(dir)) = (args.next(), args.next()) else {
        eprintln!("usage: ed-clm-server <address> <directory>");
        return ExitCode::FAILURE;
    };
    let Some(blank) = ed_product_clm::blank() else {
        eprintln!("no empty document can be made");
        return ExitCode::FAILURE;
    };
    let hub = match Hub::new(PathBuf::from(dir), &ed_product_clm::plugins(), blank) {
        Ok(hub) => Arc::new(hub),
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
    serve(&listener, &hub);
    ExitCode::SUCCESS
}
