// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What the screen shows: the place, the main view, the list at the side, and the moves.

use thread_flow_domain::commitment::{Move as Cm, Party, State, Terms, What};
use thread_flow_domain::entry::Writer;
use thread_flow_domain::graph::{Edge, Graph, TaskId};
use thread_flow_domain::needs::Need;
use thread_flow_domain::task::{Doer, DoneWhen, Task};
use thread_flow_server::screen::{
    At, Card, Decision, Line, Main, Move, Moves, Note, Screen, Step, THEN_MOST, Tile, WORKING_MOST,
    screen,
};

const PROMISE: (Party, Cm) = (Party::Performer, Cm::Promise);
const ACCEPT: (Party, Cm) = (Party::Requester, Cm::Accept);

fn what(text: &str) -> What {
    What::new(text).expect("a short what")
}

fn terms(text: &str) -> Terms {
    let what = what(text);
    Terms { what, by: None }
}

fn character() -> Doer {
    Doer::Character { model: "m".into() }
}

/// A graph and the writers who asked for its tasks, kept in step: the writer
/// at place `n` asked for the task numbered `n`.
struct World {
    g: Graph,
    asked: Vec<Writer>,
}

impl World {
    fn new() -> World {
        World {
            g: Graph::new(),
            asked: Vec::new(),
        }
    }

    fn add(&mut self, text: &str, done_when: DoneWhen, doer: Doer, by: Writer) -> TaskId {
        self.asked.push(by);
        self.g.add(Task::new(terms(text), done_when, doer))
    }

    fn task(&mut self, id: TaskId) -> &mut Task {
        self.g.task_mut(id).expect("a task")
    }

    fn walk(&mut self, id: TaskId, steps: &[(Party, Cm)]) {
        steps.iter().for_each(|&(by, mv)| {
            self.task(id).make(by, mv).expect("an allowed move");
        });
    }

    /// A task the person does, still requested: the person owes the answer.
    fn answer(&mut self, text: &str) -> TaskId {
        self.add(text, DoneWhen::Person, Doer::Person, Writer::Person)
    }

    /// A character's task reported done, with a result, that the person checks.
    fn accept(&mut self, text: &str, result: &str) -> TaskId {
        let id = self.add(text, DoneWhen::Person, character(), Writer::Person);
        self.walk(id, &[PROMISE]);
        self.task(id).report_done(what(result)).expect("a report");
        id
    }

    /// The same, reported done through a move that carries no result.
    fn accept_without_result(&mut self, text: &str) -> TaskId {
        let id = self.add(text, DoneWhen::Person, character(), Writer::Person);
        self.walk(id, &[PROMISE, (Party::Performer, Cm::ReportDone)]);
        id
    }

    /// A task the person asked for, that the character countered.
    fn counter(&mut self, text: &str, offer: &str) -> TaskId {
        let id = self.add(text, DoneWhen::Person, character(), Writer::Person);
        self.task(id).counter(terms(offer)).expect("a counter");
        id
    }

    /// A character's task, requested, checked by a check: it needs nothing.
    fn idle(&mut self, text: &str) -> TaskId {
        self.add(text, DoneWhen::Check, character(), Writer::Person)
    }

    /// A character's task that has ended, accepted.
    fn finished(&mut self, text: &str) -> TaskId {
        let id = self.idle(text);
        self.finished_from(id)
    }

    /// A character's task whose commitment ended in `state`.
    fn ended(&mut self, text: &str, state: State) -> TaskId {
        let id = self.idle(text);
        match state {
            State::Accepted => return self.finished_from(id),
            State::Declined => self.walk(id, &[(Party::Performer, Cm::Decline)]),
            State::Withdrawn => self.walk(id, &[(Party::Requester, Cm::Withdraw)]),
            State::Released => self.walk(id, &[PROMISE, (Party::Performer, Cm::Release)]),
            State::Lapsed => self.task(id).lapse(),
            other => panic!("not an ended state: {other:?}"),
        }
        id
    }

    fn finished_from(&mut self, id: TaskId) -> TaskId {
        self.walk(id, &[PROMISE]);
        self.task(id).report_done(what("ok")).expect("a report");
        self.walk(id, &[ACCEPT]);
        id
    }

    /// Each of `parts` is part of `larger`, linked in that order.
    fn parts_of(&mut self, parts: &[TaskId], larger: TaskId) {
        parts.iter().for_each(|&p| {
            self.part_of(p, larger);
        });
    }

    fn part_of(&mut self, part: TaskId, larger: TaskId) {
        self.g
            .link(part, Edge::PartOf, larger)
            .expect("a part-of edge");
    }

    fn waits(&mut self, task: TaskId, on: TaskId) {
        self.g
            .link(task, Edge::WaitsOn, on)
            .expect("a waits-on edge");
    }

    fn priority(&mut self, id: TaskId, p: i64) {
        self.task(id).set_own_priority(Some(p));
    }

    fn at(&self, at: At) -> Screen {
        screen(&self.g, &self.asked, at)
    }

    fn start(&self) -> Screen {
        self.at(At::Start)
    }
}

fn pass(task: TaskId) -> At {
    At::Pass {
        task,
        pending: None,
    }
}

fn pend(task: TaskId, decision: Decision) -> At {
    At::Pass {
        task,
        pending: Some(decision),
    }
}

fn lv(task: TaskId) -> At {
    At::Levels { task }
}

fn go(label: &'static str, at: At) -> Option<Move> {
    Some(Move {
        label,
        step: Step::Go(at),
    })
}

fn write(label: &'static str, task: TaskId, decision: Decision, then: At) -> Option<Move> {
    Some(Move {
        label,
        step: Step::Write {
            task,
            decision,
            then,
        },
    })
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn cards(s: &Screen) -> (Vec<Card>, usize, Option<Decision>) {
    let Main::Pass {
        cards,
        current,
        pending,
    } = &s.main
    else {
        panic!("not the pass: {:?}", s.main);
    };
    (cards.clone(), *current, *pending)
}

fn card_tasks(s: &Screen) -> Vec<TaskId> {
    cards(s).0.iter().map(|c| c.task).collect()
}

fn first_card(s: &Screen) -> Card {
    cards(s).0.remove(0)
}

type Levels = (Vec<String>, Vec<Tile>, usize, Vec<Tile>);

fn levels(s: &Screen) -> Levels {
    let Main::Levels {
        path,
        list,
        current,
        parts,
    } = &s.main
    else {
        panic!("not the levels: {:?}", s.main);
    };
    (path.clone(), list.clone(), *current, parts.clone())
}

fn tile_tasks(tiles: &[Tile]) -> Vec<TaskId> {
    tiles.iter().map(|t| t.task).collect()
}

/// The tasks of `list`, the place `current` in it, and the tasks of `parts`.
fn shown(w: &World, at: At) -> (Vec<TaskId>, usize, Vec<TaskId>) {
    let (_, list, current, parts) = levels(&w.at(at));
    (tile_tasks(&list), current, tile_tasks(&parts))
}

const ENDED: [State; 5] = [
    State::Accepted,
    State::Declined,
    State::Withdrawn,
    State::Released,
    State::Lapsed,
];

fn lines(list: &[Line]) -> Vec<(TaskId, Note)> {
    list.iter().map(|l| (l.task, l.note.clone())).collect()
}

fn need_note(task: TaskId, need: Need) -> (TaskId, Note) {
    (task, Note::Need(need))
}

fn doer_note(task: TaskId, doer: &str) -> (TaskId, Note) {
    (task, Note::Doer(doer.into()))
}

fn waits_note(task: TaskId) -> (TaskId, Note) {
    (task, Note::Waits)
}

/// `n` tasks the person owes an answer, numbered from the world's next place.
fn answers(w: &mut World, n: usize) -> Vec<TaskId> {
    (0..n).map(|i| w.answer(&format!("q{i}"))).collect()
}

// ---------------------------------------------------------------- the place

#[test]
fn an_empty_graph_stays_at_the_start_with_nothing_shown() {
    let w = World::new();
    let s = w.start();
    assert_eq!(s.at, At::Start);
    assert_eq!(s.main, Main::Empty);
    assert!(s.then.is_empty() && s.working.is_empty());
    assert_eq!((s.then_more, s.working_more), (0, 0));
}

#[test]
fn at_the_start_with_an_empty_graph_no_swipe_does_anything() {
    assert_eq!(World::new().start().moves, Moves::default());
}

#[test]
fn the_start_goes_to_the_pass_on_the_first_of_the_needs_with_no_answer_pending() {
    let mut w = World::new();
    w.idle("not a need");
    let q = answers(&mut w, 2);
    assert_eq!(w.start().at, pass(q[0]));
}

#[test]
fn the_first_of_the_needs_is_the_one_with_the_highest_own_priority() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    w.priority(q[2], 5);
    assert_eq!(w.start().at, pass(q[2]));
}

#[test]
fn the_first_of_the_needs_is_the_one_that_most_tasks_wait_on() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    let b = w.idle("waiter");
    w.waits(b, q[1]);
    assert_eq!(w.start().at, pass(q[1]));
}

#[test]
fn the_start_with_no_need_goes_to_the_levels_on_the_first_top_task() {
    let mut w = World::new();
    let part = w.idle("part");
    let top = w.idle("top");
    w.idle("other top");
    w.part_of(part, top);
    assert_eq!(w.start().at, lv(top));
}

#[test]
fn an_ended_task_can_be_the_first_top_task() {
    let mut w = World::new();
    let done = w.finished("done");
    w.idle("later");
    assert_eq!(w.start().at, lv(done));
}

#[test]
fn a_pass_on_a_task_among_the_needs_is_kept() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    assert_eq!(w.at(pass(q[2])).at, pass(q[2]));
}

#[test]
fn a_yes_pending_on_a_task_to_accept_is_kept() {
    let mut w = World::new();
    let a = w.accept("a", "r");
    assert_eq!(w.at(pend(a, Decision::Yes)).at, pend(a, Decision::Yes));
}

