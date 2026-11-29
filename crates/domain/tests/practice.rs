// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails by panicking; this crate's tests are test code (ADR 0016)"
)]

//! A practice, its routines, and the cards a routine makes (`PRAC-expand`).

use std::time::{Duration, SystemTime};

use proptest::prelude::*;
use thread_flow_domain::commitment::Terms;
use thread_flow_domain::practice::{
    BadPractice, Practice, PracticeRef, Routine, Step, StepDoer, expand,
};
use thread_flow_domain::resource::Source;
use thread_flow_domain::task::{DoneWhen, Needs};

fn at() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

fn practice(routine: Routine) -> Practice {
    Practice::new(unchecked(routine), at()).expect("a practice")
}

fn unchecked(routine: Routine) -> Practice {
    Practice {
        id: "practice".to_owned(),
        name: "Practice".to_owned(),
        version: 1,
        goal: "a practice for a test".to_owned(),
        source: Source::User,
        workspace: "workspace".to_owned(),
        roles: Vec::new(),
        templates: Vec::new(),
        resources: Vec::new(),
        policy: Vec::new(),
        routines: vec![routine],
        created_at: at(),
        updated_at: at(),
    }
}

fn chain(mut steps: Vec<Step>) -> Vec<Step> {
    let names: Vec<String> = steps.iter().map(|step| step.name.clone()).collect();
    let last = names.len().saturating_sub(1);
    for (at, step) in steps.iter_mut().enumerate() {
        step.waits = at.checked_sub(1).map(|before| names[before].clone());
        step.then = if at < last {
            Some(names[at + 1].clone())
        } else {
            None
        };
    }
    steps
}

fn step(name: &str, approval: &str, evidence: Vec<String>) -> Step {
    Step {
        name: name.to_owned(),
        outcome: Terms {
            what: thread_flow_domain::commitment::What::new(name).expect("a what"),
            by: None,
        },
        doer: StepDoer::Nobody,
        needs: Vec::new(),
        evidence,
        approval: approval.to_owned(),
        waits: None,
        then: None,
    }
}

fn refused_by_name(practice: &Practice, routine: &str, step: &str) {
    let refused = expand(practice, routine).expect_err("a refusal");
    assert!(matches!(refused, BadPractice::Step { .. }), "{refused:?}");
    let words = refused.to_string();
    assert!(words.contains(routine), "{words}");
    assert!(words.contains(step), "{words}");
}

#[test]
fn a_routine_with_no_step_expands_to_no_card() {
    let practice = practice(Routine {
        id: "empty".to_owned(),
        name: "Empty".to_owned(),
        steps: Vec::new(),
    });
    assert_eq!(expand(&practice, "empty"), Ok(Vec::new()));
}

#[test]
fn a_step_becomes_one_card_with_its_terms_and_its_mark() {
    let practice = practice(Routine {
        id: "one".to_owned(),
        name: "One".to_owned(),
        steps: vec![step("work", "gate", vec!["evidence".to_owned()])],
    });
    let shapes = expand(&practice, "one").expect("an expansion");
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].step, "work");
    assert_eq!(shapes[0].terms.what.as_str(), "work");
    assert_eq!(shapes[0].done_when, DoneWhen::Check);
    assert_eq!(shapes[0].evidence, vec!["evidence".to_owned()]);
    assert_eq!(
        shapes[0].practice,
        PracticeRef {
            practice: "practice".to_owned(),
            version: 1,
            routine: "one".to_owned(),
        }
    );
}

#[test]
fn a_person_approval_marks_the_card_for_the_person_and_a_gate_for_the_check() {
    let practice = practice(Routine {
        id: "marks".to_owned(),
        name: "Marks".to_owned(),
        steps: chain(vec![
            step("person", "person", vec!["evidence".to_owned()]),
            step("gate", "gate", vec!["evidence".to_owned()]),
            step("none", "none", Vec::new()),
        ]),
    });
    let shapes = expand(&practice, "marks").expect("an expansion");
    assert_eq!(shapes[0].done_when, DoneWhen::Person);
    assert_eq!(shapes[1].done_when, DoneWhen::Check);
    assert_eq!(shapes[2].done_when, DoneWhen::LargerTask);
}

