// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A command started so that all it starts ends with it
//! (`thread_flow_system::Tree`; `design/seams/system.md`, the first two
//! rows; `WEAVE-stop`, `WEAVE-stop-bound`). The same tests on every system:
//! each program is a script made by the test kit, and a process a script
//! started is known by the id its `sh` gave it.

mod common;

use std::io::ErrorKind;
use std::process::{Command, Stdio};

use common::{Scratch, once_said};
use thread_flow_system::Tree;
use thread_flow_testkit::program::{alive, end, gone, program, word};

/// A program that starts a process that runs on, says its id in `child`,
/// and then waits for it, or, with `then` set to `exit`, ends at once.
fn starts_a_child(scratch: &Scratch, then: &str) -> std::path::PathBuf {
    let said = word(scratch.join("child"));
    program(
        scratch.join("starts"),
        &format!("sleep 60 &\necho $! > {said}\n{then}\n"),
    )
}

/// The command of `program`, with its standard streams closed or piped.
fn command(program: &std::path::Path, input: Stdio) -> Command {
    let mut command = Command::new(program);
    command
        .stdin(input)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// The tree ends at once with every process its program started.
#[test]
fn a_tree_ended_ends_with_all_it_started() {
    let scratch = Scratch::new("tree-ends");
    let made = starts_a_child(&scratch, "wait $!");
    let mut tree = Tree::start(command(&made, Stdio::null())).expect("the program starts");
    let child = once_said(&scratch.join("child"));

    tree.end().expect("the tree is ended");
    let status = tree.wait().expect("the program ended");

    let went = gone(&child);
    end(&child);
    assert_eq!((status.success(), went), (false, true));
}

/// A program that ended by itself is left alone: ending its tree does
/// nothing and is no fault, and what it left running is not touched.
#[test]
fn a_tree_whose_program_ended_by_itself_is_left_alone() {
    let scratch = Scratch::new("tree-left-alone");
    let made = starts_a_child(&scratch, "exit 0");
    let mut tree = Tree::start(command(&made, Stdio::null())).expect("the program starts");
    let child = once_said(&scratch.join("child"));
    let status = tree.wait().expect("the program ends by itself");

    let ended = tree.end().map_err(|err| err.kind());

    let still = alive(&child);
    end(&child);
    assert_eq!((status.success(), ended, still), (true, Ok(()), true));
}

/// Ending a tree twice is no fault: the second finds it ended.
#[test]
fn a_tree_ended_twice_is_no_fault() {
    let scratch = Scratch::new("tree-twice");
    let made = program(scratch.join("waits"), "exec sleep 60\n");
    let mut tree = Tree::start(command(&made, Stdio::null())).expect("the program starts");
    tree.end().expect("the tree is ended");
    tree.wait().expect("the program ended");

    let again = tree.end().map_err(|err| err.kind());

    assert_eq!(again, Ok(()));
}

/// A program that reads its standard input stops when asked, since asking
/// closes that input; it ends by itself, with its own status.
#[test]
fn a_program_that_reads_its_input_stops_when_asked() {
    let scratch = Scratch::new("tree-asked");
    let made = program(scratch.join("reads"), "cat > /dev/null\nexit 7\n");
    let mut tree = Tree::start(command(&made, Stdio::piped())).expect("the program starts");

    tree.ask_to_stop().expect("the program is asked");

    let status = tree.wait().expect("the program ended");
    assert_eq!(status.code(), Some(7));
}

/// A program whose standard input is no pipe the tree holds cannot be
/// asked, and the ask says so.
#[test]
fn a_program_with_no_input_pipe_cannot_be_asked() {
    let scratch = Scratch::new("tree-no-pipe");
    let made = program(scratch.join("waits"), "exec sleep 60\n");
    let mut tree = Tree::start(command(&made, Stdio::null())).expect("the program starts");

    let asked = tree.ask_to_stop().map_err(|err| err.kind());

    tree.end().expect("the tree is ended");
    tree.wait().expect("the program ended");
    assert_eq!(asked, Err(ErrorKind::Unsupported));
}

/// A program the system does not start is an error, and no tree.
#[test]
fn a_program_that_is_not_there_does_not_start() {
    let scratch = Scratch::new("tree-missing");

    let started = Tree::start(command(&scratch.join("missing"), Stdio::null()));

    assert_eq!(
        started.map(|_| ()).map_err(|err| err.kind()),
        Err(ErrorKind::NotFound)
    );
}

/// The tree's id is the program's, as the system knows it.
#[test]
fn a_trees_id_is_its_programs() {
    let scratch = Scratch::new("tree-id");
    let made = program(scratch.join("waits"), "exec sleep 60\n");
    let mut tree = Tree::start(command(&made, Stdio::null())).expect("the program starts");

    let known = thread_flow_system::known(tree.id()).map(|process| process.id());

    tree.end().expect("the tree is ended");
    tree.wait().expect("the program ended");
    assert_eq!(known, Some(tree.id()));
}