#[test]
fn a_no_pending_on_a_task_to_accept_is_kept() {
    let mut w = World::new();
    let a = w.accept("a", "r");
    assert_eq!(w.at(pend(a, Decision::No)).at, pend(a, Decision::No));
}

#[test]
fn a_yes_pending_on_a_counter_is_kept() {
    let mut w = World::new();
    let c = w.counter("c", "c2");
    assert_eq!(w.at(pend(c, Decision::Yes)).at, pend(c, Decision::Yes));
}

#[test]
fn a_no_pending_on_a_counter_is_dropped() {
    let mut w = World::new();
    let c = w.counter("c", "c2");
    assert_eq!(w.at(pend(c, Decision::No)).at, pass(c));
}

#[test]
fn a_yes_pending_on_a_question_is_dropped() {
    let mut w = World::new();
    let q = w.answer("q");
    assert_eq!(w.at(pend(q, Decision::Yes)).at, pass(q));
}

#[test]
fn a_no_pending_on_a_question_is_dropped() {
    let mut w = World::new();
    let q = w.answer("q");
    assert_eq!(w.at(pend(q, Decision::No)).at, pass(q));
}

#[test]
fn an_answer_pending_on_a_question_is_kept() {
    let mut w = World::new();
    let q = w.answer("q");
    assert_eq!(
        w.at(pend(q, Decision::Answer)).at,
        pend(q, Decision::Answer)
    );
}

#[test]
fn an_answer_pending_on_a_question_among_others_is_kept() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    assert_eq!(
        w.at(pend(q[2], Decision::Answer)).at,
        pend(q[2], Decision::Answer)
    );
}

#[test]
fn an_answer_pending_on_a_task_to_accept_is_dropped() {
    let mut w = World::new();
    let a = w.accept("a", "r");
    assert_eq!(w.at(pend(a, Decision::Answer)).at, pass(a));
}

#[test]
fn an_answer_pending_on_a_counter_is_dropped() {
    let mut w = World::new();
    let c = w.counter("c", "c2");
    assert_eq!(w.at(pend(c, Decision::Answer)).at, pass(c));
}

#[test]
fn an_answer_pending_on_a_task_that_is_no_need_counts_as_the_start() {
    let mut w = World::new();
    let idle = w.idle("not a need");
    let q = w.answer("q");
    assert_eq!(w.at(pend(idle, Decision::Answer)).at, pass(q));
}

#[test]
fn a_pass_on_a_task_that_is_no_need_counts_as_the_start_and_goes_to_the_first_need() {
    let mut w = World::new();
    let idle = w.idle("idle");
    let q = answers(&mut w, 2);
    assert_eq!(w.at(pend(idle, Decision::Yes)).at, pass(q[0]));
}

#[test]
fn a_pass_on_a_task_the_graph_does_not_have_goes_to_the_first_need() {
    let mut w = World::new();
    let q = answers(&mut w, 2);
    assert_eq!(w.at(pass(TaskId::numbered(99))).at, pass(q[0]));
}

#[test]
fn a_pass_that_no_longer_holds_goes_to_the_levels_when_nothing_needs_the_person() {
    let mut w = World::new();
    w.idle("first");
    let idle = w.idle("second");
    assert_eq!(w.at(pass(idle)).at, lv(TaskId::numbered(0)));
}

#[test]
fn a_pass_on_a_task_the_graph_does_not_have_in_an_empty_graph_goes_to_the_start() {
    let w = World::new();
    let s = w.at(pass(TaskId::numbered(0)));
    assert_eq!((s.at, s.main), (At::Start, Main::Empty));
}

#[test]
fn a_task_that_stops_needing_the_person_ends_its_pass() {
    let mut w = World::new();
    let q = answers(&mut w, 2);
    w.walk(q[1], &[PROMISE]);
    w.task(q[1]).report_done(what("r")).expect("a report");
    w.walk(q[1], &[ACCEPT]);
    assert_eq!(w.at(pass(q[1])).at, pass(q[0]));
}

#[test]
fn a_levels_place_on_a_task_the_graph_has_is_kept_even_when_the_task_needs_the_person() {
    let mut w = World::new();
    let q = answers(&mut w, 2);
    assert_eq!(w.at(lv(q[1])).at, lv(q[1]));
}

#[test]
fn a_levels_place_on_an_ended_task_is_kept() {
    let mut w = World::new();
    w.answer("q");
    let done = w.finished("done");
    assert_eq!(w.at(lv(done)).at, lv(done));
}

#[test]
fn a_levels_place_on_a_task_the_graph_does_not_have_goes_to_the_first_need() {
    let mut w = World::new();
    let q = answers(&mut w, 2);
    assert_eq!(w.at(lv(TaskId::numbered(99))).at, pass(q[0]));
}

#[test]
fn a_levels_place_on_a_task_the_graph_does_not_have_goes_to_the_first_top_task_when_nothing_needs_the_person()
 {
    let mut w = World::new();
    let part = w.idle("part");
    let top = w.idle("top");
    w.part_of(part, top);
    assert_eq!(w.at(lv(TaskId::numbered(99))).at, lv(top));
}

#[test]
fn a_levels_place_in_an_empty_graph_goes_to_the_start() {
    let w = World::new();
    assert_eq!(w.at(lv(TaskId::numbered(0))).at, At::Start);
}

#[test]
fn a_counter_the_person_did_not_ask_for_is_not_among_the_needs() {
    let mut w = World::new();
    let c = w.counter("c", "c2");
    let s = screen(&w.g, &[], pass(c));
    assert_eq!(s.at, lv(c));
}

#[test]
fn a_counter_asked_for_by_an_character_is_not_among_the_needs() {
    let mut w = World::new();
    let c = w.counter("c", "c2");
    w.asked[0] = Writer::Character("a".into());
    assert_eq!(w.start().at, lv(c));
}

// ------------------------------------------------------ the main view: pass

#[test]
fn the_pass_shows_the_task_the_person_is_on_with_its_need_and_its_what() {
    let mut w = World::new();
    let q = w.answer("what is the name?");
    let s = w.at(pass(q));
    let c = first_card(&s);
    assert_eq!(
        (c.task, c.what.as_str(), c.need),
        (q, "what is the name?", Need::Answer)
    );
}

#[test]
fn a_card_for_a_task_to_accept_has_the_need_accept() {
    let mut w = World::new();
    w.accept("a", "r");
    assert_eq!(first_card(&w.start()).need, Need::Accept);
}

#[test]
fn a_card_for_a_counter_has_the_need_counter() {
    let mut w = World::new();
    w.counter("c", "c2");
    assert_eq!(first_card(&w.start()).need, Need::Counter);
}

#[test]
fn a_card_for_a_task_the_person_does_names_you_as_the_doer() {
    let mut w = World::new();
    w.answer("q");
    assert_eq!(first_card(&w.start()).doer, "you");
}

#[test]
fn a_card_for_an_characters_task_names_the_characters_model_as_the_doer() {
    let mut w = World::new();
    let id = w.add(
        "a",
        DoneWhen::Person,
        Doer::Character {
            model: "opus".into(),
        },
        Writer::Person,
    );
    w.walk(id, &[PROMISE]);
    w.task(id).report_done(what("r")).expect("a report");
    assert_eq!(first_card(&w.start()).doer, "opus");
}

#[test]
fn a_card_for_a_task_to_accept_holds_its_result_as_the_detail() {
    let mut w = World::new();
    w.accept("a", "green on white");
    assert_eq!(
        first_card(&w.start()).detail,
        Some("green on white".to_owned())
    );
}

#[test]
fn a_card_for_a_task_to_accept_with_no_result_has_no_detail() {
    let mut w = World::new();
    w.accept_without_result("a");
    let c = first_card(&w.start());
    assert_eq!((c.need, c.detail), (Need::Accept, None));
}

#[test]
fn a_card_for_a_counter_holds_the_what_of_the_terms_offered_as_the_detail() {
    let mut w = World::new();
    w.counter("paint the fence", "paint half the fence");
    assert_eq!(
        first_card(&w.start()).detail,
        Some("paint half the fence".to_owned())
    );
}

#[test]
fn a_card_for_a_question_has_no_detail() {
    let mut w = World::new();
    w.answer("q");
    assert_eq!(first_card(&w.start()).detail, None);
}

#[test]
fn a_card_for_a_task_that_is_part_of_no_other_has_an_empty_path() {
    let mut w = World::new();
    w.answer("q");
    assert!(first_card(&w.start()).path.is_empty());
}

#[test]
fn a_card_lists_the_larger_tasks_from_the_top_down_with_the_nearest_last() {
    let mut w = World::new();
    let top = w.idle("top");
    let mid = w.idle("middle");
    let q = w.answer("q");
    w.part_of(mid, top);
    w.part_of(q, mid);
    assert_eq!(first_card(&w.start()).path, names(&["top", "middle"]));
}

#[test]
fn a_card_with_a_task_that_is_not_its_larger_task_has_no_path() {
    let mut w = World::new();
    let top = w.idle("top");
    let q = w.answer("q");
    w.waits(top, q);
    assert!(first_card(&w.start()).path.is_empty());
}

#[test]
fn a_card_without_waiters_has_an_empty_list_of_them() {
    let mut w = World::new();
    w.answer("q");
    w.idle("alone");
    assert!(first_card(&w.start()).waiters.is_empty());
}

#[test]
fn a_card_lists_every_task_that_waits_on_it_directly_or_through_others_in_the_order_added() {
    let mut w = World::new();
    let root = w.answer("root");
    let b = w.idle("b");
    let c = w.idle("c");
    let d = w.idle("d");
    w.waits(b, d);
    w.waits(c, root);
    w.waits(d, root);
    assert_eq!(
        first_card(&w.at(pass(root))).waiters,
        names(&["b", "c", "d"])
    );
}

#[test]
fn a_card_leaves_out_a_waiter_whose_commitment_has_ended() {
    let mut w = World::new();
    let root = w.answer("root");
    let live = w.idle("live");
    let done = w.finished("done");
    w.waits(live, root);
    w.waits(done, root);
    assert_eq!(first_card(&w.at(pass(root))).waiters, names(&["live"]));
}

