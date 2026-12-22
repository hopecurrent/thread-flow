// SPDX-License-Identifier: LicenseRef-Proprietary
//! The story of a run, read from a tape: `cargo xtask story TAPE [--json]`.
//! It reads the tape's turns (`crates/server/src/tapes.rs`), names the spine's
//! steps in order (`design/notes/2026-12-21-driving-the-app.md`, section 4),
//! and says where the tape is silent. It names only what the tape holds: the
//! person's words from a `say` intent; the card's title, brief and weave from
//! a `store.append`'s `retitle`/`brief` and a `weave-first-N` setting (or the
//! card view's `first.weave`); readiness from a `make`/`give-to` change or the
//! card view's `state`; the branch from `forge.push`; the landing from
//! `source.land`/`source.discard`; acceptance from a `move` intent with
//! `action: accept`. Two steps cannot be read yet — a weave's start and its
//! record — because a taped session runs no weave (task `A8`), and the story
//! says so rather than inventing them.

use crate::run::Failed;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The usage of `cargo xtask story`.
pub const USAGE: &str = "usage: cargo xtask story TAPE [--json]";

/// The tape's lines, in its folder (`crates/server/src/tapes.rs`).
const TAPE_FILE: &str = "tape.jsonl";

/// The spine's steps, in the order the design-loop story runs them
/// (`design/notes/2026-12-21-driving-the-app.md`, section 4).
const SPINE: [&str; 8] = [
    "said",
    "drafted",
    "ready",
    "weave-started",
    "record-finished",
    "branch",
    "landed",
    "accepted",
];

/// Why the two steps a tape cannot hold are silent: a taped session runs no
/// weave, so no `weave.post` and no `weave.read` ever reaches the tape
/// (task `A8`).
const NO_WEAVE: &str = "the tape cannot say: a taped session runs no weave (task A8)";

/// One step of the story: the spine's name, whether the tape holds it, and
/// what it shows, or why the tape is silent.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    /// The spine's name.
    name: &'static str,
    /// Whether the tape holds the step.
    read: bool,
    /// What the step shows, or why it is silent.
    text: String,
}

/// The evidence a tape holds for the spine, gathered as it is read. Each
/// field is the first evidence the tape gives for its step.
#[derive(Debug, Default)]
struct Evidence {
    /// The person's words, from a `say` intent.
    said: Option<String>,
    /// A draft's title, from a `retitle` change.
    title: Option<String>,
    /// A draft's brief, from a `brief` change.
    brief: Option<String>,
    /// The weave a card goes through first, from a `weave-first-N` setting
    /// or the card view's `first.weave`.
    weave: Option<String>,
    /// The card made ready, from a `make`/`give-to` change or the card
    /// view's `state`.
    ready: Option<String>,
    /// The branch, from `forge.push`.
    branch: Option<String>,
    /// The landing, from `source.land` or `source.discard`.
    landed: Option<String>,
    /// Whether the person accepted, from a `move` intent with `action:
    /// accept`.
    accepted: bool,
}

/// Runs `cargo xtask story`.
pub fn story(args: &[String]) -> Result<(), Failed> {
    let (path, json) = parse(args)?;
    let file = tape_file(&path);
    let text = std::fs::read_to_string(&file)
        .map_err(|err| Failed::new(format!("xtask story: {}: {err}", file.display()), 1))?;
    let steps = steps(&gather(&text));
    if json {
        let value = json!({
            "tape": file.display().to_string(),
            "steps": steps
                .iter()
                .map(|step| json!({
                    "step": step.name,
                    "read": step.read,
                    "text": step.text,
                }))
                .collect::<Vec<Value>>(),
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&value).unwrap_or_default()
        );
    } else {
        for step in &steps {
            println!("{}: {}", step.name, step.text);
        }
    }
    Ok(())
}

/// Reads the arguments after `story`: one tape, and whether to print JSON.
fn parse(args: &[String]) -> Result<(PathBuf, bool), Failed> {
    let mut path: Option<PathBuf> = None;
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            other if other.starts_with("--") => {
                return Err(Failed::new(
                    format!("xtask story: no option '{other}'\n{USAGE}"),
                    2,
                ));
            }
            other => {
                if path.is_some() {
                    return Err(Failed::new(
                        format!("xtask story: one tape at a time\n{USAGE}"),
                        2,
                    ));
                }
                path = Some(PathBuf::from(other));
            }
        }
    }
    let path =
        path.ok_or_else(|| Failed::new(format!("xtask story: a tape is needed\n{USAGE}"), 2))?;
    Ok((path, json))
}

/// The tape's file: `path` itself, or `tape.jsonl` inside it when `path` is
/// a tape's folder.
fn tape_file(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.join(TAPE_FILE)
    } else {
        path.to_path_buf()
    }
}

