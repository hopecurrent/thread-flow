// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The wait until this program is asked to stop
//! (`thread_flow_system::asked_to_stop`; `WEAVE-stop-signal`).
//!
//! A request to stop goes to a whole program, and on Windows to its whole
//! console, so it is not sent to the program that runs the tests. This test
//! file starts itself again as a program of its own, which runs only
//! [`listening_program`]: it listens, says so, and says when it was asked.
//! The test then asks it as a person asks a program to stop on this system
//! (`thread_flow_testkit::program::ask_to_stop`: a request to terminate on
//! Unix, Ctrl-Break on Windows). The other requests each system sends are
//! heard by the same wait; the tests of those that one system alone sends
//! are in `unix.rs`.

use std::io::{BufRead as _, BufReader};
use std::process::Stdio;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use thread_flow_system::Heard;
use thread_flow_testkit::program::{ask_to_stop, stoppable};

/// The variable that tells the program started again that it is the one
/// that listens.
const LISTENS: &str = "THREAD_FLOW_SYSTEM_TEST_LISTENS";

/// The program started again: it listens, says `listening`, waits until it
/// is asked to stop and says what it heard (`asked` when it was asked),
/// then waits on the same listener once more and says what it heard then
/// (`again` when it was asked a second time). Run by the test alone.
#[test]
#[ignore = "the program the test below starts; it waits to be asked to stop"]
fn listening_program() {
    let Some(_) = std::env::var_os(LISTENS) else {
        return;
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let mut requests = thread_flow_system::asked_to_stop().expect("the program listens");
        println!("listening");
        let first = requests.next().await;
        println!("{}", said(first, "asked"));
        let second = requests.next().await;
        println!("{}", said(second, "again"));
    });
}

/// What the listening program says it heard: `asked` for a request to
/// stop, `ended` when the listening ended.
fn said(heard: Heard, asked: &str) -> &str {
    match heard {
        Heard::AskedToStop => asked,
        Heard::ListeningEnded => "ended",
    }
}

/// This test file started again as the listening program, with its output
/// to be read.
fn listener() -> std::process::Child {
    let me = std::env::current_exe().expect("the test program has a place");
    stoppable(me)
        .args(["--exact", "listening_program", "--ignored", "--nocapture"])
        .args(["--test-threads", "1"])
        .env(LISTENS, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the listening program starts")
}

/// The last word of each line `out` says, as it says it: the test harness
/// writes its own words before the program's, on the same line.
fn words_of(out: impl std::io::Read + Send + 'static) -> mpsc::Receiver<String> {
    let (said, words) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let word = line
                .split_whitespace()
                .last()
                .unwrap_or_default()
                .to_owned();
            if said.send(word).is_err() {
                break;
            }
        }
    });
    words
}

/// The first of `words` that is `wanted`, waiting ten seconds at most.
fn first(words: &mpsc::Receiver<String>, wanted: &str) -> Option<String> {
    let until = Instant::now() + Duration::from_secs(10);
    while let Ok(word) = words.recv_timeout(until.saturating_duration_since(Instant::now())) {
        if word == wanted {
            return Some(word);
        }
    }
    None
}

/// What the listening program said once it listened, and once `send` had
/// been done to it.
fn said_after(send: impl FnOnce(&std::process::Child)) -> (Option<String>, Option<String>) {
    let mut child = listener();
    let words = words_of(child.stdout.take().expect("its output"));
    let ready = first(&words, "listening");
    send(&child);
    let asked = first(&words, "asked");
    drop(child.kill());
    drop(child.wait());
    (ready, asked)
}

/// What a program that heard the request says.
fn heard() -> (Option<String>, Option<String>) {
    (Some(String::from("listening")), Some(String::from("asked")))
}

/// `WEAVE-stop-signal`: a program asked to stop as a person asks it on this
/// system hears it, and its wait ends.
#[test]
fn a_program_asked_to_stop_hears_it() {
    let said = said_after(|child| ask_to_stop(child).expect("the request is sent"));

    assert_eq!(said, heard());
}

/// `WEAVE-stop-signal`, `StopRequests::next`: one listener is awaited again
/// after it heard a request, and hears the second.
#[test]
fn a_second_request_is_heard_by_the_same_listener() {
    let mut child = listener();
    let words = words_of(child.stdout.take().expect("its output"));
    let ready = first(&words, "listening");
    ask_to_stop(&child).expect("the first request is sent");
    let asked = first(&words, "asked");

    ask_to_stop(&child).expect("the second request is sent");

    let again = first(&words, "again");
    drop(child.kill());
    drop(child.wait());
    assert_eq!(
        (ready, asked, again),
        (
            Some(String::from("listening")),
            Some(String::from("asked")),
            Some(String::from("again"))
        )
    );
}

/// `WEAVE-stop-signal`: what Unix alone sends a program to stop, the
/// interrupt and a hang-up, is heard by the same wait. Windows' own other
/// requests, Ctrl-C, the console closing, a log-off and a shut-down, cannot
/// be sent to one program by a test: Ctrl-C does not reach a program in a
/// group of its own, and the others end the program a few seconds after
/// they are sent, whatever it does.
#[cfg(unix)]
mod on_unix {
    use super::{heard, said_after};

    /// Sends `signal` to `child` with `kill`.
    fn send(signal: &str, child: &std::process::Child) {
        let sent = std::process::Command::new("kill")
            .args([signal, &child.id().to_string()])
            .status()
            .expect("kill runs");
        assert!(sent.success());
    }

    #[test]
    fn the_interrupt_is_heard() {
        assert_eq!(said_after(|child| send("-INT", child)), heard());
    }

    #[test]
    fn a_hang_up_is_heard() {
        assert_eq!(said_after(|child| send("-HUP", child)), heard());
    }
}
