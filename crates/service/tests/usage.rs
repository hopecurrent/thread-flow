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

use common::{
    CHARACTER, Kit, added, at, by, character_writer, kit_over, kit_up, part_of, settings,
};
use rstest::rstest;
use std::time::{Duration, SystemTime};
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::Doer;
use thread_flow_domain::usage::{MicroUsd, ModelUse, Priced, Usage};
use thread_flow_ports::host::FromHost;
use thread_flow_protocol::{
    CharacterSpend, CostView, DoerChoice, Intent, KeySpend, Part, SpendView, View, ViewRef,
};
use thread_flow_service::cards::spend;
use thread_flow_service::runs::{draft_id, explain_id, run_id};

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

/// The host tells the core of one request on `run`.
fn told(kit: &mut Kit, run: &str, used: ModelUse) -> Vec<View> {
    kit.host_says(FromHost::Used {
        run: run.to_owned(),
        used,
    })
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

fn last_change(kit: &Kit) -> Option<Entry> {
    kit.store.appended().last().cloned()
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

// Recording each request.

/// The service writes one use entry for each model request a run tells it of, on the
/// card the run serves, written by the character that made it (`CORE-usage`).
#[test]
fn a_doers_request_is_one_entry_on_its_card_written_as_the_doer() {
    let (mut kit, card) = working();

    let views = told(&mut kit, &run_id(card), cheap());

    assert_eq!(views, vec![View::Changed]);
    assert_eq!(
        last_change(&kit),
        Some(Entry {
            writer: character_writer(),
            at: at(),
            change: Change::Use {
                task: TaskId::numbered(card),
                run: run_id(card),
                used: cheap(),
            },
        })
    );
}

#[test]
fn a_doers_request_is_written_as_the_card_s_own_character_not_the_persons() {
    let ada = Doer::Character {
        model: String::from("ada"),
    };
    let mut kit = kit_over(settings(), &[added("the work", ada)]);
    kit.ready();

    told(&mut kit, &run_id(0), cheap());

    assert_eq!(
        last_change(&kit).map(|entry| entry.writer),
        Some(Writer::Character(String::from("ada")))
    );
}

#[test]
fn the_card_makers_request_is_an_entry_on_the_draft_written_as_the_person_who_asked() {
    let (mut kit, card) = drafting();

    told(&mut kit, &draft_id(card), cheap());

    assert_eq!(
        last_change(&kit).map(|entry| (entry.writer, entry.change)),
        Some((
            Writer::Person,
            Change::Use {
                task: TaskId::numbered(card),
                run: draft_id(card),
                used: cheap(),
            }
        ))
    );
}

#[test]
fn an_explanations_request_is_written_as_the_person_who_pressed_the_question() {
    let ada = Doer::Character {
        model: String::from("ada"),
    };
    let mut kit = kit_over(settings(), &[added("the work", ada)]);
    kit.ready();
    kit.intent(Intent::Explain { card: 0 });

    told(&mut kit, &explain_id(0), cheap());

    assert_eq!(
        last_change(&kit).map(|entry| entry.writer),
        Some(Writer::Person)
    );
}

#[test]
fn an_explanations_request_is_an_entry_on_the_card_it_explains() {
    let (mut kit, card) = working();
    kit.intent(Intent::Explain { card });

    told(&mut kit, &explain_id(card), cheap());

    assert_eq!(
        last_change(&kit).map(|entry| entry.change),
        Some(Change::Use {
            task: TaskId::numbered(card),
            run: explain_id(card),
            used: cheap(),
        })
    );
}

#[test]
fn a_request_for_a_run_that_is_not_running_is_a_fault_and_writes_nothing() {
    let (mut kit, card) = working();
    let before = kit.store.appended().len();

    told(&mut kit, &explain_id(card), cheap());

    assert_eq!(kit.store.appended().len(), before);
    assert!(
        kit.faults()
            .iter()
            .any(|(part, _, text)| *part == Part::Host && text.contains("a request's use")),
        "{:?}",
        kit.faults()
    );
}

/// A use whose entry persistence refuses becomes a fault, and the run goes on
/// (`CORE-usage`).
#[test]
fn a_request_the_store_cannot_keep_is_a_fault_and_the_run_goes_on() {
    let (mut kit, card) = working();
    kit.store.fail_appends_after(0);

    let views = told(&mut kit, &run_id(card), cheap());

    assert_eq!(views, vec![View::Changed]);
    assert!(
        kit.faults()
            .iter()
            .any(|(part, at, _)| *part == Part::Store && *at == Some(card))
    );
    assert!(kit.card(card).run != thread_flow_protocol::RunState::Idle);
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

    told(&mut kit, &run_id(card), cheap());
    told(
        &mut kit,
        &run_id(card),
        request("openrouter/deepseek/flash", 2),
    );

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
            by(
                character_writer(),
                Change::Use {
                    task: TaskId::numbered(1),
                    run: run_id(1),
                    used: cheap(),
                },
            ),
        ],
    );

    assert_eq!(kit.card(0).cost, Some(cost_of(40, 1)));
}

// The spend for each key and each character.

/// The UTC midnight `days` after 2026-11-01, a Sunday.
fn november(day: u64) -> SystemTime {
    // 2026-11-01T00:00:00Z.
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_793_491_200 + (day - 1) * DAY)
}

fn used_on(when: SystemTime, writer: Writer, used: ModelUse) -> Entry {
    Entry {
        writer,
        at: when,
        change: Change::Use {
            task: TaskId::numbered(0),
            run: run_id(0),
            used,
        },
    }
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
    let entries = [used_on(when, character_writer(), cheap())];

    let view = spend(&entries, now);

    let requests = view.keys.first().map_or((0, 0, 0), |key| {
        (key.today.requests, key.week.requests, key.month.requests)
    });
    assert_eq!(requests, counted);
}

#[test]
fn the_spend_has_one_row_for_each_key_and_each_character_by_name() {
    let now = november(18);
    let entries = [
        used_on(now, character_writer(), cheap()),
        used_on(
            now,
            Writer::Character(String::from("ada")),
            request("anthropic/haiku", 5),
        ),
        used_on(now, Writer::Person, request("openrouter/x", 1)),
    ];

    let view = spend(&entries, now);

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
    told(&mut kit, &run_id(card), cheap());

    let view = status(&mut kit);

    assert_eq!(
        view.keys.first().map(|key| (key.key.as_str(), key.today)),
        Some(("openrouter", cost_of(40, 1)))
    );
}
