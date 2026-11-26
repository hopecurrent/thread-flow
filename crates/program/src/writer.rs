// SPDX-License-Identifier: LicenseRef-Proprietary
//! The store's one writer: one task with one
//! queue. A strand decides what to write and hands it over; the writer
//! commits each write as one transaction, in the order it came, so a write
//! is all or nothing. A panic inside one write fails that write alone, and
//! the writer takes the next. Reads take the same queue, so a read sees
//! every write committed before it. The task is one thread, and it holds
//! the store the composition root opened for it.

use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, Sender};
use thread_flow::entry::Entry;
use thread_flow::store::Store;

/// One thing asked of the store, with where its answer goes.
///
/// The answer is an [`io::Error`] rather than a panic value, so a broken
/// write reads to the core as a broken write, not as a lost writer.
#[derive(Debug)]
// A writer job holds one request at a time, and the entry's size costs
// nothing here; boxing it would add an allocation to every append.
#[allow(
    clippy::large_enum_variant,
    reason = "one job at a time; boxing the entry would add an allocation for nothing"
)]
enum Job {
    /// Keep an entry after every entry already kept.
    Append(Entry, Sender<io::Result<()>>),
    /// Every entry kept, in the order appended.
    Entries(Sender<io::Result<Vec<Entry>>>),
    /// Keep a setting under a name, in place of what the name held.
    KeepSetting(String, Vec<u8>, Sender<io::Result<()>>),
    /// What a name holds.
    Setting(String, Sender<io::Result<Option<Vec<u8>>>>),
}

/// The handle a strand hands its writes and reads to. It is `Store`, so a
/// part that knows the port only takes a writer in its place.
#[derive(Clone, Debug)]
pub struct Writer {
    jobs: Sender<Job>,
}

impl Writer {
    /// Starts the writer on a thread of its own, over `store`. The thread
    /// ends when every handle is dropped, so the program's end closes it.
    ///
    /// # Errors
    ///
    /// When the system starts no thread.
    pub fn start(store: Box<dyn Store + Send>) -> io::Result<Writer> {
        let (jobs, inbox) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name(String::from("store-writer"))
            .spawn(move || run(store, &inbox))?;
        Ok(Writer { jobs })
    }

    /// Keeps `entry` after every entry already kept, and waits for it.
    ///
    /// # Errors
    ///
    /// When the writer is gone, when the store refuses the write, or when
    /// the write panics.
    pub fn append(&self, entry: &Entry) -> io::Result<()> {
        let (reply, answer) = mpsc::channel();
        self.send(Job::Append(entry.clone(), reply))?;
        answer.recv().map_err(|_| gone("a write"))?
    }

    /// Every entry kept, in the order appended.
    ///
    /// # Errors
    ///
    /// When the writer is gone, when the store refuses the read, or when
    /// the read panics.
    pub fn entries(&self) -> io::Result<Vec<Entry>> {
        let (reply, answer) = mpsc::channel();
        self.send(Job::Entries(reply))?;
        answer.recv().map_err(|_| gone("a read"))?
    }

    /// Keeps `setting` under `name`, and waits for it.
    ///
    /// # Errors
    ///
    /// When the writer is gone, when the store refuses the write, or when
    /// the write panics.
    pub fn keep_setting(&self, name: &str, setting: &[u8]) -> io::Result<()> {
        let (reply, answer) = mpsc::channel();
        self.send(Job::KeepSetting(name.to_owned(), setting.to_vec(), reply))?;
        answer.recv().map_err(|_| gone("a setting's write"))?
    }

    /// What `name` holds, and waits for it.
    ///
    /// # Errors
    ///
    /// When the writer is gone, when the store refuses the read, or when
    /// the read panics.
    pub fn setting(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let (reply, answer) = mpsc::channel();
        self.send(Job::Setting(name.to_owned(), reply))?;
        answer.recv().map_err(|_| gone("a setting's read"))?
    }

    fn send(&self, job: Job) -> io::Result<()> {
        self.jobs
            .send(job)
            .map_err(|_| io::Error::other("the store's writer is gone"))
    }
}

impl Store for Writer {
    fn append(&mut self, entry: &Entry) -> io::Result<()> {
        Writer::append(self, entry)
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        Writer::entries(self)
    }

    fn keep_setting(&mut self, name: &str, setting: &[u8]) -> io::Result<()> {
        Writer::keep_setting(self, name, setting)
    }

    fn setting(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        Writer::setting(self, name)
    }
}

/// The writer's own thread: one job at a time, in the order they came.
fn run(mut store: Box<dyn Store + Send>, inbox: &Receiver<Job>) {
    while let Ok(job) = inbox.recv() {
        match job {
            Job::Append(entry, reply) => {
                let outcome = panic::catch_unwind(AssertUnwindSafe(|| store.append(&entry)))
                    .unwrap_or_else(|_| Err(panicked("a write")));
                drop(reply.send(outcome));
            }
            Job::Entries(reply) => {
                let outcome = panic::catch_unwind(AssertUnwindSafe(|| store.entries()))
                    .unwrap_or_else(|_| Err(panicked("a read")));
                drop(reply.send(outcome));
            }
            Job::KeepSetting(name, setting, reply) => {
                let outcome =
                    panic::catch_unwind(AssertUnwindSafe(|| store.keep_setting(&name, &setting)))
                        .unwrap_or_else(|_| Err(panicked("a setting's write")));
                drop(reply.send(outcome));
            }
            Job::Setting(name, reply) => {
                let outcome = panic::catch_unwind(AssertUnwindSafe(|| store.setting(&name)))
                    .unwrap_or_else(|_| Err(panicked("a setting's read")));
                drop(reply.send(outcome));
            }
        }
    }
}

/// The fault when the writer's thread is gone.
fn gone(what: &str) -> io::Error {
    io::Error::other(format!("the store's writer is gone before {what}"))
}

/// The fault when one job panicked: the job alone failed.
fn panicked(what: &str) -> io::Error {
    io::Error::other(format!("the store's writer panicked on {what}"))
}
