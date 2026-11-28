// SPDX-License-Identifier: LicenseRef-Proprietary
//! The strands: one queue for each key, worked by
//! one task, so work on one key runs in the order it came and work on
//! different keys runs side by side. thread-flow uses one strand for each
//! card and one for each Banty peer. A panic inside one item fails that item
//! alone, and the strand takes the next.
//!
//! The core's state still sits in one struct, so a strand cannot yet own its
//! key's slice of it. This is the pool's ordering piece, ready for the split
//! of that state; [`Writer`](crate::writer::Writer) is its writing piece.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use tokio::runtime::Handle;
use tokio::sync::mpsc;

/// One unit of work on a strand. It runs on tokio's blocking pool, so a step
/// that waits on the disk, git, or a pipe holds no worker.
type Work = Box<dyn FnOnce() + Send + 'static>;

/// What a piece of work belongs to: work on one key is ordered, and work on
/// different keys runs side by side.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// One card's events: its start, its settle, its alarm, its script's end.
    Card(u64),
    /// One Banty peer's events, so what thread-flow sends and receives for a
    /// peer stays in order.
    Peer(String),
    /// Work that belongs to no single key, such as a list view, a new card,
    /// or the model host coming and going.
    Global,
}

/// The strands, each a queue and a task of its own.
#[derive(Debug)]
pub struct Strands {
    runtime: Handle,
    queues: Mutex<HashMap<Key, mpsc::UnboundedSender<Work>>>,
}

impl Strands {
    /// Strands that run their work on `runtime`.
    #[must_use]
    pub fn new(runtime: Handle) -> Strands {
        Strands {
            runtime,
            queues: Mutex::new(HashMap::new()),
        }
    }

    /// Queues `work` on `key`'s strand. Work on one key runs after the work
    /// already queued on it; a key's first work starts its task.
    pub fn submit<W>(&self, key: Key, work: W)
    where
        W: FnOnce() + Send + 'static,
    {
        let runtime = self.runtime.clone();
        let work: Work = Box::new(work);
        let mut queues = self.queues.lock().unwrap_or_else(PoisonError::into_inner);
        let sender = queues
            .entry(key.clone())
            .or_insert_with(|| start_task(&runtime));
        if let Err(failed) = sender.send(work) {
            // The key's task is gone, which it should not be: start a fresh
            // one and hand the work over rather than lose it.
            queues.remove(&key);
            let sender = queues
                .entry(key.clone())
                .or_insert_with(|| start_task(&runtime));
            drop(sender.send(failed.0));
        }
    }

    /// How many keys hold a strand now, each with a task waiting or at work.
    #[must_use]
    pub fn strands(&self) -> usize {
        self.queues
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

/// Starts one key's task and gives back where its work goes. The task ends
/// when every sender to it is dropped.
fn start_task(runtime: &Handle) -> mpsc::UnboundedSender<Work> {
    let (sender, mut inbox) = mpsc::unbounded_channel::<Work>();
    runtime.spawn(async move {
        while let Some(work) = inbox.recv().await {
            // Awaiting the blocking task keeps this key's order, and a panic
            // in the item reaches us as a failed join and nothing more.
            drop(tokio::task::spawn_blocking(work).await);
        }
    });
    sender
}
