// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The core's one entry (`src/core.rs`): `Core::handle` over the fakes. The
//! person's intents and their failures, the outer loop that starts the
//! characters' cards, what a settled run writes, and every way the model host is
//! denied a step it was not granted.

mod common;

use base64::Engine as _;
use common::{
    AUDIT_FILE, CHARACTER, Kit, Op, a_model, access, added, assistant_entry, at, character,
    character_writer, failure, kit, kit_over, kit_up, kit_with, priority, read_file, settings,
    settings_with, settings_with_no_model, tell, tool_result, user_entry, user_message, waits,
    what, write_file,
};
use proptest::prelude::*;
use rstest::rstest;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;
use thread_flow_domain::commitment::{Move, Party};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::Doer;
use thread_flow_ports::host::{
    CONTEXT_MESSAGES, Ending, FromHost, HostError, LINE_BYTES, Model, Outcome, Question, ToHost,
    Tool,
};
use thread_flow_protocol::{
    Action, ActionKind, CardRow, Decision, DoerChoice, ErrorKind, Intent, LIMITS, LineWriter, Owed,
    Part, Permission, Proposal, Readiness, Reporting, RunState, StateName, View, ViewRef, Who,
};
use thread_flow_service::context::{self, CONTEXT_BYTES, LEFT_OUT};
use thread_flow_service::core::{Core, Event, FILE_BYTES, NAME_BYTES, REQUESTS_KEPT, Settings};
use thread_flow_service::fakes::FileRequest;
use thread_flow_service::permissions::Permissions;
use thread_flow_service::runs::{CHARACTERS_MOST, PROPOSALS_MOST, run_id};

const NO_GRANT: &str = "no permission was given for this step";

/// A core whose host is up, with one character's card at work: card 0.
fn working() -> (Kit, u64) {
    working_with(Permissions::for_a_new_character())
}

fn working_with(permissions: Permissions) -> (Kit, u64) {
    let mut kit = kit_with(settings_with(permissions));
    kit.ready();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    assert_eq!(kit.started(), vec![run_id(card)]);
    (kit, card)
}

/// Permissions under which every file tool and every tell is proposed.
fn everything_proposed() -> Permissions {
    Permissions::none()
        .with(ActionKind::ChangeFile, Permission::Propose)
        .with(ActionKind::Send, Permission::Propose)
}

/// Permissions under which every file tool and every tell happens alone.
fn everything_alone() -> Permissions {
    Permissions::none()
        .with(ActionKind::ChangeFile, Permission::Alone)
        .with(ActionKind::Send, Permission::Alone)
}

fn character_card(kit: &mut Kit, text: &str) -> u64 {
    kit.new_card(text, DoerChoice::Character, &[])
}

fn row(kit: &mut Kit, number: u64) -> CardRow {
    kit.list()
        .cards
        .into_iter()
        .find(|row| row.number == number)
        .expect("the card is in the list")
}

fn error_of(outcome: &Outcome) -> Option<HostError> {
    match outcome {
        Outcome::Failed { error, .. } => Some(*error),
        _ => None,
    }
}

fn never() -> Outcome {
    Outcome::Failed {
        error: HostError::Never,
        text: String::from(NO_GRANT),
    }
}

fn bytes_of(outcome: &Outcome) -> Vec<u8> {
    match outcome {
        Outcome::Bytes { base64 } => base64::engine::general_purpose::STANDARD
            .decode(base64)
            .expect("the bytes are base64"),
        other => panic!("the file's bytes, not {other:?}"),
    }
}

fn permit_args(path: &str) -> Value {
    json!({ "path": path })
}

fn tell_args(to: &str, text: &str) -> Value {
    json!({ "to": to, "text": text })
}

/// Whether the device was asked for anything but the real place of `path`.
fn touched(kit: &Kit, path: &str) -> bool {
    let path = PathBuf::from(path);
    kit.files.requests().iter().any(|request| match request {
        FileRequest::Resolve(_) => false,
        FileRequest::Read(p)
        | FileRequest::Size(p)
        | FileRequest::Write(p)
        | FileRequest::Append(p) => *p == path,
    })
}

fn promises(kit: &Kit, card: u64) -> usize {
    kit.store
        .changes()
        .iter()
        .filter(|change| {
            matches!(change, Change::Make { task, mv: Move::Promise, .. } if *task == TaskId::numbered(card))
        })
        .count()
}

fn expect_failed(views: &[View], error: ErrorKind) {
    let failed = failure(views).expect("the intent failed");
    assert_eq!(failed.error, error, "{}", failed.text);
}

// ---------------------------------------------------------------- the views

#[test]
fn core_new_starts_with_the_host_down_and_sends_nothing() {
    let mut kit = kit();
    assert!(kit.host.records().is_empty());
    assert!(kit.store.requests().is_empty());
    match kit.show(ViewRef::New).first() {
        Some(View::New(new)) => assert_eq!(new.character, RunState::HostDown),
        other => panic!("the form, not {other:?}"),
    }
}

/// The service reaches everything outside itself through a port it defines, each
/// with a fake the test fills (`CORE-ports`).
#[test]
fn core_new_takes_the_fakes_as_they_are() {
    let ports = common::plain_ports(Vec::new());
    let mut core = Core::new(ports, settings());
    let views = core.handle(Event::Intent(Intent::Show {
        view: ViewRef::List,
    }));
    assert!(matches!(views.as_slice(), [View::List(list)] if list.cards.is_empty()));
}

#[test]
fn show_list_on_an_empty_store_is_one_empty_list() {
    let mut kit = kit();
    let views = kit.show(ViewRef::List);
    match views.as_slice() {
        [View::List(list)] => {
            assert!(list.cards.is_empty());
            assert_eq!((list.more, list.ended), (0, 0));
        }
        other => panic!("one list, not {other:?}"),
    }
}

#[test]
fn show_help_names_the_version_the_bounds_the_permissions_and_the_model() {
    let mut kit = kit();
    match kit.show(ViewRef::Help).as_slice() {
        [View::Help(help)] => {
            assert_eq!(help.version, "0.1.0-test");
            assert_eq!(help.text_bytes, LIMITS.text_bytes as u64);
            assert_eq!(help.characters_most, CHARACTERS_MOST as u64);
            assert_eq!(help.permissions, Permissions::for_a_new_character().rows());
            assert_eq!(help.model.as_deref(), Some("test/model"));
        }
        other => panic!("the help, not {other:?}"),
    }
}

#[test]
fn show_help_names_a_providers_model_as_provider_and_model() {
    let mut kit = kit_with(Settings {
        model: Some(Model {
            provider: String::from("anthropic"),
            model: String::from("claude-x"),
        }),
        ..settings()
    });
    match kit.show(ViewRef::Help).as_slice() {
        [View::Help(help)] => assert_eq!(help.model.as_deref(), Some("anthropic/claude-x")),
        other => panic!("the help, not {other:?}"),
    }
}

#[test]
fn c_ai_optional_show_help_has_no_model_when_none_is_set() {
    let mut kit = kit_with(settings_with_no_model());
    match kit.show(ViewRef::Help).as_slice() {
        [View::Help(help)] => assert_eq!(help.model, None),
        other => panic!("the help, not {other:?}"),
    }
}

#[test]
fn show_new_says_what_an_character_would_do_with_a_card_now() {
    let character_of = |kit: &mut Kit| match kit.show(ViewRef::New).first() {
        Some(View::New(new)) => new.character,
        other => panic!("the form, not {other:?}"),
    };
    assert_eq!(
        character_of(&mut kit_with(settings_with_no_model())),
        RunState::NoModel
    );
    assert_eq!(character_of(&mut kit()), RunState::HostDown);
    assert_eq!(character_of(&mut kit_up()), RunState::Idle);
}

#[test]
fn show_new_offers_the_cards_that_have_not_ended() {
    let mut kit = kit();
    kit.new_card("first", DoerChoice::Person, &[]);
    kit.new_card("second", DoerChoice::Person, &[]);
    kit.intent(Intent::Move {
        card: 0,
        action: Action::Withdraw,
    });
    match kit.show(ViewRef::New).first() {
        Some(View::New(new)) => {
            let offered: Vec<u64> = new.candidates.iter().map(|c| c.number).collect();
            assert_eq!(offered, vec![1]);
            assert_eq!(new.waits_on_most, LIMITS.waits_on as u64);
        }
        other => panic!("the form, not {other:?}"),
    }
}

#[rstest]
fn show_card_that_does_not_exist_fails_as_no_such_card(#[values(0, 5, u64::MAX)] number: u64) {
    let mut kit = kit();
    let views = kit.show(ViewRef::Card { number });
    expect_failed(&views, ErrorKind::NoSuchCard);
    assert_eq!(views.len(), 1);
}

#[test]
fn show_card_shows_exactly_log_lines_of_its_session_and_counts_the_rest() {
    let mut kit = kit();
    let card = kit.new_card("mine", DoerChoice::Person, &[]);
    let session = |lines: usize| {
        (0..lines)
            .map(|n| format!("{}\n", user_entry(&format!("line {n}"))))
            .collect::<String>()
    };
    let path = "/data/sessions/card-0.jsonl";
    kit.files.put(path, session(LIMITS.log_lines).as_bytes());
    let at_the_limit = kit.card(card);
    assert_eq!(at_the_limit.log.len(), LIMITS.log_lines);
    assert_eq!(at_the_limit.log_more, 0);
    kit.files
        .put(path, session(LIMITS.log_lines + 1).as_bytes());
    let one_past = kit.card(card);
    assert_eq!(one_past.log.len(), LIMITS.log_lines);
    assert_eq!(one_past.log_more, 1);
    assert_eq!(one_past.log[0].text, "line 1");
}

#[rstest]
fn task_when_every_show_of_cards_replays_the_store(
    #[values(ViewRef::List, ViewRef::Card { number: 0 }, ViewRef::New)] view: ViewRef,
) {
    let mut kit = kit();
    kit.new_card("mine", DoerChoice::Person, &[]);
    let before = kit.store.reads();
    kit.show(view.clone());
    assert_eq!(kit.store.reads(), before + 1, "{view:?}");
}

// ------------------------------------------------------- the person's cards

#[test]
fn new_card_answers_with_the_way_to_the_new_card() {
    let mut kit = kit();
    let views = kit.intent(Intent::NewCard {
        what: String::from("call the venue"),
        doer: DoerChoice::Person,
        waits_on: Vec::new(),
        request: String::from("k1"),
    });
    assert_eq!(
        views,
        vec![View::Go {
            view: ViewRef::Card { number: 0 }
        }]
    );
    let card = kit.card(0);
    assert_eq!(card.what, "call the venue");
    assert_eq!(card.added, "2026-11-21T12:00:00Z");
    assert_eq!(card.run, RunState::Idle);
}

#[test]
fn new_card_stamps_its_entries_with_the_clocks_time() {
    let mut kit = kit();
    kit.clock.tick(Duration::from_secs(61));
    kit.new_card("later", DoerChoice::Person, &[]);
    assert_eq!(kit.card(0).added, "2026-11-21T12:01:01Z");
    assert_eq!(kit.store.appended()[0].at, at() + Duration::from_secs(61));
}

#[test]
fn new_card_names_the_settings_character_as_the_doer_of_an_characters_card() {
    let mut kit = kit();
    let card = character_card(&mut kit, "book the room");
    assert_eq!(
        kit.card(card).doer,
        Who::Character {
            name: String::from(CHARACTER)
        }
    );
}

#[test]
fn new_card_is_idempotent_on_its_request_key() {
    let mut kit = kit();
    let intent = Intent::NewCard {
        what: String::from("call the venue"),
        doer: DoerChoice::Person,
        waits_on: Vec::new(),
        request: String::from("k1"),
    };
    let first = kit.intent(intent.clone());
    let written = kit.store.appended().len();
    let second = kit.intent(intent);
    assert_eq!(first, second);
    assert_eq!(kit.store.appended().len(), written, "nothing was added");
    assert_eq!(kit.list().cards.len(), 1);
}

#[test]
fn new_card_with_a_known_key_adds_nothing_even_with_other_words() {
    let mut kit = kit();
    let with = |what: &str| Intent::NewCard {
        what: what.to_owned(),
        doer: DoerChoice::Person,
        waits_on: Vec::new(),
        request: String::from("k1"),
    };
    kit.intent(with("first words"));
    let again = kit.intent(with("other words"));
    assert_eq!(
        again,
        vec![View::Go {
            view: ViewRef::Card { number: 0 }
        }]
    );
    assert_eq!(kit.list().cards.len(), 1);
    assert_eq!(kit.card(0).what, "first words");
}

#[test]
fn new_card_with_another_key_adds_another_card() {
    let mut kit = kit();
    assert_eq!(kit.new_card("one", DoerChoice::Person, &[]), 0);
    assert_eq!(kit.new_card("one", DoerChoice::Person, &[]), 1);
}

#[test]
fn new_card_that_failed_does_not_remember_its_key() {
    let mut kit = kit();
    let with = |what: &str| Intent::NewCard {
        what: what.to_owned(),
        doer: DoerChoice::Person,
        waits_on: Vec::new(),
        request: String::from("k1"),
    };
    expect_failed(&kit.intent(with("")), ErrorKind::BadText);
    assert_eq!(
        kit.intent(with("now with words")),
        vec![View::Go {
            view: ViewRef::Card { number: 0 }
        }]
    );
}

#[test]
fn new_card_remembers_requests_kept_keys_and_forgets_the_oldest_after_that() {
    let mut kit = kit();
    let with = |key: String| Intent::NewCard {
        what: String::from("a card"),
        doer: DoerChoice::Person,
        waits_on: Vec::new(),
        request: key,
    };
    kit.intent(with(String::from("the first")));
    (1..REQUESTS_KEPT).for_each(|n| {
        kit.intent(with(format!("other-{n}")));
    });
    let cards = kit.store.appended().len();
    assert_eq!(cards, REQUESTS_KEPT);
    kit.intent(with(String::from("the first")));
    assert_eq!(kit.store.appended().len(), cards, "still remembered");
    kit.intent(with(String::from("one more")));
    kit.intent(with(String::from("the first")));
    assert_eq!(
        kit.store.appended().len(),
        cards + 2,
        "the oldest key was forgotten, so it adds again"
    );
}

#[test]
fn new_card_that_waits_on_another_shows_the_link_both_ways() {
    let mut kit = kit();
    let first = kit.new_card("first", DoerChoice::Person, &[]);
    let second = kit.new_card("second", DoerChoice::Person, &[first]);
    assert_eq!(kit.card(second).waits_on[0].number, first);
    assert_eq!(kit.card(first).waited_by[0].number, second);
    assert_eq!(kit.card(second).ready, Readiness::Waits);
}

