// SPDX-License-Identifier: LicenseRef-Proprietary
//! The service's side of a running weave (`specs/11-weaves.md`, sections 2.1
//! and 2.4): which running weave a body names, what Settings asks of the
//! port when a weave is added or tested, the send of a card's words as one
//! record, the wait that names that record, what one read of a waiting
//! card's record showed and the time to the next read (section 2.5), the
//! reading of a record at rest that is kept for a restart
//! (`WEAVE-record-kept`), and the port that stands in until the composition
//! root wires the HTTP adapter.

use crate::resources::{WeaveBody, WeaveTest};
use crate::weave_reading::{Reading, Rest};
use std::time::Duration;
use std::time::SystemTime;
use thread_flow_domain::assignment::{AssignmentLedger, WaitOn};
use thread_flow_domain::entry::{Change, Entry};
use thread_flow_domain::graph::TaskId;
use thread_flow_ports::weave::{Fields, Health, Post, Reason, Record, Running};
use thread_flow_ports::{Store, Weave, WeaveError};
use thread_flow_protocol::{LIMITS, NAME_BYTES, WEAVE_FIELDS, WeaveFieldView, cut};

/// The running weave a body names: its address and its token variable.
#[must_use]
pub fn running(weave: &WeaveBody) -> Running {
    Running::at(&weave.address, weave.token_env.as_deref())
}

/// Asks the running weave for the weave as written and reads it, as adding
/// one must (`WEAVE-add`, `WEAVE-read`). The reading is checked and let go:
/// nothing keeps it yet.
///
/// # Errors
///
/// Words that name the reason the call failed, or the reason the reading
/// refused.
pub fn fetch(port: &dyn Weave, weave: &WeaveBody) -> Result<(), String> {
    let written = port
        .weave(&running(weave))
        .map_err(|err| format!("the weave {} did not give its weave: {err}", weave.id))?;
    crate::weave_reading::read(&written)
        .map(drop)
        .map_err(|err| format!("the weave {} cannot be read: {err}", weave.id))
}

/// Reads the file of a weave Thread Flow runs, as adding one must: the
/// weave is not running yet, so its file stands in for what a running weave
/// would answer (`WEAVE-add`, `WEAVE-read`). A weave somebody else started
/// has no file to read, and passes.
///
/// # Errors
///
/// Words that name the file the device did not give, or the reason the
/// reading refused.
pub fn read_file(files: &dyn thread_flow_ports::Files, weave: &WeaveBody) -> Result<(), String> {
    let Some(runs) = &weave.runs else {
        return Ok(());
    };
    let written = files
        .read(std::path::Path::new(&runs.file))
        .map_err(|err| format!("the weave's file {} was not read: {err}", runs.file))?;
    crate::weave_reading::read(&written)
        .map(drop)
        .map_err(|err| format!("the weave {} cannot be read: {err}", weave.id))
}

/// Tests one weave: the port's health call and no other, to the weave's
/// address with no token variable named, so no token can be sent
/// (`WEAVE-test`). An answer means the weave is running; a call that fails is
/// a result too, with the reason as its text.
#[must_use]
pub fn test(port: &dyn Weave, weave: &WeaveBody, now: SystemTime) -> WeaveTest {
    let at = humantime::format_rfc3339_seconds(now).to_string();
    match port.health(&Running::at(&weave.address, None)) {
        Ok(health) => WeaveTest {
            ok: true,
            text: format!(
                "{} is running: build {}, weavecode {}",
                health.name, health.build, health.weavecode
            ),
            at,
        },
        Err(err) => WeaveTest {
            ok: false,
            text: err.to_string(),
            at,
        },
    }
}

/// The name of the one field a sent record holds: the card's statement, the
/// work in the person's words (`WEAVE-send-words`).
pub const STATEMENT: &str = "statement";

/// What the service keeps of a record it sent: the weave's id and the record
/// id (`WEAVE-send`). The one other thing persistence holds of a record is
/// the reading of it at rest, [`Kept`] (`WEAVE-record-outside`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    /// The weave's id.
    pub weave: String,
    /// The id the running weave holds the record under.
    pub record: String,
}

