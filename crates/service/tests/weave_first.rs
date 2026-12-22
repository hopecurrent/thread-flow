// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! One card from the card maker, through a weave, to its doer
//! (`specs/11-weaves.md`, section 2.9). The weave's names are made up
//! (`WEAVE-no-names`), and its port is the fake.

mod common;

use common::{CHARACTER, Kit, reopened, settings};
use rstest::rstest;
use serde_json::json;
use thread_flow_domain::entry::Change;
use thread_flow_domain::graph::TaskId;
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::host::{Ending, FromHost, Outcome, Question, ToHost};
use thread_flow_ports::weave::{Post, Reason, Running};
use thread_flow_ports::{DoerId, DoerInfo, PartDraft, Weave};
use thread_flow_protocol::{
    ActionKind, DoerPick, FirstStands, FirstView, Intent, Part, Permission, View,
};
use thread_flow_service::core::{Event, Settings};
use thread_flow_service::fakes::FakeDoers;
use thread_flow_service::permissions::Permissions;
use thread_flow_service::runs::{draft_id, run_id};
use thread_flow_service::tape::{Start, Tape, TapeDeck, TapedSettings, Turn};
use thread_flow_service::weave_reading;
use thread_flow_service::weaves::{RecordRead, seen};
use thread_flow_testkit::weave::{Call, FakeWeave};

const ADDRESS: &str = "http://127.0.0.1:7733";

const BRIEF: &str = "The spokes are loose.\nDone is a wheel that runs true.";
const CARD: u64 = 0;

const WRITTEN: &[u8] = br#"{
  "weavecode": 0.1,
  "why": "Turns a request to change a wheel into a full order.",
  "start": "spindle",
  "state": {
    "spindle": { "move": [{ "completed": "treadle" }] },
    "treadle": { "why": "The order is written.", "rests": "finished" },
    "maiden": { "why": "Which wheel?", "rests": "returned" },
    "flyer": { "why": "The wool ran out.", "rests": "failed" },
    "orifice": { "why": "It goes to the dyer.", "rests": "forwarded" },
    "bobbin": {}
  }
}"#;

/// The settings of a character that may write entries and ends its work with
/// no folder.
fn may_draft() -> Settings {
    Settings {
        permissions: Permissions::for_a_new_character()
            .with(ActionKind::WriteEntry, Permission::Alone),
        ..settings()
    }
}

fn the_doers() -> FakeDoers {
    FakeDoers::new(vec![DoerInfo {
        who: DoerId::Character {
            name: CHARACTER.to_owned(),
            model: String::from("model"),
        },
        capabilities: vec![String::from("write code")],
        meets_every_need: false,
        free_now: true,
        cost: 1.0,
    }])
}

fn wheel(kit: &mut Kit) -> FakeWeave {
    let fake = FakeWeave::following(WRITTEN);
    kit.core.set_weave(Box::new(fake.clone()));
    kit.intent(common::add_weave("wheel", ADDRESS, None));
    fake
}

/// A desk with the weave `wheel`, a character, and a draft the card maker is
/// at work on.
fn drafting() -> (Kit, FakeWeave) {
    let mut kit = common::kit_with_doers(may_draft(), vec![Box::new(the_doers())]);
    kit.ready();
    let fake = wheel(&mut kit);
    say(&mut kit, None);
    (kit, fake)
}

fn say(kit: &mut Kit, card: Option<u64>) -> Vec<View> {
    let request = format!("say-{}", kit.host.records().len());
    kit.intent(Intent::Say {
        card,
        text: String::from("true the wheel"),
        request,
    })
}

fn draft(kit: &mut Kit, weave: Option<&str>) -> Outcome {
    kit.ask_as(
        &draft_id(CARD),
        Question::Draft {
            title: Some(String::from("True the wheel")),
            brief: Some(String::from(BRIEF)),
            needs: None,
            uses: None,
            weave: weave.map(str::to_owned),
        },
    )
}

/// The card maker ends its turn, and the person picks the character and adds
/// the card.
fn add(kit: &mut Kit) -> Vec<View> {
    kit.host_says(FromHost::Settled {
        run: draft_id(CARD),
        ending: Ending::Stopped,
        spent_ms: 0,
    });
    kit.intent(Intent::PickDoer {
        card: CARD,
        doer: DoerPick::Character {
            name: CHARACTER.to_owned(),
        },
    });
    kit.intent(Intent::AddDraft { card: CARD })
}

