// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The store's one writer (`src/writer.rs`): every write and read in the
//! order it came, and a panic inside one write fails that write alone while
//! the writer takes the next.

use std::io;
use std::time::UNIX_EPOCH;
use thread_flow_domain::entry::{Change, Entry, Writer as LogWriter};
use thread_flow_domain::graph::TaskId;
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Store;
use thread_flow_server::writer::Writer;

/// One entry the test can tell from another, by its task's priority.
fn entry(n: u64) -> Entry {
    Entry {
        writer: LogWriter::Person,
        at: UNIX_EPOCH,
        change: Change::OwnPriority {
            task: TaskId::numbered(n),
            priority: Some(n as i64),
        },
    }
}

#[test]
fn every_write_and_read_keeps_the_order_it_came() {
    let writer = Writer::start(Box::new(MemoryStore::new())).expect("the writer starts");
    let written: Vec<Entry> = (1..=5).map(entry).collect();
    for an_entry in &written {
        writer.append(an_entry).expect("the store keeps it");
    }
    assert_eq!(writer.entries().expect("the store answers"), written);
}

/// The core reaches the store through the `Store` port, so the writer must
/// serve that port too.
#[test]
fn the_writer_serves_the_store_port() {
    let mut writer = Writer::start(Box::new(MemoryStore::new())).expect("the writer starts");
    let port: &mut dyn Store = &mut writer;
    port.append(&entry(7)).expect("the store keeps it");
    assert_eq!(port.entries().expect("the store answers"), vec![entry(7)]);
}

#[test]
fn the_writer_carries_a_setting_and_gives_it_back() {
    let mut writer = Writer::start(Box::new(MemoryStore::new())).expect("the writer starts");
    let port: &mut dyn Store = &mut writer;
    assert_eq!(port.setting("model table").expect("a read"), None);
    port.keep_setting("model table", b"{\"one\":1}")
        .expect("the store keeps it");
    assert_eq!(
        port.setting("model table").expect("a read"),
        Some(b"{\"one\":1}".to_vec())
    );
}

/// A store that panics on the write it is told to, so a test can watch one
/// write fail alone.
#[derive(Debug)]
struct PanicsOn {
    fail_on: u64,
    seen: u64,
    kept: Vec<Entry>,
}

impl Store for PanicsOn {
    fn append(&mut self, an_entry: &Entry) -> io::Result<()> {
        self.seen += 1;
        assert!(self.seen != self.fail_on, "the store broke on this write");
        self.kept.push(an_entry.clone());
        Ok(())
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        Ok(self.kept.clone())
    }
}

#[test]
fn a_panic_in_one_write_fails_that_write_alone() {
    let store = PanicsOn {
        fail_on: 2,
        seen: 0,
        kept: Vec::new(),
    };
    let writer = Writer::start(Box::new(store)).expect("the writer starts");
    writer.append(&entry(1)).expect("the first write is kept");
    assert!(
        writer.append(&entry(2)).is_err(),
        "the panicking write reads as a broken write"
    );
    writer.append(&entry(3)).expect("the next write is kept");
    assert_eq!(
        writer.entries().expect("the store answers"),
        vec![entry(1), entry(3)]
    );
}
