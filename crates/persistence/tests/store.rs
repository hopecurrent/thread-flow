// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The fake store (`src/lib.rs`): the contract every store keeps, and what
//! only the fake does.
#![allow(
    clippy::let_underscore_must_use,
    reason = "a test may drop a result it is not about, such as a cleanup's"
)]

#[path = "common/store.rs"]
mod contract;

use std::time::UNIX_EPOCH;

use std::io;
use thread_flow_domain::entry::{Change, Entry, Writer};
use thread_flow_domain::graph::TaskId;

use thread_flow_persistence::{MemoryStore, Request};
use thread_flow_ports::Store;

fn lapse(n: u64) -> Entry {
    Entry {
        writer: Writer::Person,
        at: UNIX_EPOCH,
        change: Change::Lapse {
            task: TaskId::numbered(n),
        },
    }
}

/// The store lists each kind in name order, replaces a body and keeps `created_at`,
/// refuses an empty or over-large body, and removes a resource
/// (`RES-list`, `RES-write`, `RES-body`, `RES-remove`).
#[test]
fn the_memory_store_keeps_the_contract_every_store_keeps() {
    contract::contract(&mut MemoryStore::new());
}

#[test]
fn the_memory_store_keeps_the_contract_of_calls() {
    contract::calls_contract(&mut MemoryStore::new());
}

#[test]
fn a_new_memory_store_has_no_entry_and_no_request() {
    let s = MemoryStore::new();
    assert!(s.requests().is_empty());
    assert!(s.entries().expect("entries").is_empty());
}

#[test]
fn requests_log_every_append_and_read_in_the_order_they_came() {
    let mut s = MemoryStore::new();
    s.append(&lapse(1)).expect("append");
    s.entries().expect("entries");
    s.append(&lapse(2)).expect("append");
    s.entries().expect("entries");
    s.entries().expect("entries");
    assert_eq!(
        s.requests(),
        vec![
            Request::Append(lapse(1)),
            Request::Entries,
            Request::Append(lapse(2)),
            Request::Entries,
            Request::Entries,
        ]
    );
}

#[test]
fn reading_the_requests_is_not_a_request() {
    let mut s = MemoryStore::new();
    s.append(&lapse(1)).expect("append");
    let _ = s.requests();
    assert_eq!(s.requests().len(), 1);
}

#[test]
fn a_new_memory_store_has_an_empty_log_before_any_request() {
    assert_eq!(MemoryStore::new().requests(), Vec::<Request>::new());
}

/// A store that keeps only entries, so the port's own default holds.
struct BareStore;

impl Store for BareStore {
    fn append(&mut self, _entry: &Entry) -> io::Result<()> {
        Ok(())
    }

    fn entries(&self) -> io::Result<Vec<Entry>> {
        Ok(Vec::new())
    }
}

#[test]
fn a_store_with_no_settings_keeps_this_ports_default() {
    let mut bare = BareStore;
    assert!(bare.keep_setting("model table", b"{}").is_ok());
    assert_eq!(bare.setting("model table").expect("a setting"), None);
}