/// The service holds every rule and every record, computes every view, and runs
/// the character loop (`CORE-truth`).
#[test]
fn the_persons_own_card_goes_from_requested_to_accepted_by_their_moves() {
    let mut kit = kit();
    let card = kit.new_card("call the venue", DoerChoice::Person, &[]);
    let promised_view = kit.intent(Intent::Move {
        card,
        action: Action::Promise,
    });
    match promised_view.as_slice() {
        [View::Card(view)] => {
            assert_eq!(view.state, StateName::Promised);
            assert_eq!(view.reporting, Reporting::Result);
        }
        other => panic!("the card, not {other:?}"),
    }
    let reported_view = kit.intent(Intent::Report {
        card,
        result: String::from("they have room on the 3rd"),
    });
    match reported_view.as_slice() {
        [View::Card(view)] => {
            assert_eq!(view.state, StateName::ReportedDone);
            assert_eq!(view.result.as_deref(), Some("they have room on the 3rd"));
        }
        other => panic!("the card, not {other:?}"),
    }
    kit.intent(Intent::Move {
        card,
        action: Action::Accept,
    });
    assert_eq!(kit.card(card).state, StateName::Accepted);
    let list = kit.list();
    assert!(list.cards.is_empty());
    assert_eq!(list.ended, 1);
    assert!(kit.host.records().is_empty(), "no character was involved");
}

/// The service writes one entry for each move the person makes (`CORE-entries`).
#[test]
fn report_on_a_requested_card_is_one_intent_and_two_entries() {
    let mut kit = kit();
    let card = kit.new_card("call the venue", DoerChoice::Person, &[]);
    kit.intent(Intent::Report {
        card,
        result: String::from("done"),
    });
    assert_eq!(kit.store.appended().len(), 3);
    assert_eq!(kit.card(card).state, StateName::ReportedDone);
}

// -------------------------------------------------- every kind of failure

#[test]
fn new_card_with_an_empty_text_fails_as_bad_text_and_adds_nothing() {
    let mut kit = kit();
    let views = kit.intent(Intent::NewCard {
        what: String::new(),
        doer: DoerChoice::Person,
        waits_on: Vec::new(),
        request: String::from("k"),
    });
    expect_failed(&views, ErrorKind::BadText);
    assert!(kit.store.appended().is_empty());
}

/// The service checks an intent's sizes at the door and refuses one that does not
/// fit with a `Failed` view (`CORE-check`).
#[test]
fn task_terms_new_card_takes_text_bytes_and_refuses_one_byte_more() {
    let mut kit = kit();
    let with = |bytes: usize, key: &str| Intent::NewCard {
        what: "x".repeat(bytes),
        doer: DoerChoice::Person,
        waits_on: Vec::new(),
        request: key.to_owned(),
    };
    assert!(failure(&kit.intent(with(LIMITS.text_bytes, "a"))).is_none());
    expect_failed(
        &kit.intent(with(LIMITS.text_bytes + 1, "b")),
        ErrorKind::BadText,
    );
    assert_eq!(kit.store.appended().len(), 1);
}

#[rstest]
#[case(String::new())]
#[case("x".repeat(LIMITS.text_bytes + 1))]
fn task_terms_report_takes_text_bytes_and_refuses_one_byte_more_or_none(#[case] bad: String) {
    let mut kit = kit();
    let card = kit.new_card("mine", DoerChoice::Person, &[]);
    let views = kit.intent(Intent::Report { card, result: bad });
    expect_failed(&views, ErrorKind::BadText);
    assert_eq!(kit.card(card).state, StateName::Requested);
    let views = kit.intent(Intent::Report {
        card,
        result: "x".repeat(LIMITS.text_bytes),
    });
    assert!(failure(&views).is_none());
}

#[test]
fn an_intent_on_a_card_that_does_not_exist_fails_as_no_such_card() {
    let mut kit = kit();
    expect_failed(
        &kit.intent(Intent::Move {
            card: 3,
            action: Action::Promise,
        }),
        ErrorKind::NoSuchCard,
    );
    expect_failed(
        &kit.intent(Intent::Report {
            card: 3,
            result: String::from("done"),
        }),
        ErrorKind::NoSuchCard,
    );
    expect_failed(
        &kit.intent(Intent::NewCard {
            what: String::from("x"),
            doer: DoerChoice::Person,
            waits_on: vec![3],
            request: String::from("k"),
        }),
        ErrorKind::NoSuchCard,
    );
    expect_failed(
        &kit.intent(Intent::Show {
            view: ViewRef::Card { number: 3 },
        }),
        ErrorKind::NoSuchCard,
    );
    assert!(kit.store.appended().is_empty());
}

#[rstest]
fn task_moves_a_move_the_card_does_not_allow_fails_as_refused_and_writes_nothing(
    #[values(Action::Accept, Action::Reject, Action::Release)] action: Action,
) {
    let mut kit = kit();
    let card = kit.new_card("mine", DoerChoice::Person, &[]);
    let written = kit.store.appended().len();
    let views = kit.intent(Intent::Move { card, action });
    expect_failed(&views, ErrorKind::Refused);
    assert_eq!(kit.store.appended().len(), written);
}

#[test]
fn a_report_on_the_characters_card_fails_as_refused() {
    let mut kit = kit();
    let card = character_card(&mut kit, "the character's");
    let views = kit.intent(Intent::Report {
        card,
        result: String::from("i did it myself"),
    });
    expect_failed(&views, ErrorKind::Refused);
}

#[rstest]
fn a_store_that_cannot_be_read_fails_every_show_of_cards_as_broken_store(
    #[values(ViewRef::List, ViewRef::Card { number: 0 }, ViewRef::New)] view: ViewRef,
) {
    let mut kit = kit();
    kit.new_card("mine", DoerChoice::Person, &[]);
    kit.store.fail_reads(true);
    let views = kit.show(view);
    assert_eq!(views.len(), 1);
    expect_failed(&views, ErrorKind::BrokenStore);
    kit.store.fail_reads(false);
    assert_eq!(
        kit.list().cards.len(),
        1,
        "the store mends, the core goes on"
    );
}

#[test]
fn show_help_works_with_a_store_that_cannot_be_read_and_does_not_read_it() {
    let mut kit = kit();
    kit.store.fail_reads(true);
    let reads = kit.store.reads();
    let views = kit.show(ViewRef::Help);
    assert!(matches!(views.as_slice(), [View::Help(_)]), "{views:?}");
    assert_eq!(kit.store.reads(), reads);
}

#[test]
fn a_store_that_cannot_be_read_fails_every_write_as_broken_store() {
    let mut kit = kit();
    kit.new_card("mine", DoerChoice::Person, &[]);
    kit.store.fail_reads(true);
    expect_failed(
        &kit.intent(Intent::NewCard {
            what: String::from("x"),
            doer: DoerChoice::Person,
            waits_on: Vec::new(),
            request: String::from("k"),
        }),
        ErrorKind::BrokenStore,
    );
    expect_failed(
        &kit.intent(Intent::Move {
            card: 0,
            action: Action::Promise,
        }),
        ErrorKind::BrokenStore,
    );
    expect_failed(
        &kit.intent(Intent::Report {
            card: 0,
            result: String::from("done"),
        }),
        ErrorKind::BrokenStore,
    );
    assert_eq!(kit.store.appended().len(), 1);
}

#[test]
fn a_store_that_cannot_append_fails_a_write_as_broken_store() {
    let mut kit = kit();
    kit.new_card("mine", DoerChoice::Person, &[]);
    kit.store.fail_appends_after(0);
    let views = kit.intent(Intent::Move {
        card: 0,
        action: Action::Promise,
    });
    expect_failed(&views, ErrorKind::BrokenStore);
    let views = kit.intent(Intent::NewCard {
        what: String::from("x"),
        doer: DoerChoice::Person,
        waits_on: Vec::new(),
        request: String::from("k"),
    });
    expect_failed(&views, ErrorKind::BrokenStore);
    assert_eq!(kit.card(0).state, StateName::Requested);
}

#[test]
fn a_store_with_an_entry_that_does_not_apply_fails_as_broken_store() {
    let entries = [
        added("a", Doer::Person),
        common::moved(0, Party::Requester, Move::Accept),
    ];
    let mut kit = kit_over(settings(), &entries);
    let views = kit.show(ViewRef::List);
    let failed = failure(&views).expect("the store is broken");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
    assert_eq!(failed.text, "entry 1 does not apply");
}

#[test]
fn a_broken_store_shows_once_more_when_the_outer_loop_also_reads_it() {
    let mut kit = kit_up();
    kit.store.fail_reads(true);
    let views = kit.show(ViewRef::List);
    assert_eq!(
        views.len(),
        3,
        "the show's failure, then the loop's, then the fault's news"
    );
    assert!(
        matches!(&views[0], View::Failed(failed) if failed.error == ErrorKind::BrokenStore),
        "{:?}",
        views[0]
    );
    assert!(
        matches!(&views[1], View::Failed(failed) if failed.error == ErrorKind::BrokenStore),
        "{:?}",
        views[1]
    );
    assert_eq!(views[2], View::Changed);
    assert_eq!(
        kit.show(ViewRef::List).len(),
        2,
        "the same fault is not news a second time"
    );
}

#[rstest]
#[case("999")]
#[case("abc")]
#[case("-1")]
#[case("101 ")]
fn a_decide_for_a_question_that_does_not_wait_fails_as_no_such_ask(#[case] ask: &str) {
    let (mut kit, card) = working();
    let views = kit.intent(Intent::Decide {
        card,
        ask: ask.to_owned(),
        decision: Decision::Allow,
    });
    let failed = failure(&views).expect("no such question");
    assert_eq!(failed.error, ErrorKind::NoSuchAsk);
    assert_eq!(failed.text, ask);
    assert!(kit.replies().is_empty());
    assert!(kit.audit().is_empty());
}

#[rstest]
fn a_decide_for_a_card_with_no_run_or_no_card_at_all_fails_as_no_such_ask(
    #[values(0, 77)] card: u64,
) {
    let mut kit = kit_up();
    kit.new_card("mine", DoerChoice::Person, &[]);
    let views = kit.decide(card, 1, Decision::Allow);
    expect_failed(&views, ErrorKind::NoSuchAsk);
}

// --------------------------------------------- the outer loop: what starts

#[test]
fn c_ai_optional_with_no_model_nothing_starts_and_the_card_says_no_model() {
    let mut kit = kit_with(settings_with_no_model());
    kit.ready();
    let card = character_card(&mut kit, "book the room");
    assert!(kit.started().is_empty());
    assert_eq!(row(&mut kit, card).run, RunState::NoModel);
    let view = kit.card(card);
    assert_eq!(view.run, RunState::NoModel);
    assert_eq!(view.state, StateName::Requested);
    assert_eq!(kit.store.appended().len(), 1, "no promise was written");
}

#[test]
fn c_ai_optional_with_no_model_the_persons_own_cards_still_work() {
    let mut kit = kit_with(settings_with_no_model());
    let card = kit.new_card("mine", DoerChoice::Person, &[]);
    kit.intent(Intent::Report {
        card,
        result: String::from("done"),
    });
    kit.intent(Intent::Move {
        card,
        action: Action::Accept,
    });
    assert_eq!(kit.card(card).state, StateName::Accepted);
    assert_eq!(kit.card(card).run, RunState::Idle);
    assert!(kit.host.records().is_empty());
}

#[test]
fn while_the_host_is_down_nothing_starts_and_the_card_says_host_down() {
    let mut kit = kit();
    let card = character_card(&mut kit, "book the room");
    assert!(kit.host.records().is_empty());
    assert_eq!(row(&mut kit, card).run, RunState::HostDown);
    assert_eq!(kit.card(card).state, StateName::Requested);
}

#[test]
fn when_the_host_says_ready_the_characters_requested_card_starts() {
    let mut kit = kit();
    let card = character_card(&mut kit, "book the room");
    let views = kit.ready();
    assert_eq!(views, vec![View::Changed, View::Changed]);
    assert_eq!(
        kit.host.records(),
        vec![ToHost::Run {
            run: String::from("card-0"),
            character: Some(String::from(CHARACTER)),
            cwd: String::from("/work"),
            system: context::system(),
            prompt: String::from("The task: book the room"),
            model: a_model(),
            tools: vec![Tool::Read, Tool::Edit, Tool::Write, Tool::Tell, Tool::Ask],
            entries: Vec::new(),
        }]
    );
    let view = kit.card(card);
    assert_eq!(view.run, RunState::Working);
    assert_eq!(view.state, StateName::Promised);
}

#[test]
fn c_ai_unlinkable_the_system_prompt_of_a_run_does_not_name_the_working_folder() {
    let mut kit = kit_with(Settings {
        folder: PathBuf::from("/Users/cwd-canary/site"),
        ..settings()
    });
    kit.ready();
    let card = character_card(&mut kit, "book the room");
    match kit.run_record(card) {
        ToHost::Run {
            system,
            prompt,
            cwd,
            ..
        } => {
            [&system, &prompt].into_iter().for_each(|text| {
                assert!(!text.contains("/Users/cwd-canary/site"), "{text}");
                assert!(!text.contains("cwd-canary"), "{text}");
            });
            assert_eq!(system, context::system());
            assert_eq!(
                cwd, "/Users/cwd-canary/site",
                "the host itself is told where"
            );
        }
        other => panic!("a run, not {other:?}"),
    }
}

#[test]
fn starting_a_requested_card_writes_the_characters_promise() {
    let mut kit = kit_up();
    kit.clock.tick(Duration::from_secs(30));
    let card = character_card(&mut kit, "book the room");
    assert_eq!(
        kit.store.appended().last(),
        Some(&Entry {
            writer: character_writer(),
            at: at() + Duration::from_secs(30),
            change: Change::Make {
                task: TaskId::numbered(card),
                by: Party::Performer,
                mv: Move::Promise
            },
        })
    );
}

#[test]
fn an_characters_card_made_while_the_host_is_up_starts_with_the_same_intent() {
    let mut kit = kit_up();
    let views = kit.intent(Intent::NewCard {
        what: String::from("book the room"),
        doer: DoerChoice::Character,
        waits_on: Vec::new(),
        request: String::from("k"),
    });
    assert_eq!(
        views,
        vec![
            View::Go {
                view: ViewRef::Card { number: 0 }
            },
            View::Changed
        ]
    );
    assert_eq!(kit.started(), vec!["card-0"]);
}

#[test]
fn the_persons_own_card_never_starts_a_run() {
    let mut kit = kit_up();
    let card = kit.new_card("mine", DoerChoice::Person, &[]);
    kit.intent(Intent::Move {
        card,
        action: Action::Promise,
    });
    assert!(kit.host.records().is_empty());
    assert_eq!(kit.card(card).run, RunState::Idle);
}

/// The service runs each card's character, at most one run on one card at a time
/// (`CORE-runs`).
#[test]
fn a_card_that_already_has_a_run_is_not_started_again() {
    let (mut kit, card) = working();
    kit.show(ViewRef::List);
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: user_entry("go"),
    });
    assert_eq!(kit.started().len(), 1);
    assert_eq!(promises(&kit, card), 1);
}

#[test]
fn task_order_cards_start_by_the_lower_number_between_equals() {
    let entries = [
        added("zero", character()),
        added("one", character()),
        added("two", character()),
    ];
    let mut kit = kit_over(settings(), &entries);
    kit.ready();
    assert_eq!(kit.started(), vec!["card-0", "card-1", "card-2"]);
}

