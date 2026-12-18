// SPDX-License-Identifier: LicenseRef-Proprietary
//! The call and the turn: what goes to a host, and what comes back. The
//! thread, the session, and the context travel as messages; this crate keeps
//! none of them.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The model a call asks for, by the profile that serves it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    /// The profile's name, as [`crate::Profile::name`] states it.
    pub profile: String,
    /// The model's id at that host.
    pub model: String,
}

/// Who a message comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// The instructions.
    System,
    /// The person.
    Person,
    /// The model.
    Model,
    /// A tool's result.
    Tool,
}

/// One part of a message. A message is its parts in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "part", rename_all = "kebab-case")]
pub enum Part {
    /// Words.
    Text {
        /// The words.
        text: String,
    },
    /// A tool the model asked to call.
    Call(ToolCall),
    /// What a tool gave back.
    Result {
        /// The call it answers.
        call: String,
        /// What the tool gave back.
        content: String,
        /// Whether the tool failed, so the model knows to try again.
        error: bool,
    },
    /// Something a host may carry that thread-flow does not read, kept whole
    /// so a host's own field comes back as it went.
    Other(Value),
}

/// One message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    /// Who it comes from.
    pub role: Role,
    /// Its parts, in order.
    pub parts: Vec<Part>,
}

impl Message {
    /// A message of one text.
    #[must_use]
    pub fn text(role: Role, text: &str) -> Message {
        Message {
            role,
            parts: vec![Part::Text {
                text: text.to_owned(),
            }],
        }
    }
}

/// A tool the model may call.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolDef {
    /// The tool's name, as the model writes it.
    pub name: String,
    /// The tool's purpose, in words the model reads.
    pub purpose: String,
    /// The arguments' schema.
    pub arguments: Value,
}

/// A tool the model asked to call.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    /// The call's id, which its result answers.
    pub id: String,
    /// The tool's name.
    pub name: String,
    /// The arguments, as the model wrote them.
    pub arguments: Value,
}

/// The shape of the answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "kebab-case")]
pub enum Shape {
    /// Words.
    Text,
    /// One JSON object of any shape, asked for by the host's JSON mode. The
    /// answer comes back as the turn's text, and the caller reads it.
    Object,
    /// JSON that fits this schema.
    Json {
        /// The schema.
        schema: Value,
    },
    /// Typed answers to typed questions, each with its probability, as a
    /// decision model gives them.
    Typed {
        /// The questions, in the order the caller asks them.
        questions: Vec<Question>,
    },
}

/// The kind of answer a question asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QuestionKind {
    /// Whether something holds, as a probability.
    Noul,
    /// One of several, by name.
    Choice,
    /// A place on an ordered scale.
    Score,
}

/// One typed question.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    /// The name the answer comes back under.
    pub name: String,
    /// What kind of answer it asks for.
    pub kind: QuestionKind,
    /// What the model must decide.
    pub instructions: String,
    /// What each choice or step means: an object by name for a choice, a list
    /// from low to high for a score. A `noul` states none.
    pub criteria: Option<Value>,
}

/// One typed answer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    /// The probability that it holds, for a `noul`.
    pub noul: Option<f64>,
    /// The choice made, for a `choice`.
    pub choice: Option<String>,
    /// Where on the scale it sits, for a `score`.
    pub score: Option<f64>,
    /// The chance of the answer given, or of the choice made.
    pub confidence: Option<f64>,
    /// The chance of each answer, by name or by step.
    pub probabilities: BTreeMap<String, f64>,
}

/// Every typed answer, by the question's name.
pub type Answers = BTreeMap<String, Answer>;

/// The most a serving provider may cost, in dollars for a million tokens.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaxPrice {
    /// For a million input tokens.
    pub input: f64,
    /// For a million output tokens.
    pub output: f64,
}

/// What a host may be asked to weigh, and where the request may go.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The hosts that may answer, and no others. Empty means any.
    pub only: Vec<String>,
    /// The hosts to try first, in order.
    pub first: Vec<String>,
    /// Whether only a host that keeps nothing may answer.
    pub zdr: bool,
    /// The most a host may cost; the cheapest then answers first.
    pub max_price: Option<MaxPrice>,
    /// Whether only a host that takes every part of the request, such as the
    /// answer's schema, may answer.
    pub require_parameters: bool,
}

/// How much a model reasons before it answers, as a caller may ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reasoning {
    /// No reasoning: the model answers at once.
    None,
    /// The least reasoning.
    Minimal,
    /// A little reasoning.
    Low,
    /// Some reasoning.
    Medium,
    /// Much reasoning.
    High,
}

/// How the model samples.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sampling {
    /// The temperature, when the host takes one.
    pub temperature: Option<f64>,
    /// The most tokens the answer may hold.
    pub max_tokens: Option<u32>,
    /// Where the answer stops.
    pub stop: Vec<String>,
    /// How much the model reasons first, when the caller says; none stated
    /// leaves the host's own default, and the wire writes nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<Reasoning>,
}

/// One call to a host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Call {
    /// The model.
    pub model: Model,
    /// The messages, oldest first.
    pub messages: Vec<Message>,
    /// The tools the model may call.
    pub tools: Vec<ToolDef>,
    /// The shape of the answer.
    pub shape: Shape,
    /// How the model samples.
    pub sampling: Sampling,
    /// Where the request may go.
    pub preferences: Preferences,
}

/// How a turn ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ending {
    /// The model finished saying what it had to say.
    Stop,
    /// The answer reached its token limit, so its text is cut off.
    Length,
    /// The model asked for a tool, and the caller runs it.
    Tool,
    /// The host named an ending this crate does not know; the text is the
    /// host's whole answer as far as the reply says.
    Other,
}

/// What one call used, as the host stated it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    /// The tokens the request used.
    pub input: u64,
    /// The input tokens the host read from its own cache.
    pub cached_input: u64,
    /// The tokens the answer used.
    pub output: u64,
    /// The part of the answer's tokens spent on reasoning.
    pub reasoning: u64,
    /// What the host billed, when its reply says.
    pub cost: Option<f64>,
    /// The company whose machines answered.
    pub provider: Option<String>,
    /// The service tier that answered, when the reply names one.
    pub tier: Option<String>,
}

/// What a host answered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    /// What the model said, when it said anything.
    pub text: Option<String>,
    /// What the model thought, when the host carried it back.
    pub thought: Option<String>,
    /// The tools the model asked to call.
    pub tool_calls: Vec<ToolCall>,
    /// The answer as JSON, when the shape asked for JSON. None when the text
    /// is not JSON: the host answered, so the turn still says what it used.
    pub json: Option<Value>,
    /// The typed answers, when the shape asked for them.
    pub typed: Option<Answers>,
    /// What the call used.
    pub usage: Usage,
    /// How the turn ended.
    pub ended: Ending,
}
