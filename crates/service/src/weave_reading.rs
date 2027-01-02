// SPDX-License-Identifier: LicenseRef-Proprietary
//! Reading a weave: from the weave as written to its `why`, its start, and
//! its states, or a refusal (`specs/11-weaves.md`, section 2.3). The weave's
//! words are handed on with the reading, whole and unparsed, so whoever needs
//! the document itself (a character, a view) has it without another call.
//!
//! A pure function over data, with no port (`design/seams/weaves.md`, "The
//! weave is read, never known"). It names no state of any weave
//! (`WEAVE-no-names`): every name here is a key of weavecode.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

/// The largest weave, in bytes (`WEAVE-read-refuse`).
pub const WEAVE_BYTES: usize = 2_097_152;
/// The most states a weave may have (`WEAVE-read-refuse`).
pub const STATES: usize = 1_000;
/// The largest name of a state, in bytes of UTF-8 (`WEAVE-read-refuse`).
pub const STATE_NAME_BYTES: usize = 200;
/// The largest `why`, in bytes of UTF-8 (`WEAVE-read-refuse`).
pub const WHY_BYTES: usize = 500;

/// The keys of a way out that say where it goes.
const GOES: [&str; 4] = ["go", "otherwise", "completed", "failed"];

/// How a record held in a state has come to rest (`WEAVE-read-rest`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Rest {
    /// The weave did what it is for.
    Finished,
    /// Something went wrong, and the weave could not.
    Failed,
    /// It is back with whoever sent it, who is asked for more.
    Returned,
    /// It is not this weave's to do, and belongs elsewhere.
    Forwarded,
}

impl Rest {
    /// The word a weave writes under `rests`.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Rest::Finished => "finished",
            Rest::Failed => "failed",
            Rest::Returned => "returned",
            Rest::Forwarded => "forwarded",
        }
    }

    /// The kind of rest a weave's word says, or none for any other word.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Rest> {
        [
            Rest::Finished,
            Rest::Failed,
            Rest::Returned,
            Rest::Forwarded,
        ]
        .into_iter()
        .find(|rest| rest.word() == word)
    }
}

/// One state of a weave, as the reading holds it (`WEAVE-read`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    name: String,
    why: Option<String>,
    rest: Option<Rest>,
    way_out: bool,
}

impl State {
    /// The state's name, as the weave writes it.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What the weave says the state is for, or none.
    #[must_use]
    pub fn why(&self) -> Option<&str> {
        self.why.as_deref()
    }

    /// The state's kind of rest, or none when it says no `rests`.
    #[must_use]
    pub fn rest(&self) -> Option<Rest> {
        self.rest
    }

    /// Whether the weave writes a way out of the state.
    #[must_use]
    pub fn has_way_out(&self) -> bool {
        self.way_out
    }

    /// Whether a record held here is at rest: the state says `rests`, or it
    /// says none and has no way out (`WEAVE-read-rest`).
    #[must_use]
    pub fn is_resting(&self) -> bool {
        self.rest.is_some() || !self.way_out
    }
}

/// What reading a weave answers (`WEAVE-read`). It holds the parsed reading
/// (the `why`, the start, the states) and the weave's words as written, whole
/// and unparsed, handed on so a character can read the document itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    why: Option<String>,
    start: String,
    states: Vec<State>,
    words: Vec<u8>,
}

impl Reading {
    /// What the weave says it is for, or none.
    #[must_use]
    pub fn why(&self) -> Option<&str> {
        self.why.as_deref()
    }

    /// The weave's words as written, whole as the reading was given them.
    /// The reading hands them on rather than losing them, so whoever needs
    /// the document itself has it without another call (`WEAVE-read`).
    #[must_use]
    pub fn words(&self) -> &[u8] {
        &self.words
    }

    /// The name of the state a posted record is placed in.
    #[must_use]
    pub fn start(&self) -> &str {
        &self.start
    }

    /// Every state: the written ones in the order written, then each state a
    /// way out goes to that the weave does not write.
    #[must_use]
    pub fn states(&self) -> &[State] {
        &self.states
    }

    /// The state of this name, or none when the weave has no such state.
    #[must_use]
    pub fn state(&self, name: &str) -> Option<&State> {
        self.states.iter().find(|state| state.name == name)
    }
}

/// Where in a weave a refusal points.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Place {
    /// The weave as a whole, or its top.
    Weave,
    /// The weave's `state` key.
    States,
    /// The state written under `state` at this place, counted from zero.
    StateAt(usize),
    /// The state of this name.
    State(String),
    /// A way out of the state of this name.
    WayOut(String),
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Place::Weave => f.write_str("the weave"),
            Place::States => f.write_str("`state`"),
            Place::StateAt(at) => write!(f, "state number {at}, counted from zero"),
            Place::State(name) => write!(f, "state {name:?}"),
            Place::WayOut(name) => write!(f, "a way out of state {name:?}"),
        }
    }
}

