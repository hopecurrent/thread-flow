// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Cards (`src/cards.rs`): the board replayed from the store, the list, one
//! card opened, the new-card form, and the person's writes, each checked
//! against the graph before its entry is added (`specs/01-domain.md`).
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

mod common;

use common::{
    CHARACTER, FullStore, SharedStore, UnreadableStore, added, added_by, at, character,
    character_writer, countered, finished, lapsed, moved, part_of, priority, promised, reported,
    waits, what,
};
use rstest::rstest;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thread_flow_domain::commitment::{Move, Party, State};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::{Edge, TaskId};
use thread_flow_domain::task::{Doer, DoneWhen};
use thread_flow_protocol::{
    Action, ActionKind, AttentionView, CardLink, CardView, DoerChoice, ErrorKind, HistoryKind,
    HistoryLine, LIMITS, LineWriter, ListView, LogLine, Owed, Proposal, Readiness, Reporting,
    RunState, StateName, Who,
};
use thread_flow_service::cards::{
    Board, Session, act, actions, add, card, list, load, new_view, report, state_name, write,
};

const EVERY_ACTION: [Action; 6] = [
    Action::Promise,
    Action::Decline,
    Action::Release,
    Action::Withdraw,
    Action::Accept,
    Action::Reject,
];

fn board(entries: &[Entry]) -> Board {
    load(&SharedStore::holding(entries)).expect("the test's entries apply")
}

fn idle(_: TaskId) -> RunState {
    RunState::Idle
}

/// The time these tests read the board at.
fn now() -> SystemTime {
    UNIX_EPOCH
}

fn listed(entries: &[Entry]) -> ListView {
    list(&board(entries), &idle, now())
}

fn numbers(list: &ListView) -> Vec<u64> {
    list.cards.iter().map(|row| row.number).collect()
}

fn opened(entries: &[Entry], number: u64) -> CardView {
    card(&board(entries), number, Session::default(), now()).expect("the card exists")
}

fn state_of(store: &SharedStore, number: u64) -> State {
    load(store)
        .expect("the store replays")
        .graph
        .task(TaskId::numbered(number))
        .expect("the task exists")
        .commitment()
        .state()
}

fn id(number: u64) -> TaskId {
    TaskId::numbered(number)
}

/// A card the person asked for and does, taken to each state by entries.
fn own_card_in(state: State) -> Vec<Entry> {
    if state == State::Draft {
        return vec![common::drafted("my own work", Doer::Person)];
    }
    let mut entries = vec![added("my own work", Doer::Person)];
    entries.extend(match state {
        State::Draft | State::Requested => vec![],
        State::Countered => vec![countered(0, "other terms")],
        State::Promised => vec![promised(0)],
        State::ReportedDone => vec![promised(0), reported(0, "r")],
        State::Accepted => finished(0, "r"),
        State::Declined => vec![moved(0, Party::Performer, Move::Decline)],
        State::Withdrawn => vec![moved(0, Party::Requester, Move::Withdraw)],
        State::Released => vec![promised(0), moved(0, Party::Performer, Move::Release)],
        State::Lapsed => vec![lapsed(0)],
    });
    entries
}

const EVERY_STATE: [State; 9] = [
    State::Requested,
    State::Countered,
    State::Promised,
    State::ReportedDone,
    State::Accepted,
    State::Declined,
    State::Withdrawn,
    State::Released,
    State::Lapsed,
];

/// What `TASK-moves` allows the person who holds both sides, in the order
/// the screens show the moves.
fn allowed_from(state: State) -> Vec<Action> {
    match state {
        State::Requested => vec![Action::Promise, Action::Decline, Action::Withdraw],
        State::Countered => vec![Action::Accept, Action::Withdraw],
        State::Promised => vec![Action::Release, Action::Withdraw],
        State::ReportedDone => vec![Action::Accept, Action::Reject],
        _ => Vec::new(),
    }
}

#[test]
fn task_replay_load_of_an_empty_store_is_an_empty_board() {
    let board = board(&[]);
    assert!(board.graph.ids().is_empty());
    assert!(board.asked.is_empty());
    assert!(board.added.is_empty());
}

#[test]
fn task_replay_load_builds_the_graph_from_every_entry_in_order() {
    let board = board(&[
        added("a", Doer::Person),
        added("b", character()),
        waits(1, 0),
        promised(0),
    ]);
    assert_eq!(board.graph.ids(), vec![id(0), id(1)]);
    assert_eq!(board.graph.waits_on(id(1)), vec![id(0)]);
    assert_eq!(
        board.graph.task(id(0)).map(|t| t.commitment().state()),
        Some(State::Promised)
    );
}

#[test]
fn task_requester_load_keeps_who_asked_for_each_task_by_number() {
    let board = board(&[
        added("a", Doer::Person),
        promised(0),
        added_by(character_writer(), "b", Doer::Person),
    ]);
    assert_eq!(board.asked, vec![Writer::Person, character_writer()]);
}

#[test]
fn load_keeps_when_each_task_was_added_by_number() {
    let later = Entry {
        at: at() + Duration::from_secs(60),
        ..added("b", Doer::Person)
    };
    let board = board(&[added("a", Doer::Person), promised(0), later]);
    assert_eq!(board.added, vec![at(), at() + Duration::from_secs(60)]);
}

#[test]
fn load_of_a_store_that_cannot_be_read_is_a_broken_store() {
    let failed = load(&UnreadableStore).expect_err("the store fails");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
    assert_eq!(failed.text, "the store cannot be read");
}

