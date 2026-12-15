// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! What the models cost: each request a run makes
//! is one entry on the card the run serves, the card shows its cost with its
//! parts, and the status screen shows the spend for each key and character.

mod common;

use common::{CHARACTER, Kit, at, kit_up, part_of};
use rstest::rstest;
use std::time::{Duration, SystemTime};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::usage::{CallEnd, Caller, MicroUsd, ModelCall, ModelUse, Priced, Usage};
use thread_flow_ports::Store;
use thread_flow_ports::host::ToHost;
use thread_flow_protocol::{
    CharacterSpend, CostView, DoerChoice, Intent, KeySpend, SpendView, View, ViewRef,
};
use thread_flow_service::cards::spend;
use thread_flow_service::runs::run_id;

const DAY: u64 = 86_400;

/// One request to `model` that cost `micros`, billed.
fn request(model: &str, micros: u64) -> ModelUse {
    ModelUse {
        model: model.to_owned(),
        served_by: Some(String::from("DeepSeek")),
        tier: None,
        usage: Usage {
            input_tokens: 100,
            output_tokens: 20,
            ..Usage::one(Priced::Billed(MicroUsd::new(micros)))
        },
    }
}

fn cheap() -> ModelUse {
    request("openrouter/deepseek/flash", 40)
}

/// A call of the run `run` on `card` at `when`, by `character`.
fn call(when: SystemTime, card: u64, character: Option<&str>, used: ModelUse) -> ModelCall {
    ModelCall {
        at: when,
        caller: Caller::Run {
            run: run_id(card),
            card: Some(TaskId::numbered(card)),
            character: character.map(str::to_owned),
        },
        used,
        ended: CallEnd::Answered,
    }
}

/// The model door keeps one call of the character's run on `card`.
fn made(kit: &mut Kit, card: u64, used: ModelUse) {
    let call = call(at(), card, Some(CHARACTER), used);
    kit.store.keep_call(&call).expect("the store keeps a call");
}

/// A kit with a character's card at work.
fn working() -> (Kit, u64) {
    let mut kit = kit_up();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    (kit, card)
}

/// A kit with the card maker at work on a new card.
fn drafting() -> (Kit, u64) {
    let mut kit = kit_up();
    let views = kit.intent(Intent::Say {
        card: None,
        text: String::from("ask everyone to come"),
        request: String::from("k1"),
    });
    match views.first() {
        Some(View::Go {
            view: ViewRef::Card { number },
        }) => (kit, *number),
        other => panic!("a say goes to its card, not {other:?}"),
    }
}

fn cost_of(micros: u64, requests: u64) -> CostView {
    CostView {
        requests,
        micro_usd: micros,
        input_tokens: 100 * requests,
        output_tokens: 20 * requests,
        ..CostView::default()
    }
}

fn status(kit: &mut Kit) -> SpendView {
    match kit.show(ViewRef::Status).first() {
        Some(View::Status(view)) => view.spend.clone(),
        other => panic!("the status view, not {other:?}"),
    }
}

// For whom a run's calls are made.

/// The character the last run the host was told to start belongs to.
fn character_of_the_run(kit: &Kit) -> Option<String> {
    match kit.host.records().pop() {
        Some(ToHost::Run { character, .. }) => character,
        other => panic!("a run starts, not {other:?}"),
    }
}

/// A run carries the character that does its card, so its calls count as that
/// character's (`CORE-usage`).
#[test]
fn a_doers_run_names_the_card_s_own_character() {
    let (kit, _) = working();

    assert_eq!(character_of_the_run(&kit), Some(String::from(CHARACTER)));
}

#[test]
fn the_card_makers_run_names_no_character_since_the_person_asked() {
    let (kit, _) = drafting();

    assert_eq!(character_of_the_run(&kit), None);
}

