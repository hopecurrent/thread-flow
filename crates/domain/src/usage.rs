// SPDX-License-Identifier: LicenseRef-Proprietary
//! What model calls used: their tokens, what they cost, and the serving
//! provider that answered. One call through the model door is one
//! [`ModelCall`], kept for [`KEPT_DAYS`] days and then as a part of its day's
//! total; every total is a sum of [`Usage`].
//!
//! Money is a whole number of millionths of a US dollar, [`MicroUsd`],
//! since one request to a cheap model costs a small part of a cent.

use std::collections::BTreeMap;
use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::graph::TaskId;

/// An amount of money, in millionths of a US dollar. On a wire it is the
/// bare number.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct MicroUsd(u64);

impl MicroUsd {
    /// No money.
    pub const ZERO: MicroUsd = MicroUsd(0);

    /// `micros` millionths of a dollar.
    #[must_use]
    pub const fn new(micros: u64) -> MicroUsd {
        MicroUsd(micros)
    }

    /// An amount in dollars, as a provider reports it, to the nearest
    /// millionth; `None` when it is not a number, or is below 0.
    #[must_use]
    pub fn from_usd(usd: f64) -> Option<MicroUsd> {
        if !usd.is_finite() || usd < 0.0 {
            return None;
        }
        let micros = (usd * 1_000_000.0).round();
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "finite and 0 or more, checked above; the cast saturates at the largest"
        )]
        Some(MicroUsd(micros as u64))
    }

    /// The millionths of a dollar.
    #[must_use]
    pub const fn micros(self) -> u64 {
        self.0
    }

    /// The sum, which stops at the largest amount.
    #[must_use]
    pub const fn saturating_add(self, other: MicroUsd) -> MicroUsd {
        MicroUsd(self.0.saturating_add(other.0))
    }
}

impl fmt::Display for MicroUsd {
    /// Dollars, with all six places: `$0.001234`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "${}.{:06}", self.0 / 1_000_000, self.0 % 1_000_000)
    }
}

/// How a request's cost was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priced {
    /// The provider's reply said what it billed.
    Billed(MicroUsd),
    /// The list price of the counted tokens, an estimate.
    Listed(MicroUsd),
    /// Nobody said.
    Unknown,
}

/// What some model requests used, summed. On a wire an absent count is 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    /// The requests.
    pub requests: u64,
    /// The time inside the requests, in milliseconds: a cost of its own, and
    /// the only money-free one a model on the device has.
    pub ms: u64,
    /// Every input token: uncached, read from a cache, and written to one.
    pub input_tokens: u64,
    /// Every output token, reasoning included.
    pub output_tokens: u64,
    /// The part of the input tokens read from a provider's cache.
    pub cached_input_tokens: u64,
    /// The part of the output tokens spent on reasoning.
    pub reasoning_tokens: u64,
    /// What the priced requests cost, billed and estimated together.
    #[serde(rename = "cost_micro_usd")]
    pub cost: MicroUsd,
    /// The part of `cost` that is a list price, not a bill.
    #[serde(rename = "estimated_micro_usd")]
    pub estimated: MicroUsd,
    /// The requests whose cost nobody knows, so `cost` is a lower bound
    /// when any.
    pub unpriced: u64,
}

impl Usage {
    /// One request's counts, priced as `priced` says.
    #[must_use]
    pub fn one(priced: Priced) -> Usage {
        let (cost, estimated, unpriced) = match priced {
            Priced::Billed(cost) => (cost, MicroUsd::ZERO, 0),
            Priced::Listed(cost) => (cost, cost, 0),
            Priced::Unknown => (MicroUsd::ZERO, MicroUsd::ZERO, 1),
        };
        Usage {
            requests: 1,
            ms: 0,
            cost,
            estimated,
            unpriced,
            ..Usage::default()
        }
    }

    /// Adds `other` to this, each sum stopping at the largest `u64`.
    pub fn add(&mut self, other: &Usage) {
        self.requests = self.requests.saturating_add(other.requests);
        self.ms = self.ms.saturating_add(other.ms);
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.cached_input_tokens = self
            .cached_input_tokens
            .saturating_add(other.cached_input_tokens);
        self.reasoning_tokens = self.reasoning_tokens.saturating_add(other.reasoning_tokens);
        self.cost = self.cost.saturating_add(other.cost);
        self.estimated = self.estimated.saturating_add(other.estimated);
        self.unpriced = self.unpriced.saturating_add(other.unpriced);
    }

