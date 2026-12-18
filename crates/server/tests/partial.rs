// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A run's words as the provider writes them (`RUN-partial`): the loop tells
//! the core the words so far, and a tape keeps none of them.

#[path = "common/edges.rs"]
mod edges;
#[path = "common/replay.rs"]
mod replay;

use edges::{Kept, request};
use std::collections::BTreeMap;
use std::sync::Arc;
use thread_flow_inference::{Adapters, Profile, Recorded, profiles};
use thread_flow_ports::host::{Ending, FromHost};
use thread_flow_server::inner::ours::Ours;
use thread_flow_server::inner::{Loop, Stop};
use thread_flow_server::tapes::kept;
use thread_flow_service::core::Event;
use thread_flow_service::tape::Turn;

/// Ollama's streamed answer of a few words, recorded once from
/// `gpt-oss:20b`.
const STREAM: &str = include_str!("../../inference/tests/recordings/ollama-stream.txt");

/// The loop tells the core the words so far from the request's first piece,
/// and the run ends with the whole answer (`RUN-partial`).
#[tokio::test]
async fn the_loop_tells_the_words_so_far_as_the_provider_writes_them() {
    let mut streams = Profile::from_json(profiles::OLLAMA).expect("the ollama profile");
    streams.name = replay::model().provider;
    let host = Adapters::new(
        Arc::new(Recorded::answering(200, STREAM)),
        vec![streams],
        BTreeMap::new(),
    );
    let edges = Arc::new(Kept::default());

    let ran = Ours::new(replay::door(Arc::new(host)))
        .run(
            request(replay::model()),
            Arc::clone(&edges) as _,
            Stop::new(),
        )
        .await;

    let partials = edges.partials();
    assert_eq!(
        (ran.ending, partials.first().map(String::as_str)),
        (
            Ending::Done {
                text: String::from("Hi, how\u{2019}s it going?")
            },
            Some("Hi")
        )
    );
}

/// The turn of one event, with nothing else crossing the edge.
fn turn_of(event: Event) -> Turn {
    Turn {
        event,
        calls: Vec::new(),
        views: Vec::new(),
        faults: Vec::new(),
        alarms: Vec::new(),
    }
}

/// A tape keeps every turn but the words so far, which come as often as the
/// provider writes and never alike twice (`RUN-partial`).
#[test]
fn a_tape_keeps_no_words_so_far() {
    let partial = turn_of(Event::Host(FromHost::Partial {
        run: String::from("card-1"),
        text: String::from("Hi"),
    }));
    let ready = turn_of(Event::Host(FromHost::Ready {
        versions: String::from("test"),
    }));

    assert_eq!((kept(&partial), kept(&ready)), (false, true));
}
