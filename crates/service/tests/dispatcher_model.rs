// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The dispatcher as a Stateright model: the choice of a doer and the claim
//! that makes exactly one owner (`DSP-strategy`, `ASG-one`, `ASG-claim`).
//!
//! The model is deliberately small: two cards, three doers, and no waiting.
//! It checks the six invariants in `design/seams/dispatch.md`, and the same
//! transitions are played against `AssignmentLedger` and `dispatch::changes`
//! so the model cannot drift from the shipped code.

mod common;

use std::time::Duration;

use stateright::{Checker, Model, Property};
use thread_flow_domain::assignment::{AssignmentLedger, AssignmentState, ClaimTo};
use thread_flow_domain::entry::{Change, Writer};
use thread_flow_domain::graph::TaskId;
use thread_flow_domain::task::{Doer, Needs};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::{DoerId, DoerInfo, Store};
use thread_flow_service::cards;
use thread_flow_service::dispatch;
use thread_flow_service::doers::{self, Record, Strategy};

/// What one character in the model can do, cost, and hold at once.
#[derive(Clone, Copy, Debug)]
struct WorkerSpec {
    name: &'static str,
    model: &'static str,
    capabilities: &'static [&'static str],
    free_now: bool,
    cost: f64,
    capacity: usize,
}

/// Three equal-cost characters: two can write, one only codes.
const WORKERS: [WorkerSpec; 3] = [
    WorkerSpec {
        name: "alpha",
        model: "alpha-model",
        capabilities: &["write text"],
        free_now: true,
        cost: 1.0,
        capacity: 1,
    },
    WorkerSpec {
        name: "beta",
        model: "beta-model",
        capabilities: &["write text"],
        free_now: true,
        cost: 1.0,
        capacity: 1,
    },
    WorkerSpec {
        name: "coder",
        model: "coder-model",
        capabilities: &["write code"],
        free_now: true,
        cost: 1.0,
        capacity: 1,
    },
];

/// The two cards' needs. Both are the same, so a choice is a real choice.
const CARD_NEEDS: [&[&str]; 2] = [&["write text"], &["write text"]];

/// The strategy whose equal-cost order the model checks.
const STRATEGY: Strategy = Strategy::Cheapest;

/// Where a card is in its assignment's life.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Phase {
    /// No dispatch has looked at it.
    Pending,
    /// Dispatch offered it to one doer.
    Offered,
    /// A claim took the offer.
    Claimed,
    /// The run holds the claim.
    Running,
    /// The run finished with its work.
    Finished,
    /// The run failed without it.
    Failed,
    /// The doer gave the claim back.
    Released,
}

impl Phase {
    fn is_live(self) -> bool {
        matches!(self, Phase::Claimed | Phase::Running)
    }

    fn is_held(self) -> bool {
        matches!(self, Phase::Offered | Phase::Claimed | Phase::Running)
    }

    fn is_ended(self) -> bool {
        matches!(self, Phase::Finished | Phase::Failed | Phase::Released)
    }
}

/// One card's owner and the reads and claims around it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CardState {
    phase: Phase,
    offer: Option<usize>,
    claims: Vec<usize>,
    reads: Vec<usize>,
    crashed: bool,
}

impl CardState {
    fn pending() -> CardState {
        CardState {
            phase: Phase::Pending,
            offer: None,
            claims: Vec::new(),
            reads: Vec::new(),
            crashed: false,
        }
    }
}

/// The whole model state.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct DispatcherState {
    cards: Vec<CardState>,
}

/// One step the dispatcher or a run can take.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Action {
    /// Dispatch every pending card, in card order.
    Dispatch,
    /// The atomically checked claim from `offered` to `claimed`.
    Claim(usize),
    /// The broken chip's first step: read the offer.
    Read(usize, usize),
    /// The broken chip's second step: write a claim from a stale read.
    Write(usize, usize),
    /// A claim starts, or a crashed claim recovers.
    Start(usize),
    /// The run's process stops after the claim.
    Crash(usize),
    /// The run finishes with its work.
    Finish(usize),
    /// The run fails without it.
    Fail(usize),
    /// The doer gives the claim back.
    Release(usize),
}