/// What is wrong with a state's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NameFault {
    /// The name is empty.
    Empty,
    /// The name is over [`STATE_NAME_BYTES`].
    TooLong,
}

/// What is wrong with a `why`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WhyFault {
    /// It is not a text.
    NotText,
    /// It is empty.
    Empty,
    /// It is over [`WHY_BYTES`].
    TooLong,
    /// It holds a control character.
    Control,
}

/// Why reading refused a weave (`WEAVE-read-refuse`). Each names its place.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refused {
    /// The weave is over [`WEAVE_BYTES`].
    TooLarge {
        /// The weave's size, in bytes.
        bytes: usize,
    },
    /// What must be a JSON object is not one.
    NotAnObject {
        /// The weave, its `state`, or one state.
        place: Place,
    },
    /// The weave names no start.
    NoStart,
    /// The weave names a start it does not have.
    UnknownStart,
    /// The weave has more than [`STATES`] states.
    TooManyStates,
    /// A state's name is empty or too long.
    Name {
        /// The written state, or the way out that goes to it.
        place: Place,
        /// What is wrong with the name.
        fault: NameFault,
    },
    /// A `why` is not a text, is empty, is too long, or holds a control
    /// character.
    Why {
        /// The weave, or the state that says it.
        place: Place,
        /// What is wrong with it.
        fault: WhyFault,
    },
    /// A `rests` is not one of the four kinds.
    Rests {
        /// The state that says it.
        state: String,
    },
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::TooLarge { bytes } => write!(
                f,
                "the weave: {bytes} bytes is over the largest weave, {WEAVE_BYTES} bytes"
            ),
            Refused::NotAnObject { place } => write!(f, "{place}: not a JSON object"),
            Refused::NoStart => f.write_str("`start`: the weave names no start"),
            Refused::UnknownStart => {
                f.write_str("`start`: the weave names a start it does not have")
            }
            Refused::TooManyStates => {
                write!(f, "`state`: the weave has more than {STATES} states")
            }
            Refused::Name {
                place,
                fault: NameFault::Empty,
            } => write!(f, "{place}: the state's name is empty"),
            Refused::Name {
                place,
                fault: NameFault::TooLong,
            } => write!(
                f,
                "{place}: the state's name is over {STATE_NAME_BYTES} bytes"
            ),
            Refused::Why { place, fault } => {
                let what = match fault {
                    WhyFault::NotText => "is not a text",
                    WhyFault::Empty => "is empty",
                    WhyFault::TooLong => "is too long",
                    WhyFault::Control => "holds a control character",
                };
                write!(
                    f,
                    "{place}: `why` {what}; it is 1 to {WHY_BYTES} bytes of text"
                )
            }
            Refused::Rests { state } => write!(
                f,
                "state {state:?}: `rests` is not one of finished, failed, returned, forwarded"
            ),
        }
    }
}

impl Error for Refused {}

/// Reads a weave as written (`WEAVE-read`, `WEAVE-read-rest`).
///
/// Pure: no IO, no clock, and the same bytes give the same answer. It reads
/// `why`, `start`, and under `state` each state's `why`, `rests`, and where
/// its ways out go, and ignores every other key. A state a way out goes to
/// that is not written under `state` is a state too, after the written ones,
/// with no `why`, no kind of rest, and no way out. The weave's words are
/// kept, whole, and handed on through [`Reading::words`], so the reading
/// carries the document itself and not only the parse of it.
///
/// # Errors
///
/// [`Refused`], naming the place, for each fault of `WEAVE-read-refuse`.
pub fn read(weave: &[u8]) -> Result<Reading, Refused> {
    if weave.len() > WEAVE_BYTES {
        return Err(Refused::TooLarge { bytes: weave.len() });
    }
    let Ok(Json::Object(top)) = serde_json::from_slice::<Json>(weave) else {
        return Err(Refused::NotAnObject {
            place: Place::Weave,
        });
    };
    let why = why_of(&top, || Place::Weave)?;
    let written = written(&top)?;
    let mut states = Vec::with_capacity(written.len());
    let mut goes: Vec<(&str, &str)> = Vec::new();
    for (name, body) in &written {
        states.push(state_of(name, body, &mut goes)?);
    }
    let mut names: BTreeSet<&str> = written.iter().map(|(name, _)| *name).collect();
    for (from, to) in goes {
        if names.insert(to) {
            check_name(to, || Place::WayOut(from.to_owned()))?;
            if states.len() >= STATES {
                return Err(Refused::TooManyStates);
            }
            states.push(State {
                name: to.to_owned(),
                why: None,
                rest: None,
                way_out: false,
            });
        }
    }
    let start = match key(&top, "start") {
        Some(Json::Text(start)) if !start.is_empty() => start,
        _ => return Err(Refused::NoStart),
    };
    if !names.contains(start.as_str()) {
        return Err(Refused::UnknownStart);
    }
    Ok(Reading {
        why,
        start: start.clone(),
        states,
        words: weave.to_vec(),
    })
}