#[test]
fn task_replay_load_of_a_store_with_an_entry_that_does_not_apply_is_a_broken_store() {
    let store = SharedStore::holding(&[
        added("a", Doer::Person),
        moved(0, Party::Requester, Move::Accept),
        added("b", Doer::Person),
    ]);
    let failed = load(&store).expect_err("entry 1 does not apply");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
    assert_eq!(failed.text, "entry 1 does not apply");
}

#[test]
fn task_states_state_name_names_each_of_the_nine_states() {
    [
        (State::Requested, StateName::Requested),
        (State::Countered, StateName::Countered),
        (State::Promised, StateName::Promised),
        (State::ReportedDone, StateName::ReportedDone),
        (State::Accepted, StateName::Accepted),
        (State::Declined, StateName::Declined),
        (State::Withdrawn, StateName::Withdrawn),
        (State::Released, StateName::Released),
        (State::Lapsed, StateName::Lapsed),
    ]
    .into_iter()
    .for_each(|(state, name)| {
        assert_eq!(state_name(state), name);
    });
}

#[test]
fn task_moves_actions_are_the_tables_moves_for_a_person_who_holds_both_sides() {
    EVERY_STATE.into_iter().for_each(|state| {
        let board = board(&own_card_in(state));
        assert_eq!(actions(&board, id(0)), allowed_from(state), "{state:?}");
    });
}

#[test]
fn task_moves_actions_on_an_characters_card_are_the_requesters_moves_only() {
    let requested = [added("a", character())];
    assert_eq!(actions(&board(&requested), id(0)), vec![Action::Withdraw]);
    let promised_ = [added("a", character()), promised(0)];
    assert_eq!(actions(&board(&promised_), id(0)), vec![Action::Withdraw]);
    let done = [added("a", character()), promised(0), reported(0, "r")];
    assert_eq!(
        actions(&board(&done), id(0)),
        vec![Action::Accept, Action::Reject]
    );
    let counter = [added("a", character()), countered(0, "later")];
    assert_eq!(
        actions(&board(&counter), id(0)),
        vec![Action::Accept, Action::Withdraw]
    );
}

#[test]
fn task_moves_actions_on_a_card_an_character_asked_for_are_the_doers_moves_only() {
    let requested = [added_by(character_writer(), "a question", Doer::Person)];
    assert_eq!(
        actions(&board(&requested), id(0)),
        vec![Action::Promise, Action::Decline]
    );
    let promised_ = [
        added_by(character_writer(), "a question", Doer::Person),
        promised(0),
    ];
    assert_eq!(actions(&board(&promised_), id(0)), vec![Action::Release]);
    let done = [
        added_by(character_writer(), "a question", Doer::Person),
        promised(0),
        reported(0, "r"),
    ];
    assert!(actions(&board(&done), id(0)).is_empty());
}

#[test]
fn actions_on_a_card_between_two_characters_are_none() {
    let entries = [added_by(character_writer(), "a", character())];
    assert!(actions(&board(&entries), id(0)).is_empty());
}

#[test]
fn actions_on_a_task_the_board_does_not_have_are_none() {
    assert!(actions(&board(&[]), id(0)).is_empty());
    assert!(actions(&board(&[added("a", Doer::Person)]), id(u64::MAX)).is_empty());
}

#[test]
fn list_of_an_empty_board_is_empty() {
    assert_eq!(
        listed(&[]),
        ListView {
            cards: Vec::new(),
            more: 0,
            ended: 0,
            advice: thread_flow_protocol::AdviceView::default(),
            attention: AttentionView::default(),
        }
    );
}

#[test]
fn list_shows_every_field_of_a_row() {
    let entries = [
        added("book the room", character()),
        added("send the invitation", Doer::Person),
        waits(1, 0),
        promised(0),
    ];
    let list = list(
        &board(&entries),
        &|task| {
            if task == id(0) {
                RunState::Working
            } else {
                RunState::Idle
            }
        },
        now(),
    );
    let first = &list.cards[0];
    assert_eq!(first.number, 0);
    assert_eq!(first.what, "book the room");
    assert_eq!(first.state, StateName::Promised);
    assert_eq!(
        first.doer,
        Who::Character {
            name: String::from(CHARACTER)
        }
    );
    assert_eq!(first.owed, None);
    assert_eq!(first.ready, Readiness::Ready);
    assert_eq!(first.waiting, 1);
    assert_eq!(first.run, RunState::Working);
    let second = &list.cards[1];
    assert_eq!(second.doer, Who::Person);
    assert_eq!(second.ready, Readiness::Waits);
    assert_eq!(second.owed, None, "a card that waits owes nothing yet");
    assert_eq!(second.run, RunState::Idle);
}

#[test]
fn list_counts_ended_cards_and_never_shows_them() {
    let mut entries = vec![
        added("accepted", character()),
        added("declined", Doer::Person),
        added("withdrawn", character()),
        added("released", Doer::Person),
        added("lapsed", character()),
        added("still open", Doer::Person),
    ];
    entries.extend(finished(0, "r"));
    entries.extend([
        moved(1, Party::Performer, Move::Decline),
        moved(2, Party::Requester, Move::Withdraw),
        promised(3),
        moved(3, Party::Performer, Move::Release),
        lapsed(4),
    ]);
    let list = listed(&entries);
    assert_eq!(numbers(&list), vec![5]);
    assert_eq!(list.ended, 5);
    assert_eq!(list.more, 0);
}