/// The dispatcher, correct or with its claim split into two steps.
#[derive(Clone, Debug)]
struct DispatcherModel {
    split_claim: bool,
}

impl DispatcherModel {
    fn correct() -> DispatcherModel {
        DispatcherModel { split_claim: false }
    }

    fn split() -> DispatcherModel {
        DispatcherModel { split_claim: true }
    }
}

fn doer_info(worker: &WorkerSpec) -> DoerInfo {
    DoerInfo {
        who: DoerId::Character {
            name: worker.name.to_owned(),
            model: worker.model.to_owned(),
        },
        capabilities: worker
            .capabilities
            .iter()
            .map(|cap| (*cap).to_owned())
            .collect(),
        meets_every_need: false,
        free_now: worker.free_now,
        cost: worker.cost,
    }
}

fn cast(reversed: bool) -> Vec<DoerInfo> {
    if reversed {
        WORKERS.iter().rev().map(doer_info).collect()
    } else {
        WORKERS.iter().map(doer_info).collect()
    }
}

fn needs(at: usize) -> Vec<String> {
    CARD_NEEDS
        .get(at)
        .map(|needs| needs.iter().map(|need| (*need).to_owned()).collect())
        .unwrap_or_default()
}

fn can_do(worker: usize, at: usize) -> bool {
    let Some(spec) = WORKERS.get(worker) else {
        return false;
    };
    CARD_NEEDS.get(at).is_some_and(|needs| {
        needs.iter().all(|need| {
            spec.capabilities
                .iter()
                .any(|cap| cap.eq_ignore_ascii_case(need))
        })
    })
}

fn worker_index(who: &DoerId) -> Option<usize> {
    match who {
        DoerId::Character { name, .. } => WORKERS.iter().position(|worker| worker.name == name),
        DoerId::Person => None,
    }
}

fn load(state: &DispatcherState, worker: usize) -> usize {
    state
        .cards
        .iter()
        .filter(|card| card.phase.is_live())
        .map(|card| card.claims.iter().filter(|claim| **claim == worker).count())
        .sum()
}

fn record_of(state: &DispatcherState, without: Option<usize>) -> Record {
    let mut record = Record::new();
    state.cards.iter().enumerate().for_each(|(at, card)| {
        if Some(at) == without {
            return;
        }
        if let Some(worker) = card.offer {
            record.add(
                &doer_info(&WORKERS[worker]).who,
                card.phase.is_held(),
                false,
            );
        }
    });
    record
}

fn one_owner(_: &DispatcherModel, state: &DispatcherState) -> bool {
    state.cards.iter().all(|card| {
        if card.phase.is_live() {
            card.claims.len() == 1
        } else {
            card.claims.is_empty()
        }
    })
}

fn owner_has_capability(_: &DispatcherModel, state: &DispatcherState) -> bool {
    state
        .cards
        .iter()
        .enumerate()
        .all(|(at, card)| card.claims.iter().all(|worker| can_do(*worker, at)))
}

fn owner_has_availability(_: &DispatcherModel, state: &DispatcherState) -> bool {
    (0..WORKERS.len()).all(|worker| {
        let spec = WORKERS[worker];
        load(state, worker) <= spec.capacity && (load(state, worker) == 0 || spec.free_now)
    })
}

fn end_releases_claim(_: &DispatcherModel, state: &DispatcherState) -> bool {
    state
        .cards
        .iter()
        .all(|card| !card.phase.is_ended() || card.claims.is_empty())
}

fn equal_cost_order(_: &DispatcherModel, state: &DispatcherState) -> bool {
    if state.cards.iter().any(|card| card.phase.is_ended()) {
        return true;
    }
    state.cards.iter().enumerate().all(|(at, card)| {
        let Some(offer) = card.offer else {
            return true;
        };
        if !matches!(card.phase, Phase::Offered | Phase::Claimed | Phase::Running) {
            return true;
        }
        let record = record_of(state, Some(at));
        doers::choose_with(&needs(at), &cast(true), &record, STRATEGY, None)
            .ok()
            .and_then(|suggestion| suggestion.chosen)
            .and_then(|chosen| worker_index(&chosen.who))
            == Some(offer)
    })
}

