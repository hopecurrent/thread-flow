// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The assignment ledger: every transition, every refusal, the wait that
//! survives a restart, and the invariants a generated sequence keeps
//! (`ASG-one`, `ASG-wait`, `ASG-wake`, `ASG-claim`, `ASG-derived`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use proptest::prelude::*;
use thread_flow_domain::assignment::{
    AssignmentLedger, AssignmentState, ClaimTo, Refused, Role, Rule, Wait, WaitKind, WaitOn, WakeTo,
};
use thread_flow_domain::commitment::{Terms, What};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::{Doer, DoneWhen};
use thread_flow_persistence::MemoryStore;
use thread_flow_persistence::sqlite::SqliteStore;
use thread_flow_ports::Store;

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn card() -> TaskId {
    TaskId::numbered(0)
}

fn doer() -> Doer {
    Doer::Character {
        model: String::from("helper"),
    }
}

fn rule() -> Rule {
    Rule::new(String::from("the card's own doer")).expect("a short rule")
}

fn terms() -> Terms {
    Terms {
        what: What::new("the work").expect("a short what"),
        by: None,
    }
}

fn added() -> Entry {
    Entry {
        writer: Writer::Person,
        at: at(1),
        change: Change::Add {
            terms: terms(),
            done_when: DoneWhen::Person,
            doer: doer(),
        },
    }
}

fn assign() -> Change {
    Change::Assign {
        card: card(),
        doer: doer(),
        role: Role::Doer,
        rule: rule(),
    }
}

fn claim(ledger: &AssignmentLedger, to: ClaimTo) -> Change {
    Change::claim(
        ledger
            .claim(card(), to)
            .expect("the ledger makes the claim"),
    )
}

fn wait_change(on: WaitOn, deadline: Option<SystemTime>, next_check: Option<Duration>) -> Change {
    Change::Wait {
        card: card(),
        on,
        deadline,
        next_check,
    }
}

fn a_person() -> WaitOn {
    WaitOn::Person {
        who: String::from("ada@example.invalid"),
    }
}

fn a_run() -> WaitOn {
    WaitOn::Work {
        run: String::from("build-7"),
    }
}

fn the_world() -> WaitOn {
    WaitOn::World {
        what: String::from("the contract"),
    }
}

fn applying(changes: &[Change]) -> AssignmentLedger {
    let mut ledger = AssignmentLedger::new();
    changes.iter().enumerate().for_each(|(place, change)| {
        ledger
            .apply(change, at(place as u64 + 2))
            .expect("the change applies");
    });
    ledger
}

fn offered() -> AssignmentLedger {
    applying(&[assign()])
}

fn claimed() -> AssignmentLedger {
    let mut ledger = offered();
    let change = claim(&ledger, ClaimTo::Claimed);
    ledger.apply(&change, at(3)).expect("the claim applies");
    ledger
}

fn running() -> AssignmentLedger {
    let mut ledger = claimed();
    let change = claim(&ledger, ClaimTo::Running);
    ledger.apply(&change, at(4)).expect("the start applies");
    ledger
}

fn waiting() -> AssignmentLedger {
    let mut ledger = running();
    ledger
        .apply(
            &wait_change(a_person(), None, Some(Duration::from_secs(60))),
            at(5),
        )
        .expect("the wait applies");
    ledger
}

fn refused(ledger: &mut AssignmentLedger, change: &Change) -> Refused {
    let before = ledger.clone();
    let why = ledger
        .apply(change, at(9))
        .expect_err("the change is refused");
    assert_eq!(*ledger, before, "a refused change changes nothing");
    why
}

#[test]
fn an_offer_is_offered() {
    let ledger = offered();
    let assignment = ledger.assignment(card()).expect("the card has one");
    assert_eq!(assignment.state(), AssignmentState::Offered);
    assert_eq!(assignment.doer(), &doer());
    assert_eq!(assignment.role(), Role::Doer);
    assert_eq!(assignment.rule().as_str(), rule().as_str());
    assert_eq!(assignment.since(), at(2));
}

#[test]
fn a_claim_takes_an_offer() {
    let ledger = claimed();
    assert_eq!(
        ledger.assignment(card()).map(|a| a.state()),
        Some(AssignmentState::Claimed)
    );
}