/// The states written under `state`, in the order written. A name written
/// twice keeps its first place and its last body.
fn written(top: &[(String, Json)]) -> Result<Vec<(&str, &Json)>, Refused> {
    let entries = match key(top, "state") {
        None => return Ok(Vec::new()),
        Some(Json::Object(entries)) => entries,
        Some(_) => {
            return Err(Refused::NotAnObject {
                place: Place::States,
            });
        }
    };
    let mut written: Vec<(&str, &Json)> = Vec::new();
    let mut places: BTreeMap<&str, usize> = BTreeMap::new();
    for (at, (name, body)) in entries.iter().enumerate() {
        check_name(name, || Place::StateAt(at))?;
        let place = *places.entry(name).or_insert(written.len());
        if let Some(before) = written.get_mut(place) {
            before.1 = body;
        } else if place >= STATES {
            return Err(Refused::TooManyStates);
        } else {
            written.push((name, body));
        }
    }
    Ok(written)
}

/// One written state, and where its ways out go, added to `goes`.
fn state_of<'a>(
    name: &'a str,
    body: &'a Json,
    goes: &mut Vec<(&'a str, &'a str)>,
) -> Result<State, Refused> {
    let Json::Object(body) = body else {
        return Err(Refused::NotAnObject {
            place: Place::State(name.to_owned()),
        });
    };
    let why = why_of(body, || Place::State(name.to_owned()))?;
    let rest = match key(body, "rests") {
        None => None,
        Some(Json::Text(word)) => Some(Rest::from_word(word).ok_or_else(|| Refused::Rests {
            state: name.to_owned(),
        })?),
        Some(_) => {
            return Err(Refused::Rests {
                state: name.to_owned(),
            });
        }
    };
    let before = goes.len();
    if let Some(Json::List(ways)) = key(body, "move") {
        goes.extend(ways.iter().filter_map(goes_to).map(|to| (name, to)));
    }
    Ok(State {
        name: name.to_owned(),
        why,
        rest,
        way_out: goes.len() > before,
    })
}

/// Where one way out goes, or none when it does not say.
fn goes_to(way: &Json) -> Option<&str> {
    let Json::Object(way) = way else {
        return None;
    };
    GOES.iter().find_map(|goes| match key(way, goes) {
        Some(Json::Text(to)) => Some(to.as_str()),
        _ => None,
    })
}

/// The `why` of the weave or of one state, or none when it says none.
fn why_of(object: &[(String, Json)], place: impl Fn() -> Place) -> Result<Option<String>, Refused> {
    let fault = match key(object, "why") {
        None => return Ok(None),
        Some(Json::Text(why)) if why.is_empty() => WhyFault::Empty,
        Some(Json::Text(why)) if why.len() > WHY_BYTES => WhyFault::TooLong,
        Some(Json::Text(why)) if why.chars().any(char::is_control) => WhyFault::Control,
        Some(Json::Text(why)) => return Ok(Some(why.clone())),
        Some(_) => WhyFault::NotText,
    };
    Err(Refused::Why {
        place: place(),
        fault,
    })
}

/// A state's name is not empty and within [`STATE_NAME_BYTES`].
fn check_name(name: &str, place: impl Fn() -> Place) -> Result<(), Refused> {
    let fault = if name.is_empty() {
        NameFault::Empty
    } else if name.len() > STATE_NAME_BYTES {
        NameFault::TooLong
    } else {
        return Ok(());
    };
    Err(Refused::Name {
        place: place(),
        fault,
    })
}

/// The value last written under a key of an object.
fn key<'a>(object: &'a [(String, Json)], name: &str) -> Option<&'a Json> {
    object
        .iter()
        .rev()
        .find(|(written, _)| written == name)
        .map(|(_, value)| value)
}

/// JSON as reading needs it: texts, lists, and objects with their keys in the
/// order written. Every other value is one this module never reads.
enum Json {
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
    Other,
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(JsonVisitor)
    }
}

struct JsonVisitor;

impl<'de> Visitor<'de> for JsonVisitor {
    type Value = Json;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON")
    }

    fn visit_bool<E>(self, _: bool) -> Result<Json, E> {
        Ok(Json::Other)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Json, E> {
        Ok(Json::Other)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Json, E> {
        Ok(Json::Other)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Json, E> {
        Ok(Json::Other)
    }

    fn visit_unit<E>(self) -> Result<Json, E> {
        Ok(Json::Other)
    }

    fn visit_str<E>(self, text: &str) -> Result<Json, E> {
        Ok(Json::Text(text.to_owned()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
        let mut list = Vec::new();
        while let Some(value) = seq.next_element()? {
            list.push(value);
        }
        Ok(Json::List(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
        let mut object = Vec::new();
        while let Some(entry) = map.next_entry()? {
            object.push(entry);
        }
        Ok(Json::Object(object))
    }
}