/// Which of a card's sends the next one is: the number of waits the card has
/// entered so far. A send that fails enters no wait, so the send tried again
/// has the same number; a send that went enters one, so the card's next send
/// has another (`WEAVE-send-key`).
#[must_use]
pub fn nth_send(entries: &[Entry], card: TaskId) -> usize {
    entries
        .iter()
        .filter(|entry| matches!(&entry.change, Change::Wait { card: waits, .. } if *waits == card))
        .count()
}

/// The idempotency key of a card's `nth` send: a function of the card and of
/// which of its sends it is, and of nothing else (`WEAVE-send-key`).
#[must_use]
pub fn send_key(card: TaskId, nth: usize) -> String {
    format!("card-{}-send-{nth}", card.number())
}

/// The fields of the record a card is sent as: the card's statement under
/// [`STATEMENT`], and no other field (`WEAVE-send-words`).
#[must_use]
pub fn words(statement: &str) -> Fields {
    let mut fields = Fields::new();
    fields.insert(STATEMENT.to_owned(), statement.into());
    fields
}

/// Sends a card's words to a weave: exactly one post, to the weave's start,
/// under the key of the card's `nth` send, and no other call. The answer is
/// the two ids the service keeps (`WEAVE-send`).
///
/// # Errors
///
/// The port's one error when the post fails; nothing is kept then
/// (`WEAVE-send-failed`).
pub fn send(
    port: &dyn Weave,
    weave: &WeaveBody,
    card: TaskId,
    nth: usize,
    statement: &str,
) -> Result<Sent, WeaveError> {
    let post = Post::to_start(words(statement), &send_key(card, nth));
    let record = port.post(&running(weave), &post)?;
    kept(&weave.id, record)
}

/// What the service keeps of the record a post answered: the weave's id and
/// the record id, when a wait's name can hold the id (`WEAVE-wait`).
///
/// # Errors
///
/// [`Reason::Unreadable`] for a record id that is empty, is over its size, or
/// holds a control character: no wait could name it, so the send has failed
/// (`WEAVE-send-failed`).
pub fn kept(weave: &str, record: String) -> Result<Sent, WeaveError> {
    let named = !record.is_empty()
        && thread_flow_ports::weave::id_fits(&record).is_ok()
        && !record.chars().any(char::is_control);
    if !named {
        return Err(WeaveError::new(
            Reason::Unreadable,
            "the record id the post answered cannot be kept",
        ));
    }
    Ok(Sent {
        weave: weave.to_owned(),
        record,
    })
}

/// The word a wait's name begins with when it names a weave's record.
const WAIT_WORD: &str = "weave ";

/// How long after a wait on a record is entered the record is first read:
/// the wait's next check (`WEAVE-wait`, `WEAVE-ask-backoff`).
pub const FIRST_CHECK: Duration = Duration::from_secs(2);

/// The name of the wait on a sent record: the weave's id, then the record
/// id. A weave's id holds no space, so the first space after it ends it, and
/// both ids are found from the name alone (`WEAVE-wait`). The longest name
/// is 199 bytes, within a wait's 200.
#[must_use]
pub fn wait_name(sent: &Sent) -> String {
    format!("{WAIT_WORD}{} {}", sent.weave, sent.record)
}

/// The wait a card's assignment enters after a send: `Work`, naming the
/// weave and the record (`WEAVE-wait`).
#[must_use]
pub fn wait_on(sent: &Sent) -> WaitOn {
    WaitOn::Work {
        run: wait_name(sent),
    }
}

/// The weave's id and the record id a wait names, from the wait alone; none
/// for a wait on anything else (`WEAVE-wait`).
#[must_use]
pub fn named(on: &WaitOn) -> Option<Sent> {
    let WaitOn::Work { run } = on else {
        return None;
    };
    let (weave, record) = run.strip_prefix(WAIT_WORD)?.split_once(' ')?;
    (!weave.is_empty() && !record.is_empty()).then(|| Sent {
        weave: weave.to_owned(),
        record: record.to_owned(),
    })
}

