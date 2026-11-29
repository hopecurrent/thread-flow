// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What the work needs from the person.

use std::time::SystemTime;

use thread_flow_domain::assignment::AssignmentLedger;
use thread_flow_domain::commitment::{Move, Party, Terms, What};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::{Edge, Graph, TaskId};
use thread_flow_domain::needs::{
    Need, SHOWN_MOST, asked, need as need_of, needs as needs_of, shown, tied,
};
use thread_flow_domain::task::{Doer, DoneWhen, Sort, Task};

/// This file is about the task side of attention; no card here has an
/// assignment.
fn need(graph: &Graph, asked: &[Writer], id: TaskId) -> Option<Need> {
    need_of(
        graph,
        asked,
        &AssignmentLedger::new(),
        SystemTime::UNIX_EPOCH,
        id,
    )
}

/// The same, for the list.
fn needs(graph: &Graph, asked: &[Writer]) -> Vec<(TaskId, Need)> {
    needs_of(
        graph,
        asked,
        &AssignmentLedger::new(),
        SystemTime::UNIX_EPOCH,
    )
}

fn what(text: &str) -> What {
    What::new(text).expect("a short what")
}

fn terms(text: &str) -> Terms {
    Terms {
        what: what(text),
        by: None,
    }
}

fn character() -> Doer {
    Doer::Character { model: "m".into() }
}

fn character_writer() -> Writer {
    Writer::Character("a".into())
}

/// A task of the given doer and check, added to the graph, requested.
fn add(g: &mut Graph, doer: Doer, done_when: DoneWhen) -> TaskId {
    g.add(Task::new(terms("work"), done_when, doer))
}

/// A task the person does and checks, requested.
fn mine(g: &mut Graph) -> TaskId {
    add(g, Doer::Person, DoneWhen::Person)
}

/// A task a character does and the person checks, requested.
fn theirs(g: &mut Graph) -> TaskId {
    add(g, character(), DoneWhen::Person)
}

fn make(g: &mut Graph, id: TaskId, steps: &[(Party, Move)]) {
    let t = g.task_mut(id).expect("a task");
    steps.iter().for_each(|&(by, mv)| {
        t.make(by, mv).expect("an allowed move");
    });
}

fn promise(g: &mut Graph, id: TaskId) {
    make(g, id, &[(Party::Performer, Move::Promise)]);
}

fn report(g: &mut Graph, id: TaskId) {
    promise(g, id);
    g.task_mut(id)
        .expect("a task")
        .report_done(what("done"))
        .expect("a report");
}

fn counter(g: &mut Graph, id: TaskId) {
    g.task_mut(id)
        .expect("a task")
        .counter(terms("other"))
        .expect("a counter");
}

fn accept_work(g: &mut Graph, id: TaskId) {
    report(g, id);
    make(g, id, &[(Party::Requester, Move::Accept)]);
}

fn waits_on(g: &mut Graph, from: TaskId, to: TaskId) {
    g.link(from, Edge::WaitsOn, to).expect("an edge");
}

fn prioritise(g: &mut Graph, id: TaskId, p: Option<i64>) {
    g.task_mut(id).expect("a task").set_own_priority(p);
}

fn by_person(n: usize) -> Vec<Writer> {
    vec![Writer::Person; n]
}

fn entry(writer: Writer, change: Change) -> Entry {
    Entry {
        writer,
        at: SystemTime::UNIX_EPOCH,
        change,
    }
}

fn add_change() -> Change {
    Change::Add {
        terms: terms("work"),
        done_when: DoneWhen::Person,
        doer: Doer::Person,
    }
}

/// A graph of `n` tasks the person does, requested, and their names.
fn many(n: usize) -> (Graph, Vec<TaskId>) {
    let mut g = Graph::new();
    let ids = (0..n).map(|_| mine(&mut g)).collect();
    (g, ids)
}

/// A name the graph does not know.
fn stranger(g: &Graph) -> TaskId {
    TaskId::numbered(g.ids().len() as u64 + 5)
}

fn answers(ids: &[TaskId]) -> Vec<(TaskId, Need)> {
    ids.iter().map(|&t| (t, Need::Answer)).collect()
}

