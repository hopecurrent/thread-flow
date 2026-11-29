// SPDX-License-Identifier: LicenseRef-Proprietary
//! A practice: a shareable way of working, its routines, and the cards a
//! routine makes (`specs/09-practice.md`).

use std::error::Error;
use std::fmt;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::commitment::{Terms, What};
use crate::resource::{BadResource, Source, check_id, check_name};
use crate::task::{Doer, DoneWhen, Needs};

/// The largest goal, in bytes of UTF-8.
pub const GOAL_BYTES: usize = 2_000;
/// The largest capability, in bytes of UTF-8.
pub const CAPABILITY_BYTES: usize = 200;
/// The largest policy text, in bytes of UTF-8.
pub const POLICY_BYTES: usize = 2_000;
/// The largest evidence text, in bytes of UTF-8.
pub const EVIDENCE_BYTES: usize = 1_000;

/// The largest practice body, in bytes of JSON.
pub const PRACTICE_BODY_BYTES: usize = 65_536;

/// A role a practice names, with what its character must be able to do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PracticeRole {
    /// The name a person reads.
    pub name: String,
    /// What the role's character must be able to do.
    #[serde(default)]
    pub capabilities: Vec<String>,
}

/// A character template a practice needs, at a version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PracticeTemplate {
    /// The template's id.
    pub id: String,
    /// The version the practice needs.
    pub version: u32,
}

/// What a practice requires from a workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RequiredKind {
    /// A folder, with a gate when the requirement says so.
    Folder,
    /// A mailbox.
    Mailbox,
    /// A budget.
    Budget,
}

impl RequiredKind {
    /// The word the practice writes.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            RequiredKind::Folder => "folder",
            RequiredKind::Mailbox => "mailbox",
            RequiredKind::Budget => "budget",
        }
    }

    /// The words a refusal names.
    #[must_use]
    pub fn words(self, gate: bool) -> &'static str {
        match self {
            RequiredKind::Folder if gate => "a folder with a gate",
            RequiredKind::Folder => "a folder",
            RequiredKind::Mailbox => "a mailbox",
            RequiredKind::Budget => "a budget",
        }
    }
}

/// One resource a practice requires.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequiredResource {
    /// What kind of resource.
    pub kind: RequiredKind,
    /// Whether a folder must have a gate. Other kinds carry false.
    #[serde(default)]
    pub gate: bool,
}

impl RequiredResource {
    /// The words a refusal names.
    #[must_use]
    pub fn words(self) -> &'static str {
        self.kind.words(self.gate)
    }
}

/// One policy rule a practice imports. Its id is the name the ledger uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyRule {
    /// The id the ledger can name.
    pub id: String,
    /// The rule in words.
    pub text: String,
}

/// Who does a routine's step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StepDoer {
    /// A role the practice names; dispatch fills it.
    Role(String),
    /// A named character template.
    Character(String),
    /// Nobody: dispatch fills it.
    Nobody,
}

/// One step of a routine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The name a person reads and a refusal names.
    pub name: String,
    /// What the step's card promises.
    pub outcome: Terms,
    /// Who does it.
    pub doer: StepDoer,
    /// What the card asks of its doer.
    #[serde(default)]
    pub needs: Vec<String>,
    /// What a draft must cite.
    #[serde(default)]
    pub evidence: Vec<String>,
    /// Who checks the result: `person`, `gate`, or `none`.
    pub approval: String,
    /// The step before it in the same routine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits: Option<String>,
    /// The next step, or none at the routine's end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then: Option<String>,
}

/// A reusable sequence inside a practice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Routine {
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
    /// Its steps, in order. A routine may have no step.
    #[serde(default)]
    pub steps: Vec<Step>,
}

/// The practice and routine version that made a card.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PracticeRef {
    /// The practice's id.
    pub practice: String,
    /// The practice's version.
    pub version: u32,
    /// The routine's id.
    pub routine: String,
}