#[test]
fn list_puts_an_characters_question_first_then_what_the_person_owes_then_the_rest() {
    let mut entries = vec![
        added("the person's own", Doer::Person),
        added("reported by the character", character()),
        added("the character's, needed by 5", character()),
        added("the character asks", character()),
        added("ended", character()),
        added("waits on 2", Doer::Person),
        waits(5, 2),
        promised(1),
        reported(1, "r"),
        promised(3),
    ];
    entries.extend(finished(4, "r"));
    let list = list(
        &board(&entries),
        &|task| {
            if task == id(3) {
                RunState::Asks
            } else {
                RunState::Idle
            }
        },
        now(),
    );
    assert_eq!(numbers(&list), vec![3, 0, 1, 2, 5]);
    let owed: Vec<Option<Owed>> = list.cards.iter().map(|row| row.owed).collect();
    assert_eq!(
        owed,
        vec![
            Some(Owed::YesToAction),
            Some(Owed::Answer),
            Some(Owed::YesToWork),
            None,
            None
        ]
    );
    assert_eq!(list.ended, 1);
}

#[test]
fn list_says_yes_to_terms_for_a_counter_on_a_card_the_person_asked_for() {
    let entries = [added("a", character()), countered(0, "by friday")];
    assert_eq!(listed(&entries).cards[0].owed, Some(Owed::YesToTerms));
}

#[test]
fn task_order_list_puts_a_larger_own_priority_first_then_more_waiting_then_the_lower_number() {
    let entries = [
        added("plain 0", Doer::Person),
        added("plain 1, waited on", Doer::Person),
        added("priority below zero", Doer::Person),
        added("priority five", Doer::Person),
        added("waits on 1", Doer::Person),
        added("plain 5", Doer::Person),
        waits(4, 1),
        priority(2, -1),
        priority(3, 5),
    ];
    // The owner's rule (C-pass-keys, Nov 21): zero and above first, the larger
    // before the smaller; then none, the more waited on first; then below zero.
    // Card 4 waits on card 1, so it is not ready and comes last.
    assert_eq!(numbers(&listed(&entries)), vec![3, 1, 0, 5, 2, 4]);
}

#[test]
fn task_waiting_list_counts_the_unfinished_cards_that_wait_on_a_row() {
    let entries = [
        added("first", Doer::Person),
        added("second", Doer::Person),
        added("third", Doer::Person),
        added("withdrawn", Doer::Person),
        waits(1, 0),
        waits(2, 1),
        waits(3, 0),
        moved(3, Party::Requester, Move::Withdraw),
    ];
    let list = listed(&entries);
    let waiting = |number: u64| {
        list.cards
            .iter()
            .find(|row| row.number == number)
            .map(|row| row.waiting)
    };
    assert_eq!(waiting(0), Some(2));
    assert_eq!(waiting(1), Some(1));
    assert_eq!(waiting(2), Some(0));
}

#[test]
fn list_shows_exactly_rows_cards_with_none_left_out() {
    let entries: Vec<Entry> = (0..LIMITS.rows)
        .map(|n| added(&format!("card {n}"), Doer::Person))
        .collect();
    let list = listed(&entries);
    assert_eq!(list.cards.len(), LIMITS.rows);
    assert_eq!(list.more, 0);
}

#[test]
fn list_with_one_card_over_rows_leaves_the_last_out_and_counts_it() {
    let entries: Vec<Entry> = (0..=LIMITS.rows)
        .map(|n| added(&format!("card {n}"), Doer::Person))
        .collect();
    let list = listed(&entries);
    assert_eq!(list.cards.len(), LIMITS.rows);
    assert_eq!(list.more, 1);
    assert_eq!(list.ended, 0);
    assert!(!numbers(&list).contains(&(LIMITS.rows as u64)));
}

#[test]
fn card_of_a_number_the_board_does_not_have_is_no_such_card() {
    let failed = card(
        &board(&[added("a", Doer::Person)]),
        1,
        Session::default(),
        now(),
    )
    .expect_err("no card 1");
    assert_eq!(failed.error, ErrorKind::NoSuchCard);
    assert_eq!(failed.text, "1");
}

#[test]
fn card_shows_a_new_card_of_the_persons_own() {
    let view = opened(&[added("call the venue", Doer::Person)], 0);
    assert_eq!(
        view,
        CardView {
            number: 0,
            what: String::from("call the venue"),
            state: StateName::Requested,
            doer: Who::Person,
            requester: Who::Person,
            result: None,
            offer: None,
            added: String::from("2026-11-21T12:00:00Z"),
            lineage: Vec::new(),
            waits_on: Vec::new(),
            waited_by: Vec::new(),
            owed: Some(Owed::Answer),
            ready: Readiness::Ready,
            actions: vec![Action::Promise, Action::Decline, Action::Withdraw],
            reporting: Reporting::Result,
            run: RunState::Idle,
            proposals: Vec::new(),
            scripts: Vec::new(),
            log: Vec::new(),
            log_more: 0,
            explaining: false,
            history: vec![HistoryLine {
                at: String::from("2026-11-21T12:00:00Z"),
                who: Who::Person,
                event: HistoryKind::Added,
                doer_event: false,
            }],
            history_more: 0,
            brief: String::new(),
            needs: Vec::new(),
            branch: None,
            head: None,
            gate: None,
            change: None,
            merge: None,
            wait: None,
            last_event: None,
            event: None,
            weave: None,
            first: None,
            weaves: Vec::new(),
            evidence: None,
            draft: None,
            cost: None,
            attention: AttentionView::default(),
            parts: Vec::new(),
            asked: None,
            partial: None,
            waiting: false,
        }
    );
}

