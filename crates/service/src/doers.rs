// SPDX-License-Identifier: LicenseRef-Proprietary
//! Choosing a doer for a card: filter by the needs, score the rest, bind
//! with a reason.

use std::cmp::Ordering;
use thread_flow_domain::graph::Graph;
use thread_flow_domain::task::Doer;
use thread_flow_ports::{DoerId, DoerInfo};

/// The largest reason dispatch writes, in bytes of UTF-8 (`DSP-reason`).
pub const REASON_BYTES: usize = 2_000;

/// The four presets ADR 0012 ships, in the order the person sees them.
pub const PRESETS: [Strategy; 4] = [
    Strategy::CapabilityFirst,
    Strategy::Cheapest,
    Strategy::Fastest,
    Strategy::Balanced,
];

/// How the one is bound from those who passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    /// The order the doers arrived in. Kept for a draft's suggestion, which
    /// asks before the person has chosen a strategy.
    Best,
    /// One of those who passed, picked by this seed, so a test repeats.
    Random(u64),
    /// Capability first, then availability. It needs no price and no weight.
    CapabilityFirst,
    /// The lowest cost, then availability.
    Cheapest,
    /// The first free doer with the least current load.
    Fastest,
    /// A weighted choice over money, time, and social standing (`DSP-balanced`).
    Balanced,
}

impl Strategy {
    /// The preset's id, as the person and the assignment's rule name it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Strategy::Best => "best",
            Strategy::Random(_) => "random",
            Strategy::CapabilityFirst => "capability-first",
            Strategy::Cheapest => "cheapest",
            Strategy::Fastest => "fastest",
            Strategy::Balanced => "balanced",
        }
    }

    /// The preset an id names, when it names one of the four.
    #[must_use]
    pub fn named(name: &str) -> Option<Strategy> {
        PRESETS
            .into_iter()
            .find(|strategy| strategy.name().eq_ignore_ascii_case(name))
    }
}

/// Why a balanced choice cannot be made: its weights are the person's
/// settings, and a missing one is a refusal, never zero (`DSP-balanced`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadWeights {
    /// A weight the person has not set.
    Missing(&'static str),
    /// A weight that is not a finite number.
    Number(&'static str),
    /// A weight below zero.
    Negative(&'static str),
}

impl std::fmt::Display for BadWeights {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BadWeights::Missing(what) => write!(f, "the {what} weight is not set"),
            BadWeights::Number(what) => write!(f, "the {what} weight is not a number"),
            BadWeights::Negative(what) => write!(f, "the {what} weight is below zero"),
        }
    }
}

impl std::error::Error for BadWeights {}

/// What balanced weighs. All three are required: a missing one is a refusal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weights {
    /// How much money matters.
    pub money: f64,
    /// How much time matters.
    pub time: f64,
    /// How much social standing matters.
    pub social: f64,
}

impl Weights {
    /// The person's weights, each one set.
    ///
    /// # Errors
    ///
    /// [`BadWeights`] when one is missing, is not a finite number, or is
    /// below zero.
    pub fn new(
        money: Option<f64>,
        time: Option<f64>,
        social: Option<f64>,
    ) -> Result<Weights, BadWeights> {
        let one = |weight: Option<f64>, what: &'static str| match weight {
            None => Err(BadWeights::Missing(what)),
            Some(value) if !value.is_finite() => Err(BadWeights::Number(what)),
            Some(value) if value < 0.0 => Err(BadWeights::Negative(what)),
            Some(value) => Ok(value),
        };
        Ok(Weights {
            money: one(money, "money")?,
            time: one(time, "time")?,
            social: one(social, "social")?,
        })
    }
}

/// What the entries say about the doers: what each holds, how often the
/// person accepted its cards, and how many cards it was ever given.
#[derive(Clone, Debug, Default)]
pub struct Record {
    cards: Vec<(Doer, bool, bool)>,
}

impl Record {
    /// A record of no cards.
    #[must_use]
    pub fn new() -> Record {
        Record::default()
    }