/// A practice: a shareable way of working.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Practice {
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
    /// The version a workspace imported.
    pub version: u32,
    /// What the practice is for.
    pub goal: String,
    /// Where it came from.
    pub source: Source,
    /// The workspace it is imported into.
    pub workspace: String,
    /// The roles it names.
    #[serde(default)]
    pub roles: Vec<PracticeRole>,
    /// The character templates it needs.
    #[serde(default)]
    pub templates: Vec<PracticeTemplate>,
    /// The resources it requires.
    #[serde(default)]
    pub resources: Vec<RequiredResource>,
    /// The policy rules it imports.
    #[serde(default)]
    pub policy: Vec<PolicyRule>,
    /// Its routines.
    #[serde(default)]
    pub routines: Vec<Routine>,
    /// When the store first wrote it.
    #[serde(skip, default = "epoch")]
    pub created_at: SystemTime,
    /// When the store last wrote it.
    #[serde(skip, default = "epoch")]
    pub updated_at: SystemTime,
}

fn epoch() -> SystemTime {
    SystemTime::UNIX_EPOCH
}

/// Why a practice was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadPractice {
    /// The id is not a lowercase slug.
    Id(String),
    /// The name is empty, too long, or holds a control character.
    Name(String),
    /// The version is zero.
    Version,
    /// The workspace is not a lowercase slug.
    Workspace(String),
    /// The goal is empty, too long, or holds a control character.
    Goal(String),
    /// A role is not allowed.
    Role(String),
    /// A template is not allowed.
    Template(String),
    /// A required resource is not allowed.
    Resource(String),
    /// A policy rule is not allowed.
    Policy(String),
    /// A routine is not allowed.
    Routine(String),
    /// A step is not allowed. The routine and step are named.
    Step {
        /// The routine's id.
        routine: String,
        /// The step's name.
        step: String,
        /// Why it is refused.
        why: String,
    },
    /// A required resource is missing at import.
    MissingResource(String),
    /// A required character template is missing at import.
    MissingTemplate(String),
    /// A builtin practice is read-only.
    ReadOnly,
    /// The practice body is not valid JSON, or carries a field a practice
    /// does not have.
    Data(String),
    /// A time is before 1970.
    Time,
}

impl fmt::Display for BadPractice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BadPractice::Id(id) => write!(f, "the practice id {id:?} is not a lowercase slug"),
            BadPractice::Name(name) => write!(
                f,
                "the practice name {name:?} is empty, too long, or holds a control character"
            ),
            BadPractice::Version => write!(f, "the practice version is zero"),
            BadPractice::Workspace(workspace) => {
                write!(f, "the workspace {workspace:?} is not a lowercase slug")
            }
            BadPractice::Goal(goal) => write!(
                f,
                "the practice goal {goal:?} is empty, too long, or holds a control character"
            ),
            BadPractice::Role(role) => write!(f, "the practice role {role:?} is not allowed"),
            BadPractice::Template(template) => {
                write!(f, "the practice template {template:?} is not allowed")
            }
            BadPractice::Resource(resource) => {
                write!(f, "the practice resource {resource:?} is not allowed")
            }
            BadPractice::Policy(policy) => {
                write!(f, "the practice policy {policy:?} is not allowed")
            }
            BadPractice::Routine(routine) => {
                write!(f, "the practice routine {routine:?} is not allowed")
            }
            BadPractice::Step { routine, step, why } => {
                write!(f, "the routine {routine:?} step {step:?}: {why}")
            }
            BadPractice::MissingResource(resource) => {
                write!(
                    f,
                    "the practice needs {resource}, and the workspace does not have it"
                )
            }
            BadPractice::MissingTemplate(template) => {
                write!(
                    f,
                    "the practice needs the character template {template:?}, and the workspace does not have it"
                )
            }
            BadPractice::ReadOnly => write!(f, "a builtin practice is read-only"),
            BadPractice::Data(data) => write!(f, "the practice body is not valid: {data}"),
            BadPractice::Time => write!(f, "a practice time is before 1970"),
        }
    }
}

impl Error for BadPractice {}

impl From<BadPractice> for std::io::Error {
    fn from(err: BadPractice) -> std::io::Error {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, err.to_string())
    }
}

