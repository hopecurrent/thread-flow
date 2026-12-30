// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Notifications on the transition (`NOTIFY-*` in `specs/03-service.md`): the
//! wrapper is told when what wants the person changes, once for each entry,
//! and nothing is said for a state that was already true.

mod common;

use common::{Kit, Scratch, added, at, character, kit_over, promised, reopened, settings};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use thread_flow_domain::assignment::{ClaimTo, Role, Rule, WaitOn};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_ports::Store;
use thread_flow_ports::notify::NOTICES_MOST;
use thread_flow_protocol::{
    ATTN_ANSWER, ATTN_BLOCKED, ATTN_STUCK, ATTN_WAIT_ENDED, ATTN_WAIT_EXPIRED, Action, Intent,
};

/// A promised card whose assignment waits on `on`, written `since` seconds
/// before the test's clock.
fn waiting_on(on: WaitOn, since: u64, deadline: Option<SystemTime>) -> Vec<Entry> {
    let card = TaskId::numbered(0);
    let early = at() - Duration::from_secs(since);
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
            at: early,
            change: Change::Assign {
                card,
                doer: character(),
                role: Role::Doer,
                rule: Rule::new(String::from("the card's own doer")).expect("a short rule"),
            },
        },
        Entry {
            writer: Writer::Person,
            at: early,
            change: Change::Claim {
                card,
                to: ClaimTo::Claimed,
            },
        },
        Entry {
            writer: Writer::Person,
            at: early,
            change: Change::Claim {
                card,
                to: ClaimTo::Running,
            },
        },
        Entry {
            writer: Writer::Person,
            at: early,
            change: Change::Wait {
                card,
                on,
                deadline,
                next_check,
            },
        },
    ]
}

fn rules(kit: &mut Kit) -> Vec<String> {
    kit.list()
        .attention
        .rows
        .into_iter()
        .map(|row| row.rule)
        .collect()
}

/// A kit over a store holding `entries`, with one folder registered whose
/// patience is `patience`, so a card's attention follows that folder.
fn kit_over_a_folder(test: &str, patience: Duration, entries: &[Entry]) -> (Scratch, Kit) {
    use thread_flow_persistence::MemoryStore;
    use thread_flow_service::resources::{Folder, Registry};

    let scratch = Scratch::new(test);
    let repo = scratch.join("repo");
    std::fs::create_dir_all(&repo).expect("the folder");
    let places = scratch.join("places");
    std::fs::create_dir_all(&places).expect("the place root");
    let body = serde_json::json!({
        "id": "the-repo",
        "name": "The Repo",
        "location": repo.display().to_string(),
        "default_branch": "trunk",
        "gate": "cargo check",
        "place_root": places.display().to_string(),
        "patience": patience.as_secs(),
    })
    .to_string();
    let folder = Folder::from_json(&body).expect("a folder");
    let mut store = MemoryStore::new();
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("a registry");
    registry
        .add_folder(&mut store, folder, at())
        .expect("the folder registers");
    let mut settings = settings();
    settings.registry = Arc::new(Mutex::new(registry));
    (scratch, kit_over(settings, entries))
}

/// The wrapper learns of the change through the `Notify` port's `show`, which the
/// testkit's adapter records (`NOTIFY-port`).
#[test]
fn notify_transition_the_persons_turn_is_shown_once() {
    let mut kit = common::kit();
    let card = kit.new_card(
        "call the venue",
        thread_flow_protocol::DoerChoice::Person,
        &[],
    );
    let raised = kit.notify.raised();
    assert_eq!(raised.len(), 1, "one notice, not a stream: {raised:?}");
    assert_eq!(raised[0].card, card);
    assert_eq!(raised[0].rule, ATTN_ANSWER);
    kit.list();
    assert_eq!(kit.notify.raised().len(), 1, "the view says nothing new");
}

#[test]
fn notify_transition_a_free_is_shown_once_when_the_turn_leaves() {
    let mut kit = common::kit();
    let card = kit.new_card(
        "call the venue",
        thread_flow_protocol::DoerChoice::Person,
        &[],
    );
    kit.intent(Intent::Move {
        card,
        action: Action::Withdraw,
    });
    assert_eq!(kit.notify.freed(), vec![card]);
    kit.card(card);
    assert_eq!(kit.notify.freed(), vec![card], "one free, not a stream");
}

