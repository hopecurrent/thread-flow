// SPDX-License-Identifier: LicenseRef-Proprietary
//! The loop that asks: while a card waits on a weave's record, the server
//! reads that one record through the weave port and tells the core what the
//! read showed (`specs/11-weaves.md`, section 2.5: `WEAVE-ask-again`,
//! `WEAVE-ask-backoff`, `WEAVE-ask-trouble`, `WEAVE-ask-gone`,
//! `WEAVE-ask-moving`; `design/seams/weaves.md`).
//!
//! Why this loop asks and does not wait to be told: a running weave can
//! tell, but Thread Flow takes no request from outside yet, so it cannot
//! hear. Until it can, it asks, and this departs from
//! `runtime-events-over-polling` with ADR 0021 as the reason. The bounds
//! are stated: at most one read in flight for each waiting card, the first
//! two seconds after the wait is entered, then doubling to sixty seconds,
//! and two seconds again when the record changes.
//!
//! The weave as written is fetched once for each wait and kept in memory,
//! never stored (`WEAVE-record-outside`). Nothing here names a state: what
//! a record shows comes from the reading of its weave and the record's
//! state alone (`WEAVE-no-names`).
//!
//! A read blocks its thread for up to the port's longest wait, so each one
//! runs on the runtime's blocking pool, outside the core's lock.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};
use thread_flow_ports::Clock;
use thread_flow_ports::weave::{Fields, Reason, Weave};
use thread_flow_service::weave_reading::{self, Reading};
use thread_flow_service::weaves::{self, Backoff, FIRST_CHECK, RecordRead, Seen, Sent, Waiting};
use tokio::runtime::Handle;

/// How often the loop looks for a read that is due. The times of the reads
/// come from the clock port; this is only how soon a due read is noticed.
pub const TURN: Duration = Duration::from_millis(500);

/// One read to make: the wait it serves, and the reading of the wait's
/// weave when an earlier read of this wait fetched it.
#[derive(Clone, Debug)]
pub struct Ask {
    /// The wait the read serves.
    pub wait: Waiting,
    reading: Option<Arc<Reading>>,
}

/// What one read answered: what it showed, the reading to keep for the next
/// read, and the record's state and fields when the record was read.
#[derive(Clone, Debug)]
pub struct Answer {
    /// What the read showed.
    pub seen: Seen,
    reading: Option<Arc<Reading>>,
    record: Option<(String, Fields)>,
}

/// What the schedule holds for one waiting card.
#[derive(Debug)]
struct Asked {
    sent: Sent,
    /// When the wait this serves was entered: a wait entered again, as
    /// after a patch, is another wait.
    since: SystemTime,
    next: SystemTime,
    backoff: Backoff,
    in_flight: bool,
    last: Option<(String, Fields)>,
    reading: Option<Arc<Reading>>,
    told: Option<Seen>,
}

/// When each waiting card's record is read next, and whether a read of it
/// is in flight. It does no IO and reads no clock: the caller hands it the
/// waits and the time.
#[derive(Debug, Default)]
pub struct Schedule {
    cards: HashMap<u64, Asked>,
}

impl Schedule {
    /// The reads to start at `now`, each marked in flight. A card that no
    /// longer waits is forgotten, so no record is read that no card waits on
    /// (`WEAVE-ask-again`); a card met for the first time is read two
    /// seconds after its wait was entered (`WEAVE-ask-backoff`); a card with
    /// a read in flight gets no second one. A wait entered again on the
    /// same record, as after the patch that carries a person's answer, is
    /// met for the first time too, so the time starts again at two seconds
    /// when a patch is sent (`WEAVE-answer`, `WEAVE-ask-backoff`).
    pub fn due(&mut self, waits: &[Waiting], now: SystemTime) -> Vec<Ask> {
        self.cards.retain(|card, asked| {
            asked.in_flight
                || waits.iter().any(|wait| {
                    wait.card == *card && wait.sent == asked.sent && wait.since == asked.since
                })
        });
        waits
            .iter()
            .filter_map(|wait| {
                let asked = self.cards.entry(wait.card).or_insert_with(|| Asked {
                    sent: wait.sent.clone(),
                    since: wait.since,
                    next: wait.since.checked_add(FIRST_CHECK).unwrap_or(wait.since),
                    backoff: Backoff::default(),
                    in_flight: false,
                    last: None,
                    reading: None,
                    told: None,
                });
                // A read of the card's earlier record is still in flight
                // when the sent differs; this wait is met once it answers.
                if asked.in_flight
                    || asked.sent != wait.sent
                    || asked.since != wait.since
                    || now < asked.next
                {
                    return None;
                }
                asked.in_flight = true;
                Some(Ask {
                    wait: wait.clone(),
                    reading: asked.reading.clone(),
                })
            })
            .collect()
    }

