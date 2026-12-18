// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The "?" on a card: the explain intent, its run on the model host with no
//! tools, its run name, and the answer kept in the card's session.

mod common;

use common::{
    DATA, Kit, added, at, by, character, finished, kit_over, kit_up, kit_with, part_of, settings,
    settings_with_no_model, waits,
};
use serde_json::{Value, json};
use std::path::Path;
use thread_flow_domain::entry::{Change, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::Needs;
use thread_flow_ports::Clock;
use thread_flow_ports::host::{Ending, FromHost, HostError, Outcome, Question, ToHost};
use thread_flow_protocol::{DoerChoice, ErrorKind, Intent, LIMITS, LineWriter, View};
use thread_flow_service::context::{Told, explain_prompt, explain_system, told};
use thread_flow_service::core::{EXPLAIN_REQUESTS_MOST, EXPLAINS_MOST};
use thread_flow_service::runs::{RunName, card_of, explain_id, explain_of, parse_run, run_id};
use thread_flow_service::sessions::{self, EXPLANATION};

fn explain(kit: &mut Kit, card: u64) -> Vec<View> {
    kit.intent(Intent::Explain { card })
}

fn failure(views: &[View]) -> ErrorKind {
    match views.first() {
        Some(View::Failed(failed)) => failed.error,
        other => panic!("the intent failed, not {other:?}"),
    }
}

fn settle_explain(kit: &mut Kit, card: u64, ending: Ending) -> Vec<View> {
    kit.host_says(FromHost::Settled {
        run: explain_id(card),
        ending,
        spent_ms: 5,
    })
}

fn said(text: &str) -> Ending {
    Ending::Done {
        text: text.to_owned(),
    }
}

fn session(kit: &Kit, card: u64) -> Vec<Value> {
    sessions::entries(&kit.files, Path::new(DATA), card).expect("the session reads")
}

#[test]
fn run_names_tell_an_explanation_from_an_characters_run() {
    assert_eq!(explain_id(7), "explain-7");
    assert_eq!(parse_run("explain-7"), Some(RunName::Explain(7)));
    assert_eq!(parse_run("card-7"), Some(RunName::Card(7)));
    assert_eq!(explain_of("explain-7"), Some(7));
    assert_eq!(card_of("explain-7"), None);
    assert_eq!(explain_of(&run_id(7)), None);
    [
        "",
        "explain-",
        "explain-01",
        "explain--1",
        "explain-x",
        "explain-7 ",
        "Explain-7",
        "explain-18446744073709551616",
    ]
    .into_iter()
    .for_each(|odd| {
        assert_eq!(parse_run(odd), None, "{odd:?}");
        assert_eq!(explain_of(odd), None, "{odd:?}");
    });
}

#[test]
fn explaining_starts_a_run_with_no_tools_named_for_the_card() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan the gathering", DoerChoice::Person, &[]);
    let views = explain(&mut kit, card);
    let Some(View::Card(view)) = views.first() else {
        panic!("the answer is the card's view: {views:?}");
    };
    assert!(view.explaining);
    let run = kit
        .host
        .records()
        .into_iter()
        .find_map(|r| match r {
            ToHost::Run {
                run,
                tools,
                entries,
                system,
                prompt,
                ..
            } if run == "explain-0" => Some((tools, entries, system, prompt)),
            _ => None,
        })
        .expect("an explain run was started");
    assert!(run.0.is_empty());
    assert!(run.1.is_empty());
    assert_eq!(
        run.2,
        format!(
            "{}\n\n{}",
            told(
                &Told::of(thread_flow_service::roles::Role::Explainer),
                at(),
                0
            ),
            explain_system()
        )
    );
    assert!(run.3.contains("Plan the gathering"));
    assert!(
        !kit.card(card)
            .log
            .iter()
            .any(|l| l.writer == LineWriter::Explanation)
    );
}

#[test]
fn with_no_model_the_intent_fails_with_its_own_kind_and_starts_nothing() {
    let mut kit = kit_with(settings_with_no_model());
    kit.ready();
    let card = kit.new_card("x", DoerChoice::Person, &[]);
    assert_eq!(failure(&explain(&mut kit, card)), ErrorKind::NoModel);
    assert!(kit.started().is_empty());
}

#[test]
fn a_card_that_does_not_exist_cannot_be_explained() {
    let mut kit = kit_up();
    assert_eq!(failure(&explain(&mut kit, 9)), ErrorKind::NoSuchCard);
    assert!(kit.started().is_empty());
}