/// A restart re-derives the set and emits nothing for an entry that was already
/// true before it (`NOTIFY-dedupe`).
#[test]
fn notify_restart_a_state_that_was_already_true_is_silent() {
    let mut kit = common::kit();
    let card = kit.new_card(
        "call the venue",
        thread_flow_protocol::DoerChoice::Person,
        &[],
    );
    assert_eq!(kit.notify.raised().len(), 1);
    let mut again = reopened(settings(), &kit);
    let rows = again.list().attention.rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].card, card);
    assert!(again.notify.raised().is_empty(), "the restart said nothing");
    assert!(again.notify.frees().is_empty());
}

/// `NOTIFY-restart`: an event that cannot change what wants the person
/// reads no board for a baseline before it: the first such event of a core
/// reads the store as often as the same event after it.
#[test]
fn notify_restart_a_first_event_that_changes_no_attention_reads_no_baseline() {
    let mut kit = common::kit();
    kit.intent(Intent::Advise);
    let first = kit.store.reads();

    kit.intent(Intent::Advise);

    assert_eq!(kit.store.reads() - first, first);
}

#[test]
fn notify_wait_a_wait_on_work_is_silent() {
    let entries = waiting_on(
        WaitOn::Work {
            run: String::from("build-7"),
        },
        0,
        Some(at() - Duration::from_secs(1)),
    );
    let mut kit = kit_over(settings(), &entries);
    assert!(kit.list().attention.rows.is_empty());
    kit.clock.tick(Duration::from_secs(3600));
    assert!(kit.list().attention.rows.is_empty());
    assert!(kit.notify.raised().is_empty());
}

/// A notice carries the card, the rule, and the version, and no card body or
/// model text (`NOTIFY-bounds`).
#[test]
fn notify_notice_a_notice_carries_no_card_text() {
    let mut kit = common::kit();
    kit.new_card(
        "the secret body of this card",
        thread_flow_protocol::DoerChoice::Person,
        &[],
    );
    let raised = kit.notify.raised();
    assert_eq!(raised.len(), 1);
    assert!(!format!("{raised:?}").contains("secret"));
}

/// Each row names the one rule id that its state produced (`ATTN-rules`).
#[test]
fn attn_wait_ended_a_wait_on_a_person_names_its_rule() {
    let entries = waiting_on(
        WaitOn::Person {
            who: String::from("ada@example.invalid"),
        },
        0,
        None,
    );
    let mut kit = kit_over(settings(), &entries);
    assert_eq!(rules(&mut kit), vec![String::from(ATTN_WAIT_ENDED)]);
}

#[test]
fn attn_wait_expired_a_world_wait_past_its_deadline_names_its_rule() {
    let entries = waiting_on(
        WaitOn::World {
            what: String::from("the contract"),
        },
        0,
        Some(at() + Duration::from_secs(60)),
    );
    let mut kit = kit_over(settings(), &entries);
    assert!(kit.list().attention.rows.is_empty(), "not yet due");
    kit.clock.tick(Duration::from_secs(120));
    assert_eq!(rules(&mut kit), vec![String::from(ATTN_WAIT_EXPIRED)]);
    assert_eq!(kit.notify.raised().len(), 1);
}

/// A card in no folder uses the default patience of one day (`ATTN-patience`).
#[test]
fn attn_stuck_a_wait_longer_than_the_patience_names_its_rule() {
    let entries = waiting_on(
        WaitOn::Work {
            run: String::from("build-7"),
        },
        0,
        None,
    );
    let mut kit = kit_over(settings(), &entries);
    assert!(kit.list().attention.rows.is_empty());
    kit.clock.tick(Duration::from_secs(25 * 60 * 60));
    assert_eq!(rules(&mut kit), vec![String::from(ATTN_STUCK)]);
    assert_eq!(kit.notify.raised().len(), 1);
}

