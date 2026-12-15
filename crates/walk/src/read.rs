// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the small model is told and what its reply may be (`WALK-prompt`,
//! `WALK-job-prompt`, `WALK-confirm-prompt`, `WALK-reply`). The model reads
//! one thing the person typed for the slots of one job; it is told nothing
//! else, and what it says is data this crate checks.

use crate::find::{ANYWHERE, Found, Place};
use crate::form::{self, Fact, Form, bounded};
use crate::job::Job;
use serde::Deserialize;
use serde_json::{Map, Value};

/// The kept prompt for reading an answer: the model's whole instruction,
/// the same for every job.
pub const PROMPT: &str = include_str!("prompt.txt");

/// The kept prompt for choosing a job and reading what the same words say
/// for its slots.
pub const JOB_PROMPT: &str = include_str!("job-prompt.txt");

/// The kept prompt for reading the answer to an outright confirmation.
pub const CONFIRM_PROMPT: &str = include_str!("confirm-prompt.txt");

/// The most bytes of the model's sentence a person is shown.
pub const SAY_MOST: usize = 200;

/// The most bytes of a value taken before that the model is shown.
pub const HAVE_MOST: usize = 200;

/// `lines`, numbered from 1, one a line, each after `indent`.
fn numbered<'a>(indent: &str, lines: impl Iterator<Item = &'a String>) -> String {
    lines
        .enumerate()
        .map(|(at, line)| format!("{indent}{}. {line}\n", at + 1))
        .collect()
}

/// One slot as the model is told it: its name, its form, its description, an
/// example, and the choices a job lists.
#[must_use]
pub fn told(fact: &Fact) -> String {
    let choices = match &fact.form {
        Form::OneOf { choices } => numbered("  ", choices.iter()),
        _ => String::new(),
    };
    format!(
        "- {}: {}. {} Example: {}\n{choices}",
        fact.name,
        fact.form.sentence(),
        fact.description,
        fact.example
    )
}

/// The jobs as the model is told them: each one's name, what it is for, and
/// its slots.
#[must_use]
pub fn jobs(jobs: &[Job]) -> String {
    jobs.iter()
        .enumerate()
        .map(|(at, job)| {
            let slots: String = form::wanted(&job.wanted)
                .unwrap_or_default()
                .iter()
                .map(told)
                .collect();
            format!("{}. {}: {}\n{slots}", at + 1, job.name, job.purpose)
        })
        .collect()
}

/// The places the model may name, on one line; nothing when there is none.
/// The last one offered is every place at once.
fn offered(places: &[Place]) -> String {
    let names: Vec<&str> = places
        .iter()
        .map(|place| place.name.as_str())
        .filter(|name| *name != ANYWHERE)
        .collect();
    if names.is_empty() {
        String::new()
    } else {
        format!(
            "Places: {}. When they do not know where: {ANYWHERE}\n",
            names.join(", ")
        )
    }
}

/// One slot as a call shows it.
#[derive(Clone, Debug)]
pub struct Slot<'a> {
    /// The slot.
    pub fact: &'a Fact,
    /// The value taken for it before in this walk, as it is shown.
    pub have: Option<String>,
    /// What code found where the person said it is, each path as shown.
    pub found: Option<Found>,
}

/// What the model is handed beside the reading prompt or the confirming one.
#[derive(Clone, Debug)]
pub struct Seen<'a> {
    /// What the job is for, when one was chosen.
    pub purpose: Option<&'a str>,
    /// The job's slots.
    pub slots: Vec<Slot<'a>>,
    /// The places the model may name.
    pub places: &'a [Place],
    /// What the person was asked for.
    pub asked: &'a str,
}

impl Seen<'_> {
    /// The message: the job, its slots with what was taken and what was
    /// found, the places, what was asked for, and the person's `answer` last.
    #[must_use]
    pub fn message(&self, answer: &str) -> String {
        let job = self
            .purpose
            .map(|purpose| format!("Job: {purpose}\n"))
            .unwrap_or_default();
        let slots: String = self
            .slots
            .iter()
            .map(|slot| {
                let have = match &slot.have {
                    None => String::new(),
                    Some(have) if have.len() > HAVE_MOST => {
                        String::from("  Have: a value too long to show\n")
                    }
                    Some(have) => format!("  Have: {have}\n"),
                };
                let found = slot.found.as_ref().map_or_else(String::new, |found| {
                    let more = if found.more {
                        "  More were found than are listed.\n"
                    } else {
                        ""
                    };
                    format!("{}{more}", numbered("  ", found.paths.iter()))
                });
                format!("{}{have}{found}", told(slot.fact))
            })
            .collect();
        format!(
            "{job}Slots:\n{slots}{}Asked for: {}\nThe person's answer:\n{answer}",
            offered(self.places),
            self.asked
        )
    }
}

/// What the model is handed beside the job prompt: each job with its slots,
/// the places, and the person's words.
#[must_use]
pub fn choosing(listed: &[Job], places: &[Place], words: &str) -> String {
    format!(
        "Jobs:\n{}{}The person's words:\n{words}",
        jobs(listed),
        offered(places)
    )
}

/// What the model read in the person's words. Nothing here is checked yet.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Heard {
    /// The job it chose, when it was asked to choose one.
    pub job: Option<String>,
    /// The slots the words give a value for; a null is not stated.
    pub slots: Option<Map<String, Value>>,
    /// The slot the person wants to give again, or `job`.
    pub again: Option<String>,
    /// Whether the person will not give the slot asked for.
    pub skip: Option<bool>,
    /// Whether the person wants to stop.
    pub stop: Option<bool>,
    /// Whether the person said a plain yes to going on.
    pub yes: Option<bool>,
    /// The model's one sentence to the person.
    pub say: Option<Value>,
}

impl Heard {
    /// The model's sentence, when it may be shown: 1 to [`SAY_MOST`] bytes
    /// on one line.
    #[must_use]
    pub fn sentence(&self) -> Option<String> {
        self.say
            .as_ref()
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|say| bounded(say, SAY_MOST))
            .map(str::to_owned)
    }
}

/// Reads the model's reply: exactly one JSON object that holds no key but
/// those of [`Heard`], each of its own type. Any other reply is none.
#[must_use]
pub fn reply(text: &str) -> Option<Heard> {
    let reply: Map<String, Value> = serde_json::from_str(text.trim()).ok()?;
    serde_json::from_value(Value::Object(reply)).ok()
}
