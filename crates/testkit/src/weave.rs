// SPDX-License-Identifier: LicenseRef-Proprietary
//! The weave port's fake: one running weave in memory (`specs/11-weaves.md`,
//! `WEAVE-fake`; `design/seams/weaves.md`).
//!
//! It holds records in memory, follows a weave given to it as data, logs
//! every call it gets, and has one trouble for each reason of `WEAVE-error`.
//! It opens no socket: the address of a call is logged and never used.
//!
//! Following a weave here means knowing its start and its states from the
//! weave as written: a post is placed at the start or in the state it names,
//! and a state the weave does not have is refused. The fake runs no command
//! and tries no way out; a test moves a record with [`FakeWeave::move_to`].

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use thread_flow_ports::weave::{
    Fields, Health, Post, Reason, Record, Running, SHA256_BYTES, Weave, WeaveError, fields_fit,
    id_fits, records_fit, state_fits, written_fits,
};

/// One call the fake got, with what it was handed.
#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    /// The health call.
    Health,
    /// The call for the weave as written.
    Weave,
    /// A post, whole.
    Post(Post),
    /// A get of the record under this id.
    Record(String),
    /// A patch of the record under `id`.
    Patch {
        /// The record id.
        id: String,
        /// The patch.
        patch: Fields,
    },
    /// The records of this state.
    Records(String),
}

/// One line of the fake's log: the call, and the running weave it named.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    /// Which running weave the caller named.
    pub at: Running,
    /// The call.
    pub call: Call,
}

/// What the fake holds.
#[derive(Debug)]
struct Inner {
    written: Vec<u8>,
    start: Option<String>,
    states: Vec<String>,
    health: Health,
    held: Vec<Record>,
    busy: Vec<String>,
    keys: BTreeMap<String, String>,
    handed_out: u64,
    now: SystemTime,
    log: Vec<Asked>,
    trouble: Option<Reason>,
}

/// One running weave over memory. A clone shares its state, so a test keeps
/// a handle beside the one it hands to the code under test.
#[derive(Clone, Debug)]
pub struct FakeWeave {
    inner: Arc<Mutex<Inner>>,
}

impl FakeWeave {
    /// A fake that follows `written`, the weave as written: its start is the
    /// weave's `start`, and its states are the names under the weave's
    /// `state`. Bytes that are no such weave are still served as they are;
    /// the fake then has no start and no state.
    #[must_use]
    pub fn following(written: &[u8]) -> FakeWeave {
        let read: Value = serde_json::from_slice(written).unwrap_or_default();
        let start = read.get("start").and_then(Value::as_str).map(str::to_owned);
        let states = read
            .get("state")
            .and_then(Value::as_object)
            .map(|states| states.keys().cloned().collect())
            .unwrap_or_default();
        let weavecode = read
            .get("weavecode")
            .map(|version| version.to_string())
            .unwrap_or_default();
        FakeWeave {
            inner: Arc::new(Mutex::new(Inner {
                written: written.to_vec(),
                start,
                states,
                health: Health {
                    build: String::from("fake"),
                    weavecode,
                    name: String::from("fake"),
                    // The fake computes no digest; a test that needs the
                    // real one says it with `says`.
                    sha256: "0".repeat(SHA256_BYTES),
                },
                held: Vec::new(),
                busy: Vec::new(),
                keys: BTreeMap::new(),
                handed_out: 0,
                now: UNIX_EPOCH,
                log: Vec::new(),
                trouble: None,
            })),
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Makes the health call answer `health`.
    pub fn says(&self, health: Health) {
        self.inner().health = health;
    }

    /// Sets the fake's time: the time a record posted or moved from now on
    /// enters its state.
    pub fn set_now(&self, now: SystemTime) {
        self.inner().now = now;
    }

    /// Moves the fake's time on by `by`.
    pub fn pass(&self, by: Duration) {
        let mut inner = self.inner();
        inner.now += by;
    }

    /// Makes every call from now on fail with `reason`, until [`calm`]. A
    /// health call sends no token, so [`Reason::NoToken`] and
    /// [`Reason::Unauthorized`] leave it answering.
    ///
    /// [`calm`]: FakeWeave::calm
    pub fn trouble(&self, reason: Reason) {
        self.inner().trouble = Some(reason);
    }

    /// Ends the trouble: calls answer again.
    pub fn calm(&self) {
        self.inner().trouble = None;
    }

    /// Moves the record under `id` to `state`, as a way out of the weave
    /// would, at the fake's time.
    ///
    /// # Panics
    ///
    /// When no record is held under `id`, or the weave has no such state: a
    /// test that asks for either is wrong.
    pub fn move_to(&self, id: &str, state: &str) {
        let mut inner = self.inner();
        assert!(
            inner.states.iter().any(|one| one == state),
            "the fake's weave has no state {state:?}"
        );
        let now = inner.now;
        let record = inner
            .held
            .iter_mut()
            .find(|record| record.id == id)
            .expect("a record held under the id");
        state.clone_into(&mut record.state);
        record.since = now;
    }

    /// Says whether the command of the state of the record under `id` is
    /// running: a patch of such a record fails as [`Reason::Busy`].
    pub fn set_busy(&self, id: &str, busy: bool) {
        let mut inner = self.inner();
        inner.busy.retain(|one| one != id);
        if busy {
            inner.busy.push(id.to_owned());
        }
    }

    /// Lets go of the record under `id`: it is no longer held, as when it
    /// was deleted from the running weave by someone else.
    pub fn let_go(&self, id: &str) {
        self.inner().held.retain(|record| record.id != id);
    }

    /// Every record held, in the order each was first held.
    #[must_use]
    pub fn held(&self) -> Vec<Record> {
        self.inner().held.clone()
    }

    /// Every call the fake got, in order, each with the running weave it
    /// named. A call that failed is logged too.
    #[must_use]
    pub fn log(&self) -> Vec<Asked> {
        self.inner().log.clone()
    }

    /// Every call the fake got, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        self.inner()
            .log
            .iter()
            .map(|one| one.call.clone())
            .collect()
    }
}

impl Inner {
    /// Logs `call`, and fails when there is trouble.
    fn asked(&mut self, at: &Running, call: Call) -> Result<(), WeaveError> {
        let tokenless = call == Call::Health;
        self.log.push(Asked {
            at: at.clone(),
            call,
        });
        match self.trouble {
            Some(Reason::NoToken | Reason::Unauthorized) if tokenless => Ok(()),
            Some(reason) => Err(WeaveError::new(
                reason,
                &format!("the fake was told to fail as {reason}"),
            )),
            None => Ok(()),
        }
    }