// asked

#[test]
fn asked_is_empty_for_no_entries() {
    assert_eq!(asked(&[]), Vec::<Writer>::new());
}

#[test]
fn asked_lists_the_writer_of_each_add_entry_in_the_entries_order() {
    let entries = [
        entry(Writer::Person, add_change()),
        entry(character_writer(), add_change()),
        entry(Writer::Person, add_change()),
    ];
    assert_eq!(
        asked(&entries),
        vec![Writer::Person, character_writer(), Writer::Person]
    );
}

#[test]
fn asked_skips_entries_of_every_other_kind() {
    let t = TaskId::numbered(0);
    let other = [
        Change::Link {
            from: t,
            kind: Edge::WaitsOn,
            to: t,
        },
        Change::Make {
            task: t,
            by: Party::Performer,
            mv: Move::Promise,
        },
        Change::Counter {
            task: t,
            offer: terms("x"),
        },
        Change::ReportDone {
            task: t,
            result: what("x"),
        },
        Change::Lapse { task: t },
        Change::GiveTo {
            task: t,
            doer: Doer::Person,
        },
        Change::SortAs {
            task: t,
            sort: Sort::Concrete,
        },
        Change::OwnPriority {
            task: t,
            priority: Some(1),
        },
        Change::Spend { task: t, ms: 3 },
    ];
    let mut entries = vec![entry(character_writer(), add_change())];
    entries.extend(other.into_iter().map(|c| entry(Writer::Person, c)));
    entries.push(entry(Writer::Person, add_change()));
    assert_eq!(asked(&entries), vec![character_writer(), Writer::Person]);
}

// need

#[test]
fn a_requested_task_the_person_does_needs_an_answer() {
    let (g, t) = many(1);
    assert_eq!(need(&g, &by_person(1), t[0]), Some(Need::Answer));
}

#[test]
fn a_promised_task_the_person_does_needs_an_answer() {
    let (mut g, t) = many(1);
    promise(&mut g, t[0]);
    assert_eq!(need(&g, &by_person(1), t[0]), Some(Need::Answer));
}

#[test]
fn a_requested_task_an_character_does_needs_nothing() {
    let mut g = Graph::new();
    let t = theirs(&mut g);
    assert_eq!(need(&g, &by_person(1), t), None);
}

#[test]
fn a_promised_task_an_character_does_needs_nothing() {
    let mut g = Graph::new();
    let t = theirs(&mut g);
    promise(&mut g, t);
    assert_eq!(need(&g, &by_person(1), t), None);
}

#[test]
fn an_answer_does_not_depend_on_who_asked() {
    let (g, t) = many(1);
    assert_eq!(need(&g, &[], t[0]), Some(Need::Answer));
    assert_eq!(need(&g, &[character_writer()], t[0]), Some(Need::Answer));
}

#[test]
fn a_reported_task_the_person_checks_needs_accepting_when_an_character_did_it() {
    let mut g = Graph::new();
    let t = theirs(&mut g);
    report(&mut g, t);
    assert_eq!(need(&g, &by_person(1), t), Some(Need::Accept));
}

#[test]
fn a_reported_task_the_person_checks_needs_nothing_when_the_person_did_it_and_asked() {
    let (mut g, t) = many(1);
    report(&mut g, t[0]);
    assert_eq!(need(&g, &by_person(1), t[0]), None);
}

#[test]
fn a_reported_task_the_person_checks_needs_nothing_when_the_person_did_it_for_an_character() {
    let (mut g, t) = many(1);
    report(&mut g, t[0]);
    assert_eq!(need(&g, &[character_writer()], t[0]), None);
}

#[test]
fn a_question_the_person_answered_goes_from_an_answer_to_nothing() {
    let (mut g, t) = many(1);
    assert_eq!(need(&g, &by_person(1), t[0]), Some(Need::Answer));
    report(&mut g, t[0]);
    assert_eq!(need(&g, &by_person(1), t[0]), None);
}

