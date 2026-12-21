// SPDX-License-Identifier: LicenseRef-Proprietary
//! The model table: for each call, the model that does the work, the
//! serving preferences it carries, and the models to fall back to in order.
//! A rule of thumb fills the table first, and the tuner revises it from the
//! usage records.
//!
//! The table belongs to the person's records, so the store keeps it, and the
//! core only reads it. Its `run` row holds the model the person set, so the
//! character that does a card's work takes its model from there. The rule of
//! thumb never chooses a run's model: a run is the person's choice, and the
//! character carries the capabilities and the approval that go with it.
use crate::calls::Call;
use serde::{Deserialize, Serialize};
use thread_flow_ports::host::Model;

/// The most fallbacks one job may hold.
pub const FALLBACKS: usize = 8;

/// The name the store keeps the model table under.
pub const SETTING: &str = "model-table";

/// Where a job's request may go, in rig's terms (`ProviderPreferences`,
/// section 5.2 of the design's AI provider port).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The serving providers that may answer, and no others. Empty means any.
    pub only: Vec<String>,
    /// The serving providers to try first, in order.
    pub first: Vec<String>,
    /// Whether only a provider that keeps nothing may answer.
    pub zdr: bool,
}

/// One call's row: the model, what it carries, and what follows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// The work the model does.
    pub call: Call,
    /// The model thread-flow tries first.
    pub model: Model,
    /// What the request carries, and where it may go.
    pub preferences: Preferences,
    /// The models after the first, in the order thread-flow tries them.
    pub fallbacks: Vec<Model>,
    /// The price of a million input tokens, in the provider's money, for a
    /// reply that says no cost of its own.
    pub input: f64,
    /// The price of a million output tokens, the same way.
    pub output: f64,
    /// Whether the call may go to a hosted model at all. A call that carries
    /// the person's fingerprint holds false (`C-fingerprint-stays`).
    pub hosted: bool,
    /// Where the row's price came from, when a catalog gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_source: Option<String>,
    /// The day the price was read, as the source states it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_fetched: Option<String>,
}

/// The table: one row for each call, and no call twice.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelTable {
    entries: Vec<Entry>,
}

/// Why a table was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadTable {
    /// The same call came twice.
    Repeated {
        /// The call that repeated.
        call: Call,
    },
}

/// One model thread-flow may use, as the person's settings offer it.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    /// The model.
    pub model: Model,
    /// What a million input tokens cost.
    pub input: f64,
    /// What a million output tokens cost.
    pub output: f64,
    /// Whether the model runs at a hosted provider.
    pub hosted: bool,
    /// Whether the person allows the model for code. The table does not use
    /// it: the character that does a card's work carries the approval.
    pub code: bool,
}

impl ModelTable {
    /// A table of `entries`. It refuses a call that comes twice, so a call
    /// always has one answer.
    ///
    /// # Errors
    ///
    /// [`BadTable::Repeated`] when two entries name the same job.
    pub fn new(entries: Vec<Entry>) -> Result<ModelTable, BadTable> {
        let mut seen: Vec<Call> = Vec::with_capacity(entries.len());
        for entry in &entries {
            if seen.contains(&entry.call) {
                return Err(BadTable::Repeated { call: entry.call });
            }
            seen.push(entry.call);
        }
        Ok(ModelTable { entries })
    }

    /// The row for `call`, when the table holds one.
    #[must_use]
    pub fn for_call(&self, call: Call) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.call == call)
    }

    /// Every row, in the order the table holds them.
    #[must_use]
    pub fn rows(&self) -> &[Entry] {
        &self.entries
    }

    /// Whether the table holds no row.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The model the table names, for a core whose settings named none: the
    /// `run` row when the store keeps one, else the first row, so a table of
    /// any shape names one model. None for a table with no row, and then the
    /// workspace has no model until the person names one.
    #[must_use]
    pub fn model(&self) -> Option<Model> {
        self.for_call(Call::Run)
            .or_else(|| self.entries.first())
            .map(|entry| entry.model.clone())
    }

    /// The rule of thumb that fills the table first. Every call takes the
    /// cheapest model that does it, then the rest of the cheapest, in order;
    /// a run takes its model from its character and holds no row here. Every
    /// row asks for a provider that keeps nothing, since the owner chose ZDR.
    ///
    /// A call with no model to offer holds no row.
    #[must_use]
    pub fn first_fill(offered: &[Offered]) -> ModelTable {
        let mut entries = Vec::with_capacity(crate::calls::ALL.len());
        for call in crate::calls::ALL {
            if let Some(entry) = fill(call, offered) {
                entries.push(entry);
            }
        }
        ModelTable { entries }
    }

    /// The table as JSON, for the store to keep.
    ///
    /// # Errors
    ///
    /// Words for a table the JSON writer refuses, which takes a number that
    /// is not one.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|err| format!("the model table as JSON: {err}"))
    }

    /// The table a store kept.
    ///
    /// # Errors
    ///
    /// Words for text that is not a model table.
    pub fn from_json(text: &str) -> Result<ModelTable, String> {
        serde_json::from_str(text).map_err(|err| format!("a stored model table: {err}"))
    }
}

/// One row: `call` does its work on `model`, with `fallbacks` after it.
fn row(call: Call, model: &Offered, fallbacks: Vec<Model>) -> Entry {
    Entry {
        call,
        model: model.model.clone(),
        preferences: Preferences {
            zdr: true,
            ..Preferences::default()
        },
        fallbacks,
        input: model.input,
        output: model.output,
        hosted: model.hosted,
        price_source: None,
        price_fetched: None,
    }
}

/// The cheapest order the models may go in for `call`.
fn fill(call: Call, offered: &[Offered]) -> Option<Entry> {
    let mut fits: Vec<&Offered> = offered.iter().collect();
    fits.sort_by(|left, right| {
        left.output
            .total_cmp(&right.output)
            .then(left.input.total_cmp(&right.input))
            .then_with(|| left.model.provider.cmp(&right.model.provider))
            .then_with(|| left.model.model.cmp(&right.model.model))
    });
    let first = fits.first()?;
    let fallbacks = fits
        .iter()
        .skip(1)
        .take(FALLBACKS)
        .map(|one| one.model.clone())
        .collect();
    Some(row(call, first, fallbacks))
}
