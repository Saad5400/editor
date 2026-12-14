//! `editor-cli [--profile <name>] <verb> [options]`: one request on the input, its answer on the output
//! (`ed_bind_cli::verbs`).
//! Exit 0 with the answer, 2 when what was handed in is refused, 1 when anything else went wrong; the
//! reason is one line on the error output.
#![allow(clippy::print_stderr, reason = "a program that says why it stopped")]

use std::io::{Read, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut input = Vec::new();
    if let Err(error) = std::io::stdin().read_to_end(&mut input) {
        eprintln!("the input cannot be read: {error}");
        return ExitCode::FAILURE;
    }
    match ed_bind_cli::verbs::answer(&args, &input) {
        Ok(answer) => {
            let mut out = std::io::stdout().lock();
            if out.write_all(&answer).and_then(|()| out.flush()).is_err() {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(failure) => {
            eprintln!("{}", failure.reason().replace('\n', " "));
            ExitCode::from(failure.code())
        }
    }
}
