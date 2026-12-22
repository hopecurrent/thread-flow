// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A whole design-loop run, taped: one sentence, a card drafted with a weave,
//! the card made ready, the weave started, the record rested, a branch, the
//! change landed, the person accepted. Every port is taped and the weave port
//! is the fake, so the session is a tape (`WEAVE-port`, `WEAVE-calls`).
//!
//! This is the recording task `A5` plays: it writes
//! `crates/server/tests/spine/design-loop.jsonl` when
//! `THREAD_FLOW_WRITE_TAPES` is set, as `weave_first.rs` writes the
//! `weave-wait` tape. The spine test in `crates/server/tests/spine.rs` reads
//! that tape, plays it back through the deck, and asserts the eight steps in
//! order.
//!
//! A tape's start does not carry the registry, so the folder a code card
//! works in cannot be read back from the tape alone: the spine test builds
//! the same one-folder registry beside the replay, as this test does here.

mod common;

use common::{CHARACTER, Kit, Scratch, at, settings};
use serde_json::json;
use std::sync::{Arc, Mutex};
use thread_flow_domain::resource::Source;
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::Location;
use thread_flow_ports::host::{Ending, FromHost, Outcome, Question};
use thread_flow_ports::weave::Running;
use thread_flow_ports::{DoerId, DoerInfo, Weave};
use thread_flow_protocol::{Action, ActionKind, Intent, Permission, View};
use thread_flow_service::core::{Event, Settings};
use thread_flow_service::fakes::FakeDoers;
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::{Folder, MergePolicy, Registry};
use thread_flow_service::runs::{draft_id, gate_question};
use thread_flow_service::tape::{Start, Tape, TapedSettings};
use thread_flow_service::weave_reading;
use thread_flow_service::weaves::{RecordRead, seen};
use thread_flow_testkit::weave::FakeWeave;

const ADDRESS: &str = "http://127.0.0.1:7733";
const BRIEF: &str = "The spokes are loose.\nDone is a wheel that runs true.";
const CARD: u64 = 0;

/// A weave of made-up states (`WEAVE-no-names`): a start, the state a record
/// moves to, and the state that rests finished.
const WRITTEN: &[u8] = br#"{
  "weavecode": 0.1,
  "start": "quill",
  "why": "Works a sentence out into an order.",
  "state": {
    "quill": { "move": [{ "completed": "vellum" }] },
    "vellum": { "rests": "finished", "why": "The order is written." },
    "blot": { "rests": "returned", "why": "Which word?" },
    "smudge": { "rests": "failed", "why": "The ink ran." }
  }
}"#;

/// The one doer a card may go to: the character, which may write code.
fn the_doers() -> FakeDoers {
    let who = DoerId::Character {
        name: String::from(CHARACTER),
        model: String::from("model"),
    };
    let only = DoerInfo {
        who,
        capabilities: vec![String::from("write code")],
        meets_every_need: false,
        free_now: true,
        cost: 1.0,
    };
    FakeDoers::new(vec![only])
}

/// The settings of a character that may write entries and change files, over
/// a registry that holds one folder.
fn settings_with_folder(folder: &Folder) -> Settings {
    let mut store = MemoryStore::new();
    let mut registry = Registry::load(&store, Vec::new(), Vec::new()).expect("a registry");
    registry
        .add_folder(&mut store, folder.clone(), at())
        .expect("the folder registers");
    Settings {
        permissions: Permissions::for_a_new_character()
            .with(ActionKind::WriteEntry, Permission::Alone)
            .with(ActionKind::ChangeFile, Permission::Alone)
            .with(ActionKind::Publish, Permission::Propose),
        registry: Arc::new(Mutex::new(registry)),
        ..settings()
    }
}

/// The folder a code card works in, in `scratch`.
fn a_folder(scratch: &Scratch) -> Folder {
    let repo = scratch.join("repo");
    std::fs::create_dir_all(&repo).expect("the folder");
    let places = scratch.join("places");
    std::fs::create_dir_all(&places).expect("the place root");
    Folder::new(
        "repo",
        "Repo",
        Location::local(&repo),
        None,
        "main",
        vec![String::from("true")],
        Some(Location::local(&places)),
        MergePolicy::Person,
        Source::User,
    )
    .expect("a folder")
}

fn say(kit: &mut Kit) -> Vec<View> {
    let request = format!("say-{}", kit.host.records().len());
    kit.intent(Intent::Say {
        card: None,
        text: String::from("true the wheel"),
        request,
    })
}

fn draft(kit: &mut Kit) -> Outcome {
    kit.ask_as(
        &draft_id(CARD),
        Question::Draft {
            title: Some(String::from("True the wheel")),
            brief: Some(String::from(BRIEF)),
            needs: None,
            uses: None,
            weave: Some(String::from("wheel")),
        },
    )
}

