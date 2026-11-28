// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the core's dispatcher and its timers share. Every event becomes a task
//! on the strand of its card. The core keeps no timer: it asks for alarms
//! (`Alarm`); [`Timers`] arms each on tokio's timer, and its firing comes back
//! as an event, like any other.

use std::collections::HashMap;
use std::sync::Arc;
use thread_flow_service::core::{Alarm, Event};
use tokio::task::AbortHandle;

/// What reaches the core's dispatcher.
#[derive(Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "one message at a time, and the event is already the unit of work"
)]
pub enum Message {
    /// One event, with the screen that sent it when it is an intent.
    Event(Event, Option<String>),
    /// The program is stopping.
    Stop,
}

/// The alarms the core asked for, each a task on tokio's timer that sleeps
/// until its time and then calls `fire` with its card. One per card at
/// most: arming a card again aborts the one before.
pub struct Timers {
    runtime: tokio::runtime::Handle,
    fire: Arc<dyn Fn(u64) + Send + Sync>,
    armed: HashMap<u64, AbortHandle>,
}

impl Timers {
    /// Timers on `runtime` that call `fire` when one goes off.
    #[must_use]
    pub fn new(runtime: tokio::runtime::Handle, fire: Arc<dyn Fn(u64) + Send + Sync>) -> Timers {
        Timers {
            runtime,
            fire,
            armed: HashMap::new(),
        }
    }

    /// Arms or takes back one alarm.
    pub fn apply(&mut self, alarm: Alarm) {
        match alarm {
            Alarm::Arm { card, after } => {
                let fire = Arc::clone(&self.fire);
                let task = self.runtime.spawn(async move {
                    tokio::time::sleep(after).await;
                    fire(card);
                });
                if let Some(before) = self.armed.insert(card, task.abort_handle()) {
                    before.abort();
                }
            }
            Alarm::Disarm { card } => {
                if let Some(before) = self.armed.remove(&card) {
                    before.abort();
                }
            }
        }
    }

    /// How many cards hold an alarm, gone off or not.
    #[must_use]
    pub fn armed(&self) -> usize {
        self.armed.len()
    }
}