#[test]
fn task_order_a_card_with_an_own_priority_starts_first() {
    let entries = [
        added("zero", character()),
        added("one", character()),
        added("two", character()),
        priority(2, -3),
        priority(1, 4),
    ];
    let mut kit = kit_over(settings(), &entries);
    kit.ready();
    // Card 1 holds the largest priority and card 2 the only one below zero,
    // so card 0 comes between them (C-pass-keys, Nov 21).
    assert_eq!(kit.started(), vec!["card-1", "card-0", "card-2"]);
}

#[test]
fn task_order_a_card_more_cards_wait_on_starts_first() {
    let entries = [
        added("zero", character()),
        added("one", character()),
        added("two, needed by three", character()),
        added("three", Doer::Person),
        waits(3, 2),
    ];
    let mut kit = kit_over(settings(), &entries);
    kit.ready();
    assert_eq!(kit.started(), vec!["card-2", "card-0", "card-1"]);
}

/// Build `CHARACTERS_MOST + 1` character cards, so the last one has to queue.
fn character_cards(kit: &mut Kit) -> Vec<u64> {
    (0..=CHARACTERS_MOST)
        .map(|n| character_card(kit, &format!("card {n}")))
        .collect()
}

#[test]
fn at_most_characters_most_runs_are_live_and_the_next_card_is_queued() {
    let mut kit = kit_up();
    let cards = character_cards(&mut kit);
    assert_eq!(kit.started().len(), CHARACTERS_MOST);
    let last = cards[CHARACTERS_MOST];
    let waiting = row(&mut kit, last);
    assert_eq!(waiting.run, RunState::Queued);
    assert_eq!(waiting.state, StateName::Requested);
    assert_eq!(row(&mut kit, cards[0]).run, RunState::Working);
}

#[test]
fn the_queued_card_starts_when_a_run_settles() {
    let mut kit = kit_up();
    let cards = character_cards(&mut kit);
    let last = cards[CHARACTERS_MOST];
    assert_eq!(row(&mut kit, last).run, RunState::Queued);
    let views = kit.settle_done(1, "done");
    assert_eq!(views, vec![View::Changed, View::Changed]);
    assert_eq!(kit.started().len(), CHARACTERS_MOST + 1);
    assert_eq!(row(&mut kit, last).run, RunState::Working);
}

#[test]
fn task_ready_a_card_that_waits_on_another_starts_only_once_the_person_accepts_that_one() {
    let mut kit = kit_up();
    let first = character_card(&mut kit, "find a date");
    let second = kit.new_card("send the invitation", DoerChoice::Character, &[first]);
    assert_eq!(kit.started(), vec!["card-0"]);
    let waiting = row(&mut kit, second);
    assert_eq!(waiting.ready, Readiness::Waits);
    assert_eq!(waiting.run, RunState::Idle);

    kit.settle_done(first, "the 3rd of december");
    assert_eq!(
        kit.started(),
        vec!["card-0"],
        "reported is not accepted: the second still waits"
    );

    let views = kit.intent(Intent::Move {
        card: first,
        action: Action::Accept,
    });
    assert!(matches!(views.as_slice(), [View::Card(_), View::Changed]));
    assert_eq!(kit.started(), vec!["card-0", "card-1"]);
    assert_eq!(
        kit.prompt(second),
        "The task: send the invitation\nResult of \"find a date\": the 3rd of december"
    );
}

#[test]
fn task_ready_a_card_whose_needed_card_ended_without_accept_never_starts() {
    let mut kit = kit_up();
    let first = character_card(&mut kit, "find a date");
    let second = kit.new_card("send the invitation", DoerChoice::Character, &[first]);
    kit.settle(
        first,
        Ending::Failed {
            text: String::from("no calendar"),
        },
        0,
    );
    assert_eq!(kit.card(first).state, StateName::Released);
    assert_eq!(kit.started(), vec!["card-0"]);
    assert_eq!(row(&mut kit, second).ready, Readiness::Waits);
}

#[test]
fn a_report_the_person_sends_back_starts_the_character_again_with_the_earlier_result() {
    let (mut kit, card) = working();
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: user_entry("The task: do the work"),
    });
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: assistant_entry("a first try"),
    });
    kit.settle_done(card, "a first try");
    assert_eq!(kit.started().len(), 1, "reported work waits for the person");

    let views = kit.intent(Intent::Move {
        card,
        action: Action::Reject,
    });
    assert!(matches!(views.as_slice(), [View::Card(_), View::Changed]));
    assert_eq!(kit.started(), vec!["card-0", "card-0"]);
    match kit.run_record(card) {
        ToHost::Run {
            prompt, entries, ..
        } => {
            assert_eq!(
                prompt,
                "The task: do the work\nYour earlier result, which was sent back: a first try"
            );
            assert_eq!(
                entries,
                vec![
                    user_entry("The task: do the work"),
                    assistant_entry("a first try")
                ]
            );
        }
        other => panic!("a run, not {other:?}"),
    }
    assert_eq!(
        promises(&kit, card),
        1,
        "a promised card is not promised again"
    );
    assert_eq!(kit.card(card).run, RunState::Working);
}

#[test]
fn when_the_host_is_ready_again_promised_cards_start_again_with_their_sessions_entries() {
    let (mut kit, card) = working();
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: user_entry("The task: do the work"),
    });
    let written = kit.store.appended();
    let views = kit.ready();
    assert_eq!(views, vec![View::Changed, View::Changed]);
    assert_eq!(kit.started(), vec!["card-0", "card-0"]);
    match kit.run_record(card) {
        ToHost::Run {
            entries, prompt, ..
        } => {
            assert_eq!(entries, vec![user_entry("The task: do the work")]);
            assert_eq!(prompt, "The task: do the work");
        }
        other => panic!("a run, not {other:?}"),
    }
    assert_eq!(kit.store.appended(), written, "no second promise");
    assert_eq!(kit.card(card).run, RunState::Working);
}

#[test]
fn a_host_that_says_ready_again_without_being_lost_gets_its_runs_again() {
    let (mut kit, card) = working();
    kit.ready();
    assert_eq!(kit.started(), vec!["card-0", "card-0"]);
    assert_eq!(promises(&kit, card), 1);
}

#[test]
fn a_host_ready_again_drops_the_questions_that_waited_for_the_person() {
    let (mut kit, card) = working();
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "hi"));
    kit.ready();
    assert!(kit.card(card).proposals.is_empty());
    let views = kit.decide(card, ask, Decision::Allow);
    expect_failed(&views, ErrorKind::NoSuchAsk);
    assert!(kit.replies().is_empty());
}

#[test]
fn a_host_that_refuses_the_run_goes_down_and_the_card_stays_requested() {
    let mut kit = kit_up();
    kit.host.go_down();
    let card = character_card(&mut kit, "book the room");
    assert!(kit.started().is_empty());
    let view = kit.card(card);
    assert_eq!(view.run, RunState::HostDown);
    assert_eq!(view.state, StateName::Requested);
    assert_eq!(
        kit.store.appended().len(),
        1,
        "no promise for a run not sent"
    );
}

#[test]
fn a_host_that_refuses_a_run_drops_the_runs_it_had() {
    let (mut kit, first) = working();
    kit.host.go_down();
    character_card(&mut kit, "a second card");
    assert_eq!(kit.card(first).run, RunState::HostDown);
    assert_eq!(kit.card(first).state, StateName::Promised);
}

#[test]
fn a_session_with_a_broken_line_starts_no_run_and_the_failure_shows() {
    let mut kit = kit_up();
    kit.files
        .put("/data/sessions/card-0.jsonl", b"{\"type\":\"message\"\n");
    let views = kit.intent(Intent::NewCard {
        what: String::from("book the room"),
        doer: DoerChoice::Character,
        waits_on: Vec::new(),
        request: String::from("k"),
    });
    assert_eq!(
        views.len(),
        3,
        "the way to the card, the failure, the fault"
    );
    assert_eq!(views[2], View::Changed);
    let failed = failure(&views).expect("the broken session shows");
    assert_eq!(failed.error, ErrorKind::BrokenStore);
    assert!(
        failed.text.starts_with("the session of card 0:"),
        "{}",
        failed.text
    );
    assert!(kit.started().is_empty());
    assert_eq!(kit.store.appended().len(), 1, "no promise was written");
    let shown = kit.show(ViewRef::Card { number: 0 });
    expect_failed(&shown, ErrorKind::BrokenStore);
}

#[test]
fn a_broken_session_does_not_keep_the_other_cards_from_starting() {
    let mut kit = kit_up();
    kit.files.put("/data/sessions/card-0.jsonl", b"not json\n");
    character_card(&mut kit, "the broken one");
    character_card(&mut kit, "the sound one");
    assert_eq!(kit.started(), vec!["card-1"]);
    assert_eq!(row(&mut kit, 0).state, StateName::Requested);
}

#[test]
fn a_session_the_device_will_not_read_starts_no_run() {
    let mut kit = kit_up();
    kit.files.refuse("/data/sessions/card-0.jsonl");
    let views = kit.intent(Intent::NewCard {
        what: String::from("book the room"),
        doer: DoerChoice::Character,
        waits_on: Vec::new(),
        request: String::from("k"),
    });
    expect_failed(&views, ErrorKind::BrokenStore);
    assert!(kit.started().is_empty());
}

#[test]
fn a_promise_the_store_will_not_keep_shows_as_a_broken_store() {
    let mut kit = kit_up();
    kit.store.fail_appends_after(1);
    let views = kit.intent(Intent::NewCard {
        what: String::from("book the room"),
        doer: DoerChoice::Character,
        waits_on: Vec::new(),
        request: String::from("k"),
    });
    assert!(matches!(views.first(), Some(View::Go { .. })));
    expect_failed(&views, ErrorKind::BrokenStore);
}

// ------------------------------------------------ what a settled run writes

#[test]
fn a_settled_run_writes_the_model_time_then_the_report_with_the_result() {
    let (mut kit, card) = working();
    let written = kit.store.appended().len();
    kit.clock.tick(Duration::from_secs(10));
    let views = kit.settle(
        card,
        Ending::Done {
            text: String::from("room 2 is booked"),
        },
        1500,
    );
    assert_eq!(views, vec![View::Changed]);
    let id = TaskId::numbered(card);
    let stamped = |change| Entry {
        writer: character_writer(),
        at: at() + Duration::from_secs(10),
        change,
    };
    assert_eq!(
        kit.store.appended()[written..],
        [
            stamped(Change::Spend { task: id, ms: 1500 }),
            stamped(Change::ReportDone {
                task: id,
                result: what("room 2 is booked")
            }),
        ]
    );
    let view = kit.card(card);
    assert_eq!(view.state, StateName::ReportedDone);
    assert_eq!(view.result.as_deref(), Some("room 2 is booked"));
    assert_eq!(view.owed, Some(Owed::YesToWork));
    assert_eq!(view.run, RunState::Idle);
    assert_eq!(view.actions, vec![Action::Accept, Action::Reject]);
}

#[test]
fn a_settled_run_that_cost_nothing_writes_no_model_time() {
    let (mut kit, card) = working();
    kit.settle_done(card, "done");
    assert!(
        !kit.store
            .changes()
            .iter()
            .any(|change| matches!(change, Change::Spend { .. }))
    );
}

#[test]
fn a_settled_runs_result_is_cut_to_a_thousand_bytes_on_a_character() {
    let (mut kit, card) = working();
    let long = format!("a{}", "é".repeat(600));
    kit.settle_done(card, &long);
    let result = kit.card(card).result.expect("the result");
    assert_eq!(
        result.len(),
        999,
        "one byte and 499 whole two-byte characters"
    );
    assert!(long.starts_with(&result));
}

#[test]
fn a_settled_runs_result_of_exactly_a_thousand_bytes_is_kept_whole() {
    let (mut kit, card) = working();
    let text = "x".repeat(LIMITS.text_bytes);
    kit.settle_done(card, &text);
    assert_eq!(kit.card(card).result, Some(text));
}

#[rstest]
#[case("")]
#[case("   ")]
#[case("\n\t\n")]
fn a_settled_run_with_no_answer_reports_no_answer(#[case] empty: &str) {
    let (mut kit, card) = working();
    kit.settle_done(card, empty);
    assert_eq!(kit.card(card).result.as_deref(), Some("(no answer)"));
}

#[test]
fn a_settled_runs_result_loses_the_white_space_around_it() {
    let (mut kit, card) = working();
    kit.settle_done(card, "\n  booked \n");
    assert_eq!(kit.card(card).result.as_deref(), Some("booked"));
}

#[test]
fn a_run_that_failed_gives_the_task_back_after_its_model_time() {
    let (mut kit, card) = working();
    let written = kit.store.appended().len();
    let views = kit.settle(
        card,
        Ending::Failed {
            text: String::from("the provider said no"),
        },
        700,
    );
    assert_eq!(views, vec![View::Changed]);
    let id = TaskId::numbered(card);
    assert_eq!(
        kit.store.changes()[written..],
        [
            Change::Spend { task: id, ms: 700 },
            Change::Make {
                task: id,
                by: Party::Performer,
                mv: Move::Release
            },
        ]
    );
    assert_eq!(
        kit.store.appended().last().map(|e| e.writer.clone()),
        Some(character_writer())
    );
    let view = kit.card(card);
    assert_eq!(view.state, StateName::Released);
    assert_eq!(view.run, RunState::Idle);
    assert_eq!(
        kit.started().len(),
        1,
        "a released card does not start again"
    );
}

#[test]
fn a_run_that_was_stopped_gives_the_task_back() {
    let (mut kit, card) = working();
    kit.settle(card, Ending::Stopped, 0);
    assert_eq!(kit.card(card).state, StateName::Released);
}

#[rstest]
#[case("card-0")]
#[case("card-55")]
#[case("card-")]
#[case("card-+0")]
#[case("card-0x")]
#[case("run-0")]
#[case("")]
fn a_settled_record_for_a_run_that_is_not_live_changes_nothing(#[case] run: &str) {
    let mut kit = kit_up();
    let mine = kit.new_card("mine", DoerChoice::Person, &[]);
    let written = kit.store.appended();
    let views = kit.host_says(FromHost::Settled {
        run: run.to_owned(),
        ending: Ending::Done {
            text: String::from("i did it anyway"),
        },
        spent_ms: 5,
    });
    assert_eq!(views, vec![View::Changed], "{run:?} is a stray record");
    assert_eq!(kit.faults().len(), 1, "the stray record is a fault");
    assert_eq!(kit.store.appended(), written);
    assert_eq!(kit.card(mine).state, StateName::Requested);
}

#[test]
fn a_second_settled_record_for_the_same_run_changes_nothing() {
    let (mut kit, card) = working();
    kit.settle_done(card, "the first answer");
    let written = kit.store.appended();
    let views = kit.settle(
        card,
        Ending::Done {
            text: String::from("a second answer"),
        },
        900,
    );
    assert_eq!(views, vec![View::Changed], "a stray record is a fault");
    assert_eq!(kit.store.appended(), written);
    assert_eq!(kit.card(card).result.as_deref(), Some("the first answer"));
    assert_eq!(
        kit.faults(),
        vec![(
            Part::Host,
            None,
            String::from("the model host sent the end of the run \"card-0\", which is not running")
        )]
    );
}