/// One card a routine's step makes, before the ledger writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardShape {
    /// The step's name.
    pub step: String,
    /// The card's terms.
    pub terms: Terms,
    /// What checks the card's result.
    pub done_when: DoneWhen,
    /// Who does the card.
    pub doer: Doer,
    /// The role the practice names, when the step names one.
    pub role: Option<String>,
    /// What the card asks of its doer.
    pub needs: Vec<String>,
    /// What a draft must cite.
    pub evidence: Vec<String>,
    /// The step before it, as a place in the routine's cards.
    pub waits: Option<usize>,
    /// The step it is part of, as a place in the routine's cards.
    pub part_of: Option<usize>,
    /// The practice and routine version that made it.
    pub practice: PracticeRef,
}

impl Practice {
    /// A new practice written at `now`.
    ///
    /// # Errors
    ///
    /// [`BadPractice`] for the first part that does not fit.
    pub fn new(mut practice: Practice, now: SystemTime) -> Result<Practice, BadPractice> {
        practice.created_at = now;
        practice.updated_at = now;
        practice.check()?;
        Ok(practice)
    }

    /// A practice as a store read it, with its two times.
    ///
    /// # Errors
    ///
    /// [`BadPractice`] for the first part that does not fit.
    pub fn restore(
        mut practice: Practice,
        created_at: SystemTime,
        updated_at: SystemTime,
    ) -> Result<Practice, BadPractice> {
        practice.created_at = created_at;
        practice.updated_at = updated_at;
        practice.check()?;
        Ok(practice)
    }

    /// Puts `name` and the time in place of what the practice held. The id,
    /// version, source, workspace, and creation time stay.
    ///
    /// # Errors
    ///
    /// [`BadPractice`] when the name or the time is not allowed.
    pub fn update(&mut self, name: &str, now: SystemTime) -> Result<(), BadPractice> {
        if self.source == Source::Builtin {
            return Err(BadPractice::ReadOnly);
        }
        let mut candidate = self.clone();
        candidate.name = name.to_owned();
        candidate.updated_at = now;
        candidate.check()?;
        *self = candidate;
        Ok(())
    }

    /// The practice as JSON for the store.
    ///
    /// # Errors
    ///
    /// [`BadPractice::Data`] when the JSON writer refuses it.
    pub fn to_json(&self) -> Result<String, BadPractice> {
        serde_json::to_string(self).map_err(|err| BadPractice::Data(err.to_string()))
    }

    /// The practice a store kept, or the reason the text is not one.
    ///
    /// # Errors
    ///
    /// [`BadPractice::Data`] when the text is not a practice, or carries a
    /// field a practice does not have, or when a part does not fit.
    pub fn from_json(text: &str) -> Result<Practice, BadPractice> {
        let practice: Practice =
            serde_json::from_str(text).map_err(|err| BadPractice::Data(err.to_string()))?;
        practice.check()?;
        Ok(practice)
    }

    /// The role with this name, when the practice has one.
    #[must_use]
    pub fn role(&self, name: &str) -> Option<&PracticeRole> {
        self.roles.iter().find(|role| role.name == name)
    }

    /// The routine with this id, when the practice has one.
    #[must_use]
    pub fn routine(&self, id: &str) -> Option<&Routine> {
        self.routines.iter().find(|routine| routine.id == id)
    }

    /// Whether every part fits `PRAC-model`.
    ///
    /// # Errors
    ///
    /// [`BadPractice`] for the first part that does not.
    pub fn check(&self) -> Result<(), BadPractice> {
        check_id(&self.id).map_err(|err| BadPractice::Id(id_from(err)))?;
        check_name(&self.name).map_err(|err| BadPractice::Name(name_from(err)))?;
        if self.version == 0 {
            return Err(BadPractice::Version);
        }
        check_id(&self.workspace).map_err(|err| BadPractice::Workspace(id_from(err)))?;
        text(&self.goal, GOAL_BYTES).map_err(BadPractice::Goal)?;
        self.check_roles()?;
        self.check_templates()?;
        self.check_resources()?;
        self.check_policy()?;
        self.check_routines()?;
        if self
            .created_at
            .duration_since(SystemTime::UNIX_EPOCH)
            .is_err()
            || self
                .updated_at
                .duration_since(SystemTime::UNIX_EPOCH)
                .is_err()
        {
            return Err(BadPractice::Time);
        }
        Ok(())
    }

