// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The app-level fixture (`crates/testkit/src/hub.rs`): the real hub in this
//! process, over a named model, a working folder, a data folder and a tape.
//! A test starts the hub, says something, and reads the tape back.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use thread_flow_ports::host::Model;
use thread_flow_protocol::Intent;
use thread_flow_service::core::Event;
use thread_flow_testkit::hub::Hub;

/// A folder of the test's own under the system's temporary folder, named for
/// the test so two tests in this binary never share one. The caller removes
/// it; a test that panics leaves one behind.
fn a_folder(test: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("tf-hub-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("the test's folder");
    root
}

/// The model the hub runs over.
fn model() -> Model {
    Model {
        provider: String::from("test"),
        model: String::from("model"),
    }
}

/// The hub starts over a named model, a working folder, a data folder and a
/// tape, and hands the caller the client, the token and the readers.
#[test]
fn the_hub_starts_and_hands_the_client_the_token_and_the_readers() {
    let root = a_folder("starts");
    let folder = root.join("work");
    std::fs::create_dir_all(&folder).expect("the working folder");
    let hub = Hub::start(model(), &folder, root.join("data"));

    assert!(hub.token().len() >= 32, "the token: {:?}", hub.token());
    assert!(
        hub.log()
            .iter()
            .any(|line| line["event"] == "program.started"),
        "the log reader: {:?}",
        hub.log()
    );
    let tape = hub.tape();
    assert_eq!(tape.start.settings.model, Some(model()));
    assert!(
        !tape
            .turns
            .iter()
            .any(|turn| matches!(&turn.event, Event::Intent(Intent::Say { .. }))),
        "nothing was said yet"
    );

    hub.close();
    drop(std::fs::remove_dir_all(&root));
}

/// The hub takes a `say` intent and the tape keeps it, turn by turn.
#[test]
fn the_hub_takes_a_say_intent_and_the_tape_keeps_it() {
    let root = a_folder("say");
    let folder = root.join("work");
    std::fs::create_dir_all(&folder).expect("the working folder");
    let hub = Hub::start(model(), &folder, root.join("data"));

    let sent = hub.client().send(
        Intent::Say {
            card: None,
            text: String::from("hello"),
            request: String::from("the-first-words"),
        },
        Some(String::from("a-screen")),
    );
    assert!(sent, "the hub took the intent");

    // The tape gains its turn once the core has taken the intent.
    let until = Instant::now() + Duration::from_secs(10);
    let tape = loop {
        let tape = hub.tape();
        if tape
            .turns
            .iter()
            .any(|turn| matches!(&turn.event, Event::Intent(Intent::Say { .. })))
        {
            break tape;
        }
        assert!(
            Instant::now() < until,
            "the tape never kept the intent: {tape:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    };

    let said = tape.turns.iter().find_map(|turn| match &turn.event {
        Event::Intent(Intent::Say { text, .. }) => Some(text.as_str()),
        _ => None,
    });
    assert_eq!(said, Some("hello"));
    assert_eq!(tape.start.settings.model, Some(model()));

    hub.close();
    drop(std::fs::remove_dir_all(&root));
}