#[test]
fn a_start_makes_a_claimed_card_running() {
    let ledger = running();
    assert_eq!(
        ledger.assignment(card()).map(|a| a.state()),
        Some(AssignmentState::Running)
    );
}

#[test]
fn a_wait_is_entered_from_running() {
    let ledger = waiting();
    let assignment = ledger.assignment(card()).expect("the card has one");
    assert_eq!(assignment.state(), AssignmentState::Waiting);
    assert_eq!(
        assignment.wait().map(|wait| wait.on().kind()),
        Some(WaitKind::Person)
    );
}

#[test]
fn a_wake_to_running_leaves_waiting() {
    let mut ledger = waiting();
    ledger
        .apply(
            &Change::Wake {
                card: card(),
                to: WakeTo::Running,
            },
            at(6),
        )
        .expect("the waking applies");
    assert_eq!(
        ledger.assignment(card()).map(|a| a.state()),
        Some(AssignmentState::Running)
    );
    assert_eq!(ledger.wait(card()), None);
}

#[test]
fn a_wake_to_finished_leaves_waiting() {
    let mut ledger = waiting();
    ledger
        .apply(
            &Change::Wake {
                card: card(),
                to: WakeTo::Finished,
            },
            at(6),
        )
        .expect("the waking applies");
    assert_eq!(
        ledger.assignment(card()).map(|a| a.state()),
        Some(AssignmentState::Finished)
    );
}

#[test]
fn a_wake_to_failed_leaves_waiting() {
    let mut ledger = waiting();
    ledger
        .apply(
            &Change::Wake {
                card: card(),
                to: WakeTo::Failed,
            },
            at(6),
        )
        .expect("the waking applies");
    assert_eq!(
        ledger.assignment(card()).map(|a| a.state()),
        Some(AssignmentState::Failed)
    );
}

#[test]
fn a_finish_ends_a_running_card() {
    let mut ledger = running();
    ledger
        .apply(&Change::Finish { card: card() }, at(6))
        .expect("the finish applies");
    assert_eq!(
        ledger.assignment(card()).map(|a| a.state()),
        Some(AssignmentState::Finished)
    );
}

#[test]
fn a_fail_ends_a_running_card() {
    let mut ledger = running();
    ledger
        .apply(&Change::Fail { card: card() }, at(6))
        .expect("the fail applies");
    assert_eq!(
        ledger.assignment(card()).map(|a| a.state()),
        Some(AssignmentState::Failed)
    );
}

#[test]
fn a_release_gives_a_running_card_back() {
    let mut ledger = running();
    ledger
        .apply(&Change::Release { card: card() }, at(6))
        .expect("the release applies");
    assert_eq!(
        ledger.assignment(card()).map(|a| a.state()),
        Some(AssignmentState::Released)
    );
}

#[test]
fn a_second_claim_on_a_running_card_is_refused() {
    let mut ledger = running();
    assert_eq!(
        refused(
            &mut ledger,
            &Change::Claim {
                card: card(),
                to: ClaimTo::Running,
            }
        ),
        Refused::AlreadyRunning(card())
    );
    assert_eq!(
        refused(
            &mut ledger,
            &Change::Claim {
                card: card(),
                to: ClaimTo::Claimed,
            }
        ),
        Refused::AlreadyClaimed(card())
    );
}

#[test]
fn a_claim_to_running_before_a_claim_is_refused() {
    let mut ledger = offered();
    assert_eq!(
        refused(
            &mut ledger,
            &Change::Claim {
                card: card(),
                to: ClaimTo::Running,
            }
        ),
        Refused::AlreadyRunning(card())
    );
}

#[test]
fn a_wait_from_offered_is_refused() {
    let mut ledger = offered();
    assert_eq!(
        refused(
            &mut ledger,
            &wait_change(a_person(), None, Some(Duration::from_secs(60))),
        ),
        Refused::NotRunning(card())
    );
}

#[test]
fn a_wait_with_no_bound_is_refused() {
    let mut ledger = running();
    assert_eq!(
        refused(&mut ledger, &wait_change(a_person(), None, None)),
        Refused::Value(thread_flow_domain::assignment::Bad(
            "a wait needs a deadline or a next check"
        ))
    );
}

