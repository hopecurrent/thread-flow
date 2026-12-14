// SPDX-License-Identifier: LicenseRef-Proprietary
//! The service's side of a running weave (`specs/11-weaves.md`, section 2.1):
//! which running weave a body names, what Settings asks of the port when a
//! weave is added or tested, and the port that stands in until the
//! composition root wires the HTTP adapter (item T10 of
//! `design/notes/2026-12-14-weaves.md`).

use crate::resources::{WeaveBody, WeaveTest};
use std::time::SystemTime;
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
