// SPDX-License-Identifier: LicenseRef-Proprietary
//! thread-flow's own run loop over the model door:
//! call the model, run the tools it asks for, ask the core at every step, and
//! keep every message in the session. rig's loop did this before, and this
//! one keeps the same port and the same contract.

use super::{Edges, Loop, LoopRequest, Ran, Stop, pi, steps};
use crate::model_door::ModelDoor;
use futures::future::BoxFuture;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use thread_flow_domain::usage::{MicroUsd, ModelUse, Priced};
use thread_flow_inference::{
    Call, Hear, Message, Model, Part, Preferences, Role, Sampling, Shape, Turn,
};
use thread_flow_ports::host::{Ending, Tool};

/// The most model requests one run may make, which the core sets too.
pub const TURNS_MOST: usize = 1_000;

/// The least time between two tellings of a request's words so far, so the
/// core and the screens are not told of every piece (`RUN-partial`).
pub const PARTIAL_EVERY: Duration = Duration::from_millis(100);

/// Hears the pieces of one request's words, and tells `edges` the words so
/// far: at once for the first piece, then at most once each
/// [`PARTIAL_EVERY`]. The whole answer follows as the turn, so a piece not
/// told is not lost.
fn partial(edges: Arc<dyn Edges>) -> Hear {
    let held: Mutex<(String, Option<Instant>)> = Mutex::new((String::new(), None));
    Arc::new(move |piece: &str| {
        let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
        held.0.push_str(piece);
        if held.1.is_none_or(|last| last.elapsed() >= PARTIAL_EVERY) {
            held.1 = Some(Instant::now());
            // A core that cannot be told is told again by the turn itself.
            edges.partial(&held.0).ok();
        }
    })
}

/// thread-flow's loop, over the door every turn goes through.
#[derive(Clone)]
pub struct Ours {
    door: ModelDoor,
}

impl Ours {
    /// The loop over `door`.
    #[must_use]
    pub fn new(door: ModelDoor) -> Ours {
        Ours { door }
    }
}

impl Loop for Ours {
    fn run(
        &self,
        request: LoopRequest,
        edges: Arc<dyn Edges>,
        stop: Stop,
    ) -> BoxFuture<'static, Ran> {
        let door = self.door.clone();
        Box::pin(async move { ran(&door, request, &edges, &stop).await })
    }
}

/// The session a run keeps: its entries, in the format the core reads, and
/// the header a new session opens with.
struct Session {
    entries: Vec<serde_json::Value>,
    opening: Option<serde_json::Value>,
    next: u64,
}

impl Session {
    fn new(request: &LoopRequest) -> Session {
        let had_header = request
            .entries
            .iter()
            .any(|entry| entry.get("type").and_then(serde_json::Value::as_str) == Some("session"));
        Session {
            entries: request.entries.clone(),
            opening: (!had_header).then(|| {
                serde_json::json!({
                    "type": "session",
                    "version": pi::VERSION,
                    "id": request.run,
                    "timestamp": humantime::format_rfc3339(SystemTime::now()).to_string(),
                    "cwd": request.cwd.display().to_string(),
                })
            }),
            next: 0,
        }
    }

    /// The entries so far, as the core reads them.
    fn kept(&self) -> Vec<serde_json::Value> {
        self.entries.clone()
    }

    /// Keeps `message` as the next entry, and tells the core.
    fn keep(&mut self, message: &Message, edges: &dyn Edges) -> Result<(), String> {
        self.next += 1;
        let id = format!("m{}", self.next);
        let at = u64::try_from(
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |since| since.as_millis()),
        )
        .unwrap_or(0);
        for entry in pi::entries(message, at, &id) {
            self.entries.push(entry.clone());
            edges
                .entry(entry)
                .map_err(|why| format!("a session entry could not be kept: {why}"))?;
        }
        Ok(())
    }
}