#[test]
fn card_names_the_character_as_doer_and_as_requester() {
    let entries = [added_by(character_writer(), "a", character())];
    let view = opened(&entries, 0);
    let helper = Who::Character {
        name: String::from(CHARACTER),
    };
    assert_eq!(view.doer, helper);
    assert_eq!(view.requester, helper);
}

#[test]
fn task_result_card_shows_the_result_once_reported_and_through_a_reject() {
    let mut entries = vec![added("a", character()), promised(0), reported(0, "room 2")];
    let reported_view = opened(&entries, 0);
    assert_eq!(reported_view.result.as_deref(), Some("room 2"));
    assert_eq!(reported_view.owed, Some(Owed::YesToWork));
    entries.push(moved(0, Party::Requester, Move::Reject));
    let rejected = opened(&entries, 0);
    assert_eq!(rejected.state, StateName::Promised);
    assert_eq!(rejected.result.as_deref(), Some("room 2"));
    assert_eq!(rejected.owed, None);
}

#[test]
fn task_counter_card_shows_the_offer_while_a_counter_stands() {
    let mut entries = vec![added("by monday", character()), countered(0, "by friday")];
    let view = opened(&entries, 0);
    assert_eq!(view.offer.as_deref(), Some("by friday"));
    assert_eq!(view.what, "by monday");
    assert_eq!(view.owed, Some(Owed::YesToTerms));
    entries.push(moved(0, Party::Requester, Move::Accept));
    let accepted = opened(&entries, 0);
    assert_eq!(accepted.offer, None);
    assert_eq!(accepted.what, "by friday");
}

#[test]
fn task_level_card_names_the_larger_tasks_nearest_first() {
    let entries = [
        added("the year", Doer::Person),
        added("the meeting", Doer::Person),
        added("book the room", Doer::Person),
        part_of(1, 0),
        part_of(2, 1),
    ];
    assert_eq!(opened(&entries, 2).lineage, vec!["the meeting", "the year"]);
    assert!(opened(&entries, 0).lineage.is_empty());
}

#[test]
fn card_links_what_it_waits_on_and_what_waits_on_it() {
    let mut entries = vec![
        added("find a date", character()),
        added("send the invitation", Doer::Person),
        added("order the food", Doer::Person),
        waits(1, 0),
        waits(2, 0),
    ];
    entries.extend([promised(0), reported(0, "the 3rd")]);
    let needed = CardLink {
        number: 0,
        what: String::from("find a date"),
        state: StateName::ReportedDone,
    };
    assert_eq!(opened(&entries, 1).waits_on, vec![needed]);
    assert!(opened(&entries, 1).waited_by.is_empty());
    let by: Vec<u64> = opened(&entries, 0)
        .waited_by
        .iter()
        .map(|link| link.number)
        .collect();
    assert_eq!(by, vec![1, 2]);
}

#[test]
fn task_ready_card_waits_until_everything_it_waits_on_is_accepted() {
    let mut entries = vec![
        added("find a date", character()),
        added("send the invitation", Doer::Person),
        waits(1, 0),
        promised(0),
        reported(0, "the 3rd"),
    ];
    let waiting = opened(&entries, 1);
    assert_eq!(waiting.ready, Readiness::Waits);
    assert_eq!(waiting.owed, None);
    assert_eq!(waiting.reporting, Reporting::None);
    entries.push(moved(0, Party::Requester, Move::Accept));
    let ready = opened(&entries, 1);
    assert_eq!(ready.ready, Readiness::Ready);
    assert_eq!(ready.owed, Some(Owed::Answer));
    assert_eq!(ready.reporting, Reporting::Result);
}

#[test]
fn task_ready_card_that_has_ended_is_ended_with_no_action() {
    let mut entries = vec![added("a", character())];
    entries.extend(finished(0, "r"));
    let view = opened(&entries, 0);
    assert_eq!(view.ready, Readiness::Ended);
    assert!(view.actions.is_empty());
    assert_eq!(view.owed, None);
    assert_eq!(view.reporting, Reporting::None);
}

#[test]
fn card_lets_the_person_report_only_their_own_card_at_requested_or_promised() {
    EVERY_STATE.into_iter().for_each(|state| {
        let expected = if matches!(state, State::Requested | State::Promised) {
            Reporting::Result
        } else {
            Reporting::None
        };
        assert_eq!(
            opened(&own_card_in(state), 0).reporting,
            expected,
            "{state:?}"
        );
    });
    assert_eq!(
        opened(&[added("a", character())], 0).reporting,
        Reporting::None
    );
}

#[test]
fn card_shows_what_the_session_says_about_the_character() {
    let proposal = Proposal {
        ask: String::from("7"),
        action: ActionKind::Send,
        tool: String::from("email"),
        summary: String::from("email bob: Hello"),
    };
    let line = LogLine {
        writer: LineWriter::Character,
        text: String::from("asking bob"),
    };
    let session = Session {
        asked: None,
        partial: None,
        run: Some(RunState::Asks),
        proposals: vec![proposal.clone()],
        log: vec![line.clone()],
        log_more: 9,
        explaining: false,
        draft: None,
        waiting: false,
        last_event: None,
    };
    let view = card(
        &board(&[added("a", character()), promised(0)]),
        0,
        session,
        now(),
    )
    .expect("card 0");
    assert_eq!(view.run, RunState::Asks);
    assert_eq!(view.proposals, vec![proposal]);
    assert_eq!(view.owed, Some(Owed::YesToAction));
    assert_eq!(view.log, vec![line]);
    assert_eq!(view.log_more, 9);
}