/// The record a card waits on now, when its one wait names one.
#[must_use]
pub fn waited(ledger: &AssignmentLedger, card: TaskId) -> Option<Sent> {
    ledger.wait(card).and_then(|wait| named(wait.on()))
}

/// The record a card was last sent as, from its entries alone: the one its
/// newest wait on a record names. It outlasts the wait, so a card whose
/// record came to rest still has the two ids to show.
#[must_use]
pub fn last_sent(entries: &[Entry], card: TaskId) -> Option<Sent> {
    entries.iter().rev().find_map(|entry| match &entry.change {
        Change::Wait {
            card: waits, on, ..
        } if *waits == card => named(on),
        _ => None,
    })
}

/// Who a card waits on while its record has come back for an answer: the
/// owner, the person whose card it is (`WEAVE-rest-returned`).
pub const OWNER: &str = "the owner";

/// The wait a card enters when its record rests as returned: `Person`, on
/// the owner (`WEAVE-rest-returned`).
#[must_use]
pub fn wait_on_owner() -> WaitOn {
    WaitOn::Person {
        who: OWNER.to_owned(),
    }
}

/// The record a card asks the person about now, when it asks: the card
/// waits on the owner, and the wait it was in before that one names the
/// record. Both come from the entries and the ledger alone, so a restart
/// still knows which record the person's answer goes to
/// (`WEAVE-rest-returned`, `ASG-derived`).
#[must_use]
pub fn returned(entries: &[Entry], ledger: &AssignmentLedger, card: TaskId) -> Option<Sent> {
    if ledger.wait(card)?.on() != &wait_on_owner() {
        return None;
    }
    entries
        .iter()
        .rev()
        .filter_map(|entry| match &entry.change {
            Change::Wait {
                card: waits, on, ..
            } if *waits == card => Some(on),
            _ => None,
        })
        .nth(1)
        .and_then(named)
}

/// The words of the fault for a record that rests as failed: the state's
/// name, its `why` when the weave says one, and the record id
/// (`WEAVE-rest-failed`). The weave's words are quoted as text.
#[must_use]
pub fn failed_words(sent: &Sent, rested: &Rested) -> String {
    let why = rested
        .why
        .as_deref()
        .map_or_else(String::new, |why| format!(": {why}"));
    format!(
        "the record {} failed in the weave {}, in the state {}{why}",
        sent.record, sent.weave, rested.state
    )
}

/// The name of the field a person's answer to a returned record is patched
/// in under, as text (`WEAVE-answer`).
pub const ANSWER: &str = "answer";

/// The name of the field that says a person answered: the patch sets it to
/// `true`, so a way out of the weave can test it with a plain condition
/// (`WEAVE-answer`).
pub const ANSWERED: &str = "answered";

/// The patch that carries a person's answer: the answer as text under
/// [`ANSWER`], and `true` under [`ANSWERED`], and no other field. It is the
/// same for every weave, so nothing here knows the weave (`WEAVE-answer`,
/// `WEAVE-no-names`).
#[must_use]
pub fn answer_patch(answer: &str) -> Fields {
    let mut patch = Fields::new();
    patch.insert(ANSWER.to_owned(), answer.into());
    patch.insert(ANSWERED.to_owned(), true.into());
    patch
}

/// Sends a person's answer to a returned record: exactly one patch of that
/// record, and no other call (`WEAVE-answer`). The answer is the record as
/// it stands after the patch, which the next read shows again.
///
/// # Errors
///
/// The port's one error when the patch fails (`WEAVE-answer-failed`).
pub fn answer(
    port: &dyn Weave,
    weave: &WeaveBody,
    record: &str,
    answer: &str,
) -> Result<Record, WeaveError> {
    port.patch(&running(weave), record, &answer_patch(answer))
}

