// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The status screen's view: every card with one status, what needs the
//! person first, the ended last and newest first.

mod common;

use common::{added, drafted, kit_over, moved, settings};
use thread_flow_domain::commitment::{Move, Party};
use thread_flow_domain::entry::Change;
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::Doer;
use thread_flow_protocol::{Status, View, ViewRef};

fn statuses(entries: &[thread_flow_domain::entry::Entry]) -> Vec<(u64, Status)> {
    let mut kit = kit_over(settings(), entries);
    match kit.show(ViewRef::Status).as_slice() {
        [View::Status(view)] => view.cards.iter().map(|c| (c.number, c.status)).collect(),
        other => panic!("the status view, not {other:?}"),
    }
}

#[test]
fn each_card_gets_its_status_and_the_open_come_before_the_ended() {
    let drop = common::by(
        thread_flow_domain::entry::Writer::Person,
        Change::Drop {
            task: TaskId::numbered(3),
        },
    );
    let got = statuses(&[
        added("ended first", Doer::Person),
        drafted("still a draft", Doer::Person),
        added("mine to do", Doer::Person),
        added("left by its doer", Doer::Person),
        drop,
        added("ended second", Doer::Person),
        moved(0, Party::Requester, Move::Withdraw),
        moved(4, Party::Performer, Move::Decline),
    ]);
    assert_eq!(
        got,
        vec![
            (1, Status::Draft),
            (2, Status::NeedsYou),
            (3, Status::NoDoer),
            (4, Status::Stopped),
            (0, Status::Withdrawn),
        ]
    );
}

#[test]
fn with_no_card_the_status_view_is_empty() {
    assert!(statuses(&[]).is_empty());
}

#[test]
fn a_card_after_a_draft_keeps_its_own_requester() {
    let characters = common::added_by(
        thread_flow_domain::entry::Writer::Character(String::from(common::CHARACTER)),
        "the character's question",
        Doer::Person,
    );
    let mut kit = kit_over(
        settings(),
        &[drafted("the person's draft", Doer::Person), characters],
    );
    let card = kit.card(1);
    assert_eq!(
        card.requester,
        thread_flow_protocol::Who::Character {
            name: String::from(common::CHARACTER)
        }
    );
    assert_eq!(kit.card(0).requester, thread_flow_protocol::Who::Person);
}
