// SPDX-License-Identifier: LicenseRef-Proprietary
//! The undertaking's rubric: the pillars it holds itself to, their weights and
//! bars, the rules and roles it defines, and the words a person reads about
//! them.
//!
//! # One declaration, three readers
//!
//! [`Template`] is the one shape. Its JSON Schema comes from `schemars`, so the
//! settings screens draw a form from it and a validator refuses a template that
//! breaks it; the reviewer's prompt asks each pillar's [`Pillar::question`].
//! The core holds none of this: it keeps a finding with an opaque pillar id and
//! names no quality model ([`Template::pillar`] maps an id to its pillar, and
//! nothing else does).
//!
//! # Every word a person reads is a key
//!
//! A derived schema carries a doc comment as its `description` and a field name
//! as its `title`. English prose in either would make the form English forever,
//! so every user-visible part of a template is a message key, such as
//! `pillar.reliability.question`, and each template carries its own catalog
//! ([`Catalog`]) that resolves the keys. A key the catalog does not resolve
//! shows as the key itself, never as English ([`Catalog::resolve`]).
//!
//! # What this module refuses
//!
//! A template is checked as it loads ([`Template::from_toml`]): a weight outside
//! 0 to 100, a pillar, rule, or role id that repeats, a role serving a pillar
//! the template does not have, and a field the shape does not name are each
//! refused with the place and the reason. A key the template's own catalog does
//! not resolve is refused too, when the two load together ([`load`]).

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thread_flow::store::Store;
use ts_rs::TS;

/// The form of a counted phrase every language has, which marks an object of
/// lines as the forms of one.
pub const PLURAL_OTHER: &str = "other";

/// The largest weight a pillar may carry, as a percentage.
pub const WEIGHT_MOST: u8 = 100;

// A pillar: one concern the undertaking holds itself to, and the question the
// reviewer asks about it. Every field a person reads is a key into the
// template's catalog, and the docs on the fields below are those keys, since
// `schemars` writes them into the schema. The weight is a number.
/// `schema.pillar`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
#[schemars(deny_unknown_fields)]
pub struct Pillar {
    /// `field.pillar.id`
    pub id: String,
    /// `pillar.<name>.question`
    pub question: String,
    /// `field.pillar.weight`
    #[schemars(range(max = 100))]
    pub weight: u8,
    /// `field.pillar.bar`
    pub bar: Bar,
}

// What makes a pillar sound enough, and what a finding against it says.
/// `schema.bar`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
#[schemars(deny_unknown_fields)]
pub struct Bar {
    /// `pillar.<name>.bar.finding`
    pub finding: String,
    /// `pillar.<name>.bar.below`
    pub below: String,
}

// A rule the undertaking makes its own, by its key into the catalog.
/// `schema.rule`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
#[schemars(deny_unknown_fields)]
pub struct Rule {
    /// `field.rule.id`
    pub id: String,
}

// A role the undertaking defines, by its key into the catalog and the pillar
// it serves.
/// `schema.role`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
#[schemars(deny_unknown_fields)]
pub struct Role {
    /// `field.role.id`
    pub id: String,
    /// `field.role.pillar`
    pub pillar: String,
}

// A number the undertaking measures itself by: a command its own tooling runs,
// how to read one number out of what the command prints, and what that number
// means. The undertaking holds these, not the template, and a template gains
// them the day the undertaking hands them on.
/// `schema.signal`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
#[schemars(deny_unknown_fields)]
pub struct Signal {
    /// `field.signal.id`
    pub id: String,
    /// `field.signal.pillar`
    pub pillar: String,
    /// `signal.<id>.needs`
    pub needs: String,
    /// `field.signal.command`
    pub command: Vec<String>,
    /// `field.signal.reads`
    pub reads: Reads,
    /// `field.signal.unit`
    pub unit: Unit,
    /// `field.signal.better`
    pub better: Better,
}

/// `schema.reads`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Reads {
    /// `reads.status`
    Status,
    /// `reads.number`
    Number {
        /// `field.reads.pattern`
        pattern: String,
    },
}