/// A record's fields as text, for a view: each field's name and its value
/// in words, [`WEAVE_FIELDS`] at most, and how many more the record holds.
/// A value that is text is that text, and any other value is its JSON; a
/// name and a value are cut to the view's sizes. They are words to show and
/// nothing else (`WEAVE-shown-as-text`).
#[must_use]
pub fn fields_as_text(fields: &Fields) -> (Vec<WeaveFieldView>, u64) {
    let shown = fields
        .iter()
        .take(WEAVE_FIELDS)
        .map(|(name, value)| WeaveFieldView {
            name: cut(name, NAME_BYTES),
            text: cut(
                &value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_owned),
                LIMITS.text_bytes,
            ),
        })
        .collect();
    let more = fields.len().saturating_sub(WEAVE_FIELDS);
    (shown, u64::try_from(more).unwrap_or(u64::MAX))
}

/// A card that waits on a record in the weave `weave`, or on the person's
/// answer to a record that came back in it, when one does: removing the
/// weave is refused while it waits (`WEAVE-remove`).
#[must_use]
pub fn card_waiting_in(
    entries: &[Entry],
    ledger: &AssignmentLedger,
    weave: &str,
) -> Option<TaskId> {
    ledger
        .assignments()
        .find(|assignment| {
            assignment
                .wait()
                .and_then(|wait| named(wait.on()))
                .or_else(|| returned(entries, ledger, assignment.card()))
                .is_some_and(|sent| sent.weave == weave)
        })
        .map(|assignment| assignment.card())
}

/// One card's wait on a record, as the server's asking loop needs it: the
/// card, the two ids its wait names, the running weave to ask, and when the
/// wait was entered (`WEAVE-ask-again`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    /// The card.
    pub card: u64,
    /// The weave's id and the record id the wait names.
    pub sent: Sent,
    /// The running weave that holds the record.
    pub at: Running,
    /// When the wait was entered.
    pub since: SystemTime,
}

/// A record at rest, as the running weave last answered it: everything a
/// card needs to do what its kind of rest asks (section 2.6).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rested {
    /// The state's name.
    pub state: String,
    /// The state's kind of rest, or none when it says no `rests`.
    pub rest: Option<Rest>,
    /// What the weave says the state is for, or none.
    pub why: Option<String>,
    /// The record's fields.
    pub fields: Fields,
}

/// The reading of a record at rest, as a card shows it: the two ids, the
/// state's name, its kind of rest or none, its `why`, and the fields as
/// text within the view's bounds, with the count of the rest. It is kept in
/// persistence so that a restart shows the same (`WEAVE-record-kept`,
/// ADR 0023). It is a copy for showing: the running weave owns the record,
/// and nothing is ever sent from here.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Kept {
    /// The weave's id.
    pub weave: String,
    /// The id the running weave holds the record under.
    pub record: String,
    /// The name of the state the record rests in.
    pub state: String,
    /// The state's kind of rest, or none when it says no `rests`.
    pub rest: Option<Rest>,
    /// What the weave says the state is for, or none.
    pub why: Option<String>,
    /// The fields as the card shows them (`WEAVE-shown-as-text`).
    pub fields: Vec<WeaveFieldView>,
    /// How many more fields the record holds.
    pub more: u64,
}

impl Kept {
    /// The reading of the record `sent` names, at rest as `rested`.
    #[must_use]
    pub fn of(sent: &Sent, rested: &Rested) -> Kept {
        let (fields, more) = fields_as_text(&rested.fields);
        Kept {
            weave: sent.weave.clone(),
            record: sent.record.clone(),
            state: rested.state.clone(),
            rest: rested.rest,
            why: rested.why.clone(),
            fields,
            more,
        }
    }
}

/// The setting a card's kept reading lives under: one for each card, so a
/// newer rest takes the place of the one before (`WEAVE-record-kept`).
#[must_use]
pub fn kept_name(card: TaskId) -> String {
    format!("weave-reading-{}", card.number())
}

/// Keeps `reading` as the one reading of `card`, in place of any it had
/// (`WEAVE-record-kept`).
///
/// # Errors
///
/// When the store refuses the setting.
pub fn keep(store: &mut dyn Store, card: TaskId, reading: &Kept) -> std::io::Result<()> {
    let text = serde_json::to_vec(reading).map_err(std::io::Error::other)?;
    store.keep_setting(&kept_name(card), &text)
}

