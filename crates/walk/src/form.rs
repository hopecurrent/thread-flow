// SPDX-License-Identifier: LicenseRef-Proprietary
//! The facts a job wants, and the form each answer must have. A form is
//! checked here, by code, whatever the model gave (`WALK-forms`).

use serde_json::Value;
use std::path::Path;

/// The most facts one job may want.
pub const FACTS_MOST: usize = 20;
/// The most bytes a fact's name may hold.
pub const NAME_MOST: usize = 64;
/// The most bytes a fact's question may hold.
pub const QUESTION_MOST: usize = 300;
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

/// One fact a job wants: its name, the fixed question that asks for it, and
/// the form its answer must have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    /// The name the value is kept under.
    pub name: String,
    /// The question, as the person is asked it.
    pub question: String,
    /// The form of the answer.
    pub form: Form,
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

    /// The form in one sentence, as the model is told it and as the person is
    /// told when an answer did not give it.
    #[must_use]
    pub fn sentence(&self) -> String {
        match self {
            Form::Text => format!("one line of text, at most {TEXT_MOST} bytes"),
            Form::File { suffix } if suffix.is_empty() => {
                String::from("a file on this device, by its full path or by where it is")
            }
            Form::File { suffix } => format!(
                "a file on this device ending in {suffix}, by its full path or by where it is"
            ),
            Form::Folder => {
                String::from("a folder on this device, by its full path or by where it is")
            }
            Form::OneOf { choices } => format!("exactly one of: {}", choices.join(", ")),
            Form::Port => String::from("a port: a whole number from 1 to 65535"),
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
    /// form.
    pub fn take(&self, value: &Value, home: Option<&Path>) -> Result<Value, String> {
        let needs = || format!("Give {}.", self.sentence());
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
                if !bounded(&path, PATH_MOST) || !path.starts_with('/') || !path.ends_with(ending) {
                    return Err(needs());
                }
                if std::fs::metadata(&path).is_ok_and(|found| there(&found)) {
                    Ok(Value::from(path))
                } else {
                    Err(format!("No {what} is at that path. {}", needs()))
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
/// alone, or `~/` and what follows. Any other text is as it was.
#[must_use]
pub fn expanded(path: &str, home: Option<&Path>) -> String {
    let rest = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => rest,
        _ => return path.to_owned(),
    };
    home.map_or_else(
        || path.to_owned(),
        |home| format!("{}{rest}", home.to_string_lossy().trim_end_matches('/')),
    )
}

/// The facts a `wanted` list names, in its order.
///
/// # Errors
///
/// Words that name the place, for a list that is not 1 to [`FACTS_MOST`]
/// facts, a fact with a bad name, question, or form, or a name given twice.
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
        let question = fact
            .get("question")
            .and_then(Value::as_str)
            .filter(|question| bounded(question, QUESTION_MOST))
            .ok_or_else(|| {
                place(format!(
                    "`question` is 1 to {QUESTION_MOST} bytes on one line"
                ))
            })?;
        facts.push(Fact {
            name: name.to_owned(),
            question: question.to_owned(),
            form: Form::read(fact).map_err(place)?,
        });
    }
    Ok(facts)
}
