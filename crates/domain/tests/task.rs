// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A task and its commitment.

use thread_flow_domain::commitment::{Move, NotAllowed, Party, State, Terms, What};
use thread_flow_domain::task::{Doer, DoneWhen, NotFree, Sort, Task};

fn what(text: &str) -> What {
    What::new(text).expect("a short what")
}

fn terms(text: &str) -> Terms {
    Terms {
        what: what(text),
        by: None,
    }
}

fn character(model: &str) -> Doer {
    Doer::Character {
        model: model.to_owned(),
    }
}

/// A task with every default filled in: checked by the person, done by a character.
fn task() -> Task {
    Task::new(
        terms("paint the fence"),
        DoneWhen::Person,
        character("small"),
    )
}

/// A task walked along `moves`, each one allowed.
fn walked(moves: &[(Party, Move)]) -> Task {
    let mut t = task();
    moves.iter().for_each(|&(by, mv)| {
        t.make(by, mv).expect("an allowed move");
    });
    t
}

const PROMISE: (Party, Move) = (Party::Performer, Move::Promise);
const REPORT: (Party, Move) = (Party::Performer, Move::ReportDone);

#[test]
fn a_new_task_holds_a_requested_commitment_on_its_terms() {
    let t = task();
    assert_eq!(t.commitment().state(), State::Requested);
    assert_eq!(t.commitment().terms(), &terms("paint the fence"));
}

/// A new task holds no result, no priority, and no model time (`TASK-holds`).
#[test]
fn a_new_task_has_no_result_no_own_priority_and_nothing_spent() {
    let t = task();
    assert_eq!((t.result(), t.own_priority()), (None, None));
    assert_eq!(t.spent_ms(), 0);
}

#[test]
fn what_a_task_is_is_the_what_of_its_terms() {
    assert_eq!(task().what(), &what("paint the fence"));
}

/// Every task keeps one mark: the check the code runs, the larger task, or the person
/// (`TASK-mark`).
#[test]
fn a_new_task_keeps_its_check_and_its_doer() {
    let t = Task::new(terms("paint the fence"), DoneWhen::LargerTask, Doer::Person);
    assert_eq!(t.done_when(), DoneWhen::LargerTask);
    assert_eq!(t.doer(), &Doer::Person);
}

fn sorted_when_checked_by(done_when: DoneWhen) -> Sort {
    Task::new(terms("paint the fence"), done_when, character("small")).sort()
}

/// A task with the mark `check` starts concrete and any other mark does not
/// (`TASK-mark`).
#[test]
fn a_task_a_check_the_code_runs_is_sorted_concrete_at_once() {
    assert_eq!(sorted_when_checked_by(DoneWhen::Check), Sort::Concrete);
}

#[test]
fn a_task_the_larger_task_checks_is_not_sorted() {
    assert_eq!(
        sorted_when_checked_by(DoneWhen::LargerTask),
        Sort::NotSorted
    );
}

#[test]
fn a_task_the_person_checks_is_not_sorted() {
    assert_eq!(sorted_when_checked_by(DoneWhen::Person), Sort::NotSorted);
}

#[test]
fn a_move_on_the_task_moves_its_commitment() {
    let t = walked(&[PROMISE]);
    assert_eq!(t.commitment().state(), State::Promised);
}

#[test]
fn a_refused_move_says_why_and_changes_nothing() {
    let mut t = task();
    assert_eq!(
        t.make(Party::Requester, Move::Accept),
        Err(NotAllowed {
            from: State::Requested,
            by: Party::Requester,
            mv: Move::Accept
        })
    );
    assert_eq!(t, task());
}

#[test]
fn reporting_done_keeps_the_result_and_moves_the_commitment() {
    let mut t = walked(&[PROMISE]);
    t.report_done(what("painted")).expect("a report");
    assert_eq!(t.commitment().state(), State::ReportedDone);
    assert_eq!(t.result(), Some(&what("painted")));
}

#[test]
fn a_report_before_a_promise_is_refused_and_keeps_no_result() {
    let mut t = task();
    assert_eq!(
        t.report_done(what("painted")),
        Err(NotAllowed {
            from: State::Requested,
            by: Party::Performer,
            mv: Move::ReportDone
        })
    );
    assert_eq!(t, task());
}

#[test]
fn a_refused_report_keeps_the_earlier_result() {
    let mut t = walked(&[PROMISE]);
    t.report_done(what("painted")).expect("a report");
    assert!(t.report_done(what("painted again")).is_err());
    assert_eq!(t.commitment().state(), State::ReportedDone);
    assert_eq!(t.result(), Some(&what("painted")));
}

#[test]
fn a_report_after_a_reject_takes_the_earlier_results_place() {
    let mut t = walked(&[PROMISE]);
    t.report_done(what("painted")).expect("a report");
    t.make(Party::Requester, Move::Reject).expect("a reject");
    t.report_done(what("painted twice"))
        .expect("a second report");
    assert_eq!(t.result(), Some(&what("painted twice")));
}

/// Gives `t` to the person, and checks it went with a new request on the
/// same terms.
fn goes_to_the_person(t: &mut Task) {
    assert_eq!(t.give_to(Doer::Person), Ok(()));
    assert_eq!(t.doer(), &Doer::Person);
    assert_eq!(t.commitment().state(), State::Requested);
    assert_eq!(t.commitment().terms(), &terms("paint the fence"));
}