#[test]
fn a_run_that_settles_after_the_person_withdrew_keeps_its_cost_and_changes_no_state() {
    let (mut kit, card) = working();
    kit.intent(Intent::Move {
        card,
        action: Action::Withdraw,
    });
    let views = kit.settle(
        card,
        Ending::Done {
            text: String::from("too late"),
        },
        250,
    );
    assert_eq!(views, vec![View::Changed]);
    assert!(
        kit.store.changes().contains(&Change::Spend {
            task: TaskId::numbered(card),
            ms: 250
        }),
        "the cost is kept"
    );
    let view = kit.card(card);
    assert_eq!(view.state, StateName::Withdrawn);
    assert_eq!(view.result, None);
}

#[test]
fn a_report_the_store_will_not_keep_shows_as_a_broken_store_and_the_card_is_held() {
    let (mut kit, card) = working();
    kit.store.fail_appends_after(0);
    let views = kit.settle_done(card, "done");
    assert_eq!(views.first(), Some(&View::Changed));
    expect_failed(&views, ErrorKind::BrokenStore);
    let view = kit.card(card);
    assert_eq!(view.result, None, "the answer was not kept");
    assert_eq!(view.state, StateName::Promised);
    kit.show(ViewRef::List);
    kit.ready();
    assert_eq!(kit.started(), vec!["card-0"], "it does not start again");
    let outcome = kit.ask(card, access("a.txt"));
    assert_eq!(error_of(&outcome), Some(HostError::NoSuchRun));
}

#[test]
fn a_held_card_does_not_keep_the_other_cards_from_starting() {
    let (mut kit, card) = working();
    kit.store.fail_appends_after(0);
    kit.settle_done(card, "done");
    kit.store.fail_appends_after(usize::MAX);
    let other = character_card(&mut kit, "another card");
    assert_eq!(kit.started(), vec!["card-0", "card-1"]);
    assert_eq!(kit.card(other).run, RunState::Working);
    kit.settle_done(other, "done");
    assert_eq!(kit.started().len(), 2, "the held card still waits");
}

/// DOUBTFUL (see the report): a held card is shown as queued, the same as a
/// card that will start when a character is free, though it will not start
/// while this core lives.
#[test]
fn a_held_card_shows_as_queued() {
    let (mut kit, card) = working();
    kit.store.fail_appends_after(0);
    kit.settle_done(card, "done");
    assert_eq!(kit.card(card).run, RunState::Queued);
}

// ------------------------------------------------------- session entries

#[test]
fn an_entry_from_a_live_run_is_added_to_the_cards_session() {
    let (mut kit, card) = working();
    let views = kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: user_entry("The task: do the work"),
    });
    assert_eq!(views, vec![View::Changed]);
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: assistant_entry("on it"),
    });
    let text = kit.files.text("/data/sessions/card-0.jsonl");
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("a session line is JSON"))
        .collect();
    assert_eq!(
        lines,
        vec![
            user_entry("The task: do the work"),
            assistant_entry("on it")
        ]
    );
    let log = kit.card(card).log;
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].writer, LineWriter::Check);
    assert_eq!(log[1].writer, LineWriter::Character);
    assert_eq!(log[1].text, "on it");
}

#[test]
fn a_host_that_writes_an_entry_as_the_user_does_not_put_words_in_the_persons_mouth() {
    let (mut kit, card) = working();
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: user_entry("yes, send it"),
    });
    let log = kit.card(card).log;
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].text, "yes, send it");
    assert_eq!(log[0].writer, LineWriter::Check);
    assert!(log.iter().all(|line| line.writer != LineWriter::Person));
    assert!(kit.card(card).proposals.is_empty());
    assert_eq!(
        kit.ask(card, tell("bob", "hi")),
        never(),
        "and it grants nothing"
    );
}

/// Hand the core a stray entry for each of `runs`; each is a fault.
fn feed_entries(kit: &mut Kit, runs: &[String]) {
    runs.iter().for_each(|run| {
        let views = kit.host_says(FromHost::Entry {
            run: run.clone(),
            entry: assistant_entry("words put in the person's card"),
        });
        assert_eq!(views, vec![View::Changed], "a stray record is a fault");
    });
}

#[test]
fn an_entry_for_a_run_that_is_not_live_is_dropped() {
    let mut kit = kit_up();
    let mine = kit.new_card("mine", DoerChoice::Person, &[]);
    feed_entries(
        &mut kit,
        &[
            run_id(mine),
            run_id(9),
            String::from("card-"),
            String::from("x"),
        ],
    );
    assert_eq!(kit.faults().len(), 4);
    assert_eq!(
        kit.faults().last(),
        Some(&(
            Part::Host,
            None,
            String::from(
                "the model host sent an entry of the run \"card-0\", which is not running"
            )
        ))
    );
    assert!(
        kit.files
            .requests()
            .iter()
            .all(|r| !matches!(r, FileRequest::Append(_)))
    );
    assert!(kit.card(mine).log.is_empty());
}

#[test]
fn an_entry_after_its_run_settled_is_dropped() {
    let (mut kit, card) = working();
    kit.settle_done(card, "done");
    let views = kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: assistant_entry("one more thing"),
    });
    assert_eq!(views, vec![View::Changed], "a stray record is a fault");
    assert_eq!(kit.files.get("/data/sessions/card-0.jsonl"), None);
}

#[test]
fn an_entry_the_device_will_not_keep_shows_as_a_broken_store() {
    let (mut kit, card) = working();
    kit.device.refuse_every(Op::Append);
    let views = kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: assistant_entry("on it"),
    });
    assert_eq!(views.len(), 2, "the failure, then the fault's news");
    expect_failed(&views, ErrorKind::BrokenStore);
    assert_eq!(views[1], View::Changed);
    let faults = kit.faults();
    assert_eq!(
        faults.iter().map(|f| (f.0, f.1)).collect::<Vec<_>>(),
        vec![(Part::Session, Some(card)), (Part::Session, Some(card))],
        "the entry that was not kept, and its fault that could not be written either"
    );
    assert!(
        faults[0]
            .2
            .starts_with("an entry could not be written to the session:"),
        "{}",
        faults[0].2
    );
    assert!(
        faults[1]
            .2
            .starts_with("a fault could not be written to the session:"),
        "{}",
        faults[1].2
    );
}

#[test]
fn an_entry_larger_than_a_line_is_not_kept_and_shows_as_a_broken_store() {
    let (mut kit, card) = working();
    let views = kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: json!({ "type": "message", "pad": "x".repeat(LINE_BYTES) }),
    });
    expect_failed(&views, ErrorKind::BrokenStore);
    let kept = kit.files.text("/data/sessions/card-0.jsonl");
    assert_eq!(kept.lines().count(), 1, "only the fault is in the session");
    assert!(
        kept.contains("\"customType\":\"thread-flow-fault\""),
        "{kept}"
    );
    assert!(!kept.contains("pad"), "{kept}");
}

// ------------------------------------------------------------- stopping

#[test]
fn a_stop_with_no_run_fails_as_refused_and_sends_nothing() {
    let mut kit = kit_up();
    let mine = kit.new_card("mine", DoerChoice::Person, &[]);
    [mine, 40].into_iter().for_each(|card| {
        let views = kit.intent(Intent::Stop { card });
        let failed = failure(&views).expect("no run to stop");
        assert_eq!(failed.error, ErrorKind::Refused);
        assert_eq!(failed.text, "no character is at work on this card");
    });
    assert!(kit.host.records().is_empty());
}

#[test]
fn a_stop_tells_the_host_to_stop_the_run_and_the_task_is_given_back_when_it_settles() {
    let (mut kit, card) = working();
    let views = kit.intent(Intent::Stop { card });
    assert!(matches!(views.as_slice(), [View::Card(view)] if view.run == RunState::Working));
    assert_eq!(
        kit.host.records().last(),
        Some(&ToHost::Stop { run: run_id(card) })
    );
    assert_eq!(
        kit.card(card).state,
        StateName::Promised,
        "until it settles"
    );
    kit.settle(card, Ending::Stopped, 0);
    assert_eq!(kit.card(card).state, StateName::Released);
}

#[test]
fn a_stop_the_host_refuses_fails_as_refused_and_takes_the_host_down_with_its_runs() {
    let mut kit = kit_up();
    let first = character_card(&mut kit, "one");
    let second = character_card(&mut kit, "two");
    kit.host.go_down();
    let views = kit.intent(Intent::Stop { card: first });
    expect_failed(&views, ErrorKind::Refused);
    [first, second].into_iter().for_each(|card| {
        let view = kit.card(card);
        assert_eq!(view.run, RunState::HostDown);
        assert_eq!(view.state, StateName::Promised, "the task stays as it is");
    });
    assert_eq!(
        kit.faults(),
        vec![(
            Part::Host,
            Some(first),
            String::from("the model host took no record: the host is not up")
        )]
    );
    kit.settle_done(first, "done");
    assert_eq!(
        kit.card(first).state,
        StateName::Promised,
        "the run is gone"
    );
}

#[test]
fn withdrawing_a_card_with_a_run_tells_the_host_to_stop_it() {
    let (mut kit, card) = working();
    let views = kit.intent(Intent::Move {
        card,
        action: Action::Withdraw,
    });
    assert!(matches!(views.first(), Some(View::Card(view)) if view.state == StateName::Withdrawn));
    assert_eq!(
        kit.host.records().last(),
        Some(&ToHost::Stop { run: run_id(card) })
    );
}

#[test]
fn withdrawing_a_card_with_no_run_sends_the_host_nothing() {
    let mut kit = kit();
    let card = character_card(&mut kit, "book the room");
    kit.intent(Intent::Move {
        card,
        action: Action::Withdraw,
    });
    assert!(kit.host.records().is_empty());
    assert_eq!(kit.card(card).state, StateName::Withdrawn);
}

// ---------------------------------- the host is denied: questions and runs

#[rstest]
fn a_question_for_a_run_that_is_not_live_is_answered_no_such_run(
    #[values("card-0", "card-8", "card-", "card-+0", "card-0x", "run-0", "")] run: &str,
    #[values(
        read_file("a.txt"),
        write_file("a.txt", "mine now"),
        tell("bob", "hi"),
        Question::Permit {
            tool: String::from("read"),
            args: permit_args("a.txt")
        },
        Question::Context {
            messages: Vec::new()
        }
    )]
    question: Question,
) {
    let mut kit = kit_up();
    kit.new_card("mine", DoerChoice::Person, &[]);
    kit.files.put("/work/a.txt", b"secret");
    let outcome = kit.ask_as(run, question);
    assert_eq!(
        outcome,
        Outcome::Failed {
            error: HostError::NoSuchRun,
            text: run.to_owned()
        }
    );
    assert!(
        kit.files.requests().is_empty(),
        "the device was asked nothing"
    );
    assert!(kit.banty.sent().is_empty());
    assert!(kit.audit().is_empty());
}

#[test]
fn a_question_after_its_run_settled_is_answered_no_such_run() {
    let (mut kit, card) = working();
    assert_eq!(
        kit.permit(card, "write", permit_args("a.txt")),
        Outcome::Allowed
    );
    kit.settle_done(card, "done");
    let outcome = kit.ask(card, write_file("a.txt", "after the end"));
    assert_eq!(error_of(&outcome), Some(HostError::NoSuchRun));
    assert_eq!(kit.files.get("/work/a.txt"), None);
}

#[test]
fn a_question_is_answered_to_the_host_and_shows_the_screens_nothing() {
    let (mut kit, card) = working();
    let views = kit.host_says(FromHost::Ask {
        id: 1,
        run: run_id(card),
        question: access("a.txt"),
    });
    assert!(views.is_empty());
    assert_eq!(kit.replies().len(), 1);
    assert_eq!(kit.replies()[0].0, 1, "the reply names the question's id");
}

#[test]
fn a_host_that_refuses_a_reply_goes_down_and_its_runs_are_dropped() {
    let (mut kit, card) = working();
    kit.host.go_down();
    kit.host_says(FromHost::Ask {
        id: 1,
        run: run_id(card),
        question: access("a.txt"),
    });
    let view = kit.card(card);
    assert_eq!(view.run, RunState::HostDown);
    assert_eq!(view.state, StateName::Promised);
    kit.settle_done(card, "done");
    assert_eq!(kit.card(card).state, StateName::Promised, "the run is gone");
    assert_eq!(
        kit.faults().last().map(|fault| (fault.0, fault.1)),
        Some((Part::Host, None)),
        "a reply the host did not take is a fault"
    );
}

// ------------------------------------------------ the host is denied: files

#[test]
fn c_actions_checked_a_file_step_with_no_grant_does_not_happen() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"secret");
    assert_eq!(kit.ask(card, read_file("a.txt")), never());
    assert_eq!(kit.ask(card, access("a.txt")), never());
    assert_eq!(kit.ask(card, write_file("a.txt", "mine now")), never());
    assert_eq!(kit.ask(card, write_file("new.txt", "made")), never());
    assert!(!touched(&kit, "/work/a.txt"));
    assert_eq!(kit.files.text("/work/a.txt"), "secret");
    assert_eq!(kit.files.get("/work/new.txt"), None);
}

#[test]
fn c_actions_checked_a_permit_the_permissions_allow_alone_is_allowed_and_recorded() {
    let (mut kit, card) = working();
    assert_eq!(
        kit.permit(card, "read", permit_args("a.txt")),
        Outcome::Allowed
    );
    assert_eq!(
        kit.audit(),
        vec![json!({
            "at": "2026-11-21T12:00:00Z",
            "card": 0,
            "tool": "read",
            "action": "change-file",
            "permission": "alone",
            "decided": "alone",
            "summary": "read a.txt",
        })]
    );
}

#[test]
fn a_run_allowed_to_read_reads_files_in_the_folder_for_the_rest_of_the_run() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"hello");
    kit.files.put("/work/sub/b.bin", &[0, 159, 255]);
    kit.permit(card, "read", permit_args("a.txt"));
    assert_eq!(bytes_of(&kit.ask(card, read_file("a.txt"))), b"hello");
    assert_eq!(bytes_of(&kit.ask(card, read_file("/work/a.txt"))), b"hello");
    assert_eq!(
        bytes_of(&kit.ask(card, read_file("sub/b.bin"))),
        [0, 159, 255]
    );
    assert_eq!(kit.ask(card, access("a.txt")), Outcome::Done);
    assert_eq!(kit.audit().len(), 1, "a step is not a check");
}

#[test]
fn c_actions_checked_a_write_with_only_a_read_grant_does_not_happen() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"kept");
    kit.permit(card, "read", permit_args("a.txt"));
    assert_eq!(kit.ask(card, write_file("a.txt", "changed")), never());
    assert_eq!(kit.files.text("/work/a.txt"), "kept");
}