/// `schema.unit`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Unit {
    /// `unit.percent`
    Percent,
    /// `unit.count`
    Count,
    /// `unit.micro-usd`
    MicroUsd,
    /// `unit.milliseconds`
    Milliseconds,
}

/// `schema.better`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Better {
    /// `better.higher`
    Higher,
    /// `better.lower`
    Lower,
}

// An undertaking's rubric, as one template keeps it: its name and language
// keys, its pillars, its rules and its roles.
/// `schema.template`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
#[schemars(deny_unknown_fields, title = "schema.template")]
pub struct Template {
    /// `field.template.id`
    pub id: String,
    /// `template.title`
    pub title: String,
    /// `field.template.lang`
    pub lang: String,
    /// `field.template.direction`
    pub direction: String,
    /// `field.template.pillars`
    pub pillars: Vec<Pillar>,
    /// `field.template.rules`
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// `field.template.roles`
    #[serde(default)]
    pub roles: Vec<Role>,
    /// `field.template.signals`
    #[serde(default)]
    pub signals: Vec<Signal>,
}

/// A template read from its files, with the words its catalog resolves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    /// The template's data.
    pub template: Template,
    /// Its catalog, by key.
    pub catalog: Catalog,
}

/// Why a template is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The file is not a template of this shape.
    Shape(String),
    /// A weight is over [`WEIGHT_MOST`].
    Weight {
        /// The pillar.
        pillar: String,
        /// The weight it gave.
        weight: u8,
    },
    /// A pillar id repeats.
    PillarTwice(String),
    /// A rule id or a role id repeats.
    Twice(String),
    /// A signal or a role serves a pillar the template does not have.
    UnknownPillar(String),
    /// An id is not a plain word, so the keys derived from it would not be.
    BadId(String),
    /// A signal's command is empty, has too many words, or has an empty one.
    BadCommand {
        /// The signal.
        signal: String,
        /// What is wrong with the command.
        why: String,
    },
    /// A key of the template's own that the catalog does not resolve.
    NoWord(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Shape(why) => write!(f, "not a template: {why}"),
            Refused::Weight { pillar, weight } => {
                write!(f, "pillar {pillar}: weight {weight} is over {WEIGHT_MOST}")
            }
            Refused::PillarTwice(id) => write!(f, "pillar {id} is named twice"),
            Refused::Twice(id) => write!(f, "{id} is named twice"),
            Refused::UnknownPillar(id) => write!(f, "no pillar {id}"),
            Refused::BadCommand { signal, why } => write!(f, "signal {signal}: {why}"),
            Refused::BadId(id) => write!(
                f,
                "{id} is not a plain word: use lowercase letters, digits, and hyphens"
            ),
            Refused::NoWord(key) => write!(f, "the catalog has no word for {key}"),
        }
    }
}

impl std::error::Error for Refused {}

/// The most words a signal's command may hold, as a card's script has.
pub const COMMAND_WORDS_MOST: usize = 32;

/// Refuses an id that is not a plain word. A dot in an id would double up in
/// the keys derived from it, and a capital would make two ids that look the
/// same in two places.
fn check_id(id: &str) -> Result<(), Refused> {
    let plain = !id.is_empty()
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if plain {
        Ok(())
    } else {
        Err(Refused::BadId(id.to_owned()))
    }
}

/// Refuses a command the runner could not start.
fn check_command(signal: &Signal) -> Result<(), Refused> {
    let why = match signal.command.len() {
        0 => Some("a command needs a program"),
        n if n > COMMAND_WORDS_MOST => Some("too many words in the command"),
        _ if signal.command.iter().any(String::is_empty) => Some("a word of the command is empty"),
        _ => None,
    };
    match why {
        Some(why) => Err(Refused::BadCommand {
            signal: signal.id.clone(),
            why: why.to_owned(),
        }),
        None => Ok(()),
    }
}

impl Pillar {
    /// The key its title resolves from: `pillar.<id>.title`. The template
    /// declares the id and the catalog holds the word, so the two cannot
    /// disagree.
    #[must_use]
    pub fn title_key(&self) -> String {
        format!("pillar.{}.title", self.id)
    }
}

impl Signal {
    /// The key its title resolves from: `signal.<id>.title`.
    #[must_use]
    pub fn title_key(&self) -> String {
        format!("signal.{}.title", self.id)
    }
}

