// SPDX-License-Identifier: LicenseRef-Proprietary
//! The messages between the core and the model host, the task in the core
//! program that runs each run's inner loop on rig.
//! They pass inside one process, as values on channels, never as bytes.
//!
//! Roles and trust: the core starts every run and answers every question;
//! the model host owns no file and decides nothing. The core trusts nothing
//! in a message beyond its shape and the bounds below, and checks every path
//! and every character action itself. The model host trusts every reply.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use thread_flow_domain::usage::ModelUse;

/// The largest line of a session's file, in bytes, LF included; a file a
/// run reads or writes is held to half of it. A file larger than fits is
/// refused, never cut.
pub const LINE_BYTES: usize = 8 * 1024 * 1024;

/// The most messages of a run's context the core reads back; a longer context
/// passes as the host built it.
pub const CONTEXT_MESSAGES: usize = 2000;

/// The model a run uses: one of a provider's models, reached through rig's
/// catalog. Its key is in the program's environment and never in a message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Model {
    /// The provider's name, as rig's catalog names it.
    pub provider: String,
    /// The model's id.
    pub model: String,
}

/// One part of a fan-out as the card maker suggests it, before any card
/// exists.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PartDraft {
    /// The part's work, a short title.
    pub what: String,
    /// The intent, what done looks like, and what the doer gets.
    pub brief: String,
    /// What it asks of its doer, in order.
    pub needs: Vec<String>,
    /// The doer the part wants, by name; none when it names none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub doer: Option<String>,
    /// The paths the part will touch, relative to the working folder.
    pub claims: Vec<String>,
    /// The parts of this draft it waits on, by their place in the list; each
    /// one before it, so a fan-out never waits in a circle.
    #[ts(type = "Array<number>")]
    pub waits_on: Vec<u64>,
    /// The paths another part of this fan-out claims too, worked out afresh
    /// each time the view is built, so the person sees the collision before
    /// anything starts.
    pub conflict: Vec<String>,
}

/// One card an auditor proposes, before any card exists. The evidence is the
/// pointer the person can open; an empty one is refused (`AUD-propose`,
/// `AUD-evidence`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalDraft {
    /// The work, a short title.
    pub what: String,
    /// The intent, what done looks like, and what the doer gets.
    pub brief: String,
    /// What it asks of its doer, in order.
    pub needs: Vec<String>,
    /// The file, requirement, decision, or command the proposal cites.
    pub evidence: String,
}

/// Where a weave's need was stated: in the weave's file, in its threading,
/// or by the character alone, which is then its claim and nothing more
/// (`WEAVE-propose-tool`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SaidIn {
    /// The weave's file states it.
    Weave,
    /// The weave's threading states it.
    Threading,
    /// Only the character says so.
    Character,
}

/// One thing a proposed weave says it needs to reach: a program, a network
/// address, or a setting's name, as plain text (`WEAVE-propose-tool`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaveNeed {
    /// What it needs, in plain words.
    pub what: String,
    /// Where that was stated.
    pub said_in: SaidIn,
}

/// The tools a run may be given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tool {
    /// Read a file in the working folder.
    Read,
    /// Change a file in the working folder.
    Edit,
    /// Write a file in the working folder.
    Write,
    /// Send an email reply in the thread a card came from.
    Email,
    /// List a folder in the working folder.
    Ls,
    /// Find files by a glob pattern.
    Find,
    /// Search the files' contents.
    Grep,
    /// Run one of the card's local scripts in its scratch area.
    Run,
    /// The card maker's: set a draft's title, brief, needs and the cards it
    /// uses.
    Draft,
    /// The card maker's: ask the person one question.
    Ask,
    /// The card maker's: say the draft has enough to go on.
    Ready,
    /// The card maker's: suggest the parts the card breaks into.
    Parts,
    /// The auditor's: propose cards for the person to agree.
    Propose,
    /// Propose that a weave be added to Thread Flow, which happens only on
    /// the person's yes (`WEAVE-propose-tool`, `WEAVE-propose-yes`).
    AddWeave,
    /// List the weaves Thread Flow knows, and change nothing
    /// (`WEAVE-list-tool`).
    Weaves,
    /// Look something up in Thread Flow's own words, and change nothing
    /// (`RUN-look-up`).
    LookUp,
}