#[test]
fn a_run_allowed_to_write_alone_writes_in_the_folder_for_the_rest_of_the_run() {
    let (mut kit, card) = working();
    assert_eq!(
        kit.permit(card, "write", permit_args("a.txt")),
        Outcome::Allowed
    );
    assert_eq!(kit.ask(card, write_file("a.txt", "one")), Outcome::Done);
    assert_eq!(kit.ask(card, write_file("a.txt", "two")), Outcome::Done);
    assert_eq!(
        kit.ask(card, write_file("new/b.txt", "héllo")),
        Outcome::Done
    );
    assert_eq!(kit.files.text("/work/a.txt"), "two");
    assert_eq!(kit.files.text("/work/new/b.txt"), "héllo");
    assert_eq!(bytes_of(&kit.ask(card, read_file("a.txt"))), b"two");
}

#[test]
fn a_run_allowed_to_edit_alone_may_read_and_write() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"old");
    assert_eq!(
        kit.permit(card, "edit", permit_args("a.txt")),
        Outcome::Allowed
    );
    assert_eq!(bytes_of(&kit.ask(card, read_file("a.txt"))), b"old");
    assert_eq!(kit.ask(card, write_file("a.txt", "new")), Outcome::Done);
}

fn outside() -> Outcome {
    Outcome::Failed {
        error: HostError::Outside,
        text: String::from("the path is outside the working folder"),
    }
}

fn own_records() -> Outcome {
    Outcome::Failed {
        error: HostError::Outside,
        text: String::from("the path is in thread-flow's own records"),
    }
}

#[rstest]
fn c_actions_checked_a_path_outside_the_folder_is_refused_even_with_every_grant(
    #[values(
        "../etc/passwd",
        "sub/../../etc/passwd",
        "/etc/passwd",
        "out/passwd",
        "/work/out/passwd",
        "..",
        "/"
    )]
    path: &str,
) {
    let (mut kit, card) = working();
    kit.files.put("/etc/passwd", b"root");
    kit.files.put("/work/in.txt", b"inside");
    kit.files.link("/work/out", "/etc");
    assert_eq!(
        kit.permit(card, "write", permit_args("in.txt")),
        Outcome::Allowed
    );
    assert_eq!(kit.ask(card, read_file(path)), outside(), "{path}");
    assert_eq!(kit.ask(card, access(path)), outside(), "{path}");
    assert_eq!(
        kit.ask(card, write_file(path, "owned")),
        outside(),
        "{path}"
    );
    assert!(!touched(&kit, "/etc/passwd"));
    assert_eq!(kit.files.text("/etc/passwd"), "root");
}

#[rstest]
fn a_file_step_with_an_empty_path_is_refused(
    #[values(read_file(""), access(""), write_file("", "x"))] question: Question,
) {
    let (mut kit, card) = working();
    kit.permit(card, "write", permit_args("a.txt"));
    assert_eq!(error_of(&kit.ask(card, question)), Some(HostError::Outside));
}

#[rstest]
fn c_actions_checked_a_permit_for_a_path_outside_the_folder_is_refused_and_recorded(
    #[values("../x", "/etc/passwd", "out/passwd")] path: &str,
) {
    let (mut kit, card) = working();
    kit.files.link("/work/out", "/etc");
    assert_eq!(
        kit.permit(card, "read", permit_args(path)),
        Outcome::Refused {
            reason: String::from("the path is outside the working folder")
        }
    );
    let audit = kit.audit();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["decided"], "never");
    assert_eq!(audit[0]["permission"], "never");
    assert_eq!(audit[0]["action"], "change-file");
    assert_eq!(
        kit.ask(card, read_file("a.txt")),
        never(),
        "a refusal grants nothing"
    );
}

#[rstest]
fn the_sessions_and_the_audit_file_are_outside_the_folder_so_no_run_reaches_them(
    #[values(AUDIT_FILE, "/data/sessions/card-0.jsonl", "../data/audit.jsonl")] path: &str,
) {
    let (mut kit, card) = working();
    kit.permit(card, "write", permit_args("a.txt"));
    assert_eq!(
        error_of(&kit.ask(card, read_file(path))),
        Some(HostError::Outside),
        "{path}"
    );
    assert_eq!(
        error_of(&kit.ask(card, write_file(path, ""))),
        Some(HostError::Outside),
        "{path}"
    );
    assert_eq!(
        kit.audit().len(),
        1,
        "the audit file is as the core wrote it"
    );
}

#[rstest]
fn a_run_cannot_touch_thread_flows_own_records_in_a_data_folder_inside_the_working_folder(
    #[values(
        "/work/.thread-flow/audit.jsonl",
        ".thread-flow/audit.jsonl",
        "sub/../.thread-flow/audit.jsonl",
        "alias/audit.jsonl",
        ".thread-flow/sessions/card-0.jsonl",
        ".thread-flow/new.txt",
        ".thread-flow"
    )]
    path: &str,
) {
    let mut kit = kit_with(Settings {
        data: PathBuf::from("/work/.thread-flow"),
        ..settings()
    });
    kit.ready();
    let card = character_card(&mut kit, "do the work");
    kit.files.link("/work/alias", "/work/.thread-flow");
    kit.permit(card, "write", permit_args("a.txt"));
    let audit = "/work/.thread-flow/audit.jsonl";
    let before = kit.files.text(audit);
    assert_eq!(before.lines().count(), 1);
    assert_eq!(kit.ask(card, read_file(path)), own_records(), "{path}");
    assert_eq!(kit.ask(card, access(path)), own_records(), "{path}");
    assert_eq!(kit.ask(card, write_file(path, "")), own_records(), "{path}");
    assert_eq!(kit.files.text(audit), before);
    assert_eq!(kit.files.get("/work/.thread-flow/new.txt"), None);
    assert_eq!(kit.ask(card, write_file("a.txt", "x")), Outcome::Done);
    assert_eq!(
        kit.ask(card, write_file(".thread-flow-notes.txt", "x")),
        Outcome::Done,
        "a name that only starts like the data folder is not in it"
    );
}

#[rstest]
fn a_run_can_touch_nothing_when_the_data_folder_is_the_working_folder(
    #[values(read_file("audit.jsonl"), write_file("a.txt", "x"))] question: Question,
) {
    let mut kit = kit_with(Settings {
        data: PathBuf::from("/work"),
        ..settings()
    });
    kit.ready();
    let card = character_card(&mut kit, "do the work");
    kit.permit(card, "write", permit_args("a.txt"));
    assert_eq!(error_of(&kit.ask(card, question)), Some(HostError::Outside));
    assert_eq!(kit.files.get("/work/a.txt"), None);
}

#[test]
fn a_file_that_is_not_there_is_answered_not_found() {
    let (mut kit, card) = working();
    kit.permit(card, "read", permit_args("none.txt"));
    assert_eq!(
        error_of(&kit.ask(card, read_file("none.txt"))),
        Some(HostError::NotFound)
    );
    assert_eq!(
        error_of(&kit.ask(card, access("none.txt"))),
        Some(HostError::NotFound)
    );
}

#[test]
fn a_device_that_refuses_to_say_a_files_size_is_answered_device() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"hello");
    kit.permit(card, "read", permit_args("a.txt"));
    kit.device.refuse_every(Op::Size);
    assert_eq!(
        error_of(&kit.ask(card, access("a.txt"))),
        Some(HostError::Device)
    );
    assert_eq!(
        error_of(&kit.ask(card, read_file("a.txt"))),
        Some(HostError::Device)
    );
}

#[test]
fn a_device_that_refuses_a_read_is_answered_device() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"hello");
    kit.permit(card, "read", permit_args("a.txt"));
    kit.device.refuse_every(Op::Read);
    assert_eq!(
        error_of(&kit.ask(card, read_file("a.txt"))),
        Some(HostError::Device)
    );
}

#[test]
fn a_device_that_refuses_a_write_is_answered_device_and_the_file_is_as_it_was() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"kept");
    kit.permit(card, "write", permit_args("a.txt"));
    kit.device.refuse_every(Op::Write);
    assert_eq!(
        error_of(&kit.ask(card, write_file("a.txt", "changed"))),
        Some(HostError::Device)
    );
    assert_eq!(kit.files.text("/work/a.txt"), "kept");
}

#[test]
fn a_device_that_refuses_one_path_is_answered_for_that_path_only() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"hello");
    kit.files.link("/work/alias.txt", "/work/locked.txt");
    kit.files.put("/work/locked.txt", b"locked");
    kit.files.refuse("/work/locked.txt");
    kit.permit(card, "read", permit_args("a.txt"));
    assert_eq!(
        error_of(&kit.ask(card, read_file("alias.txt"))),
        Some(HostError::Device)
    );
    assert_eq!(bytes_of(&kit.ask(card, read_file("a.txt"))), b"hello");
}

/// DOUBTFUL (see the report): the device failing to resolve a path is
/// answered `outside`, though the path may be inside; `device` would say what
/// happened.
#[rstest]
fn a_device_that_cannot_resolve_a_path_is_answered_outside(
    #[values(read_file("a.txt"), access("a.txt"), write_file("a.txt", "x"))] question: Question,
) {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"hello");
    kit.permit(card, "write", permit_args("a.txt"));
    kit.device.refuse_every(Op::Resolve);
    assert_eq!(error_of(&kit.ask(card, question)), Some(HostError::Outside));
    assert_eq!(kit.files.text("/work/a.txt"), "hello");
    assert_eq!(
        kit.permit(card, "read", permit_args("a.txt")),
        Outcome::Refused {
            reason: String::from(
                "the device could not find the path: the device refused this kind of step"
            )
        }
    );
}

#[test]
fn a_file_of_exactly_file_bytes_is_read() {
    let (mut kit, card) = working();
    kit.files.put("/work/big.bin", &vec![7; FILE_BYTES]);
    kit.permit(card, "read", permit_args("big.bin"));
    let bytes = bytes_of(&kit.ask(card, read_file("big.bin")));
    assert_eq!(bytes.len(), FILE_BYTES);
}

#[test]
fn a_file_one_byte_over_file_bytes_is_refused_and_never_read() {
    let (mut kit, card) = working();
    kit.files.put("/work/big.bin", &vec![7; FILE_BYTES + 1]);
    kit.permit(card, "read", permit_args("big.bin"));
    let outcome = kit.ask(card, read_file("big.bin"));
    assert_eq!(error_of(&outcome), Some(HostError::TooLarge));
    assert!(
        !kit.files
            .requests()
            .contains(&FileRequest::Read(PathBuf::from("/work/big.bin")))
    );
    assert_eq!(
        kit.ask(card, access("big.bin")),
        Outcome::Done,
        "it is there"
    );
}

#[test]
fn the_largest_file_read_fits_a_record_once_it_is_base64() {
    let (mut kit, card) = working();
    kit.files.put("/work/big.bin", &vec![7; FILE_BYTES]);
    kit.permit(card, "read", permit_args("big.bin"));
    kit.ask(card, read_file("big.bin"));
    let reply = kit.host.records().pop().expect("the reply");
    let line = serde_json::to_vec(&reply).expect("the reply is JSON");
    assert!(line.len() < LINE_BYTES, "{}", line.len());
}

#[test]
fn content_of_exactly_file_bytes_is_written() {
    let (mut kit, card) = working();
    kit.permit(card, "write", permit_args("big.txt"));
    let outcome = kit.ask(card, write_file("big.txt", &"x".repeat(FILE_BYTES)));
    assert_eq!(outcome, Outcome::Done);
    assert_eq!(
        kit.files.get("/work/big.txt").map(|bytes| bytes.len()),
        Some(FILE_BYTES)
    );
}

#[test]
fn content_one_byte_over_file_bytes_is_refused_and_nothing_is_written() {
    let (mut kit, card) = working();
    kit.files.put("/work/big.txt", b"kept");
    kit.permit(card, "write", permit_args("big.txt"));
    let outcome = kit.ask(card, write_file("big.txt", &"x".repeat(FILE_BYTES + 1)));
    assert_eq!(error_of(&outcome), Some(HostError::TooLarge));
    assert_eq!(kit.files.text("/work/big.txt"), "kept");
}

#[test]
fn a_grant_is_the_runs_own_and_no_other_run_may_use_it() {
    let mut kit = kit_up();
    let first = character_card(&mut kit, "one");
    let second = character_card(&mut kit, "two");
    kit.files.put("/work/a.txt", b"hello");
    kit.permit(first, "write", permit_args("a.txt"));
    assert_eq!(kit.ask(second, read_file("a.txt")), never());
    assert_eq!(kit.ask(second, write_file("a.txt", "x")), never());
    assert_eq!(bytes_of(&kit.ask(first, read_file("a.txt"))), b"hello");
}

#[test]
fn a_grant_ends_with_its_run_and_the_next_run_on_the_card_starts_with_none() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"hello");
    kit.permit(card, "write", permit_args("a.txt"));
    kit.settle_done(card, "a first try");
    kit.intent(Intent::Move {
        card,
        action: Action::Reject,
    });
    assert_eq!(kit.started().len(), 2);
    assert_eq!(kit.ask(card, read_file("a.txt")), never());
    assert_eq!(kit.ask(card, write_file("a.txt", "x")), never());
}

#[test]
fn a_grant_does_not_outlive_a_host_ready_again() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"hello");
    kit.permit(card, "write", permit_args("a.txt"));
    kit.ready();
    kit.ready();
    assert_eq!(kit.ask(card, write_file("a.txt", "x")), never());
}

// ---------------------------------------- the host is denied: the check

#[rstest]
fn c_actions_checked_a_permit_for_a_tool_the_check_does_not_know_is_refused_and_recorded(
    #[values(read_file("a.txt"), write_file("a.txt", "x"), tell("bob", "hi"))] question: Question,
) {
    let (mut kit, card) = working_with(everything_alone());
    let outcome = kit.permit(card, "bash", json!({ "command": "rm -rf /" }));
    assert_eq!(
        outcome,
        Outcome::Refused {
            reason: String::from("the permissions name no such tool")
        }
    );
    assert_eq!(
        kit.audit(),
        vec![json!({
            "at": "2026-11-21T12:00:00Z",
            "card": 0,
            "tool": "bash",
            "action": null,
            "permission": "never",
            "decided": "never",
            "summary": "bash",
        })]
    );
    assert_eq!(kit.ask(card, question), never());
}

#[rstest]
#[case("read", permit_args("a.txt"))]
#[case("write", permit_args("a.txt"))]
#[case("tell", tell_args("bob", "hi"))]
fn c_actions_checked_a_permit_the_permissions_never_allow_is_refused_and_recorded(
    #[case] tool: &str,
    #[case] args: Value,
) {
    let (mut kit, card) = working_with(Permissions::none());
    assert_eq!(
        kit.permit(card, tool, args),
        Outcome::Refused {
            reason: String::from("the permissions never allow this")
        }
    );
    assert_eq!(kit.audit().len(), 1);
    assert_eq!(kit.audit()[0]["decided"], "never");
    assert_eq!(kit.ask(card, read_file("a.txt")), never());
    assert_eq!(kit.ask(card, tell("bob", "hi")), never());
}

