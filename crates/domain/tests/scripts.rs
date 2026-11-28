// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A card's scripts (`src/scripts.rs`, `TASK-scripts`): what a script may
//! hold, the list's bounds, its text in the store, and the change that sets
//! a task's scripts.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

use std::time::{Duration, UNIX_EPOCH};
use thread_flow_domain::commitment::{Terms, What};
use thread_flow_domain::entry::{Change, Entry, Writer, apply};
use thread_flow_domain::graph::{Graph, TaskId};
use thread_flow_domain::scripts::{
    BadScript, NAME_BYTES, SCRIPTS_MOST, Script, ScriptKind, Scripts, WORD_BYTES, WORDS_MOST,
};
use thread_flow_domain::task::{Doer, DoneWhen, Task};
use thread_flow_persistence::sqlite::SqliteStore;
use thread_flow_ports::Store;

fn words(line: &str) -> Vec<String> {
    line.split(' ').map(str::to_owned).collect()
}

fn script(name: &str, line: &str) -> Script {
    Script::new(name, ScriptKind::Local, words(line)).expect("a good script")
}

#[test]
fn task_scripts_a_script_keeps_its_name_kind_and_words() {
    let s = Script::new("check", ScriptKind::Build, words("cargo check --offline")).expect("ok");
    assert_eq!(s.name(), "check");
    assert_eq!(s.kind(), ScriptKind::Build);
    assert_eq!(s.words(), ["cargo", "check", "--offline"]);
}

#[test]
fn task_scripts_a_name_is_lowercase_letters_digits_and_dashes() {
    ["a", "lint-2", &"x".repeat(NAME_BYTES)]
        .into_iter()
        .for_each(|good| {
            assert!(
                Script::new(good, ScriptKind::Local, words("true")).is_ok(),
                "{good}"
            );
        });
    ["", "Check", "a b", "a_b", "é", &"x".repeat(NAME_BYTES + 1)]
        .into_iter()
        .for_each(|bad| {
            assert_eq!(
                Script::new(bad, ScriptKind::Local, words("true")),
                Err(BadScript::Name(bad.to_owned())),
                "{bad}"
            );
        });
}

#[test]
fn task_scripts_a_command_line_has_one_to_the_most_words() {
    assert_eq!(
        Script::new("a", ScriptKind::Local, Vec::new()),
        Err(BadScript::Words)
    );
    let most = vec![String::from("w"); WORDS_MOST];
    assert!(Script::new("a", ScriptKind::Local, most.clone()).is_ok());
    let over = vec![String::from("w"); WORDS_MOST + 1];
    assert_eq!(
        Script::new("a", ScriptKind::Local, over),
        Err(BadScript::Words)
    );
}

#[test]
fn task_scripts_a_word_is_bounded_and_holds_no_control_character() {
    ["", "a\tb", "a\nb", "a\u{0}b", &"x".repeat(WORD_BYTES + 1)]
        .into_iter()
        .for_each(|bad| {
            assert_eq!(
                Script::new("a", ScriptKind::Local, vec![bad.to_owned()]),
                Err(BadScript::Word(bad.to_owned())),
                "{bad:?}"
            );
        });
    assert!(Script::new("a", ScriptKind::Local, vec!["x".repeat(WORD_BYTES)]).is_ok());
}

#[test]
fn task_scripts_a_list_holds_each_name_once_and_at_most_the_most() {
    assert_eq!(
        Scripts::new(vec![script("a", "x"), script("a", "y")]),
        Err(BadScript::Twice(String::from("a")))
    );
    let most: Vec<Script> = (0..SCRIPTS_MOST)
        .map(|n| script(&format!("s{n}"), "x"))
        .collect();
    assert!(Scripts::new(most.clone()).is_ok());
    let mut over = most;
    over.push(script("one-more", "x"));
    assert_eq!(Scripts::new(over), Err(BadScript::TooMany));
}

#[test]
fn task_scripts_a_list_finds_a_script_by_its_name() {
    let list = Scripts::new(vec![
        script("lint", "bash lint.sh"),
        script("check", "cargo check"),
    ])
    .expect("ok");
    assert_eq!(
        list.named("check").map(Script::words),
        Some(&words("cargo check")[..])
    );
    assert!(list.named("test").is_none());
    assert!(!list.is_empty());
    assert!(Scripts::default().is_empty());
}

#[test]
fn task_scripts_the_text_gives_the_same_list_back() {
    let list = Scripts::new(vec![
        script("lint", "bash lint.sh"),
        Script::new("all", ScriptKind::Build, words("bash check.sh --fast")).expect("ok"),
    ])
    .expect("ok");
    assert_eq!(Scripts::from_text(&list.to_text()), Ok(list));
    assert_eq!(Scripts::from_text(""), Ok(Scripts::default()));
}

#[test]
fn task_scripts_text_that_is_not_a_list_is_refused() {
    assert!(Scripts::from_text("a\tsomewhere\tx\n").is_err());
    assert!(Scripts::from_text("a\tlocal\n").is_err());
    assert!(Scripts::from_text("A\tlocal\tx\n").is_err());
}

fn a_task(graph: &mut Graph) -> TaskId {
    let terms = Terms {
        what: What::new("tidy").expect("a what"),
        by: None,
    };
    graph.add(Task::new(terms, DoneWhen::Person, Doer::Person))
}

#[test]
fn task_scripts_a_new_task_has_none_and_the_change_puts_them_in_place() {
    let mut graph = Graph::new();
    let id = a_task(&mut graph);
    assert!(graph.task(id).expect("the task").scripts().is_empty());
    let first = Scripts::new(vec![script("a", "x")]).expect("ok");
    apply(
        &mut graph,
        &Change::Scripts {
            task: id,
            scripts: first,
        },
    )
    .expect("applies");
    let second = Scripts::new(vec![script("b", "y")]).expect("ok");
    let change = Change::Scripts {
        task: id,
        scripts: second.clone(),
    };
    apply(&mut graph, &change).expect("applies");
    assert_eq!(graph.task(id).expect("the task").scripts(), &second);
}

#[test]
fn task_scripts_the_change_on_an_unknown_task_is_refused() {
    let mut graph = Graph::new();
    let change = Change::Scripts {
        task: TaskId::numbered(4),
        scripts: Scripts::default(),
    };
    assert!(apply(&mut graph, &change).is_err());
}

#[test]
fn task_scripts_the_sqlite_store_keeps_the_change() {
    let path = std::env::temp_dir().join(format!("gt_scripts_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let list = Scripts::new(vec![
        script("lint", "bash lint.sh"),
        Script::new("all", ScriptKind::Build, words("bash check.sh")).expect("ok"),
    ])
    .expect("ok");
    let entry = Entry {
        writer: Writer::Person,
        at: UNIX_EPOCH + Duration::from_secs(1_795_262_400),
        change: Change::Scripts {
            task: TaskId::numbered(0),
            scripts: list,
        },
    };
    {
        let mut store = SqliteStore::open(&path).expect("open");
        store.append(&entry).expect("append");
    }
    let store = SqliteStore::open(&path).expect("open again");
    assert_eq!(store.entries().expect("read"), vec![entry]);
    let _ = std::fs::remove_file(&path);
}
