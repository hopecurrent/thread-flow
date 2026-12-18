// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The `edit` tool on a file whose lines end in a carriage return and a line
//! feed, as git writes a checkout on Windows. A model writes the text to
//! change with line feeds alone, and the change is still made, in the file's
//! own line ends.

#[path = "common/replay.rs"]
mod replay;

use base64::Engine as _;
use futures::future::BoxFuture;
use replay::{text, tool};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use thread_flow_domain::usage::ModelUse;
use thread_flow_ports::host::{Outcome, Question, Tool};
use thread_flow_server::inner::fake::Step;
use thread_flow_server::inner::{Edges, Loop, LoopRequest, Stop};

/// One file that a run reads and writes, and every result the model was
/// given.
struct OneFile {
    content: Mutex<String>,
    results: Mutex<Vec<String>>,
}

impl Edges for OneFile {
    fn context(&self, messages: Vec<Value>) -> BoxFuture<'_, Result<Vec<Value>, String>> {
        Box::pin(async move { Ok(messages) })
    }

    fn permit(&self, _tool: &str, _args: &Value) -> BoxFuture<'_, Result<Option<String>, String>> {
        Box::pin(async { Ok(None) })
    }

    fn ask(&self, question: Question) -> BoxFuture<'_, Result<Outcome, String>> {
        let answer = match question {
            Question::ReadFile { .. } => {
                let content = self.content.lock().expect("the lock").clone();
                Outcome::Bytes {
                    base64: base64::engine::general_purpose::STANDARD.encode(content),
                }
            }
            Question::WriteFile { content, .. } => {
                *self.content.lock().expect("the lock") = content;
                Outcome::Done
            }
            _ => Outcome::Done,
        };
        Box::pin(async move { Ok(answer) })
    }

    fn entry(&self, entry: Value) -> Result<(), String> {
        let results = entry["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|_| entry["message"]["role"] == "toolResult")
            .filter_map(|part| part["text"].as_str().map(str::to_owned));
        self.results.lock().expect("the lock").extend(results);
        Ok(())
    }

    fn used(&self, _used: ModelUse) -> Result<(), String> {
        Ok(())
    }
}

/// The file after a run that asks `edit` once with `old` and `new`, and the
/// tool's answer.
fn edited(content: &str, old: &str, new: &str) -> (String, String) {
    let steps: Vec<Step> = vec![
        tool("edit", json!({"path": "stats.py", "old": old, "new": new})),
        text("done"),
    ];
    let inner = replay::loop_for(&steps);
    let file = Arc::new(OneFile {
        content: Mutex::new(content.to_owned()),
        results: Mutex::new(Vec::new()),
    });
    let request = LoopRequest {
        run: String::from("card-0"),
        cwd: PathBuf::from("/work"),
        system: String::from("You are a test."),
        prompt: String::from("fix it"),
        model: replay::model(),
        tools: vec![Tool::Edit],
        entries: Vec::new(),
    };
    let edges: Arc<dyn Edges> = Arc::clone(&file) as Arc<dyn Edges>;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
        .block_on(inner.run(request, edges, Stop::new()));
    let after = file.content.lock().expect("the lock").clone();
    let said = file.results.lock().expect("the lock").join("\n");
    (after, said)
}

const CRLF: &str =
    "def mean(values):\r\n    total = sum(values)\r\n    return total / len(values) + 1\r\n";

#[test]
fn an_edit_over_two_lines_changes_a_file_whose_lines_end_in_crlf() {
    let (after, said) = edited(
        CRLF,
        "    total = sum(values)\n    return total / len(values) + 1",
        "    total = sum(values)\n    return total / len(values)",
    );
    assert_eq!(
        after, "def mean(values):\r\n    total = sum(values)\r\n    return total / len(values)\r\n",
        "{said}"
    );
    assert!(said.contains("changed"), "{said}");
}

#[test]
fn an_edit_whose_text_matches_as_written_is_made_as_written() {
    let (after, _) = edited(CRLF, "+ 1\r\n", "\r\n");
    assert_eq!(
        after,
        "def mean(values):\r\n    total = sum(values)\r\n    return total / len(values) \r\n"
    );
}

#[test]
fn an_edit_whose_text_is_not_there_in_any_line_ends_changes_nothing() {
    let (after, said) = edited(CRLF, "return 0\nreturn 1", "return 2");
    assert_eq!(after, CRLF);
    assert!(said.contains("not in the file"), "{said}");
}