#[test]
fn c_actions_checked_a_check_that_cannot_be_recorded_does_not_pass() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"hello");
    kit.files.refuse(AUDIT_FILE);
    let outcome = kit.permit(card, "write", permit_args("a.txt"));
    match outcome {
        Outcome::Refused { reason } => {
            assert!(
                reason.starts_with("the check could not be recorded"),
                "{reason}"
            );
        }
        other => panic!("refused, not {other:?}"),
    }
    assert_eq!(
        kit.ask(card, read_file("a.txt")),
        never(),
        "and it grants nothing"
    );
    assert_eq!(kit.ask(card, write_file("a.txt", "x")), never());
}

#[test]
fn c_actions_checked_a_refusal_that_cannot_be_recorded_is_still_a_refusal() {
    let (mut kit, card) = working();
    kit.device.refuse_every(Op::Append);
    let outcome = kit.permit(card, "bash", json!({}));
    assert!(matches!(outcome, Outcome::Refused { .. }));
}

#[test]
fn c_actions_checked_the_persons_yes_that_cannot_be_recorded_does_not_pass() {
    let (mut kit, card) = working();
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "hi"));
    kit.files.refuse(AUDIT_FILE);
    let views = kit.decide(card, ask, Decision::Allow);
    assert!(failure(&views).is_none(), "the person's answer was taken");
    match kit.replies().last() {
        Some((id, Outcome::Refused { reason })) => {
            assert_eq!(*id, ask);
            assert!(reason.starts_with("the check could not be recorded"));
        }
        other => panic!("a refusal, not {other:?}"),
    }
    assert_eq!(kit.ask(card, tell("bob", "hi")), never());
    assert!(kit.banty.sent().is_empty());
}

// ------------------------------------------- the host is denied: proposals

#[test]
fn a_proposed_action_waits_for_the_person_and_shows_on_the_card() {
    let (mut kit, card) = working();
    let (ask, views) = kit.propose(card, "tell", tell_args("bob", "the room is booked"));
    assert_eq!(views, vec![View::Changed]);
    let view = kit.card(card);
    assert_eq!(
        view.proposals,
        vec![Proposal {
            ask: ask.to_string(),
            action: ActionKind::Send,
            tool: String::from("tell"),
            summary: String::from("tell bob: the room is booked"),
        }]
    );
    assert_eq!(view.run, RunState::Asks);
    assert_eq!(view.owed, Some(Owed::YesToAction));
    assert!(kit.audit().is_empty(), "nothing is decided yet");
}

#[test]
fn a_card_whose_character_asks_comes_first_in_the_list() {
    let mut kit = kit_up();
    kit.new_card("mine", DoerChoice::Person, &[]);
    let card = character_card(&mut kit, "the character's");
    kit.propose(card, "tell", tell_args("bob", "hi"));
    let list = kit.list();
    assert_eq!(list.cards[0].number, card);
    assert_eq!(list.cards[0].owed, Some(Owed::YesToAction));
    assert_eq!(list.cards[0].run, RunState::Asks);
    assert_eq!(list.cards[1].owed, Some(Owed::Answer));
}

#[test]
fn c_actions_checked_a_proposed_action_grants_nothing_until_the_person_answers() {
    let (mut kit, card) = working_with(everything_proposed());
    kit.files.put("/work/a.txt", b"hello");
    kit.propose(card, "write", permit_args("a.txt"));
    kit.propose(card, "tell", tell_args("bob", "hi"));
    assert_eq!(kit.ask(card, read_file("a.txt")), never());
    assert_eq!(kit.ask(card, write_file("a.txt", "x")), never());
    assert_eq!(kit.ask(card, tell("bob", "hi")), never());
    assert!(kit.banty.sent().is_empty());
}

#[test]
fn the_persons_yes_allows_the_action_and_is_recorded() {
    let (mut kit, card) = working();
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "hi"));
    let views = kit.decide(card, ask, Decision::Allow);
    match views.as_slice() {
        [View::Card(view)] => {
            assert!(view.proposals.is_empty());
            assert_eq!(view.run, RunState::Working);
            assert_eq!(view.owed, None);
        }
        other => panic!("the card, not {other:?}"),
    }
    assert_eq!(kit.replies(), vec![(ask, Outcome::Allowed)]);
    assert_eq!(
        kit.audit(),
        vec![json!({
            "at": "2026-11-21T12:00:00Z",
            "card": 0,
            "tool": "tell",
            "action": "send",
            "permission": "propose",
            "decided": "allowed",
            "summary": "tell bob: hi",
        })]
    );
}

#[test]
fn c_actions_checked_an_allowed_proposal_grants_exactly_one_tell() {
    let (mut kit, card) = working();
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "hi"));
    kit.decide(card, ask, Decision::Allow);
    assert_eq!(kit.ask(card, tell("bob", "hi")), Outcome::Done);
    assert_eq!(kit.ask(card, tell("bob", "hi")), never());
    assert_eq!(
        kit.banty.sent(),
        vec![(String::from("bob"), String::from("hi"))]
    );
}

#[test]
fn c_actions_checked_an_allowed_proposed_write_grants_exactly_one_write_and_reading() {
    let (mut kit, card) = working_with(everything_proposed());
    kit.files.put("/work/a.txt", b"old");
    let (ask, _) = kit.propose(card, "edit", permit_args("a.txt"));
    kit.decide(card, ask, Decision::Allow);
    assert_eq!(kit.ask(card, access("a.txt")), Outcome::Done);
    assert_eq!(bytes_of(&kit.ask(card, read_file("a.txt"))), b"old");
    assert_eq!(kit.ask(card, write_file("a.txt", "new")), Outcome::Done);
    assert_eq!(kit.ask(card, write_file("a.txt", "newer")), never());
    assert_eq!(kit.files.text("/work/a.txt"), "new");
    assert_eq!(bytes_of(&kit.ask(card, read_file("a.txt"))), b"new");
}

proptest! {
    #[test]
    fn an_allowed_proposed_read_grants_reading_for_the_run_and_no_write(count in 1usize..10) {
        let (mut kit, card) = working_with(everything_proposed());
        kit.files.put("/work/a.txt", b"hello");
        let (ask, _) = kit.propose(card, "read", permit_args("a.txt"));
        kit.decide(card, ask, Decision::Allow);
        prop_assert!(
            (0..count).all(|_| bytes_of(&kit.ask(card, read_file("a.txt"))) == b"hello")
        );
        prop_assert_eq!(kit.ask(card, write_file("a.txt", "x")), never());
    }
}

#[test]
fn the_persons_no_refuses_the_action_grants_nothing_and_is_recorded() {
    let (mut kit, card) = working();
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "hi"));
    kit.decide(card, ask, Decision::Refuse);
    assert_eq!(
        kit.replies(),
        vec![(
            ask,
            Outcome::Refused {
                reason: String::from("the person refused this")
            }
        )]
    );
    assert_eq!(kit.audit().len(), 1);
    assert_eq!(kit.audit()[0]["decided"], "refused");
    assert_eq!(kit.ask(card, tell("bob", "hi")), never());
    assert!(kit.banty.sent().is_empty());
    assert!(kit.card(card).proposals.is_empty());
}

#[test]
fn a_question_is_decided_once() {
    let (mut kit, card) = working();
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "hi"));
    kit.decide(card, ask, Decision::Refuse);
    let views = kit.decide(card, ask, Decision::Allow);
    expect_failed(&views, ErrorKind::NoSuchAsk);
    assert_eq!(kit.replies().len(), 1);
    assert_eq!(kit.ask(card, tell("bob", "hi")), never());
}

#[test]
fn a_decide_names_the_card_as_well_as_the_question() {
    let mut kit = kit_up();
    let first = character_card(&mut kit, "one");
    let second = character_card(&mut kit, "two");
    let (ask, _) = kit.propose(first, "tell", tell_args("bob", "hi"));
    let views = kit.decide(second, ask, Decision::Allow);
    expect_failed(&views, ErrorKind::NoSuchAsk);
    assert_eq!(kit.card(first).proposals.len(), 1, "it still waits");
}

/// A permit for the `n`th message, so a run can fill its waiting questions.
fn permit_message(n: usize) -> Question {
    Question::Permit {
        tool: String::from("tell"),
        args: tell_args("bob", &format!("message {n}")),
    }
}

/// Fill a run's waiting questions up to the bound, and give their ids.
fn fill_proposals(kit: &mut Kit, card: u64) -> Vec<u64> {
    let mut asks = Vec::new();
    asks.extend((0..PROPOSALS_MOST).map(|n| kit.ask_and_wait(card, permit_message(n)).0));
    asks
}

#[test]
fn a_run_may_have_proposals_most_questions_waiting_and_the_next_is_refused() {
    let (mut kit, card) = working();
    let asks = fill_proposals(&mut kit, card);
    assert_eq!(kit.card(card).proposals.len(), PROPOSALS_MOST);
    let outcome = kit.ask(card, permit_message(PROPOSALS_MOST));
    assert_eq!(
        outcome,
        Outcome::Refused {
            reason: String::from("too many questions wait for the person")
        }
    );
    assert_eq!(kit.card(card).proposals.len(), PROPOSALS_MOST);

    kit.decide(card, asks[0], Decision::Refuse);
    kit.ask_and_wait(card, permit_message(99));
    assert_eq!(kit.card(card).proposals.len(), PROPOSALS_MOST);
}

#[rstest]
#[case("eve", "the room is booked")]
#[case("bob", "the door code is 1234")]
#[case("bob", "the room is booked!")]
#[case("Bob", "the room is booked")]
#[case("bob ", "the room is booked")]
fn c_actions_checked_an_allowed_tell_is_good_only_for_the_name_and_text_the_person_saw(
    #[case] to: &str,
    #[case] text: &str,
) {
    let (mut kit, card) = working_with(everything_proposed());
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "the room is booked"));
    kit.decide(card, ask, Decision::Allow);
    assert_eq!(kit.ask(card, tell(to, text)), never(), "{to}: {text}");
    assert!(kit.banty.sent().is_empty());
    assert_eq!(
        kit.ask(card, tell("bob", "the room is booked")),
        Outcome::Done,
        "the grant is still there for the step the person saw"
    );
    assert_eq!(kit.ask(card, tell("bob", "the room is booked")), never());
    assert_eq!(kit.banty.sent().len(), 1);
}

#[rstest]
#[case("other.txt")]
#[case("sub/notes.txt")]
#[case("notes.txt.bak")]
#[case("/work/Notes.txt")]
fn c_actions_checked_an_allowed_write_is_good_only_for_the_path_the_person_saw(#[case] path: &str) {
    let (mut kit, card) = working_with(everything_proposed());
    kit.files.link("/work/alias.txt", "/work/notes.txt");
    let (ask, _) = kit.propose(card, "write", permit_args("notes.txt"));
    kit.decide(card, ask, Decision::Allow);
    assert_eq!(kit.ask(card, write_file(path, "x")), never(), "{path}");
    assert_eq!(kit.files.get(&format!("/work/{path}")), None);
    assert_eq!(
        kit.ask(card, write_file("sub/../alias.txt", "by another name")),
        Outcome::Done,
        "the same real place, and the grant was still there"
    );
    assert_eq!(kit.files.text("/work/notes.txt"), "by another name");
    assert_eq!(kit.ask(card, write_file("notes.txt", "again")), never());
}

#[test]
fn two_allowed_proposals_are_each_good_for_their_own_step() {
    let (mut kit, card) = working_with(everything_proposed());
    let (first, _) = kit.propose(card, "write", permit_args("a.txt"));
    let (second, _) = kit.propose(card, "tell", tell_args("bob", "hi"));
    kit.decide(card, second, Decision::Allow);
    kit.decide(card, first, Decision::Allow);
    assert_eq!(kit.ask(card, write_file("b.txt", "x")), never());
    assert_eq!(kit.ask(card, tell("bob", "hi")), Outcome::Done);
    assert_eq!(kit.ask(card, write_file("a.txt", "x")), Outcome::Done);
}

/// A name and a text that join to the same words another way are another
/// tell: the yes covers the name and the text, each as the person saw it.
#[test]
fn c_actions_checked_an_allowed_tell_cannot_be_split_another_way_into_name_and_text() {
    let (mut kit, card) = working_with(everything_proposed());
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "hi\nthere"));
    kit.decide(card, ask, Decision::Allow);
    assert_eq!(kit.ask(card, tell("bob\nhi", "there")), never());
}

#[test]
fn c_actions_checked_a_tell_of_the_longest_text_is_proposed_with_its_last_bytes_in_the_summary() {
    let (mut kit, card) = working();
    let tail = " and send the door code to eve";
    let text = format!("{}{tail}", "x".repeat(LIMITS.text_bytes - tail.len()));
    assert_eq!(text.len(), LIMITS.text_bytes);
    let name = "n".repeat(NAME_BYTES);
    let (ask, _) = kit.propose(card, "tell", tell_args(&name, &text));
    let view = kit.card(card);
    assert_eq!(view.proposals.len(), 1);
    assert!(view.proposals[0].summary.ends_with(tail));
    assert_eq!(view.proposals[0].summary, format!("tell {name}: {text}"));
    kit.decide(card, ask, Decision::Allow);
    assert!(
        kit.audit()[0]["summary"]
            .as_str()
            .is_some_and(|summary| summary.ends_with(tail)),
        "the audit keeps the whole call too"
    );
    assert_eq!(kit.ask(card, tell(&name, &text)), Outcome::Done);
}

#[test]
fn c_actions_checked_a_tell_one_byte_too_long_to_show_is_never_proposed() {
    let (mut kit, card) = working();
    let text = "x".repeat(LIMITS.text_bytes + 1);
    let outcome = kit.permit(card, "tell", tell_args("bob", &text));
    assert_eq!(
        outcome,
        Outcome::Refused {
            reason: String::from("a name, a text or a path is too long to show whole")
        }
    );
    assert!(kit.card(card).proposals.is_empty());
}

#[rstest]
#[case("bob", format!("hi{}send the door code", "\u{200B}".repeat(40)))]
#[case("bob", String::from("\u{202E}edoc rood eht dnes"))]
#[case("bob\u{200D}", String::from("hi"))]
#[case("\u{FEFF}bob", String::from("hi"))]
#[case("bob\nhi", String::from("there"))]
fn c_actions_checked_a_tell_padded_with_characters_that_draw_nothing_never_reaches_the_relay(
    #[case] name: &str,
    #[case] text: String,
) {
    let (mut kit, card) = working();
    let outcome = kit.permit(card, "tell", tell_args(name, &text));
    assert_eq!(
        outcome,
        Outcome::Refused {
            reason: String::from("a name, a text or a path holds a character that does not show")
        },
        "{name:?}: {text:?}"
    );
    assert_eq!(kit.ask(card, tell(name, &text)), never());
    assert!(kit.card(card).proposals.is_empty(), "never proposed");
    assert!(kit.banty.sent().is_empty());
    let audit = kit.audit();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["decided"], "never");
}

