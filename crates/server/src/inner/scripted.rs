// SPDX-License-Identifier: LicenseRef-Proprietary
//! A host that answers from a script of [`Step`]s, so the loop's tests never
//! reach a network and need no key (`inner.rs`, line 8).

use super::fake::Step;
use futures::future::BoxFuture;
use serde_json::Value;
use std::sync::{Mutex, MutexGuard, PoisonError};
use thread_flow_inference::{Call, Ending, Failed, Providers, Role, Stop, ToolCall, Turn, Usage};

/// A host that plays `steps`, one turn for each request, and logs the calls
/// it got.
#[derive(Debug, Default)]
pub struct Scripted {
    steps: Mutex<Vec<Step>>,
    calls: Mutex<Vec<Call>>,
}

impl Scripted {
    /// A host that plays `steps`.
    #[must_use]
    pub fn new(steps: Vec<Step>) -> Scripted {
        Scripted {
            steps: Mutex::new(steps),
            calls: Mutex::new(Vec::new()),
        }
    }

    /// Every call the host got, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        hold(&self.calls).clone()
    }
}

impl Providers for Scripted {
    fn call(&self, call: Call, stop: Stop) -> BoxFuture<'_, Result<Turn, Failed>> {
        hold(&self.calls).push(call);
        let next = hold(&self.steps).first().cloned();
        if let Some(step) = next.as_ref() {
            hold(&self.steps).remove(0);
            let _ = step;
        }
        let Some(next) = next else {
            return Box::pin(async {
                Err(Failed::Fatal(String::from(
                    "the host had no answer left in its script",
                )))
            });
        };
        let turn = match next {
            Step::Text { text } => Ok(Turn {
                text: Some(text),
                thought: None,
                tool_calls: Vec::new(),
                json: None,
                typed: None,
                usage: Usage::default(),
                ended: Ending::Stop,
            }),
            Step::Tool { name, args } => Ok(Turn {
                text: None,
                thought: None,
                tool_calls: vec![ToolCall {
                    id: String::from("call_1"),
                    name,
                    arguments: args,
                }],
                json: None,
                typed: None,
                usage: Usage::default(),
                ended: Ending::Tool,
            }),
        };
        Box::pin(async move {
            if stop.is_stopped() {
                return Err(Failed::Retryable(String::from("the call was stopped")));
            }
            turn
        })
    }
}

/// A call's arguments, as JSON, for a test that reads one.
#[must_use]
pub fn args(value: &Value) -> Value {
    value.clone()
}

/// The roles a call carried, in order.
#[must_use]
pub fn roles(call: &Call) -> Vec<Role> {
    call.messages.iter().map(|message| message.role).collect()
}

/// The lock, with a panic inside another holder taken as no fault.
fn hold<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}