/// A card that was drafted through `wheel` and added.
fn added() -> (Kit, FakeWeave) {
    let (mut kit, fake) = drafting();
    draft(&mut kit, Some("wheel"));
    add(&mut kit);
    (kit, fake)
}

/// A desk like [`drafting`], with every port taped and the weave port the
/// fake, so the whole session is a tape (`WEAVE-port`, `WEAVE-calls`).
fn drafting_taped() -> (Kit, FakeWeave) {
    let fake = FakeWeave::following(WRITTEN);
    let mut kit = common::kit_taped(may_draft(), vec![Box::new(the_doers())], fake.clone());
    kit.ready();
    kit.intent(common::add_weave("wheel", ADDRESS, None));
    say(&mut kit, None);
    (kit, fake)
}

/// Every port call the tape holds, by name, in order.
fn calls(kit: &Kit) -> Vec<String> {
    kit.turns()
        .iter()
        .flat_map(|turn| turn.calls.iter())
        .map(|call| call.call.clone())
        .collect()
}

fn posts(fake: &FakeWeave) -> Vec<Post> {
    fake.calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::Post(post) => Some(post),
            _ => None,
        })
        .collect()
}

/// The record moves to `state`, holding an issue, and the core is told of it
/// as the asking loop tells it.
fn rests_in(kit: &mut Kit, fake: &FakeWeave, state: &str) {
    let record = fake.held().remove(0);
    let issue = json!({"title": "Order 7", "body": long_body()});
    fake.patch(
        &Running::at(ADDRESS, None),
        &record.id,
        issue.as_object().expect("an object"),
    )
    .expect("the record takes the issue");
    fake.move_to(&record.id, state);
    let reading = weave_reading::read(WRITTEN).expect("the weave reads");
    let shown = seen(&reading, &fake.held().remove(0));
    kit.handle(Event::Record(RecordRead {
        card: CARD,
        weave: String::from("wheel"),
        record: record.id,
        seen: shown,
    }));
}

/// Longer than a view shows of a field, so a cut copy would be seen.
fn long_body() -> String {
    format!("{}the last word", "tighten each spoke. ".repeat(200))
}

fn doer_runs(kit: &Kit) -> usize {
    kit.started()
        .into_iter()
        .filter(|run| *run == run_id(CARD))
        .count()
}

fn system_of(kit: &Kit) -> String {
    kit.host
        .records()
        .into_iter()
        .rev()
        .find_map(|record| match record {
            ToHost::Run { system, .. } => Some(system),
            _ => None,
        })
        .expect("a run was started")
}

fn stands(kit: &mut Kit) -> Option<FirstStands> {
    kit.card(CARD).first.map(|first| first.stands)
}

fn reason(outcome: Outcome) -> String {
    match outcome {
        Outcome::Refused { reason } => reason,
        other => panic!("refused with a reason, not {other:?}"),
    }
}

// ------------------------------------------------- what the card maker knows

/// `WEAVE-first-offer`: the instructions hold the weave's id, its name and
/// its own `why`, and how to choose.
#[test]
fn weave_first_offer_the_card_maker_is_told_each_weave_and_what_it_is_for() {
    let (kit, _fake) = drafting();

    let system = system_of(&kit);

    let told = system
        .split("\n\n")
        .find(|part| part.contains("A card can go through a weave"))
        .expect("the part about weaves");
    insta::assert_snapshot!(told);
}

/// `WEAVE-first-offer`: a weave that does not answer is not offered.
#[test]
fn weave_first_offer_a_weave_that_does_not_answer_is_left_out() {
    let (mut kit, fake) = drafting();
    kit.host_says(common::ready());
    fake.trouble(Reason::Unreachable);

    say(&mut kit, Some(CARD));

    // What every run is told says what a weave is (`RUN-thread-flow`); the
    // card maker's own rules offer none.
    let system = system_of(&kit);
    let (_, rules) = system.split_once("\n\n").expect("the role's rules");
    assert!(!rules.contains("weave"), "{rules}");
}

