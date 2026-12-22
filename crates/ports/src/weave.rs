// SPDX-License-Identifier: LicenseRef-Proprietary
//! A running weave: the six calls it serves, the messages that cross, their
//! largest sizes, the longest wait, and the one error (`specs/11-weaves.md`,
//! `WEAVE-port`, `WEAVE-calls`, `WEAVE-bounds`, `WEAVE-timeout`,
//! `WEAVE-error`; `design/seams/weaves.md`).
//!
//! A record lives in the running weave and never here. There is no call that
//! deletes a record and none that sets a record's state. The checks in this
//! file are pure: they say whether a message is within its size, and every
//! implementation asks them, so the fake and the adapter refuse alike.

use std::fmt;
use std::time::{Duration, SystemTime};

use serde_json::{Map, Value};

/// The most a record's fields, a patch, or the weave as written may be, as
/// JSON, in bytes: 2 MiB, which is also the most a running weave takes
/// (`WEAVE-bounds`).
pub const BODY_BYTES: usize = 2_097_152;

/// The most the whole answer to any call may be, in bytes (`WEAVE-bounds`).
pub const ANSWER_BYTES: usize = 2_097_152;

/// The most a record id may be, in bytes (`WEAVE-bounds`).
pub const ID_BYTES: usize = 128;

/// The most an idempotency key may be, in bytes (`WEAVE-bounds`).
pub const KEY_BYTES: usize = 128;

/// The most a state's name may be, in bytes (`WEAVE-bounds`).
pub const STATE_BYTES: usize = 200;

/// The most a `why` may be, in bytes (`WEAVE-bounds`).
pub const WHY_BYTES: usize = 500;

/// The most the build, the weavecode version, and the weave's name in a
/// health answer may each be, in bytes (`WEAVE-bounds`).
pub const HEALTH_TEXT_BYTES: usize = 200;

/// The most the weave's SHA-256 in a health answer may be, in bytes: its
/// lower-case hex (`WEAVE-bounds`).
pub const SHA256_BYTES: usize = 64;

/// The most records the records of one state may be (`WEAVE-bounds`).
pub const RECORDS_MOST: usize = 1_000;

/// The most an error's text may be, in bytes (`WEAVE-bounds`, `WEAVE-error`).
pub const ERROR_BYTES: usize = 2_000;

/// The longest wait of every call (`WEAVE-timeout`). A call with a connection
/// and no answer by then fails as [`Reason::TimedOut`]; one with no
/// connection by then, as [`Reason::Unreachable`].
pub const LONGEST_WAIT: Duration = Duration::from_secs(10);

/// A record's fields, and a patch: a JSON object.
pub type Fields = Map<String, Value>;

/// Which running weave a call goes to: its address, and the name of the
/// environment variable that holds its token, never the token
/// (`WEAVE-token`). It is written as it is on a tape, so a replay finds the
/// same answers.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Running {
    /// The `http` or `https` URL the running weave answers at.
    pub address: String,
    /// The name of the token's variable; none for a weave that asks no token.
    pub token_variable: Option<String>,
}

impl Running {
    /// The running weave at `address` whose token is in `token_variable`.
    #[must_use]
    pub fn at(address: &str, token_variable: Option<&str>) -> Running {
        Running {
            address: address.to_owned(),
            token_variable: token_variable.map(str::to_owned),
        }
    }
}

/// What a running weave says of itself: that it runs, and what it is.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Health {
    /// The build of the binary that runs the weave.
    pub build: String,
    /// The weavecode version that binary reads.
    pub weavecode: String,
    /// The weave's name.
    pub name: String,
    /// The SHA-256 of the weave as written, in lower-case hex.
    pub sha256: String,
}

impl Health {
    /// Whether every text is within its size.
    ///
    /// # Errors
    ///
    /// [`Reason::TooLarge`] for a text over its size.
    pub fn fits(&self) -> Result<(), WeaveError> {
        within("the build", self.build.len(), HEALTH_TEXT_BYTES)?;
        within(
            "the weavecode version",
            self.weavecode.len(),
            HEALTH_TEXT_BYTES,
        )?;
        within("the weave's name", self.name.len(), HEALTH_TEXT_BYTES)?;
        within("the weave's SHA-256", self.sha256.len(), SHA256_BYTES)
    }
}

/// One post: the record, its idempotency key, and optionally the state it
/// is sent to (`WEAVE-calls`, `WEAVE-key`).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Post {
    /// The record's fields.
    pub record: Fields,
    /// The idempotency key: the same key sent again answers the same record
    /// id and makes no second record.
    pub key: String,
    /// The state the record is sent to; none sends it to the weave's start.
    pub state: Option<String>,
}