async fn ran(door: &ModelDoor, request: LoopRequest, told: &Arc<dyn Edges>, stop: &Stop) -> Ran {
    let edges = told.as_ref();
    if stop.is_stopped() {
        return Ran::stopped(0);
    }
    let mut session = Session::new(&request);
    if let Some(header) = session.opening.take()
        && let Err(why) = edges.entry(header)
    {
        return Ran::failed(format!("a session entry could not be kept: {why}"), 0);
    }
    if let Err(why) = session.keep(&Message::text(Role::Person, &request.prompt), edges) {
        return Ran::failed(why, 0);
    }
    let mut spent = 0_u64;
    let tools = steps::defs(&request.tools);
    // What goes with every request beside the context, counted as the core
    // counts it, a token for every four bytes.
    let fixed = u64::try_from(
        (request.system.len() + serde_json::to_string(&tools).map_or(0, |text| text.len()))
            .div_ceil(thread_flow_service::context::BYTES_PER_TOKEN),
    )
    .unwrap_or(u64::MAX);
    // The context a run would get, checked once before its first request: a
    // model its provider runs with less context than the run's own
    // instructions, its tools and room for its answer can answer nothing, and
    // the door says so by name instead of the core refusing every sentence
    // (`DOOR-context`).
    let needs = fixed.saturating_add(thread_flow_service::context::ANSWER_TOKENS);
    if let Err(why) = door.fits(&request.model, needs).await {
        return Ran::failed(why, 0);
    }
    for _ in 0..TURNS_MOST {
        if stop.is_stopped() {
            return Ran::stopped(spent);
        }
        let room = door
            .reads(&request.model)
            .await
            .map(|most| most.saturating_sub(fixed));
        let (context, offered) = match edges.request(session.kept(), room).await {
            Ok(granted) => {
                let offered = granted.offered(&request.tools);
                (granted.messages, offered)
            }
            Err(why) => return Ran::failed(why, spent),
        };
        // The instructions go first in every request, and the session keeps
        // none of them: the core writes them afresh for each run (`CHAR-run`).
        let mut messages = vec![Message::text(Role::System, &request.system)];
        messages.extend(pi::messages(&context));
        let call = Call {
            model: Model {
                profile: request.model.provider.clone(),
                model: request.model.model.clone(),
            },
            messages,
            tools: steps::defs(&offered),
            shape: Shape::Text,
            sampling: Sampling::default(),
            preferences: Preferences::default(),
        };
        let started = Instant::now();
        let asked = thread_flow_inference::Stop::new();
        let answer = tokio::select! {
            answer = door.turn_heard(call, &asked, partial(Arc::clone(told))) => Some(answer),
            () = stop.stopped() => None,
        };
        let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        spent += ms;
        let turn = match answer {
            None => return Ran::stopped(spent),
            Some(Err(why)) => return Ran::failed(why.to_string(), spent),
            Some(Ok(turn)) => turn,
        };
        let named = format!("{}/{}", request.model.provider, request.model.model);
        if let Err(why) = edges.used(measured(&named, ms, &turn)) {
            return Ran::failed(format!("a request's use could not be told: {why}"), spent);
        }
        if let Err(why) = session.keep(&answered(&turn), edges) {
            return Ran::failed(why, spent);
        }
        if turn.tool_calls.is_empty() {
            return Ran {
                ending: Ending::Done {
                    text: turn.text.unwrap_or_default(),
                },
                spent_ms: spent,
            };
        }
        let mut ended = false;
        for call in &turn.tool_calls {
            let result = one_call(edges, stop, &request.cwd, &offered, call).await;
            ended |= result.ends_turn;
            let message = Message {
                role: Role::Tool,
                parts: vec![Part::Result {
                    call: call.id.clone(),
                    content: result.said,
                    error: result.failed,
                }],
            };
            if let Err(why) = session.keep(&message, edges) {
                return Ran::failed(why, spent);
            }
            if stop.is_stopped() {
                return Ran::stopped(spent);
            }
        }
        if ended {
            // A card maker's question ends the turn.
            return Ran {
                ending: Ending::Done {
                    text: String::new(),
                },
                spent_ms: spent,
            };
        }
    }
    Ran::failed(
        String::from("the run made more model requests than a run may"),
        spent,
    )
}

/// What one answered request used. The cost is
/// what the host billed when its reply says; when it says nothing, the cost
/// is unknown, and the core's model table supplies the list price later.
fn measured(model: &str, ms: u64, turn: &Turn) -> ModelUse {
    let priced = match turn.usage.cost.and_then(MicroUsd::from_usd) {
        Some(billed) => Priced::Billed(billed),
        None => Priced::Unknown,
    };
    ModelUse {
        model: model.to_owned(),
        served_by: turn.usage.provider.clone(),
        tier: turn.usage.tier.clone(),
        usage: thread_flow_domain::usage::Usage {
            ms,
            input_tokens: turn.usage.input,
            output_tokens: turn.usage.output,
            cached_input_tokens: turn.usage.cached_input,
            reasoning_tokens: turn.usage.reasoning,
            ..thread_flow_domain::usage::Usage::one(priced)
        },
    }
}

