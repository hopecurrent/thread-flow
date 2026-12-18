// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A process known again by its id: whether it runs, when it started, its
//! command line, and its end with all it started (`thread_flow_system::known`;
//! `design/seams/system.md`; `WEAVE-left`). The same tests on every system.
//!
//! An id the system gives again to another process cannot be made to
//! happen in a test; that the server takes such a process as another is
//! held by the start time and the command line, which these tests show the
//! system says, and by the server's tests of `WEAVE-left`.

mod common;

use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::{Scratch, once_said};
use thread_flow_system::{Tree, known};
use thread_flow_testkit::program::{end, gone, program, word};

/// Seconds since the Unix epoch, now.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock is after 1970")
        .as_secs()
}

/// A program of `scratch` that waits, started as a tree with `words`. It
/// waits as itself: a `sh` that gave its process over to `sleep` by `exec`
/// would be known on Unix as `sleep 60`, not by the words it was started with.
fn waiting(scratch: &Scratch, words: &[&str]) -> Tree {
    let made = program(scratch.join("waits"), "sleep 60\n");
    let mut command = Command::new(made);
    command
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Tree::start(command).expect("the program starts")
}

/// A process that runs is known, by its id, with the command line it was
/// started with, the words last. What comes before them differs by system:
/// Unix starts a script by its `#!` line, so its line is `sh`, the script,
/// then the words; Windows starts the test kit's launcher, then the words.
/// The server reads the last words alone (`leftover::own`).
#[test]
fn a_process_that_runs_is_known_with_its_command_line_the_words_last() {
    let scratch = Scratch::new("known-line");
    let mut tree = waiting(&scratch, &["--host", "a threading.json"]);

    let line: Option<Vec<String>> = known(tree.id()).map(|process| {
        let line = process.command_line();
        line[line.len().saturating_sub(2)..]
            .iter()
            .map(|word| word.to_string_lossy().into_owned())
            .collect()
    });

    tree.end().expect("ended");
    tree.wait().expect("gone");
    assert_eq!(
        line,
        Some(vec![
            String::from("--host"),
            String::from("a threading.json")
        ])
    );
}

/// Two looks at one process read the same start, which is when it started.
#[test]
fn a_process_known_twice_started_at_one_time() {
    let scratch = Scratch::new("known-started");
    let before = now();
    let mut tree = waiting(&scratch, &[]);

    let first = known(tree.id()).and_then(|process| process.started());
    let second = known(tree.id()).and_then(|process| process.started());

    let after = now();
    tree.end().expect("ended");
    tree.wait().expect("gone");
    let started = first.expect("the process is known, with its start");
    assert_eq!(
        (first == second, started + 1 >= before, started <= after),
        (true, true, true)
    );
}

/// Every look at one process over a second reads one start. On Linux the
/// start is counted from the boot's time read once, since a boot time read
/// again at each look moves when the clock is set (`design/seams/system.md`,
/// "A start time counted from a boot that moves"); before that, this failed
/// whenever the clock was set during it, as on a runner just booted.
#[test]
fn a_process_looked_at_over_a_second_keeps_one_start() {
    let scratch = Scratch::new("known-steady");
    let mut tree = waiting(&scratch, &[]);

    let mut starts = Vec::new();
    for _look in 0..20 {
        starts.push(known(tree.id()).and_then(|process| process.started()));
        thread::sleep(Duration::from_millis(50));
    }

    tree.end().expect("ended");
    tree.wait().expect("gone");
    let first = starts.first().copied().flatten();
    let others = starts.iter().filter(|start| **start != first).count();
    assert_eq!((first.is_some(), others), (true, 0));
}

/// A process that has ended is not known.
#[test]
fn a_process_that_has_ended_is_not_known() {
    let scratch = Scratch::new("known-ended");
    let mut tree = waiting(&scratch, &[]);
    let id = tree.id();
    tree.end().expect("ended");
    tree.wait().expect("gone");

    let found = known(id);

    assert_eq!(found, None);
}

/// A process known again, started as a tree by a run that has gone, is
/// ended with every process it started.
#[test]
fn a_process_known_again_is_ended_with_all_it_started() {
    let scratch = Scratch::new("known-end");
    let said = word(scratch.join("child"));
    let made = program(
        scratch.join("starts"),
        &format!("sleep 60 &\necho $! > {said}\nwait $!\n"),
    );
    let mut command = Command::new(made);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut tree = Tree::start(command).expect("the program starts");
    let child = once_said(&scratch.join("child"));
    let left = known(tree.id()).expect("the process is known");

    left.end().expect("the process is ended");

    let status = tree.wait().expect("the program ended");
    let went = gone(&child);
    end(&child);
    assert_eq!((status.success(), went), (false, true));
}

/// `WEAVE-left`, `design/seams/system.md` invariant 3: a process known
/// once that has ended since, and that nothing here holds any longer, is
/// not ended in its name: `Known::end` says `NotFound`, and touches
/// nothing.
#[test]
fn a_known_process_that_has_ended_since_is_not_found_when_ended() {
    let scratch = Scratch::new("known-gone");
    let mut tree = waiting(&scratch, &[]);
    let left = known(tree.id()).expect("the process is known");
    tree.end().expect("ended");
    tree.wait().expect("gone");
    drop(tree);

    let ended = left.end().map_err(|err| err.kind());

    assert_eq!(ended, Err(std::io::ErrorKind::NotFound));
}

/// `design/seams/system.md`, "A process that has ended": a process known
/// once that has ended since is not ended in its name, though this test
/// still holds the tree it started (as a parent holds a child it has not
/// let go): `Known::end` says `NotFound`.
#[test]
fn a_known_process_that_has_ended_but_is_still_held_is_not_found_when_ended() {
    let scratch = Scratch::new("known-held");
    let mut tree = waiting(&scratch, &[]);
    let left = known(tree.id()).expect("the process is known");
    tree.end().expect("ended");
    tree.wait().expect("gone");

    let ended = left.end().map_err(|err| err.kind());

    drop(tree);
    assert_eq!(ended, Err(std::io::ErrorKind::NotFound));
}