/// The reading the store holds for `card`, whatever record it is of. A
/// setting that is empty, cannot be read, or is no reading is none.
fn held(store: &dyn Store, card: TaskId) -> Option<Kept> {
    let bytes = store.setting(&kept_name(card)).ok()??;
    serde_json::from_slice(&bytes).ok()
}

/// The kept reading of the record `sent` names, when the store holds one
/// for `card`. A reading of any other record is none: a card shows the
/// reading of its current record only (`WEAVE-record-kept`).
#[must_use]
pub fn reading(store: &dyn Store, card: TaskId, sent: &Sent) -> Option<Kept> {
    held(store, card).filter(|kept| kept.weave == sent.weave && kept.record == sent.record)
}

/// Lets go of the reading kept for `card`: the setting is left empty, with
/// no word of the reading in it. A card with no reading is written nothing
/// (`WEAVE-record-kept`).
///
/// # Errors
///
/// When the store refuses the setting.
pub fn forget(store: &mut dyn Store, card: TaskId) -> std::io::Result<()> {
    if held(store, card).is_none() {
        return Ok(());
    }
    store.keep_setting(&kept_name(card), b"")
}

/// Lets go of every kept reading of a record in the weave `weave`, as
/// removing the weave must (`WEAVE-record-kept`). The cards are the ones
/// the entries say waited on a record in it; a card whose kept reading is
/// of a record in another weave keeps it.
///
/// # Errors
///
/// When the store refuses a setting.
pub fn forget_weave(store: &mut dyn Store, entries: &[Entry], weave: &str) -> std::io::Result<()> {
    let cards: std::collections::BTreeSet<u64> = entries
        .iter()
        .filter_map(|entry| match &entry.change {
            Change::Wait { card, .. } => Some(card.number()),
            _ => None,
        })
        .collect();
    cards
        .into_iter()
        .map(TaskId::numbered)
        .filter(|card| held(store, *card).is_some_and(|kept| kept.weave == weave))
        .collect::<Vec<_>>()
        .into_iter()
        .try_for_each(|card| forget(store, card))
}

/// Every wait on a record, with the running weave the registry names for
/// it. A wait whose weave the registry does not hold is left out: there is
/// no address to ask (`WEAVE-ask-again`).
#[must_use]
pub fn waiting(ledger: &AssignmentLedger, registry: &crate::resources::Registry) -> Vec<Waiting> {
    ledger
        .assignments()
        .filter_map(|assignment| {
            let wait = assignment.wait()?;
            let sent = named(wait.on())?;
            let at = running(registry.weave(&sent.weave)?);
            Some(Waiting {
                card: assignment.card().number(),
                sent,
                at,
                since: wait.since(),
            })
        })
        .collect()
}

/// What one read of a waiting card's record showed (`WEAVE-ask-moving`,
/// `WEAVE-ask-trouble`, `WEAVE-ask-gone`). A state's name, a `why`, and the
/// fields are the running weave's words: text to show, never to follow
/// (`WEAVE-shown-as-text`).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Seen {
    /// The record is in a state that is not a resting state.
    Moving {
        /// The state's name.
        state: String,
        /// What the weave says the state is for, or none.
        why: Option<String>,
    },
    /// The record is in a resting state.
    Resting(Rested),
    /// The read failed, and the card keeps waiting.
    Trouble {
        /// The reason of `WEAVE-error`, by its word.
        reason: String,
        /// The error's text.
        text: String,
    },
    /// The running weave no longer holds the record.
    Gone,
}

impl Seen {
    /// The fixed word of the case, for a trace.
    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            Seen::Moving { .. } => "moving",
            Seen::Resting(_) => "resting",
            Seen::Trouble { .. } => "trouble",
            Seen::Gone => "gone",
        }
    }
}

