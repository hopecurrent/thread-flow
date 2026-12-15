// SPDX-License-Identifier: LicenseRef-Proprietary
//! The words a person is asked with (`WALK-questions`, `WALK-reprompt`).
//! Every question is built by code from the job's own text and from what
//! code found: none is a model's, and none costs a call.

use crate::find::{ANYWHERE, Found, Place};
use crate::form::{Fact, Form, shown};
use crate::job::Job;
use serde_json::{Map, Value};
use std::path::Path;

/// The names a question holds in braces, in their order.
///
/// # Errors
///
/// Words for a `{` that no `}` follows.
pub fn named(text: &str) -> Result<Vec<&str>, String> {
    text.split('{')
        .skip(1)
        .map(|piece| {
            piece
                .split_once('}')
                .map(|(name, _)| name)
                .ok_or_else(|| String::from("a `{` has no `}` after it"))
        })
        .collect()
}

/// A value as a person and the model are shown it.
#[must_use]
pub fn value(value: &Value, home: Option<&Path>) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), |text| shown(text, home))
}

/// `text` with each name in braces replaced by its value in `have`.
#[must_use]
pub fn filled(text: &str, have: &Map<String, Value>, home: Option<&Path>) -> String {
    let mut pieces = text.split('{');
    let mut filled = pieces.next().unwrap_or_default().to_owned();
    for piece in pieces {
        let (name, rest) = piece.split_once('}').unwrap_or((piece, ""));
        let held = have
            .get(name)
            .map_or_else(|| String::from("nothing"), |held| value(held, home));
        filled.push_str(&held);
        filled.push_str(rest);
    }
    filled
}

/// `words` as a person lists them: "a, b and c", with `last` before the last.
#[must_use]
pub fn listed(words: &[String], last: &str) -> String {
    match words {
        [] => String::new(),
        [only] => only.clone(),
        [before @ .., end] => format!("{} {last} {end}", before.join(", ")),
    }
}

/// How many times a thing was asked for and not given, as it changes what is
/// said next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss {
    /// The first time: what was found or what is needed, in a line.
    First,
    /// Again: the same with what the value is for, and the ways on.
    Again,
    /// The last time: no more questions, what exists, and the way out.
    Last,
}

/// The reprompt for one slot.
#[derive(Clone, Debug)]
pub struct Reprompt<'a> {
    /// The slot.
    pub fact: &'a Fact,
    /// Where code looked for it and what it found, when the person said a
    /// place.
    pub looked: Option<(&'a Place, &'a Found)>,
    /// The places the person may name.
    pub places: &'a [Place],
    /// The person's home folder.
    pub home: Option<&'a Path>,
}

impl Reprompt<'_> {
    /// What code found at the place, or that it found nothing there; none
    /// when it has not looked.
    fn looked(&self) -> Option<String> {
        let (place, found) = self.looked?;
        if found.paths.is_empty() {
            let kind = match &self.fact.form {
                Form::File { suffix } if !suffix.is_empty() => format!("file ending in {suffix}"),
                Form::Folder => String::from("folder"),
                _ => String::from("file"),
            };
            return Some(format!("I found no {kind} {}.", place.label));
        }
        let names: Vec<String> = found
            .paths
            .iter()
            .map(|path| match place.roots.as_slice() {
                [root] => Path::new(path)
                    .strip_prefix(root)
                    .ok()
                    .filter(|rest| !rest.as_os_str().is_empty())
                    .map_or_else(
                        || shown(path, self.home),
                        |rest| rest.to_string_lossy().into_owned(),
                    ),
                _ => shown(path, self.home),
            })
            .collect();
        let more = if found.more { ", and more," } else { "" };
        Some(format!(
            "I found {}{more} {}.",
            listed(&names, "and"),
            place.label
        ))
    }

    /// What exists for the slot, and how to give it.
    fn help(&self) -> String {
        let Fact {
            name,
            example,
            form,
            ..
        } = self.fact;
        if let Form::OneOf { choices } = form {
            return format!("Which {name} is it: {}?", listed(choices, "or"));
        }
        if !form.path() {
            return format!("I still need the {name}, for example {example}.");
        }
        let found = self
            .looked
            .is_some_and(|(_, found)| !found.paths.is_empty());
        let looked = self.looked();
        if found {
            return format!("{} Which one?", looked.unwrap_or_default());
        }
        let first =
            looked.unwrap_or_else(|| format!("I still need the {name}: {}.", form.sentence()));
        let labels: Vec<String> = self
            .places
            .iter()
            .filter(|place| place.name != ANYWHERE)
            .map(|place| place.label.clone())
            .collect();
        let places = if labels.is_empty() {
            String::from(".")
        } else {
            format!(
                ", or say where it is: {}. Not sure where? Say so.",
                listed(&labels, "or")
            )
        };
        format!("{first} Give its path, for example {example}{places}")
    }

    /// The words that ask for the slot after a miss.
    #[must_use]
    pub fn text(&self, miss: Miss) -> String {
        let Fact {
            name, description, ..
        } = self.fact;
        match miss {
            Miss::First => self.help(),
            Miss::Again => format!(
                "{description} {} You can also change an earlier answer, or stop.",
                self.help()
            ),
            Miss::Last => {
                let exists = match &self.fact.form {
                    Form::OneOf { choices } => {
                        format!("The choices are {}.", listed(choices, "and"))
                    }
                    form => self.looked().unwrap_or_else(|| {
                        format!("It is {}, such as {}.", form.sentence(), self.fact.example)
                    }),
                };
                format!(
                    "I will not ask for the {name} again. {exists} Give the {name} now, or say stop and nothing is done."
                )
            }
        }
    }
}

/// The words that ask which job the person means: `miss` is none the first
/// time.
#[must_use]
pub fn which(jobs: &[Job], miss: Option<Miss>) -> String {
    let listed: Vec<String> = jobs
        .iter()
        .enumerate()
        .map(|(at, job)| format!("{}. {}", at + 1, job.purpose))
        .collect();
    let listed = listed.join(" ");
    match miss {
        None => format!("Which of these do you want? {listed}"),
        Some(Miss::First) => {
            format!("I can do these: {listed} Say the number of one, or what it does.")
        }
        Some(Miss::Again) => format!(
            "I need to know which one before I can ask for the rest. {listed} For example: the first one. You can also stop."
        ),
        Some(Miss::Last) => format!(
            "I will not ask which again. What I can do is this: {listed} Say one now, or say stop and nothing is done."
        ),
    }
}

/// The words that ask outright, with every value in `question`, before a job
/// that is hard to undo: `miss` is none the first time.
#[must_use]
pub fn outright(question: &str, miss: Option<Miss>) -> String {
    match miss {
        None => question.to_owned(),
        Some(Miss::First) => {
            format!("{question} Say yes to go on, say what to change, or say stop.")
        }
        Some(Miss::Again) => format!(
            "Nothing is done yet, and nothing will be without a yes. {question} Say yes, say what to change, or say stop."
        ),
        Some(Miss::Last) => format!(
            "I will not ask again. This waits for a yes: {question} Without one, nothing is done."
        ),
    }
}