#[test]
fn a_card_keeps_a_waiter_that_reaches_it_only_through_an_ended_task() {
    let mut w = World::new();
    let root = w.answer("root");
    let done = w.finished("done");
    let far = w.idle("far");
    w.waits(done, root);
    w.waits(far, done);
    assert_eq!(first_card(&w.at(pass(root))).waiters, names(&["far"]));
}

#[test]
fn a_card_does_not_list_the_parts_or_the_larger_task_among_the_waiters() {
    let mut w = World::new();
    let root = w.answer("root");
    let part = w.idle("part");
    let larger = w.idle("larger");
    w.part_of(part, root);
    w.part_of(root, larger);
    assert!(first_card(&w.at(pass(root))).waiters.is_empty());
}

#[test]
fn a_card_does_not_list_the_tasks_it_waits_on() {
    let mut w = World::new();
    let before = w.idle("before");
    let q = w.answer("q");
    w.waits(q, before);
    w.task(before)
        .make(Party::Performer, Cm::Promise)
        .expect("a promise");
    w.task(before).report_done(what("r")).expect("a report");
    w.walk(before, &[ACCEPT]);
    assert!(first_card(&w.at(pass(q))).waiters.is_empty());
}

#[test]
fn the_pass_carries_the_pending_answer_to_the_main_view() {
    let mut w = World::new();
    w.accept("a", "r");
    let a = TaskId::numbered(0);
    assert_eq!(cards(&w.at(pend(a, Decision::No))).2, Some(Decision::No));
}

#[test]
fn the_pass_with_no_answer_pending_carries_none() {
    let mut w = World::new();
    w.accept("a", "r");
    assert_eq!(cards(&w.start()).2, None);
}

#[test]
fn the_pass_carries_a_pending_answer_of_words_to_the_main_view() {
    let mut w = World::new();
    let q = w.answer("q");
    assert_eq!(
        cards(&w.at(pend(q, Decision::Answer))).2,
        Some(Decision::Answer)
    );
}

#[test]
fn the_pass_drops_a_pending_answer_of_words_from_the_main_view_on_a_task_to_accept() {
    let mut w = World::new();
    let a = w.accept("a", "r");
    assert_eq!(cards(&w.at(pend(a, Decision::Answer))).2, None);
}

#[test]
fn a_task_alone_in_its_run_is_the_only_card_with_current_zero() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    w.priority(q[1], 9);
    let (c, current, _) = cards(&w.at(pass(q[1])));
    assert_eq!(
        (c.iter().map(|c| c.task).collect::<Vec<_>>(), current),
        (vec![q[1]], 0)
    );
}

#[test]
fn tied_tasks_share_the_main_view_in_the_order_of_the_needs() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    assert_eq!(card_tasks(&w.at(pass(q[0]))), q);
}

#[test]
fn current_is_the_place_of_the_task_among_the_cards() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    assert_eq!(cards(&w.at(pass(q[2]))).1, 2);
}

#[test]
fn at_most_four_tied_tasks_share_the_main_view() {
    let mut w = World::new();
    let q = answers(&mut w, 6);
    assert_eq!(card_tasks(&w.at(pass(q[1]))), q[0..4].to_vec());
}

#[test]
fn the_fourth_tied_task_is_the_last_place_of_the_first_group() {
    let mut w = World::new();
    let q = answers(&mut w, 6);
    let (c, current, _) = cards(&w.at(pass(q[3])));
    assert_eq!((c.len(), current), (4, 3));
}

#[test]
fn the_fifth_tied_task_starts_the_second_group_and_current_is_its_place_there() {
    let mut w = World::new();
    let q = answers(&mut w, 6);
    let s = w.at(pass(q[4]));
    assert_eq!((card_tasks(&s), cards(&s).1), (q[4..6].to_vec(), 0));
}

#[test]
fn the_last_group_is_smaller_when_the_run_does_not_divide() {
    let mut w = World::new();
    let q = answers(&mut w, 6);
    let s = w.at(pass(q[5]));
    assert_eq!((card_tasks(&s), cards(&s).1), (q[4..6].to_vec(), 1));
}

#[test]
fn a_run_of_eight_tied_tasks_has_a_full_second_group() {
    let mut w = World::new();
    let q = answers(&mut w, 8);
    assert_eq!(card_tasks(&w.at(pass(q[7]))), q[4..8].to_vec());
}

#[test]
fn groups_count_from_the_start_of_the_run_not_from_the_start_of_the_needs() {
    let mut w = World::new();
    let q = answers(&mut w, 6);
    w.priority(q[0], 5);
    let s = w.at(pass(q[1]));
    assert_eq!(card_tasks(&s), q[1..5].to_vec());
}

#[test]
fn tasks_with_different_own_priorities_do_not_share_the_view() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    w.priority(q[0], 5);
    w.priority(q[1], 4);
    assert_eq!(card_tasks(&w.at(pass(q[0]))), vec![q[0]]);
}

#[test]
fn tasks_with_the_same_own_priority_share_the_view() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    w.priority(q[0], 5);
    w.priority(q[1], 5);
    assert_eq!(card_tasks(&w.at(pass(q[0]))), vec![q[0], q[1]]);
}

#[test]
fn a_task_with_a_priority_and_one_with_none_do_not_share_the_view() {
    let mut w = World::new();
    let q = answers(&mut w, 2);
    w.priority(q[0], 0);
    assert_eq!(card_tasks(&w.at(pass(q[1]))), vec![q[1]]);
}

#[test]
fn tasks_with_different_counts_of_waiters_do_not_share_the_view() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    let b = w.idle("waiter");
    w.waits(b, q[0]);
    assert_eq!(card_tasks(&w.at(pass(q[1]))), vec![q[1], q[2]]);
    assert_eq!(card_tasks(&w.at(pass(q[0]))), vec![q[0]]);
}

#[test]
fn a_run_stops_at_the_first_task_that_is_not_tied_with_the_one_the_person_is_on() {
    let mut w = World::new();
    let q = answers(&mut w, 4);
    w.priority(q[0], 9);
    assert_eq!(card_tasks(&w.at(pass(q[1]))), q[1..4].to_vec());
}

// ---------------------------------------------------- the main view: levels

/// `top` with parts `p1`, `p2`, `p3` linked in that order, and another top task.
struct Tree {
    w: World,
    top: TaskId,
    other: TaskId,
    parts: Vec<TaskId>,
}

fn tree() -> Tree {
    let mut w = World::new();
    let top = w.idle("top");
    let other = w.idle("other top");
    let p: Vec<TaskId> = (1..=3).map(|i| w.idle(&format!("p{i}"))).collect();
    p.iter().for_each(|&x| {
        w.part_of(x, top);
    });
    Tree {
        w,
        top,
        other,
        parts: p,
    }
}

#[test]
fn the_levels_on_a_top_task_list_every_top_task_in_the_order_added() {
    let t = tree();
    let (_, list, current, _) = levels(&t.w.at(lv(t.other)));
    assert_eq!((tile_tasks(&list), current), (vec![t.top, t.other], 1));
}

#[test]
fn the_levels_on_a_top_task_leave_out_the_tasks_that_are_part_of_another() {
    let t = tree();
    let (_, list, _, _) = levels(&t.w.at(lv(t.top)));
    assert_eq!(list.len(), 2);
}

#[test]
fn current_in_the_levels_is_the_place_of_the_task_in_the_list() {
    let t = tree();
    let (_, _, current, _) = levels(&t.w.at(lv(t.top)));
    assert_eq!(current, 0);
}

#[test]
fn the_levels_on_a_part_list_the_parts_of_its_larger_task() {
    let t = tree();
    let (_, list, current, _) = levels(&t.w.at(lv(t.parts[1])));
    assert_eq!((tile_tasks(&list), current), (t.parts.clone(), 1));
}

/// `top` with the parts `c`, `a`, `b`, linked in that order, not the order added.
fn linked_out_of_order() -> (World, TaskId, [TaskId; 3]) {
    let mut w = World::new();
    let top = w.idle("top");
    let a = w.idle("a");
    let b = w.idle("b");
    let c = w.idle("c");
    [c, a, b].into_iter().for_each(|x| {
        w.part_of(x, top);
    });
    (w, top, [c, a, b])
}

#[test]
fn the_parts_in_a_list_of_tasks_that_tie_come_in_the_order_added_not_linked() {
    let (w, _, [c, a, b]) = linked_out_of_order();
    let (list, current, _) = shown(&w, lv(a));
    assert_eq!((list, current), (vec![a, b, c], 0));
}

#[test]
fn the_parts_of_the_task_that_tie_come_in_the_order_added_not_linked() {
    let (w, top, [c, a, b]) = linked_out_of_order();
    assert_eq!(shown(&w, lv(top)).2, vec![a, b, c]);
}

#[test]
fn the_parts_of_a_task_with_none_are_empty() {
    let t = tree();
    let (_, _, _, parts) = levels(&t.w.at(lv(t.other)));
    assert!(parts.is_empty());
}

#[test]
fn the_levels_on_a_top_task_have_an_empty_path() {
    let t = tree();
    assert!(levels(&t.w.at(lv(t.top))).0.is_empty());
}

#[test]
fn the_levels_path_names_the_larger_tasks_from_the_top_down_with_the_nearest_last() {
    let mut w = World::new();
    let top = w.idle("top");
    let mid = w.idle("middle");
    let leaf = w.idle("leaf");
    w.part_of(mid, top);
    w.part_of(leaf, mid);
    assert_eq!(levels(&w.at(lv(leaf))).0, names(&["top", "middle"]));
}

#[test]
fn the_levels_path_of_a_part_of_a_top_task_is_that_task() {
    let t = tree();
    assert_eq!(levels(&t.w.at(lv(t.parts[0]))).0, names(&["top"]));
}

