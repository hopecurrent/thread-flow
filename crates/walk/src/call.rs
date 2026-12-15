// SPDX-License-Identifier: LicenseRef-Proprietary
//! One call of the small model, its tries, and what the record's walk has
//! cost (`WALK-retry`, `WALK-key`, `WALK-cost`).

use crate::settings::Settings;
use crate::walk::Walk;
use serde_json::{Map, Value, json};
use thread_flow_inference::{
    Call, Message, Model, Preferences, Role, Sampling, Shape, Stop, Usage,
};

/// What the record's walk has cost so far.
pub(crate) struct Cost {
    /// The calls made.
    pub(crate) calls: u64,
    tokens_in: u64,
    tokens_out: u64,
    dollars: f64,
}

impl Cost {
    /// The cost a record holds, each number 0 when it holds none.
    pub(crate) fn of(record: &Map<String, Value>) -> Cost {
        let cost = record.get("cost");
        let count = |at: &str| {
            cost.and_then(|cost| cost.get(at))
                .and_then(Value::as_u64)
                .unwrap_or(0)
        };
        Cost {
            calls: count("calls"),
            tokens_in: count("tokens_in"),
            tokens_out: count("tokens_out"),
            dollars: cost
                .and_then(|cost| cost.get("dollars"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
        }
    }

    /// Adds one call: the cost the reply states, or its tokens at the
    /// settings' price when it states none.
    fn add(&mut self, usage: &Usage, settings: &Settings) {
        self.calls += 1;
        self.tokens_in += usage.input;
        self.tokens_out += usage.output;
        self.dollars += usage.cost.unwrap_or_else(|| {
            (count(usage.input) * settings.price.input
                + count(usage.output) * settings.price.output)
                / 1_000_000.0
        });
    }

    /// The cost as the record holds it, the dollars rounded to 12 places.
    pub(crate) fn written(&self, settings: &Settings) -> Value {
        json!({
            "model": settings.model,
            "calls": self.calls,
            "tokens_in": self.tokens_in,
            "tokens_out": self.tokens_out,
            "dollars": (self.dollars * 1e12).round() / 1e12,
        })
    }
}

/// A count of tokens as a number to multiply a price by.
#[allow(
    clippy::cast_precision_loss,
    reason = "a count of tokens is far under 2^52"
)]
fn count(tokens: u64) -> f64 {
    tokens as f64
}

impl Walk<'_> {
    /// Makes one call of `prompt` and `text`, tried again while the host
    /// asks for it, up to the settings' tries, adds it to `cost`, and answers the model's text.
    ///
    /// # Errors
    ///
    /// Why the command cannot work: no key, or no answer of the host's.
    pub(crate) async fn ask(
        &self,
        prompt: &str,
        text: &str,
        cost: &mut Cost,
    ) -> Result<String, String> {
        if let Some(variable) = self.no_key {
            return Err(format!(
                "no key for the model: {variable} is not set, and reading an answer needs the model"
            ));
        }
        let call = Call {
            model: Model {
                profile: self.settings.profile.clone(),
                model: self.settings.model.clone(),
            },
            messages: vec![
                Message::text(Role::System, prompt),
                Message::text(Role::Person, text),
            ],
            tools: Vec::new(),
            shape: if self.settings.json_object {
                Shape::Object
            } else {
                Shape::Text
            },
            sampling: Sampling {
                temperature: Some(0.0),
                max_tokens: Some(self.settings.output_tokens),
                stop: Vec::new(),
                reasoning: self.settings.reasoning,
            },
            preferences: Preferences::default(),
        };
        let mut last = String::from("no try was made");
        for _ in 0..self.settings.tries {
            match self.providers.call(call.clone(), Stop::new()).await {
                Ok(turn) => {
                    cost.add(&turn.usage, self.settings);
                    return Ok(turn.text.unwrap_or_default());
                }
                Err(failed) if failed.again_may_answer() => failed.why().clone_into(&mut last),
                Err(failed) => return Err(format!("the model's wire: {}", failed.why())),
            }
        }
        Err(format!(
            "the model's wire, after {} tries: {last}",
            self.settings.tries
        ))
    }
}
