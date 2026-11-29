// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Choosing a doer: filter, score, bind.

use thread_flow_ports::{DoerId, DoerInfo};
use thread_flow_service::doers::{
    BadWeights, PRESETS, Record, Strategy, Weights, choose, choose_with,
};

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

fn chosen(s: &thread_flow_service::doers::Suggestion) -> String {
    name(s.chosen.as_ref().expect("a doer chosen"))
}

fn best(
    needs: &[&str],
    doers: &[DoerInfo],
    record: &Record,
) -> thread_flow_service::doers::Suggestion {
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
fn a_full_tie_is_ordered_by_name_not_by_the_source() {
    let a = character("a", &["x"], true, 1.0);
    let b = character("b", &["x"], true, 1.0);
    let s = best(&["x"], &[a.clone(), b.clone()], &Record::new());
    assert_eq!(chosen(&s), "a");
    assert_eq!(s.reason, "first of the 2 who can, all tied, and free now");
    let s = best(&["x"], &[b, a], &Record::new());
    assert_eq!(chosen(&s), "a", "the source order does not choose");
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

#[test]
fn capability_first_prefers_a_free_doer_and_never_reads_cost() {
    let doers = [
        character("cheap-but-busy", &["x"], false, 0.1),
        character("dear-but-free", &["x"], true, 9.0),
    ];
    let s = choose(
        &strings(&["x"]),
        &doers,
        &Record::new(),
        Strategy::CapabilityFirst,
    );
    assert_eq!(chosen(&s), "dear-but-free");
    assert!(s.reason.starts_with("capability-first"));
}

#[test]
fn cheapest_prefers_the_lowest_cost_even_when_it_is_busy() {
    let doers = [
        character("dear-free", &["x"], true, 3.0),
        character("cheap-busy", &["x"], false, 1.0),
    ];
    let s = choose(&strings(&["x"]), &doers, &Record::new(), Strategy::Cheapest);
    assert_eq!(chosen(&s), "cheap-busy");
    assert!(s.reason.starts_with("cheapest"));
}

#[test]
fn fastest_prefers_the_free_doer_with_the_least_load() {
    let a = character("a", &["x"], true, 1.0);
    let b = character("b", &["x"], true, 100.0);
    let record = record_of(&[(&a, true, false), (&b, false, false)]);
    let s = choose(&strings(&["x"]), &[a, b], &record, Strategy::Fastest);
    assert_eq!(chosen(&s), "b");
    assert!(s.reason.starts_with("fastest"));
}

#[test]
fn balanced_uses_the_persons_weights_and_refuses_a_missing_one() {
    let doers = [
        character("cheap", &["x"], true, 1.0),
        character("dear", &["x"], true, 9.0),
    ];
    let weights = Weights::new(Some(1.0), Some(0.0), Some(0.0)).expect("three weights");
    let s = choose_with(
        &strings(&["x"]),
        &doers,
        &Record::new(),
        Strategy::Balanced,
        Some(weights),
    )
    .expect("a balanced choice");
    assert_eq!(chosen(&s), "cheap");
    assert!(s.reason.starts_with("balanced"));
    let refused = choose_with(
        &strings(&["x"]),
        &doers,
        &Record::new(),
        Strategy::Balanced,
        None,
    );
    assert_eq!(refused, Err(BadWeights::Missing("balanced")));
    let missing = Weights::new(Some(1.0), None, Some(1.0));
    assert_eq!(missing, Err(BadWeights::Missing("time")));
}

#[test]
fn two_candidates_no_input_can_separate_are_named_as_a_tie() {
    let doers = [
        character("a", &["x"], true, 1.0),
        character("b", &["x"], true, 1.0),
    ];
    let s = choose(
        &strings(&["x"]),
        &doers,
        &Record::new(),
        Strategy::CapabilityFirst,
    );
    assert_eq!(chosen(&s), "a");
    assert!(s.reason.contains("tie between a and b"), "{}", s.reason);
}

#[test]
fn the_four_presets_have_names_and_a_name_finds_them() {
    let names: Vec<&str> = PRESETS.iter().map(|strategy| strategy.name()).collect();
    assert_eq!(
        names,
        ["capability-first", "cheapest", "fastest", "balanced"]
    );
    assert_eq!(Strategy::named("FASTEST"), Some(Strategy::Fastest));
    assert_eq!(Strategy::named("best"), None);
}
