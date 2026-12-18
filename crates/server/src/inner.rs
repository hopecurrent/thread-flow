// SPDX-License-Identifier: LicenseRef-Proprietary
//! The inner loop's port: what the model host needs from a library that
//! turns one prompt into model requests and tool calls. rig is the adapter
//! ([`rig`]); a test hands in the fake ([`fake`]). Nothing here names rig.
//!
//! What the model host expects of any inner loop, each line held by the
//! contract suite (`tests/inner_contract.rs`) for the adapter and the fake
//! alike:
//!
//!  1. [`Loop::run`] always ends with a [`Ran`] and never panics: whatever
//!     goes wrong is its ending, [`Ending::Failed`] with words.
//!  2. A model request that fails, or a model that cannot be opened, ends the
//!     run failed with the provider's words.
//!  3. Before every model request the loop asks [`Edges::context`], and sends
//!     the model what it answers; an error sends no request and fails the run.
//!  4. Before every tool call the loop asks [`Edges::permit`]; a reason blocks
//!     the call and goes to the model as the tool's error, and the run goes on.
//!  5. A tool's step that fails, or a `permit` that errs, goes to the model as
//!     the tool's error, and the run goes on.
//!  6. Each message the session keeps goes to [`Edges::entry`] once, in
//!     order, before the run ends; an `entry` that errs ends the run failed.
//!  7. A [`Stop`] before the run makes it end stopped with no request made; a
//!     stop during it ends it soon, and never done; a second stop changes
//!     nothing.
//!  8. The loop opens no file and no socket of its own: every step on the
//!     device is an [`Edges::ask`], and the model's requests are its only
//!     network use.

pub mod fake;
pub mod network;
pub mod ours;
pub mod pi;
pub mod scripted;
pub mod steps;

use crate::weave_check::StolSaid;
use futures::future::BoxFuture;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use thread_flow_domain::usage::ModelUse;
use thread_flow_ports::host::{Ending, Model, Outcome, Question, Tool};
use tokio::sync::Notify;

/// What one run of the loop is given.
#[derive(Clone, Debug, PartialEq)]
pub struct LoopRequest {
    /// The run's id, for what the program logs of it.
    pub run: String,
    /// The working folder, absolute.
    pub cwd: PathBuf,
    /// The system prompt, which the core's instruction builder wrote.
    pub system: String,
    /// The first message.
    pub prompt: String,
    /// The model.
    pub model: Model,
    /// The tools the run is given.
    pub tools: Vec<Tool>,
    /// The session so far, oldest first, in the session's format.
    pub entries: Vec<Value>,
}

/// What the core grants one model request: the context to send, and the
/// tools it may offer when fewer than the run's.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Granted {
    /// The context, in the session's format.
    pub messages: Vec<Value>,
    /// The tools the request offers, when fewer than the run was given.
    pub tools: Option<Vec<Tool>>,
}

impl Granted {
    /// A grant of `messages`, with the run's own tools.
    #[must_use]
    pub fn context(messages: Vec<Value>) -> Granted {
        Granted {
            messages,
            tools: None,
        }
    }

    /// The same grant, offering `tools` when some are named.
    #[must_use]
    pub fn with_tools(mut self, tools: Option<Vec<Tool>>) -> Granted {
        self.tools = tools;
        self
    }

    /// The run's `tools` this request offers: those the grant names, in the
    /// run's order, or all of them.
    #[must_use]
    pub fn offered(&self, tools: &[Tool]) -> Vec<Tool> {
        tools
            .iter()
            .copied()
            .filter(|tool| self.tools.as_ref().is_none_or(|fewer| fewer.contains(tool)))
            .collect()
    }
}

/// Everything a loop asks of the model host. Each answer comes from the
/// core; an `Err` is words for what went wrong on the way.
pub trait Edges: Send + Sync {
    /// The context for the next model request, from the loop's messages in
    /// the session's format.
    fn context(&self, messages: Vec<Value>) -> BoxFuture<'_, Result<Vec<Value>, String>>;