    fn check_roles(&self) -> Result<(), BadPractice> {
        for (at, role) in self.roles.iter().enumerate() {
            check_name(&role.name).map_err(|err| BadPractice::Role(name_from(err)))?;
            if self.roles[..at]
                .iter()
                .any(|before| before.name == role.name)
            {
                return Err(BadPractice::Role(role.name.clone()));
            }
            for capability in &role.capabilities {
                text(capability, CAPABILITY_BYTES).map_err(BadPractice::Role)?;
            }
            let mut seen: Vec<&String> = Vec::new();
            for capability in &role.capabilities {
                if seen.contains(&capability) {
                    return Err(BadPractice::Role(capability.clone()));
                }
                seen.push(capability);
            }
        }
        Ok(())
    }

    fn check_templates(&self) -> Result<(), BadPractice> {
        for (at, template) in self.templates.iter().enumerate() {
            check_id(&template.id).map_err(|err| BadPractice::Template(id_from(err)))?;
            if template.version == 0 {
                return Err(BadPractice::Template(template.id.clone()));
            }
            if self.templates[..at]
                .iter()
                .any(|before| before.id == template.id)
            {
                return Err(BadPractice::Template(template.id.clone()));
            }
        }
        Ok(())
    }

    fn check_resources(&self) -> Result<(), BadPractice> {
        for (at, resource) in self.resources.iter().enumerate() {
            if resource.gate && resource.kind != RequiredKind::Folder {
                return Err(BadPractice::Resource(resource.words().to_owned()));
            }
            if self.resources[..at]
                .iter()
                .any(|before| before.kind == resource.kind)
            {
                return Err(BadPractice::Resource(resource.words().to_owned()));
            }
        }
        Ok(())
    }

    fn check_policy(&self) -> Result<(), BadPractice> {
        for (at, rule) in self.policy.iter().enumerate() {
            check_id(&rule.id).map_err(|err| BadPractice::Policy(id_from(err)))?;
            text(&rule.text, POLICY_BYTES).map_err(BadPractice::Policy)?;
            if self.policy[..at].iter().any(|before| before.id == rule.id) {
                return Err(BadPractice::Policy(rule.id.clone()));
            }
        }
        Ok(())
    }

    fn check_routines(&self) -> Result<(), BadPractice> {
        for (at, routine) in self.routines.iter().enumerate() {
            check_id(&routine.id).map_err(|err| BadPractice::Routine(id_from(err)))?;
            check_name(&routine.name).map_err(|err| BadPractice::Routine(name_from(err)))?;
            if self.routines[..at]
                .iter()
                .any(|before| before.id == routine.id)
            {
                return Err(BadPractice::Routine(routine.id.clone()));
            }
            self.check_routine(routine)?;
        }
        Ok(())
    }