#[test]
fn a_card_being_explained_is_not_explained_again() {
    let mut kit = kit_up();
    let card = kit.new_card("x", DoerChoice::Person, &[]);
    explain(&mut kit, card);
    assert_eq!(failure(&explain(&mut kit, card)), ErrorKind::Refused);
    assert_eq!(kit.started(), vec!["explain-0"]);
}

#[test]
fn only_so_many_explanations_run_at_once() {
    let mut kit = kit_up();
    let cards: Vec<u64> = (0..=EXPLAINS_MOST)
        .map(|n| kit.new_card(&format!("c{n}"), DoerChoice::Person, &[]))
        .collect();
    cards[..EXPLAINS_MOST].iter().for_each(|&card| {
        assert!(matches!(
            explain(&mut kit, card).first(),
            Some(View::Card(_))
        ));
    });
    assert_eq!(
        failure(&explain(&mut kit, cards[EXPLAINS_MOST])),
        ErrorKind::Refused
    );
}

#[test]
fn a_host_that_is_gone_refuses_the_intent_and_nothing_is_left_explaining() {
    let mut kit = kit_up();
    let card = kit.new_card("x", DoerChoice::Person, &[]);
    kit.host.go_down();
    assert_eq!(failure(&explain(&mut kit, card)), ErrorKind::Refused);
    assert!(!kit.card(card).explaining);
}

#[test]
fn an_unreadable_session_stops_the_explanation() {
    let mut kit = kit_up();
    let card = kit.new_card("x", DoerChoice::Person, &[]);
    kit.files.put("/data/sessions/card-0.jsonl", b"not json\n");
    assert_eq!(failure(&explain(&mut kit, card)), ErrorKind::BrokenStore);
    assert!(kit.started().is_empty());
}

#[test]
fn an_explanation_runs_beside_the_character_on_the_same_card() {
    let mut kit = kit_up();
    let card = kit.new_card("Write it", DoerChoice::Character, &[]);
    assert_eq!(kit.started(), vec!["card-0"]);
    explain(&mut kit, card);
    assert_eq!(kit.started(), vec!["card-0", "explain-0"]);
    // A character's entry lands in the session, an explanation's does not.
    kit.host_says(FromHost::Entry {
        run: explain_id(card),
        entry: json!({"type": "session", "id": "h"}),
    });
    assert!(session(&kit, card).is_empty());
    // The explanation settling leaves the character's run alone.
    settle_explain(&mut kit, card, said("It writes it."));
    assert_eq!(kit.card(card).run, thread_flow_protocol::RunState::Working);
    kit.settle_done(card, "done");
    assert_eq!(kit.card(card).run, thread_flow_protocol::RunState::Idle);
}

#[test]
fn an_explanation_takes_no_character_slot() {
    let mut kit = kit_up();
    let a = kit.new_card("a", DoerChoice::Person, &[]);
    explain(&mut kit, a);
    (0..thread_flow_service::runs::CHARACTERS_MOST).for_each(|n| {
        kit.new_card(&format!("w{n}"), DoerChoice::Character, &[]);
    });
    assert_eq!(
        kit.started().len(),
        1 + thread_flow_service::runs::CHARACTERS_MOST
    );
}

#[test]
fn the_answer_is_kept_in_the_session_with_its_time_and_shows_in_the_log() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    explain(&mut kit, card);
    let views = settle_explain(&mut kit, card, said("  It plans.  "));
    assert_eq!(views, vec![View::Changed]);
    let entries = session(&kit, card);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["type"], "session");
    assert_eq!(entries[1]["type"], "custom");
    assert_eq!(entries[1]["customType"], EXPLANATION);
    assert_eq!(entries[1]["data"]["text"], "It plans.");
    assert_eq!(entries[1]["timestamp"], sessions::rfc3339(kit.clock.now()));
    assert_eq!(entries[1]["parentId"], Value::Null);
    let view = kit.card(card);
    assert!(!view.explaining);
    assert_eq!(view.log.len(), 1);
    assert_eq!(view.log[0].writer, LineWriter::Explanation);
    assert_eq!(view.log[0].text, "It plans.");
}

