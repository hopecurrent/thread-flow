// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A program a test can run, made from a script's text
//! (`crates/testkit/src/program.rs`; decision 0025, the table's last row).
//! The same tests hold on every system: what the helper gives is started as
//! the system starts any program, and it is the script that runs.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use thread_flow_system::{Tree, known};
use thread_flow_testkit::program::{alive, ask_to_stop, end, gone, program, stoppable, word};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder of the test's own, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Scratch {
        let root = std::env::temp_dir().join(format!(
            "thread-flow-testkit-{test}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&root).expect("the scratch folder");
        Scratch(root)
    }

    fn join(&self, rest: &str) -> PathBuf {
        self.0.join(rest)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

/// The program runs its script with the words it was handed, and ends with
/// the script's status.
#[test]
fn a_program_runs_its_script_with_its_words_and_ends_with_its_status() {
    let scratch = Scratch::new("words");
    let made = program(scratch.join("says"), "printf '%s|' \"$@\"\nexit 3\n");

    let out = Command::new(&made)
        .args(["one", "two words", r"C:\a\b"])
        .output()
        .expect("the program starts");

    assert_eq!(
        (
            String::from_utf8_lossy(&out.stdout).into_owned(),
            out.status.code()
        ),
        (String::from(r"one|two words|C:\a\b|"), Some(3))
    );
}

/// The program reads the standard input it was handed, to its end.
#[test]
fn a_program_reads_its_standard_input_until_it_closes() {
    let scratch = Scratch::new("input");
    let made = program(scratch.join("echoes"), "cat\n");
    let mut child = Command::new(&made)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the program starts");

    child
        .stdin
        .take()
        .expect("its input")
        .write_all(b"hello")
        .expect("written");
    let out = child.wait_with_output().expect("the program ends");

    assert_eq!(String::from_utf8_lossy(&out.stdout), "hello");
}

/// The script stays a script a `sh` runs, as a `stol` runs a leaf file by
/// `sh` where the system does not read its first line.
#[test]
fn the_script_itself_is_run_by_sh() {
    let scratch = Scratch::new("by-sh");
    let script = scratch.join("leaf");
    drop(program(&script, "echo the leaf ran\n"));

    let out = Command::new("sh").arg(&script).output().expect("sh starts");

    assert_eq!(String::from_utf8_lossy(&out.stdout), "the leaf ran\n");
}

/// The program started as a tree is known again by the system with the
/// command line it was started with, the words last, as the server knows a
/// `stol` it started (`WEAVE-left`).
#[test]
fn a_program_started_as_a_tree_is_known_by_the_command_line_it_was_started_with() {
    let scratch = Scratch::new("known");
    // It waits as itself: a `sh` that gave its process over to `sleep` by
    // `exec` would be known on Unix as `sleep 30`, not by its own words.
    let made = program(scratch.join("waits"), "sleep 30\n");
    let mut command = Command::new(&made);
    command.args(["--host", r"C:\data\threading.json"]);
    let mut tree = Tree::start(command).expect("the program starts");

    let line = known(tree.id()).map(|process| process.command_line().to_vec());

    tree.end().expect("the tree ends");
    tree.wait().expect("the program ended");
    let last: Option<Vec<String>> = line.map(|line| {
        line.iter()
            .rev()
            .take(2)
            .rev()
            .map(|word| word.to_string_lossy().into_owned())
            .collect()
    });
    assert_eq!(
        last,
        Some(vec![
            String::from("--host"),
            String::from(r"C:\data\threading.json")
        ])
    );
}

/// A process a script started is there by the id its `sh` gave it until it
/// is ended, and is gone then.
#[test]
fn a_process_a_script_started_is_alive_until_it_is_ended() {
    let scratch = Scratch::new("alive");
    let made = program(
        scratch.join("starts"),
        &format!("sleep 30 &\necho $! > {}\n", word(scratch.join("id"))),
    );
    Command::new(&made)
        .stdout(Stdio::null())
        .status()
        .expect("the program runs");
    let id = std::fs::read_to_string(scratch.join("id")).expect("the id it wrote");

    let was = alive(&id);
    end(&id);

    assert_eq!((was, gone(&id)), (true, true));
}

/// No id is never a process that is there.
#[test]
fn an_empty_id_is_not_alive() {
    assert!(!alive(" "));
}

/// A path is one word of a `sh` line, whatever it holds.
#[test]
fn a_path_is_one_word_of_a_sh_line() {
    let out = Command::new("sh")
        .args(["-c", &format!("printf '%s' {}", word(r"C:\it's a\path"))])
        .output()
        .expect("sh starts");

    assert_eq!(String::from_utf8_lossy(&out.stdout), r"C:\it's a\path");
}

/// A program started to be stoppable ends when it is asked to stop as a
/// person asks it.
#[test]
fn a_program_asked_to_stop_as_a_person_asks_it_ends() {
    let scratch = Scratch::new("asked");
    let made = program(scratch.join("waits"), "exec sleep 30\n");
    let mut child = stoppable(&made)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the program starts");
    std::thread::sleep(Duration::from_millis(500));

    ask_to_stop(&child).expect("the request is sent");

    let ended = ends_within(&mut child, Duration::from_secs(10));
    drop(child.kill());
    drop(child.wait());
    assert!(ended);
}

/// Whether `child` ends within `limit`.
fn ends_within(child: &mut std::process::Child, limit: Duration) -> bool {
    let began = Instant::now();
    while began.elapsed() < limit {
        if child
            .try_wait()
            .expect("the program can be asked")
            .is_some()
        {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}
