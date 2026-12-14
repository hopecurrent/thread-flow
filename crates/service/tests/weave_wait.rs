// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A card waits, naming the record it was sent as (`specs/11-weaves.md`,
//! `WEAVE-wait`), and a weave is not removed while a card waits on a record
//! in it (`WEAVE-remove`).
//!
//! The port's double is its fake, following a weave whose states' names are
//! made up (`WEAVE-no-names`).

mod common;

use common::{Kit, by, reopened, settings};
use rstest::rstest;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use thread_flow_domain::assignment::{AssignmentLedger, AssignmentState, WaitOn, WakeTo};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_ports::Store;
use thread_flow_ports::weave::Reason;
use thread_flow_protocol::{
    DoerChoice, ErrorKind, Intent, SettingsOp, View, WaitName, WeaveInput, WeaveRecordView,
};
use thread_flow_service::core::Settings;
use thread_flow_service::resources::Registry;
use thread_flow_service::weaves::{
    FIRST_CHECK, Sent, card_waiting_in, kept, last_sent, named, wait_name, wait_on, waited,
};
use thread_flow_testkit::weave::FakeWeave;

/// A weave of two made-up states, as written.
const WRITTEN: &[u8] =
    br#"{"weavecode":0.1,"start":"sorrel","state":{"sorrel":{"move":[{"completed":"tansy"}]},"tansy":{"rests":"finished"}}}"#;

fn weave(id: &str) -> Intent {
    Intent::Settings {
        op: SettingsOp::AddWeave {
            weave: WeaveInput {
                id: id.to_owned(),
                name: id.to_uppercase(),
                address: format!("http://127.0.0.1:7733/{id}"),
                token_env: None,
            },
        },
    }
}

/// A core over a fake running weave, with the weaves `press` and `forge`
/// added, a registry the test shares, and one card of the person's.
fn desk() -> (Kit, FakeWeave, Arc<Mutex<Registry>>, u64) {
    let registry = Arc::new(Mutex::new(Registry::default()));
    let mut kit = common::kit_with(Settings {
        registry: Arc::clone(&registry),
        ..settings()
    });
    let fake = FakeWeave::following(WRITTEN);
    kit.core.set_weave(Box::new(fake.clone()));
    kit.intent(weave("press"));
    kit.intent(weave("forge"));
    let card = kit.new_card("bind the pages", DoerChoice::Person, &[]);
    (kit, fake, registry, card)
}

/// A desk whose card was sent to `press` and waits on the record.
fn waiting() -> (Kit, FakeWeave, Arc<Mutex<Registry>>, u64) {
    let (mut kit, fake, registry, card) = desk();
    kit.intent(Intent::SendToWeave {
        card,
        weave: String::from("press"),
    });
    (kit, fake, registry, card)
}

fn remove(kit: &mut Kit, id: &str) -> Vec<View> {
    kit.intent(Intent::Settings {
        op: SettingsOp::RemoveWeave { id: id.to_owned() },
    })
}

fn weave_ids(registry: &Arc<Mutex<Registry>>) -> Vec<String> {
    registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .weaves()
        .iter()
        .map(|weave| weave.id.clone())
        .collect()
}

fn ledger(kit: &Kit) -> AssignmentLedger {
    AssignmentLedger::replay(&kit.store.appended()).expect("the ledger")
}

fn the_sent(fake: &FakeWeave) -> Sent {
    Sent {
        weave: String::from("press"),
        record: fake.held().remove(0).id,
    }
}

fn sent_as(weave: &str, record: &str) -> Sent {
    Sent {
        weave: weave.to_owned(),
        record: record.to_owned(),
    }
}

fn waits_on(card: u64, on: WaitOn) -> Entry {
    by(
        Writer::Person,
        Change::Wait {
            card: TaskId::numbered(card),
            on,
            deadline: None,
            next_check: Some(Duration::from_secs(60)),
        },
    )
}

fn work(run: &str) -> WaitOn {
    WaitOn::Work {
        run: run.to_owned(),
    }
}

/// `WEAVE-wait`: after a send the assignment waits, and its `WaitOn` is
/// `Work`.
#[test]
fn weave_wait_after_a_send_the_assignment_waits_on_work() {
    let (mut kit, _fake, _registry, card) = waiting();

    let wait = kit.card(card).wait.expect("the wait");

    assert_eq!(wait.on, WaitName::Work);
}

