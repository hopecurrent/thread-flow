// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A person undoes an entry their own answer wrote (`TASK-retract`): the graph
//! after the retraction equals the graph before the entry.

use std::time::SystemTime;

use proptest::prelude::*;
use thread_flow_domain::commitment::{Move, Party, State, Terms, What};
use thread_flow_domain::entry::{Change, Entry, EntryId, NoRetract, Refused, Writer, replay};
use thread_flow_domain::graph::{Edge, Graph, TaskId};
use thread_flow_domain::task::{Doer, DoneWhen, Sort, Task};

mod h {
    use super::*;
    pub fn what(text: &str) -> What {
        What::new(text).expect("a short what")
    }
    pub fn terms(text: &str) -> Terms {
        Terms {
            what: what(text),
            by: None,
        }
    }
    pub fn add(text: &str) -> Change {
        Change::Add {
            terms: terms(text),
            done_when: DoneWhen::Person,
            doer: Doer::Person,
        }
    }
    pub fn entry(change: Change) -> Entry {
        Entry {
            writer: Writer::Person,
            at: SystemTime::UNIX_EPOCH,
            change,
        }
    }
    pub fn by(writer: Writer, change: Change) -> Entry {
        Entry {
            writer,
            at: SystemTime::UNIX_EPOCH,
            change,
        }
    }
    pub fn retract(target: usize) -> Change {
        Change::Retract {
            target: EntryId::numbered(target as u64),
            reason: None,
        }
    }
    /// Everything a graph shows, to compare two graphs.
    pub fn view(g: &Graph) -> String {
        let one = |id| (g.task(id), g.larger(id), g.parts(id), g.waits_on(id));
        format!("{:?}", g.ids().into_iter().map(one).collect::<Vec<_>>())
    }
    pub fn state(g: &Graph, id: TaskId) -> State {
        g.task(id).expect("a task").commitment().state()
    }
}
use h::*;

/// The task's name that an add at this place made: the first add is task 0.
fn task_of(add_place: usize) -> TaskId {
    TaskId::numbered(add_place as u64)
}

/// An entry that applied, and the retraction that undoes it, give the graph
/// before the entry (`TASK-retract`).
#[test]
fn task_retract_puts_the_graph_back_as_it_stood_before_the_entry() {
    let task = task_of(0);
    let made = entry(add("write it"));
    let promised = entry(Change::Make {
        task,
        by: Party::Performer,
        mv: Move::Promise,
    });
    let before = replay(&[made.clone(), promised.clone()]).expect("a graph");
    let entries = [made, promised, entry(retract(1))];
    let after = replay(&entries).expect("a graph");
    // The retraction undid the promise, so task 0 stands at requested again.
    assert_eq!(state(&after, task), State::Requested);
    assert_ne!(view(&after), view(&before));
}

/// A retraction is an entry of its own, and the graph after it equals the one
/// before the entry it undoes (`TASK-retract`).
#[test]
fn task_retract_a_property_restores_the_graph_before_the_entry() {
    let task = task_of(1);
    let entries = vec![
        entry(add("write it")),
        entry(add("check it")),
        entry(Change::Make {
            task,
            by: Party::Performer,
            mv: Move::Promise,
        }),
    ];
    // The graph as it stood before the promise, which the retraction undoes.
    let before_the_undo = replay(&entries[..2]).expect("a graph");
    let mut with_undo = entries.clone();
    with_undo.push(entry(retract(2)));
    let after = replay(&with_undo).expect("a graph");
    assert_eq!(state(&after, task), State::Requested);
    assert_eq!(view(&after), view(&before_the_undo));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// For a change of any kind the person writes on a task that stands, the
    /// graph after the retraction equals the graph before the change
    /// (`TASK-retract`).
    #[test]
    fn task_retract_restores_the_graph_for_every_change_kind(kind in 0u8..5, text in "[a-z ]{1,20}") {
        let task = task_of(0);
        let made = [entry(add("write it")), entry(add("check it"))];
        let before = replay(&made).expect("a graph");
        let change = match kind {
            0 => Change::Make { task, by: Party::Performer, mv: Move::Promise },
            1 => Change::OwnPriority { task, priority: Some(3) },
            2 => Change::Spend { task, ms: 40 },
            3 => Change::Brief { task, brief: text.clone() },
            _ => Change::SortAs { task, sort: Sort::Abstract },
        };
        let mut entries = made.to_vec();
        entries.push(entry(change));
        entries.push(entry(retract(2)));
        let after = replay(&entries).expect("a graph");
        prop_assert_eq!(view(&after), view(&before));
    }
}

/// A retraction names an entry the log does not have (`TASK-retract`).
#[test]
fn task_retract_of_an_entry_the_log_lacks_is_unknown() {
    let entries = [entry(add("write it")), entry(retract(7))];
    let reason = Refused::NoRetract(NoRetract::Unknown(EntryId::numbered(7)));
    assert_eq!(replay(&entries).err(), Some((1, reason)));
}

