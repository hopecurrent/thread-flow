// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails by panicking; this crate's tests are test code (ADR 0016)"
)]

//! A practice, its routines, and the cards a routine makes (`PRAC-expand`).

use std::time::{Duration, SystemTime};

use proptest::prelude::*;
use rstest::rstest;
use thread_flow_domain::commitment::Terms;
use thread_flow_domain::practice::{
    BadPractice, CAPABILITY_BYTES, EVIDENCE_BYTES, GOAL_BYTES, POLICY_BYTES, PolicyRule, Practice,
    PracticeRef, PracticeRole, PracticeTemplate, RequiredKind, RequiredResource, Routine, Step,
    StepDoer, expand,
};
use thread_flow_domain::resource::{NAME_BYTES, Source};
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

/// Every step becomes one card that records its practice, version, and routine
/// (`PRAC-step`, `PRAC-card`).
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

/// A step's approval becomes the card's mark (`PRAC-mark`).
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

/// A step after the first waits on the step before it and is part of the first, and the
/// first waits on nothing and is part of nothing (`PRAC-link`, `PRAC-order`).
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

/// A step with an approval and no evidence is refused and the step is named
/// (`PRAC-approval`).
#[test]
fn a_step_with_an_approval_and_no_evidence_is_refused_by_name() {
    let practice = unchecked(Routine {
        id: "design".to_owned(),
        name: "Design".to_owned(),
        steps: vec![step("review", "person", Vec::new())],
    });
    refused_by_name(&practice, "design", "review");
}

/// A step's approval is `person`, `gate`, or `none`, and any other is refused by name
/// (`PRAC-approval`).
#[test]
fn a_step_with_an_approval_the_ledger_does_not_have_is_refused_by_name() {
    let practice = unchecked(Routine {
        id: "design".to_owned(),
        name: "Design".to_owned(),
        steps: vec![step("review", "workflow", vec!["evidence".to_owned()])],
    });
    refused_by_name(&practice, "design", "review");
}

/// A practice holds its own fields and no task, session, artifact, or entry, and a body
/// carrying a field a practice does not have is refused (`PRAC-model`, `PRAC-store`).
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

/// A builtin practice is read-only (`PRAC-builtin`).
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

/// A step's needs fit the ledger's needs and become the card's (`PRAC-step`).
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

/// A practice that fits, to break one part at a time.
fn shaped() -> Practice {
    unchecked(Routine {
        id: "one".to_owned(),
        name: "One".to_owned(),
        steps: Vec::new(),
    })
}

fn role(name: &str, capabilities: &[&str]) -> PracticeRole {
    PracticeRole {
        name: name.to_owned(),
        capabilities: capabilities.iter().map(|cap| (*cap).to_owned()).collect(),
    }
}

#[test]
fn prac_id_a_lowercase_slug_is_taken() {
    let mut practice = shaped();
    practice.id = String::from("forge-2");
    assert_eq!(practice.check(), Ok(()));
}

#[rstest]
#[case("")]
#[case("Forge")]
#[case("1forge")]
#[case("forge_2")]
#[case("forge-")]
fn prac_id_anything_else_is_refused(#[case] id: &str) {
    let mut practice = shaped();
    practice.id = id.to_owned();
    assert!(practice.check().is_err(), "{id:?}");
}

#[rstest]
#[case("")]
#[case("   ")]
#[case("a\nb")]
fn prac_name_anything_else_is_refused(#[case] name: &str) {
    let mut practice = shaped();
    practice.name = name.to_owned();
    assert!(practice.check().is_err(), "{name:?}");
}

#[test]
fn prac_name_of_the_largest_size_is_taken_and_one_byte_more_is_refused() {
    let mut practice = shaped();
    practice.name = "n".repeat(NAME_BYTES);
    assert_eq!(practice.check(), Ok(()));
    practice.name = "n".repeat(NAME_BYTES + 1);
    assert!(practice.check().is_err());
}

