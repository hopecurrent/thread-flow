// SPDX-License-Identifier: LicenseRef-Proprietary
//! The facts a job wants, its slots, and the form each value must have. A
//! form is checked here, by code, whatever the model gave (`WALK-forms`),
//! and a job that asks for a secret is refused here (`WALK-secrets`).

use crate::ask;
use crate::read;
use serde_json::Value;
use std::path::{Component, Path, PathBuf};

/// The most facts one job may want.
pub const FACTS_MOST: usize = 20;
/// The most bytes a fact's name may hold.
pub const NAME_MOST: usize = 64;
/// The most bytes a fact's question, or a job's `confirm`, may hold.
pub const QUESTION_MOST: usize = 300;
/// The most bytes a fact's description may hold.
pub const DESCRIPTION_MOST: usize = 200;
/// The most bytes a fact's example may hold.
pub const EXAMPLE_MOST: usize = 100;
/// The most bytes one job's facts may take as the model is told them.
pub const FACTS_BYTES_MOST: usize = 4000;
/// The words that mark a fact as a secret (`WALK-secrets`). Mechanical and
/// crude on purpose: it guards whoever writes a job, not the person.
pub const SECRET_WORDS: [&str; 14] = [
    "key",
    "keys",
    "apikey",
    "password",
    "passwords",
    "passphrase",
    "passcode",
    "token",
    "tokens",
    "secret",
    "secrets",
    "credential",
    "credentials",
    "pin",
];
/// The most bytes a `text` may hold.
pub const TEXT_MOST: usize = 200;
/// The most bytes a `file`'s path may hold.
pub const PATH_MOST: usize = 4096;
/// The most bytes a `file`'s suffix may hold.
pub const SUFFIX_MOST: usize = 32;
/// The most choices a `one-of` may list.
pub const CHOICES_MOST: usize = 20;
/// The most bytes one choice may hold.
pub const CHOICE_MOST: usize = 100;

/// The form an answer must have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Form {
    /// One line of text, not empty.
    Text,
    /// The absolute path of a file on this device, ending in `suffix`.
    File {
        /// What the path ends in; empty for any ending.
        suffix: String,
    },
    /// The absolute path of a folder on this device.
    Folder,
    /// One of the choices listed.
    OneOf {
        /// The choices, in the order the job lists them.
        choices: Vec<String>,
    },
    /// A port, 1 to 65535.
    Port,
}

/// One fact a job wants, a slot: what the model is told of it, the fixed
/// question that asks for it, and the form its value must have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    /// The name the value is kept under.
    pub name: String,
    /// The question, as the person is asked it. An earlier fact's name in
    /// braces stands for its value.
    pub question: String,
    /// One sentence on what the value is, as the model and the person read
    /// it.
    pub description: String,
    /// One value the fact could have.
    pub example: String,
    /// The form of the answer.
    pub form: Form,
    /// Whether the person may leave it out.
    pub optional: bool,
}

/// Whether `text` is one line: it holds no control character.
fn one_line(text: &str) -> bool {
    !text.chars().any(char::is_control)
}

/// Whether `text` is 1 to `most` bytes on one line.
#[must_use]
pub fn bounded(text: &str, most: usize) -> bool {
    !text.is_empty() && text.len() <= most && one_line(text)
}