/// `WEAVE-first-offer`: a weave with a fault is not offered, even when
/// something answers at its address.
#[test]
fn weave_first_offer_a_weave_with_a_fault_is_left_out() {
    let (mut kit, registry) = common::kit_sharing();
    kit.ready();
    wheel(&mut kit);
    registry
        .lock()
        .expect("the registry")
        .set_weave_fault("wheel", Some(String::from("it did not start")));

    say(&mut kit, None);

    assert!(!system_of(&kit).contains("WHEEL"));
}

// --------------------------------------------------------- what it settles

/// `WEAVE-first-set`, `WEAVE-first-view`: the draft shows the weave the card
/// maker set.
#[test]
fn weave_first_set_the_draft_shows_the_weave_the_card_goes_through() {
    let (mut kit, _fake) = drafting();

    let outcome = draft(&mut kit, Some("wheel"));

    assert_eq!(outcome, Outcome::Done);
    assert_eq!(
        kit.card(CARD).first,
        Some(FirstView {
            weave: String::from("wheel"),
            name: String::from("WHEEL"),
            stands: FirstStands::Ahead,
        })
    );
}

/// `WEAVE-first-set`: a later `none` takes the weave away, and a later call
/// that says nothing of a weave keeps it.
#[rstest]
#[case(Some("none"), None)]
#[case(None, Some("wheel"))]
fn weave_first_set_a_later_call_changes_it_only_when_it_says_so(
    #[case] later: Option<&str>,
    #[case] left: Option<&str>,
) {
    let (mut kit, _fake) = drafting();
    draft(&mut kit, Some("wheel"));

    draft(&mut kit, later);

    let first = kit.card(CARD).first.map(|first| first.weave);
    assert_eq!(first.as_deref(), left);
}

/// `WEAVE-first-set`: a value that is not on the list goes back to the model
/// with the values it may give, and nothing of the call is written.
#[test]
fn weave_first_set_a_value_off_the_list_goes_back_and_writes_nothing() {
    let (mut kit, _fake) = drafting();
    let before = kit.store.changes().len();

    let outcome = draft(&mut kit, Some("loom"));

    assert_eq!(
        reason(outcome),
        "the weave: \"loom\" is not one a card can go through; give one of: wheel, none"
    );
    assert_eq!(kit.store.changes().len(), before);
}

fn one_part() -> Question {
    Question::Parts {
        parts: vec![PartDraft {
            what: String::from("the hub"),
            brief: String::new(),
            needs: Vec::new(),
            doer: None,
            claims: Vec::new(),
            waits_on: Vec::new(),
            conflict: Vec::new(),
        }],
    }
}

/// `WEAVE-first-set`: a card goes through a weave whole, so parts are refused
/// while a weave is set.
#[test]
fn weave_first_set_parts_are_refused_for_a_card_that_goes_through_a_weave() {
    let (mut kit, _fake) = drafting();
    draft(&mut kit, Some("wheel"));

    let outcome = kit.ask_as(&draft_id(CARD), one_part());

    assert!(reason(outcome).contains("set the weave to none"));
}

/// `WEAVE-first-set`: and a weave is refused for a card that has parts.
#[test]
fn weave_first_set_a_weave_is_refused_for_a_card_with_parts() {
    let (mut kit, _fake) = drafting();
    kit.ask_as(&draft_id(CARD), one_part());

    let outcome = draft(&mut kit, Some("wheel"));

    assert!(reason(outcome).contains("a card that breaks into parts goes through none"));
}

// ------------------------------------------------------------ what is sent

/// `WEAVE-first-send`, `WEAVE-send-words`: adding the card sends its title
/// and its brief to the weave, once, and starts no character.
#[test]
fn weave_first_send_adding_the_card_sends_its_title_and_brief_and_starts_nobody() {
    let (kit, fake) = added();

    let sent: Vec<_> = posts(&fake).into_iter().map(|post| post.record).collect();

    assert_eq!(
        serde_json::to_value(sent).expect("JSON"),
        json!([{"statement": format!("True the wheel\n\n{BRIEF}")}])
    );
    assert_eq!(doer_runs(&kit), 0);
}

