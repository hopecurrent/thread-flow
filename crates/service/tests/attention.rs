// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What wants the person, and the order the core puts it in. Every row here
//! comes from the graph and from what a run has asked; the core stores none of
//! it.

mod common;

use common::{
    Kit, added, character, countered, finished, kit_over, kit_up, moved, part_of, promised,
    reopened, reported, settings, waits,
};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thread_flow_domain::assignment::{ClaimTo, Role, Rule, WaitOn};
use thread_flow_domain::commitment::{Move, Party};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::Doer;
use thread_flow_protocol::{
    AttentionKind, AttentionRow, Decision, DoerChoice, Intent, RunState, StateName, View, ViewRef,
};
use thread_flow_service::runs::run_id;

/// What the list shows as wanting the person.
fn rows(entries: &[thread_flow_domain::entry::Entry]) -> Vec<AttentionRow> {
    let mut kit = kit_over(settings(), entries);
    match kit.show(ViewRef::List).into_iter().next() {
        Some(View::List(list)) => list.attention.rows,
        other => panic!("the list did not show: {other:?}"),
    }
}

/// The kinds of the rows, in the order the core gives them.
fn kinds(entries: &[thread_flow_domain::entry::Entry]) -> Vec<AttentionKind> {
    rows(entries).into_iter().map(|row| row.kind).collect()
}

/// A promised card on an assignment that waits on `on`, with `deadline`.
fn waiting_on(on: WaitOn, deadline: Option<SystemTime>) -> Vec<Entry> {
    let card = TaskId::numbered(0);
    let at = |place: u64| common::at() + Duration::from_secs(place);
    let next_check = if matches!(on, WaitOn::World { .. }) {
        None
    } else {
        Some(Duration::from_secs(60))
    };
    vec![
        added("book the room", character()),
        promised(0),
        Entry {
            writer: Writer::Person,
            at: at(1),
            change: Change::Assign {
                card,
                doer: character(),
                role: Role::Doer,
                rule: Rule::new(String::from("the card's own doer")).expect("a short rule"),
            },
        },
        Entry {
            writer: Writer::Person,
            at: at(2),
            change: Change::Claim {
                card,
                to: ClaimTo::Claimed,
            },
        },
        Entry {
            writer: Writer::Person,
            at: at(3),
            change: Change::Claim {
                card,
                to: ClaimTo::Running,
            },
        },
        Entry {
            writer: Writer::Person,
            at: at(4),
            change: Change::Wait {
                card,
                on,
                deadline,
                next_check,
            },
        },
    ]
}

/// `ASG-wait`: a wait on a person is the person's to deal with.
#[test]
fn a_wait_on_a_person_wants_the_person() {
    let entries = waiting_on(
        WaitOn::Person {
            who: String::from("ada@example.invalid"),
        },
        None,
    );
    assert_eq!(kinds(&entries), vec![AttentionKind::Wait]);
}

/// `ASG-wait`: a wait on work is the dispatcher's to check, not the person's.
/// A wait on work that still has a next check is not the person's turn
/// (`ATTN-silent-work`).
#[test]
fn a_wait_on_work_does_not_want_the_person() {
    let entries = waiting_on(
        WaitOn::Work {
            run: String::from("build-7"),
        },
        Some(UNIX_EPOCH),
    );
    assert!(kinds(&entries).is_empty());
}

/// `ASG-wait`: a world wait past its deadline wants the person.
#[test]
fn a_wait_on_the_world_past_its_deadline_wants_the_person() {
    let entries = waiting_on(
        WaitOn::World {
            what: String::from("the contract"),
        },
        Some(UNIX_EPOCH),
    );
    assert_eq!(kinds(&entries), vec![AttentionKind::Wait]);
}

/// `ASG-wait`: a world wait before its deadline is still quiet.
#[test]
fn a_wait_on_the_world_before_its_deadline_does_not_want_the_person() {
    let far = common::at() + Duration::from_secs(10 * 365 * 24 * 60 * 60);
    let entries = waiting_on(
        WaitOn::World {
            what: String::from("the contract"),
        },
        Some(far),
    );
    assert!(kinds(&entries).is_empty());
}

#[test]
fn an_empty_board_wants_nothing() {
    assert!(rows(&[]).is_empty());
}