impl Rule {
    /// The key its words resolve from: `rule.<id>`.
    #[must_use]
    pub fn key(&self) -> String {
        format!("rule.{}", self.id)
    }
}

impl Role {
    /// The key its title resolves from: `role.<id>.title`.
    #[must_use]
    pub fn title_key(&self) -> String {
        format!("role.{}.title", self.id)
    }
}

impl Template {
    /// The template a TOML text holds, checked: every weight is within
    /// [`WEIGHT_MOST`], and no pillar id, rule id, or role id repeats.
    ///
    /// # Errors
    ///
    /// [`Refused::Shape`] when the text is not a template, and otherwise the
    /// first thing [`Template::check`] refuses.
    pub fn from_toml(text: &str) -> Result<Template, Refused> {
        let template: Template =
            toml::from_str(text).map_err(|err| Refused::Shape(err.to_string()))?;
        template.check()?;
        Ok(template)
    }

    /// Checks what the shape alone cannot: the weights and the repeated ids.
    ///
    /// # Errors
    ///
    /// The first thing out of place, in the order the template lists its
    /// pillars, rules, and roles.
    pub fn check(&self) -> Result<(), Refused> {
        let mut pillars = BTreeSet::new();
        for pillar in &self.pillars {
            check_id(&pillar.id)?;
            if pillar.weight > WEIGHT_MOST {
                return Err(Refused::Weight {
                    pillar: pillar.id.clone(),
                    weight: pillar.weight,
                });
            }
            if !pillars.insert(pillar.id.as_str()) {
                return Err(Refused::PillarTwice(pillar.id.clone()));
            }
        }
        let mut rules = BTreeSet::new();
        for rule in &self.rules {
            check_id(&rule.id)?;
            if !rules.insert(rule.id.as_str()) {
                return Err(Refused::Twice(rule.id.clone()));
            }
        }
        let mut roles = BTreeSet::new();
        for role in &self.roles {
            check_id(&role.id)?;
            if !pillars.contains(role.pillar.as_str()) {
                return Err(Refused::UnknownPillar(role.pillar.clone()));
            }
            if !roles.insert(role.id.as_str()) {
                return Err(Refused::Twice(role.id.clone()));
            }
        }
        let mut signals = BTreeSet::new();
        for signal in &self.signals {
            check_id(&signal.id)?;
            if !pillars.contains(signal.pillar.as_str()) {
                return Err(Refused::UnknownPillar(signal.pillar.clone()));
            }
            if !signals.insert(signal.id.as_str()) {
                return Err(Refused::Twice(signal.id.clone()));
            }
            check_command(signal)?;
        }
        Ok(())
    }

    /// The pillar with this id, when the template has one.
    #[must_use]
    pub fn pillar(&self, id: &str) -> Option<&Pillar> {
        self.pillars.iter().find(|pillar| pillar.id == id)
    }