/// `WEAVE-first-set`: a card the card maker sends through no weave goes
/// straight to its doer, and the weave hears nothing.
#[test]
fn weave_first_send_a_card_with_none_goes_straight_to_its_doer() {
    let (mut kit, fake) = drafting();
    draft(&mut kit, Some("none"));

    add(&mut kit);

    assert_eq!((posts(&fake).len(), doer_runs(&kit)), (0, 1));
}

/// `WEAVE-first-send`: a weave that does not take the card is a fault, the
/// doer does not start, and the send is not tried again by itself.
#[test]
fn weave_first_send_a_send_that_fails_stops_the_card() {
    let (mut kit, fake) = drafting();
    draft(&mut kit, Some("wheel"));
    fake.trouble(Reason::Unreachable);

    add(&mut kit);
    kit.core.handle(Event::Poll);

    let faults = kit.faults().len();
    assert_eq!(
        (stands(&mut kit), faults, doer_runs(&kit)),
        (Some(FirstStands::Stopped), 1, 0)
    );
}

/// `WEAVE-first-send`: the person sends a card that was stopped again, and it
/// goes on as it would have.
#[test]
fn weave_first_send_a_stopped_card_sent_by_hand_goes_on_to_its_doer() {
    let (mut kit, fake) = drafting();
    draft(&mut kit, Some("wheel"));
    fake.trouble(Reason::Unreachable);
    add(&mut kit);
    fake.calm();

    kit.intent(Intent::SendToWeave {
        card: CARD,
        weave: String::from("wheel"),
    });
    rests_in(&mut kit, &fake, "treadle");

    assert_eq!(
        (stands(&mut kit), doer_runs(&kit)),
        (Some(FirstStands::Through), 1)
    );
}

/// `WEAVE-first-send`: a weave the person removed before the card was added
/// stops the card, with a fault.
#[test]
fn weave_first_send_a_weave_that_is_gone_stops_the_card() {
    let (mut kit, _fake) = drafting();
    draft(&mut kit, Some("wheel"));
    kit.intent(Intent::Settings {
        op: thread_flow_protocol::SettingsOp::RemoveWeave {
            id: String::from("wheel"),
        },
    });

    add(&mut kit);

    let faults = kit.faults();
    assert_eq!(
        faults,
        [(
            Part::Run,
            Some(CARD),
            String::from("no weave has the id wheel")
        )]
    );
    assert_eq!(doer_runs(&kit), 0);
}

// ----------------------------------------------------- when the record rests

/// `WEAVE-first-task`: the doer starts once, by itself, and its first message
/// holds the whole title and body, said to be material.
#[test]
fn weave_first_task_the_doer_starts_with_the_whole_issue() {
    let (mut kit, fake) = added();

    rests_in(&mut kit, &fake, "treadle");

    let prompt = kit.prompt(CARD);
    assert_eq!(doer_runs(&kit), 1);
    insta::assert_snapshot!(prompt.replace(&long_body(), "[the whole body]"));
}

/// `WEAVE-first-task`: any other rest leaves the doer unstarted.
#[rstest]
#[case::failed("flyer", FirstStands::Stopped)]
#[case::returned("maiden", FirstStands::There)]
#[case::forwarded("orifice", FirstStands::Stopped)]
#[case::no_kind_of_rest("bobbin", FirstStands::Stopped)]
fn weave_first_task_the_doer_does_not_start_after_any_other_rest(
    #[case] state: &str,
    #[case] then: FirstStands,
) {
    let (mut kit, fake) = added();

    rests_in(&mut kit, &fake, state);

    assert_eq!((stands(&mut kit), doer_runs(&kit)), (Some(then), 0));
}

/// The core after a restart, over the same store, sessions and weave.
fn restarted(kit: &Kit, fake: &FakeWeave) -> Kit {
    let mut again = reopened(may_draft(), kit);
    again.core.set_weave(Box::new(fake.clone()));
    again.intent(common::add_weave("wheel", ADDRESS, None));
    again
}

/// `WEAVE-first-task`: the app ended after the record finished and before the
/// doer started. The doer starts once after the restart, with its task.
#[test]
fn weave_first_task_a_restart_before_the_doer_started_starts_it_once() {
    let (mut kit, fake) = added();
    kit.host.go_down();
    rests_in(&mut kit, &fake, "treadle");

    let mut again = restarted(&kit, &fake);
    again.ready();
    again.core.handle(Event::Poll);

    assert_eq!(doer_runs(&again), 1);
    assert!(again.prompt(CARD).contains(&long_body()));
}

