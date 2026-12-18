// SPDX-License-Identifier: LicenseRef-Proprietary
//! The tools a run is given, and what one call of each asks the core. Every
//! step on the device is a question to the core, which checks it and answers
//! it (`inner.rs`, line 8 of the contract); a card's scripts run only through
//! `run`, in thread-flow's runner.

use super::{Edges, refusal};
use crate::weave_check::StolSaid;
use serde_json::{Value, json};
use std::path::{Component, Path, PathBuf};
use thread_flow_inference::ToolDef;
use thread_flow_ports::host::{Outcome, Question, Tool};
use thread_flow_service::permissions::CHECKED_BY;

/// The name the model and the core's check know a tool by.
#[must_use]
pub fn name_of(tool: Tool) -> &'static str {
    tool.name()
}

/// The tool a name stands for.
#[must_use]
pub fn tool_of(name: &str) -> Option<Tool> {
    Tool::named(name)
}

/// `path` taken from `cwd`, with every `.` and `..` folded by its text alone:
/// the core finds the real place, links and all.
#[must_use]
pub fn place(cwd: &Path, path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in cwd.join(path).components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The definitions of `tools`, as the model reads them.
#[must_use]
pub fn defs(tools: &[Tool]) -> Vec<ToolDef> {
    tools
        .iter()
        .map(|tool| ToolDef {
            name: name_of(*tool).to_owned(),
            purpose: purpose(*tool).to_owned(),
            arguments: schema(*tool),
        })
        .collect()
}

/// What a tool is for, in words the model reads.
fn purpose(tool: Tool) -> &'static str {
    match tool {
        Tool::Read => "Read a file in the working folder.",
        Tool::Edit => "Change part of a file: the first text that matches becomes the new text.",
        Tool::Write => "Write a file, in place of what it held.",
        Tool::Email => {
            "Reply in the email thread this card came from. Give the recipients, the subject, and \
             the body. The person decides whether it is sent."
        }
        Tool::Ls => "List a folder in the working folder.",
        Tool::Find => "Find files by a glob pattern.",
        Tool::Grep => "Search the files' text for a pattern.",
        Tool::Run => "Run one of the card's local scripts, in its scratch area.",
        Tool::Draft => {
            "Set what the draft holds: its title, its brief, its needs, the cards it uses, and \
             the weave it goes through first."
        }
        Tool::Parts => {
            "Suggest the parts this card breaks into, so several can run at once: each part's \
             work, its doer, the paths it claims, and the parts it waits for."
        }
        Tool::Ask => "Ask the person one question, and end this turn.",
        Tool::Ready => "Say the draft has enough to go on, and end this turn.",
        Tool::Propose => {
            "Propose cards for the person to agree. Each says its work, its brief, its needs, \
             and the evidence a person can open: a file path with its lines, a requirement or \
             decision id, or a command with the digest of its output. The run fills in the \
             revision it read."
        }
        Tool::AddWeave => {
            "Propose that a weave be added to Thread Flow, which runs it. Give its name, its              file in the working folder, its port or none for any free port, and each thing it              needs to reach: a program, a network address, or a setting's name, with where that              is stated: in the weave, in its threading, or by you alone. The person sees the              list and says yes or no; nothing is added before a yes."
        }
        Tool::Weaves => {
            "List the weaves Thread Flow knows, one to a line: its id, its name, its address, \
             whether Thread Flow runs it, and whether it started or why it did not."
        }
        Tool::LookUp => {
            "Look something up in Thread Flow's own guides and glossary: what Thread Flow,              cards, characters, weaves and weavecode are, and how to use them. Give the              question or a few words to look for. Answers up to three passages, each with              where it is from."
        }
    }
}