#[test]
fn new_view_offers_every_card_that_has_not_ended() {
    let mut entries = vec![
        added("open", Doer::Person),
        added("ended", character()),
        added("promised", character()),
        promised(2),
    ];
    entries.extend(finished(1, "r"));
    let view = new_view(&board(&entries), RunState::HostDown);
    assert_eq!(
        view.candidates,
        vec![
            CardLink {
                number: 0,
                what: String::from("open"),
                state: StateName::Requested
            },
            CardLink {
                number: 2,
                what: String::from("promised"),
                state: StateName::Promised
            },
        ]
    );
    assert_eq!(view.text_bytes, 1000);
    assert_eq!(view.waits_on_most, 16);
    assert_eq!(view.character, RunState::HostDown);
}

#[test]
fn new_view_offers_rows_candidates_at_most() {
    let entries: Vec<Entry> = (0..=LIMITS.rows)
        .map(|n| added(&format!("card {n}"), Doer::Person))
        .collect();
    assert_eq!(
        new_view(&board(&entries[..LIMITS.rows]), RunState::Idle)
            .candidates
            .len(),
        LIMITS.rows
    );
    assert_eq!(
        new_view(&board(&entries), RunState::Idle).candidates.len(),
        LIMITS.rows
    );
}

#[test]
fn task_refused_write_adds_the_entry_of_a_change_that_applies() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person)]);
    let mut graph = load(&store).expect("it replays").graph;
    let change = Change::Make {
        task: id(0),
        by: Party::Performer,
        mv: Move::Promise,
    };
    write(
        &mut store,
        &mut graph,
        character_writer(),
        at(),
        change.clone(),
    )
    .expect("it applies");
    assert_eq!(
        graph.task(id(0)).map(|t| t.commitment().state()),
        Some(State::Promised)
    );
    assert_eq!(
        store.appended().last(),
        Some(&Entry {
            writer: character_writer(),
            at: at(),
            change
        })
    );
}

#[test]
fn task_refused_write_adds_no_entry_for_a_change_that_does_not_apply() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person)]);
    let mut graph = load(&store).expect("it replays").graph;
    let refused = [
        Change::Make {
            task: id(0),
            by: Party::Requester,
            mv: Move::Accept,
        },
        Change::Make {
            task: id(9),
            by: Party::Performer,
            mv: Move::Promise,
        },
        Change::Link {
            from: id(0),
            kind: Edge::WaitsOn,
            to: id(0),
        },
        Change::ReportDone {
            task: id(0),
            result: what("too early"),
        },
    ];
    refused.into_iter().for_each(|change| {
        let failed = write(&mut store, &mut graph, Writer::Person, at(), change.clone())
            .expect_err("the change does not apply");
        assert_eq!(failed.error, ErrorKind::Refused, "{change:?}");
    });
    assert_eq!(store.appended().len(), 1, "nothing was written");
    assert_eq!(
        graph.task(id(0)).map(|t| t.commitment().state()),
        Some(State::Requested)
    );
}

#[test]
fn write_leaves_the_graph_as_it_was_when_the_store_refuses_the_entry() {
    let mut graph = load(&FullStore).expect("it reads as empty").graph;
    let change = Change::Add {
        terms: thread_flow_domain::commitment::Terms {
            what: what("a"),
            by: None,
        },
        done_when: DoneWhen::Person,
        doer: Doer::Person,
    };
    let failed = write(&mut FullStore, &mut graph, Writer::Person, at(), change)
        .expect_err("the store is full");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
    assert_eq!(failed.text, "the store is full");
    assert!(graph.ids().is_empty());
}

#[test]
fn task_number_add_numbers_cards_from_zero_in_the_order_added() {
    let mut store = SharedStore::new();
    (0..3).for_each(|expected| {
        let number = add(
            &mut store,
            at(),
            "a card",
            DoerChoice::Person,
            CHARACTER,
            &[],
        )
        .expect("it adds");
        assert_eq!(number, expected);
    });
}

#[test]
fn task_new_add_writes_one_add_by_the_person_at_the_time_given() {
    let mut store = SharedStore::new();
    let now = at() + Duration::from_secs(5);
    add(
        &mut store,
        now,
        "call bob",
        DoerChoice::Person,
        CHARACTER,
        &[],
    )
    .expect("it adds");
    assert_eq!(
        store.appended(),
        vec![Entry {
            writer: Writer::Person,
            at: now,
            change: Change::Add {
                terms: thread_flow_domain::commitment::Terms {
                    what: what("call bob"),
                    by: None
                },
                done_when: DoneWhen::Person,
                doer: Doer::Person,
            },
        }]
    );
}

#[test]
fn task_doer_add_gives_an_characters_card_to_the_character_by_name() {
    let mut store = SharedStore::new();
    add(
        &mut store,
        at(),
        "call bob",
        DoerChoice::Character,
        "scout",
        &[],
    )
    .expect("it adds");
    let board = load(&store).expect("it replays");
    assert_eq!(
        board.graph.task(id(0)).map(|t| t.doer().clone()),
        Some(Doer::Character {
            model: String::from("scout")
        })
    );
    assert_eq!(board.asked, vec![Writer::Person]);
}

