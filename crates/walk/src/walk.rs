// SPDX-License-Identifier: LicenseRef-Proprietary
//! One run of the command: the record in, the record out (`WALK-order`). It
//! reads the person's last answer for the fact last asked, fixed text first
//! and the model only otherwise, then writes the next question or says the
//! facts are complete.

use crate::form::{self, Fact};
use crate::read::{self, Reply};
use crate::settings::Settings;
use serde_json::{Map, Value, json};
use thread_flow_inference::{
    Call, Message, Model, Preferences, Providers, Role, Sampling, Shape, Stop, Turn, Usage,
};

/// What a run needs beside the record.
pub struct Walk<'a> {
    /// The settings: the model, its price, and the caps.
    pub settings: &'a Settings,
    /// The way to the model.
    pub providers: &'a dyn Providers,
    /// The variable that holds the key when no key is set, so the command
    /// can name it; none when a key is set.
    pub no_key: Option<&'a str>,
    /// Whether a path is a file on this device.
    pub is_file: &'a dyn Fn(&str) -> bool,
    /// The `wanted` list of a record that names none, when the command was
    /// given a job.
    pub job: Option<&'a Value>,
}

/// What the record's walk has cost so far.
struct Cost {
    calls: u64,
    tokens_in: u64,
    tokens_out: u64,
    dollars: f64,
}

impl Cost {
    /// The cost a record holds, each number 0 when it holds none.
    fn of(record: &Map<String, Value>) -> Cost {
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
    fn written(&self, settings: &Settings) -> Value {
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
    /// Runs once over `record`, and answers the record to print.
    ///
    /// # Errors
    ///
    /// Why the command cannot work: a record that is no object or names no
    /// facts to ask for, no key when the model is needed, or the model's
    /// wire failing after its tries.
    pub async fn run(&self, record: Value) -> Result<Value, String> {
        let Value::Object(mut record) = record else {
            return Err(String::from("the record is not a JSON object"));
        };
        if !record.contains_key("wanted")
            && let Some(wanted) = self.job.and_then(|job| job.get("wanted"))
        {
            record.insert(String::from("wanted"), wanted.clone());
        }
        let facts = form::wanted(record.get("wanted").unwrap_or(&Value::Null))?;
        let mut have: Map<String, Value> = facts
            .iter()
            .filter_map(|fact| {
                let held = record.get("have")?.get(&fact.name)?;
                let value = fact.form.take(held, self.is_file).ok()?;
                Some((fact.name.clone(), value))
            })
            .collect();
        let mut cost = Cost::of(&record);
        let mut said = None;
        let asked = record
            .get("asked")
            .and_then(Value::as_str)
            .and_then(|asked| facts.iter().find(|fact| fact.name == asked))
            .filter(|fact| !have.contains_key(&fact.name));
        if record.get("answered") == Some(&Value::Bool(true))
            && let Some(fact) = asked
            && let Some(answer) = record.get("answer").and_then(Value::as_str)
        {
            match self.read(fact, answer, &mut cost).await? {
                Ok(value) => {
                    have.insert(fact.name.clone(), value);
                }
                Err(why) => said = Some(why),
            }
        }
        record.remove("answer");
        record.insert(String::from("answered"), Value::Bool(false));
        record.remove("asked");
        record.remove("question");
        record.remove("said");
        let next = facts.iter().find(|fact| !have.contains_key(&fact.name));
        record.insert(String::from("complete"), Value::Bool(next.is_none()));
        if let Some(fact) = next {
            record.insert(String::from("asked"), Value::from(fact.name.as_str()));
            record.insert(
                String::from("question"),
                Value::from(fact.question.as_str()),
            );
            if let Some(said) = said {
                record.insert(String::from("said"), Value::from(said));
            }
        }
        record.insert(String::from("have"), Value::Object(have));
        record.insert(String::from("cost"), cost.written(self.settings));
        Ok(Value::Object(record))
    }

    /// Reads `answer` for `fact`: the value to keep, or the one sentence that
    /// tells the person why it was not taken.
    async fn read(
        &self,
        fact: &Fact,
        answer: &str,
        cost: &mut Cost,
    ) -> Result<Result<Value, String>, String> {
        let answer = answer.trim();
        if let Ok(value) = fact.form.take(&Value::from(answer), self.is_file) {
            return Ok(Ok(value));
        }
        let needs = format!("Give {}.", fact.form.sentence());
        if answer.is_empty() {
            return Ok(Err(format!("That answer was empty. {needs}")));
        }
        let asking = read::asking(fact, answer);
        if answer.len() > self.settings.answer_bytes
            || read::PROMPT.len() + asking.len() > self.settings.prompt_bytes
        {
            return Ok(Err(format!(
                "That answer is too long to read: keep it under {} bytes. {needs}",
                self.settings.answer_bytes
            )));
        }
        if let Some(variable) = self.no_key {
            return Err(format!(
                "no key for the model: {variable} is not set, and this answer needs the model"
            ));
        }
        let turn = self.ask(asking).await?;
        cost.add(&turn.usage, self.settings);
        Ok(match read::reply(turn.text.as_deref().unwrap_or("")) {
            Reply::Value(value) => match fact.form.take(&value, self.is_file) {
                Ok(value) if fact.form.copied() && !holds(answer, &value) => Err(format!(
                    "That answer does not hold it as it is to be kept. {needs}"
                )),
                taken => taken,
            },
            Reply::Missing(say) => Err(say.unwrap_or(needs)),
            Reply::Unreadable => Err(format!("That answer could not be read. {needs}")),
        })
    }

    /// Makes the one call, tried again while the host asks for it, up to the
    /// settings' tries.
    async fn ask(&self, asking: String) -> Result<Turn, String> {
        let call = Call {
            model: Model {
                profile: self.settings.profile.clone(),
                model: self.settings.model.clone(),
            },
            messages: vec![
                Message::text(Role::System, read::PROMPT),
                Message::text(Role::Person, &asking),
            ],
            tools: Vec::new(),
            shape: Shape::Text,
            sampling: Sampling {
                temperature: Some(0.0),
                max_tokens: Some(self.settings.output_tokens),
                stop: Vec::new(),
            },
            preferences: Preferences::default(),
        };
        let mut last = String::from("no try was made");
        for _ in 0..self.settings.tries {
            match self.providers.call(call.clone(), Stop::new()).await {
                Ok(turn) => return Ok(turn),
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

/// Whether the person's `answer` holds `value` as written.
fn holds(answer: &str, value: &Value) -> bool {
    value.as_str().is_some_and(|value| answer.contains(value))
}