impl Form {
    /// The form a fact's JSON names, or why it names none.
    fn read(fact: &Value) -> Result<Form, String> {
        match fact.get("form").and_then(Value::as_str) {
            Some("text") => Ok(Form::Text),
            Some("port") => Ok(Form::Port),
            Some("folder") => Ok(Form::Folder),
            Some("file") => {
                let suffix = match fact.get("suffix") {
                    None => "",
                    Some(suffix) => suffix
                        .as_str()
                        .filter(|suffix| bounded(suffix, SUFFIX_MOST))
                        .ok_or_else(|| {
                            format!("a suffix is 1 to {SUFFIX_MOST} bytes on one line")
                        })?,
                };
                Ok(Form::File {
                    suffix: suffix.to_owned(),
                })
            }
            Some("one-of") => {
                let choices: Vec<String> = fact
                    .get("choices")
                    .and_then(Value::as_array)
                    .map(|choices| {
                        choices
                            .iter()
                            .filter_map(Value::as_str)
                            .filter(|choice| bounded(choice, CHOICE_MOST))
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                let listed = fact
                    .get("choices")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                if choices.is_empty() || choices.len() != listed || listed > CHOICES_MOST {
                    return Err(format!(
                        "`choices` is 1 to {CHOICES_MOST} texts, each 1 to {CHOICE_MOST} bytes on one line"
                    ));
                }
                Ok(Form::OneOf { choices })
            }
            _ => Err(String::from(
                "`form` is one of text, file, folder, one-of, and port",
            )),
        }
    }

    /// The form in a few words, as the model is told it and as the person is
    /// told when a value does not have it.
    #[must_use]
    pub fn sentence(&self) -> String {
        match self {
            Form::Text => format!("one line of text, at most {TEXT_MOST} bytes"),
            Form::File { suffix } if suffix.is_empty() => String::from("a file on this device"),
            Form::File { suffix } => format!("a file on this device ending in {suffix}"),
            Form::Folder => String::from("a folder on this device"),
            Form::OneOf { .. } => String::from("exactly one of the choices"),
            Form::Port => String::from("a whole number from 1 to 65535"),
        }
    }

    /// Whether a value of this form is a path on this device, so code can
    /// look for the paths an answer could mean.
    #[must_use]
    pub fn path(&self) -> bool {
        matches!(self, Form::File { .. } | Form::Folder)
    }

    /// The value as it is kept, when `value` has this form. A path may start
    /// with `~`, which stands for `home`.
    ///
    /// # Errors
    ///
    /// One plain sentence to the person, for a value that does not have the
    /// form: what is wrong with it.
    pub fn take(&self, value: &Value, home: Option<&Path>) -> Result<Value, String> {
        let needs = || format!("That is not {}.", self.sentence());
        let text = value.as_str().map(str::trim);
        match self {
            Form::Text => text
                .filter(|text| bounded(text, TEXT_MOST))
                .map(Value::from)
                .ok_or_else(needs),
            Form::File { .. } | Form::Folder => {
                let path = text.map(|path| expanded(path, home)).ok_or_else(needs)?;
                let (ending, what, there): (&str, &str, fn(&std::fs::Metadata) -> bool) = match self
                {
                    Form::File { suffix } => (suffix, "file", std::fs::Metadata::is_file),
                    _ => ("", "folder", std::fs::Metadata::is_dir),
                };
                if !bounded(&path, PATH_MOST) || !absolute(&path) || !path.ends_with(ending) {
                    return Err(needs());
                }
                if std::fs::metadata(&path).is_ok_and(|found| there(&found)) {
                    Ok(Value::from(path))
                } else {
                    Err(format!("No {what} is at that path."))
                }
            }
            Form::OneOf { choices } => text
                .and_then(|text| {
                    choices
                        .iter()
                        .find(|choice| choice.eq_ignore_ascii_case(text))
                })
                .map(|choice| Value::from(choice.as_str()))
                .ok_or_else(needs),
            Form::Port => text
                .map_or_else(|| value.as_u64(), |text| text.parse::<u64>().ok())
                .filter(|port| (1..=65535).contains(port))
                .map(Value::from)
                .ok_or_else(needs),
        }
    }
}

/// `path` with a leading `~` replaced by `home`, when a home is known: `~`
/// alone, or `~` and a separator of this system's paths and what follows.
/// The rest is joined to `home` name by name with the path type, so the
/// whole path is written in this system's one form (`WALK-forms`). Any other
/// text is as it was.
#[must_use]
pub fn expanded(path: &str, home: Option<&Path>) -> String {
    let rest = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(std::path::is_separator) => rest,
        _ => return path.to_owned(),
    };
    home.map_or_else(
        || path.to_owned(),
        |home| {
            let mut whole = home.to_path_buf();
            whole.extend(
                Path::new(rest)
                    .components()
                    .filter(|part| matches!(part, Component::Normal(_) | Component::ParentDir)),
            );
            whole.to_string_lossy().into_owned()
        },
    )
}

/// Whether `path` names a place on this device whatever folder the command
/// runs in: an absolute path, as this system writes one (`WALK-forms`).
#[must_use]
pub fn absolute(path: &str) -> bool {
    Path::new(path).is_absolute()
}

/// `path` as a person and the model are shown it: the home folder at its
/// start written as `~`, and the rest joined to it name by name with the
/// path type, so the whole is written as this system writes paths
/// (`WALK-questions`).
#[must_use]
pub fn shown(path: &str, home: Option<&Path>) -> String {
    home.and_then(|home| Path::new(path).strip_prefix(home).ok())
        .map_or_else(
            || path.to_owned(),
            |rest| {
                let mut short = PathBuf::from("~");
                short.extend(rest.components());
                short.to_string_lossy().into_owned()
            },
        )
}

/// The word in `text` that marks a secret, if it holds one.
fn secret(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    lower
        .split(|letter: char| !letter.is_alphanumeric())
        .find_map(|word| SECRET_WORDS.into_iter().find(|secret| *secret == word))
}

/// The `confirm` of a job that is hard to undo: the question asked outright
/// before the record is complete, which shows every fact's value.
///
/// # Errors
///
/// Words for a text that is not 1 to [`QUESTION_MOST`] bytes on one line, or
/// that does not name exactly the job's `facts` in braces.
pub fn confirm(held: &Value, facts: &[Fact]) -> Result<String, String> {
    let text = held
        .as_str()
        .filter(|text| bounded(text, QUESTION_MOST))
        .ok_or_else(|| format!("`confirm` is 1 to {QUESTION_MOST} bytes on one line"))?;
    let named = ask::named(text)?;
    if let Some(missing) = facts.iter().find(|fact| !named.contains(&&*fact.name)) {
        return Err(format!("`confirm` does not show {{{}}}", missing.name));
    }
    if let Some(other) = named
        .iter()
        .find(|name| !facts.iter().any(|fact| fact.name == **name))
    {
        return Err(format!("`confirm` names {{{other}}}, which is no fact"));
    }
    Ok(text.to_owned())
}

/// The facts a `wanted` list names, in its order.
///
/// # Errors
///
/// Words that name the place, for a list that is not 1 to [`FACTS_MOST`]
/// facts, a fact with a bad name, question, description, example, or form, a
/// name given twice, a fact that asks for a secret, or facts that take more
/// than [`FACTS_BYTES_MOST`] bytes to tell the model.
pub fn wanted(list: &Value) -> Result<Vec<Fact>, String> {
    let list = list
        .as_array()
        .filter(|list| (1..=FACTS_MOST).contains(&list.len()))
        .ok_or_else(|| format!("`wanted` is a list of 1 to {FACTS_MOST} facts"))?;
    let mut facts: Vec<Fact> = Vec::new();
    for (at, fact) in list.iter().enumerate() {
        let place = |why: String| format!("`wanted[{at}]`: {why}");
        let name = fact
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| bounded(name, NAME_MOST))
            .ok_or_else(|| place(format!("`name` is 1 to {NAME_MOST} bytes on one line")))?;
        if facts.iter().any(|fact| fact.name == name) {
            return Err(place(format!("the name {name} is given twice")));
        }
        let text = |key: &str, most: usize| {
            fact.get(key)
                .and_then(Value::as_str)
                .filter(|text| bounded(text, most))
                .map(str::to_owned)
                .ok_or_else(|| place(format!("`{key}` is 1 to {most} bytes on one line")))
        };
        let question = text("question", QUESTION_MOST)?;
        let description = text("description", DESCRIPTION_MOST)?;
        let example = text("example", EXAMPLE_MOST)?;
        for asked in [name, &question, &description] {
            if let Some(word) = secret(asked) {
                return Err(place(format!(
                    "{name} asks for a secret (`{word}`): a secret is never asked for through a model (design/policies/models.md, Asking 7)"
                )));
            }
        }
        for named in ask::named(&question).map_err(place)? {
            if !facts
                .iter()
                .any(|fact| fact.name == named && !fact.optional)
            {
                return Err(place(format!(
                    "`question` names {{{named}}}, which is no earlier fact that is always given"
                )));
            }
        }
        let optional = match fact.get("optional") {
            None => false,
            Some(optional) => optional
                .as_bool()
                .ok_or_else(|| place(String::from("`optional` is true or false")))?,
        };
        facts.push(Fact {
            name: name.to_owned(),
            question,
            description,
            example,
            form: Form::read(fact).map_err(place)?,
            optional,
        });
    }
    if facts
        .iter()
        .map(|fact| read::told(fact).len())
        .sum::<usize>()
        > FACTS_BYTES_MOST
    {
        return Err(format!(
            "`wanted` takes more than {FACTS_BYTES_MOST} bytes to tell the model"
        ));
    }
    Ok(facts)
}
