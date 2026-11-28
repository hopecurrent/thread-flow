// SPDX-License-Identifier: LicenseRef-Proprietary
//! thread-flow's command-line program
//! (`specs/02-command-line-program.md`). It is the wiring only: it hands the
//! command line to [`thread_flow_cli::command::read`], opens the store, reads the
//! clock, hands the command to [`thread_flow_cli::run::run`], prints, and ends.
//!
//! One run, in order:
//!
//! 1. The arguments are those after the program's name, as the system gives
//!    them ([`std::env::args_os`]), with nothing lost from one that is not
//!    UTF-8. The store variable is `THREAD_FLOW_STORE` and the caller
//!    variable is `THREAD_FLOW_AS`; a variable that is not set, or whose
//!    value is not UTF-8, counts as not given. Standard input is the
//!    process's own, and only `read` decides whether to read it.
//! 2. When `read` gives an error, the program prints `thread-flow: ` and the
//!    message as one line on standard error, and ends with exit status 2.
//! 3. For [`thread_flow_cli::command::Asked::Help`] it prints
//!    [`thread_flow_cli::command::HELP`] and a line break to standard output,
//!    and ends with exit status 0. For
//!    [`thread_flow_cli::command::Asked::Version`] it prints
//!    [`thread_flow_cli::command::VERSION`] the same way. Neither opens a store.
//! 4. For [`thread_flow_cli::command::Asked::Run`] it opens the SQLite store at
//!    the path ([`thread_flow_persistence::sqlite::SqliteStore::open`]), which
//!    makes the file when the path names none. SQLite reads `:memory:` as
//!    a store kept in memory and a path that starts with `file:` as a URI,
//!    and the program takes a path as a file's name and nothing else. So a
//!    path that starts with `:` or with `file:` goes to the store with `./`
//!    in front, which names the file of that name in the current folder;
//!    every other path goes as given. When the store does not open, the
//!    failure is [`thread_flow_cli::run::did_not_open`] with the path as the
//!    command line gave it, without the `./`. Otherwise it calls `run` with
//!    the caller and the system's clock.
//! 5. For a failure, from the open or from `run`, it prints `thread-flow: `
//!    and the failure's message as one line on standard error, and ends with
//!    the failure's status ([`thread_flow_cli::run::Failed::status`]).
//! 6. For what `run` gives to print, it prints the output and a line break
//!    to standard output, or nothing at all when the output is empty. It
//!    prints the note, when there is one, as `thread-flow: ` and the note on
//!    one line of standard error. It ends with exit status 0.
//!
//! The program prints nothing else, and never prints color. When a write to
//! standard output or to standard error fails, as when its reader has gone,
//! the program goes on without that output: it never panics, prints no
//! inner form of an error, and ends with the exit status the run has
//! without the failed write.

use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::SystemTime;

use thread_flow_cli::command::{Asked, Command, HELP, VERSION, read};
use thread_flow_cli::run::{Failed, did_not_open, run};
use thread_flow_domain::entry::Writer;
use thread_flow_persistence::sqlite::SqliteStore;

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let store_var = std::env::var("THREAD_FLOW_STORE").ok();
    let as_var = std::env::var("THREAD_FLOW_AS").ok();
    let asked = match read(
        &args,
        store_var.as_deref(),
        as_var.as_deref(),
        &mut std::io::stdin().lock(),
    ) {
        Ok(asked) => asked,
        Err(message) => {
            err_line(&message);
            return ExitCode::from(2);
        }
    };
    match asked {
        Asked::Help => {
            out_line(HELP);
            ExitCode::SUCCESS
        }
        Asked::Version => {
            out_line(VERSION);
            ExitCode::SUCCESS
        }
        Asked::Run {
            store,
            caller,
            command,
        } => run_command(&store, &caller, &command),
    }
}

/// Opens the store at `path`, runs the command against it, and prints what the run gives.
fn run_command(path: &str, caller: &Writer, command: &Command) -> ExitCode {
    let file = file_name(path);
    let mut store = match SqliteStore::open(Path::new(&file)) {
        Ok(store) => store,
        Err(why) => return fail(&did_not_open(path, &why)),
    };
    match run(command, caller, SystemTime::now(), &mut store) {
        Ok(printed) => {
            if !printed.output.is_empty() {
                out_line(&printed.output);
            }
            if let Some(note) = printed.note {
                err_line(&note);
            }
            ExitCode::SUCCESS
        }
        Err(failed) => fail(&failed),
    }
}

/// The path SQLite opens for a store path: one that starts with `:` or `file:` gets `./` in front, so it names a file.
fn file_name(path: &str) -> String {
    if path.starts_with(':') || path.starts_with("file:") {
        format!("./{path}")
    } else {
        path.to_owned()
    }
}

/// Prints a failure's message on standard error and gives its exit status.
fn fail(failed: &Failed) -> ExitCode {
    err_line(failed.message());
    ExitCode::from(failed.status())
}

/// Writes one line to standard output; a failed write is dropped.
fn out_line(text: &str) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a reader that closed standard output has nowhere to be told so"
    )]
    let _ = writeln!(std::io::stdout(), "{text}");
}

/// Writes one line to standard error, with `thread-flow: ` in front; a failed write is dropped.
fn err_line(text: &str) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "standard error is the last place to report to; when it fails none is left"
    )]
    let _ = writeln!(std::io::stderr(), "thread-flow-cli: {text}");
}