fn crash_recovers_one_owner(_: &DispatcherModel, state: &DispatcherState) -> bool {
    state.cards.iter().all(|card| {
        !card.crashed
            || (matches!(card.phase, Phase::Claimed | Phase::Running)
                && card.claims.len() == 1
                && card.offer == card.claims.first().copied())
    })
}

fn dispatch_reaches_an_owner(_: &DispatcherModel, state: &DispatcherState) -> bool {
    state.cards.iter().any(|card| card.phase.is_held())
}

fn a_crashed_claim_resumes(_: &DispatcherModel, state: &DispatcherState) -> bool {
    state
        .cards
        .iter()
        .any(|card| card.crashed && card.phase == Phase::Running)
}

impl Model for DispatcherModel {
    type State = DispatcherState;
    type Action = Action;

    fn init_states(&self) -> Vec<Self::State> {
        vec![DispatcherState {
            cards: (0..CARD_NEEDS.len())
                .map(|_| CardState::pending())
                .collect(),
        }]
    }

    fn actions(&self, state: &Self::State, actions: &mut Vec<Self::Action>) {
        if state.cards.iter().any(|card| card.phase == Phase::Pending) {
            actions.push(Action::Dispatch);
        }
        for (at, card) in state.cards.iter().enumerate() {
            match card.phase {
                Phase::Offered if self.split_claim => {
                    (0..WORKERS.len()).for_each(|worker| {
                        if can_do(worker, at) && !card.reads.contains(&worker) {
                            actions.push(Action::Read(at, worker));
                        }
                    });
                }
                Phase::Offered => actions.push(Action::Claim(at)),
                Phase::Claimed => {
                    actions.push(Action::Start(at));
                    if !card.crashed {
                        actions.push(Action::Crash(at));
                    }
                    actions.push(Action::Finish(at));
                    actions.push(Action::Fail(at));
                    actions.push(Action::Release(at));
                }
                Phase::Running => {
                    actions.push(Action::Finish(at));
                    actions.push(Action::Fail(at));
                    actions.push(Action::Release(at));
                }
                Phase::Pending | Phase::Finished | Phase::Failed | Phase::Released => {}
            }
            if self.split_claim
                && matches!(card.phase, Phase::Offered | Phase::Claimed)
                && card.claims.len() < 2
            {
                card.reads
                    .iter()
                    .for_each(|worker| actions.push(Action::Write(at, *worker)));
            }
        }
    }