#[test]
fn the_persons_own_work_wants_the_person() {
    let rows = rows(&[added("call the venue", Doer::Person)]);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, AttentionKind::DoTheWork);
    assert_eq!(rows[0].what, "call the venue");
    assert_eq!(rows[0].card, 0);
    assert_eq!(rows[0].group, 0);
    assert_eq!(rows[0].unblocks, 0);
}

#[test]
fn the_persons_yes_on_finished_work_wants_the_person() {
    let entries = [
        added("book the room", character()),
        promised(0),
        reported(0, "room 2"),
    ];
    assert_eq!(kinds(&entries), vec![AttentionKind::YesToWork]);
}

#[test]
fn other_terms_want_the_person_when_the_person_asked() {
    let entries = [
        added("book the room", character()),
        countered(0, "by friday"),
    ];
    assert_eq!(kinds(&entries), vec![AttentionKind::YesToTerms]);
}

#[test]
fn a_card_that_works_on_its_own_wants_nobody() {
    let entries = [added("book the room", character()), promised(0)];
    assert!(rows(&entries).is_empty());
}

#[test]
fn a_card_that_ended_wants_nobody() {
    let entries = [
        added("call the venue", Doer::Person),
        moved(0, Party::Requester, Move::Withdraw),
    ];
    assert!(rows(&entries).is_empty());
}

#[test]
fn a_character_asking_is_a_row_that_names_the_question() {
    let mut kit = kit_up();
    let card = kit.new_card("tell bob", DoerChoice::Character, &[]);
    kit.propose(card, "tell", json!({ "to": "bob", "text": "hi" }));
    let rows = kit.list().attention.rows;
    let row = rows.first().expect("the proposal wants the person");
    assert_eq!(row.kind, AttentionKind::YesToAction);
    assert_eq!(row.card, card);
    assert_eq!(row.tool.as_deref(), Some("tell"));
    assert_eq!(row.summary.as_deref(), Some("tell bob: hi"));
    assert!(row.ask.is_some(), "the row names the question to answer");
    assert_eq!(kit.card(card).run, RunState::Asks);
}

#[test]
fn answering_the_question_takes_the_row_away() {
    let mut kit = kit_up();
    let card = kit.new_card("tell bob", DoerChoice::Character, &[]);
    kit.propose(card, "tell", json!({ "to": "bob", "text": "hi" }));
    let ask = kit.list().attention.rows[0]
        .ask
        .clone()
        .expect("the row names its question");
    kit.decide(
        card,
        ask.parse().expect("the row's ask is a number"),
        Decision::Refuse,
    );
    assert!(kit.list().attention.rows.is_empty());
}

#[test]
fn a_row_counts_the_cards_its_answer_frees() {
    let entries = [
        added("write it down", Doer::Person),
        added("send it", character()),
        waits(1, 0),
        added("publish it", character()),
        waits(2, 0),
    ];
    let rows = rows(&entries);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].unblocks, 2);
}

#[test]
fn a_part_groups_under_the_largest_card_over_it() {
    let entries = [
        added("the whole thing", Doer::Person),
        added("one part of it", character()),
        promised(1),
        reported(1, "done"),
        part_of(1, 0),
    ];
    let rows = rows(&entries);
    let part = rows
        .iter()
        .find(|row| row.card == 1)
        .expect("the part's report wants the person");
    assert_eq!(part.kind, AttentionKind::YesToWork);
    assert_eq!(part.group, 0, "the part groups under the card over it");
}

#[test]
fn a_question_comes_before_a_yes_and_a_yes_before_the_persons_work() {
    let mut kit = kit_up();
    let asked = kit.new_card("tell bob", DoerChoice::Character, &[]);
    kit.propose(asked, "tell", json!({ "to": "bob", "text": "hi" }));
    // A card the character finished, which the person checks, and a card the
    // person does.
    kit.new_card("call the venue", DoerChoice::Person, &[]);
    let rows = kit.list().attention.rows;
    assert_eq!(
        rows.iter().map(|row| row.kind).collect::<Vec<_>>(),
        vec![AttentionKind::YesToAction, AttentionKind::DoTheWork]
    );
}