#[test]
fn task_links_add_links_the_new_card_to_each_card_it_waits_on() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person), added("b", Doer::Person)]);
    let number = add(
        &mut store,
        at(),
        "c",
        DoerChoice::Person,
        CHARACTER,
        &[1, 0],
    )
    .expect("it adds");
    assert_eq!(number, 2);
    let board = load(&store).expect("it replays");
    assert_eq!(board.graph.waits_on(id(2)), vec![id(1), id(0)]);
    assert_eq!(store.appended().len(), 5, "one add and two links");
}

#[test]
fn add_links_a_card_named_twice_once() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person)]);
    add(
        &mut store,
        at(),
        "c",
        DoerChoice::Person,
        CHARACTER,
        &[0, 0, 0],
    )
    .expect("it adds");
    let board = load(&store).expect("the store still replays");
    assert_eq!(board.graph.waits_on(id(1)), vec![id(0)]);
}

#[test]
fn add_may_wait_on_a_card_that_has_ended() {
    let mut entries = vec![added("a", character())];
    entries.extend(finished(0, "r"));
    let mut store = SharedStore::holding(&entries);
    let number = add(&mut store, at(), "c", DoerChoice::Person, CHARACTER, &[0]).expect("it adds");
    assert_eq!(opened(&store.appended(), number).ready, Readiness::Ready);
}

#[test]
fn add_writes_nothing_when_a_card_to_wait_on_does_not_exist() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person)]);
    [&[1_u64][..], &[0, 7], &[u64::MAX]]
        .into_iter()
        .for_each(|missing| {
            let failed = add(
                &mut store,
                at(),
                "c",
                DoerChoice::Person,
                CHARACTER,
                missing,
            )
            .expect_err("no such card");
            assert_eq!(failed.error, ErrorKind::NoSuchCard);
        });
    assert_eq!(store.appended().len(), 1);
}

#[test]
fn add_cannot_wait_on_itself() {
    let mut store = SharedStore::new();
    let failed =
        add(&mut store, at(), "c", DoerChoice::Person, CHARACTER, &[0]).expect_err("card 0 is new");
    assert_eq!(failed.error, ErrorKind::NoSuchCard);
    assert!(store.appended().is_empty());
}

#[test]
fn task_terms_add_refuses_an_empty_text_and_one_over_a_thousand_bytes() {
    let mut store = SharedStore::new();
    [String::new(), "x".repeat(1001)]
        .into_iter()
        .for_each(|text| {
            let failed = add(&mut store, at(), &text, DoerChoice::Person, CHARACTER, &[])
                .expect_err("the text is refused");
            assert_eq!(failed.error, ErrorKind::BadText);
        });
    assert!(store.appended().is_empty());
}

#[test]
fn task_terms_add_takes_a_text_of_one_byte_and_of_a_thousand() {
    let mut store = SharedStore::new();
    [String::from("x"), "x".repeat(1000)]
        .into_iter()
        .for_each(|text| {
            add(&mut store, at(), &text, DoerChoice::Person, CHARACTER, &[]).expect("it adds");
        });
}

#[test]
fn add_on_a_store_that_cannot_be_read_is_a_broken_store() {
    let failed = add(
        &mut UnreadableStore,
        at(),
        "c",
        DoerChoice::Person,
        CHARACTER,
        &[],
    )
    .expect_err("the store fails");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
}

#[test]
fn add_on_a_store_that_cannot_append_is_a_broken_store() {
    let failed = add(
        &mut FullStore,
        at(),
        "c",
        DoerChoice::Person,
        CHARACTER,
        &[],
    )
    .expect_err("it is full");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
}

/// DOUBTFUL (see the report): a new card is one add and one link for each
/// card it waits on, written one entry at a time. When the store fails
/// between them, the card stays without its link, and so reads as ready.
#[test]
fn add_leaves_a_card_without_its_link_when_the_store_fails_after_the_add() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person)]);
    store.fail_appends_after(1);
    let failed = add(&mut store, at(), "c", DoerChoice::Person, CHARACTER, &[0])
        .expect_err("the link fails");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
    let board = load(&store).expect("the store still replays");
    assert_eq!(board.graph.ids().len(), 2, "the add was kept");
    assert!(board.graph.waits_on(id(1)).is_empty(), "the link was not");
}

#[test]
fn task_moves_act_allows_exactly_the_tables_moves_from_each_state() {
    EVERY_STATE.into_iter().for_each(|state| {
        EVERY_ACTION.into_iter().for_each(|action| {
            let entries = own_card_in(state);
            let mut store = SharedStore::holding(&entries);
            let outcome = act(&mut store, at(), 0, action);
            if allowed_from(state).contains(&action) {
                assert_eq!(outcome, Ok(()), "{action:?} from {state:?}");
                assert_eq!(store.appended().len(), entries.len() + 1);
            } else {
                let failed = outcome.expect_err("the table refuses it");
                assert_eq!(
                    failed.error,
                    ErrorKind::Refused,
                    "{action:?} from {state:?}"
                );
                assert_eq!(store.appended(), entries, "a refused move writes nothing");
            }
        });
    });
}

