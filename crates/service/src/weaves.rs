// SPDX-License-Identifier: LicenseRef-Proprietary
//! The service's side of a running weave (`specs/11-weaves.md`, sections 2.1
//! and 2.4): which running weave a body names, what Settings asks of the
//! port when a weave is added or tested, the send of a card's words as one
//! record, and the port that stands in until the composition root wires the
//! HTTP adapter (item T10 of `design/notes/2026-12-14-weaves.md`).

use crate::resources::{WeaveBody, WeaveTest};
use std::time::SystemTime;
use thread_flow_domain::entry::{Change, Entry};
use thread_flow_domain::graph::TaskId;
use thread_flow_ports::weave::{Fields, Health, Post, Reason, Record, Running};
use thread_flow_ports::{Weave, WeaveError};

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
/// id, and nothing else (`WEAVE-send`, `WEAVE-record-outside`).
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
    Ok(Sent {
        weave: weave.id.clone(),
        record,
    })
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