#[test]
fn a_second_explanation_adds_an_entry_after_the_first_and_after_the_characters_lines() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    kit.files.put(
        "/data/sessions/card-0.jsonl",
        format!(
            "{}\n",
            json!({"type":"session","version":3,"id":"s","timestamp":"t","cwd":"/work"})
        )
        .as_bytes(),
    );
    ["first", "second"].into_iter().for_each(|text| {
        explain(&mut kit, card);
        settle_explain(&mut kit, card, said(text));
    });
    let entries = session(&kit, card);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[1]["parentId"], Value::Null);
    assert_eq!(entries[2]["parentId"], entries[1]["id"]);
    assert_ne!(entries[1]["id"], entries[2]["id"]);
    let texts: Vec<_> = kit.card(card).log.into_iter().map(|l| l.text).collect();
    assert_eq!(texts, vec!["first", "second"]);
}

#[test]
fn an_answer_is_cut_to_the_text_limit() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    explain(&mut kit, card);
    settle_explain(&mut kit, card, said(&"é".repeat(LIMITS.text_bytes)));
    let text = session(&kit, card)[1]["data"]["text"]
        .as_str()
        .map(str::len);
    assert_eq!(text, Some(LIMITS.text_bytes));
}

#[test]
fn a_failed_stopped_or_empty_explanation_keeps_nothing_and_a_failure_is_told() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    [
        (
            Ending::Failed {
                text: String::from("no key"),
            },
            Some(ErrorKind::ExplainFailed),
        ),
        (said("   "), Some(ErrorKind::ExplainFailed)),
        (Ending::Stopped, None),
    ]
    .into_iter()
    .for_each(|(ending, kind)| {
        explain(&mut kit, card);
        let views = settle_explain(&mut kit, card, ending);
        assert_eq!(views.first(), Some(&View::Changed));
        match (views.get(1), kind) {
            (Some(View::Failed(f)), Some(kind)) => assert_eq!(f.error, kind),
            (None, None) => {}
            other => panic!("{other:?}"),
        }
        assert!(session(&kit, card).is_empty());
        assert!(!kit.card(card).explaining);
    });
}

#[test]
fn a_session_the_device_will_not_write_tells_the_person() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    explain(&mut kit, card);
    kit.device.refuse_every(common::Op::Append);
    let views = settle_explain(&mut kit, card, said("fine"));
    assert!(matches!(views.get(1), Some(View::Failed(f)) if f.error == ErrorKind::BrokenStore));
    assert!(!kit.card(card).explaining);
}

#[test]
fn a_settled_record_for_an_explanation_nobody_asked_for_changes_nothing() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    assert!(settle_explain(&mut kit, card, said("x")).is_empty());
    assert!(session(&kit, card).is_empty());
}

#[test]
fn the_explanation_run_may_ask_for_its_context_and_nothing_else() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    explain(&mut kit, card);
    let run = explain_id(card);
    let context = kit.ask_as(
        &run,
        Question::Context {
            messages: vec![json!({"role": "user"})],
            room: None,
        },
    );
    assert!(matches!(context, Outcome::Context { .. }));
    [
        Question::Permit {
            tool: String::from("read"),
            args: json!({}),
        },
        Question::ReadFile {
            path: String::from("a"),
        },
        Question::Email {
            to: vec![String::from("bob")],
            subject: String::from("Hello"),
            body: String::from("hi"),
        },
    ]
    .into_iter()
    .for_each(|question| {
        assert!(matches!(
            kit.ask_as(&run, question),
            Outcome::Failed {
                error: HostError::Never,
                ..
            }
        ));
    });
}

#[test]
fn an_explanation_that_asks_too_often_is_stopped() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    explain(&mut kit, card);
    let run = explain_id(card);
    (0..EXPLAIN_REQUESTS_MOST).for_each(|_| {
        let outcome = kit.ask_as(
            &run,
            Question::Context {
                messages: Vec::new(),
                room: None,
            },
        );
        assert!(matches!(outcome, Outcome::Context { .. }));
    });
    let outcome = kit.ask_as(
        &run,
        Question::Context {
            messages: Vec::new(),
            room: None,
        },
    );
    assert!(matches!(
        outcome,
        Outcome::Failed {
            error: HostError::Never,
            ..
        }
    ));
    assert!(kit.host.records().contains(&ToHost::Stop { run }));
}

