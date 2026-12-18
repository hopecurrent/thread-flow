// SPDX-License-Identifier: LicenseRef-Proprietary
//! Edges a loop's test hands in: they allow everything, answer each context
//! as it came, and keep what the loop told them beside the messages.

use futures::future::BoxFuture;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;
use thread_flow_domain::usage::ModelUse;
use thread_flow_ports::host::{Model, Outcome, Question, Tool};
use thread_flow_server::inner::{Edges, Granted, LoopRequest};

/// Edges that keep the room each context question stated and each telling of
/// the words so far.
#[derive(Default)]
pub struct Kept {
    rooms: Mutex<Vec<Option<u64>>>,
    partials: Mutex<Vec<String>>,
}

impl Kept {
    /// The room each context question stated, in order.
    #[allow(
        dead_code,
        reason = "not every test that shares this module reads the rooms"
    )]
    pub fn rooms(&self) -> Vec<Option<u64>> {
        self.rooms.lock().expect("the lock").clone()
    }

    /// The words so far, at each telling, in order.
    #[allow(
        dead_code,
        reason = "not every test that shares this module reads the words"
    )]
    pub fn partials(&self) -> Vec<String> {
        self.partials.lock().expect("the lock").clone()
    }
}

impl Edges for Kept {
    fn context(&self, messages: Vec<Value>) -> BoxFuture<'_, Result<Vec<Value>, String>> {
        Box::pin(async move { Ok(messages) })
    }

    fn request(
        &self,
        messages: Vec<Value>,
        room: Option<u64>,
    ) -> BoxFuture<'_, Result<Granted, String>> {
        self.rooms.lock().expect("the lock").push(room);
        Box::pin(async move { Ok(Granted::context(messages)) })
    }

    fn permit(&self, _tool: &str, _args: &Value) -> BoxFuture<'_, Result<Option<String>, String>> {
        Box::pin(async { Ok(None) })
    }

    fn ask(&self, _question: Question) -> BoxFuture<'_, Result<Outcome, String>> {
        Box::pin(async { Ok(Outcome::Done) })
    }

    fn entry(&self, _entry: Value) -> Result<(), String> {
        Ok(())
    }

    fn partial(&self, text: &str) -> Result<(), String> {
        self.partials
            .lock()
            .expect("the lock")
            .push(text.to_owned());
        Ok(())
    }

    fn used(&self, _used: ModelUse) -> Result<(), String> {
        Ok(())
    }
}

/// One run's request over `model`: short instructions, one tool.
pub fn request(model: Model) -> LoopRequest {
    LoopRequest {
        run: String::from("card-0"),
        cwd: PathBuf::from("/work"),
        system: String::from("You are a test."),
        prompt: String::from("hi"),
        model,
        tools: vec![Tool::Read],
        entries: Vec::new(),
    }
}