    /// Takes the answer of the read `ask` started, at `now`: the card's
    /// read is no longer in flight, and the next comes after the backoff's
    /// time, which starts again when the record's state or fields changed
    /// and doubles otherwise (`WEAVE-ask-backoff`, `WEAVE-ask-trouble`).
    /// Answers what to tell the core, when the read showed something the
    /// core was not told last.
    pub fn answered(&mut self, ask: &Ask, answer: Answer, now: SystemTime) -> Option<RecordRead> {
        let asked = self.cards.get_mut(&ask.wait.card)?;
        asked.in_flight = false;
        asked.reading = answer.reading;
        let changed =
            matches!((&asked.last, &answer.record), (Some(last), Some(read)) if last != read);
        if answer.record.is_some() {
            asked.last = answer.record;
        }
        if changed {
            asked.backoff.changed();
        } else {
            asked.backoff.unchanged();
        }
        asked.next = now.checked_add(asked.backoff.wait()).unwrap_or(now);
        if asked.told.as_ref() == Some(&answer.seen) {
            return None;
        }
        asked.told = Some(answer.seen.clone());
        Some(RecordRead {
            card: ask.wait.card,
            weave: ask.wait.sent.weave.clone(),
            record: ask.wait.sent.record.clone(),
            seen: answer.seen,
        })
    }
}

/// Fetches the weave as written and reads it, for a wait whose reading is
/// not kept yet. A call that fails, and a weave that does not read, are
/// trouble.
fn fetch(port: &dyn Weave, wait: &Waiting) -> Result<Reading, Seen> {
    let written = port
        .weave(&wait.at)
        .map_err(|err| weaves::trouble(err.reason(), err.text()))?;
    weave_reading::read(&written)
        .map_err(|refused| weaves::trouble(Reason::Unreadable, &refused.to_string()))
}

/// Makes one read: the port's get call for the wait's record, after the
/// weave as written when this wait has no reading yet (`WEAVE-ask-again`).
/// A reading that does not hold the record's state is dropped, so the next
/// read fetches the weave again.
#[must_use]
pub fn read(port: &dyn Weave, ask: &Ask) -> Answer {
    let reading = match &ask.reading {
        Some(reading) => Arc::clone(reading),
        None => match fetch(port, &ask.wait) {
            Ok(reading) => Arc::new(reading),
            Err(seen) => {
                return Answer {
                    seen,
                    reading: None,
                    record: None,
                };
            }
        },
    };
    match port.record(&ask.wait.at, &ask.wait.sent.record) {
        Err(err) => Answer {
            seen: weaves::failed_read(&err),
            reading: Some(reading),
            record: None,
        },
        Ok(record) => {
            let seen = weaves::seen(&reading, &record);
            let known = !matches!(seen, Seen::Trouble { .. });
            Answer {
                seen,
                reading: known.then_some(reading),
                record: Some((record.state, record.fields)),
            }
        }
    }
}

/// Everything one turn of the loop needs: who waits, the port, the clock,
/// the schedule, and how the core is told.
pub struct Asking {
    waits: Box<dyn Fn() -> Vec<Waiting> + Send + Sync>,
    port: Box<dyn Weave>,
    clock: Box<dyn Clock + Send + Sync>,
    tell: Box<dyn Fn(RecordRead) + Send + Sync>,
    schedule: Mutex<Schedule>,
}

impl Asking {
    /// The asking over `port`, with `waits` answering every card that waits
    /// on a record now, the time from `clock`, and `tell` handing the core
    /// what a read showed.
    #[must_use]
    pub fn new(
        waits: Box<dyn Fn() -> Vec<Waiting> + Send + Sync>,
        port: Box<dyn Weave>,
        clock: Box<dyn Clock + Send + Sync>,
        tell: Box<dyn Fn(RecordRead) + Send + Sync>,
    ) -> Asking {
        Asking {
            waits,
            port,
            clock,
            tell,
            schedule: Mutex::new(Schedule::default()),
        }
    }

    fn schedule(&self) -> MutexGuard<'_, Schedule> {
        self.schedule.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The reads to start now, by the clock port's time.
    #[must_use]
    pub fn due(&self) -> Vec<Ask> {
        let waits = (self.waits)();
        let now = self.clock.now();
        self.schedule().due(&waits, now)
    }

    /// Makes the read `ask` names, blocking until it answers or fails, and
    /// tells the core when it showed something new.
    pub fn ask(&self, ask: &Ask) {
        let answer = read(self.port.as_ref(), ask);
        let now = self.clock.now();
        let told = self.schedule().answered(ask, answer, now);
        if let Some(read) = told {
            (self.tell)(read);
        }
    }
}

/// The loop's thread, and the flag that stops it.
pub struct Stop {
    flag: Arc<AtomicBool>,
    thread: thread::JoinHandle<()>,
}

impl Stop {
    /// Tells the loop to stop. A read in flight ends by itself within the
    /// port's longest wait, and starts no other.
    pub fn stop(&self) {
        self.flag.store(true, Ordering::Relaxed);
        self.thread.thread().unpark();
    }
}

/// Starts the loop: every `turn` it starts each read that is due, on
/// `runtime`'s blocking pool, where a call to the port may block.
///
/// # Errors
///
/// When the thread cannot start.
pub fn start(asking: Arc<Asking>, runtime: Handle, turn: Duration) -> std::io::Result<Stop> {
    let flag = Arc::new(AtomicBool::new(false));
    let told = Arc::clone(&flag);
    let thread = thread::Builder::new()
        .name(String::from("weave-ask"))
        .spawn(move || {
            while !told.load(Ordering::Relaxed) {
                for ask in asking.due() {
                    let asking = Arc::clone(&asking);
                    drop(runtime.spawn_blocking(move || asking.ask(&ask)));
                }
                thread::park_timeout(turn);
            }
        })?;
    Ok(Stop { flag, thread })
}
