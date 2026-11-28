// SPDX-License-Identifier: LicenseRef-Proprietary
//! What model requests used: their tokens, what they cost, and the serving
//! provider that answered. One request is one
//! [`ModelUse`], kept as one entry; every total is a sum of [`Usage`].
//!
//! Money is a whole number of millionths of a US dollar, [`MicroUsd`],
//! since one request to a cheap model costs a small part of a cent.

use std::fmt;

use serde::{Deserialize, Serialize};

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

/// Why a [`ModelUse`] could not be read from its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadUse {
    /// The text names no model.
    NoModel,
    /// A count is not a whole number of 0 or more; the field's name.
    NotACount(String),
}

/// The counts' names in the text.
const COUNTS: [&str; 9] = [
    "requests",
    "ms",
    "input_tokens",
    "output_tokens",
    "cached_input_tokens",
    "reasoning_tokens",
    "cost_micro_usd",
    "estimated_micro_usd",
    "unpriced",
];

impl ModelUse {
    /// The text kept in the store: one field on each line, its name, a
    /// space, and its value.
    #[must_use]
    pub fn to_text(&self) -> String {
        let u = &self.usage;
        let values = [
            u.requests,
            u.ms,
            u.input_tokens,
            u.output_tokens,
            u.cached_input_tokens,
            u.reasoning_tokens,
            u.cost.micros(),
            u.estimated.micros(),
            u.unpriced,
        ];
        let mut text = format!("model {}\n", one_line(&self.model));
        if let Some(served_by) = &self.served_by {
            text.push_str(&format!("served_by {}\n", one_line(served_by)));
        }
        if let Some(tier) = &self.tier {
            text.push_str(&format!("tier {}\n", one_line(tier)));
        }
        for (name, value) in COUNTS.iter().zip(values) {
            text.push_str(&format!("{name} {value}\n"));
        }
        text
    }

    /// Reads the text [`Self::to_text`] writes. A line whose name it does not
    /// know is skipped, and a count that is absent is 0, so a newer
    /// program's text reads here too.
    ///
    /// # Errors
    ///
    /// [`BadUse`] when no line names the model, or a count is not a number.
    pub fn from_text(text: &str) -> Result<ModelUse, BadUse> {
        let mut found = ModelUse::default();
        let mut counts = [0u64; COUNTS.len()];
        for line in text.lines() {
            let (name, value) = line.split_once(' ').unwrap_or((line, ""));
            match name {
                "model" => value.clone_into(&mut found.model),
                "served_by" => found.served_by = Some(value.to_owned()),
                "tier" => found.tier = Some(value.to_owned()),
                _ => {
                    if let Some(at) = COUNTS.iter().position(|count| *count == name) {
                        let count = value
                            .parse()
                            .map_err(|_| BadUse::NotACount(name.to_owned()))?;
                        if let Some(slot) = counts.get_mut(at) {
                            *slot = count;
                        }
                    }
                }
            }
        }
        if found.model.is_empty() {
            return Err(BadUse::NoModel);
        }
        let [
            requests,
            ms,
            input,
            output,
            cached,
            reasoning,
            cost,
            estimated,
            unpriced,
        ] = counts;
        found.usage = Usage {
            requests,
            ms,
            input_tokens: input,
            output_tokens: output,
            cached_input_tokens: cached,
            reasoning_tokens: reasoning,
            cost: MicroUsd::new(cost),
            estimated: MicroUsd::new(estimated),
            unpriced,
        };
        Ok(found)
    }
}

/// `text` with each line break as a space, so it stays one line's value.
fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}