/// One read of one waiting card's record, as the server tells the core.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RecordRead {
    /// The card that waits.
    pub card: u64,
    /// The weave's id the read went to.
    pub weave: String,
    /// The record id that was read.
    pub record: String,
    /// What the read showed.
    pub seen: Seen,
}

/// What a record that was read shows, by the reading of its weave and the
/// record's state alone (`WEAVE-no-names`): at rest in a resting state, and
/// moving in any other. A state the reading does not hold is trouble: the
/// weave changed under the card.
#[must_use]
pub fn seen(reading: &Reading, record: &Record) -> Seen {
    let Some(state) = reading.state(&record.state) else {
        return Seen::Trouble {
            reason: Reason::Unreadable.word().to_owned(),
            text: String::from("the weave as written has no state the record is in"),
        };
    };
    let why = state.why().map(str::to_owned);
    if state.is_resting() {
        Seen::Resting(Rested {
            state: record.state.clone(),
            rest: state.rest(),
            why,
            fields: record.fields.clone(),
        })
    } else {
        Seen::Moving {
            state: record.state.clone(),
            why,
        }
    }
}

/// What a read that failed shows: the record is gone when the running weave
/// no longer holds it (`WEAVE-ask-gone`), and any other reason is trouble
/// that keeps the card waiting (`WEAVE-ask-trouble`).
#[must_use]
pub fn failed_read(err: &WeaveError) -> Seen {
    if err.reason() == Reason::NotHeld {
        return Seen::Gone;
    }
    trouble(err.reason(), err.text())
}

/// Trouble with `reason`, in `text`.
#[must_use]
pub fn trouble(reason: Reason, text: &str) -> Seen {
    Seen::Trouble {
        reason: reason.word().to_owned(),
        text: text.to_owned(),
    }
}

/// The longest time between two reads of one record (`WEAVE-ask-backoff`).
pub const LONGEST_CHECK: Duration = Duration::from_secs(60);

/// The time to the next read of one waiting card's record
/// (`WEAVE-ask-backoff`): two seconds at first, doubled after each read that
/// shows no change, sixty seconds at most, and two seconds again after a
/// change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backoff {
    wait: Duration,
}

impl Default for Backoff {
    fn default() -> Backoff {
        Backoff { wait: FIRST_CHECK }
    }
}

impl Backoff {
    /// The time from now to the next read.
    #[must_use]
    pub fn wait(self) -> Duration {
        self.wait
    }

    /// A read showed no change, or failed: the time doubles, up to the cap.
    pub fn unchanged(&mut self) {
        self.wait = self.wait.saturating_mul(2).min(LONGEST_CHECK);
    }

    /// The record's state or fields changed, or a patch was sent: the time
    /// starts again at two seconds.
    pub fn changed(&mut self) {
        self.wait = FIRST_CHECK;
    }
}

/// The weave port before the composition root wires the adapter: every call
/// fails as [`Reason::Unreachable`], with the one error. Item T10 puts the
/// HTTP adapter in its place.
#[derive(Clone, Copy, Debug, Default)]
pub struct NotWired;

impl NotWired {
    fn refusal() -> WeaveError {
        WeaveError::new(Reason::Unreachable, "the weave port is not wired yet")
    }
}

impl Weave for NotWired {
    fn health(&self, _at: &Running) -> Result<Health, WeaveError> {
        Err(NotWired::refusal())
    }

    fn weave(&self, _at: &Running) -> Result<Vec<u8>, WeaveError> {
        Err(NotWired::refusal())
    }

    fn post(&self, _at: &Running, _post: &Post) -> Result<String, WeaveError> {
        Err(NotWired::refusal())
    }

    fn record(&self, _at: &Running, _id: &str) -> Result<Record, WeaveError> {
        Err(NotWired::refusal())
    }

    fn patch(&self, _at: &Running, _id: &str, _patch: &Fields) -> Result<Record, WeaveError> {
        Err(NotWired::refusal())
    }

    fn records(&self, _at: &Running, _state: &str) -> Result<Vec<Record>, WeaveError> {
        Err(NotWired::refusal())
    }
}