impl Tool {
    /// The name the model and the core's check know a tool by.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Tool::Read => "read",
            Tool::Edit => "edit",
            Tool::Write => "write",
            Tool::Email => "email",
            Tool::Ls => "ls",
            Tool::Find => "find",
            Tool::Grep => "grep",
            Tool::Run => "run",
            Tool::Draft => "draft",
            Tool::Ask => "ask",
            Tool::Ready => "ready",
            Tool::Parts => "parts",
            Tool::Propose => "propose",
            Tool::AddWeave => "add-weave",
            Tool::Weaves => "weaves",
            Tool::LookUp => "look-up",
        }
    }

    /// The tool a name stands for, when it names one.
    #[must_use]
    pub fn named(name: &str) -> Option<Tool> {
        match name {
            "read" => Some(Tool::Read),
            "edit" => Some(Tool::Edit),
            "write" => Some(Tool::Write),
            "email" => Some(Tool::Email),
            "ls" => Some(Tool::Ls),
            "find" => Some(Tool::Find),
            "grep" => Some(Tool::Grep),
            "run" => Some(Tool::Run),
            "draft" => Some(Tool::Draft),
            "ask" => Some(Tool::Ask),
            "ready" => Some(Tool::Ready),
            "parts" => Some(Tool::Parts),
            "propose" => Some(Tool::Propose),
            "add-weave" => Some(Tool::AddWeave),
            "weaves" => Some(Tool::Weaves),
            "look-up" => Some(Tool::LookUp),
            _ => None,
        }
    }
}

/// What the core sends the model host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum ToHost {
    /// Start a run.
    Run {
        /// The run's id, unique among running runs.
        run: String,
        /// The working folder, absolute.
        cwd: String,
        /// The system prompt, which the core's instruction builder wrote.
        system: String,
        /// The first message.
        prompt: String,
        /// The model.
        model: Model,
        /// The tools the run is given.
        tools: Vec<Tool>,
        /// The session's entries so far, in the session's format (pi's,
        /// version 3), oldest first; empty for a new session.
        entries: Vec<Value>,
    },
    /// The answer to a question.
    Reply {
        /// The question's id.
        id: u64,
        /// The answer.
        outcome: Outcome,
    },
    /// Stop a run. The host answers with [`FromHost::Settled`].
    Stop {
        /// The run.
        run: String,
    },
}

/// The answer to one question.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Outcome {
    /// The action may happen.
    Allowed,
    /// The action may not happen.
    Refused {
        /// Why, in words the model reads.
        reason: String,
    },
    /// The context to send the model.
    Context {
        /// The messages.
        messages: Vec<Value>,
        /// The tools this request offers, when fewer than the run was given;
        /// none offers the run's own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tools: Option<Vec<Tool>>,
    },
    /// A file's bytes, base64.
    Bytes {
        /// The bytes.
        base64: String,
    },
    /// The step is done and has nothing to give back.
    Done,
    /// A script ran to its end, or was stopped.
    Ran {
        /// Its exit status; none when a signal or the time limit stopped it.
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<i32>,
        /// The end of what it printed, standard output and standard error
        /// together.
        output: String,
    },
    /// Lines of an answer: a folder's entries, the paths found, or the
    /// matches as `path:line:text`.
    Lines {
        /// The lines, in order.
        lines: Vec<String>,
        /// Whether more were left out.
        more: bool,
    },
    /// The step failed, in the one error shape.
    Failed {
        /// Which failure.
        error: HostError,
        /// What it was about.
        text: String,
    },
}

/// What can go wrong with a step the host asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HostError {
    /// The path is outside the working folder.
    Outside,
    /// The file is not there.
    NotFound,
    /// The file is larger than a record carries.
    TooLarge,
    /// The device refused the step.
    Device,
    /// The question names a run that is not running.
    NoSuchRun,
    /// The person's permissions never allow the step.
    Never,
}

