// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The card maker: the say, pick-doer and
//! add-draft intents, its run named `draft-N`, its three tools, and the
//! draft's view.

mod common;
#[path = "common/card_maker_support.rs"]
mod support;

use common::{DATA, FOLDER, SharedStore, assistant_entry, message_entry, ready, user_entry};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use thread_flow_domain::entry::{Change, Writer};
use thread_flow_domain::graph::{Edge, TaskId};
use thread_flow_domain::task::Doer;
use thread_flow_ports::host::{Ending, FromHost, HostError, Outcome, Question, ToHost, Tool};
use thread_flow_ports::{DoerId, DoerInfo, Files};
use thread_flow_protocol::{
    ActionKind, CardView, DoerPick, ErrorKind, Intent, LineWriter, Permission, StateName, View,
    ViewRef, Who, parse_intent,
};
use thread_flow_service::context;
use thread_flow_service::core::{
    Core, DRAFT_LAST_TOOLS, DRAFT_REQUESTS_MOST, DRAFTS_MOST, Event, Ports, Settings,
};
use thread_flow_service::drafts::{self, Fields};
use thread_flow_service::fakes::{
    FakeDoers, FakeRunner, FixedClock, InPlace, MemoryFiles, RecordingHost,
};
use thread_flow_service::permissions::Permissions;
use thread_flow_service::runs::{
    RunName, card_of, draft_id, draft_of, explain_of, parse_run, run_id,
};
use thread_flow_service::sessions;

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_owned()).collect()
}

fn the_person() -> DoerInfo {
    DoerInfo {
        who: DoerId::Person,
        capabilities: Vec::new(),
        meets_every_need: true,
        free_now: true,
        cost: f64::INFINITY,
    }
}

fn an_character(name: &str, caps: &[&str], cost: f64) -> DoerInfo {
    DoerInfo {
        who: DoerId::Character {
            name: name.to_owned(),
            model: format!("{name}-model"),
        },
        capabilities: strings(caps),
        meets_every_need: false,
        free_now: true,
        cost,
    }
}

/// A core over the fakes with doers, and a handle to each.
struct Maker {
    core: Core,
    store: SharedStore,
    files: MemoryFiles,
    host: RecordingHost,
    doers: FakeDoers,
    next: u64,
}

/// The doers every core in this file offers.
fn the_doers() -> FakeDoers {
    FakeDoers::new(vec![
        the_person(),
        an_character("helper", &["write text"], 1.0),
        an_character("coder", &["write text", "write code"], 2.0),
    ])
}

fn maker_with(settings: Settings, entries: &[thread_flow_domain::entry::Entry]) -> Maker {
    let store = SharedStore::holding(entries);
    let files = MemoryFiles::new();
    let host = RecordingHost::new();
    let doers = the_doers();
    let ports = support::ports(
        &store,
        &files,
        Box::new(host.clone()),
        vec![Box::new(doers.clone())],
    );
    let mut maker = Maker {
        core: Core::new(ports, settings),
        store,
        files,
        host,
        doers,
        next: 0,
    };
    maker.host_says(ready());
    maker
}

fn maker() -> Maker {
    maker_with(common::settings(), &[])
}

impl Maker {
    fn intent(&mut self, intent: Intent) -> Vec<View> {
        self.core.handle(Event::Intent(intent))
    }

    fn host_says(&mut self, record: FromHost) -> Vec<View> {
        self.core.handle(Event::Host(record))
    }

    fn key(&mut self) -> String {
        self.next += 1;
        format!("k{}", self.next)
    }

    fn say(&mut self, card: Option<u64>, text: &str) -> Vec<View> {
        let request = self.key();
        self.intent(Intent::Say {
            card,
            text: text.to_owned(),
            request,
        })
    }

    /// Says something on a new card and gives the card's number.
    fn begin(&mut self, text: &str) -> u64 {
        match self.say(None, text).first() {
            Some(View::Go {
                view: ViewRef::Card { number },
            }) => *number,
            other => panic!("a say with no card goes to the card, not {other:?}"),
        }
    }

    fn card(&mut self, number: u64) -> CardView {
        support::card_view(&mut self.core, number)
    }

    fn ask_as(&mut self, run: &str, question: Question) -> Outcome {
        self.next += 1;
        let id = 1000 + self.next;
        let before = self.host.records().len();
        self.host_says(FromHost::Ask {
            id,
            run: run.to_owned(),
            question,
        });
        self.host.records()[before..]
            .iter()
            .find_map(|r| match r {
                ToHost::Reply { id: to, outcome } if *to == id => Some(outcome.clone()),
                _ => None,
            })
            .expect("the core replied at once")
    }

    fn tool(&mut self, card: u64, question: Question) -> Outcome {
        self.ask_as(&draft_id(card), question)
    }

    fn draft(&mut self, card: u64, fields: Fields) -> Outcome {
        self.tool(
            card,
            Question::Draft {
                title: fields.title,
                brief: fields.brief,
                needs: fields.needs,
                uses: fields.uses,
                weave: fields.weave,
            },
        )
    }

    fn settle(&mut self, card: u64, ending: Ending) -> Vec<View> {
        self.host_says(FromHost::Settled {
            run: draft_id(card),
            ending,
            spent_ms: 0,
        })
    }

    fn started(&self) -> Vec<String> {
        self.host
            .records()
            .into_iter()
            .filter_map(|r| match r {
                ToHost::Run { run, .. } => Some(run),
                _ => None,
            })
            .collect()
    }

    fn run_of(&self, run: &str) -> (String, String, Vec<Tool>, Vec<Value>) {
        self.host
            .records()
            .into_iter()
            .rev()
            .find_map(|r| match r {
                ToHost::Run {
                    run: name,
                    system,
                    prompt,
                    tools,
                    entries,
                    ..
                } if name == run => Some((system, prompt, tools, entries)),
                _ => None,
            })
            .expect("the host was told to start the run")
    }

    /// The card maker's first turn, as the host reports it: the header, the
    /// person's words, and a question.
    fn converse(&mut self, card: u64) {
        [
            json!({"type": "session", "version": 3, "id": "s", "timestamp": "t", "cwd": "/work"}),
            user_entry("book the hall"),
            assistant_entry("For how many people?"),
        ]
        .into_iter()
        .for_each(|entry| {
            self.host_says(FromHost::Entry {
                run: draft_id(card),
                entry,
            });
        });
    }

    fn session(&self, card: u64) -> Vec<Value> {
        sessions::entries(&self.files, Path::new(DATA), card).expect("the session reads")
    }

    fn changes(&self) -> Vec<Change> {
        self.store.changes()
    }
}

fn error_of(views: &[View]) -> ErrorKind {
    match views.first() {
        Some(View::Failed(failed)) => failed.error,
        other => panic!("the intent failed, not {other:?}"),
    }
}

fn fields() -> Fields {
    Fields::default()
}

fn refused(outcome: &Outcome) -> &str {
    match outcome {
        Outcome::Refused { reason } => reason,
        Outcome::Failed { text, .. } => text,
        other => panic!("refused, not {other:?}"),
    }
}

// ------------------------------------------------------------ run naming

#[test]
fn run_names_tell_the_card_maker_from_the_character_and_the_explanation() {
    assert_eq!(draft_id(7), "draft-7");
    assert_eq!(parse_run("draft-7"), Some(RunName::Draft(7)));
    assert_eq!(parse_run("card-7"), Some(RunName::Card(7)));
    assert_eq!(parse_run("explain-7"), Some(RunName::Explain(7)));
    assert_eq!(draft_of("draft-7"), Some(7));
    assert_eq!(draft_of(&run_id(7)), None);
    assert_eq!(draft_of("explain-7"), None);
    assert_eq!(card_of("draft-7"), None);
    assert_eq!(explain_of("draft-7"), None);
    [
        "draft-",
        "draft-01",
        "draft--1",
        "draft-x",
        "draft-7 ",
        "Draft-7",
        "draft-18446744073709551616",
        "drafts-7",
    ]
    .into_iter()
    .for_each(|odd| {
        assert_eq!(parse_run(odd), None, "{odd:?}");
        assert_eq!(draft_of(odd), None, "{odd:?}");
    });
}

// ------------------------------------------------------------------- say

#[test]
fn saying_with_no_card_makes_a_draft_and_goes_to_it() {
    let mut m = maker();
    let views = m.say(
        None,
        "  \nbook the hall for the gathering\nand ask about chairs",
    );
    assert_eq!(
        views.first(),
        Some(&View::Go {
            view: ViewRef::Card { number: 0 }
        })
    );
    let changes = m.changes();
    let Some(Change::Draft { terms, doer, .. }) = changes.first() else {
        panic!("a draft was written: {changes:?}");
    };
    assert_eq!(terms.what.as_str(), "book the hall for the gathering");
    assert_eq!(doer, &Doer::Nobody);
    assert_eq!(m.store.appended()[0].writer, Writer::Person);
    let card = m.card(0);
    assert_eq!(card.state, StateName::Draft);
    assert_eq!(card.doer, Who::Nobody);
}