#[rstest]
#[case(State::Requested, Action::Promise, State::Promised)]
#[case(State::Requested, Action::Decline, State::Declined)]
#[case(State::Requested, Action::Withdraw, State::Withdrawn)]
#[case(State::Countered, Action::Accept, State::Promised)]
#[case(State::Countered, Action::Withdraw, State::Withdrawn)]
#[case(State::Promised, Action::Release, State::Released)]
#[case(State::Promised, Action::Withdraw, State::Withdrawn)]
#[case(State::ReportedDone, Action::Accept, State::Accepted)]
#[case(State::ReportedDone, Action::Reject, State::Promised)]
fn task_moves_act_leaves_the_card_in_the_state_the_table_gives(
    #[case] from: State,
    #[case] action: Action,
    #[case] to: State,
) {
    let mut store = SharedStore::holding(&own_card_in(from));
    act(&mut store, at(), 0, action).expect("the table allows it");
    assert_eq!(state_of(&store, 0), to, "{action:?} from {from:?}");
}

#[test]
fn act_writes_the_move_by_the_person_for_the_side_the_move_belongs_to() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person)]);
    let now = at() + Duration::from_secs(9);
    act(&mut store, now, 0, Action::Promise).expect("it applies");
    act(&mut store, now, 0, Action::Withdraw).expect("it applies");
    let written = store.appended();
    assert_eq!(
        written[1..],
        [
            Entry {
                writer: Writer::Person,
                at: now,
                change: Change::Make {
                    task: id(0),
                    by: Party::Performer,
                    mv: Move::Promise
                }
            },
            Entry {
                writer: Writer::Person,
                at: now,
                change: Change::Make {
                    task: id(0),
                    by: Party::Requester,
                    mv: Move::Withdraw
                }
            },
        ]
    );
}

#[test]
fn act_refuses_a_doers_move_on_a_card_the_character_does() {
    [Action::Promise, Action::Decline]
        .into_iter()
        .for_each(|action| {
            let mut store = SharedStore::holding(&[added("a", character())]);
            let failed = act(&mut store, at(), 0, action).expect_err("not the person's side");
            assert_eq!(failed.error, ErrorKind::Refused);
            assert_eq!(store.appended().len(), 1);
        });
    let mut store = SharedStore::holding(&[added("a", character()), promised(0)]);
    let failed = act(&mut store, at(), 0, Action::Release).expect_err("not the person's side");
    assert_eq!(failed.error, ErrorKind::Refused);
}

#[test]
fn act_refuses_a_requesters_move_on_a_card_an_character_asked_for() {
    let entries = [
        added_by(character_writer(), "a question", Doer::Person),
        promised(0),
        reported(0, "r"),
    ];
    [Action::Accept, Action::Reject, Action::Withdraw]
        .into_iter()
        .for_each(|action| {
            let mut store = SharedStore::holding(&entries);
            let failed = act(&mut store, at(), 0, action).expect_err("not the person's side");
            assert_eq!(failed.error, ErrorKind::Refused);
            assert_eq!(store.appended().len(), entries.len());
        });
}

#[test]
fn act_on_a_card_that_does_not_exist_is_no_such_card() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person)]);
    let failed = act(&mut store, at(), 1, Action::Promise).expect_err("no card 1");
    assert_eq!(failed.error, ErrorKind::NoSuchCard);
    assert_eq!(store.appended().len(), 1);
}

#[test]
fn act_on_a_store_that_cannot_be_read_is_a_broken_store() {
    let failed = act(&mut UnreadableStore, at(), 0, Action::Promise).expect_err("it fails");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
}

#[test]
fn act_on_a_store_that_cannot_append_is_a_broken_store() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person)]);
    store.fail_appends_after(0);
    let failed = act(&mut store, at(), 0, Action::Promise).expect_err("it fails");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
    assert_eq!(state_of(&store, 0), State::Requested);
}

#[test]
fn task_result_report_on_a_promised_card_writes_the_report_with_its_result() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person), promised(0)]);
    report(&mut store, at(), 0, "called, all fine").expect("it applies");
    assert_eq!(
        store.changes().last(),
        Some(&Change::ReportDone {
            task: id(0),
            result: what("called, all fine")
        })
    );
    assert_eq!(state_of(&store, 0), State::ReportedDone);
    assert_eq!(store.appended().len(), 3);
}

#[test]
fn report_on_a_requested_card_promises_first_so_it_is_two_entries() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person)]);
    report(&mut store, at(), 0, "done").expect("it applies");
    assert_eq!(
        store.changes()[1..],
        [
            Change::Make {
                task: id(0),
                by: Party::Performer,
                mv: Move::Promise
            },
            Change::ReportDone {
                task: id(0),
                result: what("done")
            },
        ]
    );
    assert!(
        store.appended()[1..]
            .iter()
            .all(|e| e.writer == Writer::Person)
    );
}

#[test]
fn task_result_report_after_a_reject_puts_the_new_result_in_place_of_the_old() {
    let mut store = SharedStore::holding(&[
        added_by(character_writer(), "a question", Doer::Person),
        promised(0),
        reported(0, "first"),
        moved(0, Party::Requester, Move::Reject),
    ]);
    report(&mut store, at(), 0, "second").expect("it applies");
    assert_eq!(
        opened(&store.appended(), 0).result.as_deref(),
        Some("second")
    );
}

#[test]
fn report_on_a_card_the_character_does_is_refused() {
    let mut store = SharedStore::holding(&[added("a", character()), promised(0)]);
    let failed = report(&mut store, at(), 0, "done").expect_err("not the person's work");
    assert_eq!(failed.error, ErrorKind::Refused);
    assert_eq!(store.appended().len(), 2);
}

