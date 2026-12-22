// SPDX-License-Identifier: LicenseRef-Proprietary
//! A transport that answers from a recording, and logs what it was asked to
//! send (`INF-nowire`).

use crate::wire::{Lines, Reply, Request, Wire};
use futures::future::BoxFuture;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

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

/// What a [`Recording`] tells of each request and its answer, whole, and how
/// long the answer took (`INF-record`).
pub type Keep = Arc<dyn Fn(&Request, &Result<Reply, String>, Duration) + Send + Sync>;

/// A transport that passes every request to `inner` and tells `keep` of each
/// request and its answer, whole, so a caller can record the model boundary
/// without a proxy in front of the model (`INF-record`). It is the recording
/// side of [`Recorded`], which answers from a recording.
#[derive(Clone)]
pub struct Recording {
    inner: Arc<dyn Wire>,
    keep: Keep,
}

impl Recording {
    /// A transport over `inner` that tells `keep` of each request and its
    /// answer.
    #[must_use]
    pub fn new(inner: Arc<dyn Wire>, keep: Keep) -> Recording {
        Recording { inner, keep }
    }
}

impl Wire for Recording {
    fn post(&self, request: Request) -> BoxFuture<'_, Result<Reply, String>> {
        Box::pin(async move {
            let started = Instant::now();
            let reply = self.inner.post(request.clone()).await;
            (self.keep)(&request, &reply, started.elapsed());
            reply
        })
    }

    fn post_lines<'a>(
        &'a self,
        request: Request,
        line: Lines<'a>,
    ) -> BoxFuture<'a, Result<Reply, String>> {
        Box::pin(async move {
            let started = Instant::now();
            let reply = self.inner.post_lines(request.clone(), line).await;
            (self.keep)(&request, &reply, started.elapsed());
            reply
        })
    }
}
