// SPDX-License-Identifier: LicenseRef-Proprietary
//! Choosing a doer: filter, score, bind.

use std::time::SystemTime;
use thread_flow::commitment::{Move, Party, Terms, What};
use thread_flow::entry::{Change, Entry, Writer, replay};
use thread_flow::graph::TaskId;
use thread_flow::task::{Doer, DoneWhen};
use thread_flow_core::doers::{Record, Strategy, choose};
use thread_flow_core::ports::{DoerId, DoerInfo};

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_owned()).collect()
}

fn character(name: &str, caps: &[&str], free: bool, cost: f64) -> DoerInfo {
    DoerInfo {
        who: DoerId::Character {
            name: name.to_owned(),
            model: format!("{name}-model"),
        },
        capabilities: strings(caps),
        meets_every_need: false,
        free_now: free,
        cost,
    }
}

fn person(free: bool) -> DoerInfo {
    DoerInfo {
        who: DoerId::Person,
        capabilities: Vec::new(),
        meets_every_need: true,
        free_now: free,
        cost: f64::INFINITY,
    }
}

fn name(info: &DoerInfo) -> String {
    match &info.who {
        DoerId::Person => String::from("person"),
        DoerId::Character { name, .. } => name.clone(),
    }
}

fn chosen(s: &thread_flow_core::doers::Suggestion) -> String {
    name(s.chosen.as_ref().expect("a doer chosen"))
}

fn best(
    needs: &[&str],
    doers: &[DoerInfo],
    record: &Record,
) -> thread_flow_core::doers::Suggestion {
    choose(&strings(needs), doers, record, Strategy::Best)
}

#[test]
fn a_doer_passes_with_a_capability_equal_to_the_need_ignoring_case() {
    let doers = [character("a", &["Write Code"], true, 1.0)];
    let s = best(&["write code"], &doers, &Record::new());
    assert_eq!(chosen(&s), "a");
    let s = best(&["WRITE CODE"], &doers, &Record::new());
    assert_eq!(chosen(&s), "a");
}

#[test]
fn a_part_of_a_capability_is_not_the_need() {
    let doers = [character("a", &["write code"], true, 1.0)];
    let s = best(&["write"], &doers, &Record::new());
    assert!(s.chosen.is_none());
    assert_eq!(s.filtered[0].missed, "write");
}

#[test]
fn a_doer_that_meets_every_need_passes_whatever_they_are() {
    let s = best(&["make a phone call", "x"], &[person(true)], &Record::new());
    assert_eq!(chosen(&s), "person");
}

#[test]
fn a_doer_must_meet_every_need_and_the_first_missed_is_named() {
    let doers = [
        character("a", &["x", "y"], true, 1.0),
        character("b", &["x"], true, 0.0),
    ];
    let s = best(&["x", "y"], &doers, &Record::new());
    assert_eq!(chosen(&s), "a");
    assert!(s.others.is_empty());
    assert_eq!(s.filtered.len(), 1);
    assert_eq!(name(&s.filtered[0].doer), "b");
    assert_eq!(s.filtered[0].missed, "y");
}

#[test]
fn no_needs_pass_every_doer() {
    let doers = [character("a", &[], true, 1.0), person(true)];
    let s = best(&[], &doers, &Record::new());
    assert!(s.filtered.is_empty());
    assert_eq!(s.others.len(), 1);
}

#[test]
fn no_doer_passing_is_nobody_with_the_reason() {
    let doers = [
        character("a", &["x"], true, 1.0),
        character("b", &["x"], true, 1.0),
    ];
    let s = best(&["z"], &doers, &Record::new());
    assert!(s.chosen.is_none() && s.others.is_empty());
    assert_eq!(s.reason, "none of the 2 doers meets every need");
    assert_eq!(s.filtered.len(), 2);
    let s = choose(
        &strings(&["z"]),
        &doers,
        &Record::new(),
        Strategy::Random(3),
    );
    assert!(s.chosen.is_none());
}

#[test]
fn no_doers_at_all_is_nobody_with_the_reason() {
    let s = best(&["z"], &[], &Record::new());
    assert!(s.chosen.is_none());
    assert_eq!(s.reason, "no doer is known");
    assert!(s.filtered.is_empty());
}

