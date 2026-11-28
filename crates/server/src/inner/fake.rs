// SPDX-License-Identifier: LicenseRef-Proprietary
//! The fake for the inner loop's port: it follows a script with no library
//! behind it, and keeps every line of the port's contract ([`super`]), which
//! the contract suite holds for it and for rig alike.

use super::{Edges, Loop, LoopRequest, Ran, Stop};
use futures::future::BoxFuture;
use serde_json::{Value, json};
use std::sync::Arc;
use thread_flow_ports::host::{Ending, Outcome, Question, Tool};

/// One turn of a script: what a model does between the core's questions.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The model asks for a tool.
    Tool {
        /// The tool's name.
        name: String,
        /// Its arguments.
        args: Value,
    },
    /// The model answers with text, and the run ends.
    Text {
        /// The text.
        text: String,
    },
}

/// A fake loop over `steps` for each run.
#[derive(Clone, Debug, Default)]
pub struct FakeLoop {
    steps: Arc<Vec<Step>>,
}

impl FakeLoop {
    /// A fake that follows `steps`.
    #[must_use]
    pub fn new(steps: Vec<Step>) -> FakeLoop {
        FakeLoop {
            steps: Arc::new(steps),
        }
    }
}

impl Loop for FakeLoop {
    fn run(
        &self,
        request: LoopRequest,
        edges: Arc<dyn Edges>,
        stop: Stop,
    ) -> BoxFuture<'static, Ran> {
        let steps = Arc::clone(&self.steps);
        Box::pin(async move {
            let ending = run(&request, &steps, edges.as_ref(), &stop)
                .await
                .unwrap_or_else(|text| Ending::Failed { text });
            Ran {
                ending,
                spent_ms: 0,
            }
        })
    }
}

fn keep(edges: &dyn Edges, kept: &mut u64, role: &str, content: Value) -> Result<Value, String> {
    *kept += 1;
    let message = json!({ "role": role, "content": content });
    edges.entry(json!({ "type": "message", "id": format!("m{kept}"), "message": message }))?;
    Ok(message)
}

async fn run(
    request: &LoopRequest,
    steps: &[Step],
    edges: &dyn Edges,
    stop: &Stop,
) -> Result<Ending, String> {
    if stop.is_stopped() {
        return Ok(Ending::Stopped);
    }
    let mut kept = 0;
    let mut messages = vec![keep(edges, &mut kept, "user", json!(request.prompt))?];
    for step in steps {
        edges.context(messages.clone()).await?;
        if stop.is_stopped() {
            return Ok(Ending::Stopped);
        }
        match step {
            Step::Text { text } => {
                messages.push(keep(edges, &mut kept, "assistant", json!(text))?);
                return Ok(Ending::Done { text: text.clone() });
            }
            Step::Tool { name, args } => {
                let call = json!({ "tool": name, "args": args });
                messages.push(keep(edges, &mut kept, "assistant", call)?);
                let result = call_tool(edges, stop, name, args, &request.tools).await;
                messages.push(keep(edges, &mut kept, "toolResult", json!(result))?);
                if stop.is_stopped() {
                    return Ok(Ending::Stopped);
                }
            }
        }
    }
    Ok(Ending::Failed {
        text: String::from("the script ran out of steps"),
    })
}

/// One tool call: what the model is told, the tool's error included.
async fn call_tool(
    edges: &dyn Edges,
    stop: &Stop,
    name: &str,
    args: &Value,
    tools: &[Tool],
) -> String {
    if !tools
        .iter()
        .any(|tool| super::steps::name_of(*tool) == name)
    {
        return format!("error: no tool named {name}");
    }
    match edges.permit(name, args).await {
        Ok(None) => {}
        Ok(Some(reason)) | Err(reason) => return format!("error: {reason}"),
    }
    if stop.is_stopped() {
        return String::from("error: the run was stopped");
    }
    let text = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    match edges
        .ask(Question::Tell {
            to: text("to"),
            text: text("text"),
        })
        .await
    {
        Ok(Outcome::Done) => String::from("told"),
        Ok(other) => format!("error: {}", super::refusal(&other)),
        Err(why) => format!("error: {why}"),
    }
}
