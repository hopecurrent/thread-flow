// SPDX-License-Identifier: LicenseRef-Proprietary
//! The wire to a model host: one call in, one turn out.
//!
//! This crate holds what calling a model needs and nothing else. A [`Call`]
//! names a [`Profile`], a model, the messages, the tools, the answer's shape,
//! the sampling, the serving preferences, and a [`Stop`]. A [`Turn`] comes
//! back with its text, its tool calls, its usage, and how it ended. A call
//! that cannot be made comes back as a [`Failed`] that names its reason, so a
//! caller can fall back.
//!
//! What this crate must not know, from: the store, the
//! card, the character, the money, the thread, and the word thread-flow. A
//! policy such as ZDR or the class of the data arrives as a field of the
//! call; this crate obeys the field and decides nothing.
//!
//! # How the work splits
//!
//! Each part sits in its own file, so a session can own one at a time:
//! [`call`] holds the request and the turn, [`failed`] the reasons a call
//! ends, [`profile`] what a host states about itself, [`port`] the trait and
//! the stop, [`fake`] the double the tests use, [`wire`] the adapter for
//! OpenAI's chat completions, and [`profiles`] the hosts thread-flow knows,
//! one small file each.

pub mod call;
pub mod catalog;
pub mod failed;
pub mod fake;
pub mod port;
pub mod profile;
pub mod profiles;
pub mod wire;

pub use call::{
    Answer, Answers, Call, Ending, MaxPrice, Message, Model, Part, Preferences, Question,
    QuestionKind, Reasoning, Role, Sampling, Shape, ToolCall, ToolDef, Turn, Usage,
};
pub use catalog::{Catalog, Price};
pub use failed::Failed;
pub use fake::FakeProviders;
pub use port::{Hear, Providers, Stop};
pub use profile::{Api, BadProfile, ContextFrom, EffortField, Profile, Quirks};
pub use wire::Adapters;
pub use wire::recorded::{Keep, Recorded, Recording};
pub use wire::{Lines, Reply, Request, Wire};
