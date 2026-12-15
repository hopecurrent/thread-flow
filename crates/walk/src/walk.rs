// SPDX-License-Identifier: LicenseRef-Proprietary
//! One run of the command: the record in, the record out (`WALK-order`). It
//! has the model choose the record's job when the record names none, has
//! the model read the person's last answer for the fact last asked, checks
//! what the model gave, and writes the next question or says the facts are
//! complete.

use crate::find::{self, Found, Places};
use crate::form::{self, Fact};
use crate::job::Job;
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
    /// Where code may look for the paths an answer could mean.
    pub places: &'a Places,
    /// The jobs a record that names no facts may be walked through.
    pub jobs: &'a [Job],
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
    /// facts to ask for when there is no job, no key when the model is
    /// needed, or the model's wire failing after its tries.
    pub async fn run(&self, record: Value) -> Result<Value, String> {
        let Value::Object(mut record) = record else {
            return Err(String::from("the record is not a JSON object"));
        };
        let mut working = match record.remove("walk") {
            Some(Value::Object(working)) => working,
            _ => Map::new(),
        };
        let mut cost = Cost::of(&record);
        let mut said = None;
        let mut answer = (record.get("answered") == Some(&Value::Bool(true))).then(|| {
            let answer = record.get("answer").and_then(Value::as_str);
            answer.unwrap_or_default().to_owned()
        });
        if !working.contains_key("wanted") {
            if self.jobs.is_empty() {
                return Err(String::from(
                    "the record names no facts under `walk.wanted`, and the command was given no job",
                ));
            }
            let statement = record
                .get("statement")
                .and_then(Value::as_str)
                .filter(|statement| !statement.trim().is_empty());
            let words = answer.take().or_else(|| statement.map(str::to_owned));
            if let Some(words) = words {
                match self.choose(&words, &mut cost).await? {
                    Ok(job) => {
                        working.insert(String::from("job"), Value::from(job.name.as_str()));
                        working.insert(String::from("wanted"), job.wanted.clone());
                    }
                    Err(why) => said = Some(why),
                }
            }
        }
        let asked = working.remove("asked");
        let home = self.places.home.as_deref();
        let mut have = Map::new();
        let next = if let Some(wanted) = working.get("wanted") {
            let facts = form::wanted(wanted)?;
            have = facts
                .iter()
                .filter_map(|fact| {
                    let held = record.get("have")?.get(&fact.name)?;
                    let value = fact.form.take(held, home).ok()?;
                    Some((fact.name.clone(), value))
                })
                .collect();
            let asked = asked
                .as_ref()
                .and_then(Value::as_str)
                .and_then(|asked| facts.iter().find(|fact| fact.name == asked))
                .filter(|fact| !have.contains_key(&fact.name));
            if let Some(answer) = &answer
                && let Some(fact) = asked
            {
                match self.read(fact, answer, &mut cost).await? {
                    Ok(value) => {
                        have.insert(fact.name.clone(), value);
                    }
                    Err(why) => said = Some(why),
                }
            }
            facts
                .into_iter()
                .find(|fact| !have.contains_key(&fact.name))
                .map(|fact| (Some(fact.name), fact.question))
        } else {
            Some((None, self.which()))
        };
        record.remove("answer");
        record.insert(String::from("answered"), Value::Bool(false));
        record.remove("question");
        record.remove("said");
        record.insert(String::from("complete"), Value::Bool(next.is_none()));
        if let Some((asked, question)) = next {
            if let Some(asked) = asked {
                working.insert(String::from("asked"), Value::from(asked));
            }
            record.insert(String::from("question"), Value::from(question));
            if let Some(said) = said {
                record.insert(String::from("said"), Value::from(said));
            }
        }
        record.insert(String::from("have"), Value::Object(have));
        record.insert(String::from("cost"), cost.written(self.settings));
        record.insert(String::from("walk"), Value::Object(working));
        Ok(Value::Object(record))
    }

    /// The question that asks the person which job they mean: each job's
    /// purpose, numbered.
    fn which(&self) -> String {
        let jobs: Vec<String> = self
            .jobs
            .iter()
            .enumerate()
            .map(|(at, job)| format!("{}. {}", at + 1, job.purpose))
            .collect();
        format!("Which of these do you want? {}", jobs.join(" "))
    }

    /// Why `words` cannot go to the model, when they cannot: they are empty,
    /// or over the settings' bytes.
    fn unsendable(&self, words: &str) -> Option<String> {
        if words.is_empty() {
            return Some(String::from("That answer was empty."));
        }
        (words.len() > self.settings.answer_bytes).then(|| {
            format!(
                "That answer is too long to read: keep it under {} bytes.",
                self.settings.answer_bytes
            )
        })
    }

    /// Has the model choose the job `words` ask for: the job, or the one
    /// sentence that tells the person why none was taken.
    async fn choose(&self, words: &str, cost: &mut Cost) -> Result<Result<&Job, String>, String> {
        let words = words.trim();
        if let Some(why) = self.unsendable(words) {
            return Ok(Err(why));
        }
        let turn = self
            .ask(read::JOB_PROMPT, read::choosing(self.jobs, words), cost)
            .await?;
        Ok(
            match read::reply(turn.text.as_deref().unwrap_or(""), "job") {
                Reply::Value(name) => self
                    .jobs
                    .iter()
                    .find(|job| name.as_str() == Some(job.name.as_str()))
                    .ok_or_else(|| String::from("That did not settle which of these you mean.")),
                Reply::Missing(say) => {
                    Err(say.unwrap_or_else(|| String::from("Say which of these you mean.")))
                }
                Reply::Unreadable => Err(String::from("That could not be read.")),
            },
        )
    }

    /// Has the model read `answer` for `fact`: the value to keep, checked, or
    /// the one sentence that tells the person why none was taken.
    async fn read(
        &self,
        fact: &Fact,
        answer: &str,
        cost: &mut Cost,
    ) -> Result<Result<Value, String>, String> {
        let answer = answer.trim();
        let needs = format!("Give {}.", fact.form.sentence());
        if let Some(why) = self.unsendable(answer) {
            return Ok(Err(format!("{why} {needs}")));
        }
        let found = if fact.form.path() {
            find::candidates(&fact.form, answer, self.places, &self.settings.search)
        } else {
            Found::default()
        };
        let turn = self
            .ask(read::PROMPT, read::asking(fact, &found, answer), cost)
            .await?;
        Ok(
            match read::reply(turn.text.as_deref().unwrap_or(""), "value") {
                Reply::Value(value) => fact.form.take(&value, self.places.home.as_deref()),
                Reply::Missing(say) => Err(say.unwrap_or(needs)),
                Reply::Unreadable => Err(format!("That answer could not be read. {needs}")),
            },
        )
    }

    /// Makes one call of `prompt` and `text`, tried again while the host
    /// asks for it, up to the settings' tries, and adds it to `cost`.
    async fn ask(&self, prompt: &str, text: String, cost: &mut Cost) -> Result<Turn, String> {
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
                Message::text(Role::Person, &text),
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
                    return Ok(turn);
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