#[test]
fn order_becomes_waits_on_and_part_of() {
    let practice = practice(Routine {
        id: "order".to_owned(),
        name: "Order".to_owned(),
        steps: chain(vec![
            step("first", "none", Vec::new()),
            step("second", "none", Vec::new()),
            step("third", "none", Vec::new()),
        ]),
    });
    let shapes = expand(&practice, "order").expect("an expansion");
    assert_eq!(shapes[0].waits, None);
    assert_eq!(shapes[0].part_of, None);
    assert_eq!(shapes[1].waits, Some(0));
    assert_eq!(shapes[1].part_of, Some(0));
    assert_eq!(shapes[2].waits, Some(1));
    assert_eq!(shapes[2].part_of, Some(0));
}

#[test]
fn a_step_with_an_approval_and_no_evidence_is_refused_by_name() {
    let practice = unchecked(Routine {
        id: "design".to_owned(),
        name: "Design".to_owned(),
        steps: vec![step("review", "person", Vec::new())],
    });
    refused_by_name(&practice, "design", "review");
}

#[test]
fn a_step_with_an_approval_the_ledger_does_not_have_is_refused_by_name() {
    let practice = unchecked(Routine {
        id: "design".to_owned(),
        name: "Design".to_owned(),
        steps: vec![step("review", "workflow", vec!["evidence".to_owned()])],
    });
    refused_by_name(&practice, "design", "review");
}

#[test]
fn a_practice_body_carrying_data_is_refused() {
    let practice = practice(Routine {
        id: "one".to_owned(),
        name: "One".to_owned(),
        steps: Vec::new(),
    });
    let mut body: serde_json::Value =
        serde_json::from_str(&practice.to_json().expect("json")).expect("a value");
    body.as_object_mut()
        .expect("an object")
        .insert("task".to_owned(), serde_json::Value::from(1));
    let refused =
        Practice::from_json(&serde_json::to_string(&body).expect("text")).expect_err("a refusal");
    assert!(matches!(refused, BadPractice::Data(_)), "{refused:?}");
}

#[test]
fn a_builtin_practice_is_read_only() {
    let mut practice = practice(Routine {
        id: "one".to_owned(),
        name: "One".to_owned(),
        steps: Vec::new(),
    });
    practice.source = Source::Builtin;
    let refused = practice.update("Changed", at()).expect_err("a refusal");
    assert!(matches!(refused, BadPractice::ReadOnly), "{refused:?}");
}

#[test]
fn a_need_is_carried_onto_the_card() {
    let mut one = step("work", "none", Vec::new());
    one.needs = vec!["a folder".to_owned()];
    let practice = practice(Routine {
        id: "one".to_owned(),
        name: "One".to_owned(),
        steps: vec![one],
    });
    let shapes = expand(&practice, "one").expect("an expansion");
    assert_eq!(shapes[0].needs, vec!["a folder".to_owned()]);
    assert_eq!(
        Needs::new(shapes[0].needs.clone()).expect("needs").all(),
        &["a folder".to_owned()]
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn every_generated_step_becomes_one_card_with_the_links_it_named(sizes in prop::collection::vec(0usize..20, 0..20)) {
        let steps: Vec<Step> = sizes
            .iter()
            .enumerate()
            .map(|(at, _)| {
                let mut one = step(
                    &format!("step-{at}"),
                    "person",
                    vec!["evidence".to_owned()],
                );
                one.waits = at.checked_sub(1).map(|before| format!("step-{before}"));
                one.then = if at + 1 < sizes.len() {
                    Some(format!("step-{}", at + 1))
                } else {
                    None
                };
                one
            })
            .collect();
        let practice = practice(Routine {
            id: "routine".to_owned(),
            name: "Routine".to_owned(),
            steps,
        });
        let shapes = expand(&practice, "routine").expect("an expansion");
        prop_assert_eq!(shapes.len(), practice.routines[0].steps.len());
        for (at, shape) in shapes.iter().enumerate() {
            prop_assert_eq!(shape.step.as_str(), practice.routines[0].steps[at].name.as_str());
            prop_assert_eq!(shape.waits, at.checked_sub(1));
            prop_assert_eq!(shape.part_of, if at == 0 { None } else { Some(0) });
            prop_assert_eq!(shape.done_when, DoneWhen::Person);
            prop_assert_eq!(&shape.practice.practice, "practice");
            prop_assert_eq!(shape.practice.version, 1);
            prop_assert_eq!(&shape.practice.routine, "routine");
        }
    }
}