#[test]
fn the_levels_list_a_tasks_parts_when_it_is_itself_a_part() {
    let mut w = World::new();
    let top = w.idle("top");
    let mid = w.idle("middle");
    let leaf = w.idle("leaf");
    w.part_of(mid, top);
    w.part_of(leaf, mid);
    let (_, list, _, parts) = levels(&w.at(lv(mid)));
    assert_eq!(
        (tile_tasks(&list), tile_tasks(&parts)),
        (vec![mid], vec![leaf])
    );
}

#[test]
fn a_tile_has_the_tasks_what() {
    let t = tree();
    let (_, list, _, _) = levels(&t.w.at(lv(t.top)));
    assert_eq!(list[1].what, "other top");
}

#[test]
fn a_tile_has_where_the_commitment_stands() {
    let mut t = tree();
    t.w.walk(t.other, &[PROMISE]);
    let (_, list, _, _) = levels(&t.w.at(lv(t.top)));
    assert_eq!(
        (list[0].state, list[1].state),
        (State::Requested, State::Promised)
    );
}

#[test]
fn the_levels_show_a_task_that_has_ended_with_its_state() {
    let mut w = World::new();
    let done = w.finished("done");
    let (_, list, _, _) = levels(&w.at(lv(done)));
    assert_eq!(list[0].state, State::Accepted);
}

#[test]
fn a_tile_names_the_doer_you_for_the_person() {
    let mut w = World::new();
    let q = w.answer("q");
    let (_, list, _, _) = levels(&w.at(lv(q)));
    assert_eq!(list[0].doer, "you");
}

#[test]
fn a_tile_names_the_characters_model_as_the_doer() {
    let t = tree();
    let (_, list, _, _) = levels(&t.w.at(lv(t.top)));
    assert_eq!(list[0].doer, "m");
}

#[test]
fn a_tile_counts_the_tasks_that_are_part_of_it() {
    let t = tree();
    let (_, list, _, _) = levels(&t.w.at(lv(t.top)));
    assert_eq!((list[0].parts, list[1].parts), (3, 0));
}

#[test]
fn a_tile_in_the_parts_counts_its_own_parts() {
    let mut t = tree();
    let extra = t.w.idle("extra");
    t.w.part_of(extra, t.parts[0]);
    let (_, _, _, parts) = levels(&t.w.at(lv(t.top)));
    assert_eq!(
        parts.iter().map(|p| p.parts).collect::<Vec<_>>(),
        vec![1, 0, 0]
    );
}

#[test]
fn a_tile_holds_what_the_person_owes_the_task() {
    let mut w = World::new();
    let q = w.answer("q");
    let a = w.accept("a", "r");
    let c = w.counter("c", "c2");
    let (_, list, _, _) = levels(&w.at(lv(q)));
    assert_eq!(tile_tasks(&list), vec![q, a, c]);
    assert_eq!(
        list.iter().map(|t| t.need).collect::<Vec<_>>(),
        vec![Some(Need::Answer), Some(Need::Accept), Some(Need::Counter)]
    );
}

#[test]
fn a_tile_for_a_task_that_needs_nothing_has_no_need() {
    let t = tree();
    let (_, list, _, _) = levels(&t.w.at(lv(t.top)));
    assert_eq!(list[0].need, None);
}

#[test]
fn a_tile_for_a_task_waiting_on_another_has_no_need() {
    let mut w = World::new();
    let before = w.idle("before");
    let q = w.answer("q");
    w.waits(q, before);
    let (_, list, _, _) = levels(&w.at(lv(q)));
    assert_eq!(list[1].need, None);
}

#[test]
fn the_tiles_of_the_parts_hold_their_needs() {
    let mut w = World::new();
    let top = w.idle("top");
    let q = w.answer("q");
    w.part_of(q, top);
    let (_, _, _, parts) = levels(&w.at(lv(top)));
    assert_eq!(parts[0].need, Some(Need::Answer));
}

// ------------------------------------------- the main view: the tasks shown

/// `top` and the live part `live`; then, for each state of `ENDED`, a part
/// that ended in it.
fn top_with_ended_parts() -> (World, TaskId, TaskId, Vec<TaskId>) {
    let mut w = World::new();
    let top = w.idle("top");
    let live = w.idle("live");
    let gone: Vec<TaskId> = ENDED.iter().map(|&s| w.ended("gone", s)).collect();
    w.part_of(live, top);
    w.parts_of(&gone, top);
    (w, top, live, gone)
}

#[test]
fn the_parts_leave_out_every_task_whose_commitment_has_ended() {
    let (w, top, live, _) = top_with_ended_parts();
    assert_eq!(shown(&w, lv(top)).2, vec![live]);
}

#[test]
fn the_list_of_parts_leaves_out_every_task_whose_commitment_has_ended() {
    let (w, _, live, _) = top_with_ended_parts();
    assert_eq!(shown(&w, lv(live)), (vec![live], 0, vec![]));
}

#[test]
fn each_ended_state_alone_is_left_out_of_the_parts() {
    ENDED.into_iter().for_each(|state| {
        let mut w = World::new();
        let top = w.idle("top");
        let gone = w.ended("gone", state);
        let live = w.idle("live");
        w.parts_of(&[gone, live], top);
        assert_eq!(shown(&w, lv(top)).2, vec![live], "{state:?}");
    });
}

#[test]
fn the_parts_of_a_task_whose_parts_have_all_ended_are_empty() {
    let mut w = World::new();
    let top = w.idle("top");
    let gone: Vec<TaskId> = ENDED.iter().map(|&s| w.ended("gone", s)).collect();
    w.parts_of(&gone, top);
    assert!(shown(&w, lv(top)).2.is_empty());
}

#[test]
fn a_part_that_has_ended_is_left_out_of_the_list_beside_the_task() {
    let mut w = World::new();
    let top = w.idle("top");
    let a = w.idle("a");
    let gone = w.ended("gone", State::Declined);
    let b = w.idle("b");
    w.parts_of(&[a, gone, b], top);
    assert_eq!(shown(&w, lv(b)), (vec![a, b], 1, vec![]));
}

#[test]
fn a_top_task_that_has_ended_is_left_out_of_the_list_of_top_tasks() {
    let mut w = World::new();
    w.ended("gone", State::Withdrawn);
    let a = w.idle("a");
    w.ended("lapsed", State::Lapsed);
    let b = w.idle("b");
    assert_eq!(shown(&w, lv(b)), (vec![a, b], 1, vec![]));
    assert_eq!(shown(&w, lv(a)).0, vec![a, b]);
}

#[test]
fn the_ended_task_the_person_is_on_stands_last_in_the_list_of_parts() {
    let mut w = World::new();
    let top = w.idle("top");
    let gone = w.ended("gone", State::Released);
    let a = w.idle("a");
    let q = w.answer("q");
    w.parts_of(&[gone, a, q], top);
    assert_eq!(shown(&w, lv(gone)), (vec![q, a, gone], 2, vec![]));
}

#[test]
fn the_ended_task_the_person_is_on_stands_last_in_the_list_of_top_tasks() {
    let mut w = World::new();
    let gone = w.ended("gone", State::Accepted);
    let a = w.idle("a");
    let b = w.idle("b");
    assert_eq!(shown(&w, lv(gone)), (vec![a, b, gone], 2, vec![]));
}

#[test]
fn the_ended_task_the_person_is_on_stands_after_the_tasks_that_cannot_go_on() {
    let mut w = World::new();
    let top = w.idle("top");
    let gone = w.ended("gone", State::Declined);
    let blocker = w.idle("blocker");
    let stuck = w.idle("stuck");
    w.waits(stuck, blocker);
    w.parts_of(&[gone, stuck], top);
    assert_eq!(shown(&w, lv(gone)).0, vec![stuck, gone]);
}

#[test]
fn an_ended_task_the_person_is_on_is_the_only_one_in_its_list_when_it_stands_alone() {
    let mut w = World::new();
    let gone = w.ended("gone", State::Lapsed);
    assert_eq!(shown(&w, lv(gone)), (vec![gone], 0, vec![]));
}

#[test]
fn the_parts_of_an_ended_task_the_person_is_on_are_its_parts_that_have_not_ended() {
    let mut w = World::new();
    let gone = w.ended("gone", State::Accepted);
    let live = w.idle("live");
    let over = w.ended("over", State::Declined);
    w.parts_of(&[over, live], gone);
    assert_eq!(shown(&w, lv(gone)).2, vec![live]);
}

/// `top` with these parts, added in this order: a task that cannot go on
/// (it waits on `blocker`), one that can go on at priority 1, one the person
/// owes an answer, one that can go on at priority 5, and a second that cannot.
struct Groups {
    w: World,
    top: TaskId,
    stuck1: TaskId,
    low: TaskId,
    q: TaskId,
    high: TaskId,
    stuck2: TaskId,
}

fn groups() -> Groups {
    let mut w = World::new();
    let top = w.idle("top");
    let blocker = w.idle("blocker");
    let stuck1 = w.idle("stuck1");
    let low = w.idle("low");
    let q = w.answer("q");
    let high = w.idle("high");
    let stuck2 = w.idle("stuck2");
    w.waits(stuck1, blocker);
    w.waits(stuck2, blocker);
    w.priority(low, 1);
    w.priority(high, 5);
    w.parts_of(&[stuck1, low, q, high, stuck2], top);
    Groups {
        w,
        top,
        stuck1,
        low,
        q,
        high,
        stuck2,
    }
}

#[test]
fn the_parts_come_in_three_groups_the_needs_then_those_that_can_go_on_then_the_rest() {
    let g = groups();
    assert_eq!(
        shown(&g.w, lv(g.top)).2,
        vec![g.q, g.high, g.low, g.stuck1, g.stuck2]
    );
}

#[test]
fn the_list_of_parts_comes_in_the_same_three_groups_and_current_follows_it() {
    let g = groups();
    let (list, current, _) = shown(&g.w, lv(g.low));
    assert_eq!(list, vec![g.q, g.high, g.low, g.stuck1, g.stuck2]);
    assert_eq!(current, 2);
}