/// A tool's arguments, as the model writes them.
fn schema(tool: Tool) -> Value {
    let path = json!({"type": "string", "description": "A path in the working folder."});
    match tool {
        Tool::Read => json!({"type": "object", "properties": {"path": path}, "required": ["path"]}),
        Tool::Write => json!({"type": "object",
            "properties": {"path": path, "content": {"type": "string", "description": "The whole file."}},
            "required": ["path", "content"]}),
        Tool::Edit => json!({"type": "object",
            "properties": {"path": path,
                           "old": {"type": "string", "description": "The text to find."},
                           "new": {"type": "string", "description": "The text to put in its place."}},
            "required": ["path", "old", "new"]}),
        Tool::Ls => json!({"type": "object", "properties": {"path": path}}),
        Tool::Find => json!({"type": "object",
            "properties": {"pattern": {"type": "string", "description": "A glob, such as '*.rs'."}, "path": path},
            "required": ["pattern"]}),
        Tool::Grep => json!({"type": "object",
            "properties": {"pattern": {"type": "string", "description": "A regular expression, or text with literal."},
                           "path": path,
                           "literal": {"type": "boolean", "description": "Read the pattern as text."}},
            "required": ["pattern"]}),
        Tool::Run => json!({"type": "object",
            "properties": {"name": {"type": "string", "description": "One of the card's local scripts."}},
            "required": ["name"]}),
        Tool::Email => json!({
            "type": "object",
            "properties": {
                "to": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The recipients' email addresses."
                },
                "subject": { "type": "string", "description": "The subject line." },
                "body": { "type": "string", "description": "The body of the reply." }
            },
            "required": ["to", "subject", "body"]
        }),
        Tool::Draft => json!({"type": "object",
            "properties": {"title": {"type": "string"},
                           "brief": {"type": "string"},
                           "needs": {"type": "array", "items": {"type": "string"}},
                           "uses": {"type": "array", "items": {"type": "integer"}},
                           "weave": {"type": "string",
                                     "description": "The id of the weave the card goes through before its doer starts, from the list in your instructions, or 'none'."}}}),
        Tool::Ask => json!({"type": "object",
            "properties": {"question": {"type": "string"}}, "required": ["question"]}),
        Tool::Parts => json!({
            "type": "object",
            "properties": {"parts": {"type": "array", "items": {
                "type": "object",
                "properties": {
                    "what": {"type": "string", "description": "The part's work, a short title."},
                    "brief": {"type": "string", "description": "The intent and what done looks like, for this part."},
                    "needs": {"type": "array", "items": {"type": "string"}},
                    "doer": {"type": "string", "description": "The name of the doer this part wants."},
                    "claims": {"type": "array", "items": {"type": "string"},
                               "description": "The paths this part will touch, relative to the working folder."},
                    "waits_on": {"type": "array", "items": {"type": "integer", "minimum": 0},
                                 "description": "The places in this list of the parts this one waits on."}
                },
                "required": ["what"]
            }}},
            "required": ["parts"]
        }),
        Tool::Ready | Tool::Weaves => json!({"type": "object", "properties": {}}),
        Tool::LookUp => json!({"type": "object",
            "properties": {"query": {"type": "string",
                                     "description": "The question, or the words to look for."}},
            "required": ["query"]}),
        Tool::Propose => json!({
            "type": "object",
            "properties": {"cards": {"type": "array", "items": {
                "type": "object",
                "properties": {
                    "what": {"type": "string", "description": "The work, a short title."},
                    "brief": {"type": "string", "description": "The intent, what done looks like, and what the doer gets."},
                    "needs": {"type": "array", "items": {"type": "string"}},
                    "evidence": {"type": "string",
                                 "description": "A file path and lines, a requirement or decision id, or a command and output digest."}
                },
                "required": ["what", "evidence"]
            }}},
            "required": ["cards"]
        }),
        Tool::AddWeave => json!({
            "type": "object",
            "properties": {
                "name": {"type": "string", "description": "The name a person reads."},
                "file": {"type": "string", "description": "The weave's `.stol.json` file, a path in the working folder."},
                "port": {"type": "integer", "minimum": 1, "maximum": 65535,
                         "description": "The port it runs at; leave it out for any free port."},
                "needs": {"type": "array", "items": {
                    "type": "object",
                    "properties": {
                        "what": {"type": "string", "description": "A program, a network address, or a setting's name."},
                        "said_in": {"type": "string", "enum": ["weave", "threading", "character"],
                                    "description": "Where it is stated; 'character' when only you say so."}
                    },
                    "required": ["what", "said_in"]
                }}
            },
            "required": ["name", "file", "needs"]
        }),
    }
}

