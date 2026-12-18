// SPDX-License-Identifier: LicenseRef-Proprietary
//! The model host: each run's inner loop as a task on tokio's pool, inside
//! the core program. It fills the
//! core's `ModelHost` port: the core's messages come in through
//! [`ModelHost::send`], and what the runs say goes out to `tell`, which hands
//! it to the core as an event, in the order each run said it.
//!
//! A run's task owns nothing: every question it asks waits for the core's
//! reply, and a panic inside it ends that run alone, failed.

use crate::inner::{Edges, Granted, Loop, LoopRequest, Ran, Stop, refusal};
use crate::weave_check::{self, KeptStol, StolSaid};
use futures::FutureExt as _;
use futures::future::BoxFuture;
use serde_json::Value;
use std::collections::HashMap;
use std::io;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use thread_flow_domain::usage::ModelUse;
use thread_flow_ports::ModelHost;
use thread_flow_ports::host::{FromHost, Outcome, Question, ToHost};
use tokio::sync::oneshot;

/// What the model host says it runs on, for the log.
pub const VERSIONS: &str = concat!(
    "thread-flow-inference ",
    env!("CARGO_PKG_VERSION"),
    ", reqwest 0.13.5"
);

/// Hands one message to the core; `false` when the core is gone.
pub type Tell = Arc<dyn Fn(FromHost) -> bool + Send + Sync>;

/// A question that waits for the core's reply.
struct Waiting {
    run: String,
    reply: oneshot::Sender<Outcome>,
}

#[derive(Default)]
struct State {
    runs: HashMap<String, Stop>,
    waiting: HashMap<u64, Waiting>,
}

struct Shared {
    state: Mutex<State>,
    next_id: AtomicU64,
    tell: Tell,
    runtime: tokio::runtime::Handle,
    inner: Arc<dyn Loop>,
    /// The `stol` that checks a weave a character proposes, when one is
    /// kept (`WEAVE-propose-check`).
    stol: Mutex<Option<KeptStol>>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The model host, as the core's port sees it.
#[derive(Clone)]
pub struct InProcessHost {
    shared: Arc<Shared>,
}

impl InProcessHost {
    /// A model host whose runs use `inner` as tasks on `runtime`, and tell
    /// the core through `tell`. It says it is ready at once.
    #[must_use]
    pub fn start(
        runtime: tokio::runtime::Handle,
        inner: Arc<dyn Loop>,
        tell: Tell,
    ) -> InProcessHost {
        let host = InProcessHost {
            shared: Arc::new(Shared {
                state: Mutex::new(State::default()),
                next_id: AtomicU64::new(1),
                tell,
                runtime,
                inner,
                stol: Mutex::new(None),
            }),
        };
        (host.shared.tell)(FromHost::Ready {
            versions: String::from(VERSIONS),
        });
        host
    }

    /// The host, checking each weave a character proposes with `kept`, the
    /// `stol` of the pinned release, when one is kept (`WEAVE-propose-check`).
    #[must_use]
    pub fn with_stol(self, kept: Option<KeptStol>) -> InProcessHost {
        *self
            .shared
            .stol
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = kept;
        self
    }

    /// Stops every run, as when the program closes.
    pub fn close(&self) {
        let mut state = self.shared.state();
        for stop in state.runs.values() {
            stop.stop();
        }
        state.waiting.clear();
    }

    /// The runs that are running now.
    #[must_use]
    pub fn running(&self) -> usize {
        self.shared.state().runs.len()
    }