    fn next_state(&self, last_state: &Self::State, action: Self::Action) -> Option<Self::State> {
        let mut state = last_state.clone();
        match action {
            Action::Dispatch => {
                let mut record = record_of(&state, None);
                for (at, card) in state.cards.iter_mut().enumerate() {
                    if card.phase != Phase::Pending {
                        continue;
                    }
                    let chosen =
                        doers::choose_with(&needs(at), &cast(false), &record, STRATEGY, None)
                            .ok()?
                            .chosen?;
                    let worker = worker_index(&chosen.who)?;
                    card.phase = Phase::Offered;
                    card.offer = Some(worker);
                    card.claims.clear();
                    card.reads.clear();
                    card.crashed = false;
                    record.add(&chosen.who, true, false);
                }
                Some(state)
            }
            Action::Claim(at) => {
                let card = state.cards.get_mut(at)?;
                if card.phase != Phase::Offered {
                    return None;
                }
                let worker = card.offer?;
                card.phase = Phase::Claimed;
                card.claims = vec![worker];
                Some(state)
            }
            Action::Read(at, worker) => {
                let card = state.cards.get_mut(at)?;
                if card.phase != Phase::Offered
                    || !can_do(worker, at)
                    || card.reads.contains(&worker)
                {
                    return None;
                }
                card.reads.push(worker);
                Some(state)
            }
            Action::Write(at, worker) => {
                let card = state.cards.get_mut(at)?;
                if !matches!(card.phase, Phase::Offered | Phase::Claimed) {
                    return None;
                }
                let read = card.reads.iter().position(|read| *read == worker)?;
                card.reads.remove(read);
                card.phase = Phase::Claimed;
                card.claims.push(worker);
                Some(state)
            }
            Action::Start(at) => {
                let card = state.cards.get_mut(at)?;
                if card.phase != Phase::Claimed {
                    return None;
                }
                card.phase = Phase::Running;
                Some(state)
            }
            Action::Crash(at) => {
                let card = state.cards.get_mut(at)?;
                if card.phase != Phase::Claimed || card.crashed {
                    return None;
                }
                card.crashed = true;
                Some(state)
            }
            Action::Finish(at) => {
                let card = state.cards.get_mut(at)?;
                if !matches!(card.phase, Phase::Claimed | Phase::Running) {
                    return None;
                }
                card.phase = Phase::Finished;
                card.claims.clear();
                card.reads.clear();
                card.crashed = false;
                Some(state)
            }
            Action::Fail(at) => {
                let card = state.cards.get_mut(at)?;
                if !matches!(card.phase, Phase::Claimed | Phase::Running) {
                    return None;
                }
                card.phase = Phase::Failed;
                card.claims.clear();
                card.reads.clear();
                card.crashed = false;
                Some(state)
            }
            Action::Release(at) => {
                let card = state.cards.get_mut(at)?;
                if !matches!(card.phase, Phase::Claimed | Phase::Running) {
                    return None;
                }
                card.phase = Phase::Released;
                card.claims.clear();
                card.reads.clear();
                card.crashed = false;
                Some(state)
            }
        }
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("one_owner", one_owner),
            Property::always("owner_has_capability", owner_has_capability),
            Property::always("owner_has_availability", owner_has_availability),
            Property::always("end_releases_claim", end_releases_claim),
            Property::always("equal_cost_order", equal_cost_order),
            Property::always("crash_recovers_one_owner", crash_recovers_one_owner),
            Property::sometimes("dispatch_reaches_an_owner", dispatch_reaches_an_owner),
            Property::sometimes("a_crashed_claim_resumes", a_crashed_claim_resumes),
        ]
    }

    fn within_boundary(&self, state: &Self::State) -> bool {
        state.cards.iter().all(|card| {
            card.reads.len() <= WORKERS.len()
                && card.claims.len() <= 2
                && card.offer.is_none_or(|worker| worker < WORKERS.len())
        })
    }
}

fn card_id(at: usize) -> TaskId {
    TaskId::numbered(u64::try_from(at).expect("a card number that fits"))
}

fn doer_name(doer: &Doer) -> &str {
    match doer {
        Doer::Person => "person",
        Doer::Character { model } => model,
        Doer::Nobody => "nobody",
    }
}

fn board() -> cards::Board {
    let a_need = common::by(
        Writer::Person,
        Change::Needs {
            task: card_id(0),
            needs: Needs::new(needs(0)).expect("the model's first need"),
        },
    );
    let another_need = common::by(
        Writer::Person,
        Change::Needs {
            task: card_id(1),
            needs: Needs::new(needs(1)).expect("the model's second need"),
        },
    );
    let entries = [
        common::added("write one", Doer::Nobody),
        a_need,
        common::added("write two", Doer::Nobody),
        another_need,
    ];
    let mut store = MemoryStore::new();
    entries.iter().for_each(|entry| {
        store
            .append(entry)
            .expect("the store keeps the test's entry")
    });
    cards::load(&store).expect("the board replays")
}

fn dispatch_into(ledger: &mut AssignmentLedger) {
    let board = board();
    let changes = dispatch::changes(&board, &cast(false), STRATEGY, None, common::at())
        .expect("dispatch makes the changes");
    changes
        .iter()
        .filter(|change| matches!(change, Change::Assign { .. }))
        .for_each(|change| {
            ledger
                .apply(change, common::at())
                .expect("the ledger takes the offer")
        });
}

