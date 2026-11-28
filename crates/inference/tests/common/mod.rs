// SPDX-License-Identifier: LicenseRef-Proprietary
//! The contract every adapter keeps (`src/port.rs`), and the fixtures it
//! needs. The fake and each wire adapter pass the same lines.
#![allow(
    dead_code,
    reason = "a test file uses the fixtures it needs, and not the others"
)]

use thread_flow_inference::{
    Call, Ending, Failed, Message, Model, Preferences, Providers, Role, Sampling, Shape, Stop,
    Turn, Usage,
};

/// The profile name every fixture uses; each adapter builds a profile by it.
pub const PROFILE: &str = "test";

/// One call, plain and small.
pub fn call() -> Call {
    Call {
        model: Model {
            profile: String::from(PROFILE),
            model: String::from("small"),
        },
        messages: vec![Message::text(Role::Person, "say one word")],
        tools: Vec::new(),
        shape: Shape::Text,
        sampling: Sampling::default(),
        preferences: Preferences::default(),
    }
}

/// One turn, saying `text`.
pub fn turn(text: &str) -> Turn {
    Turn {
        text: Some(String::from(text)),
        thought: None,
        tool_calls: Vec::new(),
        json: None,
        typed: None,
        usage: Usage {
            input: 7,
            cached_input: 0,
            output: 3,
            reasoning: 0,
            cost: Some(0.0001),
            provider: Some(String::from("test")),
            tier: None,
        },
        ended: Ending::Stop,
    }
}

/// The lines every adapter holds, for a call of `asking`'s shape. `providers`
/// must reach [`PROFILE`].
pub fn contract(providers: &dyn Providers, asking: Call) {
    let got = futures::executor::block_on(providers.call(asking.clone(), Stop::new()));
    let answered =
        got.unwrap_or_else(|why| panic!("a call the adapter can answer failed: {why:?}"));
    assert_eq!(answered.ended, Ending::Stop, "the turn says how it ended");
    assert!(answered.usage.input > 0, "the turn carries the usage");

    let stop = Stop::new();
    stop.stop();
    let stopped = futures::executor::block_on(providers.call(asking, stop));
    let why = stopped.expect_err("a stopped call answers no turn");
    assert!(
        why.again_may_answer(),
        "a stopped call names a reason worth trying again"
    );

    let reasons = [
        (Failed::Retryable(String::from("busy")), true),
        (Failed::Quota(String::from("spent")), false),
        (Failed::ContextTooLarge(String::from("long")), false),
        (Failed::Refused(String::from("no")), false),
        (Failed::Fatal(String::from("ours")), false),
    ];
    for (why, again) in reasons {
        assert_eq!(why.again_may_answer(), again, "{why:?}");
        assert!(!why.why().is_empty(), "{why:?} names no words");
    }
}