/// The card maker ends its turn, and the person picks the character and adds
/// the card.
fn add(kit: &mut Kit) -> Vec<View> {
    kit.host_says(FromHost::Settled {
        run: draft_id(CARD),
        ending: Ending::Stopped,
        spent_ms: 0,
    });
    kit.intent(Intent::PickDoer {
        card: CARD,
        doer: thread_flow_protocol::DoerPick::Character {
            name: CHARACTER.to_owned(),
        },
    });
    kit.intent(Intent::AddDraft { card: CARD })
}

/// The record the card waits on moves to `state`, holding an issue, and the
/// core is told of it as the asking loop tells it.
fn rests_in(kit: &mut Kit, fake: &FakeWeave, state: &str) {
    let held = fake.held().remove(0);
    let issue = json!({ "title": "Order 7", "body": "tighten each spoke." });
    let fields = issue.as_object().expect("an object");
    fake.patch(&Running::at(ADDRESS, None), &held.id, fields)
        .expect("the record takes the issue");
    fake.move_to(&held.id, state);
    let reading = weave_reading::read(WRITTEN).expect("the weave reads");
    let seen = seen(&reading, &fake.held().remove(0));
    let read = RecordRead {
        card: CARD,
        weave: String::from("wheel"),
        record: held.id,
        seen,
    };
    kit.handle(Event::Record(read));
}

/// The whole design-loop run, taped.
#[test]
fn a_design_loop_run_tapes_the_whole_spine() {
    let scratch = Scratch::new("design-loop-tape");
    let folder = a_folder(&scratch);
    let fake = FakeWeave::following(WRITTEN);
    let mut kit = common::kit_taped(
        settings_with_folder(&folder),
        vec![Box::new(the_doers())],
        fake.clone(),
    );
    // The recording's forge is the fake, so it must know the folder; the tape
    // does not carry the registry, so the spine test builds the same one.
    kit.folders.register(&folder).expect("the fake folder");
    kit.ready();
    kit.intent(common::add_weave("wheel", ADDRESS, None));
    say(&mut kit);
    draft(&mut kit);
    add(&mut kit);
    // The record the card waits on comes to rest finished, so the doer starts.
    rests_in(&mut kit, &fake, "vellum");
    // The doer's run ends done: its branch is pushed and the folder's gate
    // starts. (The place has nothing to commit, so the commit answers
    // `Nothing` and the push carries the place's head; a commit that made a
    // sha cannot be taped, since `Committed::Sha` is an internally tagged
    // newtype variant serde_json will not write.)
    kit.settle_done(CARD, "I trued the wheel");
    // The gate passes, so the card may be accepted. (Through the deck, not
    // `Kit::ran`, which hands the core the event directly and would keep it
    // off the tape.)
    kit.handle(Event::Ran {
        card: CARD,
        id: gate_question(CARD),
        outcome: Outcome::Ran {
            code: Some(0),
            output: String::from("all good"),
        },
    });
    // The person accepts, and the change lands.
    kit.intent(Intent::Move {
        card: CARD,
        action: Action::Accept,
    });

    // The spine's calls are on the tape.
    let calls: Vec<String> = kit
        .turns()
        .iter()
        .flat_map(|turn| turn.calls.iter())
        .map(|call| call.call.clone())
        .collect();
    for wanted in ["weave.post", "weave.read", "forge.push", "forge.merge"] {
        assert!(
            calls.contains(&String::from(wanted)),
            "the tape holds no {wanted}: {calls:?}"
        );
    }

    if std::env::var_os("THREAD_FLOW_WRITE_TAPES").is_some() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../server/tests/spine/design-loop.jsonl");
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
        let start = Start {
            settings: TapedSettings::from(&settings_with_folder(&folder)),
            doers: 1,
        };
        let tape = Tape::of(start, kit.turns().to_vec());
        // The scratch folder is this desk's, and a committed tape holds no
        // such path: each one is written as `/work/…`, which no machine owns.
        // A path is written with this system's separators in a view and with
        // `/` in a call's own record, so both forms of each are replaced.
        let repo = folder
            .location
            .path()
            .expect("a local folder")
            .to_path_buf();
        let places = folder
            .place_root
            .as_ref()
            .and_then(|place| place.path())
            .expect("a place root")
            .to_path_buf();
        let card_place = places.join(CARD.to_string());
        let mut text = tape.lines().expect("the tape's lines");
        for (path, mark) in [
            (&card_place, "/work/places/0"),
            (&places, "/work/places"),
            (&repo, "/work/repo"),
        ] {
            let shown = path.to_string_lossy().into_owned();
            let back = serde_json::to_string(&shown)
                .expect("a path is JSON")
                .trim_matches('"')
                .to_owned();
            let forward = shown.replace('\\', "/");
            text = text.replace(&back, mark).replace(&forward, mark);
        }
        std::fs::write(&file, text).expect("the tape");
        eprintln!("wrote {}", file.display());
    }
}