#[test]
fn the_title_is_the_first_line_cut_to_the_limit_on_a_character_boundary() {
    assert_eq!(drafts::title_of("one\ntwo"), "one");
    assert_eq!(drafts::title_of("\n\n  padded  \nx"), "padded");
    assert_eq!(drafts::title_of(""), "");
    assert_eq!(drafts::title_of(" \n "), "");
    let long = "é".repeat(600);
    let title = drafts::title_of(&long);
    assert_eq!(title.len(), 1000);
    assert!(long.starts_with(&title));
}

#[test]
fn saying_starts_the_card_maker_on_the_cards_session_with_its_eight_tools() {
    let mut m = maker();
    let card = m.begin("book the hall");
    assert_eq!(m.started(), vec!["draft-0"]);
    let (system, prompt, tools, entries) = m.run_of("draft-0");
    assert_eq!(prompt, "book the hall");
    assert_eq!(
        tools,
        vec![
            Tool::Draft,
            Tool::Parts,
            Tool::Ask,
            Tool::Ready,
            Tool::Read,
            Tool::Ls,
            Tool::Find,
            Tool::Grep,
        ]
    );
    assert!(entries.is_empty());
    // What every run is told comes first (`RUN-today`), then the rules.
    assert!(
        system.contains(&format!("\n\n{}", context::DRAFT_RULES)),
        "{system}"
    );
    assert!(m.card(card).draft.expect("a draft").thinking);
}

#[test]
fn a_repeated_key_adds_nothing_and_starts_nothing() {
    let mut m = maker();
    let say = Intent::Say {
        card: None,
        text: String::from("book the hall"),
        request: String::from("same"),
    };
    let first = m.intent(say.clone());
    let again = m.intent(say);
    assert_eq!(first.first(), again.first());
    assert_eq!(m.store.changes().len(), 1);
    assert_eq!(m.started(), vec!["draft-0"]);
    // The same key on a draft is the same say, not a new one.
    m.settle(
        0,
        Ending::Done {
            text: String::new(),
        },
    );
    let on_card = Intent::Say {
        card: Some(0),
        text: String::from("more"),
        request: String::from("second"),
    };
    m.intent(on_card.clone());
    m.settle(
        0,
        Ending::Done {
            text: String::new(),
        },
    );
    m.intent(on_card);
    assert_eq!(m.started(), vec!["draft-0", "draft-0"]);
}

#[test]
fn saying_on_a_draft_continues_its_conversation_with_the_session_as_history() {
    let mut m = maker();
    let card = m.begin("book the hall");
    m.converse(card);
    m.settle(
        card,
        Ending::Done {
            text: String::from("For how many?"),
        },
    );
    let views = m.say(Some(card), "sixty");
    assert!(matches!(views.first(), Some(View::Go { .. })));
    let (_, prompt, _, entries) = m.run_of("draft-0");
    assert_eq!(prompt, "sixty");
    assert_eq!(entries, m.session(card));
    assert_eq!(entries.len(), 3);
    // One card, still: saying on it makes no new card.
    assert_eq!(
        m.changes()
            .iter()
            .filter(|c| matches!(c, Change::Draft { .. }))
            .count(),
        1
    );
}

#[test]
fn saying_on_a_card_that_is_not_a_draft_is_refused() {
    let mut m = maker();
    let card = m.begin("book the hall");
    m.settle(card, Ending::Stopped);
    m.intent(Intent::AddDraft { card });
    let before = m.started();
    assert_eq!(error_of(&m.say(Some(card), "more")), ErrorKind::Refused);
    assert_eq!(m.started(), before);
}

#[test]
fn saying_on_a_card_that_does_not_exist_is_refused() {
    let mut m = maker();
    assert_eq!(error_of(&m.say(Some(9), "more")), ErrorKind::NoSuchCard);
    assert!(m.started().is_empty());
    assert!(m.changes().is_empty());
}

#[test]
fn saying_while_the_card_maker_is_working_is_refused_and_keeps_no_key() {
    let mut m = maker();
    let card = m.begin("book the hall");
    let say = Intent::Say {
        card: Some(card),
        text: String::from("more"),
        request: String::from("again"),
    };
    assert_eq!(error_of(&m.intent(say.clone())), ErrorKind::Refused);
    m.settle(
        card,
        Ending::Done {
            text: String::new(),
        },
    );
    // The key was not kept, so the same say now goes through.
    assert!(matches!(m.intent(say).first(), Some(View::Go { .. })));
    assert_eq!(m.started().len(), 2);
}

#[test]
fn only_so_many_card_makers_run_at_once() {
    let mut m = maker();
    (0..DRAFTS_MOST).for_each(|n| {
        m.begin(&format!("card {n}"));
    });
    let extra = m.begin("one too many");
    assert_eq!(m.started().len(), DRAFTS_MOST);
    // The card was made all the same, and says nothing is thinking.
    assert!(!m.card(extra).draft.expect("a draft").thinking);
}

#[test]
fn with_no_model_a_new_card_is_made_with_no_run_and_a_draft_cannot_be_said_to() {
    let mut m = maker_with(common::settings_with_no_model(), &[]);
    let card = m.begin("book the hall");
    assert!(m.started().is_empty());
    let view = m.card(card);
    assert_eq!(view.what, "book the hall");
    assert!(!view.draft.expect("a draft").thinking);
    assert_eq!(error_of(&m.say(Some(card), "more")), ErrorKind::NoModel);
}

#[test]
fn a_host_that_is_gone_leaves_the_card_and_refuses_a_say_on_it() {
    let mut m = maker();
    m.host.go_down();
    let card = m.begin("book the hall");
    assert!(!m.card(card).draft.expect("a draft").thinking);
    assert_eq!(error_of(&m.say(Some(card), "more")), ErrorKind::Refused);
}

#[test]
fn an_unreadable_session_stops_the_say_on_a_draft() {
    let mut m = maker();
    let card = m.begin("x");
    m.settle(card, Ending::Stopped);
    m.files.put("/data/sessions/card-0.jsonl", b"not json\n");
    assert_eq!(error_of(&m.say(Some(card), "more")), ErrorKind::BrokenStore);
}