impl Post {
    /// A post of `record` to the weave's start, under `key`.
    #[must_use]
    pub fn to_start(record: Fields, key: &str) -> Post {
        Post {
            record,
            key: key.to_owned(),
            state: None,
        }
    }

    /// A post of `record` to `state`, under `key`.
    #[must_use]
    pub fn to_state(record: Fields, key: &str, state: &str) -> Post {
        Post {
            record,
            key: key.to_owned(),
            state: Some(state.to_owned()),
        }
    }

    /// Whether the post may be sent: its key, its state's name, and its
    /// record are within their sizes, and the key is one a running weave
    /// reads.
    ///
    /// # Errors
    ///
    /// [`Reason::TooLarge`] for a part over its size; [`Reason::Refused`] for
    /// a key that holds a character outside printable ASCII, which a running
    /// weave refuses.
    pub fn fits(&self) -> Result<(), WeaveError> {
        within("the idempotency key", self.key.len(), KEY_BYTES)?;
        if !self.key.bytes().all(|byte| (b' '..=b'~').contains(&byte)) {
            return Err(WeaveError::new(
                Reason::Refused,
                "the idempotency key holds a character outside printable ASCII",
            ));
        }
        if let Some(state) = &self.state {
            state_fits(state)?;
        }
        fields_fit(&self.record)
    }
}

/// One record as a running weave holds it now.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Record {
    /// The id the running weave holds the record under.
    pub id: String,
    /// The state the record is in.
    pub state: String,
    /// The time the record entered that state.
    pub since: SystemTime,
    /// The record's fields.
    pub fields: Fields,
}

impl Record {
    /// Whether the record's id, its state's name, and its fields are within
    /// their sizes.
    ///
    /// # Errors
    ///
    /// [`Reason::TooLarge`] for a part over its size.
    pub fn fits(&self) -> Result<(), WeaveError> {
        id_fits(&self.id)?;
        state_fits(&self.state)?;
        fields_fit(&self.fields)
    }
}

/// Whether a record id is within its size.
///
/// # Errors
///
/// [`Reason::TooLarge`] for an id over [`ID_BYTES`].
pub fn id_fits(id: &str) -> Result<(), WeaveError> {
    within("the record id", id.len(), ID_BYTES)
}

/// Whether a state's name is within its size.
///
/// # Errors
///
/// [`Reason::TooLarge`] for a name over [`STATE_BYTES`].
pub fn state_fits(state: &str) -> Result<(), WeaveError> {
    within("the state's name", state.len(), STATE_BYTES)
}

/// Whether a record's fields, or a patch, are within their size as JSON.
///
/// # Errors
///
/// [`Reason::TooLarge`] for fields over [`BODY_BYTES`].
pub fn fields_fit(fields: &Fields) -> Result<(), WeaveError> {
    within("the record or the patch", json_bytes(fields), BODY_BYTES)
}

/// Whether the weave as written is within its size.
///
/// # Errors
///
/// [`Reason::TooLarge`] for a weave over [`BODY_BYTES`].
pub fn written_fits(written: &[u8]) -> Result<(), WeaveError> {
    within("the weave as written", written.len(), BODY_BYTES)
}

/// Whether the whole answer to a call, `bytes` long, is within its size.
///
/// # Errors
///
/// [`Reason::TooLarge`] for an answer over [`ANSWER_BYTES`].
pub fn answer_fits(bytes: usize) -> Result<(), WeaveError> {
    within("the answer", bytes, ANSWER_BYTES)
}

/// Whether the records of one state are few enough, each within its sizes,
/// and together within the size of one answer.
///
/// # Errors
///
/// [`Reason::TooLarge`] for more than [`RECORDS_MOST`] records, for a record
/// over its sizes, or for records that together are over [`ANSWER_BYTES`].
pub fn records_fit(records: &[Record]) -> Result<(), WeaveError> {
    within("the records of one state", records.len(), RECORDS_MOST)?;
    records.iter().try_for_each(Record::fits)?;
    let together = records
        .iter()
        .map(|record| json_bytes(&record.fields))
        .fold(0_usize, usize::saturating_add);
    answer_fits(together)
}

/// How many bytes `fields` are as JSON. A map of strings to JSON values is
/// always written; one that were not would count as over every size.
fn json_bytes(fields: &Fields) -> usize {
    serde_json::to_vec(fields).map_or(usize::MAX, |json| json.len())
}

/// `what`, `size` long, is at most `most`.
fn within(what: &str, size: usize, most: usize) -> Result<(), WeaveError> {
    if size <= most {
        return Ok(());
    }
    Err(WeaveError::new(
        Reason::TooLarge,
        &format!("{what} is {size}, over its largest size of {most}"),
    ))
}