#[test]
fn a_wait_with_an_empty_name_is_refused() {
    let mut ledger = running();
    assert_eq!(
        refused(
            &mut ledger,
            &wait_change(
                WaitOn::Person { who: String::new() },
                None,
                Some(Duration::from_secs(60)),
            ),
        ),
        Refused::Value(thread_flow_domain::assignment::Bad(
            "a wait says what it waits on"
        ))
    );
}

#[test]
fn a_wait_with_no_wait_on_cannot_be_written() {
    // `Wait`'s fields are private and `Wait::new` takes a `WaitOn`, so there
    // is no value a wait can have without one. This test names the nearest
    // thing the ledger refuses: a wait whose name says nothing.
    let no_name = Wait::new(
        WaitOn::Work { run: String::new() },
        at(1),
        None,
        Some(Duration::from_secs(60)),
    );
    assert!(no_name.is_err(), "a wait says what it waits on");
}

#[test]
fn a_wake_from_running_is_refused() {
    let mut ledger = running();
    assert_eq!(
        refused(
            &mut ledger,
            &Change::Wake {
                card: card(),
                to: WakeTo::Running,
            }
        ),
        Refused::NotWaiting(card())
    );
}

#[test]
fn a_finish_while_waiting_is_refused() {
    let mut ledger = waiting();
    assert_eq!(
        refused(&mut ledger, &Change::Finish { card: card() }),
        Refused::Waiting(card())
    );
}

#[test]
fn a_fail_while_waiting_is_refused() {
    let mut ledger = waiting();
    assert_eq!(
        refused(&mut ledger, &Change::Fail { card: card() }),
        Refused::Waiting(card())
    );
}

#[test]
fn a_release_while_waiting_is_refused() {
    let mut ledger = waiting();
    assert_eq!(
        refused(&mut ledger, &Change::Release { card: card() }),
        Refused::Waiting(card())
    );
}

fn block() -> Change {
    Change::Block {
        card: card(),
        rule: Rule::new(String::from("DSP-blocked: helper misses edit")).expect("a short rule"),
    }
}

#[test]
fn a_block_names_nobody_and_the_unmet_need() {
    let ledger = applying(&[block()]);
    let assignment = ledger.assignment(card()).expect("the card has one");
    assert_eq!(assignment.state(), AssignmentState::Blocked);
    assert_eq!(assignment.doer(), &Doer::Nobody);
    assert!(assignment.rule().as_str().contains("misses edit"));
}

#[test]
fn an_assign_after_a_block_offers_the_card_again() {
    let mut ledger = applying(&[block()]);
    ledger.apply(&assign(), at(7)).expect("a new offer applies");
    assert_eq!(
        ledger.assignment(card()).map(|a| a.state()),
        Some(AssignmentState::Offered)
    );
}

#[test]
fn a_block_on_a_live_card_is_refused() {
    let mut ledger = running();
    assert_eq!(refused(&mut ledger, &block()), Refused::AlreadyLive(card()));
}

#[test]
fn an_assign_to_a_live_card_is_refused() {
    let mut ledger = running();
    assert_eq!(
        refused(&mut ledger, &assign()),
        Refused::AlreadyLive(card())
    );
}

#[test]
fn an_assign_after_an_end_offers_the_card_again() {
    let mut ledger = running();
    ledger
        .apply(&Change::Finish { card: card() }, at(6))
        .expect("the finish applies");
    ledger.apply(&assign(), at(7)).expect("a new offer applies");
    assert_eq!(
        ledger.assignment(card()).map(|a| a.state()),
        Some(AssignmentState::Offered)
    );
}

#[test]
fn a_lost_claim_is_recoverable() {
    // A run stops after the claim and before it starts: the store holds the
    // claimed assignment, and a fresh claim starts it. One owner, one
    // assignment.
    let mut ledger = claimed();
    let change = claim(&ledger, ClaimTo::Running);
    ledger.apply(&change, at(4)).expect("the recovery applies");
    let assignment = ledger.assignment(card()).expect("the card has one");
    assert_eq!(assignment.state(), AssignmentState::Running);
    assert_eq!(assignment.doer(), &doer());
    assert_eq!(ledger.assignments().count(), 1);
}