/// `ATTN-patience`: a card that has waited longer than the patience of the
/// folder it works in wants the person, even when that patience is shorter
/// than the default of a day. The attention reads the folder's own patience,
/// not the default.
#[test]
fn attn_stuck_a_wait_follows_the_folders_own_patience() {
    let entries = waiting_on(
        WaitOn::Work {
            run: String::from("build-7"),
        },
        2 * 60,
        None,
    );
    let (_scratch, mut kit) =
        kit_over_a_folder("attn-stuck-patience", Duration::from_secs(60), &entries);
    assert_eq!(rules(&mut kit), vec![String::from(ATTN_STUCK)]);
}

#[test]
fn attn_blocked_a_card_no_one_can_do_names_its_rule_and_need() {
    let blocked = Entry {
        writer: Writer::Person,
        at: at(),
        change: Change::Block {
            card: TaskId::numbered(1),
            rule: Rule::new(String::from("DSP-blocked: no doer has rust")).expect("a short rule"),
        },
    };
    let entries = [
        added("book the room", character()),
        added("nothing can do this", character()),
        blocked,
    ];
    let mut kit = kit_over(settings(), &entries);
    let rows = kit.list().attention.rows;
    let row = rows.first().expect("the blocked card wants the person");
    assert_eq!(row.rule, ATTN_BLOCKED);
    assert!(
        row.summary
            .as_deref()
            .is_some_and(|text| text.contains("rust")),
        "the unmet need is named: {row:?}"
    );
}

#[test]
fn notify_transition_a_gate_pass_that_needs_a_review_is_one_wait_ended() {
    use common::{code_card, folder_kit};
    use thread_flow_ports::place::{OutsideEvent, OutsideKind};
    use thread_flow_service::core::Event;

    let (_scratch, mut kit) = folder_kit("notify-gate-review", &["cargo", "test"]);
    let (card, sha) = code_card(&mut kit);
    assert!(
        kit.notify.raised().is_empty(),
        "a wait on the build is not the person's turn"
    );
    let task = TaskId::numbered(card);
    let routine = thread_flow_domain::practice::PracticeRef {
        routine: String::from("review"),
        version: 1,
        practice: String::from("forge"),
    };
    let mut loaded = thread_flow_service::cards::load(&kit.store).expect("the board");
    thread_flow_service::cards::write(
        &mut kit.store,
        &mut loaded.graph,
        Writer::Person,
        at(),
        Change::Practice {
            task,
            practice: routine,
        },
    )
    .expect("the routine");
    kit.core.handle(Event::Outside(OutsideEvent::new(
        "repo",
        "notify-gate-passed",
        OutsideKind::GatePassed {
            sha,
            entry: String::from("ok"),
        },
    )));
    let raised = kit.notify.raised();
    assert_eq!(raised.len(), 1, "one notice: {raised:?}");
    assert_eq!(raised[0].card, card);
    assert_eq!(raised[0].rule, ATTN_WAIT_ENDED);
}

/// One wake shows at most one notice for one card, and at most `NOTICES_MOST`
/// notices (`NOTIFY-bounds`).
#[test]
fn notify_bounds_one_wake_shows_at_most_one_notice_for_a_card_and_the_most() {
    let cards: Vec<Entry> = (0_u64..20)
        .map(|n| added(&format!("card {n}"), character()))
        .collect();
    let mut kit = kit_over(settings(), &cards);
    assert!(
        kit.list().attention.rows.is_empty(),
        "the first wake records the set and says nothing"
    );
    (0_u64..20)
        .map(|n| Entry {
            writer: Writer::Person,
            at: at(),
            change: Change::Block {
                card: TaskId::numbered(n),
                rule: Rule::new(format!("DSP-blocked: no doer meets card {n}"))
                    .expect("a short rule"),
            },
        })
        .for_each(|entry| kit.store.append(&entry).expect("an append"));
    assert_eq!(kit.list().attention.rows.len(), 20);
    let raised = kit.notify.raised();
    assert_eq!(raised.len(), NOTICES_MOST);
    let shown: Vec<u64> = raised.iter().map(|notice| notice.card).collect();
    assert_eq!(shown, (0..NOTICES_MOST as u64).collect::<Vec<_>>());
}