#[test]
fn accepting_does_not_depend_on_who_asked() {
    let mut g = Graph::new();
    let t = theirs(&mut g);
    report(&mut g, t);
    assert_eq!(need(&g, &[character_writer()], t), Some(Need::Accept));
    assert_eq!(need(&g, &[], t), Some(Need::Accept));
}

#[test]
fn a_reported_task_a_check_decides_needs_nothing() {
    let mut g = Graph::new();
    let t = add(&mut g, Doer::Person, DoneWhen::Check);
    report(&mut g, t);
    assert_eq!(need(&g, &by_person(1), t), None);
}

#[test]
fn a_reported_task_the_larger_task_decides_needs_nothing() {
    let mut g = Graph::new();
    let t = add(&mut g, character(), DoneWhen::LargerTask);
    report(&mut g, t);
    assert_eq!(need(&g, &by_person(1), t), None);
}

#[test]
fn a_countered_task_the_person_asked_for_needs_an_answer_to_the_counter() {
    let mut g = Graph::new();
    let t = theirs(&mut g);
    counter(&mut g, t);
    assert_eq!(need(&g, &by_person(1), t), Some(Need::Counter));
}

#[test]
fn a_counter_needs_an_answer_even_when_the_person_is_the_doer() {
    let (mut g, t) = many(1);
    counter(&mut g, t[0]);
    assert_eq!(need(&g, &by_person(1), t[0]), Some(Need::Counter));
}

#[test]
fn a_countered_task_an_character_asked_for_needs_nothing() {
    let mut g = Graph::new();
    let t = theirs(&mut g);
    counter(&mut g, t);
    assert_eq!(need(&g, &[character_writer()], t), None);
}

#[test]
fn a_countered_task_with_no_place_in_asked_needs_nothing() {
    let mut g = Graph::new();
    let t = theirs(&mut g);
    counter(&mut g, t);
    assert_eq!(need(&g, &[], t), None);
}

#[test]
fn the_asker_is_found_at_the_place_of_the_tasks_number() {
    let mut g = Graph::new();
    let first = theirs(&mut g);
    let second = theirs(&mut g);
    counter(&mut g, first);
    counter(&mut g, second);
    let who = [character_writer(), Writer::Person];
    assert_eq!(need(&g, &who, first), None);
    assert_eq!(need(&g, &who, second), Some(Need::Counter));
}

#[test]
fn a_counter_is_not_found_by_a_place_other_than_the_tasks_number() {
    let mut g = Graph::new();
    let first = theirs(&mut g);
    let second = theirs(&mut g);
    counter(&mut g, first);
    counter(&mut g, second);
    let who = [Writer::Person, character_writer()];
    assert_eq!(need(&g, &who, first), Some(Need::Counter));
    assert_eq!(need(&g, &who, second), None);
}

#[test]
fn a_task_whose_commitment_has_ended_needs_nothing() {
    let (mut g, t) = many(5);
    accept_work(&mut g, t[0]);
    make(&mut g, t[1], &[(Party::Performer, Move::Decline)]);
    make(&mut g, t[2], &[(Party::Requester, Move::Withdraw)]);
    promise(&mut g, t[3]);
    make(&mut g, t[3], &[(Party::Performer, Move::Release)]);
    g.task_mut(t[4]).expect("a task").lapse();
    t.into_iter().for_each(|id| {
        assert_eq!(need(&g, &by_person(5), id), None);
    });
}

#[test]
fn a_task_the_graph_does_not_have_needs_nothing() {
    let (g, _) = many(2);
    assert_eq!(need(&g, &by_person(9), stranger(&g)), None);
}

#[test]
fn a_task_waiting_on_an_unfinished_task_needs_nothing_whatever_its_state() {
    let mut g = Graph::new();
    let blocker = theirs(&mut g);
    let ask = mine(&mut g);
    let check = theirs(&mut g);
    let counter_task = theirs(&mut g);
    report(&mut g, check);
    counter(&mut g, counter_task);
    [ask, check, counter_task].into_iter().for_each(|t| {
        waits_on(&mut g, t, blocker);
    });
    let who = by_person(4);
    [ask, check, counter_task].into_iter().for_each(|t| {
        assert_eq!(need(&g, &who, t), None);
    });
}