#[test]
fn the_ledger_comes_from_the_entries() {
    let assign_entry = Entry {
        writer: Writer::Person,
        at: at(2),
        change: assign(),
    };
    let mut ledger = AssignmentLedger::new();
    ledger
        .apply(&assign_entry.change, at(2))
        .expect("the offer applies");
    let claim_change = claim(&ledger, ClaimTo::Claimed);
    ledger
        .apply(&claim_change, at(3))
        .expect("the claim applies");
    let start = claim(&ledger, ClaimTo::Running);
    ledger.apply(&start, at(4)).expect("the start applies");
    let wait = wait_change(a_person(), None, Some(Duration::from_secs(60)));
    ledger.apply(&wait, at(5)).expect("the wait applies");
    let entries = vec![
        added(),
        assign_entry,
        Entry {
            writer: Writer::Person,
            at: at(3),
            change: claim_change,
        },
        Entry {
            writer: Writer::Person,
            at: at(4),
            change: start,
        },
        Entry {
            writer: Writer::Person,
            at: at(5),
            change: wait,
        },
    ];
    let replayed = AssignmentLedger::replay(&entries).expect("the entries apply");
    assert_eq!(replayed, ledger);
}

#[test]
fn a_wait_on_the_world_needs_a_deadline() {
    let mut ledger = running();
    assert_eq!(
        refused(
            &mut ledger,
            &wait_change(the_world(), None, Some(Duration::from_secs(60))),
        ),
        Refused::Value(thread_flow_domain::assignment::Bad(
            "a wait on the world has a deadline"
        ))
    );
}

#[test]
fn a_wait_on_the_world_has_no_next_check() {
    let mut ledger = running();
    assert_eq!(
        refused(
            &mut ledger,
            &wait_change(the_world(), Some(at(10)), Some(Duration::from_secs(60))),
        ),
        Refused::Value(thread_flow_domain::assignment::Bad(
            "a wait on the world has no next check"
        ))
    );
}

#[test]
fn a_wait_on_a_person_is_attention() {
    let ledger = waiting();
    assert!(ledger.attention(card(), at(100)));
}

#[test]
fn a_wait_on_work_is_not_attention() {
    let mut ledger = running();
    ledger
        .apply(&wait_change(a_run(), Some(at(6)), None), at(5))
        .expect("the wait applies");
    assert!(!ledger.attention(card(), at(100)));
}

#[test]
fn a_wait_on_the_world_is_attention_past_its_deadline() {
    let mut ledger = running();
    ledger
        .apply(&wait_change(the_world(), Some(at(10)), None), at(5))
        .expect("the wait applies");
    assert!(ledger.attention(card(), at(10)));
}

#[test]
fn a_wait_on_the_world_is_not_attention_before_its_deadline() {
    let mut ledger = running();
    ledger
        .apply(&wait_change(the_world(), Some(at(10)), None), at(5))
        .expect("the wait applies");
    assert!(!ledger.attention(card(), at(9)));
}

/// The entries a restart sees: an add, an offer, two claims, and a wait.
fn a_card_mid_wait() -> Vec<Entry> {
    let mut ledger = AssignmentLedger::new();
    let mut entries = vec![added()];
    let assign = Entry {
        writer: Writer::Person,
        at: at(2),
        change: assign(),
    };
    ledger
        .apply(&assign.change, at(2))
        .expect("the offer applies");
    entries.push(assign);
    let take = claim(&ledger, ClaimTo::Claimed);
    ledger.apply(&take, at(3)).expect("the claim applies");
    entries.push(Entry {
        writer: Writer::Person,
        at: at(3),
        change: take,
    });
    let start = claim(&ledger, ClaimTo::Running);
    ledger.apply(&start, at(4)).expect("the start applies");
    entries.push(Entry {
        writer: Writer::Person,
        at: at(4),
        change: start,
    });
    let wait = wait_change(a_person(), Some(at(600)), Some(Duration::from_secs(30)));
    ledger.apply(&wait, at(5)).expect("the wait applies");
    entries.push(Entry {
        writer: Writer::Person,
        at: at(5),
        change: wait,
    });
    entries
}

