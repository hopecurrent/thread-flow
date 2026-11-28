// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The strands (`src/strands.rs`): work on one key runs in the order it
//! came, work on different keys runs side by side, and a panic in one item
//! fails that item alone.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use thread_flow_server::strands::{Key, Strands};

/// Long enough for work handed to the pool to run.
const WAIT: Duration = Duration::from_secs(5);

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime")
}

#[test]
fn work_on_one_key_runs_in_the_order_it_came() {
    let runtime = runtime();
    let strands = Strands::new(runtime.handle().clone());
    let order = Arc::new(Mutex::new(Vec::new()));
    let (done, heard) = mpsc::channel();
    for n in 1..=3 {
        let order = Arc::clone(&order);
        let done = done.clone();
        strands.submit(Key::Card(1), move || {
            order.lock().expect("the lock").push(n);
            done.send(n).expect("the test listens");
        });
    }
    for _ in 1..=3 {
        assert!(heard.recv_timeout(WAIT).is_ok(), "each item runs");
    }
    assert_eq!(*order.lock().expect("the lock"), vec![1, 2, 3]);
    assert_eq!(strands.strands(), 1, "one key, one strand");
}

#[test]
fn work_on_different_keys_runs_side_by_side() {
    let runtime = runtime();
    let strands = Strands::new(runtime.handle().clone());
    let (started, is_started) = mpsc::channel();
    let (release, is_released) = mpsc::channel::<()>();
    let (ran, is_ran) = mpsc::channel();
    // Card 1 starts, then waits on the test; card 2 must run while it waits.
    strands.submit(Key::Card(1), move || {
        started.send(()).expect("the test listens");
        is_released.recv().expect("the test releases it");
    });
    strands.submit(Key::Card(2), move || {
        ran.send(()).expect("the test listens");
    });
    is_started.recv_timeout(WAIT).expect("card 1 started");
    is_ran
        .recv_timeout(WAIT)
        .expect("card 2 ran while card 1 waited");
    release.send(()).expect("the test releases card 1");
}

#[test]
fn a_panic_in_one_item_fails_that_item_alone() {
    let runtime = runtime();
    let strands = Strands::new(runtime.handle().clone());
    let (done, heard) = mpsc::channel();
    strands.submit(Key::Card(1), || panic!("one item broke"));
    strands.submit(Key::Card(1), move || {
        done.send(()).expect("the test listens");
    });
    assert!(
        heard.recv_timeout(WAIT).is_ok(),
        "the strand took the next item"
    );
}

#[test]
fn each_key_holds_a_strand_of_its_own() {
    let runtime = runtime();
    let strands = Strands::new(runtime.handle().clone());
    let (done, heard) = mpsc::channel();
    for card in 1..=2 {
        let done = done.clone();
        strands.submit(Key::Card(card), move || {
            done.send(()).expect("the test listens");
        });
    }
    for _ in 1..=2 {
        assert!(heard.recv_timeout(WAIT).is_ok(), "each item runs");
    }
    assert_eq!(strands.strands(), 2, "two keys, two strands");
}

#[test]
fn a_key_holds_one_strand_for_all_its_work() {
    let runtime = runtime();
    let strands = Strands::new(runtime.handle().clone());
    let (done, heard) = mpsc::channel();
    for _ in 0..3 {
        let done = done.clone();
        strands.submit(Key::Global, move || {
            done.send(()).expect("the test listens");
        });
    }
    for _ in 0..3 {
        assert!(heard.recv_timeout(WAIT).is_ok(), "each item runs");
    }
    assert_eq!(strands.strands(), 1, "one key, one strand");
}
