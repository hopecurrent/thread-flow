// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The accept's guarantee, over a real repository and the real git adapter
//! (`GATE-run`, `GATE-fresh`, `MERGE-once`): the person's accept merges
//! exactly the sha whose gate had just gone green, once, and the app refuses
//! an accept whose evidence is absent, red, or for another sha, naming the
//! sha it read.
//!
//! The app holds no tree (ADR 0034): the adapter knows the card's folder on
//! its own and follows no folder registry, and the gate's outcome and the
//! merge are the app's own records (`GATE-fresh`).

mod common;
#[path = "common/desk.rs"]
mod desk;

use desk::Desk;
use thread_flow_domain::entry::Change;
use thread_flow_protocol::{Action, ErrorKind, GateOutcome, Intent, StateName, View};
use thread_flow_service::core::Event;

/// The person accepts the card, as their move does, answering the views.
fn accept(desk: &mut Desk, card: u64) -> Vec<View> {
    desk.core.handle(Event::Intent(Intent::Move {
        card,
        action: Action::Accept,
    }))
}

/// The refusal in `views`, which must be one, with its words.
fn refusal(views: &[View]) -> String {
    let [View::Failed(failed)] = views else {
        panic!("a refusal, not {views:?}");
    };
    assert_eq!(failed.error, ErrorKind::Refused, "{failed:?}");
    failed.text.clone()
}

/// Whether the store keeps one merge of `sha` on the folder's branch, for the
/// card (`MERGE-once`).
fn merged(desk: &Desk, card: u64, sha: &str) -> bool {
    desk.entries().iter().any(|entry| {
        matches!(
            &entry.change,
            Change::Merge { card: about, branch, sha: landed, .. }
                if about.number() == card && branch == "main" && landed == sha
        )
    })
}

/// `GATE-run`, `MERGE-once`: work in the card's place waits on its gate, and
/// only the person's accept lands it. The accept merges exactly the sha whose
/// gate had just gone green, and one merge key merges once.
#[test]
fn merge_once_a_green_gate_and_the_accept_merge_one_sha() {
    let mut desk = Desk::new("accept-merge");
    let card = desk.card();
    let head = desk.work(card);
    desk.pass(card);

    // The gate went green for the place's head; the work waits and the person
    // may accept it, and nothing has merged yet.
    let ready = desk.view(card);
    let gate = ready.gate.expect("the card shows its gate");
    assert_eq!(gate.outcome, GateOutcome::Green);
    assert_eq!(gate.sha, head, "the gate ran on the place's head");
    assert!(
        ready.actions.contains(&Action::Accept),
        "{:?}",
        ready.actions
    );
    assert!(
        ready
            .change
            .as_ref()
            .is_some_and(|change| change.text.contains("+after")),
        "the change is shown"
    );
    assert!(
        !merged(&desk, card, &head),
        "nothing merges before the accept"
    );

    // The person's accept merges exactly that sha, once, on the folder's
    // branch: no second merge, and no merge of any other sha.
    let landed = accept(&mut desk, card);
    assert!(
        !landed.iter().any(|view| matches!(view, View::Failed(_))),
        "{landed:?}"
    );
    assert_eq!(desk.view(card).state, StateName::Accepted);
    assert_eq!(
        desk.merges(),
        vec![(card, String::from("main"), head.clone())],
        "one merge of exactly the head sha"
    );
}

/// `GATE-fresh`: the app refuses an accept whose evidence is absent, red, or
/// for another sha, names the sha it read, and merges nothing.
#[test]
fn gate_fresh_an_absent_red_or_stale_gate_refuses_the_accept_and_names_the_sha() {
    let mut desk = Desk::new("accept-refused");

    // A card whose run pushed a place, and whose gate has not run.
    let absent = desk.card();
    let absent_head = desk.work(absent);
    let text = refusal(&accept(&mut desk, absent));
    assert!(text.contains(&absent_head), "{text}");
    assert!(text.contains("no entry"), "{text}");
    assert!(!merged(&desk, absent, &absent_head), "nothing merges");

    // A card whose gate ran and went red.
    let red = desk.card();
    let red_head = desk.work(red);
    desk.core.handle(Event::Ran {
        card: red,
        id: thread_flow_service::runs::gate_question(red),
        outcome: thread_flow_ports::host::Outcome::Ran {
            code: Some(1),
            output: String::from("a test failed"),
        },
    });
    let text = refusal(&accept(&mut desk, red));
    assert!(text.contains(&red_head), "{text}");
    assert!(text.contains("red"), "{text}");
    assert!(!merged(&desk, red, &red_head), "nothing merges");

    // A card whose gate went green for a sha its place has since moved past.
    let stale = desk.card();
    desk.work(stale);
    desk.pass(stale);
    let place = desk.scratch.join(&format!("places/{stale}"));
    common::put(&place.join("later.txt"), "later\n");
    common::git(&place, &["add", "--all"]);
    common::git(&place, &["commit", "--quiet", "-m", "later"]);
    let newer = common::git(&place, &["rev-parse", "HEAD"]);
    let text = refusal(&accept(&mut desk, stale));
    assert!(text.contains(&newer), "{text}");
    assert!(text.contains("not the place's head"), "{text}");
    assert!(!merged(&desk, stale, &newer), "nothing merges");
}