    /// The record of a task graph, which is built from the entries. A draft
    /// card, and a card with no doer, are nobody's.
    #[must_use]
    pub fn from_graph(graph: &Graph) -> Record {
        let cards = graph
            .ids()
            .into_iter()
            .filter_map(|id| graph.task(id))
            .filter(|task| {
                task.commitment().state() != thread_flow_domain::commitment::State::Draft
                    && task.doer() != &Doer::Nobody
            })
            .map(|task| {
                let state = task.commitment().state();
                (
                    task.doer().clone(),
                    !state.is_ended(),
                    state == thread_flow_domain::commitment::State::Accepted,
                )
            })
            .collect();
        Record { cards }
    }

    /// Adds one card the doer was given: whether it is still held, and
    /// whether the person accepted its work.
    pub fn add(&mut self, doer: &DoerId, held: bool, accepted: bool) {
        self.cards.push((doer.task_doer(), held, accepted));
    }

    fn of(&self, doer: &DoerId) -> Standing {
        let who = doer.task_doer();
        let mut standing = Standing::default();
        for (d, held, accepted) in &self.cards {
            if *d == who {
                standing.given = standing.given.saturating_add(1);
                standing.load = standing.load.saturating_add(usize::from(*held));
                standing.accepted = standing.accepted.saturating_add(usize::from(*accepted));
            }
        }
        standing
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Standing {
    load: usize,
    accepted: usize,
    given: usize,
}

/// A doer who did not pass, and the first need it missed.
#[derive(Clone, Debug, PartialEq)]
pub struct Filtered {
    /// The doer.
    pub doer: DoerInfo,
    /// The need it missed.
    pub missed: String,
}

/// What choosing found.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    /// The doer chosen; none when no doer passed.
    pub chosen: Option<DoerInfo>,
    /// One sentence of why, built from the scores.
    pub reason: String,
    /// The others who passed, best first.
    pub others: Vec<DoerInfo>,
    /// Those who did not pass, in the order given.
    pub filtered: Vec<Filtered>,
}

fn meets(doer: &DoerInfo, need: &str) -> bool {
    doer.meets_every_need
        || doer
            .capabilities
            .iter()
            .any(|c| c.to_lowercase() == need.to_lowercase())
}

/// How the first doer ranks against the second, best first: cost, then free
/// now, then load, then how often accepted, then fairness (fewer cards ever
/// given). Which criterion decided, with it.
fn compare(a: (&DoerInfo, Standing), b: (&DoerInfo, Standing)) -> (Ordering, Criterion) {
    first_step(&[
        (a.0.cost.total_cmp(&b.0.cost), Criterion::Cost),
        (b.0.free_now.cmp(&a.0.free_now), Criterion::Free),
        (a.1.load.cmp(&b.1.load), Criterion::Load),
        (b.1.accepted.cmp(&a.1.accepted), Criterion::Accepted),
        (a.1.given.cmp(&b.1.given), Criterion::Fairness),
        (label(a.0).cmp(label(b.0)), Criterion::Tie),
    ])
}

/// The first criterion that separates two doers, or a tie.
fn first_step(steps: &[(Ordering, Criterion)]) -> (Ordering, Criterion) {
    steps
        .iter()
        .copied()
        .find(|(order, _)| order.is_ne())
        .unwrap_or((Ordering::Equal, Criterion::Tie))
}

/// The criteria `fastest` and `balanced`'s fallback share, with the name
/// last so an equal choice does not depend on the source's order.
fn free_then_load_then_cost(
    a: (&DoerInfo, Standing),
    b: (&DoerInfo, Standing),
    free: Criterion,
) -> [(Ordering, Criterion); 5] {
    [
        (b.0.free_now.cmp(&a.0.free_now), free),
        (a.1.load.cmp(&b.1.load), Criterion::Load),
        (a.0.cost.total_cmp(&b.0.cost), Criterion::Cost),
        (label(a.0).cmp(label(b.0)), Criterion::Tie),
        (Ordering::Equal, Criterion::Tie),
    ]
}

/// How the first ranks against the second under a preset, best first.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "a weighted score is arithmetic on the person's weights; its operands are finite and non-negative"
)]
fn compare_for(
    strategy: Strategy,
    weights: Option<Weights>,
    a: (&DoerInfo, Standing),
    b: (&DoerInfo, Standing),
) -> (Ordering, Criterion) {
    match strategy {
        Strategy::Best | Strategy::Random(_) => compare(a, b),
        Strategy::CapabilityFirst => first_step(&[
            (b.0.free_now.cmp(&a.0.free_now), Criterion::Capability),
            (a.1.load.cmp(&b.1.load), Criterion::Load),
            (a.1.given.cmp(&b.1.given), Criterion::Fairness),
            (Ordering::Equal, Criterion::Tie),
        ]),
        Strategy::Cheapest => first_step(&[
            (a.0.cost.total_cmp(&b.0.cost), Criterion::Cost),
            (b.0.free_now.cmp(&a.0.free_now), Criterion::Free),
            (a.1.load.cmp(&b.1.load), Criterion::Load),
            (label(a.0).cmp(label(b.0)), Criterion::Tie),
            (Ordering::Equal, Criterion::Tie),
        ]),
        Strategy::Fastest => first_step(&free_then_load_then_cost(a, b, Criterion::Speed)),
        Strategy::Balanced => {
            let Some(weights) = weights else {
                return (Ordering::Equal, Criterion::Tie);
            };
            let score = |one: (&DoerInfo, Standing)| Score::of(one, weights);
            let left = score(a);
            let right = score(b);
            let order = left.total().total_cmp(&right.total());
            if order.is_ne() {
                return (order, left.differed(right));
            }
            first_step(&free_then_load_then_cost(a, b, Criterion::Free))
        }
    }
}

