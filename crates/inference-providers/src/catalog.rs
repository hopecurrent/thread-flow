// SPDX-License-Identifier: LicenseRef-Proprietary
//! What a host says its models cost, read once and kept. A price is a list price: the bill a reply states always wins.
//!
//! OpenRouter's catalog is the source thread-flow reads first, because a
//! hosted model reached through it carries the host's own price. The catalog
//! is data, so a test reads a recording and no test reaches a network.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Where the OpenRouter catalog lives.
pub const OPENROUTER: &str = "https://openrouter.ai/api/v1/models";

/// What one model costs, in the provider's money, for a million tokens.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Price {
    /// The price of a million input tokens.
    pub input: f64,
    /// The price of a million output tokens.
    pub output: f64,
    /// The price of a million input tokens read from the host's cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_input: Option<f64>,
}

/// The prices one source stated at one time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    /// Where the prices came from.
    pub source: String,
    /// When they were read, in seconds since 1970, so a program can tell a
    /// stale catalog without a date library.
    pub fetched: String,
    /// One price for each model id.
    prices: BTreeMap<String, Price>,
}

impl Catalog {
    /// The catalog OpenRouter's models answer states.
    ///
    /// # Errors
    ///
    /// Words for text that is not the catalog.
    pub fn from_openrouter(text: &str, fetched: &str) -> Result<Catalog, String> {
        let body: Value =
            serde_json::from_str(text).map_err(|err| format!("the catalog is not JSON: {err}"))?;
        let models = body
            .get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| String::from("the catalog holds no models"))?;
        let mut prices = BTreeMap::new();
        for model in models {
            let Some(id) = model.get("id").and_then(Value::as_str) else {
                continue;
            };
            let pricing = model.get("pricing");
            let Some(input) = pricing.and_then(|pricing| price(pricing, "prompt")) else {
                continue;
            };
            let Some(output) = pricing.and_then(|pricing| price(pricing, "completion")) else {
                continue;
            };
            prices.insert(
                id.to_owned(),
                Price {
                    input,
                    output,
                    cached_input: pricing.and_then(|pricing| price(pricing, "input_cache_read")),
                },
            );
        }
        Ok(Catalog {
            source: String::from(OPENROUTER),
            fetched: fetched.to_owned(),
            prices,
        })
    }

    /// What `model` costs, when this catalog states it.
    #[must_use]
    pub fn price(&self, model: &str) -> Option<Price> {
        self.prices.get(model).copied()
    }

    /// How many prices it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.prices.len()
    }

    /// Whether it holds no price.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.prices.is_empty()
    }

    /// The catalog as JSON, for the store to keep.
    ///
    /// # Errors
    ///
    /// Words for a catalog the JSON writer refuses.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|err| format!("the catalog as JSON: {err}"))
    }

    /// The catalog a store kept.
    ///
    /// # Errors
    ///
    /// Words for text that is not a catalog.
    pub fn from_json(text: &str) -> Result<Catalog, String> {
        serde_json::from_str(text).map_err(|err| format!("a stored catalog: {err}"))
    }
}

/// One price in OpenRouter's catalog, which states it per token as a string.
fn price(pricing: &Value, at: &str) -> Option<f64> {
    let stated = pricing.get(at)?;
    let per_token = match stated {
        Value::String(text) => text.parse::<f64>().ok()?,
        Value::Number(number) => number.as_f64()?,
        _ => return None,
    };
    if !per_token.is_finite() || per_token < 0.0 {
        return None;
    }
    Some(per_token * 1_000_000.0)
}