/// A question the host asks the core.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Question {
    /// May the model's tool call happen?
    Permit {
        /// The tool's name.
        tool: String,
        /// The call's arguments, as the tool validated them.
        args: Value,
    },
    /// What should the model see for this request?
    Context {
        /// The messages the loop holds.
        messages: Vec<Value>,
        /// The tokens the model reads beside what the loop sends with every
        /// request, its instructions and its tools, when the host knows how
        /// many the model reads; none when it does not.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        room: Option<u64>,
    },
    /// Is this file there, and readable?
    Access {
        /// The path, absolute.
        path: String,
    },
    /// Read this file.
    ReadFile {
        /// The path, absolute.
        path: String,
    },
    /// Write this file.
    WriteFile {
        /// The path, absolute.
        path: String,
        /// The whole content, as text.
        content: String,
    },
    /// List this folder: each entry's name, a folder's with `/` after it.
    ListDir {
        /// The path, absolute.
        path: String,
    },
    /// Find the files under this folder whose paths, relative to it, match
    /// `pattern`.
    Glob {
        /// The folder, absolute.
        path: String,
        /// A glob; one with no slash matches names at any depth.
        pattern: String,
    },
    /// Search the files under this folder, or this one file, for `pattern`.
    Search {
        /// The folder or the file, absolute.
        path: String,
        /// A regular expression, or the text itself when `literal`.
        pattern: String,
        /// Only the files whose paths match this glob.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        glob: Option<String>,
        /// Whether case is ignored.
        #[serde(default)]
        ignore_case: bool,
        /// Whether `pattern` is text, not a regular expression.
        #[serde(default)]
        literal: bool,
    },
    /// Run the card's local script of this name.
    RunScript {
        /// The script's name.
        name: String,
    },
    /// Send an email reply in the thread the card came from.
    Email {
        /// Who to, one or more addresses.
        to: Vec<String>,
        /// The subject.
        subject: String,
        /// The text body.
        body: String,
    },
    /// The card maker sets what it has of the draft. Each field given
    /// replaces what the draft held.
    Draft {
        /// The title, reworded.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// The brief.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        brief: Option<String>,
        /// The needs, each a short capability text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        needs: Option<Vec<String>>,
        /// The cards whose results the draft uses.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uses: Option<Vec<u64>>,
        /// The id of the weave the card goes through before its doer starts,
        /// or `none`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        weave: Option<String>,
    },
    /// The card maker asks the person one question.
    AskPerson {
        /// The question.
        question: String,
    },
    /// The card maker says the draft has enough to go on.
    Ready,
    /// The card maker suggests the parts the card breaks into.
    Parts {
        /// The parts, in the order to start them.
        parts: Vec<PartDraft>,
    },
    /// The auditor proposes cards; the person's draft is written with the
    /// auditor as author.
    Propose {
        /// The cards, in the order proposed.
        cards: Vec<ProposalDraft>,
    },
    /// Add the weave the person said yes to (`WEAVE-propose-yes`).
    AddWeave {
        /// The name a person reads.
        name: String,
        /// The weave's file, absolute, inside the card's place.
        file: String,
        /// The port it runs at; none for any free port.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
        /// What it says it needs to reach.
        needs: Vec<WeaveNeed>,
    },
    /// List the weaves Thread Flow knows (`WEAVE-list-tool`).
    Weaves,
    /// Look something up in Thread Flow's own words (`RUN-look-up`).
    LookUp {
        /// The question, or the words to look for.
        query: String,
    },
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Ending {
    /// The model answered.
    Done {
        /// Its last text.
        text: String,
    },
    /// The run failed.
    Failed {
        /// Why.
        text: String,
    },
    /// The core stopped it.
    Stopped,
}

/// What the model host sends the core.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum FromHost {
    /// The model host is up, and runs may start. Its first message.
    Ready {
        /// The versions of what it runs on, for the log.
        versions: String,
    },
    /// A question, which the core answers with [`ToHost::Reply`].
    Ask {
        /// The question's id, unique for the life of the program.
        id: u64,
        /// The run that asks.
        run: String,
        /// The question.
        question: Question,
    },
    /// One entry for the session's file, in the session's format.
    Entry {
        /// The run.
        run: String,
        /// The entry.
        entry: Value,
    },
    /// The words a run's model request has written so far, as the provider
    /// writes them. The core keeps them in memory alone, until the request's
    /// whole answer comes; never in the session, the store, or a tape.
    Partial {
        /// The run.
        run: String,
        /// The words so far, from the request's first.
        text: String,
    },
    /// What one model request of a run used, told as the reply comes.
    Used {
        /// The run.
        run: String,
        /// What the request used.
        used: ModelUse,
    },
    /// The run is over.
    Settled {
        /// The run.
        run: String,
        /// How it ended.
        ending: Ending,
        /// The model time it cost, in milliseconds.
        spent_ms: u64,
    },
    /// Something went wrong in the host that no run's end carries: a
    /// failure nothing in the run caught.
    Fault {
        /// The run it happened in, when it happened in one.
        run: Option<String>,
        /// What went wrong.
        text: String,
    },
}