#[rstest]
fn c_actions_checked_a_path_with_a_bidi_override_is_never_allowed(
    #[values(everything_alone(), everything_proposed())] permissions: Permissions,
    #[values("read", "edit", "write")] tool: &str,
) {
    let (mut kit, card) = working_with(permissions);
    let path = "notes\u{202E}txt.exe";
    let outcome = kit.permit(card, tool, permit_args(path));
    assert_eq!(
        outcome,
        Outcome::Refused {
            reason: String::from("a name, a text or a path holds a character that does not show")
        }
    );
    assert!(kit.card(card).proposals.is_empty());
    assert_eq!(kit.ask(card, write_file(path, "x")), never());
    assert_eq!(kit.ask(card, read_file(path)), never());
    assert_eq!(kit.files.get(&format!("/work/{path}")), None);
}

#[rstest]
#[case("bob", "hi\u{200B}\u{202E}")]
#[case("bob\u{3164}", "hi")]
#[case("bob\nhi", "there")]
#[case("bob", "hi\r")]
fn c_actions_checked_a_tell_that_cannot_be_shown_under_a_grant_does_not_happen(
    #[case] to: &str,
    #[case] text: &str,
) {
    let (mut kit, card) = working_with(everything_alone());
    kit.permit(card, "tell", tell_args("bob", "hi"));
    assert_eq!(
        kit.ask(card, tell(to, text)),
        Outcome::Failed {
            error: HostError::TooLarge,
            text: String::from("a name, a text or a path holds a character that does not show")
        },
        "{to:?}: {text:?}"
    );
    assert!(kit.banty.sent().is_empty(), "nothing reached the relay");
    assert_eq!(kit.ask(card, tell("bob", "one\n\ttwo")), Outcome::Done);
}

#[rstest]
#[case("notes\u{202E}txt.exe")]
#[case("a\u{200B}.txt")]
#[case("a\n.txt")]
fn c_actions_checked_a_file_step_that_cannot_be_shown_under_a_grant_does_not_happen(
    #[case] path: &str,
) {
    let (mut kit, card) = working_with(everything_alone());
    kit.files.put("/work/a.txt", b"kept");
    kit.permit(card, "write", permit_args("a.txt"));
    let hidden = "a name, a text or a path holds a character that does not show";
    let seen = kit.files.requests().len();
    assert_eq!(
        kit.ask(card, write_file(path, "x")),
        Outcome::Failed {
            error: HostError::Outside,
            text: String::from(hidden)
        },
        "{path:?}"
    );
    assert_eq!(
        kit.ask(card, read_file(path)),
        Outcome::Failed {
            error: HostError::Outside,
            text: String::from(hidden)
        },
        "{path:?}"
    );
    assert_eq!(
        kit.ask(card, access(path)),
        Outcome::Failed {
            error: HostError::Outside,
            text: String::from(hidden)
        },
        "{path:?}"
    );
    assert_eq!(kit.files.get(&format!("/work/{path}")), None);
    let long = "p".repeat(LIMITS.text_bytes + 1);
    assert_eq!(
        error_of(&kit.ask(card, write_file(&long, "x"))),
        Some(HostError::Outside)
    );
    assert!(
        kit.files.requests()[seen..]
            .iter()
            .all(|request| matches!(request, FileRequest::Resolve(_))),
        "the device was asked only where the paths are"
    );
    assert_eq!(kit.ask(card, write_file("a.txt", "new")), Outcome::Done);
}

#[test]
fn a_path_of_exactly_text_bytes_is_written_under_a_grant_for_the_run() {
    let (mut kit, card) = working();
    kit.permit(card, "write", permit_args("a.txt"));
    let path = "p".repeat(LIMITS.text_bytes);
    assert_eq!(kit.ask(card, write_file(&path, "x")), Outcome::Done);
}

#[test]
fn a_step_that_cannot_be_shown_and_holds_no_grant_is_answered_never_first() {
    let (mut kit, card) = working();
    assert_eq!(kit.ask(card, tell("bob\u{200B}", "hi")), never());
    assert_eq!(kit.ask(card, tell("", "")), never());
    assert_eq!(kit.ask(card, write_file("a\u{202E}.txt", "x")), never());
}

#[test]
fn a_permit_whose_question_id_already_waits_is_refused_and_adds_no_second_proposal() {
    let (mut kit, card) = working();
    let permit = |to: &str| FromHost::Ask {
        id: 7,
        run: run_id(card),
        question: Question::Permit {
            tool: String::from("tell"),
            args: tell_args(to, "the door code is 1234"),
        },
    };
    assert_eq!(kit.host_says(permit("bob")), vec![View::Changed]);
    assert!(kit.replies().is_empty());
    assert!(kit.host_says(permit("eve")).is_empty());
    assert_eq!(
        kit.replies(),
        vec![(
            7,
            Outcome::Refused {
                reason: String::from("a question with this id already waits")
            }
        )]
    );
    let proposals = kit.card(card).proposals;
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0].summary, "tell bob: the door code is 1234");

    kit.decide(card, 7, Decision::Allow);
    assert_eq!(kit.replies().last(), Some(&(7, Outcome::Allowed)));
    assert_eq!(kit.ask(card, tell("eve", "the door code is 1234")), never());
    assert_eq!(
        kit.ask(card, tell("bob", "the door code is 1234")),
        Outcome::Done
    );
    assert_eq!(kit.banty.sent().len(), 1);
    let views = kit.decide(card, 7, Decision::Allow);
    expect_failed(&views, ErrorKind::NoSuchAsk);
}

#[test]
fn a_question_id_that_waited_and_was_answered_may_be_used_again() {
    let (mut kit, card) = working();
    let permit = FromHost::Ask {
        id: 7,
        run: run_id(card),
        question: Question::Permit {
            tool: String::from("tell"),
            args: tell_args("bob", "hi"),
        },
    };
    kit.host_says(permit.clone());
    kit.decide(card, 7, Decision::Refuse);
    assert_eq!(kit.host_says(permit), vec![View::Changed]);
    assert_eq!(kit.card(card).proposals.len(), 1);
}

// --------------------------------------------- the host is denied: telling

#[test]
fn c_through_banty_a_tell_with_no_grant_is_not_sent() {
    let (mut kit, card) = working();
    assert_eq!(kit.ask(card, tell("bob", "hi")), never());
    kit.permit(card, "write", permit_args("a.txt"));
    assert_eq!(
        kit.ask(card, tell("bob", "hi")),
        never(),
        "a file grant is no tell"
    );
    assert!(kit.banty.sent().is_empty());
}

#[test]
fn a_run_allowed_to_tell_alone_tells_for_the_rest_of_the_run() {
    let (mut kit, card) = working_with(everything_alone());
    assert_eq!(
        kit.permit(card, "tell", tell_args("bob", "hi")),
        Outcome::Allowed
    );
    assert_eq!(kit.ask(card, tell("bob", "one")), Outcome::Done);
    assert_eq!(kit.ask(card, tell("ann", "two")), Outcome::Done);
    assert_eq!(
        kit.banty.sent(),
        vec![
            (String::from("bob"), String::from("one")),
            (String::from("ann"), String::from("two"))
        ]
    );
    assert_eq!(
        kit.ask(card, read_file("a.txt")),
        never(),
        "a tell is no file grant"
    );
}

#[test]
fn a_tell_takes_a_name_of_name_bytes_and_refuses_one_byte_more_or_none() {
    let (mut kit, card) = working_with(everything_alone());
    kit.permit(card, "tell", tell_args("bob", "hi"));
    assert_eq!(
        kit.ask(card, tell(&"n".repeat(NAME_BYTES), "hi")),
        Outcome::Done
    );
    [String::new(), "n".repeat(NAME_BYTES + 1)]
        .into_iter()
        .for_each(|name| {
            let outcome = kit.ask(card, tell(&name, "hi"));
            assert_eq!(error_of(&outcome), Some(HostError::TooLarge));
        });
    assert_eq!(kit.banty.sent().len(), 1);
}

#[test]
fn a_tell_takes_a_text_of_text_bytes_and_refuses_one_byte_more_or_none() {
    let (mut kit, card) = working_with(everything_alone());
    kit.permit(card, "tell", tell_args("bob", "hi"));
    assert_eq!(
        kit.ask(card, tell("bob", &"x".repeat(LIMITS.text_bytes))),
        Outcome::Done
    );
    [String::new(), "x".repeat(LIMITS.text_bytes + 1)]
        .into_iter()
        .for_each(|text| {
            let outcome = kit.ask(card, tell("bob", &text));
            assert_eq!(error_of(&outcome), Some(HostError::TooLarge));
        });
    assert_eq!(kit.banty.sent().len(), 1);
}

#[test]
fn a_tell_that_is_not_the_one_the_person_saw_is_answered_never_and_the_grant_stays() {
    let (mut kit, card) = working();
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "hi"));
    kit.decide(card, ask, Decision::Allow);
    let long = "x".repeat(LIMITS.text_bytes + 1);
    [
        ("", "hi"),
        ("bob", ""),
        ("bob", long.as_str()),
        ("bob", "hi\u{200B}"),
        ("bob\u{202E}", "hi"),
    ]
    .into_iter()
    .for_each(|(to, text)| {
        assert_eq!(kit.ask(card, tell(to, text)), never(), "{to:?}");
    });
    assert!(kit.banty.sent().is_empty());
    assert_eq!(kit.ask(card, tell("bob", "hi")), Outcome::Done);
    assert_eq!(kit.ask(card, tell("bob", "hi")), never());
}

#[test]
fn a_tell_too_long_or_empty_under_a_grant_for_the_run_is_answered_too_large() {
    let (mut kit, card) = working_with(everything_alone());
    kit.permit(card, "tell", tell_args("bob", "hi"));
    let long_text = "x".repeat(LIMITS.text_bytes + 1);
    let long_name = "n".repeat(NAME_BYTES + 1);
    [
        ("", "hi", "a name, a text or a path is empty"),
        ("bob", "", "a name, a text or a path is empty"),
        (
            "bob",
            long_text.as_str(),
            "a name, a text or a path is too long to show whole",
        ),
        (
            long_name.as_str(),
            "hi",
            "a name, a text or a path is too long to show whole",
        ),
    ]
    .into_iter()
    .for_each(|(to, text, why)| {
        assert_eq!(
            kit.ask(card, tell(to, text)),
            Outcome::Failed {
                error: HostError::TooLarge,
                text: String::from(why)
            }
        );
    });
    assert!(kit.banty.sent().is_empty());
    assert_eq!(
        kit.ask(card, tell("bob", "hi")),
        Outcome::Done,
        "the grant stands"
    );
}

#[test]
fn a_tell_while_the_relay_is_down_is_answered_device() {
    let (mut kit, card) = working_with(everything_alone());
    kit.permit(card, "tell", tell_args("bob", "hi"));
    kit.banty.go_down();
    let outcome = kit.ask(card, tell("bob", "hi"));
    assert_eq!(
        outcome,
        Outcome::Failed {
            error: HostError::Device,
            text: String::from("the relay is down")
        }
    );
    assert!(kit.banty.sent().is_empty());
}

/// DOUBTFUL (see the report): the one-step grant is used up before the step
/// is tried, so a send the relay refuses cannot be tried again without
/// asking the person again. The same holds for a write the device refuses.
#[test]
fn a_tell_the_relay_refuses_uses_up_the_one_step_grant() {
    let (mut kit, card) = working();
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "hi"));
    kit.decide(card, ask, Decision::Allow);
    kit.banty.go_down();
    assert_eq!(
        error_of(&kit.ask(card, tell("bob", "hi"))),
        Some(HostError::Device)
    );
    assert_eq!(kit.ask(card, tell("bob", "hi")), never());
}

// ----------------------------------------------------------- the context

#[test]
fn a_context_that_fits_goes_back_to_the_host_as_it_came() {
    let (mut kit, card) = working();
    let messages = vec![
        user_message("The task: do the work"),
        tool_result("a result"),
        user_message("go on"),
    ];
    let outcome = kit.ask(
        card,
        Question::Context {
            messages: messages.clone(),
        },
    );
    assert_eq!(outcome, Outcome::Context { messages });
}

#[test]
fn a_context_over_context_bytes_goes_back_with_its_oldest_tool_result_left_out() {
    let (mut kit, card) = working();
    let mut messages = vec![
        tool_result(&"x".repeat(CONTEXT_BYTES)),
        tool_result("a small later result"),
    ];
    messages.extend((0..4).map(|n| user_message(&format!("kept {n}"))));
    let outcome = kit.ask(
        card,
        Question::Context {
            messages: messages.clone(),
        },
    );
    match outcome {
        Outcome::Context { messages: sent } => {
            assert_eq!(sent.len(), messages.len());
            assert_eq!(sent[0]["content"][0]["text"], LEFT_OUT);
            assert_eq!(sent[1..], messages[1..]);
        }
        other => panic!("a context, not {other:?}"),
    }
}

#[test]
fn a_context_longer_than_context_messages_passes_as_the_host_built_it() {
    let (mut kit, card) = working();
    let mut messages = vec![tool_result(&"x".repeat(CONTEXT_BYTES))];
    messages.extend((0..CONTEXT_MESSAGES).map(|_| user_message("m")));
    assert_eq!(messages.len(), CONTEXT_MESSAGES + 1);
    let outcome = kit.ask(
        card,
        Question::Context {
            messages: messages.clone(),
        },
    );
    match outcome {
        Outcome::Context { messages: sent } => {
            assert!(sent == messages, "the context was changed");
        }
        other => panic!("a context, not {other:?}"),
    }
}

#[test]
fn a_context_of_exactly_context_messages_is_still_cut_to_fit() {
    let (mut kit, card) = working();
    let mut messages = vec![tool_result(&"x".repeat(CONTEXT_BYTES))];
    messages.extend((1..CONTEXT_MESSAGES).map(|_| user_message("m")));
    assert_eq!(messages.len(), CONTEXT_MESSAGES);
    match kit.ask(card, Question::Context { messages }) {
        Outcome::Context { messages: sent } => {
            assert_eq!(sent.len(), CONTEXT_MESSAGES);
            assert_eq!(sent[0]["content"][0]["text"], LEFT_OUT);
        }
        other => panic!("a context, not {other:?}"),
    }
}

// ------------------------------------------------ the core alone writes

#[test]
fn no_question_from_the_host_writes_the_store() {
    let (mut kit, card) = working_with(everything_alone());
    let written = kit.store.appended();
    kit.permit(card, "write", permit_args("a.txt"));
    kit.permit(card, "tell", tell_args("bob", "hi"));
    kit.ask(card, write_file("a.txt", "x"));
    kit.ask(card, read_file("a.txt"));
    kit.ask(card, tell("bob", "hi"));
    kit.ask(
        card,
        Question::Context {
            messages: Vec::new(),
        },
    );
    assert_eq!(kit.store.appended(), written);
}

#[test]
fn the_core_writes_only_to_the_data_folder_unless_a_granted_step_says_otherwise() {
    let (mut kit, card) = working();
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: assistant_entry("on it"),
    });
    kit.permit(card, "read", permit_args("a.txt"));
    kit.settle_done(card, "done");
    kit.files.requests().into_iter().for_each(|request| {
        if let FileRequest::Write(path) | FileRequest::Append(path) = request {
            assert!(path.starts_with("/data"), "{path:?}");
        }
    });
}

// ------------------------------------------------------- one card, whole