/// What one tool call gives back to the model, an error said as one.
pub async fn call(edges: &dyn Edges, cwd: &Path, name: &str, args: &Value) -> (String, bool) {
    let text = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let at = |key: &str| {
        let path = text(key);
        let place = place(cwd, Path::new(if path.is_empty() { "." } else { &path }));
        place.display().to_string()
    };
    let question = match name {
        "read" => Question::ReadFile { path: at("path") },
        "write" => Question::WriteFile {
            path: at("path"),
            content: text("content"),
        },
        "ls" => Question::ListDir { path: at("path") },
        "find" => Question::Glob {
            pattern: text("pattern"),
            path: at("path"),
        },
        "grep" => Question::Search {
            pattern: text("pattern"),
            path: at("path"),
            glob: None,
            ignore_case: false,
            literal: args
                .get("literal")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        },
        "run" => Question::RunScript { name: text("name") },
        "email" => Question::Email {
            to: args
                .get("to")
                .and_then(Value::as_array)
                .map(|to| {
                    to.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            subject: text("subject"),
            body: text("body"),
        },
        "draft" => {
            let needs = match needs(args) {
                Ok(needs) => needs,
                Err(why) => return (why, true),
            };
            let uses = match uses(args) {
                Ok(uses) => uses,
                Err(why) => return (why, true),
            };
            Question::Draft {
                title: args
                    .get("title")
                    .and_then(Value::as_str)
                    .filter(|title| !title.is_empty())
                    .map(str::to_owned),
                brief: args.get("brief").and_then(Value::as_str).map(str::to_owned),
                needs,
                uses,
                weave: args
                    .get("weave")
                    .and_then(Value::as_str)
                    .filter(|weave| !weave.is_empty())
                    .map(str::to_owned),
            }
        }
        "ask" => {
            let Some(question) = args.get("question").and_then(Value::as_str) else {
                return (String::from("error: the question is empty"), true);
            };
            Question::AskPerson {
                question: question.to_owned(),
            }
        }
        "parts" => {
            let Some(list) = args.get("parts").and_then(Value::as_array) else {
                return (String::from("error: give the parts as an array"), true);
            };
            let mut parts = Vec::with_capacity(list.len());
            for one in list {
                let Some(what) = one.get("what").and_then(Value::as_str) else {
                    return (String::from("error: a part needs its work"), true);
                };
                let strings = |key: &str| -> Vec<String> {
                    one.get(key)
                        .and_then(Value::as_array)
                        .map(|all| {
                            all.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default()
                };
                parts.push(thread_flow_ports::PartDraft {
                    what: what.to_owned(),
                    brief: one
                        .get("brief")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    needs: strings("needs"),
                    doer: one.get("doer").and_then(Value::as_str).map(str::to_owned),
                    claims: strings("claims"),
                    waits_on: one
                        .get("waits_on")
                        .and_then(Value::as_array)
                        .map(|all| all.iter().filter_map(Value::as_u64).collect())
                        .unwrap_or_default(),
                    conflict: Vec::new(),
                });
            }
            Question::Parts { parts }
        }
        "ready" => Question::Ready,
        "weaves" => Question::Weaves,
        "look-up" => {
            let query = text("query");
            if query.trim().is_empty() {
                return (
                    String::from("error: give the question or the words to look for"),
                    true,
                );
            }
            Question::LookUp { query }
        }
        "propose" => {
            let Some(list) = args.get("cards").and_then(Value::as_array) else {
                return (String::from("error: give the cards as an array"), true);
            };
            let mut cards = Vec::with_capacity(list.len());
            for one in list {
                let Some(what) = one.get("what").and_then(Value::as_str) else {
                    return (String::from("error: a proposal needs its work"), true);
                };
                let Some(evidence) = one.get("evidence").and_then(Value::as_str) else {
                    return (
                        String::from("error: a proposal needs evidence a person can open"),
                        true,
                    );
                };
                let needs = match needs(one) {
                    Ok(needs) => needs.unwrap_or_default(),
                    Err(why) => return (why, true),
                };
                cards.push(thread_flow_ports::ProposalDraft {
                    what: what.to_owned(),
                    brief: one
                        .get("brief")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    needs,
                    evidence: evidence.to_owned(),
                });
            }
            Question::Propose { cards }
        }
        "add-weave" => match add_weave(args) {
            Ok((port, needs)) => Question::AddWeave {
                name: text("name"),
                file: at("file"),
                port,
                needs,
            },
            Err(why) => return (why, true),
        },
        "edit" => {
            let said = edit(edges, Path::new(&at("path")), &text("old"), &text("new")).await;
            let failed = said.starts_with("error:");
            return (said, failed);
        }
        other => return (format!("error: no tool named {other}"), true),
    };
    answer(edges, name, question).await
}

/// A file's bytes, as the words of a file: the model reads text, and an
/// image or anything else that does not read as text says so.
fn words(base64: &str) -> String {
    use base64::Engine as _;
    match base64::engine::general_purpose::STANDARD.decode(base64) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => String::from("[not text]"),
        },
        Err(_) => String::from("[not text]"),
    }
}

/// One question, and what the model is told of the answer. A tool that
/// changed the card says so in its own words, so the model reads what
/// happened rather than a bare `done`.
async fn answer(edges: &dyn Edges, name: &str, question: Question) -> (String, bool) {
    match edges.ask(question).await {
        Ok(Outcome::Done) => (
            match name {
                "draft" => String::from("The card was updated."),
                "ask" => String::from("The question was put to the person"),
                "parts" => String::from("The parts are suggested."),
                "ready" => String::from("The card maker has enough."),
                "propose" => String::from("The cards are proposed."),
                "add-weave" => String::from("The weave is added."),
                _ => String::from("done"),
            },
            false,
        ),
        Ok(Outcome::Bytes { base64 }) => (words(&base64), false),
        Ok(Outcome::Lines { lines, more }) => {
            let mut said = lines.join("\n");
            if more {
                said.push_str("\n[more were left out]");
            }
            (said, false)
        }
        Ok(Outcome::Ran { code, output }) => match code {
            Some(0) => (output, false),
            Some(code) => (format!("error: the script ended {code}\n{output}"), true),
            None => (format!("error: the script was stopped\n{output}"), true),
        },
        Ok(other) => (refusal(&other), true),
        Err(why) => (format!("error: {why}"), true),
    }
}

/// A change of part of a file: the first match of `old` becomes `new`.
async fn edit(edges: &dyn Edges, path: &Path, old: &str, new: &str) -> String {
    let got = match edges
        .ask(Question::ReadFile {
            path: path.display().to_string(),
        })
        .await
    {
        Ok(Outcome::Bytes { base64 }) => words(&base64),
        Ok(other) => return refusal(&other),
        Err(why) => return format!("error: {why}"),
    };
    let changed = if got.contains(old) {
        got.replacen(old, new, 1)
    } else if let Some((old, new)) = in_crlf(&got, old, new) {
        // A model writes line feeds alone; a file checked out on Windows
        // ends its lines in a carriage return too, and keeps them.
        got.replacen(&old, &new, 1)
    } else {
        return String::from("error: the text to change is not in the file");
    };
    match edges
        .ask(Question::WriteFile {
            path: path.display().to_string(),
            content: changed,
        })
        .await
    {
        Ok(Outcome::Done) => String::from("changed"),
        Ok(other) => refusal(&other),
        Err(why) => format!("error: {why}"),
    }
}

/// `old` and `new` with each line feed after a carriage return, when the file
/// `got` ends its lines so, `old` has line feeds alone, and it is there so.
fn in_crlf(got: &str, old: &str, new: &str) -> Option<(String, String)> {
    if !got.contains("\r\n") || !old.contains('\n') || old.contains('\r') {
        return None;
    }
    let old = old.replace('\n', "\r\n");
    got.contains(&old)
        .then(|| (old, new.replace("\r\n", "\n").replace('\n', "\r\n")))
}

/// The needs a draft call states, when it states any.
fn needs(args: &Value) -> Result<Option<Vec<String>>, String> {
    match args.get("needs") {
        None => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .map(Some)
            .ok_or_else(|| String::from("error: needs must be a list of strings")),
        Some(_) => Err(String::from("error: needs must be a list of strings")),
    }
}

/// An `add-weave` call's arguments as the core is asked them: the program's
/// own check of the weave's file, by the `stol` kept on this device, is
/// written into them, never the model's (`WEAVE-propose-check`).
///
/// # Errors
///
/// Words for the model when the arguments do not fit, or when `stol check`
/// fails, in `stol`'s own words: nothing is then proposed.
pub async fn weave_checked(edges: &dyn Edges, cwd: &Path, args: &Value) -> Result<Value, String> {
    add_weave(args)?;
    let file = args.get("file").and_then(Value::as_str).unwrap_or_default();
    let said = edges.check_weave(cwd, &place(cwd, Path::new(file))).await;
    let mut args = args.clone();
    let Some(all) = args.as_object_mut() else {
        return Err(String::from(
            "error: give the call's arguments as an object",
        ));
    };
    all.remove(CHECKED_BY);
    match said {
        StolSaid::Passed { version } => {
            all.insert(CHECKED_BY.to_owned(), Value::String(version));
        }
        StolSaid::NotKept => {}
        StolSaid::Failed { words } => {
            return Err(format!(
                "error: stol check refused the weave, and nothing was proposed:
{words}"
            ));
        }
    }
    Ok(args)
}

/// The port and the needs an `add-weave` call states (`WEAVE-propose-tool`).
fn add_weave(
    args: &Value,
) -> Result<(Option<u16>, Vec<thread_flow_ports::host::WeaveNeed>), String> {
    use thread_flow_ports::host::{SaidIn, WeaveNeed};
    let port = match args.get("port") {
        None | Some(Value::Null) => None,
        Some(one) => Some(
            one.as_u64()
                .and_then(|port| u16::try_from(port).ok())
                .filter(|port| *port > 0)
                .ok_or_else(|| String::from("error: the port is a whole number from 1 to 65535"))?,
        ),
    };
    let Some(list) = args.get("needs").and_then(Value::as_array) else {
        return Err(String::from("error: give what the weave needs as an array"));
    };
    let needs = list
        .iter()
        .map(|one| {
            let what = one.get("what").and_then(Value::as_str)?;
            let said_in = match one.get("said_in").and_then(Value::as_str)? {
                "weave" => SaidIn::Weave,
                "threading" => SaidIn::Threading,
                "character" => SaidIn::Character,
                _ => return None,
            };
            Some(WeaveNeed {
                what: what.to_owned(),
                said_in,
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| {
            String::from(
                "error: each need is its text and where it is stated: weave, threading, or character",
            )
        })?;
    Ok((port, needs))
}

/// The cards a draft call says it uses, when it says any.
fn uses(args: &Value) -> Result<Option<Vec<u64>>, String> {
    match args.get("uses") {
        None => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_u64())
            .collect::<Option<Vec<_>>>()
            .map(Some)
            .ok_or_else(|| String::from("error: uses must be a list of whole numbers")),
        Some(_) => Err(String::from("error: uses must be a list of whole numbers")),
    }
}