/// What the model said, as the session keeps it.
fn answered(turn: &Turn) -> Message {
    let mut parts = Vec::new();
    if let Some(text) = turn.text.as_ref().filter(|text| !text.is_empty()) {
        parts.push(Part::Text { text: text.clone() });
    }
    for call in &turn.tool_calls {
        parts.push(Part::Call(call.clone()));
    }
    Message {
        role: Role::Model,
        parts,
    }
}

/// One tool call's result, whether it failed, and whether it ends the turn.
struct Called {
    said: String,
    failed: bool,
    ends_turn: bool,
}

impl Called {
    /// A call that failed, with words for the model.
    fn failed(said: String) -> Called {
        Called {
            said,
            failed: true,
            ends_turn: false,
        }
    }
}

/// One tool call: the core's check, then the tool, its error said as one.
async fn one_call(
    edges: &dyn Edges,
    stop: &Stop,
    cwd: &Path,
    tools: &[Tool],
    call: &thread_flow_inference::ToolCall,
) -> Called {
    let Some(tool) = steps::tool_of(&call.name) else {
        return Called::failed(format!("error: no tool named {}", call.name));
    };
    if !tools.contains(&tool) {
        return Called::failed(format!("error: no tool named {}", call.name));
    }
    // A proposed weave is checked by the program before the person is
    // asked, and the core reads what the check found (`WEAVE-propose-check`).
    let args = if tool == Tool::AddWeave {
        match steps::weave_checked(edges, cwd, &call.arguments).await {
            Ok(args) => args,
            Err(said) => return Called::failed(said),
        }
    } else {
        call.arguments.clone()
    };
    match edges.permit(&call.name, &args).await {
        Ok(None) => {}
        Ok(Some(reason)) | Err(reason) => {
            return Called::failed(format!("error: {reason}"));
        }
    }
    if stop.is_stopped() {
        return Called::failed(String::from("error: the run was stopped"));
    }
    let (said, failed) = steps::call(edges, cwd, &call.name, &args).await;
    Called {
        said,
        failed,
        ends_turn: ends_turn(tool) && !failed,
    }
}

/// Whether a call ends the turn: the card maker's question does, because the
/// core waits for the person's answer. `ready` does not, so the maker goes on
/// to say what it has.
#[must_use]
pub fn ends_turn(tool: Tool) -> bool {
    matches!(tool, Tool::Ask)
}

/// Whether a tool is a card maker's, which ends the turn.
#[must_use]
pub fn card_maker(tool: Tool) -> bool {
    matches!(tool, Tool::Draft | Tool::Parts | Tool::Ask | Tool::Ready)
}

#[cfg(test)]
mod tests {
    use super::measured;
    use thread_flow_domain::usage::MicroUsd;
    use thread_flow_inference::{Ending, Turn, Usage};

    #[test]
    fn one_turn_is_measured_with_its_tokens_cost_and_serving() {
        let turn = Turn {
            text: None,
            thought: None,
            tool_calls: Vec::new(),
            json: None,
            typed: None,
            usage: Usage {
                input: 3,
                cached_input: 1,
                output: 5,
                reasoning: 2,
                cost: Some(0.25),
                provider: Some(String::from("acme")),
                tier: Some(String::from("fast")),
            },
            ended: Ending::Stop,
        };
        let got = measured("a/model", 42, &turn);
        assert_eq!(got.model, "a/model");
        assert_eq!(got.served_by.as_deref(), Some("acme"));
        assert_eq!(got.tier.as_deref(), Some("fast"));
        assert_eq!(got.usage.ms, 42);
        assert_eq!(got.usage.input_tokens, 3);
        assert_eq!(got.usage.cached_input_tokens, 1);
        assert_eq!(got.usage.output_tokens, 5);
        assert_eq!(got.usage.reasoning_tokens, 2);
        assert_eq!(got.usage.cost, MicroUsd::from_usd(0.25).expect("a price"));
    }
}