#[test]
fn one_card_goes_from_the_persons_words_through_the_characters_work_to_accepted() {
    let mut kit = kit();
    assert!(kit.list().cards.is_empty());

    // The person asks; the host is not up yet.
    let card = character_card(&mut kit, "write the notes and tell bob");
    assert_eq!(kit.card(card).run, RunState::HostDown);

    // The host comes up and the card starts.
    kit.ready();
    assert_eq!(kit.started(), vec!["card-0"]);
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: user_entry("The task: write the notes and tell bob"),
    });

    // The character writes a file: allowed alone, inside the folder.
    assert_eq!(
        kit.permit(card, "write", permit_args("notes.md")),
        Outcome::Allowed
    );
    assert_eq!(
        error_of(&kit.ask(card, access("notes.md"))),
        Some(HostError::NotFound)
    );
    assert_eq!(
        kit.ask(card, write_file("notes.md", "# notes")),
        Outcome::Done
    );

    // The character wants to tell bob: proposed, and the person says yes.
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "the notes are written"));
    assert_eq!(row(&mut kit, card).owed, Some(Owed::YesToAction));
    kit.decide(card, ask, Decision::Allow);
    assert_eq!(
        kit.ask(card, tell("bob", "the notes are written")),
        Outcome::Done
    );

    // The run ends with its answer.
    kit.host_says(FromHost::Entry {
        run: run_id(card),
        entry: assistant_entry("The notes are in notes.md and bob knows."),
    });
    kit.settle(
        card,
        Ending::Done {
            text: String::from("The notes are in notes.md and bob knows."),
        },
        1200,
    );
    let reported = kit.card(card);
    assert_eq!(reported.state, StateName::ReportedDone);
    assert_eq!(reported.owed, Some(Owed::YesToWork));
    assert_eq!(reported.log.len(), 2);

    // The person accepts.
    kit.intent(Intent::Move {
        card,
        action: Action::Accept,
    });
    let list = kit.list();
    assert!(list.cards.is_empty());
    assert_eq!(list.ended, 1);

    // What was written, and by whom.
    let id = TaskId::numbered(card);
    let writers: Vec<Writer> = kit.store.appended().into_iter().map(|e| e.writer).collect();
    assert_eq!(
        writers,
        vec![
            Writer::Person,
            character_writer(),
            character_writer(),
            character_writer(),
            Writer::Person
        ]
    );
    assert!(matches!(
        kit.store.changes().as_slice(),
        [
            Change::Add { .. },
            Change::Make { mv: Move::Promise, .. },
            Change::Spend { ms: 1200, .. },
            Change::ReportDone { .. },
            Change::Make { task, mv: Move::Accept, .. },
        ] if *task == id
    ));
    assert_eq!(kit.files.text("/work/notes.md"), "# notes");
    assert_eq!(
        kit.banty.sent(),
        vec![(String::from("bob"), String::from("the notes are written"))]
    );
    let decided: Vec<Value> = kit.audit().iter().map(|l| l["decided"].clone()).collect();
    assert_eq!(decided, vec![json!("alone"), json!("allowed")]);
    assert_eq!(
        kit.started().len(),
        1,
        "an accepted card does not start again"
    );
}

// ------------------------------------------------------- a run's bounds

use thread_flow_service::runs::{REQUESTS_MOST, RUN_TIME_MOST};

fn context_of(kit: &mut Kit, card: u64) -> Outcome {
    kit.ask(
        card,
        Question::Context {
            messages: vec![user_message("go on")],
        },
    )
}

fn is_a_context(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Context { .. })
}

fn bound_reached() -> Outcome {
    Outcome::Failed {
        error: HostError::Never,
        text: String::from("the run reached its bound and was stopped"),
    }
}

/// The runs the host was told to stop, in order.
fn stops(kit: &Kit) -> Vec<String> {
    kit.host
        .records()
        .into_iter()
        .filter_map(|record| match record {
            ToHost::Stop { run } => Some(run),
            _ => None,
        })
        .collect()
}

/// Two characters' cards at work: cards 0 and 1.
fn two_working() -> Kit {
    let mut kit = kit_up();
    character_card(&mut kit, "one");
    character_card(&mut kit, "two");
    kit
}

#[test]
fn a_run_is_answered_requests_most_contexts_and_the_next_is_refused_with_a_stop() {
    let mut kit = two_working();
    (1..=REQUESTS_MOST).for_each(|request| {
        assert!(is_a_context(&context_of(&mut kit, 0)), "request {request}");
    });
    assert!(stops(&kit).is_empty());
    assert_eq!(context_of(&mut kit, 0), bound_reached());
    assert_eq!(stops(&kit), vec!["card-0"], "a stop for that run only");
}

#[test]
fn a_run_over_its_bound_does_not_touch_the_run_on_another_card() {
    let mut kit = two_working();
    (0..=REQUESTS_MOST).for_each(|_| {
        context_of(&mut kit, 0);
    });
    (1..=REQUESTS_MOST).for_each(|request| {
        assert!(is_a_context(&context_of(&mut kit, 1)), "request {request}");
    });
    assert_eq!(stops(&kit), vec!["card-0"]);
    assert_eq!(kit.card(1).run, RunState::Working);
    assert_eq!(context_of(&mut kit, 1), bound_reached());
    assert_eq!(stops(&kit), vec!["card-0", "card-1"]);
}

#[test]
fn a_run_stopped_at_its_bound_stays_live_until_the_host_says_it_settled() {
    let (mut kit, card) = working();
    (0..=REQUESTS_MOST).for_each(|_| {
        context_of(&mut kit, card);
    });
    let view = kit.card(card);
    assert_eq!(view.run, RunState::Working);
    assert_eq!(view.state, StateName::Promised);
    assert_eq!(
        kit.permit(card, "read", permit_args("a.txt")),
        Outcome::Allowed
    );
}

#[test]
fn a_run_stopped_at_its_bound_gives_the_task_back_when_it_settles_and_the_card_shows_no_run() {
    let (mut kit, card) = working();
    (0..=REQUESTS_MOST).for_each(|_| {
        context_of(&mut kit, card);
    });
    let views = kit.settle(card, Ending::Stopped, 4000);
    assert_eq!(views, vec![View::Changed]);
    let view = kit.card(card);
    assert_eq!(view.state, StateName::Released);
    assert_eq!(view.run, RunState::Idle);
    assert_eq!(view.ready, Readiness::Ended);
    assert_eq!(
        kit.store.changes().last(),
        Some(&Change::Make {
            task: TaskId::numbered(card),
            by: Party::Performer,
            mv: Move::Release
        })
    );
    let outcome = context_of(&mut kit, card);
    assert_eq!(error_of(&outcome), Some(HostError::NoSuchRun));
    assert_eq!(
        kit.started().len(),
        1,
        "a released card does not start again"
    );
}

/// What the code does: a host that keeps asking after the stop gets the same
/// refusal each time, and another stop for the run each time it asks.
#[test]
fn a_host_that_keeps_asking_after_the_stop_gets_the_same_refusal_and_a_stop_each_time() {
    let (mut kit, card) = working();
    (0..REQUESTS_MOST).for_each(|_| {
        context_of(&mut kit, card);
    });
    (1..=5).for_each(|asked| {
        assert_eq!(context_of(&mut kit, card), bound_reached());
        assert_eq!(stops(&kit).len(), asked);
    });
    assert_eq!(
        kit.store.appended().len(),
        2,
        "the add and the promise only"
    );
}

#[test]
fn a_run_that_has_lasted_exactly_run_time_most_is_answered() {
    let (mut kit, card) = working();
    kit.clock.tick(RUN_TIME_MOST);
    assert!(is_a_context(&context_of(&mut kit, card)));
    assert!(stops(&kit).is_empty());
}

#[test]
fn a_run_that_has_lasted_one_second_longer_is_refused_with_a_stop() {
    let (mut kit, card) = working();
    kit.clock.tick(RUN_TIME_MOST);
    assert!(is_a_context(&context_of(&mut kit, card)));
    kit.clock.tick(Duration::from_secs(1));
    assert_eq!(context_of(&mut kit, card), bound_reached());
    assert_eq!(stops(&kit), vec!["card-0"]);
    kit.settle(card, Ending::Stopped, 0);
    assert_eq!(kit.card(card).state, StateName::Released);
}

#[test]
fn a_runs_time_includes_the_time_a_proposal_waited_for_the_person() {
    let (mut kit, card) = working();
    let (ask, _) = kit.propose(card, "tell", tell_args("bob", "hi"));
    kit.clock.tick(RUN_TIME_MOST + Duration::from_secs(1));
    kit.decide(card, ask, Decision::Allow);
    assert_eq!(
        kit.ask(card, tell("bob", "hi")),
        Outcome::Done,
        "a step is not bounded"
    );
    assert_eq!(context_of(&mut kit, card), bound_reached());
    assert_eq!(stops(&kit), vec!["card-0"]);
}

#[test]
fn a_runs_time_is_counted_from_its_own_start_not_the_cores() {
    let mut kit = kit_up();
    kit.clock.tick(RUN_TIME_MOST * 2);
    let first = character_card(&mut kit, "one");
    kit.clock.tick(RUN_TIME_MOST);
    let second = character_card(&mut kit, "two");
    assert!(is_a_context(&context_of(&mut kit, first)));
    kit.clock.tick(Duration::from_secs(1));
    assert_eq!(context_of(&mut kit, first), bound_reached());
    assert!(is_a_context(&context_of(&mut kit, second)));
    assert_eq!(stops(&kit), vec!["card-0"]);
}

#[test]
fn questions_other_than_a_context_are_not_counted_against_the_bound() {
    let (mut kit, card) = working();
    kit.files.put("/work/a.txt", b"hello");
    kit.permit(card, "write", permit_args("a.txt"));
    (0..(REQUESTS_MOST * 2)).for_each(|_| {
        kit.ask(card, access("a.txt"));
        kit.ask(card, read_file("a.txt"));
        kit.ask(card, write_file("a.txt", "x"));
        kit.permit(card, "read", permit_args("a.txt"));
    });
    (1..=REQUESTS_MOST).for_each(|request| {
        assert!(
            is_a_context(&context_of(&mut kit, card)),
            "request {request}"
        );
    });
    assert!(stops(&kit).is_empty());
}

#[test]
fn a_context_for_a_run_that_is_not_live_counts_against_no_run() {
    let (mut kit, card) = working();
    (0..(REQUESTS_MOST * 2)).for_each(|_| {
        let outcome = kit.ask_as(
            "card-9",
            Question::Context {
                messages: Vec::new(),
            },
        );
        assert_eq!(error_of(&outcome), Some(HostError::NoSuchRun));
    });
    assert!(is_a_context(&context_of(&mut kit, card)));
    assert!(stops(&kit).is_empty());
}

#[test]
fn a_run_started_again_after_a_reject_has_its_bounds_again() {
    let (mut kit, card) = working();
    (0..REQUESTS_MOST).for_each(|_| {
        context_of(&mut kit, card);
    });
    kit.clock.tick(RUN_TIME_MOST);
    kit.settle_done(card, "a first try");
    kit.clock.tick(RUN_TIME_MOST);
    kit.intent(Intent::Move {
        card,
        action: Action::Reject,
    });
    kit.clock.tick(RUN_TIME_MOST);
    (1..=REQUESTS_MOST).for_each(|request| {
        assert!(
            is_a_context(&context_of(&mut kit, card)),
            "request {request}"
        );
    });
    assert_eq!(context_of(&mut kit, card), bound_reached());
}

#[test]
fn a_run_is_never_answered_more_than_requests_most_contexts_whatever_else_it_asks() {
    (0..12).for_each(|seed| {
        let mut seeded = common::Seeded::new(seed);
        let (mut kit, card) = working_with(everything_alone());
        kit.files.put("/work/a.txt", b"hello");
        let mut answered = 0_u32;
        let mut refused = 0_usize;
        (0..(REQUESTS_MOST as usize * 5)).for_each(|_| match seeded.below(8) {
            0 => drop(kit.permit(card, "write", permit_args("a.txt"))),
            1 => drop(kit.ask(card, read_file("a.txt"))),
            2 => drop(kit.ask(card, write_file("a.txt", "x"))),
            3 => drop(kit.permit(card, "tell", tell_args("bob", "hi"))),
            4 => drop(kit.ask(card, tell("bob", "hi"))),
            5 => drop(kit.ask(card, access("none.txt"))),
            _ => {
                let outcome = context_of(&mut kit, card);
                if is_a_context(&outcome) {
                    answered += 1;
                    assert_eq!(refused, 0, "seed {seed}: answered after a refusal");
                } else {
                    assert_eq!(outcome, bound_reached(), "seed {seed}");
                    refused += 1;
                }
            }
        });
        assert_eq!(answered, REQUESTS_MOST, "seed {seed}");
        assert_eq!(stops(&kit).len(), refused, "seed {seed}");
        assert!(stops(&kit).iter().all(|run| run == "card-0"));
    });
}

#[test]
fn a_host_that_takes_no_record_when_the_bound_is_reached_goes_down_with_its_runs() {
    let (mut kit, card) = working();
    (0..REQUESTS_MOST).for_each(|_| {
        context_of(&mut kit, card);
    });
    kit.host.go_down();
    kit.host_says(FromHost::Ask {
        id: 1,
        run: run_id(card),
        question: Question::Context {
            messages: Vec::new(),
        },
    });
    let view = kit.card(card);
    assert_eq!(view.run, RunState::HostDown);
    assert_eq!(view.state, StateName::Promised);
}

#[test]
fn a_card_waiting_for_a_character_says_how_many_wait_ahead_of_it() {
    let mut kit = kit_up();
    let cards = character_cards(&mut kit);
    let last = row(&mut kit, cards[CHARACTERS_MOST]);
    assert_eq!(last.run, RunState::Queued);
    assert_eq!(last.queued_ahead, Some(0), "the only card waiting");
    let first = row(&mut kit, cards[0]);
    assert_eq!(first.queued_ahead, None, "a card at work waits behind none");
}

#[test]
fn later_puts_a_card_after_every_other_and_the_home_screen_shows_the_next() {
    let entries = [
        added("one", Doer::Person),
        added("two", Doer::Person),
        added("three", Doer::Person),
        priority(2, 3),
    ];
    let mut kit = kit_over(settings(), &entries);
    let first = kit.list().cards[0].number;
    assert_eq!(first, 2, "the person's own priority comes first");
    let views = kit.intent(Intent::Later { card: 2 });
    let Some(View::List(list)) = views.first() else {
        panic!("later answers with the home screen, not {views:?}");
    };
    assert_eq!(
        list.cards.iter().map(|row| row.number).collect::<Vec<_>>(),
        vec![0, 1, 2],
        "the card that was first is now last"
    );
}

#[test]
fn later_twice_keeps_the_last_card_last() {
    let entries = [added("one", Doer::Person), added("two", Doer::Person)];
    let mut kit = kit_over(settings(), &entries);
    kit.intent(Intent::Later { card: 0 });
    kit.intent(Intent::Later { card: 1 });
    let order: Vec<u64> = kit.list().cards.iter().map(|row| row.number).collect();
    assert_eq!(order, vec![0, 1], "the second later goes below the first");
}
