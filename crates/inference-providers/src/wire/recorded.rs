// SPDX-License-Identifier: LicenseRef-Proprietary
//! A transport that answers from a recording, and logs what it was asked to
//! send (`INF-nowire`).

use crate::wire::{Reply, Request, Wire};
use futures::future::BoxFuture;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A transport that answers every request with one reply, and keeps each
/// request it got.
#[derive(Debug)]
pub struct Recorded {
    reply: Reply,
    sent: Mutex<Vec<Request>>,
}

impl Recorded {
    /// A transport that answers `status` and `body` to everything.
    #[must_use]
    pub fn answering(status: u16, body: &str) -> Recorded {
        Recorded::with_headers(status, Vec::new(), body)
    }

    /// A transport that answers `status`, `headers`, and `body` to everything.
    #[must_use]
    pub fn with_headers(status: u16, headers: Vec<(String, String)>, body: &str) -> Recorded {
        Recorded {
            reply: Reply {
                status,
                headers,
                body: body.to_owned(),
            },
            sent: Mutex::new(Vec::new()),
        }
    }

    /// Every request sent so far, in order.
    #[must_use]
    pub fn sent(&self) -> Vec<Request> {
        hold(&self.sent).clone()
    }
}

impl Wire for Recorded {
    fn post(&self, request: Request) -> BoxFuture<'_, Result<Reply, String>> {
        hold(&self.sent).push(request);
        let reply = self.reply.clone();
        Box::pin(async move { Ok(reply) })
    }
}

/// The lock, with a panic inside another holder taken as no fault.
fn hold<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}