fn a_wait_survives(store: &mut dyn Store) {
    a_card_mid_wait()
        .iter()
        .for_each(|entry| store.append(entry).expect("the store keeps it"));
    let entries = store.entries().expect("the store gives them back");
    let ledger = AssignmentLedger::replay(&entries).expect("the entries apply");
    let wait = ledger.wait(card()).expect("the card waits");
    assert_eq!(wait.on().kind(), WaitKind::Person);
    assert_eq!(wait.on().name(), "ada@example.invalid");
    assert_eq!(wait.since(), at(5));
    assert_eq!(wait.deadline(), Some(at(600)));
    assert_eq!(wait.next_check(), Some(Duration::from_secs(30)));
}

#[test]
fn a_wait_survives_a_restart_of_the_memory_store() {
    a_wait_survives(&mut MemoryStore::new());
}

#[test]
fn a_wait_survives_a_restart_of_the_sqlite_store() {
    let path = std::env::temp_dir().join(format!(
        "thread-flow-assignment-{}-restart.sqlite",
        std::process::id()
    ));
    let existing = std::fs::remove_file(&path);
    assert!(
        existing.is_ok() || !path.exists(),
        "the test's file was not removed"
    );
    let mut store = SqliteStore::open(&path).expect("the store opens");
    a_wait_survives(&mut store);
    drop(store);
    let reopened = SqliteStore::open(&path).expect("the store opens again");
    let entries = reopened.entries().expect("the store gives them back");
    let ledger = AssignmentLedger::replay(&entries).expect("the entries apply");
    assert_eq!(
        ledger.wait(card()).map(|wait| wait.on().name()),
        Some("ada@example.invalid"),
        "the wait is the same wait after a restart"
    );
    // A file the store holds open is not removed on every system.
    drop(reopened);
    let gone = std::fs::remove_file(&path);
    assert!(gone.is_ok(), "the test's file was removed");
}

#[derive(Clone, Debug)]
enum Op {
    Assign,
    Claim,
    Start,
    Wait(String, bool),
    Wake(WakeTo),
    Finish,
    Fail,
    Release,
}

fn an_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        Just(Op::Assign),
        Just(Op::Claim),
        Just(Op::Start),
        (".{0,8}", any::<bool>()).prop_map(|(name, bounded)| Op::Wait(name, bounded)),
        prop_oneof![
            Just(WakeTo::Running),
            Just(WakeTo::Finished),
            Just(WakeTo::Failed)
        ]
        .prop_map(Op::Wake),
        Just(Op::Finish),
        Just(Op::Fail),
        Just(Op::Release),
    ]
}

fn a_change(op: &Op) -> Change {
    match op {
        Op::Assign => assign(),
        Op::Claim => Change::Claim {
            card: card(),
            to: ClaimTo::Claimed,
        },
        Op::Start => Change::Claim {
            card: card(),
            to: ClaimTo::Running,
        },
        Op::Wait(name, bounded) => wait_change(
            WaitOn::Work { run: name.clone() },
            bounded.then_some(at(600)),
            Some(Duration::from_secs(30)),
        ),
        Op::Wake(to) => Change::Wake {
            card: card(),
            to: *to,
        },
        Op::Finish => Change::Finish { card: card() },
        Op::Fail => Change::Fail { card: card() },
        Op::Release => Change::Release { card: card() },
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// The two invariants over generated entry sequences: at most one live
    /// assignment for a card, and every wait says what it waits on
    /// (`ASG-one`, `ASG-wait`).
    #[test]
    fn a_generated_sequence_keeps_one_live_assignment_and_ever_a_wait_says_what(
        ops in prop::collection::vec(an_op(), 0..24)
    ) {
        let mut ledger = AssignmentLedger::new();
        ops.iter().enumerate().for_each(|(place, op)| {
            let change = a_change(op);
            let before = ledger.clone();
            let applied = ledger.apply(&change, at(place as u64 + 2));
            if applied.is_err() {
                assert_eq!(ledger, before, "a refused change changes nothing");
            }
            let live = ledger
                .assignments()
                .filter(|assignment| assignment.card() == card() && assignment.state().is_live())
                .count();
            assert!(live <= 1, "a card has at most one live assignment");
            if let Some(wait) = ledger.wait(card()) {
                assert!(!wait.on().name().is_empty(), "a wait says what");
                assert!(wait.on().name().len() <= 200);
                assert!(!wait.on().name().chars().any(char::is_control));
            }
        });
    }
}
