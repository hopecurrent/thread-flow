// SPDX-License-Identifier: LicenseRef-Proprietary
//! Choosing a doer for a card: filter by the needs, score the rest, bind
//! with a reason.

use std::cmp::Ordering;
use thread_flow_domain::graph::Graph;
use thread_flow_domain::task::Doer;
use thread_flow_ports::{DoerId, DoerInfo};

/// How the one is bound from those who passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    /// The highest score.
    Best,
    /// One of those who passed, picked by this seed, so a test repeats.
    Random(u64),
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
    let steps = [
        (a.0.cost.total_cmp(&b.0.cost), Criterion::Cost),
        (b.0.free_now.cmp(&a.0.free_now), Criterion::Free),
        (a.1.load.cmp(&b.1.load), Criterion::Load),
        (b.1.accepted.cmp(&a.1.accepted), Criterion::Accepted),
        (a.1.given.cmp(&b.1.given), Criterion::Fairness),
    ];
    steps
        .into_iter()
        .find(|(order, _)| order.is_ne())
        .unwrap_or((Ordering::Equal, Criterion::Tie))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Criterion {
    Cost,
    Free,
    Load,
    Accepted,
    Fairness,
    Tie,
}

/// A repeatable mix of a seed (splitmix64).
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn reason(best: &DoerInfo, ranked: &[(DoerInfo, Standing)], strategy: Strategy) -> String {
    let n = ranked.len();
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
                (Some(first), Some(second)) => compare((&first.0, first.1), (&second.0, second.1)),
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
                Criterion::Tie => format!("first of the {n} who can, all tied"),
            }
        }
    };
    if matches!(strategy, Strategy::Best) && n > 1 && lead.starts_with("free now") {
        lead
    } else {
        format!("{lead}, and {now}")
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
    // A stable sort keeps the order the sources gave among equals.
    passed.sort_by(|a, b| compare((&a.0, a.1), (&b.0, b.1)).0);
    if passed.is_empty() {
        let text = if doers.is_empty() {
            String::from("no doer is known")
        } else {
            format!("none of the {} doers meets every need", doers.len())
        };
        return Suggestion {
            chosen: None,
            reason: text,
            others: Vec::new(),
            filtered,
        };
    }
    let at = match strategy {
        Strategy::Best => 0,
        // The length is a count of doers, far below u64's range.
        Strategy::Random(seed) => mix(seed)
            .checked_rem(passed.len() as u64)
            .map_or(0, |at| at as usize),
    };
    let reason = match passed.get(at) {
        Some((best, _)) => reason(best, &passed, strategy),
        None => String::from("no doer is known"),
    };
    // Best's reason compares the first two, which is the best against the
    // runner-up; a random pick's reason does not compare.
    let (chosen, _) = passed.remove(at);
    Suggestion {
        chosen: Some(chosen),
        reason,
        others: passed.into_iter().map(|(d, _)| d).collect(),
        filtered,
    }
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