#[test]
fn a_task_that_needs_the_person_stands_before_a_task_at_work_added_earlier() {
    let mut w = World::new();
    let top = w.idle("top");
    let at_work = w.idle("at work");
    let q = w.answer("q");
    w.priority(at_work, 9);
    w.parts_of(&[at_work, q], top);
    assert_eq!(shown(&w, lv(top)).2, vec![q, at_work]);
}

#[test]
fn the_needs_come_in_the_order_of_the_needs() {
    let mut w = World::new();
    let top = w.idle("top");
    let q0 = w.answer("q0");
    let a = w.accept("a", "r");
    let q2 = w.answer("q2");
    w.priority(a, 3);
    w.priority(q2, 7);
    w.parts_of(&[q0, a, q2], top);
    assert_eq!(shown(&w, lv(top)).2, vec![q2, a, q0]);
}

#[test]
fn the_tasks_that_can_go_on_come_in_the_order_of_by_priority() {
    let mut w = World::new();
    let top = w.idle("top");
    let plain = w.idle("plain");
    let waited = w.idle("waited on");
    let urgent = w.idle("urgent");
    let waiter = w.idle("waiter");
    w.waits(waiter, waited);
    w.priority(urgent, 2);
    w.parts_of(&[plain, waited, urgent], top);
    assert_eq!(shown(&w, lv(top)).2, vec![urgent, waited, plain]);
}

#[test]
fn the_tasks_that_cannot_go_on_come_in_the_order_added_whatever_their_priority() {
    let mut g = groups();
    g.w.priority(g.stuck2, 9);
    g.w.priority(g.stuck1, 1);
    assert_eq!(shown(&g.w, lv(g.top)).2[3..], [g.stuck1, g.stuck2]);
}

#[test]
fn the_top_tasks_come_in_the_same_three_groups() {
    let mut w = World::new();
    let blocker = w.idle("blocker");
    let stuck = w.idle("stuck");
    let q = w.answer("q");
    let high = w.idle("high");
    w.waits(stuck, blocker);
    w.priority(high, 5);
    let gone = w.ended("gone", State::Declined);
    assert_eq!(shown(&w, lv(q)), (vec![q, high, blocker, stuck], 0, vec![]));
    assert_eq!(shown(&w, lv(gone)).0, vec![q, high, blocker, stuck, gone]);
}

#[test]
fn a_tile_counts_only_the_parts_that_have_not_ended() {
    let (mut w, top, _, _) = top_with_ended_parts();
    let (_, list, _, _) = levels(&w.at(lv(top)));
    assert_eq!(list[0].parts, 1);
    let extra = w.idle("extra");
    w.part_of(extra, top);
    let (_, list, _, _) = levels(&w.at(lv(top)));
    assert_eq!(list[0].parts, 2);
}

#[test]
fn a_tile_counts_no_parts_when_every_part_has_ended() {
    let mut w = World::new();
    let top = w.idle("top");
    let gone: Vec<TaskId> = ENDED.iter().map(|&s| w.ended("gone", s)).collect();
    w.parts_of(&gone, top);
    let (_, list, _, _) = levels(&w.at(lv(top)));
    assert_eq!(list[0].parts, 0);
}

#[test]
fn a_tile_in_the_parts_counts_only_its_own_parts_that_have_not_ended() {
    let mut w = World::new();
    let top = w.idle("top");
    let mid = w.idle("mid");
    let live = w.idle("live");
    let gone = w.ended("gone", State::Withdrawn);
    w.part_of(mid, top);
    w.parts_of(&[gone, live], mid);
    let (_, _, _, parts) = levels(&w.at(lv(top)));
    assert_eq!(parts[0].parts, 1);
}

#[test]
fn the_tile_of_the_ended_task_the_person_is_on_counts_its_parts_that_have_not_ended() {
    let mut w = World::new();
    let gone = w.ended("gone", State::Accepted);
    let live = w.idle("live");
    let over = w.ended("over", State::Lapsed);
    w.parts_of(&[live, over], gone);
    let (_, list, _, _) = levels(&w.at(lv(gone)));
    assert_eq!(list[0].parts, 1);
}

// ------------------------------------------------------- the list at the side

#[test]
fn the_list_at_the_side_holds_the_needs_that_are_not_among_the_cards_in_order() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    w.priority(q[0], 5);
    let s = w.at(pass(q[0]));
    assert_eq!(
        lines(&s.then),
        vec![need_note(q[1], Need::Answer), need_note(q[2], Need::Answer)]
    );
}

#[test]
fn a_line_of_the_list_has_its_task_and_its_what() {
    let mut w = World::new();
    let q = answers(&mut w, 2);
    w.priority(q[0], 5);
    let s = w.at(pass(q[0]));
    assert_eq!((s.then[0].task, s.then[0].what.as_str()), (q[1], "q1"));
}

#[test]
fn the_cards_are_not_in_the_list_at_the_side() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    let s = w.at(pass(q[0]));
    assert!(s.then.is_empty());
}

#[test]
fn the_notes_in_the_first_part_name_each_need() {
    let mut w = World::new();
    let q = w.answer("q");
    let a = w.accept("a", "r");
    let c = w.counter("c", "c2");
    w.priority(q, 3);
    w.priority(a, 2);
    w.priority(c, 1);
    let s = w.at(pass(q));
    assert_eq!(
        lines(&s.then),
        vec![need_note(a, Need::Accept), need_note(c, Need::Counter)]
    );
}

#[test]
fn outside_the_pass_the_first_part_holds_every_one_of_the_needs() {
    let mut w = World::new();
    let top = w.idle("top");
    let q = answers(&mut w, 3);
    let s = w.at(lv(top));
    assert_eq!(
        lines(&s.then),
        q.iter()
            .map(|&t| need_note(t, Need::Answer))
            .collect::<Vec<_>>()
    );
}

#[test]
fn the_first_part_keeps_its_first_five_lines_and_counts_the_rest() {
    let mut w = World::new();
    let top = w.idle("top");
    let q = answers(&mut w, 8);
    let s = w.at(lv(top));
    assert_eq!(THEN_MOST, 5);
    assert_eq!(
        s.then.iter().map(|l| l.task).collect::<Vec<_>>(),
        q[0..5].to_vec()
    );
    assert_eq!(s.then_more, 3);
}

#[test]
fn the_first_part_with_exactly_five_lines_leaves_none_out() {
    let mut w = World::new();
    let top = w.idle("top");
    answers(&mut w, 5);
    let s = w.at(lv(top));
    assert_eq!((s.then.len(), s.then_more), (5, 0));
}

#[test]
fn the_first_part_with_six_lines_leaves_one_out() {
    let mut w = World::new();
    let top = w.idle("top");
    answers(&mut w, 6);
    let s = w.at(lv(top));
    assert_eq!((s.then.len(), s.then_more), (5, 1));
}

#[test]
fn the_first_part_limit_counts_what_is_left_after_the_cards() {
    let mut w = World::new();
    let q = answers(&mut w, 8);
    w.priority(q[0], 5);
    let s = w.at(pass(q[0]));
    assert_eq!((s.then.len(), s.then_more), (5, 2));
}

#[test]
fn the_first_part_with_fewer_than_five_lines_leaves_none_out() {
    let mut w = World::new();
    let top = w.idle("top");
    answers(&mut w, 2);
    let s = w.at(lv(top));
    assert_eq!((s.then.len(), s.then_more), (2, 0));
}

#[test]
fn the_second_part_holds_the_tasks_that_can_go_on_with_their_doers() {
    let mut w = World::new();
    let a = w.idle("a");
    let b = w.idle("b");
    let s = w.start();
    assert_eq!(
        lines(&s.working),
        vec![doer_note(a, "m"), doer_note(b, "m")]
    );
}

#[test]
fn a_task_of_the_person_that_needs_nothing_has_you_as_its_doer_note() {
    let mut w = World::new();
    let id = w.add("mine", DoneWhen::Check, Doer::Person, Writer::Person);
    w.walk(id, &[PROMISE]);
    w.task(id).report_done(what("r")).expect("a report");
    let s = w.start();
    assert_eq!(lines(&s.working), vec![doer_note(id, "you")]);
}

#[test]
fn a_task_that_cannot_go_on_yet_has_the_note_waits() {
    let mut w = World::new();
    let a = w.idle("a");
    let b = w.idle("b");
    w.waits(b, a);
    let s = w.start();
    assert_eq!(lines(&s.working), vec![doer_note(a, "m"), waits_note(b)]);
}

#[test]
fn a_task_waiting_on_one_that_is_done_but_not_accepted_waits() {
    let mut w = World::new();
    let a = w.idle("a");
    w.walk(a, &[PROMISE]);
    w.task(a).report_done(what("r")).expect("a report");
    let b = w.idle("b");
    w.waits(b, a);
    let s = w.start();
    assert_eq!(lines(&s.working), vec![doer_note(a, "m"), waits_note(b)]);
}

#[test]
fn the_second_part_leaves_out_tasks_that_have_ended() {
    let mut w = World::new();
    w.finished("done");
    let a = w.idle("a");
    let s = w.start();
    assert_eq!(lines(&s.working), vec![doer_note(a, "m")]);
}

#[test]
fn the_second_part_leaves_out_the_tasks_that_need_the_person() {
    let mut w = World::new();
    let q = w.answer("q");
    let a = w.idle("a");
    let s = w.at(lv(q));
    assert_eq!(lines(&s.working), vec![doer_note(a, "m")]);
}

#[test]
fn the_second_part_leaves_out_the_cards_in_the_pass() {
    let mut w = World::new();
    let q = answers(&mut w, 2);
    let s = w.at(pass(q[0]));
    assert!(s.working.is_empty());
}

#[test]
fn the_second_part_puts_the_tasks_that_can_go_on_in_the_order_of_priority() {
    let mut w = World::new();
    let a = w.idle("a");
    let b = w.idle("b");
    let c = w.idle("c");
    w.priority(c, 2);
    w.priority(b, 1);
    let s = w.start();
    assert_eq!(
        lines(&s.working),
        vec![doer_note(c, "m"), doer_note(b, "m"), doer_note(a, "m")]
    );
}