/// A person retracts only what their own answer wrote, so a character's entry
/// is refused (`TASK-retract`).
#[test]
fn task_retract_of_a_characters_entry_is_refused() {
    let task = task_of(0);
    let written = by(
        Writer::Character("scribe".into()),
        Change::OwnPriority {
            task,
            priority: Some(2),
        },
    );
    let entries = [entry(add("write it")), written, entry(retract(1))];
    let reason = Refused::NoRetract(NoRetract::NotPerson);
    assert_eq!(replay(&entries).err(), Some((2, reason)));
}

/// A retraction after the card moved past the entry is refused with a reason,
/// and changes nothing (`TASK-retract`).
#[test]
fn task_retract_after_the_card_moved_past_is_refused() {
    let task = task_of(0);
    let entries = [
        entry(add("write it")),
        entry(Change::OwnPriority {
            task,
            priority: Some(2),
        }),
        entry(Change::Spend { task, ms: 40 }),
        entry(retract(1)),
    ];
    let reason = Refused::NoRetract(NoRetract::MovedPast);
    assert_eq!(replay(&entries).err(), Some((3, reason)));
}

/// A second retraction of the same entry is refused (`TASK-retract`).
#[test]
fn task_retract_of_the_same_entry_twice_is_refused() {
    let task = task_of(0);
    let entries = [
        entry(add("write it")),
        entry(Change::OwnPriority {
            task,
            priority: Some(2),
        }),
        entry(retract(1)),
        entry(retract(1)),
    ];
    let reason = Refused::NoRetract(NoRetract::Already);
    assert_eq!(replay(&entries).err(), Some((3, reason)));
}

/// A second retraction of the same entry is refused even when another task has
/// changed since, because only the tasks the entry changed say whether it still
/// stands (`TASK-retract`).
#[test]
fn task_retract_of_the_same_entry_twice_is_refused_though_another_task_moved() {
    let (first, second) = (task_of(1), task_of(2));
    let entries = [
        entry(add("write it")),
        entry(add("check it")),
        entry(add("check the check")),
        entry(Change::OwnPriority {
            task: first,
            priority: Some(2),
        }),
        entry(retract(3)),
        entry(Change::OwnPriority {
            task: second,
            priority: Some(5),
        }),
        entry(retract(3)),
    ];
    let reason = Refused::NoRetract(NoRetract::Already);
    assert_eq!(replay(&entries).err(), Some((6, reason)));
}

/// `apply` has no entries to read, so it refuses a retraction rather than
/// undo one on a guess (`TASK-retract`).
#[test]
fn task_retract_does_not_apply_to_a_graph_alone() {
    let mut graph = Graph::new();
    graph.add(Task::new(terms("write it"), DoneWhen::Person, Doer::Person));
    let before = view(&graph);
    let reason = Refused::NoRetract(NoRetract::Unknown(EntryId::numbered(0)));
    assert_eq!(
        thread_flow_domain::entry::apply(&mut graph, &retract(0)),
        Err(reason)
    );
    assert_eq!(view(&graph), before);
}

/// A retraction kept by the store comes back equal to the one written
/// (`TASK-store`).
#[test]
fn task_retract_survives_the_store() {
    use thread_flow_ports::Store;
    let mut store = thread_flow_persistence::MemoryStore::new();
    let task = task_of(0);
    let entries = [
        entry(add("write it")),
        entry(Change::OwnPriority {
            task,
            priority: Some(2),
        }),
        Entry {
            writer: Writer::Person,
            at: SystemTime::UNIX_EPOCH,
            change: Change::Retract {
                target: EntryId::numbered(1),
                reason: Some("said yes by accident".into()),
            },
        },
    ];
    for one in &entries {
        store.append(one).expect("an entry");
    }
    assert_eq!(store.entries().expect("the entries"), entries);
}

/// A retraction names an entry by its place, and the place survives a number
/// that does not fit (`TASK-retract`).
#[test]
fn task_retract_entry_id_keeps_its_number() {
    assert_eq!(EntryId::numbered(3).number(), 3);
    assert_eq!(EntryId::numbered(u64::MAX).number(), u64::MAX);
}

/// The link an entry made goes with the entry, so a retraction of a link's
/// entry leaves the graph as it stood (`TASK-retract`).
#[test]
fn task_retract_of_a_link_leaves_the_graph_as_it_stood() {
    let (a, b) = (task_of(0), task_of(1));
    let mut entries = vec![
        entry(add("first")),
        entry(add("second")),
        entry(Change::Link {
            from: a,
            kind: Edge::WaitsOn,
            to: b,
        }),
    ];
    let before = replay(&entries[..2]).expect("a graph");
    entries.push(entry(retract(2)));
    let after = replay(&entries).expect("a graph");
    assert_eq!(view(&after), view(&before));
}