/// `WEAVE-wait`: the wait's name holds the weave's id and the record id.
#[test]
fn weave_wait_the_waits_name_holds_the_weaves_id_and_the_record_id() {
    let (mut kit, fake, _registry, card) = waiting();

    let wait = kit.card(card).wait.expect("the wait");

    assert_eq!(wait.what, wait_name(&the_sent(&fake)));
}

/// `WEAVE-wait`: the service finds both ids from the card's wait alone.
#[test]
fn weave_wait_both_ids_are_found_from_the_cards_wait_alone() {
    let (kit, fake, _registry, card) = waiting();

    let found = waited(&ledger(&kit), TaskId::numbered(card));

    assert_eq!(found, Some(the_sent(&fake)));
}

/// `WEAVE-wait`: the wait has a next check, the time to the first read.
#[test]
fn weave_wait_the_wait_has_a_next_check_of_two_seconds() {
    let (kit, _fake, _registry, card) = waiting();

    let wait = ledger(&kit)
        .wait(TaskId::numbered(card))
        .expect("the wait")
        .next_check();

    assert_eq!(wait, Some(Duration::from_secs(2)));
    assert_eq!(FIRST_CHECK, Duration::from_secs(2));
}

/// `WEAVE-wait`: a weave adds no assignment state: the card's assignment is
/// `waiting`.
#[test]
fn weave_wait_the_assignment_is_in_the_waiting_state_it_already_had() {
    let (kit, _fake, _registry, card) = waiting();

    let state = ledger(&kit)
        .assignment(TaskId::numbered(card))
        .map(thread_flow_domain::assignment::Assignment::state);

    assert_eq!(state, Some(AssignmentState::Waiting));
}

/// `WEAVE-wait`: a restart gives the same wait and the same two ids, from
/// the entries alone.
#[test]
fn weave_wait_a_restart_shows_the_same_record() {
    let (kit, fake, _registry, card) = waiting();

    let mut again = reopened(settings(), &kit);

    let sent = the_sent(&fake);
    assert_eq!(
        again.card(card).weave,
        Some(WeaveRecordView {
            weave: sent.weave,
            record: sent.record,
        })
    );
}

/// `WEAVE-wait`: a name round-trips whatever the record id holds.
#[rstest]
#[case("press", "r1")]
#[case("press", "a record with spaces")]
#[case("a-weave-2", "weave press r1")]
#[case("press", "01JF:ZZ/7")]
fn weave_wait_a_name_gives_back_the_ids_it_was_made_from(
    #[case] weave: &str,
    #[case] record: &str,
) {
    let sent = sent_as(weave, record);

    assert_eq!(named(&wait_on(&sent)), Some(sent));
}

/// `WEAVE-wait`: the longest name, a 64-byte weave id and a 128-byte record
/// id, is a wait the ledger takes.
#[test]
fn weave_wait_the_longest_name_is_within_a_waits_name() {
    let sent = sent_as(&"w".repeat(64), &"r".repeat(128));

    assert_eq!(wait_on(&sent).check(), Ok(()));
}

/// `WEAVE-wait`: a wait on anything else names no record.
#[rstest]
#[case(work("cargo test"))]
#[case(work("weave press"))]
#[case(work("weave  r1"))]
#[case(work("weave press "))]
#[case(work("weaver press r1"))]
#[case(WaitOn::Person { who: String::from("weave press r1") })]
#[case(WaitOn::World { what: String::from("weave press r1") })]
fn weave_wait_a_wait_on_anything_else_names_no_record(#[case] on: WaitOn) {
    assert_eq!(named(&on), None);
}

/// `WEAVE-wait`, `WEAVE-send-failed`: a record id no wait can name is a
/// failed send.
#[rstest]
#[case(String::new())]
#[case(String::from("r\n1"))]
#[case("r".repeat(129))]
fn weave_wait_a_record_id_no_wait_can_name_is_a_failed_send(#[case] record: String) {
    let refused = kept("press", record).map_err(|err| err.reason());

    assert_eq!(refused, Err(Reason::Unreadable));
}