#[test]
fn prac_version_zero_is_refused_and_one_is_taken() {
    let mut practice = shaped();
    practice.version = 0;
    assert!(practice.check().is_err());
    practice.version = 1;
    assert_eq!(practice.check(), Ok(()));
}

#[test]
fn prac_workspace_a_lowercase_slug_is_taken() {
    let mut practice = shaped();
    practice.workspace = String::from("a-workspace");
    assert_eq!(practice.check(), Ok(()));
}

#[rstest]
#[case("")]
#[case("Workspace")]
#[case("1workspace")]
#[case("work_space")]
#[case("workspace-")]
fn prac_workspace_anything_else_is_refused(#[case] workspace: &str) {
    let mut practice = shaped();
    practice.workspace = workspace.to_owned();
    assert!(practice.check().is_err(), "{workspace:?}");
}

#[rstest]
#[case("")]
#[case("   ")]
#[case("a\u{7}b")]
fn prac_goal_anything_else_is_refused(#[case] goal: &str) {
    let mut practice = shaped();
    practice.goal = goal.to_owned();
    assert!(practice.check().is_err(), "{goal:?}");
}

#[test]
fn prac_goal_of_the_largest_size_is_taken_and_one_byte_more_is_refused() {
    let mut practice = shaped();
    practice.goal = "g".repeat(GOAL_BYTES);
    assert_eq!(practice.check(), Ok(()));
    practice.goal = "g".repeat(GOAL_BYTES + 1);
    assert!(practice.check().is_err());
}

#[test]
fn prac_role_a_role_with_its_capabilities_is_taken() {
    let mut practice = shaped();
    practice.roles = vec![role("doer", &["write text", "read a folder"])];
    assert_eq!(practice.check(), Ok(()));
}

#[test]
fn prac_role_two_roles_with_one_name_are_refused() {
    let mut practice = shaped();
    practice.roles = vec![role("doer", &[]), role("doer", &[])];
    assert!(practice.check().is_err());
}

#[test]
fn prac_role_a_capability_named_twice_is_refused() {
    let mut practice = shaped();
    practice.roles = vec![role("doer", &["write text", "write text"])];
    assert!(practice.check().is_err());
}

#[test]
fn prac_role_a_capability_over_the_largest_size_is_refused() {
    let mut practice = shaped();
    practice.roles = vec![PracticeRole {
        name: String::from("doer"),
        capabilities: vec!["c".repeat(CAPABILITY_BYTES + 1)],
    }];
    assert!(practice.check().is_err());
}

#[test]
fn prac_template_a_template_with_its_version_is_taken() {
    let mut practice = shaped();
    practice.templates = vec![PracticeTemplate {
        id: String::from("coder"),
        version: 1,
    }];
    assert_eq!(practice.check(), Ok(()));
}

#[test]
fn prac_template_two_templates_with_one_id_are_refused() {
    let mut practice = shaped();
    let one = PracticeTemplate {
        id: String::from("coder"),
        version: 1,
    };
    practice.templates = vec![one.clone(), one];
    assert!(practice.check().is_err());
}

#[test]
fn prac_template_a_version_of_zero_is_refused() {
    let mut practice = shaped();
    practice.templates = vec![PracticeTemplate {
        id: String::from("coder"),
        version: 0,
    }];
    assert!(practice.check().is_err());
}

#[test]
fn prac_resource_each_kind_comes_once() {
    let mut practice = shaped();
    practice.resources = vec![RequiredResource {
        kind: RequiredKind::Folder,
        gate: true,
    }];
    assert_eq!(practice.check(), Ok(()));
    practice.resources = vec![
        RequiredResource {
            kind: RequiredKind::Mailbox,
            gate: false,
        },
        RequiredResource {
            kind: RequiredKind::Mailbox,
            gate: false,
        },
    ];
    assert!(practice.check().is_err());
}