    fn begin(&self, run: String, request: LoopRequest) {
        let stop = Stop::new();
        {
            let mut state = self.shared.state();
            if state.runs.contains_key(&run) {
                drop(state);
                (self.shared.tell)(FromHost::Fault {
                    run: Some(run),
                    text: String::from("the core started a run that is running already"),
                });
                return;
            }
            state.runs.insert(run.clone(), stop.clone());
        }
        let shared = Arc::clone(&self.shared);
        let edges: Arc<dyn Edges> = Arc::new(HostEdges {
            run: run.clone(),
            shared: Arc::clone(&shared),
        });
        let going = shared.inner.run(request, edges, stop);
        self.shared.runtime.spawn(async move {
            let ran = AssertUnwindSafe(going)
                .catch_unwind()
                .await
                .unwrap_or_else(|_| Ran::failed("the run's task panicked", 0));
            {
                let mut state = shared.state();
                state.runs.remove(&run);
                state.waiting.retain(|_, waiting| waiting.run != run);
            }
            (shared.tell)(FromHost::Settled {
                run,
                ending: ran.ending,
                spent_ms: ran.spent_ms,
            });
        });
    }
}

impl ModelHost for InProcessHost {
    fn send(&mut self, message: &ToHost) -> io::Result<()> {
        match message.clone() {
            ToHost::Run {
                run,
                cwd,
                system,
                prompt,
                model,
                tools,
                entries,
            } => self.begin(
                run.clone(),
                LoopRequest {
                    run,
                    cwd: cwd.into(),
                    system,
                    prompt,
                    model,
                    tools,
                    entries,
                },
            ),
            ToHost::Reply { id, outcome } => {
                // A reply to a run that ended meanwhile has no one to go to.
                if let Some(waiting) = self.shared.state().waiting.remove(&id) {
                    drop(waiting.reply.send(outcome));
                }
            }
            ToHost::Stop { run } => {
                if let Some(stop) = self.shared.state().runs.get(&run) {
                    stop.stop();
                }
            }
        }
        Ok(())
    }
}

/// One run's edges: each question goes to the core as an ask, and waits
/// for its reply.
struct HostEdges {
    run: String,
    shared: Arc<Shared>,
}

impl HostEdges {
    async fn asked(&self, question: Question) -> Result<Outcome, String> {
        let id = self.shared.next_id.fetch_add(1, Ordering::SeqCst);
        let (reply, answer) = oneshot::channel();
        self.shared.state().waiting.insert(
            id,
            Waiting {
                run: self.run.clone(),
                reply,
            },
        );
        let sent = (self.shared.tell)(FromHost::Ask {
            id,
            run: self.run.clone(),
            question,
        });
        if !sent {
            self.shared.state().waiting.remove(&id);
            return Err(String::from("the core is gone"));
        }
        answer
            .await
            .map_err(|_| String::from("the core never answered: the run ended"))
    }
}

impl Edges for HostEdges {
    fn context(&self, messages: Vec<Value>) -> BoxFuture<'_, Result<Vec<Value>, String>> {
        Box::pin(async move {
            self.request(messages, None)
                .await
                .map(|granted| granted.messages)
        })
    }

    fn request(
        &self,
        messages: Vec<Value>,
        room: Option<u64>,
    ) -> BoxFuture<'_, Result<Granted, String>> {
        Box::pin(async move {
            match self.asked(Question::Context { messages, room }).await? {
                Outcome::Context { messages, tools } => {
                    Ok(Granted::context(messages).with_tools(tools))
                }
                other => Err(refusal(&other)),
            }
        })
    }

    fn permit(&self, tool: &str, args: &Value) -> BoxFuture<'_, Result<Option<String>, String>> {
        let question = Question::Permit {
            tool: tool.to_owned(),
            args: args.clone(),
        };
        Box::pin(async move {
            match self.asked(question).await? {
                Outcome::Allowed => Ok(None),
                Outcome::Refused { reason } => Ok(Some(reason)),
                other => Err(refusal(&other)),
            }
        })
    }

    fn check_weave(&self, folder: &Path, file: &Path) -> BoxFuture<'_, StolSaid> {
        let kept = self
            .shared
            .stol
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let (folder, file) = (folder.to_path_buf(), file.to_path_buf());
        Box::pin(async move {
            tokio::task::spawn_blocking(move || weave_check::check(kept.as_ref(), &folder, &file))
                .await
                .unwrap_or_else(|_| StolSaid::Failed {
                    words: String::from("the check of the weave's file panicked"),
                })
        })
    }

    fn ask(&self, question: Question) -> BoxFuture<'_, Result<Outcome, String>> {
        Box::pin(self.asked(question))
    }

    fn entry(&self, entry: Value) -> Result<(), String> {
        self.tell(FromHost::Entry {
            run: self.run.clone(),
            entry,
        })
    }

    fn partial(&self, text: &str) -> Result<(), String> {
        self.tell(FromHost::Partial {
            run: self.run.clone(),
            text: text.to_owned(),
        })
    }

    fn used(&self, used: ModelUse) -> Result<(), String> {
        self.tell(FromHost::Used {
            run: self.run.clone(),
            used,
        })
    }
}

impl HostEdges {
    /// Tells the core `record`, or says the core is gone.
    fn tell(&self, record: FromHost) -> Result<(), String> {
        if (self.shared.tell)(record) {
            Ok(())
        } else {
            Err(String::from("the core is gone"))
        }
    }
}