/// One balanced score, part by part, so the reason can name the part that
/// separated two doers.
#[derive(Clone, Copy, Debug)]
struct Score {
    money: f64,
    time: f64,
    social: f64,
}

impl Score {
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "the score is the arithmetic the person's weights ask for; every operand is finite or weighted by zero"
    )]
    fn of(one: (&DoerInfo, Standing), weights: Weights) -> Score {
        let (doer, standing) = one;
        let money = if weights.money == 0.0 {
            0.0
        } else {
            weights.money * doer.cost
        };
        let time = if weights.time == 0.0 {
            0.0
        } else {
            let busy = f64::from(u8::from(!doer.free_now));
            let load = f64::from(u32::try_from(standing.load).unwrap_or(u32::MAX));
            weights.time * (busy + load)
        };
        let social = if weights.social == 0.0 {
            0.0
        } else {
            let given = f64::from(u32::try_from(standing.given).unwrap_or(u32::MAX));
            let accepted = f64::from(u32::try_from(standing.accepted).unwrap_or(u32::MAX));
            let missed = (given - accepted).max(0.0);
            let standing_score = if given == 0.0 { 0.5 } else { missed / given };
            weights.social * standing_score
        };
        Score {
            money,
            time,
            social,
        }
    }

    fn total(self) -> f64 {
        self.money + self.time + self.social
    }

    #[allow(
        clippy::arithmetic_side_effects,
        reason = "a difference between two finite scores, for the reason only"
    )]
    fn differed(self, other: Score) -> Criterion {
        let parts = [
            ((self.money - other.money).abs(), Criterion::Money),
            ((self.time - other.time).abs(), Criterion::Time),
            ((self.social - other.social).abs(), Criterion::Social),
        ];
        parts
            .into_iter()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(Criterion::Tie, |(_, criterion)| criterion)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Criterion {
    Cost,
    Free,
    Load,
    Accepted,
    Fairness,
    Capability,
    Speed,
    Money,
    Time,
    Social,
    Tie,
}

/// A repeatable mix of a seed (splitmix64).
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn label(doer: &DoerInfo) -> &str {
    match &doer.who {
        DoerId::Person => "person",
        DoerId::Character { name, .. } => name,
    }
}

fn bounded(mut text: String) -> String {
    if text.len() > REASON_BYTES {
        text.truncate(
            text.char_indices()
                .map(|(at, _)| at)
                .take_while(|at| *at <= REASON_BYTES)
                .last()
                .unwrap_or(0),
        );
    }
    text
}

fn tie(best: &DoerInfo, second: &DoerInfo, strategy: Strategy, n: usize) -> String {
    format!(
        "{}: tie between {} and {}; no input separates them, so the first by name of the {n} who can is shown",
        strategy.name(),
        label(best),
        label(second)
    )
}

fn separated(why: Criterion, best: &DoerInfo, second: &DoerInfo, strategy: Strategy) -> String {
    let me = label(best);
    let other = label(second);
    let text = match why {
        Criterion::Cost | Criterion::Money => format!("{me} costs less than {other}"),
        Criterion::Free | Criterion::Speed => format!("{me} is free now and {other} is not"),
        Criterion::Load => format!("{me} holds fewer cards than {other}"),
        Criterion::Accepted => format!("{me}'s cards are accepted more often than {other}'s"),
        Criterion::Fairness => format!("{me} has been given fewer cards than {other}"),
        Criterion::Capability => format!("{me} is free now and {other} is not"),
        Criterion::Time => format!("{me} is freer than {other} by the balance the person set"),
        Criterion::Social => {
            format!("{me} has the stronger record than {other} by the balance the person set")
        }
        Criterion::Tie => return tie(best, second, strategy, 2),
    };
    format!("{}: {text}", strategy.name())
}

fn reason(
    best: &DoerInfo,
    ranked: &[(DoerInfo, Standing)],
    strategy: Strategy,
    weights: Option<Weights>,
) -> String {
    let n = ranked.len();
    if matches!(strategy, Strategy::Best | Strategy::Random(_)) {
        let now = if best.free_now {
            "free now"
        } else {
            "busy now"
        };
        let lead = match strategy {
            Strategy::Random(_) => format!("picked at random from the {n} who can"),
            Strategy::Best if n == 1 => String::from("the only one who can"),
            Strategy::Best => {
                let (_, why) = match (ranked.first(), ranked.get(1)) {
                    (Some(first), Some(second)) => {
                        compare((&first.0, first.1), (&second.0, second.1))
                    }
                    _ => (Ordering::Equal, Criterion::Tie),
                };
                match why {
                    Criterion::Cost => format!("cheapest of the {n} who can"),
                    Criterion::Free => {
                        format!("free now, where the cheapest of the {n} who can is not")
                    }
                    Criterion::Load => format!("holds the fewest cards of the {n} who can"),
                    Criterion::Accepted => {
                        format!("its cards are accepted most often of the {n} who can")
                    }
                    Criterion::Fairness => {
                        format!("has been given the fewest cards of the {n} who can")
                    }
                    _ => format!("first of the {n} who can, all tied"),
                }
            }
            _ => String::from("no doer is known"),
        };
        return if matches!(strategy, Strategy::Best) && n > 1 && lead.starts_with("free now") {
            lead
        } else {
            format!("{lead}, and {now}")
        };
    }
    if n == 1 {
        return format!("{}: the only one who can", strategy.name());
    }
    let (why, second) = match (ranked.first(), ranked.get(1)) {
        (Some(first), Some(second)) => (
            compare_for(
                strategy,
                weights,
                (&first.0, first.1),
                (&second.0, second.1),
            )
            .1,
            second.0.clone(),
        ),
        _ => (Criterion::Tie, best.clone()),
    };
    if why == Criterion::Tie {
        return tie(best, &second, strategy, n);
    }
    bounded(separated(why, best, &second, strategy))
}

fn none(strategy: Strategy, doers: &[DoerInfo], filtered: &[Filtered]) -> String {
    if !matches!(strategy, Strategy::Best | Strategy::Random(_)) {
        let text = if doers.is_empty() {
            format!("{}: no doer is known", strategy.name())
        } else {
            match filtered.first() {
                Some(first) => format!(
                    "{}: none of the {} doers meets every need; {} misses {}",
                    strategy.name(),
                    doers.len(),
                    label(&first.doer),
                    first.missed
                ),
                None => format!(
                    "{}: none of the {} doers meets every need",
                    strategy.name(),
                    doers.len()
                ),
            }
        };
        return bounded(text);
    }
    if doers.is_empty() {
        String::from("no doer is known")
    } else {
        format!("none of the {} doers meets every need", doers.len())
    }
}

/// Chooses a doer for a card that has these `needs`: filter by the needs,
/// score those who pass, bind by `strategy`. No doer passing is a suggestion
/// of nobody, with the reason.
#[must_use]
pub fn choose(
    needs: &[String],
    doers: &[DoerInfo],
    record: &Record,
    strategy: Strategy,
) -> Suggestion {
    match select(needs, doers, record, strategy, None) {
        Ok(suggestion) => suggestion,
        Err(bad) => Suggestion {
            chosen: None,
            reason: bounded(format!("balanced: {bad}")),
            others: Vec::new(),
            filtered: Vec::new(),
        },
    }
}

/// Chooses with the person's weights for `balanced`. A balanced choice with
/// no weights is refused, never defaulted to zero (`DSP-balanced`).
///
/// # Errors
///
/// [`BadWeights`] when `balanced` is chosen and its weights are missing.
pub fn choose_with(
    needs: &[String],
    doers: &[DoerInfo],
    record: &Record,
    strategy: Strategy,
    weights: Option<Weights>,
) -> Result<Suggestion, BadWeights> {
    if strategy == Strategy::Balanced && weights.is_none() {
        return Err(BadWeights::Missing("balanced"));
    }
    select(needs, doers, record, strategy, weights).map_err(|_| BadWeights::Missing("balanced"))
}

fn select(
    needs: &[String],
    doers: &[DoerInfo],
    record: &Record,
    strategy: Strategy,
    weights: Option<Weights>,
) -> Result<Suggestion, BadWeights> {
    let mut passed: Vec<(DoerInfo, Standing)> = Vec::new();
    let mut filtered = Vec::new();
    for doer in doers {
        match needs.iter().find(|need| !meets(doer, need)) {
            Some(missed) => filtered.push(Filtered {
                doer: doer.clone(),
                missed: missed.clone(),
            }),
            None => passed.push((doer.clone(), record.of(&doer.who))),
        }
    }
    // The sort is stable, and the last criterion is the doer's name, so the
    // order a source gave does not decide an otherwise equal choice.
    passed.sort_by(|a, b| compare_for(strategy, weights, (&a.0, a.1), (&b.0, b.1)).0);
    if passed.is_empty() {
        return Ok(Suggestion {
            chosen: None,
            reason: none(strategy, doers, &filtered),
            others: Vec::new(),
            filtered,
        });
    }
    let at = match strategy {
        Strategy::Random(seed) => mix(seed)
            .checked_rem(passed.len() as u64)
            .map_or(0, |at| at as usize),
        _ => 0,
    };
    let reason = match passed.get(at) {
        Some((best, _)) => reason(best, &passed, strategy, weights),
        None => none(strategy, doers, &filtered),
    };
    // Best's reason compares the first two, which is the best against the
    // runner-up; a random pick's reason does not compare.
    let (chosen, _) = passed.remove(at);
    Ok(Suggestion {
        chosen: Some(chosen),
        reason,
        others: passed.into_iter().map(|(d, _)| d).collect(),
        filtered,
    })
}

#[cfg(test)]
mod tests {
    use super::Record;
    use std::time::UNIX_EPOCH;
    use thread_flow_domain::commitment::{Move, Party, Terms, What};
    use thread_flow_domain::entry::{Change, Entry, Writer, replay};
    use thread_flow_domain::graph::TaskId;
    use thread_flow_domain::task::{Doer, DoneWhen};

    fn what(text: &str) -> What {
        What::new(text).expect("a short what")
    }

    fn terms(text: &str) -> Terms {
        Terms {
            what: what(text),
            by: None,
        }
    }

    fn entry(change: Change) -> Entry {
        Entry {
            writer: Writer::Person,
            at: UNIX_EPOCH,
            change,
        }
    }

    #[test]
    fn a_graph_records_held_and_accepted_cards_and_leaves_drafts_out() {
        let a = Doer::Character {
            model: String::from("a"),
        };
        let add = |text: &str, doer: &Doer| Change::Add {
            terms: terms(text),
            done_when: DoneWhen::Person,
            doer: doer.clone(),
        };
        let make = |n: u64, by, mv| Change::Make {
            task: TaskId::numbered(n),
            by,
            mv,
        };
        let entries = vec![
            entry(Change::Draft {
                terms: terms("a draft"),
                done_when: DoneWhen::Person,
                doer: a.clone(),
                evidence: None,
                author: None,
            }),
            entry(add("a holds", &a)),
            entry(make(1, Party::Performer, Move::Promise)),
            entry(add("a is accepted", &a)),
            entry(make(2, Party::Performer, Move::Promise)),
            entry(Change::ReportDone {
                task: TaskId::numbered(2),
                result: what("ok"),
            }),
            entry(make(2, Party::Requester, Move::Accept)),
        ];
        let graph = replay(&entries).expect("the entries apply");
        let record = Record::from_graph(&graph);
        assert_eq!(
            record.cards,
            vec![(a.clone(), true, false), (a, false, true)]
        );
    }
}