    /// The JSON Schema of a template, derived by `schemars` from
    /// [`Template`]'s own declaration. Every human-facing description is a
    /// message key, so the schema carries no English.
    ///
    /// # Panics
    ///
    /// Never in practice: a schema of this type is JSON, and JSON of a value
    /// this shape cannot fail.
    #[must_use]
    pub fn schema() -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(Template)).unwrap_or_default()
    }

    /// The keys of the shape itself, which every template resolves: the
    /// schema's five names and the fields a form labels.
    pub const SHAPE_KEYS: [&'static str; 37] = [
        "schema.pillar",
        "schema.bar",
        "schema.rule",
        "schema.role",
        "schema.template",
        "field.pillar.id",
        "field.pillar.weight",
        "field.pillar.bar",
        "field.rule.id",
        "field.role.id",
        "field.role.pillar",
        "field.template.id",
        "field.template.lang",
        "field.template.direction",
        "field.template.pillars",
        "field.template.rules",
        "field.template.roles",
        "field.template.signals",
        "field.signal.id",
        "field.signal.pillar",
        "field.signal.command",
        "field.signal.reads",
        "field.signal.unit",
        "field.signal.better",
        "field.reads.pattern",
        "unit.percent",
        "unit.count",
        "unit.micro-usd",
        "unit.milliseconds",
        "better.higher",
        "better.lower",
        "reads.status",
        "reads.number",
        "schema.signal",
        "schema.reads",
        "schema.unit",
        "schema.better",
    ];

    /// The keys this template's own words resolve to in its catalog: the
    /// shape's keys, its title, each pillar's four, each rule's, and each
    /// role's. A pillar's title key comes from its plain id.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = Self::SHAPE_KEYS
            .iter()
            .map(|key| (*key).to_owned())
            .collect();
        keys.push(self.title.clone());
        for pillar in &self.pillars {
            keys.push(pillar.title_key());
            keys.push(pillar.question.clone());
            keys.push(pillar.bar.finding.clone());
            keys.push(pillar.bar.below.clone());
        }
        keys.extend(self.rules.iter().map(Rule::key));
        keys.extend(self.roles.iter().map(Role::title_key));
        for signal in &self.signals {
            keys.push(signal.title_key());
            keys.push(signal.needs.clone());
        }
        keys
    }

    /// Whether the direction is one a page can run in.
    #[must_use]
    pub fn direction_known(&self) -> bool {
        self.direction == "ltr" || self.direction == "rtl"
    }
}

/// One template as it ships: its data and its catalog, both read from the
/// folder and checked together.
///
/// # Errors
///
/// Whatever the TOML or the catalog is refused for, and [`Refused::NoWord`]
/// for each key of the template's own that the catalog does not resolve.
pub fn load(toml_text: &str, catalog_text: &str) -> Result<Loaded, Refused> {
    let template = Template::from_toml(toml_text)?;
    let catalog = Catalog::from_json(catalog_text)?;
    match template.keys().into_iter().find(|key| !catalog.has(key)) {
        Some(key) => Err(Refused::NoWord(key)),
        None => Ok(Loaded { template, catalog }),
    }
}

/// One thing a reviewer is asked about, in the undertaking's own words: the
/// pillar it is asked for, the question, and what falling below the bar looks
/// like. A reviewer answers with a finding or with nothing; it writes no
/// number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The pillar's id exactly as the template declares it, so a finding names
    /// the same string the template does.
    pub id: String,
    /// The pillar's title, resolved.
    pub pillar: String,
    /// The question to answer for it, resolved.
    pub question: String,
    /// What falling below the bar looks like, resolved.
    pub below: String,
}

impl Loaded {
    /// What a reviewer is asked, pillar by pillar, in the template's own
    /// language: the third reader of the one declaration,
    /// beside the schema the forms draw and the check the validator makes. The
    /// order is the template's own, which is the order the undertaking holds
    /// its pillars in.
    #[must_use]
    pub fn asked(&self) -> Vec<Asked> {
        self.template
            .pillars
            .iter()
            .map(|pillar| Asked {
                id: pillar.id.clone(),
                pillar: self.catalog.resolve(&pillar.title_key()),
                question: self.catalog.resolve(&pillar.question),
                below: self.catalog.resolve(&pillar.bar.below),
            })
            .collect()
    }
}

/// The name the store keeps which template an undertaking uses under. It is a
/// setting, not an entry: it holds now, and the undertaking brings it forward
/// when the person changes it. The row holds the template's id, which is the
/// folder its files ship in.
pub const SETTING: &str = "undertaking-template";

/// The template id the store holds, when it holds one.
///
/// # Errors
///
/// Words for a store that cannot read the row, or a row that is not a
/// template id: text that is not UTF-8, or is empty.
pub fn kept(store: &dyn Store) -> Result<Option<String>, String> {
    let Some(body) = store
        .setting(SETTING)
        .map_err(|err| format!("the undertaking's template: {err}"))?
    else {
        return Ok(None);
    };
    let id = String::from_utf8(body).map_err(|err| format!("the stored template id: {err}"))?;
    if id.is_empty() {
        return Err("the stored template id is empty".to_owned());
    }
    Ok(Some(id))
}