#[test]
fn cost_comes_first_even_when_the_dearer_is_free() {
    let doers = [
        character("dear", &["x"], true, 10.0),
        character("cheap", &["x"], false, 1.0),
    ];
    let s = best(&["x"], &doers, &Record::new());
    assert_eq!(chosen(&s), "cheap");
    assert_eq!(s.reason, "cheapest of the 2 who can, and busy now");
}

#[test]
fn the_reason_names_cheapest_of_three_and_free_now() {
    let doers = [
        character("a", &["x"], true, 3.0),
        character("b", &["x"], true, 1.0),
        character("c", &["x"], true, 2.0),
    ];
    let s = best(&["x"], &doers, &Record::new());
    assert_eq!(chosen(&s), "b");
    assert_eq!(s.reason, "cheapest of the 3 who can, and free now");
    let rest: Vec<String> = s.others.iter().map(name).collect();
    assert_eq!(rest, ["c", "a"]);
}

#[test]
fn free_now_breaks_a_tie_on_cost() {
    let doers = [
        character("busy", &["x"], false, 1.0),
        character("free", &["x"], true, 1.0),
    ];
    let s = best(&["x"], &doers, &Record::new());
    assert_eq!(chosen(&s), "free");
    assert_eq!(
        s.reason,
        "free now, where the cheapest of the 2 who can is not"
    );
}

fn record_of(cards: &[(&DoerInfo, bool, bool)]) -> Record {
    let mut record = Record::new();
    cards.iter().for_each(|(doer, held, accepted)| {
        record.add(&doer.who, *held, *accepted);
    });
    record
}

#[test]
fn load_breaks_a_tie_on_cost_and_free() {
    let a = character("a", &["x"], true, 1.0);
    let b = character("b", &["x"], true, 1.0);
    let record = record_of(&[(&a, true, false), (&a, true, false), (&b, true, false)]);
    let s = best(&["x"], &[a, b], &record);
    assert_eq!(chosen(&s), "b");
    assert_eq!(
        s.reason,
        "holds the fewest cards of the 2 who can, and free now"
    );
}

#[test]
fn acceptance_breaks_a_tie_on_load() {
    let a = character("a", &["x"], true, 1.0);
    let b = character("b", &["x"], true, 1.0);
    let record = record_of(&[
        (&a, false, false),
        (&b, false, true),
        (&b, false, false),
        (&a, false, false),
    ]);
    let s = best(&["x"], &[a, b], &record);
    assert_eq!(chosen(&s), "b");
    assert_eq!(
        s.reason,
        "its cards are accepted most often of the 2 who can, and free now"
    );
}

#[test]
fn fairness_breaks_a_tie_on_acceptance_and_gives_to_who_was_given_fewest() {
    let a = character("a", &["x"], true, 1.0);
    let b = character("b", &["x"], true, 1.0);
    let record = record_of(&[(&a, false, false), (&a, false, false), (&b, false, false)]);
    let s = best(&["x"], &[a, b], &record);
    assert_eq!(chosen(&s), "b");
    assert_eq!(
        s.reason,
        "has been given the fewest cards of the 2 who can, and free now"
    );
}

#[test]
fn a_full_tie_keeps_the_order_the_sources_gave() {
    let doers = [
        character("a", &["x"], true, 1.0),
        character("b", &["x"], true, 1.0),
    ];
    let s = best(&["x"], &doers, &Record::new());
    assert_eq!(chosen(&s), "a");
    assert_eq!(s.reason, "first of the 2 who can, all tied, and free now");
}

#[test]
fn the_only_one_who_can_says_so() {
    let s = best(
        &["x"],
        &[character("a", &["x"], false, 1.0)],
        &Record::new(),
    );
    assert_eq!(s.reason, "the only one who can, and busy now");
}

#[test]
fn the_persons_time_does_not_beat_a_free_characters_price() {
    let doers = [character("a", &["x"], true, 0.1), person(true)];
    let s = best(&["x"], &doers, &Record::new());
    assert_eq!(chosen(&s), "a");
}