/// Why a call failed (`WEAVE-error`). The set is closed: a call fails with
/// exactly one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
    /// The token variable is not set, or is empty.
    NoToken,
    /// No connection to the address within the longest wait.
    Unreachable,
    /// A connection, and no answer within the longest wait.
    TimedOut,
    /// The running weave refused the token.
    Unauthorized,
    /// The running weave holds no record under that id.
    NotHeld,
    /// The weave has no state of that name.
    NoSuchState,
    /// A patch arrived while the command of the record's state was running.
    Busy,
    /// The running weave refused the request for any other reason.
    Refused,
    /// A message is over its largest size.
    TooLarge,
    /// The answer is not what the call answers.
    Unreadable,
}

impl Reason {
    /// Every reason, in the order the specification lists them.
    pub const ALL: [Reason; 10] = [
        Reason::NoToken,
        Reason::Unreachable,
        Reason::TimedOut,
        Reason::Unauthorized,
        Reason::NotHeld,
        Reason::NoSuchState,
        Reason::Busy,
        Reason::Refused,
        Reason::TooLarge,
        Reason::Unreadable,
    ];

    /// The word the specification names the reason by.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Reason::NoToken => "NoToken",
            Reason::Unreachable => "Unreachable",
            Reason::TimedOut => "TimedOut",
            Reason::Unauthorized => "Unauthorized",
            Reason::NotHeld => "NotHeld",
            Reason::NoSuchState => "NoSuchState",
            Reason::Busy => "Busy",
            Reason::Refused => "Refused",
            Reason::TooLarge => "TooLarge",
            Reason::Unreadable => "Unreadable",
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.word())
    }
}

/// The one error of every call: exactly one reason, and a text of at most
/// [`ERROR_BYTES`] with no control character (`WEAVE-error`). Whoever makes
/// one hands it no token and no request header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeaveError {
    reason: Reason,
    text: String,
}

impl WeaveError {
    /// An error with `reason` and `text`. A control character in `text`
    /// becomes a space, and a text over [`ERROR_BYTES`] is cut at the last
    /// whole character within them.
    #[must_use]
    pub fn new(reason: Reason, text: &str) -> WeaveError {
        let mut kept = String::with_capacity(text.len().min(ERROR_BYTES));
        for c in text.chars() {
            let c = if c.is_control() { ' ' } else { c };
            if kept.len().saturating_add(c.len_utf8()) > ERROR_BYTES {
                break;
            }
            kept.push(c);
        }
        WeaveError { reason, text: kept }
    }

    /// The reason.
    #[must_use]
    pub fn reason(&self) -> Reason {
        self.reason
    }

    /// The text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for WeaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.reason, self.text)
    }
}

impl std::error::Error for WeaveError {}

/// The port to a running weave: exactly the six calls a running weave
/// serves (`WEAVE-port`, `WEAVE-calls`). Every call waits at most
/// [`LONGEST_WAIT`] and fails with the one error.
pub trait Weave: Send + Sync {
    /// That the weave runs, with the build, the weavecode version, the
    /// weave's name, and its SHA-256. It sends no token.
    ///
    /// # Errors
    ///
    /// The one error, with its reason.
    fn health(&self, at: &Running) -> Result<Health, WeaveError>;

    /// The weave as written: the bytes the running weave was handed.
    ///
    /// # Errors
    ///
    /// The one error, with its reason.
    fn weave(&self, at: &Running) -> Result<Vec<u8>, WeaveError>;

    /// Posts one record, to the start or to the state the post names, and
    /// answers the record id. The same key posted again answers the same id
    /// and makes no second record (`WEAVE-key`).
    ///
    /// # Errors
    ///
    /// The one error, with its reason.
    fn post(&self, at: &Running, post: &Post) -> Result<String, WeaveError>;

    /// The record held under `id`: its id, its state, the time it entered
    /// that state, and its fields.
    ///
    /// # Errors
    ///
    /// The one error, with its reason.
    fn record(&self, at: &Running, id: &str) -> Result<Record, WeaveError>;

    /// Lays `patch`, a JSON object, over the record held under `id`, and
    /// answers the record as it stands after the patch.
    ///
    /// # Errors
    ///
    /// The one error, with its reason.
    fn patch(&self, at: &Running, id: &str, patch: &Fields) -> Result<Record, WeaveError>;

    /// Each record held in `state`, in the order each was first held.
    ///
    /// # Errors
    ///
    /// The one error, with its reason.
    fn records(&self, at: &Running, state: &str) -> Result<Vec<Record>, WeaveError>;
}