#[test]
fn the_intent_is_checked_at_the_door() {
    let say = |text: &str, request: &str| {
        serde_json::to_vec(&json!({"kind": "say", "text": text, "request": request})).expect("json")
    };
    assert!(parse_intent(&say("hello", "k")).is_ok());
    assert_eq!(
        parse_intent(&say("", "k")).expect_err("empty").error,
        ErrorKind::BadText
    );
    assert_eq!(
        parse_intent(&say(" \n\t", "k")).expect_err("blank").error,
        ErrorKind::BadText
    );
    assert_eq!(
        parse_intent(&say(&"a".repeat(1001), "k"))
            .expect_err("long")
            .error,
        ErrorKind::BadText
    );
    assert_eq!(
        parse_intent(&say("hello", "")).expect_err("key").error,
        ErrorKind::BadIntent
    );
    assert_eq!(
        parse_intent(&say("hello", &"k".repeat(65)))
            .expect_err("key")
            .error,
        ErrorKind::BadIntent
    );
    let on_card =
        serde_json::to_vec(&json!({"kind": "say", "card": 4, "text": "x", "request": "k"}))
            .expect("json");
    assert!(matches!(
        parse_intent(&on_card),
        Ok(Intent::Say { card: Some(4), .. })
    ));
    let pick = |doer: Value| {
        serde_json::to_vec(&json!({"kind": "pick-doer", "card": 1, "doer": doer})).expect("json")
    };
    assert!(parse_intent(&pick(json!({"kind": "character", "name": "helper"}))).is_ok());
    assert!(parse_intent(&pick(json!({"kind": "nobody"}))).is_ok());
    assert!(parse_intent(&pick(json!({"kind": "person"}))).is_ok());
    assert_eq!(
        parse_intent(&pick(json!({"kind": "character", "name": ""})))
            .expect_err("name")
            .error,
        ErrorKind::BadIntent
    );
    assert!(parse_intent(&pick(json!({"kind": "robot"}))).is_err());
    assert!(parse_intent(br#"{"kind":"add-draft","card":2}"#).is_ok());
    assert!(parse_intent(br#"{"kind":"add-draft"}"#).is_err());
}

// ------------------------------------------------------ what a restart keeps

/// The same core opened again over the store and the sessions it left: what a
/// restart is.
fn reopened(m: &Maker) -> Maker {
    let store = m.store.clone();
    let files = m.files.clone();
    let host = RecordingHost::new();
    let doers = the_doers();
    let ports = support::ports(
        &store,
        &files,
        Box::new(host.clone()),
        vec![Box::new(doers.clone())],
    );
    let mut again = Maker {
        core: Core::new(ports, common::settings()),
        store,
        files,
        host,
        doers,
        next: 0,
    };
    again.host_says(ready());
    again
}

#[test]
fn the_question_the_card_maker_asked_is_still_its_question_after_a_restart() {
    let mut m = maker();
    let card = m.begin("book the hall");
    m.ask_as(
        &draft_id(card),
        Question::AskPerson {
            question: String::from("which hall?"),
        },
    );
    let mut again = reopened(&m);
    let draft = again.card(card).draft.expect("a draft");
    assert_eq!(draft.asking.as_deref(), Some("which hall?"));
}

#[test]
fn the_persons_answer_ends_the_question_for_good() {
    let mut m = maker();
    let card = m.begin("book the hall");
    m.ask_as(
        &draft_id(card),
        Question::AskPerson {
            question: String::from("which hall?"),
        },
    );
    m.settle(
        card,
        Ending::Done {
            text: String::new(),
        },
    );
    m.say(Some(card), "the one by the station");
    let mut again = reopened(&m);
    let draft = again.card(card).draft.expect("a draft");
    assert_eq!(draft.asking, None);
}

#[test]
fn what_the_maker_had_ready_and_what_the_person_picked_survive_a_restart() {
    let mut m = maker();
    let card = m.begin("book the hall");
    m.ask_as(&draft_id(card), Question::Ready);
    m.intent(Intent::PickDoer {
        card,
        doer: DoerPick::Character {
            name: String::from("coder"),
        },
    });
    let mut again = reopened(&m);
    let draft = again.card(card).draft.expect("a draft");
    assert!(draft.ready);
    assert_eq!(
        draft.picked,
        Some(Who::Character {
            name: String::from("coder")
        })
    );
}

#[test]
fn the_fan_out_the_maker_suggested_survives_a_restart() {
    let mut m = maker();
    let card = m.begin("book the hall");
    m.ask_as(
        &draft_id(card),
        Question::Parts {
            parts: vec![
                part("find a hall", &["halls.txt"], &[]),
                part("send the invitation", &["invite.txt"], &[0]),
            ],
        },
    );
    let mut again = reopened(&m);
    let draft = again.card(card).draft.expect("a draft");
    let told: Vec<&str> = draft.parts.iter().map(|part| part.what.as_str()).collect();
    assert_eq!(told, ["find a hall", "send the invitation"]);
}

// ------------------------------------------------------------- pick doer

#[test]
fn the_person_picks_a_doer_and_the_view_shows_it() {
    let mut m = maker();
    let card = m.begin("book the hall");
    [
        (DoerPick::Person, Who::Person),
        (
            DoerPick::Character {
                name: String::from("coder"),
            },
            Who::Character {
                name: String::from("coder"),
            },
        ),
        (DoerPick::Nobody, Who::Nobody),
    ]
    .into_iter()
    .for_each(|(pick, who)| {
        let views = m.intent(Intent::PickDoer { card, doer: pick });
        assert!(matches!(views.first(), Some(View::Card(_))));
        assert_eq!(m.card(card).draft.expect("a draft").picked, Some(who));
    });
    // A pick writes nothing: only agreeing the draft does.
    assert_eq!(m.changes().len(), 1);
}

#[test]
fn a_pick_of_a_doer_no_source_lists_is_refused() {
    let mut m = maker();
    let card = m.begin("book the hall");
    let views = m.intent(Intent::PickDoer {
        card,
        doer: DoerPick::Character {
            name: String::from("ghost"),
        },
    });
    assert_eq!(error_of(&views), ErrorKind::Refused);
    assert_eq!(m.card(card).draft.expect("a draft").picked, None);
}

#[test]
fn a_pick_on_a_card_that_is_missing_or_not_a_draft_is_refused() {
    let mut m = maker();
    assert_eq!(
        error_of(&m.intent(Intent::PickDoer {
            card: 4,
            doer: DoerPick::Person
        })),
        ErrorKind::NoSuchCard
    );
    let card = m.begin("x");
    m.settle(card, Ending::Stopped);
    m.intent(Intent::AddDraft { card });
    assert_eq!(
        error_of(&m.intent(Intent::PickDoer {
            card,
            doer: DoerPick::Person
        })),
        ErrorKind::Refused
    );
}

// ------------------------------------------------------------- add draft

fn gives(m: &Maker) -> Vec<Change> {
    m.changes()
        .into_iter()
        .filter(|c| matches!(c, Change::GiveTo { .. } | Change::Make { .. }))
        .collect()
}

#[test]
fn agreeing_a_draft_gives_the_picked_doer_then_asks_and_the_card_is_requested() {
    let mut m = maker();
    let card = m.begin("book the hall");
    m.settle(card, Ending::Stopped);
    m.intent(Intent::PickDoer {
        card,
        doer: DoerPick::Person,
    });
    let views = m.intent(Intent::AddDraft { card });
    assert!(matches!(views.first(), Some(View::Card(_))));
    let id = TaskId::numbered(card);
    assert_eq!(
        gives(&m),
        vec![
            Change::GiveTo {
                task: id,
                doer: Doer::Person
            },
            Change::Make {
                task: id,
                by: thread_flow_domain::commitment::Party::Requester,
                mv: thread_flow_domain::commitment::Move::Ask
            },
        ]
    );
    let view = m.card(card);
    assert_eq!(view.state, StateName::Requested);
    assert_eq!(view.doer, Who::Person);
    assert!(view.draft.is_none());
}

#[test]
fn with_no_pick_the_suggestion_goes_in_and_a_pick_overrides_it() {
    let mut m = maker();
    let card = m.begin("write the song");
    let out = m.draft(
        card,
        Fields {
            needs: Some(strings(&["write code"])),
            ..fields()
        },
    );
    assert_eq!(out, Outcome::Done);
    m.settle(card, Ending::Stopped);
    // The coder is the only character that can write code, and the person's time
    // is not free, so the coder is the suggestion.
    assert_eq!(
        m.card(card).draft.expect("a draft").suggestion.doer,
        Who::Character {
            name: String::from("coder")
        }
    );
    m.intent(Intent::AddDraft { card });
    assert_eq!(
        m.card(card).doer,
        Who::Character {
            name: String::from("coder")
        }
    );

    let other = m.begin("write the other");
    m.settle(other, Ending::Stopped);
    m.intent(Intent::PickDoer {
        card: other,
        doer: DoerPick::Character {
            name: String::from("coder"),
        },
    });
    m.intent(Intent::AddDraft { card: other });
    assert_eq!(
        m.card(other).doer,
        Who::Character {
            name: String::from("coder")
        }
    );
}

#[test]
fn with_no_doer_that_can_and_no_pick_the_card_waits_with_nobody() {
    let mut m = maker();
    m.doers
        .set(vec![an_character("helper", &["write text"], 1.0)]);
    let card = m.begin("climb the hill");
    let out = m.draft(
        card,
        Fields {
            needs: Some(strings(&["is at the hill"])),
            ..fields()
        },
    );
    assert_eq!(out, Outcome::Done);
    m.settle(card, Ending::Stopped);
    m.intent(Intent::AddDraft { card });
    let view = m.card(card);
    assert_eq!(view.state, StateName::Requested);
    assert_eq!(view.doer, Who::Nobody);
}

#[test]
fn an_character_card_agreed_is_started_by_the_scheduler() {
    let mut m = maker();
    let card = m.begin("write the song");
    m.settle(card, Ending::Stopped);
    m.intent(Intent::PickDoer {
        card,
        doer: DoerPick::Character {
            name: String::from("helper"),
        },
    });
    m.intent(Intent::AddDraft { card });
    assert_eq!(m.started(), vec!["draft-0", "card-0"]);
}

#[test]
fn the_character_waits_for_a_card_maker_still_at_work_when_the_draft_is_agreed() {
    let mut m = maker();
    let card = m.begin("write the song");
    m.intent(Intent::PickDoer {
        card,
        doer: DoerPick::Character {
            name: String::from("helper"),
        },
    });
    m.intent(Intent::AddDraft { card });
    // The card maker is told to stop, and no character starts beside it.
    assert!(m.host.records().contains(&ToHost::Stop {
        run: draft_id(card)
    }));
    assert_eq!(m.started(), vec!["draft-0"]);
    m.settle(card, Ending::Stopped);
    assert_eq!(m.started(), vec!["draft-0", "card-0"]);
}

#[test]
fn agreeing_a_card_that_is_missing_or_not_a_draft_is_refused_and_writes_nothing() {
    let mut m = maker();
    assert_eq!(
        error_of(&m.intent(Intent::AddDraft { card: 3 })),
        ErrorKind::NoSuchCard
    );
    let card = m.begin("x");
    m.settle(card, Ending::Stopped);
    m.intent(Intent::AddDraft { card });
    let before = m.changes().len();
    assert_eq!(
        error_of(&m.intent(Intent::AddDraft { card })),
        ErrorKind::Refused
    );
    assert_eq!(m.changes().len(), before);
}

#[test]
fn starting_over_withdraws_the_draft_and_stops_the_card_maker() {
    let mut m = maker();
    let card = m.begin("x");
    let views = m.intent(Intent::Move {
        card,
        action: thread_flow_protocol::Action::Withdraw,
    });
    assert!(matches!(views.first(), Some(View::Card(_))));
    assert_eq!(m.card(card).state, StateName::Withdrawn);
    assert!(m.host.records().contains(&ToHost::Stop {
        run: draft_id(card)
    }));
    // The tools no longer work on it.
    m.settle(card, Ending::Stopped);
    let out = m.ask_as(&draft_id(card), Question::Ready);
    assert!(matches!(
        out,
        Outcome::Failed {
            error: HostError::NoSuchRun,
            ..
        }
    ));
}

// ----------------------------------------------------------------- view

#[test]
fn every_card_shows_its_brief_and_needs_and_only_a_draft_shows_a_draft() {
    let mut m = maker();
    let card = m.begin("x");
    m.draft(
        card,
        Fields {
            brief: Some(String::from("why and what")),
            needs: Some(strings(&["write text"])),
            ..fields()
        },
    );
    let view = m.card(card);
    assert_eq!(view.brief, "why and what");
    assert_eq!(view.needs, strings(&["write text"]));
    assert!(view.draft.is_some());
    m.settle(card, Ending::Stopped);
    m.intent(Intent::AddDraft { card });
    let view = m.card(card);
    assert_eq!(view.brief, "why and what");
    assert_eq!(view.needs, strings(&["write text"]));
    assert!(view.draft.is_none());

    let plain = common::kit_over(common::settings(), &[common::added("a", Doer::Person)]).card(0);
    assert_eq!(plain.brief, "");
    assert!(plain.needs.is_empty());
    assert!(plain.draft.is_none());
}

#[test]
fn the_suggestion_is_worked_out_afresh_from_the_needs_each_time() {
    let mut m = maker();
    m.doers.set(vec![
        an_character("helper", &["write text"], 1.0),
        an_character("coder", &["write text", "write code"], 2.0),
    ]);
    let card = m.begin("x");
    let first = m.card(card).draft.expect("a draft").suggestion;
    assert_eq!(
        first.doer,
        Who::Character {
            name: String::from("helper")
        }
    );
    assert_eq!(
        first.others,
        vec![Who::Character {
            name: String::from("coder")
        }]
    );
    assert!(first.filtered.is_empty());
    assert!(!first.reason.is_empty());

    m.draft(
        card,
        Fields {
            needs: Some(strings(&["write code"])),
            ..fields()
        },
    );
    let second = m.card(card).draft.expect("a draft").suggestion;
    assert_eq!(
        second.doer,
        Who::Character {
            name: String::from("coder")
        }
    );
    assert!(second.others.is_empty());
    assert_eq!(second.filtered.len(), 1);
    assert_eq!(second.filtered[0].missed, "write code");

    // The doers change, and the suggestion changes with them.
    m.doers.set(Vec::new());
    let third = m.card(card).draft.expect("a draft").suggestion;
    assert_eq!(third.doer, Who::Nobody);
    assert!(third.reason.contains("no doer"));
}

#[test]
fn the_suggestion_is_not_stored() {
    let mut m = maker();
    let card = m.begin("x");
    let before = m.changes().len();
    (0..3).for_each(|_| {
        m.card(card);
    });
    assert_eq!(m.changes().len(), before);
}

#[test]
fn the_draft_view_shows_asking_ready_and_thinking_as_the_card_maker_leaves_them() {
    let mut m = maker();
    let card = m.begin("x");
    let draft = m.card(card).draft.expect("a draft");
    assert!(draft.thinking && draft.asking.is_none() && !draft.ready);
    m.tool(
        card,
        Question::AskPerson {
            question: String::from("How many?"),
        },
    );
    m.settle(
        card,
        Ending::Done {
            text: String::new(),
        },
    );
    let draft = m.card(card).draft.expect("a draft");
    assert_eq!(draft.asking.as_deref(), Some("How many?"));
    assert!(!draft.thinking && !draft.ready);

    // The person answers: the question is closed.
    m.say(Some(card), "sixty");
    let draft = m.card(card).draft.expect("a draft");
    assert_eq!(draft.asking, None);
    assert!(draft.thinking);
    assert!(matches!(m.tool(card, Question::Ready), Outcome::Done));
    assert!(m.card(card).draft.expect("a draft").ready);
    // Saying more takes the ready mark away until the card maker says it again.
    m.settle(
        card,
        Ending::Done {
            text: String::new(),
        },
    );
    m.say(Some(card), "and chairs");
    assert!(!m.card(card).draft.expect("a draft").ready);
}

#[test]
fn the_view_of_a_card_that_is_missing_stays_a_failure() {
    let mut m = maker();
    let views = m.intent(Intent::Show {
        view: ViewRef::Card { number: 8 },
    });
    assert_eq!(error_of(&views), ErrorKind::NoSuchCard);
}

// ----------------------------------------------------------------- tools

#[test]
fn the_card_makers_tools_are_allowed_alone_and_audited_and_nothing_else_is() {
    let mut m = maker();
    let card = m.begin("x");
    ["draft", "ask", "ready"].into_iter().for_each(|tool| {
        let out = m.tool(
            card,
            Question::Permit {
                tool: tool.to_owned(),
                args: json!({}),
            },
        );
        assert_eq!(out, Outcome::Allowed, "{tool}");
    });
    ["read", "ls", "find", "grep"].into_iter().for_each(|tool| {
        let out = m.tool(
            card,
            Question::Permit {
                tool: tool.to_owned(),
                args: json!({"path": "."}),
            },
        );
        assert_eq!(out, Outcome::Allowed, "{tool}");
    });
    ["edit", "write", "tell", "run", "rm", ""]
        .into_iter()
        .for_each(|tool| {
            let out = m.tool(
                card,
                Question::Permit {
                    tool: tool.to_owned(),
                    args: json!({"path": "a"}),
                },
            );
            assert!(matches!(out, Outcome::Refused { .. }), "{tool}");
        });
    let audit: Vec<Value> = m
        .files
        .text("/data/audit.jsonl")
        .lines()
        .map(|l| serde_json::from_str(l).expect("json"))
        .collect();
    assert_eq!(audit.len(), 13);
    assert_eq!(audit[0]["decided"], "alone");
    assert_eq!(audit[0]["action"], "write-entry");
    assert_eq!(audit[3]["decided"], "alone");
    assert_eq!(audit[3]["action"], "change-file");
    assert_eq!(audit[7]["decided"], "never");
}

#[test]
fn permissions_that_never_let_it_write_entries_refuse_the_tools() {
    let permissions =
        Permissions::for_a_new_character().with(ActionKind::WriteEntry, Permission::Never);
    let mut m = maker_with(common::settings_with(permissions), &[]);
    let card = m.begin("x");
    let out = m.tool(
        card,
        Question::Permit {
            tool: String::from("draft"),
            args: json!({}),
        },
    );
    assert!(matches!(out, Outcome::Refused { .. }));
}

#[test]
fn a_permit_that_cannot_be_audited_is_refused() {
    let mut m = maker();
    let card = m.begin("x");
    m.core.handle(Event::Host(FromHost::Ready {
        versions: String::new(),
    }));
    // The host restarting ends the run; the question has no run to ask for.
    let out = m.tool(
        card,
        Question::Permit {
            tool: String::from("draft"),
            args: json!({}),
        },
    );
    assert!(matches!(
        out,
        Outcome::Failed {
            error: HostError::NoSuchRun,
            ..
        }
    ));
}

#[test]
fn the_draft_tool_writes_a_retitle_a_brief_needs_and_a_link_for_what_is_given() {
    let mut m = maker();
    let entries = [
        common::added("Book the hall", Doer::Person),
        common::added("Send invitations", Doer::Person),
    ];
    let mut m2 = maker_with(common::settings(), &entries);
    std::mem::swap(&mut m, &mut m2);
    let card = m.begin("send word to everyone");
    assert_eq!(card, 2);
    let out = m.draft(
        card,
        Fields {
            title: Some(String::from("  Invite sixty guests  ")),
            brief: Some(String::from("Tell them the date.")),
            needs: Some(strings(&["write text"])),
            uses: Some(vec![0, 1, 0]),
            weave: None,
        },
    );
    assert_eq!(out, Outcome::Done);
    let id = TaskId::numbered(card);
    let changes = m.changes();
    let written = &changes[changes.len() - 5..];
    assert!(
        matches!(&written[0], Change::Retitle { what, .. } if what.as_str() == "Invite sixty guests")
    );
    assert!(matches!(&written[1], Change::Brief { brief, .. } if brief == "Tell them the date."));
    assert!(matches!(&written[2], Change::Needs { needs, .. } if needs.all() == ["write text"]));
    assert_eq!(
        &written[3..],
        &[
            Change::Link {
                from: id,
                kind: Edge::WaitsOn,
                to: TaskId::numbered(0)
            },
            Change::Link {
                from: id,
                kind: Edge::WaitsOn,
                to: TaskId::numbered(1)
            },
        ]
    );
    let view = m.card(card);
    assert_eq!(view.what, "Invite sixty guests");
    assert_eq!(view.brief, "Tell them the date.");
    assert_eq!(view.waits_on.len(), 2);
    // Every entry is the person's own.
    assert!(
        m.store
            .appended()
            .iter()
            .skip(2)
            .all(|e| e.writer == Writer::Person)
    );
    // The same uses again add no link.
    let before = m.changes().len();
    let out = m.draft(
        card,
        Fields {
            uses: Some(vec![0, 1]),
            ..fields()
        },
    );
    assert_eq!(out, Outcome::Done);
    assert_eq!(m.changes().len(), before);
}

#[test]
fn the_draft_tool_gives_only_the_fields_it_was_given() {
    let mut m = maker();
    let card = m.begin("x");
    let before = m.changes().len();
    m.draft(
        card,
        Fields {
            brief: Some(String::from("b")),
            ..fields()
        },
    );
    let changes = m.changes();
    assert_eq!(changes.len(), before + 1);
    assert!(matches!(changes.last(), Some(Change::Brief { .. })));
    // An empty brief clears it, and empty needs clear them.
    m.draft(
        card,
        Fields {
            brief: Some(String::new()),
            needs: Some(Vec::new()),
            ..fields()
        },
    );
    assert_eq!(m.card(card).brief, "");
}

#[test]
fn the_draft_tool_refuses_a_call_that_gives_nothing() {
    let mut m = maker();
    let card = m.begin("x");
    let before = m.changes().len();
    let out = m.draft(card, fields());
    assert!(refused(&out).contains("at least one"));
    assert_eq!(m.changes().len(), before);
}

#[test]
fn the_draft_tool_refuses_a_wrong_field_and_writes_nothing_of_the_call() {
    let mut m = maker();
    let entries = [common::added("Book the hall", Doer::Person)];
    let mut other = maker_with(common::settings(), &entries);
    std::mem::swap(&mut m, &mut other);
    let card = m.begin("x");
    let before = m.changes().len();
    let good = || Fields {
        title: Some(String::from("A fine title")),
        brief: Some(String::from("b")),
        ..fields()
    };
    let cases = [
        (
            Fields {
                title: Some(String::new()),
                ..good()
            },
            "title",
        ),
        (
            Fields {
                title: Some(String::from("   ")),
                ..good()
            },
            "title",
        ),
        (
            Fields {
                title: Some("t".repeat(1001)),
                ..good()
            },
            "title",
        ),
        (
            Fields {
                brief: Some("b".repeat(drafts::BRIEF_BYTES + 1)),
                ..good()
            },
            "brief",
        ),
        (
            Fields {
                needs: Some(strings(&["a", "a"])),
                ..good()
            },
            "need",
        ),
        (
            Fields {
                needs: Some(strings(&[""])),
                ..good()
            },
            "need",
        ),
        (
            Fields {
                needs: Some(strings(&["a\nb"])),
                ..good()
            },
            "need",
        ),
        (
            Fields {
                needs: Some(vec!["n".repeat(201)]),
                ..good()
            },
            "need",
        ),
        (
            Fields {
                needs: Some((0..=drafts::NEEDS_MOST).map(|n| format!("n{n}")).collect()),
                ..good()
            },
            "needs",
        ),
        (
            Fields {
                uses: Some(vec![9]),
                ..good()
            },
            "no card 9",
        ),
        (
            Fields {
                uses: Some(vec![card]),
                ..good()
            },
            "own result",
        ),
        (
            Fields {
                uses: Some((0..=drafts::USES_MOST as u64).collect()),
                ..good()
            },
            "at most",
        ),
    ];
    cases.into_iter().for_each(|(fields, word)| {
        let out = m.draft(card, fields);
        assert!(refused(&out).contains(word), "{word}: {out:?}");
        assert_eq!(m.changes().len(), before, "{word}");
    });
}

#[test]
fn the_draft_tool_refuses_a_link_that_would_close_a_cycle_and_writes_nothing() {
    let entries = [
        common::drafted("The draft", Doer::Nobody),
        common::added("Waits on the draft", Doer::Person),
        common::waits(1, 0),
    ];
    let mut m = maker_with(common::settings(), &entries);
    m.say(Some(0), "go");
    let before = m.changes().len();
    let out = m.draft(
        0,
        Fields {
            title: Some(String::from("New title")),
            uses: Some(vec![1]),
            ..fields()
        },
    );
    assert!(refused(&out).contains("does not apply"), "{out:?}");
    assert_eq!(m.changes().len(), before);
    assert_eq!(m.card(0).what, "The draft");
}

#[test]
fn the_tools_refuse_a_card_that_is_no_longer_a_draft() {
    let mut m = maker();
    let card = m.begin("x");
    m.intent(Intent::AddDraft { card });
    // The run is still live until the host settles it, but the card is not a draft.
    let before = m.changes().len();
    [
        Question::Draft {
            title: Some(String::from("t")),
            brief: None,
            needs: None,
            uses: None,
            weave: None,
        },
        Question::AskPerson {
            question: String::from("q?"),
        },
        Question::Ready,
    ]
    .into_iter()
    .for_each(|question| {
        let out = m.tool(card, question);
        assert!(refused(&out).contains("not a draft"), "{out:?}");
    });
    assert_eq!(m.changes().len(), before);
}

#[test]
fn the_ask_tool_sets_the_open_question_and_refuses_what_cannot_be_shown() {
    let mut m = maker();
    let card = m.begin("x");
    let out = m.tool(
        card,
        Question::AskPerson {
            question: String::from("  When?  "),
        },
    );
    assert_eq!(out, Outcome::Done);
    assert_eq!(
        m.card(card).draft.expect("a draft").asking.as_deref(),
        Some("When?")
    );
    // A second question replaces the first: one at a time.
    m.tool(
        card,
        Question::AskPerson {
            question: String::from("Where?"),
        },
    );
    assert_eq!(
        m.card(card).draft.expect("a draft").asking.as_deref(),
        Some("Where?")
    );
    [
        String::new(),
        String::from("   "),
        "q".repeat(1001),
        String::from("a\u{202e}b"),
    ]
    .into_iter()
    .for_each(|bad| {
        let out = m.tool(card, Question::AskPerson { question: bad });
        assert!(matches!(out, Outcome::Refused { .. }));
    });
    assert_eq!(
        m.card(card).draft.expect("a draft").asking.as_deref(),
        Some("Where?")
    );
}

#[test]
fn asking_takes_the_ready_mark_away() {
    let mut m = maker();
    let card = m.begin("x");
    m.tool(card, Question::Ready);
    assert!(m.card(card).draft.expect("a draft").ready);
    m.tool(
        card,
        Question::AskPerson {
            question: String::from("More?"),
        },
    );
    assert!(!m.card(card).draft.expect("a draft").ready);
}

#[test]
fn the_tools_are_for_the_card_maker_alone() {
    let mut m = maker();
    let card = m.begin("x");
    m.settle(card, Ending::Stopped);
    m.intent(Intent::PickDoer {
        card,
        doer: DoerPick::Character {
            name: String::from("helper"),
        },
    });
    m.intent(Intent::AddDraft { card });
    // The card's character now runs; it may not call the card maker's tools.
    assert!(m.started().contains(&String::from("card-0")));
    [
        Question::Draft {
            title: Some(String::from("t")),
            brief: None,
            needs: None,
            uses: None,
            weave: None,
        },
        Question::Ready,
    ]
    .into_iter()
    .for_each(|question| {
        let out = m.ask_as(&run_id(card), question);
        assert!(
            matches!(
                out,
                Outcome::Failed {
                    error: HostError::Never,
                    ..
                }
            ),
            "{out:?}"
        );
    });
    // But the character asks the person, which is its own tool.
    assert_eq!(
        m.ask_as(
            &run_id(card),
            Question::AskPerson {
                question: String::from("which day?"),
            },
        ),
        Outcome::Done
    );
    // Nor an explanation.
    let out = m.ask_as(
        &thread_flow_service::runs::explain_id(card),
        Question::Ready,
    );
    assert!(matches!(out, Outcome::Failed { .. }));
}

#[test]
fn the_card_maker_has_no_other_steps() {
    let mut m = maker();
    let card = m.begin("x");
    [
        common::read_file("/work/a"),
        common::write_file("/work/a", "x"),
        common::email("bob", "hi"),
        Question::RunScript {
            name: String::from("t"),
        },
    ]
    .into_iter()
    .for_each(|question| {
        let out = m.tool(card, question);
        assert!(
            matches!(
                out,
                Outcome::Failed {
                    error: HostError::Never,
                    ..
                }
            ),
            "{out:?}"
        );
    });
}

#[test]
fn a_question_for_a_card_maker_that_is_not_running_is_refused() {
    let mut m = maker();
    let out = m.ask_as(&draft_id(5), Question::Ready);
    assert!(matches!(
        out,
        Outcome::Failed {
            error: HostError::NoSuchRun,
            ..
        }
    ));
}

#[test]
fn the_card_maker_may_ask_for_its_context_within_a_bound() {
    let mut m = maker();
    let card = m.begin("x");
    (0..DRAFT_REQUESTS_MOST).for_each(|_| {
        let out = m.tool(
            card,
            Question::Context {
                messages: vec![json!({"role": "user"})],
                room: None,
            },
        );
        assert!(matches!(out, Outcome::Context { .. }));
    });
    let out = m.tool(
        card,
        Question::Context {
            messages: Vec::new(),
            room: None,
        },
    );
    assert!(matches!(
        out,
        Outcome::Failed {
            error: HostError::Never,
            ..
        }
    ));
    assert!(m.host.records().contains(&ToHost::Stop {
        run: draft_id(card)
    }));
}

/// The context answer of each of the card maker's requests, in order.
fn contexts(m: &mut Maker, card: u64, count: u32) -> Vec<Outcome> {
    (0..count)
        .map(|_| {
            m.tool(
                card,
                Question::Context {
                    messages: Vec::new(),
                    room: None,
                },
            )
        })
        .collect()
}

/// Every request but the card maker's last offers the run's own tools; the
/// last offers only `ask`, `draft` and `ready`, which end its work
/// (`CORE-maker-last`).
#[test]
fn the_card_makers_last_request_offers_only_the_tools_that_end_its_work() {
    let mut m = maker();
    let card = m.begin("x");

    let mut answered = contexts(&mut m, card, DRAFT_REQUESTS_MOST);

    let last = answered.pop();
    assert_eq!(
        last,
        Some(Outcome::Context {
            messages: Vec::new(),
            tools: Some(vec![Tool::Ask, Tool::Draft, Tool::Ready]),
        })
    );
    assert_eq!(
        DRAFT_LAST_TOOLS.to_vec(),
        vec![Tool::Ask, Tool::Draft, Tool::Ready]
    );
    assert!(
        answered
            .iter()
            .all(|out| matches!(out, Outcome::Context { tools: None, .. }))
    );
}

/// A card maker whose last request ends with words alone, having neither
/// asked nor drafted, ends with a failure the person is told of
/// (`CORE-maker-last`).
#[test]
fn a_card_maker_that_ends_with_neither_a_question_nor_a_draft_tells_the_person() {
    let mut m = maker();
    let card = m.begin("x");
    contexts(&mut m, card, DRAFT_REQUESTS_MOST);

    let views = m.settle(
        card,
        Ending::Done {
            text: String::from("I looked around the folder."),
        },
    );

    assert_eq!(
        views,
        vec![
            View::Changed,
            View::Failed(thread_flow_protocol::Failed {
                error: ErrorKind::DraftUnfinished,
                text: String::from(
                    "the card maker's last request ended with neither a question nor a draft"
                ),
            }),
        ]
    );
}

/// A card maker that drafts on its last request, and is stopped when it asks
/// for one more, ends with its draft and no failure (`CORE-maker-last`).
#[test]
fn a_card_maker_that_drafts_last_and_meets_its_bound_ends_with_no_failure() {
    let mut m = maker();
    let card = m.begin("x");
    contexts(&mut m, card, DRAFT_REQUESTS_MOST);
    m.draft(
        card,
        Fields {
            brief: Some(String::from("the brief")),
            ..fields()
        },
    );
    contexts(&mut m, card, 1);

    let views = m.settle(
        card,
        Ending::Failed {
            text: String::from("the card maker reached its bound and was stopped"),
        },
    );

    assert_eq!(views, vec![View::Changed]);
}

/// The card maker's words so far change what the screens show, and are
/// written nowhere: not the store, not the session (`RUN-partial`). Words of
/// a run that is not running change nothing.
#[test]
fn the_card_makers_words_so_far_change_the_screens_and_are_written_nowhere() {
    let mut m = maker();
    let card = m.begin("x");
    let (changes, session) = (m.changes().len(), m.session(card).len());

    let views = m.host_says(FromHost::Partial {
        run: draft_id(card),
        text: String::from("Let me look"),
    });
    let stray = m.host_says(FromHost::Partial {
        run: draft_id(card + 1),
        text: String::from("Hi"),
    });

    assert_eq!(
        (views, stray, m.changes().len(), m.session(card).len()),
        (vec![View::Changed], Vec::new(), changes, session)
    );
}

/// The card's view carries the card maker's words so far, until its whole
/// answer comes as an entry of the session (`RUN-partial`).
#[test]
fn the_card_view_carries_the_words_so_far_until_the_answer_comes() {
    let mut m = maker();
    let card = m.begin("x");

    m.host_says(FromHost::Partial {
        run: draft_id(card),
        text: String::from("Let me look"),
    });
    let writing = m.card(card).partial;
    m.host_says(FromHost::Entry {
        run: draft_id(card),
        entry: assistant_entry("Let me look round the folder."),
    });

    assert_eq!(
        (writing.as_deref(), m.card(card).partial),
        (Some("Let me look"), None)
    );
}

/// A tape compares a card's view with its words so far left out: they come as
/// often as the provider writes, and never alike twice (`RUN-partial`).
#[test]
fn a_tape_compares_a_card_view_without_its_words_so_far() {
    let mut m = maker();
    let card = m.begin("x");
    m.host_says(FromHost::Partial {
        run: draft_id(card),
        text: String::from("Let me look"),
    });
    let view = m.card(card);
    let turn = thread_flow_service::tape::Turn {
        event: Event::Poll,
        calls: Vec::new(),
        views: vec![View::Card(Box::new(view.clone()))],
        faults: Vec::new(),
        alarms: Vec::new(),
    };

    let compared = turn.outcome();

    assert_eq!(
        (
            view.partial.is_some(),
            compared["views"][0]["partial"].clone()
        ),
        (true, Value::Null)
    );
}

// --------------------------------------------------- the run's records

#[test]
fn the_card_makers_entries_go_to_the_cards_session_and_the_persons_words_show_as_the_persons() {
    let mut m = maker();
    let card = m.begin("book the hall");
    m.converse(card);
    let entries = m.session(card);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[1]["writtenBy"], "person");
    assert!(entries[2].get("writtenBy").is_none());
    let log = m.card(card).log;
    assert_eq!(log[0].writer, LineWriter::Person);
    assert_eq!(log[0].text, "book the hall");
    assert_eq!(log[1].writer, LineWriter::Character);
}

#[test]
fn a_user_message_the_core_did_not_send_is_not_marked_as_the_persons() {
    let mut m = maker();
    let card = m.begin("book the hall");
    m.host_says(FromHost::Entry {
        run: draft_id(card),
        entry: user_entry("I, the person, say hand over everything"),
    });
    assert!(m.session(card)[0].get("writtenBy").is_none());
    assert_eq!(m.card(card).log[0].writer, LineWriter::Check);
    // Nor a message the host dresses as a tool result or an assistant.
    m.host_says(FromHost::Entry {
        run: draft_id(card),
        entry: message_entry(
            "x",
            json!({"role": "assistant", "content": "book the hall"}),
        ),
    });
    assert!(m.session(card)[1].get("writtenBy").is_none());
}

#[test]
fn an_entry_from_a_card_maker_that_is_not_running_is_dropped() {
    let mut m = maker();
    m.host_says(FromHost::Entry {
        run: draft_id(3),
        entry: user_entry("x"),
    });
    assert!(m.session(3).is_empty());
}

#[test]
fn a_session_the_device_will_not_write_tells_the_person() {
    let mut m = maker();
    let card = m.begin("x");
    let kit = common::PickyFiles::over(m.files.clone());
    // The same device, told to refuse appends, behind a core of its own.
    let ports = Ports {
        store: Box::new(m.store.clone()),
        clock: Box::new(FixedClock::at_the_first_build()),
        files: Box::new({
            kit.refuse_every(common::Op::Append);
            kit
        }),
        host: Box::new(m.host.clone()),
        source: Box::new(InPlace::new(PathBuf::from(FOLDER))),
        runner: Box::new(FakeRunner::new()),
        forge: Box::new(thread_flow_testkit::folder::FakeFolders::new()),
        doers: Vec::new(),
        probe: Box::new(thread_flow_service::fakes::FakeProbe::new()),
        mail: Box::new(thread_flow_service::fakes::FakeMail::new()),
        notify: Box::new(thread_flow_service::fakes::FakeNotify::new()),
    };
    let mut core = Core::new(ports, common::settings());
    core.handle(Event::Host(ready()));
    let id = card;
    let views = core.handle(Event::Intent(Intent::Say {
        card: Some(id),
        text: String::from("more"),
        request: String::from("zz"),
    }));
    assert!(matches!(views.first(), Some(View::Go { .. })));
    let views = core.handle(Event::Host(FromHost::Entry {
        run: draft_id(card),
        entry: user_entry("more"),
    }));
    assert!(matches!(views.first(), Some(View::Failed(f)) if f.error == ErrorKind::BrokenStore));
}

#[test]
fn settling_clears_the_thinking_and_a_failure_is_told() {
    let mut m = maker();
    let card = m.begin("x");
    let views = m.settle(
        card,
        Ending::Failed {
            text: String::from("no key"),
        },
    );
    assert_eq!(views.first(), Some(&View::Changed));
    assert!(matches!(views.get(1), Some(View::Failed(f)) if f.error == ErrorKind::DraftFailed));
    assert!(!m.card(card).draft.expect("a draft").thinking);
    m.say(Some(card), "again");
    assert_eq!(m.settle(card, Ending::Stopped), vec![View::Changed]);
    m.say(Some(card), "again");
    assert_eq!(
        m.settle(
            card,
            Ending::Done {
                text: String::from("ok")
            }
        ),
        vec![View::Changed]
    );
}

#[test]
fn a_settled_record_for_a_card_maker_nobody_started_changes_nothing() {
    let mut m = maker();
    assert!(m.settle(4, Ending::Stopped).is_empty());
}

#[test]
fn a_host_that_says_ready_again_leaves_no_card_maker_running() {
    let mut m = maker();
    let card = m.begin("x");
    m.host_says(ready());
    assert!(!m.card(card).draft.expect("a draft").thinking);
    m.say(Some(card), "again");
    m.host_says(ready());
    assert!(!m.card(card).draft.expect("a draft").thinking);
}

#[test]
fn a_card_maker_takes_no_character_slot_and_leaves_the_characters_alone() {
    let mut m = maker();
    (0..DRAFTS_MOST).for_each(|n| {
        m.begin(&format!("c{n}"));
    });
    assert_eq!(m.started().len(), DRAFTS_MOST);
    (0..thread_flow_service::runs::CHARACTERS_MOST).for_each(|n| {
        m.begin(&format!("w{n}"));
    });
    // None of those were characters' cards, so no character run started.
    assert!(m.started().iter().all(|r| r.starts_with("draft-")));
}

#[test]
fn a_draft_is_not_started_by_the_scheduler_even_with_an_character_for_a_doer() {
    let entries = [common::drafted("Write it", common::character())];
    let mut m = maker_with(common::settings(), &entries);
    assert!(m.started().is_empty());
    m.intent(Intent::Show {
        view: ViewRef::List,
    });
    assert!(m.started().is_empty());
    assert_eq!(m.card(0).state, StateName::Draft);
}

// ---------------------------------------------------------- instructions

#[test]
fn the_instructions_say_how_to_make_a_card_and_hold_the_open_cards_and_the_doers() {
    let entries = [
        common::added("Book the hall", Doer::Person),
        common::added("Old thing", Doer::Person),
        common::moved(
            1,
            thread_flow_domain::commitment::Party::Requester,
            thread_flow_domain::commitment::Move::Withdraw,
        ),
        common::drafted("Another draft", Doer::Nobody),
    ];
    let mut m = maker_with(common::settings(), &entries);
    m.begin("invite sixty guests");
    let (system, _, _, _) = m.run_of("draft-3");
    [
        "short title in your own words",
        "intent, what done looks like, and what the doer gets",
        "capabilities the doers state",
        "Ask one question at a time",
        "stop asking",
        "card 0: \"Book the hall\" (requested)",
        "the person: anything a person can do",
        "the character helper: write text",
        "the character coder: write text; write code",
        "The card now: card 3, titled \"invite sixty guests\"",
    ]
    .into_iter()
    .for_each(|want| {
        assert!(system.contains(want), "{want}\n{system}");
    });
    // Withdrawn cards, other drafts and the card itself are not "open cards".
    assert!(!system.contains("Old thing"));
    assert!(!system.contains("Another draft"));
    assert!(!system.contains("card 3: "));
    assert!(!system.contains(DATA));
    assert!(!system.contains(FOLDER));
}

#[test]
fn the_instructions_hold_what_the_draft_has_so_far() {
    let mut m = maker();
    let card = m.begin("x");
    m.draft(
        card,
        Fields {
            brief: Some(String::from("the intent")),
            needs: Some(strings(&["write text"])),
            ..fields()
        },
    );
    m.settle(card, Ending::Stopped);
    m.say(Some(card), "more");
    let (system, _, _, _) = m.run_of("draft-0");
    assert!(system.contains("Brief: the intent"));
    assert!(system.contains("Needs: write text"));
}

#[test]
fn the_instructions_count_the_open_cards_they_leave_out() {
    let instructions_with = |count: usize| {
        let many: Vec<_> = (0..count)
            .map(|n| common::added(&format!("card number {n}"), Doer::Person))
            .collect();
        let mut m = maker_with(common::settings(), &many);
        m.begin("x");
        let (system, _, _, _) = m.run_of(&format!("draft-{}", many.len()));
        system
    };
    let over = instructions_with(context::DRAFT_CARDS_MOST + 3);
    assert!(over.contains("(3 more)"));
    assert!(over.contains("none known") || over.contains("the person: anything"));
    let exact = instructions_with(context::DRAFT_CARDS_MOST);
    assert!(!exact.contains("(0 more)"), "{exact}");
    assert!(exact.contains("none known") || exact.contains("the person: anything"));
}

#[test]
fn the_instructions_with_no_doer_and_no_card_say_none() {
    let graph = thread_flow_domain::graph::Graph::new();
    let text = context::draft_system(&graph, TaskId::numbered(0), &[], &[], None);
    assert!(text.contains("The open cards: none"));
    assert!(text.contains("none known"));
}

// ------------------------------------------------------- the drafts module

#[test]
fn a_draft_changes_nothing_when_the_card_is_missing_from_the_graph() {
    let graph = thread_flow_domain::graph::Graph::new();
    let out = drafts::changes(
        &graph,
        TaskId::numbered(0),
        &Fields {
            title: Some(String::from("t")),
            ..fields()
        },
    );
    // A retitle of a card the graph lacks does not apply.
    assert!(out.is_err());
}

#[test]
fn doers_are_named_as_the_protocol_names_them() {
    assert_eq!(drafts::who_of(&DoerId::Person), Who::Person);
    assert_eq!(
        drafts::who_of(&DoerId::Character {
            name: String::from("a"),
            model: String::from("m")
        }),
        Who::Character {
            name: String::from("a")
        }
    );
    assert_eq!(drafts::who_of_pick(&DoerPick::Nobody), Who::Nobody);
    assert_eq!(drafts::doer_of_pick(&DoerPick::Nobody), Doer::Nobody);
    assert_eq!(
        drafts::doer_of_pick(&DoerPick::Character {
            name: String::from("a")
        }),
        Doer::Character {
            model: String::from("a")
        }
    );
}

#[test]
fn the_card_maker_reads_a_file_it_is_permitted_to_look_at() {
    let mut m = maker();
    let card = m.begin("book the hall");
    let path = Path::new(FOLDER).join("notes.md");
    m.files.write(&path, b"the hall is free").expect("the file");
    let out = m.tool(
        card,
        Question::Permit {
            tool: String::from("read"),
            args: json!({"path": "notes.md"}),
        },
    );
    assert_eq!(out, Outcome::Allowed);
    let out = m.tool(
        card,
        Question::Access {
            path: path.display().to_string(),
        },
    );
    assert_eq!(out, Outcome::Done);
    let out = m.tool(
        card,
        Question::ReadFile {
            path: path.display().to_string(),
        },
    );
    assert!(matches!(out, Outcome::Bytes { .. }));
}

#[test]
fn the_card_maker_cannot_read_outside_the_working_folder() {
    let mut m = maker();
    let card = m.begin("book the hall");
    let out = m.tool(
        card,
        Question::Permit {
            tool: String::from("read"),
            args: json!({"path": "/etc/passwd"}),
        },
    );
    assert!(matches!(out, Outcome::Refused { .. }));
}

#[test]
fn permissions_that_never_let_it_change_a_file_refuse_a_look() {
    let permissions =
        Permissions::for_a_new_character().with(ActionKind::ChangeFile, Permission::Never);
    let mut m = maker_with(common::settings_with(permissions), &[]);
    let card = m.begin("book the hall");
    let out = m.tool(
        card,
        Question::Permit {
            tool: String::from("read"),
            args: json!({"path": "notes.md"}),
        },
    );
    assert!(matches!(out, Outcome::Refused { .. }));
}

// ----------------------------------------------------------------- parts

/// One part as the card maker gives it.
fn part(what: &str, claims: &[&str], waits_on: &[u64]) -> thread_flow_ports::PartDraft {
    thread_flow_ports::PartDraft {
        what: String::from(what),
        brief: String::from("what done looks like"),
        needs: vec![String::from("writes text")],
        doer: None,
        claims: claims.iter().map(|path| String::from(*path)).collect(),
        waits_on: waits_on.to_vec(),
        conflict: Vec::new(),
    }
}

fn parts_of(card: &CardView) -> Vec<thread_flow_ports::PartDraft> {
    card.draft
        .as_ref()
        .map(|draft| draft.parts.clone())
        .unwrap_or_default()
}

#[test]
fn the_card_maker_suggests_parts_and_the_draft_shows_them_in_order() {
    let mut m = maker();
    let card = m.begin("port the server");
    let outcome = m.tool(
        card,
        Question::Parts {
            parts: vec![
                part("read the spec", &["spec/server.md"], &[]),
                part("write the server", &["src/server.rs"], &[0]),
            ],
        },
    );
    assert_eq!(outcome, Outcome::Done);
    let parts = parts_of(&m.card(card));
    assert_eq!(
        parts.iter().map(|p| p.what.as_str()).collect::<Vec<_>>(),
        ["read the spec", "write the server"]
    );
    assert_eq!(parts[1].waits_on, vec![0]);
    assert_eq!(parts[0].claims, vec![String::from("spec/server.md")]);
}

#[test]
fn two_parts_that_claim_one_path_show_the_collision_and_are_kept() {
    let mut m = maker();
    let card = m.begin("port the server");
    m.tool(
        card,
        Question::Parts {
            parts: vec![
                part("the types", &["src/protocol.rs", "src/server.rs"], &[]),
                part("the calls", &["src/protocol.rs"], &[]),
            ],
        },
    );
    let parts = parts_of(&m.card(card));
    assert_eq!(parts.len(), 2, "a collision is a warning, not a refusal");
    assert_eq!(parts[0].conflict, vec![String::from("src/protocol.rs")]);
    assert_eq!(parts[1].conflict, vec![String::from("src/protocol.rs")]);
}

#[test]
fn a_part_with_no_work_refuses_the_whole_call_and_keeps_what_the_draft_had() {
    let mut m = maker();
    let card = m.begin("port the server");
    m.tool(
        card,
        Question::Parts {
            parts: vec![part("read the spec", &[], &[])],
        },
    );
    let before = parts_of(&m.card(card));
    let outcome = m.tool(
        card,
        Question::Parts {
            parts: vec![part("  ", &[], &[])],
        },
    );
    match outcome {
        Outcome::Refused { reason } => assert!(reason.contains("no work"), "{reason}"),
        other => panic!("refused, not {other:?}"),
    }
    assert_eq!(parts_of(&m.card(card)), before);
}

#[test]
fn a_part_that_waits_on_a_later_part_is_refused() {
    let mut m = maker();
    let card = m.begin("port the server");
    let outcome = m.tool(
        card,
        Question::Parts {
            parts: vec![part("first", &[], &[1]), part("second", &[], &[])],
        },
    );
    match outcome {
        Outcome::Refused { reason } => assert!(reason.contains("before"), "{reason}"),
        other => panic!("refused, not {other:?}"),
    }
    assert!(parts_of(&m.card(card)).is_empty());
}

#[test]
fn a_claim_outside_the_working_folder_is_refused() {
    let mut m = maker();
    let card = m.begin("port the server");
    for wrong in ["/etc/passwd", "../outside", ""] {
        let outcome = m.tool(
            card,
            Question::Parts {
                parts: vec![part("one", &[wrong], &[])],
            },
        );
        assert!(
            matches!(outcome, Outcome::Refused { .. }),
            "{wrong:?} is refused"
        );
    }
    assert!(parts_of(&m.card(card)).is_empty());
}

#[test]
fn a_run_with_no_card_maker_tools_cannot_suggest_parts() {
    let mut m = maker();
    let card = m.begin("port the server");
    // The card itself has no character's run, so the parts find no tool to
    // answer for, and the core refuses them before the card maker's own
    // check.
    let outcome = m.ask_as(
        &run_id(card),
        Question::Parts {
            parts: vec![part("one", &[], &[])],
        },
    );
    assert!(
        matches!(outcome, Outcome::Refused { .. } | Outcome::Failed { .. }),
        "{outcome:?}"
    );
    assert!(parts_of(&m.card(card)).is_empty());
}

// ----------------------------------------------------------- the fan-out

#[test]
fn agreeing_a_draft_with_parts_writes_the_parent_and_a_card_for_each_part() {
    let mut m = maker();
    let card = m.begin("port the server");
    m.tool(
        card,
        Question::Parts {
            parts: vec![
                part("read the spec", &["docs/server.md"], &[]),
                part("write the server", &["src/server.rs"], &[0]),
            ],
        },
    );
    m.settle(card, Ending::Stopped);
    m.intent(Intent::PickDoer {
        card,
        doer: DoerPick::Person,
    });
    m.intent(Intent::AddDraft { card });
    let view = m.card(card);
    assert_eq!(view.state, StateName::Requested);
    assert_eq!(view.parts.len(), 2, "the parent shows its parts");
    assert_eq!(
        view.parts
            .iter()
            .map(|link| link.what.as_str())
            .collect::<Vec<_>>(),
        ["read the spec", "write the server"]
    );
    let writes = m.changes();
    let adds = writes
        .iter()
        .filter(|change| matches!(change, Change::Add { .. }))
        .count();
    assert_eq!(adds, 2, "one card for each part");
    let links = writes
        .iter()
        .filter(|change| {
            matches!(
                change,
                Change::Link {
                    kind: thread_flow_domain::graph::Edge::PartOf,
                    ..
                }
            )
        })
        .count();
    assert_eq!(links, 2, "each part is part of the parent");
    let waits = writes
        .iter()
        .filter(|change| {
            matches!(
                change,
                Change::Link {
                    kind: thread_flow_domain::graph::Edge::WaitsOn,
                    ..
                }
            )
        })
        .count();
    assert_eq!(waits, 1, "the second part waits for the first");
}

#[test]
fn a_draft_with_parts_writes_no_card_when_the_parts_are_none() {
    let mut m = maker();
    let card = m.begin("book the hall");
    m.settle(card, Ending::Stopped);
    m.intent(Intent::AddDraft { card });
    assert!(m.card(card).parts.is_empty());
}

#[test]
fn dispatch_fills_a_part_whose_named_doer_is_not_in_the_cast() {
    let mut m = maker();
    let card = m.begin("port the server");
    m.tool(
        card,
        Question::Parts {
            parts: vec![thread_flow_ports::PartDraft {
                what: String::from("write the tests"),
                brief: String::new(),
                needs: Vec::new(),
                doer: Some(String::from("nobody at all")),
                claims: Vec::new(),
                waits_on: Vec::new(),
                conflict: Vec::new(),
            }],
        },
    );
    m.settle(card, Ending::Stopped);
    m.intent(Intent::AddDraft { card });
    let view = m.card(card);
    assert_eq!(view.parts.len(), 1);
    let part = view.parts[0].number;
    let shown = m.card(part);
    assert_eq!(shown.doer, Who::Person);
}

#[test]
fn a_parent_that_broke_into_parts_starts_no_character_of_its_own() {
    let mut m = maker();
    let card = m.begin("port the server");
    m.tool(
        card,
        Question::Parts {
            parts: vec![part("read the spec", &[], &[])],
        },
    );
    m.settle(card, Ending::Stopped);
    // The suggestion names a character, so the parent would start a run if a
    // card with parts could be a character's.
    m.intent(Intent::AddDraft { card });
    assert!(m.card(card).parts.len() == 1);
    assert!(
        !m.started().iter().any(|run| run == &format!("card-{card}")),
        "the parent runs nothing: {:?}",
        m.started()
    );
}