#[test]
fn the_second_part_puts_the_tasks_that_can_go_on_before_the_ones_that_cannot() {
    let mut w = World::new();
    let blocked = w.idle("blocked");
    let free = w.idle("free");
    w.waits(blocked, free);
    let s = w.start();
    assert_eq!(
        lines(&s.working),
        vec![doer_note(free, "m"), waits_note(blocked)]
    );
}

#[test]
fn the_tasks_that_cannot_go_on_come_in_the_order_added_not_the_order_of_priority() {
    let mut w = World::new();
    let gate = w.idle("gate");
    let b = w.idle("b");
    let c = w.idle("c");
    w.waits(b, gate);
    w.waits(c, gate);
    w.priority(c, 9);
    let s = w.start();
    assert_eq!(
        lines(&s.working),
        vec![doer_note(gate, "m"), waits_note(b), waits_note(c)]
    );
}

#[test]
fn the_second_part_keeps_its_first_eight_lines_and_counts_the_rest() {
    let mut w = World::new();
    let ids: Vec<TaskId> = (0..11).map(|i| w.idle(&format!("t{i}"))).collect();
    let s = w.start();
    assert_eq!(WORKING_MOST, 8);
    assert_eq!(
        s.working.iter().map(|l| l.task).collect::<Vec<_>>(),
        ids[0..8].to_vec()
    );
    assert_eq!(s.working_more, 3);
}

#[test]
fn the_second_part_with_exactly_eight_lines_leaves_none_out() {
    let mut w = World::new();
    (0..8).into_iter().for_each(|i| {
        w.idle(&format!("t{i}"));
    });
    let s = w.start();
    assert_eq!((s.working.len(), s.working_more), (8, 0));
}

#[test]
fn the_second_part_with_nine_lines_leaves_one_out() {
    let mut w = World::new();
    (0..9).into_iter().for_each(|i| {
        w.idle(&format!("t{i}"));
    });
    let s = w.start();
    assert_eq!((s.working.len(), s.working_more), (8, 1));
}

#[test]
fn the_second_part_with_fewer_than_eight_lines_leaves_none_out() {
    let mut w = World::new();
    (0..3).into_iter().for_each(|i| {
        w.idle(&format!("t{i}"));
    });
    let s = w.start();
    assert_eq!((s.working.len(), s.working_more), (3, 0));
}

#[test]
fn the_limit_of_the_second_part_cuts_the_tasks_that_cannot_go_on_first() {
    let mut w = World::new();
    let gate = w.idle("gate");
    let free: Vec<TaskId> = (0..6).map(|i| w.idle(&format!("f{i}"))).collect();
    let b1 = w.idle("b1");
    let b2 = w.idle("b2");
    let b3 = w.idle("b3");
    [b1, b2, b3].into_iter().for_each(|b| {
        w.waits(b, gate);
    });
    let s = w.start();
    let mut expected = vec![doer_note(gate, "m")];
    expected.extend(free.iter().map(|&t| doer_note(t, "m")));
    expected.push(waits_note(b1));
    assert_eq!(lines(&s.working), expected);
    assert_eq!(s.working_more, 2);
}

#[test]
fn the_two_parts_have_their_own_limits() {
    let mut w = World::new();
    let top = w.idle("top");
    answers(&mut w, 7);
    (0..10).into_iter().for_each(|i| {
        w.idle(&format!("t{i}"));
    });
    let s = w.at(lv(top));
    assert_eq!(
        (s.then.len(), s.then_more, s.working.len(), s.working_more),
        (5, 2, 8, 3)
    );
}

#[test]
fn a_task_in_the_levels_that_needs_the_person_also_stands_in_the_first_part() {
    let mut w = World::new();
    let q = w.answer("q");
    let s = w.at(lv(q));
    assert_eq!(lines(&s.then), vec![need_note(q, Need::Answer)]);
}

#[test]
fn at_the_start_of_an_empty_graph_the_list_at_the_side_is_empty() {
    let s = World::new().start();
    assert_eq!((s.then.len(), s.working.len()), (0, 0));
}

// ------------------------------------------------------------ the moves: pass

/// root (part of none) with parts: a question, two tasks to accept, a
/// counter, a task to accept. The root is the first top task.
struct Fix {
    w: World,
    root: TaskId,
    q: TaskId,
    a1: TaskId,
    c2: TaskId,
    a3: TaskId,
}

fn fix() -> Fix {
    let mut w = World::new();
    let root = w.idle("root");
    let q = w.answer("q");
    let a1 = w.accept("a1", "r1");
    let c2 = w.counter("c2", "c2 offer");
    let a3 = w.accept("a3", "r3");
    [q, a1, c2, a3].into_iter().for_each(|x| {
        w.part_of(x, root);
    });
    Fix {
        w,
        root,
        q,
        a1,
        c2,
        a3,
    }
}

fn moves(w: &World, at: At) -> Moves {
    w.at(at).moves
}

/// The send move of a question: `Send`, writing the answer, then the start.
fn send(task: TaskId) -> Option<Move> {
    write("Send", task, Decision::Answer, At::Start)
}

#[test]
fn on_a_task_to_accept_in_the_middle_each_swipe_has_its_move() {
    let f = fix();
    assert_eq!(
        moves(&f.w, pass(f.a1)),
        Moves {
            up: go("Previous", pass(f.q)),
            down: go("Next", pass(f.c2)),
            left: go("Refine", pend(f.a1, Decision::No)),
            right: go("Accept", pend(f.a1, Decision::Yes)),
            send: None,
        }
    );
}

#[test]
fn on_a_counter_in_the_middle_only_accept_is_there_to_the_right() {
    let f = fix();
    assert_eq!(
        moves(&f.w, pass(f.c2)),
        Moves {
            up: go("Previous", pass(f.a1)),
            down: go("Next", pass(f.a3)),
            left: None,
            right: go("Accept", pend(f.c2, Decision::Yes)),
            send: None,
        }
    );
}

#[test]
fn on_a_question_at_the_first_place_neither_side_nor_up_does_anything() {
    let f = fix();
    assert_eq!(
        moves(&f.w, pass(f.q)),
        Moves {
            up: None,
            down: go("Next", pass(f.a1)),
            left: None,
            right: None,
            send: send(f.q),
        }
    );
}

#[test]
fn on_a_task_to_accept_at_the_last_place_down_goes_to_the_levels_on_the_first_top_task() {
    let f = fix();
    assert_eq!(
        moves(&f.w, pass(f.a3)),
        Moves {
            up: go("Previous", pass(f.c2)),
            down: go("Later", lv(f.root)),
            left: go("Refine", pend(f.a3, Decision::No)),
            right: go("Accept", pend(f.a3, Decision::Yes)),
            send: None,
        }
    );
}

#[test]
fn on_a_question_in_the_middle_up_and_down_move_along_the_needs() {
    let mut w = World::new();
    let a = w.accept("a", "r");
    let q = w.answer("q");
    let b = w.accept("b", "r");
    assert_eq!(
        moves(&w, pass(q)),
        Moves {
            up: go("Previous", pass(a)),
            down: go("Next", pass(b)),
            left: None,
            right: None,
            send: send(q),
        }
    );
}

#[test]
fn on_the_only_need_up_does_nothing_and_down_goes_to_the_levels() {
    let mut w = World::new();
    let top = w.idle("top");
    let q = w.answer("q");
    w.part_of(q, top);
    assert_eq!(
        moves(&w, pass(q)),
        Moves {
            up: None,
            down: go("Later", lv(top)),
            left: None,
            right: None,
            send: send(q),
        }
    );
}

#[test]
fn next_goes_to_the_next_need_when_it_shares_the_main_view() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    assert_eq!(moves(&w, pass(q[0])).down, go("Next", pass(q[1])));
}

#[test]
fn previous_goes_to_the_need_before_even_when_it_shares_the_main_view() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    assert_eq!(moves(&w, pass(q[2])).up, go("Previous", pass(q[1])));
}

#[test]
fn the_moves_follow_the_order_of_the_needs_not_the_order_added() {
    let mut w = World::new();
    let q = answers(&mut w, 3);
    w.priority(q[2], 9);
    assert_eq!(moves(&w, pass(q[0])).up, go("Previous", pass(q[2])));
    assert_eq!(moves(&w, pass(q[0])).down, go("Next", pass(q[1])));
}

#[test]
fn the_moves_use_the_place_after_the_rules_so_a_dropped_pending_answer_changes_nothing() {
    let mut w = World::new();
    let q = w.answer("q");
    assert_eq!(moves(&w, pend(q, Decision::Yes)), moves(&w, pass(q)));
}

#[test]
fn the_moves_use_the_place_after_the_rules_for_a_no_dropped_from_a_counter() {
    let mut w = World::new();
    let c = w.counter("c", "c2");
    assert_eq!(moves(&w, pend(c, Decision::No)), moves(&w, pass(c)));
}

#[test]
fn the_moves_of_a_place_that_does_not_hold_are_those_of_the_first_need() {
    let f = fix();
    assert_eq!(moves(&f.w, pass(f.root)), moves(&f.w, pass(f.q)));
}

#[test]
fn the_moves_at_the_start_with_needs_are_those_of_the_first_need() {
    let f = fix();
    assert_eq!(f.w.start().moves, moves(&f.w, pass(f.q)));
}

// ------------------------------------------------------ the moves: down and send

/// A first top task, then `n` questions, all tied in the order of the needs.
fn tied_questions(n: usize) -> (World, TaskId, Vec<TaskId>) {
    let mut w = World::new();
    let top = w.idle("top");
    let q = answers(&mut w, n);
    (w, top, q)
}

#[test]
fn down_says_next_on_the_third_of_four_cards_of_a_view() {
    let (w, _, q) = tied_questions(4);
    assert_eq!(moves(&w, pass(q[2])).down, go("Next", pass(q[3])));
}