    /// Whether every step of `routine` fits the ledger's states.
    ///
    /// # Errors
    ///
    /// [`BadPractice::Step`] naming the routine and the step.
    pub fn check_routine(&self, routine: &Routine) -> Result<(), BadPractice> {
        for (at, step) in routine.steps.iter().enumerate() {
            let refuse = |why: String| BadPractice::Step {
                routine: routine.id.clone(),
                step: step.name.clone(),
                why,
            };
            check_name(&step.name).map_err(|err| refuse(name_from(err)))?;
            if routine.steps[..at]
                .iter()
                .any(|before| before.name == step.name)
            {
                return Err(refuse(String::from("the step's name comes twice")));
            }
            if step
                .outcome
                .by
                .is_some_and(|by| by.duration_since(SystemTime::UNIX_EPOCH).is_err())
            {
                return Err(refuse(String::from("the step's due time is before 1970")));
            }
            let _ = What::new(step.outcome.what.as_str()).map_err(|err| refuse(err.to_string()))?;
            match &step.doer {
                StepDoer::Role(role) => {
                    if self.role(role).is_none() {
                        return Err(refuse(format!(
                            "the doer role {role:?} is not one the practice names"
                        )));
                    }
                }
                StepDoer::Character(character) => {
                    check_name(character).map_err(|err| refuse(name_from(err)))?;
                }
                StepDoer::Nobody => {}
            }
            Needs::new(step.needs.clone()).map_err(|err| refuse(err.0))?;
            for evidence in &step.evidence {
                text(evidence, EVIDENCE_BYTES).map_err(refuse)?;
            }
            match step.approval.as_str() {
                "person" | "gate" => {
                    if step.evidence.is_empty() {
                        return Err(refuse(String::from(
                            "the step has an approval and no evidence",
                        )));
                    }
                }
                "none" => {}
                other => {
                    return Err(refuse(format!(
                        "the approval {other:?} is not person, gate, or none"
                    )));
                }
            }
            let previous = at
                .checked_sub(1)
                .and_then(|before| routine.steps.get(before));
            let next = routine.steps.get(at + 1);
            if previous.is_none() && step.waits.is_some() {
                return Err(refuse(String::from("the first step waits on a step")));
            }
            if let Some(previous) = previous
                && step.waits.as_deref() != Some(previous.name.as_str())
            {
                return Err(refuse(format!(
                    "the step waits on {:?}, not the step before it, {:?}",
                    step.waits, previous.name
                )));
            }
            if next.is_none() && step.then.is_some() {
                return Err(refuse(String::from("the last step goes on to a step")));
            }
            if let Some(next) = next
                && step.then.as_deref() != Some(next.name.as_str())
            {
                return Err(refuse(format!(
                    "the step goes on to {:?}, not the step after it, {:?}",
                    step.then, next.name
                )));
            }
        }
        Ok(())
    }
}

/// Expands one routine into the cards its steps make.
///
/// Every step becomes one card. Its approval becomes the card's mark, its
/// order becomes waits-on and part-of links, and its doer, needs, and
/// evidence become the card's.
///
/// # Errors
///
/// [`BadPractice`] when the practice or the routine does not fit, or when a
/// step cannot be expressed by the ledger's states. A refused step is named.
pub fn expand(practice: &Practice, routine_id: &str) -> Result<Vec<CardShape>, BadPractice> {
    practice.check()?;
    let routine = practice
        .routine(routine_id)
        .ok_or_else(|| BadPractice::Routine(routine_id.to_owned()))?;
    practice.check_routine(routine)?;
    let practice_ref = PracticeRef {
        practice: practice.id.clone(),
        version: practice.version,
        routine: routine.id.clone(),
    };
    let mut shapes = Vec::with_capacity(routine.steps.len());
    for (at, step) in routine.steps.iter().enumerate() {
        let done_when = match step.approval.as_str() {
            "person" => DoneWhen::Person,
            "gate" => DoneWhen::Check,
            _ => DoneWhen::LargerTask,
        };
        let (doer, role) = match &step.doer {
            StepDoer::Role(role) => (Doer::Nobody, Some(role.clone())),
            StepDoer::Character(character) => (
                Doer::Character {
                    model: character.clone(),
                },
                None,
            ),
            StepDoer::Nobody => (Doer::Nobody, None),
        };
        let previous = at.checked_sub(1);
        shapes.push(CardShape {
            step: step.name.clone(),
            terms: step.outcome.clone(),
            done_when,
            doer,
            role,
            needs: step.needs.clone(),
            evidence: step.evidence.clone(),
            waits: previous,
            part_of: if at == 0 { None } else { Some(0) },
            practice: practice_ref.clone(),
        });
    }
    Ok(shapes)
}

fn text(value: &str, largest: usize) -> Result<(), String> {
    if value.trim().is_empty() || value.len() > largest || value.chars().any(char::is_control) {
        Err(value.to_owned())
    } else {
        Ok(())
    }
}

fn id_from(err: BadResource) -> String {
    match err {
        BadResource::Id(id) => id,
        other => other.to_string(),
    }
}

fn name_from(err: BadResource) -> String {
    match err {
        BadResource::Name(name) => name,
        other => other.to_string(),
    }
}