fn real_change(action: &Action, ledger: &AssignmentLedger) -> Option<Change> {
    match action {
        Action::Claim(at) => Some(Change::claim(
            ledger
                .claim(card_id(*at), ClaimTo::Claimed)
                .expect("the ledger makes a claim"),
        )),
        Action::Start(at) => Some(Change::claim(
            ledger
                .claim(card_id(*at), ClaimTo::Running)
                .expect("the ledger starts a claim"),
        )),
        Action::Finish(at) => Some(Change::Finish { card: card_id(*at) }),
        Action::Fail(at) => Some(Change::Fail { card: card_id(*at) }),
        Action::Release(at) => Some(Change::Release { card: card_id(*at) }),
        Action::Dispatch | Action::Read(_, _) | Action::Write(_, _) | Action::Crash(_) => None,
    }
}

fn assert_matches(state: &DispatcherState, ledger: &AssignmentLedger) {
    state.cards.iter().enumerate().for_each(|(at, card)| {
        let id = card_id(at);
        let real = ledger.assignment(id);
        let expected = match card.phase {
            Phase::Pending => None,
            Phase::Offered => Some(AssignmentState::Offered),
            Phase::Claimed => Some(AssignmentState::Claimed),
            Phase::Running => Some(AssignmentState::Running),
            Phase::Finished => Some(AssignmentState::Finished),
            Phase::Failed => Some(AssignmentState::Failed),
            Phase::Released => Some(AssignmentState::Released),
        };
        assert_eq!(
            real.map(|assignment| assignment.state()),
            expected,
            "card {at}"
        );
        if card.phase.is_live() {
            let owner = card.claims.first().expect("a live card has one owner");
            let assignment = real.expect("a live card has an assignment");
            assert_eq!(doer_name(assignment.doer()), WORKERS[*owner].name);
            assert_eq!(card.claims.len(), 1);
        } else if card.phase == Phase::Offered {
            let offer = card.offer.expect("an offered card names its doer");
            let assignment = real.expect("an offered card has an assignment");
            assert_eq!(doer_name(assignment.doer()), WORKERS[offer].name);
            assert!(card.claims.is_empty());
        } else {
            assert!(card.claims.is_empty(), "an ended card keeps no claim");
        }
    });
}

#[test]
fn the_dispatcher_model_keeps_six_invariants_within_its_budget() {
    let checker = DispatcherModel::correct()
        .checker()
        .target_max_depth(10)
        .timeout(Duration::from_secs(10))
        .spawn_bfs()
        .join();
    checker.assert_properties();
    assert!(checker.unique_state_count() > 0);
}

#[test]
fn the_model_and_the_ledger_agree_on_every_step() {
    let model = DispatcherModel::correct();
    let mut state = model.init_states().remove(0);
    let mut ledger = AssignmentLedger::new();
    let script = [
        Action::Dispatch,
        Action::Claim(0),
        Action::Crash(0),
        Action::Start(0),
        Action::Finish(0),
        Action::Claim(1),
        Action::Start(1),
        Action::Release(1),
    ];
    script.into_iter().for_each(|action| {
        if action == Action::Dispatch {
            dispatch_into(&mut ledger);
        } else if let Some(change) = real_change(&action, &ledger) {
            ledger
                .apply(&change, common::at())
                .expect("the ledger applies the step");
        }
        state = model
            .next_state(&state, action.clone())
            .expect("the model takes the step");
        assert_matches(&state, &ledger);
    });
    assert_eq!(
        ledger.assignments().count(),
        2,
        "every card has an assignment"
    );
}

#[test]
fn a_claim_split_into_read_and_write_gives_two_owners() {
    let checker = DispatcherModel::split()
        .checker()
        .target_max_depth(8)
        .timeout(Duration::from_secs(10))
        .spawn_bfs()
        .join();
    checker.assert_discovery(
        "one_owner",
        vec![
            Action::Dispatch,
            Action::Read(0, 0),
            Action::Read(0, 1),
            Action::Write(0, 0),
            Action::Write(0, 1),
        ],
    );
}