#[test]
fn down_says_later_on_the_last_card_of_a_full_view_when_the_next_need_is_in_another_view() {
    let (w, _, q) = tied_questions(6);
    assert_eq!(moves(&w, pass(q[3])).down, go("Later", pass(q[4])));
}

#[test]
fn down_says_next_between_the_cards_of_the_second_view() {
    let (w, _, q) = tied_questions(6);
    assert_eq!(moves(&w, pass(q[4])).down, go("Next", pass(q[5])));
}

#[test]
fn down_says_later_on_the_last_card_of_a_shared_view_that_is_the_last_place() {
    let (w, top, q) = tied_questions(3);
    assert_eq!(moves(&w, pass(q[2])).down, go("Later", lv(top)));
}

#[test]
fn down_says_later_on_a_view_of_one_card() {
    let (mut w, _, q) = tied_questions(3);
    w.priority(q[0], 9);
    assert_eq!(card_tasks(&w.at(pass(q[0]))), vec![q[0]]);
    assert_eq!(moves(&w, pass(q[0])).down, go("Later", pass(q[1])));
}

#[test]
fn down_says_later_when_the_next_need_has_a_different_count_of_waiters() {
    let (mut w, _, q) = tied_questions(3);
    let b = w.idle("waiter");
    w.waits(b, q[0]);
    assert_eq!(moves(&w, pass(q[0])).down, go("Later", pass(q[1])));
    assert_eq!(moves(&w, pass(q[1])).down, go("Next", pass(q[2])));
}

#[test]
fn down_says_next_on_a_task_to_accept_and_on_a_counter_that_share_a_view() {
    let f = fix();
    assert_eq!(moves(&f.w, pass(f.a1)).down, go("Next", pass(f.c2)));
    assert_eq!(moves(&f.w, pass(f.c2)).down, go("Next", pass(f.a3)));
}

#[test]
fn up_says_previous_across_two_views() {
    let (w, _, q) = tied_questions(6);
    assert_eq!(moves(&w, pass(q[4])).up, go("Previous", pass(q[3])));
}

#[test]
fn send_on_a_question_writes_the_answer_and_goes_to_the_start() {
    let f = fix();
    assert_eq!(
        moves(&f.w, pass(f.q)).send,
        write("Send", f.q, Decision::Answer, At::Start)
    );
}

#[test]
fn send_on_a_question_goes_to_the_start_whatever_its_place() {
    let (w, _, q) = tied_questions(3);
    q.into_iter().for_each(|task| {
        assert_eq!(moves(&w, pass(task)).send, send(task));
    });
}

#[test]
fn send_on_a_task_to_accept_does_nothing() {
    let f = fix();
    assert_eq!(moves(&f.w, pass(f.a1)).send, None);
}

#[test]
fn send_on_a_counter_does_nothing() {
    let f = fix();
    assert_eq!(moves(&f.w, pass(f.c2)).send, None);
}

#[test]
fn send_with_a_yes_pending_does_nothing() {
    let f = fix();
    assert_eq!(moves(&f.w, pend(f.a1, Decision::Yes)).send, None);
    assert_eq!(moves(&f.w, pend(f.c2, Decision::Yes)).send, None);
}

#[test]
fn send_with_a_no_pending_does_nothing() {
    let f = fix();
    assert_eq!(moves(&f.w, pend(f.a1, Decision::No)).send, None);
}

#[test]
fn send_in_the_levels_does_nothing_even_on_a_task_that_needs_the_person() {
    let f = fix();
    [f.root, f.q, f.a1].into_iter().for_each(|task| {
        assert_eq!(moves(&f.w, lv(task)).send, None);
    });
}

#[test]
fn send_at_the_start_of_an_empty_graph_does_nothing() {
    assert_eq!(World::new().start().moves.send, None);
}

// ------------------------------------------------- the moves: answer pending

#[test]
fn with_an_answer_pending_the_moves_are_those_of_no_pending_answer() {
    let (w, _, q) = tied_questions(4);
    q.into_iter().for_each(|task| {
        assert_eq!(
            moves(&w, pend(task, Decision::Answer)),
            moves(&w, pass(task))
        );
    });
}

#[test]
fn with_an_answer_pending_the_moves_of_a_question_are_all_five() {
    let f = fix();
    assert_eq!(
        moves(&f.w, pend(f.q, Decision::Answer)),
        Moves {
            up: None,
            down: go("Next", pass(f.a1)),
            left: None,
            right: None,
            send: send(f.q),
        }
    );
}

#[test]
fn with_an_answer_pending_the_down_word_is_still_next_or_later() {
    let (w, top, q) = tied_questions(6);
    let down = |task| moves(&w, pend(task, Decision::Answer)).down;
    assert_eq!(down(q[0]), go("Next", pass(q[1])));
    assert_eq!(down(q[3]), go("Later", pass(q[4])));
    assert_eq!(down(q[5]), go("Later", lv(top)));
}

#[test]
fn an_answer_pending_on_a_task_to_accept_gives_the_moves_of_nothing_pending() {
    let f = fix();
    assert_eq!(
        moves(&f.w, pend(f.a1, Decision::Answer)),
        moves(&f.w, pass(f.a1))
    );
}

#[test]
fn an_answer_pending_on_a_counter_gives_the_moves_of_nothing_pending() {
    let f = fix();
    assert_eq!(
        moves(&f.w, pend(f.c2, Decision::Answer)),
        moves(&f.w, pass(f.c2))
    );
}

#[test]
fn with_a_yes_pending_left_takes_it_back_and_right_does_nothing() {
    let f = fix();
    let m = moves(&f.w, pend(f.a1, Decision::Yes));
    assert_eq!(m.left, go("Take back", pass(f.a1)));
    assert_eq!(m.right, None);
}

#[test]
fn with_a_no_pending_right_takes_it_back_and_left_does_nothing() {
    let f = fix();
    let m = moves(&f.w, pend(f.a1, Decision::No));
    assert_eq!(m.right, go("Take back", pass(f.a1)));
    assert_eq!(m.left, None);
}

#[test]
fn with_a_yes_pending_down_writes_the_yes_and_goes_to_the_next_need() {
    let f = fix();
    let m = moves(&f.w, pend(f.a1, Decision::Yes));
    assert_eq!(m.down, write("Next", f.a1, Decision::Yes, pass(f.c2)));
}

#[test]
fn with_a_yes_pending_up_writes_the_yes_and_goes_to_the_need_before() {
    let f = fix();
    let m = moves(&f.w, pend(f.a1, Decision::Yes));
    assert_eq!(m.up, write("Previous", f.a1, Decision::Yes, pass(f.q)));
}

#[test]
fn with_a_no_pending_down_writes_the_no_and_goes_to_the_next_need() {
    let f = fix();
    let m = moves(&f.w, pend(f.a1, Decision::No));
    assert_eq!(m.down, write("Next", f.a1, Decision::No, pass(f.c2)));
}

#[test]
fn with_a_no_pending_up_writes_the_no_and_goes_to_the_need_before() {
    let f = fix();
    let m = moves(&f.w, pend(f.a1, Decision::No));
    assert_eq!(m.up, write("Previous", f.a1, Decision::No, pass(f.q)));
}

#[test]
fn with_a_yes_pending_on_a_counter_the_moves_are_take_back_next_and_previous() {
    let f = fix();
    assert_eq!(
        moves(&f.w, pend(f.c2, Decision::Yes)),
        Moves {
            up: write("Previous", f.c2, Decision::Yes, pass(f.a1)),
            down: write("Next", f.c2, Decision::Yes, pass(f.a3)),
            left: go("Take back", pass(f.c2)),
            right: None,
            send: None,
        }
    );
}

#[test]
fn with_an_answer_pending_at_the_first_place_up_does_nothing() {
    let mut w = World::new();
    let a0 = w.accept("a0", "r");
    let a1 = w.accept("a1", "r");
    let m = moves(&w, pend(a0, Decision::Yes));
    assert_eq!(m.up, None);
    assert_eq!(m.down, write("Next", a0, Decision::Yes, pass(a1)));
}

#[test]
fn with_a_no_pending_at_the_first_place_up_does_nothing() {
    let mut w = World::new();
    let a0 = w.accept("a0", "r");
    w.accept("a1", "r");
    assert_eq!(moves(&w, pend(a0, Decision::No)).up, None);
}

#[test]
fn with_a_yes_pending_at_the_last_place_down_writes_it_and_goes_to_the_start() {
    let mut w = World::new();
    let a0 = w.accept("a0", "r");
    let a1 = w.accept("a1", "r");
    let m = moves(&w, pend(a1, Decision::Yes));
    assert_eq!(m.down, write("Next", a1, Decision::Yes, At::Start));
    assert_eq!(m.up, write("Previous", a1, Decision::Yes, pass(a0)));
}

#[test]
fn with_a_no_pending_at_the_last_place_down_writes_it_and_goes_to_the_start() {
    let mut w = World::new();
    w.accept("a0", "r");
    let a1 = w.accept("a1", "r");
    let m = moves(&w, pend(a1, Decision::No));
    assert_eq!(m.down, write("Next", a1, Decision::No, At::Start));
}

#[test]
fn with_a_yes_pending_on_a_counter_at_the_last_place_down_goes_to_the_start() {
    let mut w = World::new();
    w.counter("c0", "o0");
    let c1 = w.counter("c1", "o1");
    let m = moves(&w, pend(c1, Decision::Yes));
    assert_eq!(m.down, write("Next", c1, Decision::Yes, At::Start));
}

#[test]
fn with_an_answer_pending_on_the_only_need_up_does_nothing_and_down_goes_to_the_start() {
    let mut w = World::new();
    let a = w.accept("a", "r");
    assert_eq!(
        moves(&w, pend(a, Decision::Yes)),
        Moves {
            up: None,
            down: write("Next", a, Decision::Yes, At::Start),
            left: go("Take back", pass(a)),
            right: None,
            send: None,
        }
    );
}

// ------------------------------------------------------------ the moves: levels