#[test]
fn a_promised_task_waiting_on_an_unfinished_task_needs_nothing() {
    let mut g = Graph::new();
    let blocker = theirs(&mut g);
    let t = mine(&mut g);
    promise(&mut g, t);
    waits_on(&mut g, t, blocker);
    assert_eq!(need(&g, &by_person(2), t), None);
}

#[test]
fn a_task_waiting_only_on_accepted_tasks_needs_what_it_needs() {
    let mut g = Graph::new();
    let done = theirs(&mut g);
    accept_work(&mut g, done);
    let t = mine(&mut g);
    waits_on(&mut g, t, done);
    assert_eq!(need(&g, &by_person(2), t), Some(Need::Answer));
}

// needs

#[test]
fn needs_is_empty_when_the_graph_has_no_tasks() {
    assert_eq!(needs(&Graph::new(), &[]), vec![]);
}

#[test]
fn needs_leaves_out_tasks_that_need_nothing() {
    let mut g = Graph::new();
    let a = mine(&mut g);
    let _character_task = theirs(&mut g);
    let c = mine(&mut g);
    assert_eq!(needs(&g, &by_person(3)), answers(&[a, c]));
}

#[test]
fn needs_gives_each_task_its_need() {
    let mut g = Graph::new();
    let a = mine(&mut g);
    let b = theirs(&mut g);
    let c = theirs(&mut g);
    report(&mut g, b);
    counter(&mut g, c);
    let got = needs(&g, &by_person(3));
    assert_eq!(
        got,
        vec![(a, Need::Answer), (b, Need::Accept), (c, Need::Counter)]
    );
}

#[test]
fn needs_leaves_out_the_persons_own_reported_task_and_keeps_the_others_in_order() {
    let mut g = Graph::new();
    let a = theirs(&mut g);
    let own = mine(&mut g);
    let c = mine(&mut g);
    let d = theirs(&mut g);
    report(&mut g, a);
    report(&mut g, own);
    counter(&mut g, d);
    assert_eq!(
        needs(&g, &by_person(4)),
        vec![(a, Need::Accept), (c, Need::Answer), (d, Need::Counter)]
    );
}

#[test]
fn needs_puts_a_larger_own_priority_first() {
    let (mut g, t) = many(3);
    prioritise(&mut g, t[0], Some(1));
    prioritise(&mut g, t[1], Some(9));
    prioritise(&mut g, t[2], Some(5));
    assert_eq!(needs(&g, &by_person(3)), answers(&[t[1], t[2], t[0]]));
}

#[test]
fn needs_puts_a_task_with_a_priority_at_or_above_zero_first() {
    let (mut g, t) = many(2);
    prioritise(&mut g, t[1], Some(4));
    assert_eq!(needs(&g, &by_person(2)), answers(&[t[1], t[0]]));
}

#[test]
fn needs_puts_a_task_below_zero_after_one_with_no_priority() {
    let (mut g, t) = many(2);
    prioritise(&mut g, t[1], Some(-4));
    assert_eq!(needs(&g, &by_person(2)), answers(&[t[0], t[1]]));
}

#[test]
fn needs_puts_the_task_more_tasks_wait_on_first_between_equals() {
    let mut g = Graph::new();
    let few = mine(&mut g);
    let many_wait = mine(&mut g);
    let w1 = theirs(&mut g);
    let w2 = theirs(&mut g);
    waits_on(&mut g, w1, many_wait);
    waits_on(&mut g, w2, many_wait);
    assert_eq!(needs(&g, &by_person(4)), answers(&[many_wait, few]));
}

#[test]
fn needs_puts_the_task_added_earlier_first_between_equals() {
    let (g, t) = many(3);
    assert_eq!(needs(&g, &by_person(3)), answers(&t));
}

#[test]
fn needs_follows_the_order_of_the_ready_tasks_not_the_order_of_needs() {
    let mut g = Graph::new();
    let low = theirs(&mut g);
    let high = mine(&mut g);
    report(&mut g, low);
    prioritise(&mut g, low, Some(1));
    prioritise(&mut g, high, Some(2));
    assert_eq!(
        needs(&g, &by_person(2)),
        vec![(high, Need::Answer), (low, Need::Accept)]
    );
}