/// `WEAVE-wait`: a record id a wait can name is kept with the weave's id.
#[test]
fn weave_wait_a_record_id_a_wait_can_name_is_kept_with_the_weaves_id() {
    assert_eq!(
        kept("press", String::from("r1")),
        Ok(sent_as("press", "r1"))
    );
}

/// `WEAVE-send`: the record a card was last sent as is the one its newest
/// wait on a record names, and no other card's.
#[rstest]
#[case(&[], None)]
#[case(&[(3, "weave press r1")], Some(("press", "r1")))]
#[case(&[(3, "weave press r1"), (3, "weave forge r2")], Some(("forge", "r2")))]
#[case(&[(3, "weave press r1"), (3, "cargo test")], Some(("press", "r1")))]
#[case(&[(4, "weave press r1")], None)]
fn weave_send_the_record_a_card_was_last_sent_as_comes_from_its_entries(
    #[case] waits: &[(u64, &str)],
    #[case] sent: Option<(&str, &str)>,
) {
    let entries: Vec<Entry> = waits
        .iter()
        .map(|(card, run)| waits_on(*card, work(run)))
        .collect();

    let last = last_sent(&entries, TaskId::numbered(3));

    assert_eq!(last, sent.map(|(weave, record)| sent_as(weave, record)));
}

/// `WEAVE-remove`: a weave is not removed while a card waits on a record in
/// it, and the refusal names the card.
#[test]
fn weave_remove_is_refused_while_a_card_waits_on_a_record_in_the_weave() {
    let (mut kit, _fake, registry, card) = waiting();

    let views = remove(&mut kit, "press");

    let failure = views
        .into_iter()
        .find_map(|view| match view {
            View::Failed(failed) => Some(failed),
            _ => None,
        })
        .expect("the Failed view");
    assert_eq!(failure.error, ErrorKind::SettingsFailed);
    assert!(
        failure.text.contains(&format!("card {card}")),
        "{}",
        failure.text
    );
    assert_eq!(weave_ids(&registry), ["forge", "press"]);
}

/// `WEAVE-remove`: a refused removal sends nothing to the running weave.
#[test]
fn weave_remove_a_refused_removal_sends_nothing_to_the_running_weave() {
    let (mut kit, fake, _registry, _card) = waiting();
    let before = fake.calls();

    remove(&mut kit, "press");

    assert_eq!(fake.calls(), before);
}

/// `WEAVE-remove`: a weave no card waits in is removed while a card waits in
/// another.
#[test]
fn weave_remove_a_weave_no_card_waits_in_is_removed() {
    let (mut kit, _fake, registry, _card) = waiting();

    remove(&mut kit, "forge");

    assert_eq!(weave_ids(&registry), ["press"]);
}

/// `WEAVE-remove`: once the card's wait has ended, the weave is removed.
#[test]
fn weave_remove_a_weave_is_removed_once_the_cards_wait_has_ended() {
    let (mut kit, _fake, registry, card) = waiting();
    let wake = Change::Wake {
        card: TaskId::numbered(card),
        to: WakeTo::Finished,
    };
    kit.store
        .clone()
        .append(&by(Writer::Person, wake))
        .expect("the wake");

    remove(&mut kit, "press");

    assert_eq!(weave_ids(&registry), ["forge"]);
}

/// `WEAVE-remove`: the card that waits in a weave is found from the ledger,
/// and none is found in a weave no card waits in.
#[rstest]
#[case("press", true)]
#[case("forge", false)]
fn weave_remove_the_card_that_waits_in_a_weave_is_found(#[case] weave: &str, #[case] found: bool) {
    let (kit, _fake, _registry, card) = waiting();

    let waits = card_waiting_in(&ledger(&kit), weave);

    assert_eq!(waits, found.then(|| TaskId::numbered(card)));
}

/// `WEAVE-remove`: a store that cannot be read refuses the removal.
#[test]
fn weave_remove_a_store_that_cannot_be_read_refuses_the_removal() {
    let (mut kit, _fake, registry, _card) = desk();
    kit.store.fail_reads(true);

    remove(&mut kit, "forge");

    assert_eq!(weave_ids(&registry), ["forge", "press"]);
}