/// top (a, b with a part d under b), other top.
struct Lv {
    w: World,
    top: TaskId,
    a: TaskId,
    b: TaskId,
    d: TaskId,
    other: TaskId,
}

fn lv_fix() -> Lv {
    let mut w = World::new();
    let top = w.idle("top");
    let a = w.idle("a");
    let b = w.idle("b");
    let d = w.idle("d");
    let other = w.idle("other");
    w.part_of(a, top);
    w.part_of(b, top);
    w.part_of(d, b);
    Lv {
        w,
        top,
        a,
        b,
        d,
        other,
    }
}

#[test]
fn in_the_levels_on_the_first_of_a_list_up_does_nothing() {
    let l = lv_fix();
    let m = moves(&l.w, lv(l.a));
    assert_eq!(m.up, None);
}

#[test]
fn in_the_levels_on_the_first_of_a_list_down_goes_to_the_next() {
    let l = lv_fix();
    assert_eq!(moves(&l.w, lv(l.a)).down, go("Down", lv(l.b)));
}

#[test]
fn in_the_levels_on_the_last_of_a_list_down_does_nothing_and_up_goes_to_the_one_before() {
    let l = lv_fix();
    let m = moves(&l.w, lv(l.b));
    assert_eq!(m.down, None);
    assert_eq!(m.up, go("Up", lv(l.a)));
}

#[test]
fn in_the_levels_on_a_task_with_parts_right_goes_to_its_first_part() {
    let l = lv_fix();
    assert_eq!(moves(&l.w, lv(l.b)).right, go("Parts", lv(l.d)));
}

#[test]
fn in_the_levels_right_goes_to_the_first_part_in_the_order_added_not_linked() {
    let mut w = World::new();
    let top = w.idle("top");
    let x = w.idle("x");
    let y = w.idle("y");
    w.parts_of(&[y, x], top);
    assert_eq!(moves(&w, lv(top)).right, go("Parts", lv(x)));
}

#[test]
fn in_the_levels_on_a_task_with_no_parts_right_does_nothing() {
    let l = lv_fix();
    assert_eq!(moves(&l.w, lv(l.a)).right, None);
}

#[test]
fn in_the_levels_on_a_part_left_goes_to_its_larger_task() {
    let l = lv_fix();
    assert_eq!(moves(&l.w, lv(l.a)).left, go("Larger", lv(l.top)));
}

#[test]
fn in_the_levels_on_a_deeper_part_left_goes_to_its_own_larger_task() {
    let l = lv_fix();
    assert_eq!(moves(&l.w, lv(l.d)).left, go("Larger", lv(l.b)));
}

#[test]
fn in_the_levels_on_a_task_alone_in_its_list_up_and_down_do_nothing() {
    let l = lv_fix();
    let m = moves(&l.w, lv(l.d));
    assert_eq!((m.up, m.down, m.right), (None, None, None));
}

#[test]
fn in_the_levels_on_a_top_task_up_and_down_move_along_the_top_tasks() {
    let l = lv_fix();
    assert_eq!(moves(&l.w, lv(l.top)).down, go("Down", lv(l.other)));
    assert_eq!(moves(&l.w, lv(l.other)).up, go("Up", lv(l.top)));
}

#[test]
fn in_the_levels_on_the_first_top_task_up_does_nothing() {
    let l = lv_fix();
    assert_eq!(moves(&l.w, lv(l.top)).up, None);
}

#[test]
fn in_the_levels_on_the_last_top_task_down_does_nothing() {
    let l = lv_fix();
    assert_eq!(moves(&l.w, lv(l.other)).down, None);
}

#[test]
fn in_the_levels_on_a_middle_task_up_and_down_go_to_its_neighbours() {
    let mut w = World::new();
    let top = w.idle("top");
    let p: Vec<TaskId> = (0..3).map(|i| w.idle(&format!("p{i}"))).collect();
    p.iter().for_each(|&x| {
        w.part_of(x, top);
    });
    let m = moves(&w, lv(p[1]));
    assert_eq!(m.up, go("Up", lv(p[0])));
    assert_eq!(m.down, go("Down", lv(p[2])));
}

#[test]
fn in_the_levels_on_a_top_task_with_nothing_needing_the_person_left_does_nothing() {
    let l = lv_fix();
    assert_eq!(moves(&l.w, lv(l.top)).left, None);
}

#[test]
fn in_the_levels_on_a_top_task_that_needs_the_person_left_goes_to_the_pass_on_it() {
    let mut w = World::new();
    let q0 = w.answer("q0");
    let q1 = w.answer("q1");
    assert_eq!(moves(&w, lv(q1)).left, go("Needs you", pass(q1)));
    assert_eq!(moves(&w, lv(q0)).left, go("Needs you", pass(q0)));
}

#[test]
fn in_the_levels_on_a_top_task_that_needs_nothing_left_goes_to_the_pass_on_the_first_need() {
    let mut w = World::new();
    let top = w.idle("top");
    let q = answers(&mut w, 2);
    assert_eq!(moves(&w, lv(top)).left, go("Needs you", pass(q[0])));
}

#[test]
fn in_the_levels_on_a_part_that_needs_the_person_left_still_goes_to_the_larger_task() {
    let mut w = World::new();
    let top = w.idle("top");
    let q = w.answer("q");
    w.part_of(q, top);
    assert_eq!(moves(&w, lv(q)).left, go("Larger", lv(top)));
}

#[test]
fn in_the_levels_the_swipe_to_the_pass_carries_no_pending_answer() {
    let mut w = World::new();
    let a = w.accept("a", "r");
    assert_eq!(moves(&w, lv(a)).left, go("Needs you", pass(a)));
}

#[test]
fn in_the_levels_all_four_moves_together_for_a_middle_part_with_parts() {
    let mut w = World::new();
    let top = w.idle("top");
    let first = w.idle("first");
    let mid = w.idle("mid");
    let last = w.idle("last");
    let sub = w.idle("sub");
    [first, mid, last].into_iter().for_each(|x| {
        w.part_of(x, top);
    });
    w.part_of(sub, mid);
    assert_eq!(
        moves(&w, lv(mid)),
        Moves {
            up: go("Up", lv(first)),
            down: go("Down", lv(last)),
            left: go("Larger", lv(top)),
            right: go("Parts", lv(sub)),
            send: None,
        }
    );
}

#[test]
fn the_start_goes_to_the_levels_and_its_moves_are_those_of_the_first_top_task() {
    let l = lv_fix();
    assert_eq!(l.w.start().moves, moves(&l.w, lv(l.top)));
}

/// `top` with these parts, added in this order: a task at work `g1`, a task
/// the person owes an answer `q`, and a task at work `g2`. The order shown
/// is `q`, `g1`, `g2`.
fn shown_order() -> (World, TaskId, [TaskId; 3]) {
    let mut w = World::new();
    let top = w.idle("top");
    let g1 = w.idle("g1");
    let q = w.answer("q");
    let g2 = w.idle("g2");
    w.parts_of(&[g1, q, g2], top);
    (w, top, [q, g1, g2])
}

#[test]
fn in_the_levels_right_goes_to_the_first_task_of_the_parts_under_the_new_order() {
    let (w, top, [q, _, _]) = shown_order();
    assert_eq!(moves(&w, lv(top)).right, go("Parts", lv(q)));
}

#[test]
fn in_the_levels_right_skips_a_part_that_has_ended() {
    let mut w = World::new();
    let top = w.idle("top");
    let gone = w.ended("gone", State::Declined);
    let live = w.idle("live");
    w.parts_of(&[gone, live], top);
    assert_eq!(moves(&w, lv(top)).right, go("Parts", lv(live)));
}

#[test]
fn in_the_levels_right_does_nothing_when_every_part_has_ended() {
    let mut w = World::new();
    let top = w.idle("top");
    let gone: Vec<TaskId> = ENDED.iter().map(|&s| w.ended("gone", s)).collect();
    w.parts_of(&gone, top);
    assert_eq!(moves(&w, lv(top)).right, None);
}

#[test]
fn in_the_levels_up_and_down_follow_the_order_shown() {
    let (w, _, [q, g1, g2]) = shown_order();
    let (m1, m2, m3) = (moves(&w, lv(q)), moves(&w, lv(g1)), moves(&w, lv(g2)));
    assert_eq!((m1.up, m1.down), (None, go("Down", lv(g1))));
    assert_eq!((m2.up, m2.down), (go("Up", lv(q)), go("Down", lv(g2))));
    assert_eq!((m3.up, m3.down), (go("Up", lv(g1)), None));
}

#[test]
fn in_the_levels_up_and_down_pass_over_a_task_that_has_ended() {
    let mut w = World::new();
    let top = w.idle("top");
    let a = w.idle("a");
    let gone = w.ended("gone", State::Released);
    let b = w.idle("b");
    w.parts_of(&[a, gone, b], top);
    assert_eq!(moves(&w, lv(a)).down, go("Down", lv(b)));
    assert_eq!(moves(&w, lv(b)).up, go("Up", lv(a)));
}

#[test]
fn in_the_levels_on_an_ended_task_up_goes_to_the_last_task_shown_and_down_does_nothing() {
    let mut w = World::new();
    let top = w.idle("top");
    let a = w.idle("a");
    let gone = w.ended("gone", State::Accepted);
    let b = w.idle("b");
    w.parts_of(&[a, gone, b], top);
    let m = moves(&w, lv(gone));
    assert_eq!((m.up, m.down), (go("Up", lv(b)), None));
}

#[test]
fn in_the_levels_on_the_top_tasks_up_and_down_follow_the_order_shown() {
    let mut w = World::new();
    let g = w.idle("g");
    let gone = w.ended("gone", State::Lapsed);
    let q = w.answer("q");
    assert_eq!(moves(&w, lv(q)).down, go("Down", lv(g)));
    assert_eq!(moves(&w, lv(g)).up, go("Up", lv(q)));
    assert_eq!(moves(&w, lv(g)).down, None);
    assert_eq!(moves(&w, lv(gone)).up, go("Up", lv(g)));
}