/// Keeps `id` as the template the undertaking uses, in place of whatever the
/// store held.
///
/// # Errors
///
/// Words for a store that cannot keep it, or an id the shape refuses.
pub fn keep(store: &mut dyn Store, id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("a template id cannot be empty".to_owned());
    }
    store
        .keep_setting(SETTING, id.as_bytes())
        .map_err(|err| format!("the undertaking's template: {err}"))
}

/// A template's catalog: what each key says, in one language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog {
    words: BTreeMap<String, Word>,
}

/// What one key says: a plain line, or the forms of a counted phrase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Word {
    /// One line, with any `{name}` placeholders kept as they are.
    One(String),
    /// The forms of a counted phrase.
    Forms(Forms),
}

/// The forms of a counted phrase, by CLDR form. `other` is the one form every
/// language has, so it is not optional; a language with more forms adds them to
/// `more`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forms {
    /// The `other` form, which every language has.
    pub other: String,
    /// The other forms, by CLDR's names: `one`, `zero`, `two`, `few`, `many`.
    pub more: BTreeMap<String, String>,
}

impl Catalog {
    /// The catalog a JSON text holds: an object whose leaves are lines or
    /// objects of lines. Its keys dot together, so `{"a": {"b": "c"}}` answers
    /// `a.b`.
    ///
    /// # Errors
    ///
    /// [`Refused::Shape`] when the text is not such an object.
    pub fn from_json(text: &str) -> Result<Catalog, Refused> {
        let root: serde_json::Value =
            serde_json::from_str(text).map_err(|err| Refused::Shape(err.to_string()))?;
        let mut words = BTreeMap::new();
        flatten("", &root, &mut words)?;
        Ok(Catalog { words })
    }

    /// Whether the catalog has a word for `key`.
    #[must_use]
    pub fn has(&self, key: &str) -> bool {
        self.words.contains_key(key)
    }

    /// What `key` says, or the key itself when the catalog does not resolve it.
    /// A missing word shows its key on purpose: a silent fall back to English
    /// is how half a product stays untranslated.
    #[must_use]
    pub fn resolve(&self, key: &str) -> String {
        match self.words.get(key) {
            Some(Word::One(line)) => line.clone(),
            Some(Word::Forms(forms)) => forms.other.clone(),
            None => key.to_owned(),
        }
    }

    /// The forms of the counted phrase at `key`, when the catalog holds one.
    #[must_use]
    pub fn forms(&self, key: &str) -> Option<&Forms> {
        match self.words.get(key) {
            Some(Word::Forms(forms)) => Some(forms),
            _ => None,
        }
    }

    /// Every key the catalog resolves.
    #[must_use]
    pub fn keys(&self) -> Vec<&str> {
        self.words.keys().map(String::as_str).collect()
    }
}

/// Puts each leaf of `node` under its dotted path from `at`, so a leaf's key is
/// the path to it. An object of lines that has `other` becomes the forms of a
/// counted phrase under the object's own key; any other object of lines is a
/// group of keys, and each line keeps its own path.
fn flatten(
    at: &str,
    node: &serde_json::Value,
    out: &mut BTreeMap<String, Word>,
) -> Result<(), Refused> {
    let serde_json::Value::Object(fields) = node else {
        return match node {
            serde_json::Value::String(line) if !at.is_empty() => {
                out.insert(at.to_owned(), Word::One(line.clone()));
                Ok(())
            }
            _ => Err(Refused::Shape(at.to_owned())),
        };
    };
    let lines: Option<BTreeMap<String, String>> = fields
        .iter()
        .map(|(name, value)| value.as_str().map(|line| (name.clone(), line.to_owned())))
        .collect();
    // A counted phrase is the only object of lines a catalog holds: it carries
    // CLDR's forms, and `other` is the one every language has, which marks it.
    // Any other object of lines is a group of keys, such as a pillar's bar, and
    // its lines dot on.
    if let Some(mut forms) = lines
        && !at.is_empty()
        && let Some(other) = forms.remove(PLURAL_OTHER)
    {
        out.insert(at.to_owned(), Word::Forms(Forms { other, more: forms }));
        return Ok(());
    }
    for (name, value) in fields {
        let path = if at.is_empty() {
            name.clone()
        } else {
            format!("{at}.{name}")
        };
        flatten(&path, value, out)?;
    }
    Ok(())
}