#[test]
fn a_question_for_an_explanation_that_is_not_running_is_refused() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    let outcome = kit.ask_as(
        &explain_id(card),
        Question::Context {
            messages: Vec::new(),
            room: None,
        },
    );
    assert!(matches!(
        outcome,
        Outcome::Failed {
            error: HostError::NoSuchRun,
            ..
        }
    ));
}

#[test]
fn an_characters_run_id_for_an_explanation_gets_no_grant() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Character, &[]);
    let outcome = kit.ask_as(
        &explain_id(card),
        Question::Permit {
            tool: String::from("read"),
            args: json!({"path": "a"}),
        },
    );
    assert!(matches!(outcome, Outcome::Failed { .. }));
    // The character's own run is still the one that is granted.
    assert!(matches!(
        kit.permit(card, "read", json!({"path": "a"})),
        Outcome::Allowed
    ));
}

#[test]
fn a_host_that_says_ready_again_leaves_no_explanation_running() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    explain(&mut kit, card);
    kit.ready();
    assert!(!kit.card(card).explaining);
    explain(&mut kit, card);
    kit.ready();
    assert!(!kit.card(card).explaining);
}

#[test]
fn the_prompt_holds_the_card_its_brief_needs_state_doer_and_neighbours() {
    let t = |n: u64| TaskId::numbered(n);
    let entries = vec![
        added("Run the gathering", character()),
        added("Book the hall", thread_flow_domain::task::Doer::Person),
        added("Send invitations", thread_flow_domain::task::Doer::Nobody),
        part_of(1, 0),
        part_of(2, 0),
        waits(2, 1),
        by(
            Writer::Person,
            Change::Brief {
                task: t(1),
                brief: String::from("Find a hall for sixty"),
            },
        ),
        by(
            Writer::Person,
            Change::Needs {
                task: t(1),
                needs: Needs::new(vec![String::from("is at the hall on Tuesday")]).expect("needs"),
            },
        ),
    ];
    let mut all = entries;
    all.extend(finished(1, "Hall booked"));
    let mut kit = kit_over(settings(), &all);
    kit.ready();
    explain_prompt_for(&mut kit, 1);
    let prompt = prompt_of(&kit, 1);
    [
        "Book the hall",
        "Find a hall for sixty",
        "is at the hall on Tuesday",
        "accepted",
        "the person",
        "It is part of: \"Run the gathering\"",
        "Its result is used by: \"Send invitations\"",
        "Result: Hall booked",
    ]
    .into_iter()
    .for_each(|want| {
        assert!(prompt.contains(want), "{want}\n{prompt}");
    });
    let mut kit2 = kit_over(settings(), &all);
    kit2.ready();
    explain_prompt_for(&mut kit2, 2);
    let prompt = prompt_of(&kit2, 2);
    [
        "nobody yet",
        "It uses the result of: \"Book the hall\" (accepted; result: Hall booked)",
    ]
    .into_iter()
    .for_each(|want| {
        assert!(prompt.contains(want), "{want}\n{prompt}");
    });
}

fn explain_prompt_for(kit: &mut Kit, card: u64) {
    assert!(matches!(explain(kit, card).first(), Some(View::Card(_))));
}

fn prompt_of(kit: &Kit, card: u64) -> String {
    kit.host
        .records()
        .into_iter()
        .find_map(|r| match r {
            ToHost::Run { run, prompt, .. } if run == explain_id(card) => Some(prompt),
            _ => None,
        })
        .expect("an explain run")
}

#[test]
fn the_prompt_carries_the_end_of_the_session_and_never_the_persons_name() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    explain(&mut kit, card);
    settle_explain(&mut kit, card, said("Earlier words"));
    drop(kit.host.take());
    explain(&mut kit, card);
    let prompt = prompt_of(&kit, card);
    assert!(prompt.contains("an earlier explanation: Earlier words"));
    assert!(!prompt.contains(DATA));
}

#[test]
fn the_prompt_for_a_card_the_graph_lacks_is_empty() {
    let board = thread_flow_domain::graph::Graph::new();
    assert_eq!(explain_prompt(&board, TaskId::numbered(3), &[]), "");
}

#[test]
fn explaining_writes_nothing_to_the_store() {
    let mut kit = kit_up();
    let card = kit.new_card("Plan", DoerChoice::Person, &[]);
    let before = kit.store.appended().len();
    explain(&mut kit, card);
    settle_explain(&mut kit, card, said("x"));
    assert_eq!(
        kit.store.appended().len(),
        before,
        "explaining writes no entry to the store"
    );
}