    /// What the core grants the next model request, when the model has `room`
    /// tokens beside what the loop sends with every request: the context of
    /// [`Edges::context`], which the core cuts to fit the room or refuses in
    /// words (`RUN-context`).
    fn request(
        &self,
        messages: Vec<Value>,
        _room: Option<u64>,
    ) -> BoxFuture<'_, Result<Granted, String>> {
        Box::pin(async move { self.context(messages).await.map(Granted::context) })
    }

    /// Whether a tool call may happen: `None` when it may, else why not.
    fn permit(&self, tool: &str, args: &Value) -> BoxFuture<'_, Result<Option<String>, String>>;

    /// What the program's own check says of the weave file `file` in the
    /// working folder `folder`, before a character's proposal of it goes to
    /// the person (`WEAVE-propose-check`). Edges that keep no `stol` say so.
    fn check_weave(&self, _folder: &Path, _file: &Path) -> BoxFuture<'_, StolSaid> {
        Box::pin(async { StolSaid::NotKept })
    }

    /// One question to the core, for a tool's step on the device.
    fn ask(&self, question: Question) -> BoxFuture<'_, Result<Outcome, String>>;

    /// One new entry of the session.
    ///
    /// # Errors
    ///
    /// Words for why the entry could not be kept.
    fn entry(&self, entry: Value) -> Result<(), String>;

    /// The words the current model request has written so far, from its
    /// first. A loop that cannot hear them never calls this.
    ///
    /// # Errors
    ///
    /// Words for why the core could not be told.
    fn partial(&self, _text: &str) -> Result<(), String> {
        Ok(())
    }

    /// What one model request used, as its reply came back
    ///
    /// # Errors
    ///
    /// Words for why the core could not be told.
    fn used(&self, used: ModelUse) -> Result<(), String>;
}

/// How one run ended, and what it cost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    /// How it ended.
    pub ending: Ending,
    /// The time spent inside model requests: whole milliseconds.
    pub spent_ms: u64,
}

impl Ran {
    /// A run that failed with `text`, having spent `spent_ms`.
    #[must_use]
    pub fn failed(text: impl Into<String>, spent_ms: u64) -> Ran {
        Ran {
            ending: Ending::Failed { text: text.into() },
            spent_ms,
        }
    }

    /// A run that was stopped, having spent `spent_ms`.
    #[must_use]
    pub fn stopped(spent_ms: u64) -> Ran {
        Ran {
            ending: Ending::Stopped,
            spent_ms,
        }
    }
}

/// A run's stop: thrown once, seen by every clone. Throwing it again does
/// nothing.
#[derive(Clone, Debug, Default)]
pub struct Stop {
    inner: Arc<StopState>,
}

#[derive(Debug, Default)]
struct StopState {
    thrown: AtomicBool,
    notify: Notify,
}

impl Stop {
    /// A stop not thrown yet.
    #[must_use]
    pub fn new() -> Stop {
        Stop::default()
    }

    /// Throws the stop.
    pub fn stop(&self) {
        self.inner.thrown.store(true, Ordering::SeqCst);
        self.inner.notify.notify_waiters();
    }

    /// Whether the stop was thrown.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.inner.thrown.load(Ordering::SeqCst)
    }

    /// Ends once the stop is thrown; at once when it was already.
    pub async fn stopped(&self) {
        let notified = self.inner.notify.notified();
        tokio::pin!(notified);
        // Registered before the look, so a stop in between is not missed.
        notified.as_mut().enable();
        if self.is_stopped() {
            return;
        }
        notified.await;
    }
}

/// One inner loop: the library that runs a run's model turns.
pub trait Loop: Send + Sync {
    /// Runs `request` to its end, asking `edges` at every step, until it
    /// ends or `stop` is thrown.
    fn run(
        &self,
        request: LoopRequest,
        edges: Arc<dyn Edges>,
        stop: Stop,
    ) -> BoxFuture<'static, Ran>;
}

/// The words for an answer that is not the one a step needs.
#[must_use]
pub fn refusal(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Failed { error, text } => format!("{error:?}: {text}"),
        Outcome::Refused { reason } => reason.clone(),
        other => format!("the core answered {other:?}, which this step cannot use"),
    }
}
