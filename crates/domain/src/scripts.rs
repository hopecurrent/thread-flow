// SPDX-License-Identifier: LicenseRef-Proprietary
//! A card's scripts: the named commands its work may run, kept in the
//! card's entries. A local script runs in the card's scratch
//! area, for analysis; a build script runs on the build system. The character
//! names a script; it never writes a command line.

use std::fmt;

/// The most scripts a card holds.
pub const SCRIPTS_MOST: usize = 20;
/// The most bytes in a script's name.
pub const NAME_BYTES: usize = 40;
/// The most words in a script's command line.
pub const WORDS_MOST: usize = 32;
/// The most bytes in one word of a command line.
pub const WORD_BYTES: usize = 1_000;

/// Where a script runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScriptKind {
    /// In the card's scratch area, with no network: analysis such as a
    /// type check or a linter.
    Local,
    /// On the build system.
    Build,
}

impl ScriptKind {
    /// The kind's word, as the store and the protocol write it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            ScriptKind::Local => "local",
            ScriptKind::Build => "build",
        }
    }

    /// The kind a word names.
    #[must_use]
    pub fn from_word(word: &str) -> Option<ScriptKind> {
        match word {
            "local" => Some(ScriptKind::Local),
            "build" => Some(ScriptKind::Build),
            _ => None,
        }
    }
}

/// One script: a name, where it runs, and the program and its arguments,
/// run as they are, with no shell.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize)]
pub struct Script {
    name: String,
    kind: ScriptKind,
    words: Vec<String>,
}

/// Why a script or a list of scripts is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadScript {
    /// The name is empty, longer than [`NAME_BYTES`], or holds something
    /// other than lowercase letters, digits, and `-`.
    Name(String),
    /// The command line has no word, or more than [`WORDS_MOST`].
    Words,
    /// A word is empty, longer than [`WORD_BYTES`], or holds a control
    /// character.
    Word(String),
    /// Two scripts share a name.
    Twice(String),
    /// More than [`SCRIPTS_MOST`] scripts.
    TooMany,
}

impl fmt::Display for BadScript {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BadScript::Name(name) => write!(
                f,
                "a script's name is 1 to {NAME_BYTES} lowercase letters, digits, and -, not {name:?}"
            ),
            BadScript::Words => write!(f, "a command line has 1 to {WORDS_MOST} words"),
            BadScript::Word(word) => write!(
                f,
                "a word is 1 to {WORD_BYTES} bytes with no control character, not {word:?}"
            ),
            BadScript::Twice(name) => write!(f, "two scripts are named {name}"),
            BadScript::TooMany => write!(f, "a card holds at most {SCRIPTS_MOST} scripts"),
        }
    }
}

impl Script {
    /// A script, when its name and its words are allowed.
    ///
    /// # Errors
    ///
    /// [`BadScript`] says which part is not.
    pub fn new(name: &str, kind: ScriptKind, words: Vec<String>) -> Result<Script, BadScript> {
        let name_ok = !name.is_empty()
            && name.len() <= NAME_BYTES
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !name_ok {
            return Err(BadScript::Name(name.to_owned()));
        }
        if words.is_empty() || words.len() > WORDS_MOST {
            return Err(BadScript::Words);
        }
        if let Some(bad) = words
            .iter()
            .find(|w| w.is_empty() || w.len() > WORD_BYTES || w.chars().any(char::is_control))
        {
            return Err(BadScript::Word(bad.clone()));
        }
        Ok(Script {
            name: name.to_owned(),
            kind,
            words,
        })
    }

    /// Its name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where it runs.
    #[must_use]
    pub fn kind(&self) -> ScriptKind {
        self.kind
    }

    /// The program, then its arguments.
    #[must_use]
    pub fn words(&self) -> &[String] {
        &self.words
    }
}

/// A card's scripts, each name once, in the order given.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
pub struct Scripts(Vec<Script>);

impl Scripts {
    /// The list, when it holds at most [`SCRIPTS_MOST`] scripts and no
    /// name twice.
    ///
    /// # Errors
    ///
    /// [`BadScript::TooMany`] or [`BadScript::Twice`].
    pub fn new(scripts: Vec<Script>) -> Result<Scripts, BadScript> {
        if scripts.len() > SCRIPTS_MOST {
            return Err(BadScript::TooMany);
        }
        for (at, script) in scripts.iter().enumerate() {
            if scripts[..at].iter().any(|s| s.name == script.name) {
                return Err(BadScript::Twice(script.name.clone()));
            }
        }
        Ok(Scripts(scripts))
    }

    /// The scripts, in order.
    #[must_use]
    pub fn all(&self) -> &[Script] {
        &self.0
    }

    /// The script named `name`.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&Script> {
        self.0.iter().find(|s| s.name == name)
    }

    /// Whether it holds no script.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The list as text: a line for each script, its name, its kind, and
    /// its words, each after a tab. A word holds no control character, so
    /// neither a tab nor a line feed.
    #[must_use]
    pub fn to_text(&self) -> String {
        self.0
            .iter()
            .map(|s| format!("{}\t{}\t{}\n", s.name, s.kind.word(), s.words.join("\t")))
            .collect()
    }

    /// The list [`Scripts::to_text`] wrote.
    ///
    /// # Errors
    ///
    /// [`BadScript`] for a line that is not a script, or a list that is not
    /// allowed.
    pub fn from_text(text: &str) -> Result<Scripts, BadScript> {
        let mut scripts = Vec::new();
        for line in text.lines() {
            let mut parts = line.split('\t');
            let name = parts.next().unwrap_or("");
            let kind = parts
                .next()
                .and_then(ScriptKind::from_word)
                .ok_or_else(|| BadScript::Name(name.to_owned()))?;
            scripts.push(Script::new(name, kind, parts.map(str::to_owned).collect())?);
        }
        Scripts::new(scripts)
    }
}