#[test]
fn needs_leaves_out_tasks_that_cannot_go_on() {
    let mut g = Graph::new();
    let blocker = theirs(&mut g);
    let t = mine(&mut g);
    waits_on(&mut g, t, blocker);
    assert_eq!(needs(&g, &by_person(2)), vec![]);
}

// tied

#[test]
fn two_tasks_with_no_own_priority_and_no_waiting_are_tied() {
    let (g, t) = many(2);
    assert!(tied(&g, t[0], t[1]));
}

#[test]
fn two_tasks_with_the_same_own_priority_are_tied() {
    let (mut g, t) = many(2);
    prioritise(&mut g, t[0], Some(3));
    prioritise(&mut g, t[1], Some(3));
    assert!(tied(&g, t[0], t[1]));
}

#[test]
fn two_tasks_with_different_own_priorities_are_not_tied() {
    let (mut g, t) = many(2);
    prioritise(&mut g, t[0], Some(3));
    prioritise(&mut g, t[1], Some(4));
    assert!(!tied(&g, t[0], t[1]));
}

#[test]
fn a_task_with_an_own_priority_is_not_tied_with_one_with_none() {
    let (mut g, t) = many(2);
    prioritise(&mut g, t[0], Some(0));
    assert!(!tied(&g, t[0], t[1]));
    assert!(!tied(&g, t[1], t[0]));
}

#[test]
fn two_tasks_with_the_same_priority_and_different_waiting_are_not_tied() {
    let (mut g, t) = many(3);
    waits_on(&mut g, t[2], t[0]);
    assert!(!tied(&g, t[0], t[1]));
}

#[test]
fn two_tasks_with_different_priorities_and_the_same_waiting_are_not_tied() {
    let (mut g, t) = many(4);
    waits_on(&mut g, t[2], t[0]);
    waits_on(&mut g, t[3], t[1]);
    prioritise(&mut g, t[0], Some(1));
    assert!(!tied(&g, t[0], t[1]));
}

#[test]
fn two_tasks_with_the_same_priority_and_the_same_nonzero_waiting_are_tied() {
    let (mut g, t) = many(4);
    waits_on(&mut g, t[2], t[0]);
    waits_on(&mut g, t[3], t[1]);
    prioritise(&mut g, t[0], Some(2));
    prioritise(&mut g, t[1], Some(2));
    assert!(tied(&g, t[0], t[1]));
}

#[test]
fn a_task_is_tied_with_itself() {
    let (mut g, t) = many(2);
    prioritise(&mut g, t[0], Some(7));
    waits_on(&mut g, t[1], t[0]);
    assert!(tied(&g, t[0], t[0]));
}

#[test]
fn tied_is_false_when_the_graph_lacks_either_task() {
    let (g, t) = many(2);
    let s = stranger(&g);
    assert!(!tied(&g, t[0], s));
    assert!(!tied(&g, s, t[0]));
}

#[test]
fn tied_is_false_for_two_tasks_the_graph_lacks() {
    let (g, _) = many(1);
    let s = stranger(&g);
    assert!(!tied(&g, s, TaskId::numbered(s.number() + 1)));
}

#[test]
fn tied_is_false_for_a_task_the_graph_lacks_with_itself() {
    // Open case: the outline says only that a task the graph has is tied with itself.
    let (g, _) = many(1);
    let s = stranger(&g);
    assert!(!tied(&g, s, s));
}

#[test]
fn tied_counts_waiting_as_waiting_does_so_an_ended_waiter_counts_for_nothing() {
    let (mut g, t) = many(3);
    waits_on(&mut g, t[2], t[0]);
    g.task_mut(t[2]).expect("a task").lapse();
    assert!(tied(&g, t[0], t[1]));
}

// shown

#[test]
fn the_most_tasks_sharing_the_main_view_is_four() {
    assert_eq!(SHOWN_MOST, 4);
}

#[test]
fn shown_is_empty_when_there_are_no_needs() {
    let (g, _) = many(1);
    assert_eq!(shown(&g, &[], 0), 0..0);
}