#[test]
fn random_picks_one_who_passed_by_the_seed_and_repeats() {
    let doers = [
        character("a", &["x"], true, 1.0),
        character("b", &["x"], true, 2.0),
        character("c", &["x"], true, 3.0),
        character("out", &["y"], true, 0.0),
    ];
    let mut seen = std::collections::BTreeSet::new();
    (0..40).for_each(|seed| {
        let s = choose(
            &strings(&["x"]),
            &doers,
            &Record::new(),
            Strategy::Random(seed),
        );
        let again = choose(
            &strings(&["x"]),
            &doers,
            &Record::new(),
            Strategy::Random(seed),
        );
        assert_eq!(s, again, "the same seed, the same pick");
        assert_ne!(chosen(&s), "out");
        assert_eq!(s.others.len(), 2);
        assert_eq!(s.filtered.len(), 1);
        assert_eq!(
            s.reason,
            "picked at random from the 3 who can, and free now"
        );
        seen.insert(chosen(&s));
    });
    assert_eq!(seen.len(), 3, "the seeds reach every doer who passed");
}

#[test]
fn random_with_one_who_passed_picks_it_and_keeps_the_others_in_score_order() {
    let one = [character("a", &["x"], false, 1.0)];
    let s = choose(
        &strings(&["x"]),
        &one,
        &Record::new(),
        Strategy::Random(u64::MAX),
    );
    assert_eq!(chosen(&s), "a");
    assert_eq!(
        s.reason,
        "picked at random from the 1 who can, and busy now"
    );
    let three = [
        character("a", &["x"], true, 3.0),
        character("b", &["x"], true, 1.0),
        character("c", &["x"], true, 2.0),
    ];
    (0..10).for_each(|seed| {
        let s = choose(
            &strings(&["x"]),
            &three,
            &Record::new(),
            Strategy::Random(seed),
        );
        let costs: Vec<f64> = s.others.iter().map(|d| d.cost).collect();
        assert!(costs.windows(2).all(|w| w[0] <= w[1]));
    });
}

fn entry(change: Change) -> Entry {
    Entry {
        writer: Writer::Person,
        at: SystemTime::UNIX_EPOCH,
        change,
    }
}

fn terms(text: &str) -> Terms {
    Terms {
        what: What::new(text).expect("a what"),
        by: None,
    }
}

#[test]
fn the_record_of_a_graph_counts_what_each_doer_holds_and_was_accepted() {
    let character_doer = Doer::Character {
        model: String::from("a"),
    };
    let add = |text: &str, doer: &Doer| Change::Add {
        terms: terms(text),
        done_when: DoneWhen::Person,
        doer: doer.clone(),
    };
    let make = |n: u64, by, mv| Change::Make {
        task: TaskId::numbered(n),
        by,
        mv,
    };
    let entries = vec![
        entry(add("held", &character_doer)),
        entry(add("done", &character_doer)),
        entry(make(1, Party::Performer, Move::Promise)),
        entry(Change::ReportDone {
            task: TaskId::numbered(1),
            result: What::new("ok").expect("a what"),
        }),
        entry(make(1, Party::Requester, Move::Accept)),
        entry(Change::Draft {
            terms: terms("draft"),
            done_when: DoneWhen::Person,
            doer: character_doer.clone(),
        }),
        entry(Change::Draft {
            terms: terms("nobody's"),
            done_when: DoneWhen::Person,
            doer: Doer::Nobody,
        }),
    ];
    let graph = replay(&entries).expect("the entries apply");
    let record = Record::from_graph(&graph);
    let a = character("a", &["x"], true, 1.0);
    let b = character("b", &["x"], true, 1.0);
    // a holds one card, was accepted once, and was given two; b has none.
    let s = best(&["x"], &[a.clone(), b.clone()], &record);
    assert_eq!(chosen(&s), "b");
    let record_a_accepted = record_of(&[(&a, false, true)]);
    let s = best(&["x"], &[a.clone(), b], &record_a_accepted);
    assert_eq!(chosen(&s), "a", "an accepted card counts for a");
    assert_eq!(
        s.reason,
        "its cards are accepted most often of the 2 who can, and free now"
    );
    // Load shows: with a holding one and equal otherwise, b leads; so a lone a is not preferred.
    let s = best(&["x"], &[a], &record);
    assert_eq!(chosen(&s), "a");
}
