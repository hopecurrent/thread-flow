// SPDX-License-Identifier: LicenseRef-Proprietary
//! The fake: it answers from a script, logs every call it gets, and never
//! reaches a network.

use crate::call::{Call, Turn};
use crate::failed::Failed;
use crate::port::{Providers, Stop};
use futures::future::BoxFuture;
use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

/// A host that answers from a script. Its fields are private, and a test
/// reads what it got through [`FakeProviders::calls`].
#[derive(Debug, Default)]
pub struct FakeProviders {
    script: Mutex<VecDeque<Result<Turn, Failed>>>,
    calls: Mutex<Vec<Call>>,
}

impl FakeProviders {
    /// A fake with nothing scripted. A call it cannot answer ends
    /// [`Failed::Fatal`], so a test that forgot to script one says so.
    #[must_use]
    pub fn new() -> FakeProviders {
        FakeProviders::default()
    }

    /// A fake that answers `turn`, then the ones after it, in order.
    #[must_use]
    pub fn answering(turns: Vec<Turn>) -> FakeProviders {
        let fake = FakeProviders::new();
        for turn in turns {
            hold(&fake.script).push_back(Ok(turn));
        }
        fake
    }

    /// Adds an answer to the end of the script.
    pub fn then(&self, outcome: Result<Turn, Failed>) {
        hold(&self.script).push_back(outcome);
    }

    /// Every call the fake got, in the order they came.
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        hold(&self.calls).clone()
    }
}

impl Providers for FakeProviders {
    fn call(&self, call: Call, stop: Stop) -> BoxFuture<'_, Result<Turn, Failed>> {
        hold(&self.calls).push(call);
        let next = hold(&self.script).pop_front().unwrap_or_else(|| {
            Err(Failed::Fatal(String::from(
                "the fake has no answer scripted for this call",
            )))
        });
        Box::pin(async move {
            if stop.is_stopped() {
                return Err(Failed::Retryable(String::from("the call was stopped")));
            }
            next
        })
    }
}

/// The lock, with a panic inside another holder taken as no fault.
fn hold<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}
