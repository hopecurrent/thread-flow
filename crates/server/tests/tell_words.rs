// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The words of the `tell` tool: a model called
//! `tell` with `to: "user"` to answer the person, and the run waited for the
//! person's yes. The tool's definition says it reaches other people only, and
//! the rules every run starts with say the same, so a model reads both.

use thread_flow_ports::host::Tool;
use thread_flow_server::inner::steps;
use thread_flow_service::context::RULES;

fn tell() -> thread_flow_inference::ToolDef {
    steps::defs(&[Tool::Tell])
        .into_iter()
        .next()
        .expect("one definition")
}

#[test]
fn tell_words_the_description_says_it_reaches_other_people_only() {
    let purpose = tell().purpose;
    assert!(
        purpose.contains("another person") || purpose.contains("other people"),
        "the description names who it reaches: {purpose}"
    );
    assert!(
        purpose.contains("only"),
        "the description says it reaches other people only: {purpose}"
    );
    assert!(
        purpose.contains("never answers the person"),
        "the description says it is not how to answer: {purpose}"
    );
}

#[test]
fn tell_words_the_to_argument_says_another_person() {
    let said = tell().arguments["properties"]["to"]["description"]
        .as_str()
        .expect("a description of to")
        .to_owned();
    assert!(said.contains("Another person"), "{said}");
    assert!(said.contains("never the person you work for"), "{said}");
}

#[test]
fn tell_words_the_rules_say_the_same() {
    let line = RULES
        .lines()
        .find(|line| line.starts_with("- tell "))
        .expect("a rule for tell");
    assert!(line.contains("other people only"), "{line}");
    assert!(
        line.contains("never answers the person you work for"),
        "{line}"
    );
    assert!(line.contains("end your turn"), "{line}");
}