#[test]
fn an_explanations_run_names_no_character_since_the_person_pressed_the_question() {
    let (mut kit, card) = working();
    kit.intent(Intent::Explain { card });

    assert_eq!(character_of_the_run(&kit), None);
}

// The card's cost.

#[test]
fn a_card_with_no_request_shows_no_cost() {
    let (mut kit, card) = working();

    assert_eq!(kit.card(card).cost, None);
}

#[test]
fn a_cards_cost_sums_its_requests_and_adds_no_line_to_its_history() {
    let (mut kit, card) = working();
    let history = kit.card(card).history.len();

    made(&mut kit, card, cheap());
    made(&mut kit, card, request("openrouter/deepseek/flash", 2));

    let view = kit.card(card);
    assert_eq!(view.cost, Some(cost_of(42, 2)));
    assert_eq!(view.history.len(), history);
}

/// A card's cost counts its own requests and those of every task part of it
/// (`CORE-usage`).
#[test]
fn a_cards_cost_counts_the_cards_part_of_it() {
    let mut kit = common::kit_over(
        common::settings(),
        &[
            common::added("the gathering", common::character()),
            common::added("the invitations", common::character()),
            part_of(1, 0),
        ],
    );
    made(&mut kit, 1, cheap());

    assert_eq!(kit.card(0).cost, Some(cost_of(40, 1)));
}

// The spend for each key and each character.

/// The UTC midnight `days` after 2026-11-01, a Sunday.
fn november(day: u64) -> SystemTime {
    // 2026-11-01T00:00:00Z.
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_793_491_200 + (day - 1) * DAY)
}

#[rstest]
// 2026-11-18 is a Wednesday: its week began on Monday the 16th.
#[case::today(november(18) + Duration::from_secs(3600), (1, 1, 1))]
#[case::this_week_not_today(november(16), (0, 1, 1))]
#[case::this_month_not_this_week(november(15), (0, 0, 1))]
#[case::last_month(november(1) - Duration::from_secs(1), (0, 0, 0))]
fn a_request_counts_in_the_utc_day_week_from_monday_and_month_it_fell_in(
    #[case] when: SystemTime,
    #[case] counted: (u64, u64, u64),
) {
    let now = november(18) + Duration::from_secs(12 * 3600);
    let calls = [call(when, 0, Some(CHARACTER), cheap())];

    let view = spend(&calls, now);

    let requests = view.keys.first().map_or((0, 0, 0), |key| {
        (key.today.requests, key.week.requests, key.month.requests)
    });
    assert_eq!(requests, counted);
}

#[test]
fn the_spend_has_one_row_for_each_key_and_each_character_by_name() {
    let now = november(18);
    let calls = [
        call(now, 0, Some(CHARACTER), cheap()),
        call(now, 0, Some("ada"), request("anthropic/haiku", 5)),
        call(now, 0, None, request("openrouter/x", 1)),
    ];

    let view = spend(&calls, now);

    assert_eq!(
        view,
        SpendView {
            keys: vec![
                KeySpend {
                    key: String::from("anthropic"),
                    today: cost_of(5, 1),
                    week: cost_of(5, 1),
                    month: cost_of(5, 1),
                },
                KeySpend {
                    key: String::from("openrouter"),
                    today: cost_of(41, 2),
                    week: cost_of(41, 2),
                    month: cost_of(41, 2),
                },
            ],
            characters: vec![
                CharacterSpend {
                    name: String::from("ada"),
                    month: cost_of(5, 1),
                },
                CharacterSpend {
                    name: String::from(CHARACTER),
                    month: cost_of(40, 1),
                },
            ],
        }
    );
}

#[test]
fn the_status_screen_shows_the_spend_of_the_requests_so_far() {
    let (mut kit, card) = working();
    made(&mut kit, card, cheap());

    let view = status(&mut kit);

    assert_eq!(
        view.keys.first().map(|key| (key.key.as_str(), key.today)),
        Some(("openrouter", cost_of(40, 1)))
    );
}