/// The attention set is a pure function of the entries, the ledger, the clock, and
/// the folders' patience, and not of the order the same entries are read in
/// (`ATTN-derived`).
#[test]
fn the_order_holds_still_between_two_builds() {
    let entries = [
        added("a", Doer::Person),
        added("b", Doer::Person),
        added("c", Doer::Person),
    ];
    let first = rows(&entries);
    let second = rows(&entries);
    assert_eq!(first, second);
    assert_eq!(
        first.iter().map(|row| row.card).collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
}

#[test]
fn every_screen_carries_the_same_rows() {
    let entries = [added("call the venue", Doer::Person)];
    let mut kit = kit_over(settings(), &entries);
    let list = kit.list().attention;
    match kit.show(ViewRef::Card { number: 0 }).remove(0) {
        View::Card(card) => assert_eq!(card.attention, list),
        other => panic!("the card shows as a card, not {other:?}"),
    }
    match kit.show(ViewRef::New).remove(0) {
        View::New(form) => assert_eq!(form.attention, list),
        other => panic!("the new screen shows as a form, not {other:?}"),
    }
    match kit.show(ViewRef::Status).remove(0) {
        View::Status(status) => assert_eq!(status.attention, list),
        other => panic!("the status shows as a status, not {other:?}"),
    }
}

#[test]
fn a_character_asking_carries_the_card_it_asked_on() {
    let mut kit = kit_up();
    let card = kit.new_card("tell bob", DoerChoice::Character, &[]);
    kit.propose(card, "tell", json!({ "to": "bob", "text": "hi" }));
    let row = kit.list().attention.rows.remove(0);
    assert_eq!(row.card, card);
    assert_eq!(kit.card(card).proposals.len(), 1);
    assert_eq!(run_id(card), run_id(row.card));
}

#[test]
fn a_finished_card_wants_nobody() {
    let mut entries = vec![added("book the room", character())];
    entries.extend(finished(0, "room 2"));
    assert!(rows(&entries).is_empty());
}

#[test]
fn a_quiet_rail_says_how_many_cards_are_at_work() {
    let mut kit = kit_up();
    kit.new_card("tell bob", DoerChoice::Character, &[]);
    let attention = kit.list().attention;
    assert!(attention.rows.is_empty(), "nothing wants the person");
    assert_eq!(attention.working, 1);
}

#[test]
fn a_card_the_person_does_is_not_at_work() {
    let rows = rows(&[added("call the venue", Doer::Person)]);
    assert_eq!(rows.len(), 1);
    let mut kit = kit_over(settings(), &[added("call the venue", Doer::Person)]);
    assert_eq!(kit.list().attention.working, 0);
}

// -------------------------------------------------------- a doer asking

/// `CORE-ask`, `ATTN-question`: the real loop asks for a permit before every
/// tool call, the question tool's included, so the permit comes first here.
#[test]
fn a_doers_question_passes_the_permit_and_reaches_the_person() {
    let mut kit = kit_up();
    let card = kit.new_card("book the room", DoerChoice::Character, &[]);
    let permitted = kit.permit(card, "ask", json!({ "question": "which day?" }));
    let asked = kit.ask(
        card,
        thread_flow_ports::host::Question::AskPerson {
            question: String::from("which day?"),
        },
    );
    assert_eq!(
        (permitted, asked),
        (
            thread_flow_ports::host::Outcome::Allowed,
            thread_flow_ports::host::Outcome::Done
        )
    );
}

#[test]
fn a_character_that_asks_stops_and_the_rail_shows_the_question() {
    let mut kit = kit_up();
    let card = kit.new_card("book the room", DoerChoice::Character, &[]);
    assert_eq!(
        kit.ask(
            card,
            thread_flow_ports::host::Question::AskPerson {
                question: String::from("which day?"),
            },
        ),
        thread_flow_ports::host::Outcome::Done
    );
    kit.settle_done(card, "done");
    let attention = kit.list().attention;
    let row = attention
        .rows
        .first()
        .expect("the question wants the person");
    assert_eq!(row.kind, AttentionKind::Question);
    assert_eq!(row.summary.as_deref(), Some("which day?"));
    assert_eq!(kit.card(card).asked.as_deref(), Some("which day?"));
    assert_eq!(kit.card(card).run, RunState::Asks);
}

#[test]
fn a_run_that_asked_writes_no_result_when_it_settles() {
    let mut kit = kit_up();
    let card = kit.new_card("book the room", DoerChoice::Character, &[]);
    kit.ask(
        card,
        thread_flow_ports::host::Question::AskPerson {
            question: String::from("which day?"),
        },
    );
    kit.settle_done(card, "I would have guessed");
    let view = kit.card(card);
    assert_eq!(view.state, StateName::Promised);
    assert_eq!(view.result, None, "the card is not reported done");
}

#[test]
fn answering_starts_the_character_again_with_the_question_and_the_answer() {
    let mut kit = kit_up();
    let card = kit.new_card("book the room", DoerChoice::Character, &[]);
    kit.ask(
        card,
        thread_flow_ports::host::Question::AskPerson {
            question: String::from("which day?"),
        },
    );
    kit.settle_done(card, "done");
    kit.intent(Intent::Answer {
        card,
        text: String::from("friday"),
        request: String::from("key-answer-1"),
    });
    let prompt = kit
        .host
        .records()
        .into_iter()
        .filter_map(|record| match record {
            thread_flow_ports::host::ToHost::Run { prompt, .. } => Some(prompt),
            _ => None,
        })
        .next_back()
        .expect("the character started again");
    assert!(prompt.contains("which day?"), "{prompt}");
    assert!(prompt.contains("friday"), "{prompt}");
    assert!(
        kit.list().attention.rows.is_empty(),
        "the question is answered"
    );
    assert_eq!(kit.card(card).asked, None);
}

/// A card whose character asked "which day?" and stopped, and its number.
fn asking() -> (Kit, u64) {
    let mut kit = kit_up();
    let card = kit.new_card("book the room", DoerChoice::Character, &[]);
    kit.ask(
        card,
        thread_flow_ports::host::Question::AskPerson {
            question: String::from("which day?"),
        },
    );
    kit.settle_done(card, "done");
    (kit, card)
}

/// The same, with the person having answered "friday" and the run gone on.
fn answering() -> (Kit, u64) {
    let (mut kit, card) = asking();
    kit.intent(Intent::Answer {
        card,
        text: String::from("friday"),
        request: String::from("key-answer"),
    });
    (kit, card)
}

/// What must outlast a restart lives in persistence (`CORE-state`).
#[test]
fn a_question_a_restart_finds_is_still_what_the_card_waits_on() {
    let (kit, card) = asking();
    let mut again = reopened(settings(), &kit);
    assert_eq!(again.card(card).asked.as_deref(), Some("which day?"));
    assert_eq!(again.card(card).run, RunState::Asks);
    let row = again
        .list()
        .attention
        .rows
        .into_iter()
        .next()
        .expect("the question wants the person");
    assert_eq!(row.summary.as_deref(), Some("which day?"));
}

#[test]
fn a_restart_does_not_start_a_card_whose_question_the_person_has_not_answered() {
    let (kit, card) = asking();
    let mut again = reopened(settings(), &kit);
    again.ready();
    again.list();
    assert!(
        again.started().is_empty(),
        "the scheduler started a card that waits on the person: {:?}",
        again.started()
    );
    assert_eq!(again.card(card).run, RunState::Asks);
}

#[test]
fn a_question_answered_after_a_restart_starts_the_character_again() {
    let (kit, card) = asking();
    let mut again = reopened(settings(), &kit);
    again.ready();
    let views = again.intent(Intent::Answer {
        card,
        text: String::from("friday"),
        request: String::from("key-answer-after-restart"),
    });
    assert!(
        matches!(views.first(), Some(View::Card(view)) if view.number == card),
        "the answer shows the card, not {views:?}"
    );
    assert_eq!(again.started(), vec![run_id(card)], "the answer starts it");
    assert!(again.prompt(card).contains("friday"));
}

#[test]
fn an_answer_the_run_could_not_start_on_still_ends_the_ask() {
    let (mut kit, card) = asking();
    kit.host.go_down();
    let views = kit.intent(Intent::Answer {
        card,
        text: String::from("friday"),
        request: String::from("key-answer-no-host"),
    });
    assert!(matches!(views.first(), Some(View::Card(_))), "{views:?}");
    assert_eq!(kit.card(card).asked, None, "the answer is recorded");
    // The card starts when it can, with what the person said, which the
    // session kept even though the run could not begin.
    let mut again = reopened(settings(), &kit);
    again.ready();
    again.list();
    assert_eq!(again.started(), vec![run_id(card)], "it starts when it can");
    assert!(
        again.prompt(card).contains("friday"),
        "{}",
        again.prompt(card)
    );
}

#[test]
fn a_later_run_has_the_earlier_question_and_answer() {
    let mut kit = kit_up();
    let card = kit.new_card("book the room", DoerChoice::Character, &[]);
    for (question, answer) in [("which day?", "friday"), ("which time?", "noon")] {
        kit.ask(
            card,
            thread_flow_ports::host::Question::AskPerson {
                question: String::from(question),
            },
        );
        kit.settle_done(card, "thinking");
        kit.intent(Intent::Answer {
            card,
            text: String::from(answer),
            request: format!("key-answer-{question}"),
        });
    }
    let prompt = kit.prompt(card);
    assert!(prompt.contains("which day?"), "the first ask: {prompt}");
    assert!(prompt.contains("friday"), "the first answer: {prompt}");
    assert!(prompt.contains("which time?"), "this ask: {prompt}");
    assert!(prompt.contains("noon"), "this answer: {prompt}");
}

#[test]
fn a_question_answered_before_the_restart_is_no_longer_what_the_card_waits_on() {
    let (kit, card) = answering();
    let mut again = reopened(settings(), &kit);
    assert_eq!(again.card(card).asked, None);
}

#[test]
fn the_question_and_the_answer_are_their_own_lines_in_the_session() {
    let (kit, _) = answering();
    let asked = session_line(&kit, "thread-flow-question");
    let answered = session_line(&kit, "thread-flow-answer");
    assert_eq!(
        (
            asked.pointer("/data/question").and_then(Value::as_str),
            answered.pointer("/data/answer").and_then(Value::as_str),
        ),
        (Some("which day?"), Some("friday"))
    );
}

/// The file of card 0's session, under the data folder every test uses.
const SESSION: &str = "/data/sessions/card-0.jsonl";

/// The last session line of the card's session under this custom type.
fn session_line(kit: &Kit, kind: &str) -> Value {
    let entries: Vec<Value> = kit
        .files
        .text(SESSION)
        .lines()
        .map(|line| serde_json::from_str(line).expect("a session line is JSON"))
        .collect();
    entries
        .into_iter()
        .rev()
        .find(|entry| entry.get("customType").and_then(Value::as_str) == Some(kind))
        .expect("the session holds a line of this kind")
}

#[test]
fn answering_a_card_that_asks_nothing_is_refused() {
    let mut kit = kit_up();
    let card = kit.new_card("book the room", DoerChoice::Character, &[]);
    let views = kit.intent(Intent::Answer {
        card,
        text: String::from("friday"),
        request: String::from("key-answer-2"),
    });
    assert!(matches!(views.first(), Some(View::Failed(_))));
}

// ------------------------------------------------------------ a failed try

#[test]
fn a_run_that_failed_wants_the_person_with_what_went_wrong() {
    let mut kit = kit_up();
    let card = kit.new_card("book the room", DoerChoice::Character, &[]);
    kit.settle_failed(card, "the model host is gone");
    let attention = kit.list().attention;
    let row = attention
        .rows
        .first()
        .expect("the failure wants the person");
    assert_eq!(row.kind, AttentionKind::Failed);
    assert_eq!(row.card, card);
    assert_eq!(row.summary.as_deref(), Some("the model host is gone"));
}

#[test]
fn trying_again_writes_a_new_card_with_the_same_work_and_starts_it() {
    let mut kit = kit_up();
    let card = kit.new_card("book the room", DoerChoice::Character, &[]);
    kit.settle_failed(card, "it broke");
    let views = kit.intent(Intent::Retry { card });
    let Some(View::Go {
        view: ViewRef::Card { number },
    }) = views.first()
    else {
        panic!("a retry goes to the card it wrote, not {views:?}");
    };
    let tried = kit.card(*number);
    assert_eq!(tried.what, "book the room");
    assert_ne!(tried.number, card, "the failed card stays as the try");
    assert_eq!(kit.card(card).state, StateName::Released);
    assert!(
        kit.started().contains(&run_id(*number)),
        "the new card runs"
    );
}

#[test]
fn trying_again_a_card_that_did_not_fail_is_refused() {
    let mut kit = kit_up();
    let card = kit.new_card("book the room", DoerChoice::Character, &[]);
    let views = kit.intent(Intent::Retry { card });
    assert!(matches!(views.first(), Some(View::Failed(_))));
}