    /// Whether every request's cost is a bill: nothing estimated, nothing
    /// unknown.
    #[must_use]
    pub fn all_billed(&self) -> bool {
        self.estimated == MicroUsd::ZERO && self.unpriced == 0
    }
}

/// What one model request used.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelUse {
    /// The model the run named, as `provider/model`.
    pub model: String,
    /// The serving provider that answered, when the reply names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub served_by: Option<String>,
    /// The service tier that answered, when the reply names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// Its counts.
    #[serde(default)]
    pub usage: Usage,
}

/// For whom a model call was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Caller {
    /// A run: a character's on its card, the card maker's on a draft, or an
    /// explanation's.
    Run {
        /// The run's id.
        run: String,
        /// The card it serves, when its id names one.
        card: Option<TaskId>,
        /// The character that does the card, for that character's own run.
        character: Option<String>,
    },
    /// A command of a weave.
    Weave {
        /// The weave's id.
        weave: String,
        /// The record the command works on.
        record: String,
    },
    /// Every call of one UTC day, folded into one total.
    Day,
}

/// How a model call ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallEnd {
    /// The model answered.
    Answered,
    /// The provider did not accept the key.
    NoKey,
    /// The provider was busy, or did not answer in time.
    Busy,
    /// The model answered in another shape than the one asked for.
    WrongShape,
    /// The request was more than the model reads.
    TooLarge,
    /// The provider refused the request.
    Refused,
}

impl CallEnd {
    /// Every end, for a store that reads one back by its word.
    pub const ALL: [CallEnd; 6] = [
        CallEnd::Answered,
        CallEnd::NoKey,
        CallEnd::Busy,
        CallEnd::WrongShape,
        CallEnd::TooLarge,
        CallEnd::Refused,
    ];

    /// The word the store and the wire hold.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            CallEnd::Answered => "answered",
            CallEnd::NoKey => "no-key",
            CallEnd::Busy => "busy",
            CallEnd::WrongShape => "wrong-shape",
            CallEnd::TooLarge => "too-large",
            CallEnd::Refused => "refused",
        }
    }
}

/// One call through the model door: when, for whom, what it used, and how it
/// ended. A day's total is one too, at that day's start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelCall {
    /// When it ended.
    pub at: SystemTime,
    /// For whom.
    pub caller: Caller,
    /// What it used. A day's total names no model.
    pub used: ModelUse,
    /// How it ended.
    pub ended: CallEnd,
}

/// How many whole UTC days a call is kept by itself.
pub const KEPT_DAYS: u64 = 90;

const DAY_SECS: u64 = 86_400;

/// The UTC day `at` falls in, as days since 1970-01-01.
pub(crate) fn day_of(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
        / DAY_SECS
}

/// The start of the UTC day `days` after 1970-01-01.
fn day_start(days: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(days.saturating_mul(DAY_SECS))
}

/// The start of `now`'s UTC day, which the daily limit counts from.
#[must_use]
pub fn today(now: SystemTime) -> SystemTime {
    day_start(day_of(now))
}

/// The start of the first day whose calls are kept by themselves at `now`;
/// each day before it is one total.
#[must_use]
pub fn kept_from(now: SystemTime) -> SystemTime {
    day_start(day_of(now).saturating_sub(KEPT_DAYS))
}

/// One total for each UTC day `calls` fall in, oldest first. A total among
/// them is added like any call, so folding twice changes nothing.
#[must_use]
pub fn fold(calls: &[ModelCall]) -> Vec<ModelCall> {
    let mut days: BTreeMap<u64, Usage> = BTreeMap::new();
    for call in calls {
        days.entry(day_of(call.at))
            .or_default()
            .add(&call.used.usage);
    }
    days.into_iter()
        .map(|(day, usage)| ModelCall {
            at: day_start(day),
            caller: Caller::Day,
            used: ModelUse {
                usage,
                ..ModelUse::default()
            },
            ended: CallEnd::Answered,
        })
        .collect()
}