/// `WEAVE-first-send`: a restart while the record is in the weave posts
/// nothing again.
#[test]
fn weave_first_send_a_restart_while_the_card_is_away_sends_nothing_again() {
    let (kit, fake) = added();

    let mut again = restarted(&kit, &fake);
    again.ready();

    assert_eq!((posts(&fake).len(), doer_runs(&again)), (1, 0));
}

/// `WEAVE-first-task`: while the weave cannot give the task the doer does not
/// start, the fault is told once, and the doer starts when the weave answers.
#[test]
fn weave_first_task_a_task_that_cannot_be_read_holds_the_doer_until_it_can() {
    let (kit, fake) = {
        let (mut kit, fake) = added();
        kit.host.go_down();
        rests_in(&mut kit, &fake, "treadle");
        (kit, fake)
    };
    let mut again = restarted(&kit, &fake);
    fake.trouble(Reason::Unreachable);
    again.ready();
    again.core.handle(Event::Poll);
    let before = (doer_runs(&again), again.faults().len());

    fake.calm();
    again.core.handle(Event::Poll);

    assert_eq!((before, doer_runs(&again)), ((0, 1), 1));
}

/// `WEAVE-record-outside`: nothing of the issue is kept beyond the reading's
/// bounds.
#[test]
fn weave_first_task_the_issue_stays_the_weaves() {
    let (mut kit, fake) = added();

    rests_in(&mut kit, &fake, "treadle");

    let kept: Vec<String> = kit
        .store
        .kept_settings()
        .into_iter()
        .map(|(name, body)| format!("{name}={}", String::from_utf8_lossy(&body)))
        .collect();
    assert!(kept.iter().all(|one| !one.contains("the last word")));
    assert!(kept.contains(&String::from("weave-first-0=wheel")));
}

/// `WEAVE-first-set`: the choice writes no entry, so it adds no kind of
/// change to a card.
#[test]
fn weave_first_set_writes_no_entry_of_its_own() {
    let (mut kit, _fake) = drafting();
    draft(&mut kit, None);
    let before = kit.store.changes().len();

    draft(&mut kit, Some("wheel"));

    let after = kit.store.changes();
    assert!(after[before..].iter().all(|change| matches!(
        change,
        Change::Retitle { task, .. } | Change::Brief { task, .. } if *task == TaskId::numbered(CARD)
    )));
}

/// `WEAVE-port`, `WEAVE-calls`: a session that keeps a tape records every
/// call through the weave port with its answer, and a replay answers each
/// from the tape, so a taped session can run a weave. Found by `A1`; it is
/// why `A5` waits.
#[test]
fn a_tape_over_a_card_that_waits_holds_the_weave_calls_and_replays() {
    let (mut kit, fake) = drafting_taped();
    draft(&mut kit, Some("wheel"));
    add(&mut kit);
    rests_in(&mut kit, &fake, "treadle");

    // The send and the read of the record the card waits on are on the tape.
    let held = calls(&kit);
    assert!(held.contains(&String::from("weave.post")), "{held:?}");
    assert!(held.contains(&String::from("weave.read")), "{held:?}");

    // The tape replays to the same outcome, the weave calls answered from it.
    let start = Start {
        settings: TapedSettings::from(&may_draft()),
        doers: 1,
    };
    let replayed = TapeDeck::play(&start, Box::new(MemoryStore::new()), kit.turns());
    let outcomes = |turns: &[Turn]| turns.iter().map(Turn::outcome).collect::<Vec<_>>();
    assert_eq!(outcomes(&replayed), outcomes(kit.turns()));

    // A run that keeps the fixture writes it, so the server's own replay test
    // (`crates/server/tests/tapes.rs`) holds this tape to its recording too.
    if std::env::var_os("THREAD_FLOW_WRITE_TAPES").is_some() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../server/tests/tapes/weave-wait/tape.jsonl");
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
        let tape = Tape::of(start, kit.turns().to_vec());
        std::fs::write(&file, tape.lines().expect("the tape's lines")).expect("the tape");
        eprintln!("wrote {}", file.display());
    }
}