#[test]
fn prac_resource_a_mailbox_or_a_budget_requires_no_gate() {
    let mut practice = shaped();
    [RequiredKind::Mailbox, RequiredKind::Budget]
        .into_iter()
        .for_each(|kind| {
            practice.resources = vec![RequiredResource { kind, gate: true }];
            assert!(practice.check().is_err(), "{kind:?}");
        });
}

#[test]
fn prac_policy_a_rule_with_a_slug_and_text_is_taken() {
    let mut practice = shaped();
    practice.policy = vec![PolicyRule {
        id: String::from("merge-is-the-persons"),
        text: String::from("a merge is the person's"),
    }];
    assert_eq!(practice.check(), Ok(()));
}

#[test]
fn prac_policy_two_rules_with_one_id_are_refused() {
    let mut practice = shaped();
    let one = PolicyRule {
        id: String::from("rule"),
        text: String::from("a rule"),
    };
    practice.policy = vec![one.clone(), one];
    assert!(practice.check().is_err());
}

#[test]
fn prac_policy_a_rule_with_a_text_over_the_largest_size_is_refused() {
    let mut practice = shaped();
    practice.policy = vec![PolicyRule {
        id: String::from("rule"),
        text: "t".repeat(POLICY_BYTES + 1),
    }];
    assert!(practice.check().is_err());
}

#[test]
fn prac_routine_a_routine_with_a_slug_and_a_name_is_taken() {
    let practice = practice(Routine {
        id: String::from("intake"),
        name: String::from("Intake"),
        steps: Vec::new(),
    });
    assert_eq!(practice.check(), Ok(()));
}

#[test]
fn prac_routine_two_routines_with_one_id_are_refused() {
    let one = Routine {
        id: String::from("intake"),
        name: String::from("Intake"),
        steps: Vec::new(),
    };
    let mut practice = shaped();
    practice.routines = vec![one.clone(), one];
    assert!(practice.check().is_err());
}

#[rstest]
#[case("", "Intake")]
#[case("Intake", "Intake")]
#[case("intake", "")]
fn prac_routine_an_id_or_name_that_does_not_fit_is_refused(#[case] id: &str, #[case] name: &str) {
    let mut practice = shaped();
    practice.routines = vec![Routine {
        id: id.to_owned(),
        name: name.to_owned(),
        steps: Vec::new(),
    }];
    assert!(practice.check().is_err());
}

#[test]
fn prac_step_two_steps_with_one_name_are_refused() {
    let practice = unchecked(Routine {
        id: String::from("one"),
        name: String::from("One"),
        steps: vec![
            step("work", "none", Vec::new()),
            step("work", "none", Vec::new()),
        ],
    });
    assert!(practice.check().is_err());
}

#[test]
fn prac_step_a_doer_role_the_practice_does_not_name_is_refused() {
    let mut one = step("work", "none", Vec::new());
    one.doer = StepDoer::Role(String::from("missing"));
    let practice = unchecked(Routine {
        id: String::from("one"),
        name: String::from("One"),
        steps: vec![one],
    });
    assert!(practice.check().is_err());
}

#[test]
fn prac_step_evidence_over_the_largest_size_is_refused() {
    let one = step("work", "gate", vec!["e".repeat(EVIDENCE_BYTES + 1)]);
    let practice = unchecked(Routine {
        id: String::from("one"),
        name: String::from("One"),
        steps: vec![one],
    });
    assert!(practice.check().is_err());
}

#[test]
fn prac_order_a_step_that_waits_on_a_later_step_is_refused_by_name() {
    let mut first = step("first", "none", Vec::new());
    first.waits = Some(String::from("second"));
    let second = step("second", "none", Vec::new());
    let practice = unchecked(Routine {
        id: String::from("order"),
        name: String::from("Order"),
        steps: vec![first, second],
    });
    refused_by_name(&practice, "order", "first");
}