/// The evidence `text`, a tape's lines, holds for the spine.
fn gather(text: &str) -> Evidence {
    let mut found = Evidence::default();
    for line in text.lines() {
        let Ok(turn) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        // The first line is the start; a turn holds an event.
        let Some(event) = turn.get("event") else {
            continue;
        };
        read_event(event, &mut found);
        // The views are the outcome of the calls, so they are read first:
        // a card view's `state` is the readiness the step names.
        if let Some(views) = turn.get("views").and_then(Value::as_array) {
            for view in views {
                read_view(view, &mut found);
            }
        }
        if let Some(calls) = turn.get("calls").and_then(Value::as_array) {
            for call in calls {
                read_call(call, &mut found);
            }
        }
    }
    found
}

/// Reads one event: a `say` intent's words, and a `move` intent's acceptance.
fn read_event(event: &Value, found: &mut Evidence) {
    let Some(intent) = event.get("intent") else {
        return;
    };
    match intent.get("kind").and_then(Value::as_str) {
        Some("say") => {
            if found.said.is_none() {
                found.said = intent
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
            }
        }
        Some("move") if intent.get("action").and_then(Value::as_str) == Some("accept") => {
            found.accepted = true;
        }
        _ => {}
    }
}

/// Reads one view: a card view's `state` is the readiness, and its
/// `first.weave` the weave a card goes through first.
fn read_view(view: &Value, found: &mut Evidence) {
    if view.get("kind").and_then(Value::as_str) != Some("card") {
        return;
    }
    if found.ready.is_none() {
        found.ready = view.get("state").and_then(Value::as_str).map(str::to_owned);
    }
    if found.weave.is_none() {
        found.weave = view
            .get("first")
            .and_then(|first| first.get("weave"))
            .and_then(Value::as_str)
            .map(str::to_owned);
    }
}