#[test]
fn shown_is_empty_when_the_place_is_not_in_needs() {
    let (g, t) = many(3);
    let list = answers(&t);
    assert_eq!(shown(&g, &list, 3), 0..0);
    assert_eq!(shown(&g, &list, 99), 0..0);
}

#[test]
fn shown_is_the_one_place_when_it_is_tied_with_no_neighbour() {
    let (mut g, t) = many(3);
    prioritise(&mut g, t[0], Some(3));
    prioritise(&mut g, t[1], Some(2));
    prioritise(&mut g, t[2], Some(1));
    let list = answers(&t);
    assert_eq!(shown(&g, &list, 0), 0..1);
    assert_eq!(shown(&g, &list, 1), 1..2);
    assert_eq!(shown(&g, &list, 2), 2..3);
}

#[test]
fn shown_holds_a_whole_run_of_four_tied_tasks() {
    let (g, t) = many(4);
    let list = answers(&t);
    (0..4).into_iter().for_each(|at| {
        assert_eq!(shown(&g, &list, at), 0..4);
    });
}

#[test]
fn shown_holds_a_run_of_two_and_a_run_of_three() {
    let (g, t) = many(3);
    assert_eq!(shown(&g, &answers(&t[..2]), 1), 0..2);
    assert_eq!(shown(&g, &answers(&t), 2), 0..3);
}

#[test]
fn shown_cuts_a_longer_run_into_groups_of_four_from_its_start() {
    let (g, t) = many(10);
    let list = answers(&t);
    assert_eq!(shown(&g, &list, 0), 0..4);
    assert_eq!(shown(&g, &list, 3), 0..4);
    assert_eq!(shown(&g, &list, 4), 4..8);
    assert_eq!(shown(&g, &list, 7), 4..8);
    assert_eq!(shown(&g, &list, 8), 8..10);
    assert_eq!(shown(&g, &list, 9), 8..10);
}

#[test]
fn shown_leaves_a_last_group_of_one_when_the_run_does_not_divide() {
    let (g, t) = many(5);
    assert_eq!(shown(&g, &answers(&t), 4), 4..5);
}

#[test]
fn shown_cuts_groups_from_the_start_of_the_run_not_from_the_list() {
    // Places 0 and 1 differ in priority; the run is places 2 to 6.
    let (mut g, t) = many(7);
    prioritise(&mut g, t[0], Some(9));
    prioritise(&mut g, t[1], Some(8));
    let list = answers(&t);
    assert_eq!(shown(&g, &list, 2), 2..6);
    assert_eq!(shown(&g, &list, 5), 2..6);
    assert_eq!(shown(&g, &list, 6), 6..7);
    assert_eq!(shown(&g, &list, 0), 0..1);
    assert_eq!(shown(&g, &list, 1), 1..2);
}

#[test]
fn shown_takes_the_run_both_before_and_after_the_place() {
    let (mut g, t) = many(5);
    prioritise(&mut g, t[0], Some(2));
    prioritise(&mut g, t[4], Some(1));
    assert_eq!(shown(&g, &answers(&t), 2), 1..4);
}

#[test]
fn shown_stops_the_run_at_a_task_that_is_not_tied() {
    let (mut g, t) = many(5);
    prioritise(&mut g, t[2], Some(1));
    let list = answers(&t);
    assert_eq!(shown(&g, &list, 0), 0..2);
    assert_eq!(shown(&g, &list, 1), 0..2);
    assert_eq!(shown(&g, &list, 3), 3..5);
}

#[test]
fn shown_does_not_join_tied_tasks_that_a_different_task_separates() {
    let (mut g, t) = many(3);
    prioritise(&mut g, t[1], Some(1));
    let list = answers(&t);
    assert_eq!(shown(&g, &list, 0), 0..1);
    assert_eq!(shown(&g, &list, 2), 2..3);
}

#[test]
fn shown_judges_tiedness_by_tasks_not_by_needs() {
    let (g, t) = many(2);
    let list = vec![(t[0], Need::Answer), (t[1], Need::Accept)];
    assert_eq!(shown(&g, &list, 0), 0..2);
}