#[test]
fn report_from_a_state_that_allows_none_is_refused_and_writes_nothing() {
    EVERY_STATE
        .into_iter()
        .filter(|state| !matches!(state, State::Requested | State::Promised))
        .for_each(|state| {
            let entries = own_card_in(state);
            let mut store = SharedStore::holding(&entries);
            let failed = report(&mut store, at(), 0, "done").expect_err("no report from here");
            assert_eq!(failed.error, ErrorKind::Refused, "{state:?}");
            assert_eq!(store.appended(), entries, "{state:?}");
        });
}

#[test]
fn report_on_a_card_that_does_not_exist_is_no_such_card() {
    let mut store = SharedStore::new();
    let failed = report(&mut store, at(), 0, "done").expect_err("no card 0");
    assert_eq!(failed.error, ErrorKind::NoSuchCard);
}

#[test]
fn task_terms_report_refuses_an_empty_result_and_one_over_a_thousand_bytes() {
    let entries = [added("a", Doer::Person)];
    let mut store = SharedStore::holding(&entries);
    [String::new(), "x".repeat(1001)]
        .into_iter()
        .for_each(|text| {
            let failed = report(&mut store, at(), 0, &text).expect_err("the text is refused");
            assert_eq!(failed.error, ErrorKind::BadText);
        });
    assert_eq!(store.appended(), entries, "not even the promise");
    report(&mut store, at(), 0, &"x".repeat(1000)).expect("a thousand bytes fit");
}

#[test]
fn report_on_a_store_that_cannot_be_read_is_a_broken_store() {
    let failed = report(&mut UnreadableStore, at(), 0, "done").expect_err("it fails");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
}

/// DOUBTFUL (see the report): a report on a requested card is two entries,
/// written one at a time. When the store fails between them, the promise
/// stays and the report is lost.
#[test]
fn report_leaves_the_promise_when_the_store_fails_before_the_report() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person)]);
    store.fail_appends_after(1);
    let failed = report(&mut store, at(), 0, "done").expect_err("the report fails");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
    assert_eq!(state_of(&store, 0), State::Promised);
}

#[test]
fn task_ready_report_on_a_card_that_still_waits_on_another_is_refused() {
    let entries = [
        added("first", Doer::Person),
        added("second", Doer::Person),
        waits(1, 0),
    ];
    assert_eq!(opened(&entries, 1).reporting, Reporting::None);
    let mut store = SharedStore::holding(&entries);
    let failed = report(&mut store, at(), 1, "done anyway").expect_err("it still waits");
    assert_eq!(failed.error, ErrorKind::Refused);
    assert_eq!(failed.text, "the card waits on another, or has ended");
    assert_eq!(store.appended(), entries, "not even the promise");
}

#[test]
fn task_ready_report_is_taken_once_the_card_it_waits_on_is_accepted() {
    let mut entries = vec![
        added("first", Doer::Person),
        added("second", Doer::Person),
        waits(1, 0),
    ];
    entries.extend(finished(0, "r"));
    let mut store = SharedStore::holding(&entries);
    assert_eq!(report(&mut store, at(), 1, "done"), Ok(()));
}

#[test]
fn a_card_the_person_asked_for_and_did_owes_their_yes_once_reported() {
    let entries = [
        added("mine", Doer::Person),
        added("the character's next step", character()),
        waits(1, 0),
        promised(0),
        reported(0, "done"),
    ];
    let mine = opened(&entries, 0);
    assert_eq!(mine.owed, Some(Owed::YesToWork));
    assert_eq!(mine.actions, vec![Action::Accept, Action::Reject]);
    assert_eq!(opened(&entries, 1).ready, Readiness::Waits);
    assert_eq!(listed(&entries).cards[0].owed, Some(Owed::YesToWork));
}

#[test]
fn list_puts_the_persons_own_reported_card_after_the_other_needs_and_before_the_rest() {
    let entries = [
        added("mine, reported", Doer::Person),
        added("the character's, at work", character()),
        added("mine, to answer", Doer::Person),
        added("the character's, reported", character()),
        promised(0),
        reported(0, "done"),
        promised(1),
        promised(3),
        reported(3, "done"),
    ];
    let list = listed(&entries);
    assert_eq!(numbers(&list), vec![2, 3, 0, 1]);
    let owed: Vec<Option<Owed>> = list.cards.iter().map(|row| row.owed).collect();
    assert_eq!(
        owed,
        vec![
            Some(Owed::Answer),
            Some(Owed::YesToWork),
            Some(Owed::YesToWork),
            None
        ]
    );
}

#[test]
fn a_reported_card_an_character_asked_the_person_for_owes_the_person_nothing() {
    let entries = [
        added_by(character_writer(), "a question", Doer::Person),
        promised(0),
        reported(0, "the answer"),
    ];
    assert_eq!(opened(&entries, 0).owed, None);
    assert_eq!(listed(&entries).cards[0].owed, None);
}

#[test]
fn task_when_every_read_and_every_write_replays_the_store_once() {
    let mut store = SharedStore::holding(&[added("a", Doer::Person)]);
    let before = store.reads();
    let _ = load(&store);
    assert_eq!(store.reads(), before + 1);
    add(&mut store, at(), "b", DoerChoice::Person, CHARACTER, &[0]).expect("it adds");
    assert_eq!(store.reads(), before + 2);
    act(&mut store, at(), 0, Action::Promise).expect("it applies");
    assert_eq!(store.reads(), before + 3);
    report(&mut store, at(), 0, "done").expect("it applies");
    assert_eq!(store.reads(), before + 4);
    let _ = act(&mut store, at(), 0, Action::Promise);
    assert_eq!(store.reads(), before + 5, "a refused write replayed first");
}