    /// Fails when the weave has no state called `state`.
    fn has_state(&self, state: &str) -> Result<(), WeaveError> {
        if self.states.iter().any(|one| one == state) {
            return Ok(());
        }
        Err(WeaveError::new(
            Reason::NoSuchState,
            &format!("the weave has no state {state:?}"),
        ))
    }

    /// The place of the record held under `id`.
    fn place(&self, id: &str) -> Result<usize, WeaveError> {
        self.held
            .iter()
            .position(|record| record.id == id)
            .ok_or_else(|| {
                WeaveError::new(Reason::NotHeld, &format!("no record is held under {id:?}"))
            })
    }
}

/// Lays `patch` over `fields` as a JSON Merge Patch (RFC 7396): a field
/// given is set, a field given as `null` is removed, and an object is laid
/// over an object field by field.
fn lay(fields: &mut Fields, patch: &Fields) {
    for (name, given) in patch {
        match (fields.get_mut(name), given) {
            (_, Value::Null) => {
                fields.remove(name);
            }
            (Some(Value::Object(under)), Value::Object(over)) => lay(under, over),
            (_, Value::Object(over)) => {
                let mut under = Fields::new();
                lay(&mut under, over);
                fields.insert(name.clone(), Value::Object(under));
            }
            _ => {
                fields.insert(name.clone(), given.clone());
            }
        }
    }
}

impl Weave for FakeWeave {
    fn health(&self, at: &Running) -> Result<Health, WeaveError> {
        let mut inner = self.inner();
        inner.asked(at, Call::Health)?;
        inner.health.fits()?;
        Ok(inner.health.clone())
    }

    fn weave(&self, at: &Running) -> Result<Vec<u8>, WeaveError> {
        let mut inner = self.inner();
        inner.asked(at, Call::Weave)?;
        written_fits(&inner.written)?;
        Ok(inner.written.clone())
    }

    fn post(&self, at: &Running, post: &Post) -> Result<String, WeaveError> {
        let mut inner = self.inner();
        inner.asked(at, Call::Post(post.clone()))?;
        post.fits()?;
        if let Some(id) = inner.keys.get(&post.key) {
            return Ok(id.clone());
        }
        let state = match post.state.clone().or_else(|| inner.start.clone()) {
            Some(state) => state,
            None => {
                return Err(WeaveError::new(Reason::Refused, "the weave names no start"));
            }
        };
        inner.has_state(&state)?;
        inner.handed_out += 1;
        let id = inner.handed_out.to_string();
        let since = inner.now;
        inner.held.push(Record {
            id: id.clone(),
            state,
            since,
            fields: post.record.clone(),
        });
        inner.keys.insert(post.key.clone(), id.clone());
        Ok(id)
    }

    fn record(&self, at: &Running, id: &str) -> Result<Record, WeaveError> {
        let mut inner = self.inner();
        inner.asked(at, Call::Record(id.to_owned()))?;
        id_fits(id)?;
        let place = inner.place(id)?;
        Ok(inner.held[place].clone())
    }

    fn patch(&self, at: &Running, id: &str, patch: &Fields) -> Result<Record, WeaveError> {
        let mut inner = self.inner();
        inner.asked(
            at,
            Call::Patch {
                id: id.to_owned(),
                patch: patch.clone(),
            },
        )?;
        id_fits(id)?;
        fields_fit(patch)?;
        let place = inner.place(id)?;
        if inner.busy.iter().any(|one| one == id) {
            return Err(WeaveError::new(
                Reason::Busy,
                &format!("the command of the state of record {id:?} is running"),
            ));
        }
        let mut patched = inner.held[place].fields.clone();
        lay(&mut patched, patch);
        fields_fit(&patched)?;
        inner.held[place].fields = patched;
        Ok(inner.held[place].clone())
    }

    fn records(&self, at: &Running, state: &str) -> Result<Vec<Record>, WeaveError> {
        let mut inner = self.inner();
        inner.asked(at, Call::Records(state.to_owned()))?;
        state_fits(state)?;
        inner.has_state(state)?;
        let records: Vec<Record> = inner
            .held
            .iter()
            .filter(|record| record.state == state)
            .cloned()
            .collect();
        records_fit(&records)?;
        Ok(records)
    }
}