#[test]
fn a_requested_task_goes_to_another_doer() {
    goes_to_the_person(&mut task());
}

#[test]
fn a_declined_task_goes_to_another_doer_with_a_new_request() {
    goes_to_the_person(&mut walked(&[(Party::Performer, Move::Decline)]));
}

#[test]
fn a_released_task_goes_to_another_doer_and_keeps_the_rest() {
    let mut t = walked(&[PROMISE]);
    t.report_done(what("painted")).expect("a report");
    t.make(Party::Requester, Move::Reject).expect("a reject");
    t.make(Party::Performer, Move::Release).expect("a release");
    t.sort_as(Sort::Abstract);
    t.set_own_priority(Some(3));
    t.spend(40);
    goes_to_the_person(&mut t);
    assert_eq!(t.result(), Some(&what("painted")));
    assert_eq!(
        (t.sort(), t.own_priority(), t.spent_ms(), t.done_when()),
        (Sort::Abstract, Some(3), 40, DoneWhen::Person)
    );
}

/// Giving the task walked along `moves` away is refused at `state`, and the
/// task stays as it was.
fn stays_held(moves: &[(Party, Move)], state: State) {
    let mut t = walked(moves);
    let before = t.clone();
    assert_eq!(t.give_to(character("large")), Err(NotFree { state }));
    assert_eq!(t, before);
}

#[test]
fn a_promised_task_does_not_go_to_another_doer() {
    stays_held(&[PROMISE], State::Promised);
}

#[test]
fn a_task_reported_done_does_not_go_to_another_doer() {
    stays_held(&[PROMISE, REPORT], State::ReportedDone);
}

#[test]
fn an_accepted_task_does_not_go_to_another_doer() {
    let accept = (Party::Requester, Move::Accept);
    stays_held(&[PROMISE, REPORT, accept], State::Accepted);
}

#[test]
fn a_withdrawn_task_does_not_go_to_another_doer() {
    stays_held(&[(Party::Requester, Move::Withdraw)], State::Withdrawn);
}

#[test]
fn sorting_keeps_what_it_found() {
    let mut t = task();
    t.sort_as(Sort::Abstract);
    assert_eq!(t.sort(), Sort::Abstract);
    t.sort_as(Sort::Concrete);
    assert_eq!(t.sort(), Sort::Concrete);
}

#[test]
fn the_person_sets_an_own_priority_and_takes_it_away() {
    let mut t = task();
    t.set_own_priority(Some(-2));
    assert_eq!(t.own_priority(), Some(-2));
    t.set_own_priority(None);
    assert_eq!(t.own_priority(), None);
}

#[test]
fn model_time_adds_up() {
    let mut t = task();
    t.spend(250);
    t.spend(750);
    assert_eq!(t.spent_ms(), 1000);
}

#[test]
fn model_time_stops_at_the_largest_u64() {
    let mut t = task();
    t.spend(u64::MAX - 1);
    t.spend(5);
    assert_eq!(t.spent_ms(), u64::MAX);
}

#[test]
fn a_counter_on_the_task_puts_its_offer_on_the_commitment() {
    let mut t = task();
    t.counter(terms("half")).expect("a counter");
    assert_eq!(t.commitment().offer(), Some(&terms("half")));
}

#[test]
fn a_refused_counter_changes_nothing() {
    let mut t = walked(&[PROMISE]);
    let refusal = NotAllowed {
        from: State::Promised,
        by: Party::Performer,
        mv: Move::Counter,
    };
    assert_eq!(t.counter(terms("half")), Err(refusal));
    assert_eq!(t, walked(&[PROMISE]));
}

#[test]
fn a_countered_task_does_not_go_to_another_doer() {
    let mut t = task();
    t.counter(terms("half")).expect("a counter");
    let before = t.clone();
    let e = t.give_to(Doer::Person).expect_err("a refusal");
    assert_eq!((e.state, t), (State::Countered, before));
}

#[test]
fn an_accepted_counter_is_the_terms_for_this_doer() {
    let mut t = task();
    t.counter(terms("half")).expect("a counter");
    t.make(Party::Requester, Move::Accept).expect("an accept");
    assert_eq!(t.what(), &what("half"));
}

#[test]
fn an_accepted_counter_is_the_terms_for_the_next_doer() {
    let mut t = task();
    t.counter(terms("half")).expect("a counter");
    t.make(Party::Requester, Move::Accept).expect("an accept");
    t.make(Party::Performer, Move::Release).expect("a release");
    t.give_to(Doer::Person).expect("a new doer");
    assert_eq!(t.commitment().terms(), &terms("half"));
}

#[test]
fn a_timer_lapses_an_open_task() {
    let mut open = walked(&[PROMISE]);
    open.lapse();
    assert_eq!(open.commitment().state(), State::Lapsed);
}

#[test]
fn a_timer_leaves_an_ended_task_as_it_is() {
    let withdraw = [(Party::Requester, Move::Withdraw)];
    let mut ended = walked(&withdraw);
    ended.lapse();
    assert_eq!(ended, walked(&withdraw));
}

#[test]
fn a_lapsed_task_goes_to_another_doer() {
    let mut t = walked(&[PROMISE]);
    t.lapse();
    goes_to_the_person(&mut t);
}
