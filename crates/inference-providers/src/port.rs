// SPDX-License-Identifier: LicenseRef-Proprietary
//! The port, and the stop that ends a call before its answer.

use crate::call::{Call, Turn};
use crate::failed::Failed;
use futures::future::BoxFuture;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a caller needs of a host: one call, and one answer. Every adapter
/// keeps this trait's contract, and the fake beside it holds the same lines.
pub trait Providers: Send + Sync {
    /// Makes `call`, and answers with its turn. A call that cannot be made
    /// answers with [`Failed`], never with a panic; a stop thrown before the
    /// call answers [`Failed::Retryable`] with words.
    fn call(&self, call: Call, stop: Stop) -> BoxFuture<'_, Result<Turn, Failed>>;
}

/// A call's cancellation, thrown by the caller when nobody waits for the
/// answer any more.
#[derive(Clone, Debug, Default)]
pub struct Stop {
    thrown: Arc<AtomicBool>,
}

impl Stop {
    /// A stop not thrown yet.
    #[must_use]
    pub fn new() -> Stop {
        Stop::default()
    }

    /// Throws the stop.
    pub fn stop(&self) {
        self.thrown.store(true, Ordering::SeqCst);
    }

    /// Whether the stop is thrown.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.thrown.load(Ordering::SeqCst)
    }
}
