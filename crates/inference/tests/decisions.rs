// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The decisions adapter (`src/wire/decisions.rs`): typed questions asked of a
//! decision model, and the answers read back with their probabilities.

mod common;

use common::{PROFILE, call, contract};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use thread_flow_inference::profiles::{OPENROUTER, OPENROUTER_DECISIONS};
use thread_flow_inference::{
    Adapters, Answer, Call, Failed, Model, Preferences, Profile, Providers, Question, QuestionKind,
    Recorded, Shape, Stop,
};

const ANSWER: &str = include_str!("recordings/openrouter-decisions.json");

fn decisions() -> Profile {
    let mut profile = Profile::from_json(OPENROUTER_DECISIONS).expect("a profile");
    profile.name = String::from(PROFILE);
    profile
}

fn answering(status: u16, body: &str) -> (Arc<Recorded>, Adapters) {
    let wire = Arc::new(Recorded::answering(status, body));
    let chat = Adapters::new(wire.clone(), vec![decisions()], BTreeMap::new());
    (wire, chat)
}

/// The body a typed call carrying `preferences` sends to `profile`.
fn body_with(profile: Profile, preferences: Preferences) -> Value {
    let wire = Arc::new(Recorded::answering(200, ANSWER));
    let chat = Adapters::new(wire.clone(), vec![profile], BTreeMap::new());
    let mut asking = typed();
    asking.preferences = preferences;
    futures::executor::block_on(chat.call(asking, Stop::new())).expect("an answer");
    serde_json::from_str(&wire.sent()[0].body).expect("json")
}

/// The body asks for no provider, so the host is left to serve as it does.
fn assert_no_provider(body: &Value) {
    assert!(
        body.get("provider").is_none(),
        "the body asks for no provider: {body}"
    );
}

fn typed() -> Call {
    let mut asking = call();
    asking.shape = Shape::Typed {
        questions: vec![
            Question {
                name: String::from("has_enough"),
                kind: QuestionKind::Noul,
                instructions: String::from("Is the brief enough to start?"),
                criteria: None,
            },
            Question {
                name: String::from("doer"),
                kind: QuestionKind::Choice,
                instructions: String::from("Who does this work?"),
                criteria: Some(json!({"person": "the person", "ada": "the character Ada"})),
            },
        ],
    };
    asking
}

/// Every adapter passes the crate's one contract suite (`INF-contract`).
#[test]
fn the_decisions_adapter_keeps_the_contract_every_adapter_keeps() {
    contract(
        &Adapters::new(
            Arc::new(Recorded::answering(200, ANSWER)),
            vec![decisions()],
            BTreeMap::new(),
        ),
        typed(),
    );
}

#[test]
fn the_request_goes_to_the_alpha_decisions_with_the_state_and_the_questions() {
    let (wire, chat) = answering(200, ANSWER);
    futures::executor::block_on(chat.call(typed(), Stop::new())).expect("an answer");
    let sent = &wire.sent()[0];
    assert_eq!(sent.url, "https://openrouter.ai/api/alpha/decisions");
    let body: Value = serde_json::from_str(&sent.body).expect("json");
    assert_eq!(body["state"], json!("say one word"));
    assert_eq!(body["questions"]["has_enough"]["type"], json!("noul"));
    assert_eq!(body["questions"]["doer"]["type"], json!("choice"));
    assert_eq!(
        body["questions"]["doer"]["criteria"]["ada"],
        json!("the character Ada")
    );
}

/// The crate decides no policy: ZDR arrives as a field of the call (`INF-nopolicy`).
#[test]
fn zdr_on_a_typed_call_goes_out_in_the_body_as_the_provider_preferences() {
    let body = body_with(
        decisions(),
        Preferences {
            only: vec![String::from("cloudflare")],
            first: vec![String::from("cloudflare"), String::from("baseten")],
            zdr: true,
            ..Preferences::default()
        },
    );
    assert_eq!(body["provider"]["only"], json!(["cloudflare"]));
    assert_eq!(body["provider"]["zdr"], json!(true));
    assert_eq!(body["provider"]["order"], json!(["cloudflare", "baseten"]));
}

/// The crate adds no policy of its own: no preferences in the call means none sent
/// (`INF-nopolicy`).
#[test]
fn a_typed_call_that_asks_for_no_preferences_sends_no_provider() {
    assert_no_provider(&body_with(decisions(), Preferences::default()));
}

#[test]
fn a_decisions_profile_that_takes_no_preferences_is_asked_for_none() {
    let mut refusing = decisions();
    refusing.quirks.preferences = false;
    let asking = Preferences {
        zdr: true,
        ..Preferences::default()
    };
    assert_no_provider(&body_with(refusing, asking));
}

/// A typed question comes back with each answer and its probability (`INF-typed`).
#[test]
fn the_answers_come_back_typed_with_their_probabilities() {
    let (_wire, chat) = answering(200, ANSWER);
    let got = futures::executor::block_on(chat.call(typed(), Stop::new())).expect("an answer");
    let typed = got.typed.expect("typed answers");
    assert_eq!(
        typed["has_enough"],
        Answer {
            noul: Some(0.91),
            confidence: Some(0.91),
            ..Answer::default()
        }
    );
    assert_eq!(typed["doer"].choice.as_deref(), Some("person"));
    assert_eq!(typed["doer"].probabilities["ada"], 0.28);
    assert_eq!(typed["size"].score, Some(0.4));
    assert_eq!(got.usage.input, 475);
    assert_eq!(got.usage.cost, Some(0.0000095));
    assert_eq!(got.usage.provider.as_deref(), Some("Cloudflare"));
    assert!(got.text.is_none(), "a decision speaks no prose");
}

/// A host that answers one wire refuses a call of another with words (`INF-typed`).
#[test]
fn a_typed_call_asked_of_a_chat_host_is_refused_with_words() {
    let wire = Arc::new(Recorded::answering(200, ANSWER));
    let chat = Adapters::new(
        wire,
        vec![Profile::from_json(OPENROUTER).expect("a profile")],
        BTreeMap::new(),
    );
    let mut asking = typed();
    asking.model = Model {
        profile: String::from("openrouter"),
        model: String::from("small"),
    };
    let got = futures::executor::block_on(chat.call(asking, Stop::new()));
    assert!(matches!(got, Err(Failed::Refused(_))));
}

#[test]
fn a_words_call_asked_of_a_decisions_host_is_refused_with_words() {
    let (_wire, chat) = answering(200, ANSWER);
    let got = futures::executor::block_on(chat.call(call(), Stop::new()));
    assert!(matches!(got, Err(Failed::Refused(_))));
}

#[test]
fn an_answer_of_a_kind_this_crate_does_not_know_is_refused() {
    let body =
        json!({"answers": {"x": {"type": "box", "box": [1, 2, 3, 4]}}, "usage": {}}).to_string();
    let (_wire, chat) = answering(200, &body);
    let got = futures::executor::block_on(chat.call(typed(), Stop::new()));
    assert!(matches!(got, Err(Failed::Refused(_))));
}

#[test]
fn a_reply_with_no_answers_is_refused() {
    let (_wire, chat) = answering(200, "{}");
    let got = futures::executor::block_on(chat.call(typed(), Stop::new()));
    assert!(matches!(got, Err(Failed::Refused(_))));
}

#[test]
fn a_decisions_host_that_refuses_answers_with_its_reason() {
    let (_wire, chat) = answering(402, "pay us");
    let got = futures::executor::block_on(chat.call(typed(), Stop::new()));
    assert!(matches!(got, Err(Failed::Quota(_))));
}