/// Reads one call: a `store.append`'s change, a `weave-first-N` setting, a
/// `forge.push`'s branch, and a `source.land`/`source.discard`.
fn read_call(call: &Value, found: &mut Evidence) {
    let Some(name) = call.get("call").and_then(Value::as_str) else {
        return;
    };
    let args = call.get("args");
    match name {
        "store.append" => {
            let Some(change) = args.and_then(|args| args.get("change")) else {
                return;
            };
            if found.title.is_none() {
                found.title = change
                    .get("retitle")
                    .and_then(|retitle| retitle.get("what"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
            }
            if found.brief.is_none() {
                found.brief = change
                    .get("brief")
                    .and_then(|brief| brief.get("brief"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
            }
            if found.ready.is_none() {
                if let Some(made) = change.get("make") {
                    found.ready = made
                        .get("mv")
                        .and_then(Value::as_str)
                        .map(|mv| format!("make {mv}"));
                } else if change.get("give-to").is_some() {
                    found.ready = Some(String::from("give-to"));
                }
            }
        }
        "store.keep-setting" => {
            if found.weave.is_none() {
                let setting = args
                    .and_then(|args| args.get("name"))
                    .and_then(Value::as_str);
                if setting.is_some_and(|name| name.starts_with("weave-first-")) {
                    found.weave = args
                        .and_then(|args| args.get("setting"))
                        .and_then(Value::as_str)
                        .filter(|weave| !weave.is_empty())
                        .map(str::to_owned);
                }
            }
        }
        "forge.push" => {
            if found.branch.is_none() {
                found.branch = args
                    .and_then(|args| args.get("branch"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
            }
        }
        "source.land" | "source.discard" if found.landed.is_none() => {
            found.landed = Some(name.to_owned());
        }
        _ => {}
    }
}

/// The spine's steps, each read from `found` or said to be silent.
fn steps(found: &Evidence) -> Vec<Step> {
    let drafted = {
        let mut parts = Vec::new();
        if let Some(title) = &found.title {
            parts.push(format!("title {title:?}"));
        }
        if let Some(brief) = &found.brief {
            parts.push(format!("brief {brief:?}"));
        }
        if let Some(weave) = &found.weave {
            parts.push(format!("weave {weave:?}"));
        }
        (!parts.is_empty()).then(|| format!("the card drafted: {}", parts.join(", ")))
    };
    vec![
        held(
            SPINE[0],
            found
                .said
                .as_ref()
                .map(|said| format!("the person said: {said:?}")),
            "the tape holds no say",
        ),
        held(
            SPINE[1],
            drafted,
            "the tape holds no retitle, brief or weave-first setting",
        ),
        held(
            SPINE[2],
            found
                .ready
                .as_ref()
                .map(|ready| format!("the card made ready: {ready}")),
            "the tape holds no make, give-to or card state",
        ),
        silent(SPINE[3]),
        silent(SPINE[4]),
        held(
            SPINE[5],
            found
                .branch
                .as_ref()
                .map(|branch| format!("the branch: {branch:?}")),
            "the tape holds no forge.push",
        ),
        held(
            SPINE[6],
            found
                .landed
                .as_ref()
                .map(|landed| format!("the change landed: {landed}")),
            "the tape holds no source.land or source.discard",
        ),
        held(
            SPINE[7],
            found.accepted.then(|| String::from("the person accepted")),
            "the tape holds no move with action accept",
        ),
    ]
}

/// A step the tape holds, or a step it is silent on.
fn held(name: &'static str, value: Option<String>, silent: &str) -> Step {
    match value {
        Some(text) => Step {
            name,
            read: true,
            text,
        },
        None => Step {
            name,
            read: false,
            text: silent.to_owned(),
        },
    }
}

/// A step no tape can hold yet: a weave's start or its record.
fn silent(name: &'static str) -> Step {
    Step {
        name,
        read: false,
        text: NO_WEAVE.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tape with every step the reader can read, and the two it cannot.
    #[test]
    fn the_story_reads_every_step_the_tape_holds() {
        let tape = concat!(
            "{\"settings\":{},\"doers\":1}\n",
            "{\"event\":{\"intent\":{\"kind\":\"say\",\"text\":\"book the big hall\",\"request\":\"t1\"}},\"calls\":[],\"views\":[],\"faults\":[],\"alarms\":[]}\n",
            "{\"event\":{\"intent\":{\"kind\":\"show\",\"view\":{\"kind\":\"card\",\"number\":0}}},\"calls\":[",
            "{\"call\":\"store.append\",\"args\":{\"change\":{\"retitle\":{\"task\":0,\"what\":\"Book the big hall\"}}},\"answer\":{\"ok\":null}},",
            "{\"call\":\"store.append\",\"args\":{\"change\":{\"brief\":{\"task\":0,\"brief\":\"The hall, the date, the guests.\"}}},\"answer\":{\"ok\":null}},",
            "{\"call\":\"store.keep-setting\",\"args\":{\"name\":\"weave-first-0\",\"setting\":\"design-loop\"},\"answer\":{\"ok\":null}}",
            "],\"views\":[{\"kind\":\"card\",\"number\":0,\"state\":\"requested\"}],\"faults\":[],\"alarms\":[]}\n",
            "{\"event\":{\"intent\":{\"kind\":\"move\",\"card\":0,\"action\":\"accept\"}},\"calls\":[",
            "{\"call\":\"forge.push\",\"args\":{\"folder\":\"f\",\"card\":0,\"branch\":\"work/card-0\",\"sha\":\"abc\"},\"answer\":{\"ok\":null}},",
            "{\"call\":\"source.land\",\"args\":{\"card\":0,\"what\":\"Book the big hall\"},\"answer\":{\"ok\":\"nothing\"}}",
            "],\"views\":[],\"faults\":[],\"alarms\":[]}\n",
        );
        let steps = steps(&gather(tape));
        let read: Vec<(&str, bool)> = steps.iter().map(|step| (step.name, step.read)).collect();
        assert_eq!(
            read,
            [
                ("said", true),
                ("drafted", true),
                ("ready", true),
                ("weave-started", false),
                ("record-finished", false),
                ("branch", true),
                ("landed", true),
                ("accepted", true),
            ]
        );
        assert_eq!(steps[0].text, "the person said: \"book the big hall\"");
        assert_eq!(
            steps[1].text,
            "the card drafted: title \"Book the big hall\", brief \"The hall, the date, the guests.\", weave \"design-loop\""
        );
        assert_eq!(steps[2].text, "the card made ready: requested");
        assert_eq!(steps[3].text, NO_WEAVE);
        assert_eq!(steps[5].text, "the branch: \"work/card-0\"");
        assert_eq!(steps[6].text, "the change landed: source.land");
        assert_eq!(steps[7].text, "the person accepted");
    }

    /// A tape that holds none of a step says so, and the two weave steps are
    /// always silent.
    #[test]
    fn a_tape_silent_on_a_step_says_so() {
        let tape = "{\"settings\":{},\"doers\":1}\n\
                    {\"event\":{\"intent\":{\"kind\":\"show\",\"view\":{\"kind\":\"list\"}}},\"calls\":[],\"views\":[],\"faults\":[],\"alarms\":[]}\n";
        let steps = steps(&gather(tape));
        assert!(steps.iter().all(|step| !step.read));
        assert_eq!(steps[0].text, "the tape holds no say");
        assert_eq!(
            steps[6].text,
            "the tape holds no source.land or source.discard"
        );
    }
}
