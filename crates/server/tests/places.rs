// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The places a card read and wrote (`crates/server/src/places.rs`): the one
//! rule the record keeps (the owner, Nov 25, "the places a card read and
//! wrote… let's keep that").

mod common;

use proptest::prelude::*;
use rstest::rstest;
use std::path::PathBuf;
use thread_flow_server::places::{Places, Recorder};

fn rel(path: &str) -> PathBuf {
    PathBuf::from(path)
}

#[test]
fn a_card_that_read_and_wrote_nothing_has_no_places() {
    let recorder = Recorder::new();
    assert!(recorder.of(1).is_empty());
    assert_eq!(recorder.cards(), Vec::<u64>::new());
}

#[test]
fn one_cards_places_are_not_anothers() {
    let recorder = Recorder::new();
    recorder.wrote(1, &rel("a"));
    assert!(recorder.of(2).is_empty());
    assert_eq!(recorder.cards(), vec![1]);
}

#[test]
fn forgetting_a_card_forgets_only_that_card() {
    let recorder = Recorder::new();
    recorder.read(1, &rel("a"));
    recorder.read(2, &rel("b"));
    recorder.forget(1);
    assert!(recorder.of(1).is_empty());
    assert_eq!(recorder.of(2).read, vec![rel("b")]);
}

#[rstest]
#[case::a_read_twice(&[("read", "a"), ("read", "a")], &["a"], &[])]
#[case::a_write_after_a_read(&[("read", "a"), ("write", "a")], &[], &["a"])]
#[case::a_read_after_a_write(&[("write", "a"), ("read", "a")], &[], &["a"])]
#[case::each_place_once(
    &[("read", "a"), ("write", "b"), ("read", "a")],
    &["a"],
    &["b"]
)]
fn the_places_follow_one_rule(
    #[case] steps: &[(&str, &str)],
    #[case] read: &[&str],
    #[case] wrote: &[&str],
) {
    let recorder = Recorder::new();
    steps.iter().for_each(|(step, path)| {
        if *step == "write" {
            recorder.wrote(1, &rel(path));
        } else {
            recorder.read(1, &rel(path));
        }
    });
    assert_eq!(
        recorder.of(1),
        Places {
            read: read.iter().map(|path| rel(path)).collect(),
            wrote: wrote.iter().map(|path| rel(path)).collect(),
        }
    );
}

// The rule over every order of steps: no place is in the record twice, and
// no place is both read and written.
proptest! {
    #[test]
    fn a_place_is_in_the_record_once_and_never_both_ways(
        steps in proptest::collection::vec((any::<bool>(), 0_usize..4), 0..24)
    ) {
        let recorder = Recorder::new();
        steps.iter().for_each(|(wrote, at)| {
            let place = rel(&at.to_string());
            if *wrote { recorder.wrote(1, &place) } else { recorder.read(1, &place) }
        });
        let places = recorder.of(1);
        let mut seen = places.read.clone();
        seen.extend(places.wrote.clone());
        let mut once = seen.clone();
        once.sort();
        once.dedup();
        prop_assert_eq!(seen.len(), once.len());
        prop_assert!(places.read.iter().all(|read| !places.wrote.contains(read)));
    }
}
