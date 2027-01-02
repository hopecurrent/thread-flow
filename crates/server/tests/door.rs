// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The core in this process, behind its door, as the desktop shell holds it:
//! the composition root opened with no listener, intents handed in, and the
//! views read back, each to the screen it answers (`CORE-door`,
//! `CORE-screen`). The weave tests reach a stand-in weave on the loopback
//! address through the adapter the root made (`WEAVE-adapter`); none uses a
//! real `stol` or the network.

mod common;

use common::Scratch;
use common::far::Far;
use serde_json::Value;
use std::time::Duration;
use thread_flow_ports::weave::LONGEST_WAIT;
use thread_flow_protocol::{DoerChoice, Intent, SettingsOp, ViewRef, WeaveInput};
use thread_flow_server::args::Options;
use thread_flow_server::asking::TURN;
use thread_flow_server::http::Sent;
use thread_flow_server::log::FileSlot;
use thread_flow_server::run::{self, Door};
use thread_flow_service::weaves::FIRST_CHECK;
use tokio::sync::broadcast::Receiver;

/// The core opened in a fresh data folder, with no model and no listener.
fn door(test: &str) -> (Scratch, Door) {
    door_keeping(test, false)
}

/// The same, keeping a tape of the session when `tape` says so.
fn door_keeping(test: &str, tape: bool) -> (Scratch, Door) {
    let scratch = Scratch::new(test);
    let mut options = Options::with_defaults(scratch.join("data"));
    options.tape = tape;
    options.folder = Some(scratch.join("work"));
    options.token = Some(String::from("a-door-test-token-0123456789abcdef"));
    options.design_loop = Some(thread_flow_testkit::scaffold::design_loop_place(
        &scratch.join("a-place-that-holds-the-weave"),
    ));
    let door = run::open(&options, &FileSlot::default()).expect("the core opens");
    (scratch, door)
}

/// The longest the product takes to answer a wait: the asking loop's first
/// read comes [`FIRST_CHECK`] after the wait is entered, the loop notices it
/// within [`TURN`], and the read itself waits at most [`LONGEST_WAIT`]
/// (`WEAVE-ask-backoff`, `WEAVE-ask-again`). The same wait covers a call the
/// core makes to a running weave, as adding one does. A test that waits less
/// can fail on a loaded system for timing alone: a refused loopback
/// connection is retried for about two seconds on Windows
/// (`specs/11-weaves.md`, `WEAVE-error`).
fn a_read() -> Duration {
    FIRST_CHECK + TURN + LONGEST_WAIT
}

/// The next view on `views`, waiting at most the product's own longest read,
/// and naming the view it waited for when none came.
fn next(door: &Door, views: &mut Receiver<Sent>, waiting_for: &str) -> Sent {
    door.runtime().block_on(async {
        tokio::time::timeout(a_read(), views.recv())
            .await
            .unwrap_or_else(|_| {
                panic!(
                    "no {waiting_for} view came within {:?}: the core was still waiting on a weave",
                    a_read()
                )
            })
            .expect("the views are still going")
    })
}

/// The next view on `views` of `kind`, as JSON, skipping the others.
fn next_of(door: &Door, views: &mut Receiver<Sent>, kind: &str) -> (Option<String>, Value) {
    loop {
        let sent = next(door, views, kind);
        let view: Value = serde_json::from_str(&sent.view).expect("a view is JSON");
        if view["kind"] == kind {
            return (sent.screen, view);
        }
    }
}

fn show_list() -> Intent {
    Intent::Show {
        view: ViewRef::List,
    }
}

/// A view is one screen's whole content, as a snapshot (`CORE-whole`).
#[test]
fn a_shown_screen_is_answered_with_its_view() {
    let (_scratch, door) = door("door-show");
    let mut views = door.views();
    assert!(door.send(show_list(), Some(String::from("page-1"))));
    let (_, view) = next_of(&door, &mut views, "list");
    assert_eq!(view["cards"], Value::Array(Vec::new()));
    door.close();
}

/// The wrapper carries the door asynchronously, and the answer travels back to the
/// screen that asked (`CORE-async`).
#[test]
fn the_answer_goes_to_the_screen_that_asked() {
    let (_scratch, door) = door("door-screen");
    let mut views = door.views();
    door.send(show_list(), Some(String::from("page-1")));
    let (screen, _) = next_of(&door, &mut views, "list");
    assert_eq!(screen.as_deref(), Some("page-1"));
    door.close();
}

#[test]
fn a_new_card_is_on_the_list() {
    let (_scratch, door) = door("door-new-card");
    let mut views = door.views();
    door.send(
        Intent::NewCard {
            what: String::from("Water the plants"),
            doer: DoerChoice::Person,
            waits_on: Vec::new(),
            request: String::from("door-1"),
        },
        Some(String::from("page-1")),
    );
    let (_, went) = next_of(&door, &mut views, "go");
    assert_eq!(went["view"]["number"], 0);
    door.send(show_list(), Some(String::from("page-1")));
    let (_, view) = next_of(&door, &mut views, "list");
    assert_eq!(view["cards"][0]["what"], "Water the plants");
    door.close();
}

#[test]
fn a_closed_door_takes_no_intent() {
    let (_scratch, door) = door("door-closed");
    door.close();
    assert!(!door.send(show_list(), None));
}

#[test]
fn closing_twice_is_closing_once() {
    let (_scratch, door) = door("door-twice");
    door.close();
    door.close();
    assert!(!door.send(show_list(), None));
}

/// The id of the weave these tests add.
const LOOP: &str = "loop";

/// The settings intent that adds a weave answering at `address`, asking no
/// token.
fn add_weave(address: &str) -> Intent {
    Intent::Settings {
        op: SettingsOp::AddWeave {
            weave: WeaveInput {
                id: String::from(LOOP),
                name: String::from("The loop"),
                address: address.to_owned(),
                token_env: None,
                runs: None,
                settings: Vec::new(),
            },
        },
    }
}

fn test_weave() -> Intent {
    Intent::Settings {
        op: SettingsOp::TestWeave {
            id: String::from(LOOP),
        },
    }
}

/// The real core behind its door, with a stand-in weave running on a runtime
/// of its own and added to the core through a settings intent.
struct Woven {
    _scratch: Scratch,
    door: Door,
    views: Receiver<Sent>,
    /// The stand-in's runtime: dropping it stops the stand-in.
    far: tokio::runtime::Runtime,
    address: String,
    /// The weave's row in the Settings view the add answered with.
    added: Value,
}

impl Woven {
    fn up(test: &str) -> Woven {
        let (scratch, door) = door(test);
        let far = tokio::runtime::Runtime::new().expect("a runtime");
        let (_, address) = Far::stand(&far, false);
        let mut views = door.views();
        door.send(add_weave(&address), Some(String::from("page-1")));
        let (_, answered) = next_of(&door, &mut views, "settings");
        Woven {
            _scratch: scratch,
            door,
            views,
            far,
            address,
            added: row(&answered),
        }
    }

    /// Tests the weave through a settings intent, and gives the result in
    /// the Settings view the core answers with.
    fn tested(mut self) -> Value {
        self.door.send(test_weave(), Some(String::from("page-1")));
        let (_, answered) = next_of(&self.door, &mut self.views, "settings");
        self.door.close();
        row(&answered)["lastTest"].clone()
    }
}

/// The row of the stand-in weave in a `Settings` view, by its id: the view
/// holds every weave the registry has, the builtin ones too.
fn row(view: &Value) -> Value {
    view["weaves"]
        .as_array()
        .and_then(|rows| rows.iter().find(|one| one["id"] == LOOP))
        .cloned()
        .expect("the stand-in weave's row")
}

impl Woven {
    /// Makes a card, sends it to the weave, and gives the card's view once
    /// it shows the state the running weave answered the record in.
    fn sent_and_read(mut self) -> Value {
        let page = || Some(String::from("page-1"));
        let card = Intent::NewCard {
            what: String::from("Weigh the parcel"),
            doer: DoerChoice::Person,
            waits_on: Vec::new(),
            request: String::from("door-weave-1"),
        };
        self.door.send(card, page());
        next_of(&self.door, &mut self.views, "go");
        let send = Intent::SendToWeave {
            card: 0,
            weave: String::from(LOOP),
        };
        self.door.send(send, page());
        next_of(&self.door, &mut self.views, "card");
        let show = Intent::Show {
            view: ViewRef::Card { number: 0 },
        };
        let shown = loop {
            next_of(&self.door, &mut self.views, "changed");
            self.door.send(show.clone(), page());
            let (_, view) = next_of(&self.door, &mut self.views, "card");
            if view["weave"]["state"].is_string() {
                break view;
            }
        };
        self.door.close();
        shown
    }
}

/// `WEAVE-ask-again`, `WEAVE-ask-tell`: in the real server, the loop the
/// root started reads the record of a card that waits, through the adapter,
/// and tells the core, so the card's view shows the state the running weave
/// answered. The stand-in's weave rests where a record starts, so the wait
/// ends too.
#[test]
fn weave_ask_again_the_root_reads_the_record_of_a_card_that_waits() {
    let woven = Woven::up("door-weave-read");
    let card = woven.sent_and_read();
    assert_eq!(
        (&card["weave"]["state"], &card["wait"]),
        (&Value::from("alpha"), &Value::Null),
        "{card}"
    );
}

/// `WEAVE-adapter`, `WEAVE-add`: in the real server, adding a weave fetches
/// it from the running weave and reads it, and the registry then holds it.
/// The core calls the adapter on a thread where blocking is allowed, or no
/// view would come.
#[test]
fn weave_adapter_the_root_adds_a_weave_it_fetched_from_the_running_weave() {
    let woven = Woven::up("door-weave-add");
    assert_eq!(
        (&woven.added["id"], &woven.added["address"]),
        (&Value::from(LOOP), &Value::from(woven.address.as_str())),
        "{}",
        woven.added
    );
    woven.door.close();
}

/// `WEAVE-adapter`, `WEAVE-test`: in the real server, testing a weave asks
/// the running weave's health, and an answer is an ok result.
#[test]
fn weave_adapter_the_root_tests_a_weave_by_its_health() {
    let woven = Woven::up("door-weave-test");
    let result = woven.tested();
    let text = result["text"].as_str().expect("a text");
    assert_eq!(
        (result["ok"].as_bool(), text.contains("is running")),
        (Some(true), true),
        "{result}"
    );
}

/// `WEAVE-adapter`, `WEAVE-test`: with the running weave gone, the test's
/// result is a failure that names the reason.
#[test]
fn weave_adapter_the_root_names_why_the_test_of_a_stopped_weave_failed() {
    let mut woven = Woven::up("door-weave-gone");
    drop(std::mem::replace(
        &mut woven.far,
        tokio::runtime::Runtime::new().expect("a runtime"),
    ));
    let result = woven.tested();
    let text = result["text"].as_str().expect("a text");
    assert_eq!(
        (result["ok"].as_bool(), text.starts_with("Unreachable: ")),
        (Some(false), true),
        "{result}"
    );
}

/// `WEAVE-adapter`: a session that keeps a tape is handed no adapter, so it
/// sends a running weave nothing and the add fails, as its replay would.
#[test]
fn weave_adapter_a_session_that_keeps_a_tape_reaches_no_weave() {
    let (_scratch, door) = door_keeping("door-weave-tape", true);
    let far = tokio::runtime::Runtime::new().expect("a runtime");
    let (stood, address) = Far::stand(&far, false);
    let mut views = door.views();
    door.send(add_weave(&address), Some(String::from("page-1")));
    let (_, view) = next_of(&door, &mut views, "failed");
    let asked = stood.seen.lock().expect("the stand-in's log").len();
    assert_eq!(
        (view["error"].as_str(), asked),
        (Some("settings-failed"), 0),
        "{view}"
    );
    door.close();
}

/// `KB-start`: after a start the program's own words are laid out under the
/// data folder, and the knowledge index's file is there too, outside the
/// covered folder.
#[test]
fn kb_start_lays_out_the_own_words_and_opens_the_index_under_the_data_folder() {
    let (scratch, door) = door("door-kb-start");
    let data = scratch.join("data");
    let own_words = data.join(thread_flow_server::registry::OWN_WORDS_FOLDER);
    let shipped: Vec<&str> = thread_flow_server::own_words::documents()
        .expect("the documents read")
        .iter()
        .map(|document| document.name)
        .collect();
    let laid: Vec<bool> = shipped
        .iter()
        .map(|name| own_words.join(name).is_file())
        .collect();
    let index = data.join(run::KNOWLEDGE_INDEX);
    assert_eq!(
        (laid, index.is_file(), index.starts_with(&own_words)),
        (vec![true; shipped.len()], true, false),
        "{shipped:?}"
    );
    door.close();
}

/// `KB-builtin`: after a start the registry holds the base over the
/// program's own words, built in, over the one document set laid out under
/// the data folder, and not among the person's bases.
#[test]
fn kb_builtin_the_own_words_base_is_in_the_registry_after_a_start() {
    use thread_flow_domain::resource::Source;
    use thread_flow_server::registry::{OWN_WORDS, OWN_WORDS_FOLDER};
    let (_scratch, door) = door("door-kb-builtin");
    let registry = door.registry();
    let registry = registry.lock().expect("the registry");
    let base = registry.builtin_base(OWN_WORDS).expect("the built-in base");
    let covered: Vec<&str> = base.folders.iter().map(|one| one.folder.as_str()).collect();
    let set = registry
        .document_set(OWN_WORDS)
        .map(std::path::Path::to_path_buf);
    assert_eq!(
        (
            base.source,
            covered,
            set.map(|path| path.is_dir() && path.ends_with(OWN_WORDS_FOLDER)),
            registry.knowledge_base(OWN_WORDS).is_none(),
        ),
        (Source::Builtin, vec![OWN_WORDS], Some(true), true),
    );
    drop(registry);
    door.close();
}

/// The core opened over the data folder in `scratch`, again each call.
fn door_over(scratch: &Scratch) -> Door {
    let mut options = Options::with_defaults(scratch.join("data"));
    options.folder = Some(scratch.join("work"));
    options.token = Some(String::from("a-door-test-token-0123456789abcdef"));
    options.design_loop = Some(thread_flow_testkit::scaffold::design_loop_place(
        &scratch.join("a-place-that-holds-the-weave"),
    ));
    run::open(&options, &FileSlot::default()).expect("the core opens")
}

/// `KB-start`: once the start's index run ends, a word from the glossary
/// finds a passage in the own-words folder, at the revision of the shipped
/// documents.
#[test]
fn kb_start_indexes_the_own_words_so_a_glossary_word_is_found() {
    use thread_flow_ports::knowledge::Knowledge as _;
    use thread_flow_server::registry::OWN_WORDS;
    let (_scratch, door) = door("door-kb-indexed");
    let did = door.indexed().expect("the index run ends");
    let knowledge = door.knowledge();
    let index = knowledge.lock().expect("the index");
    let hits = index.search(OWN_WORDS, "maildir", 20).expect("the search");
    let revision = thread_flow_server::own_words::revision().expect("the revision");
    let glossary = hits
        .iter()
        .find(|hit| hit.folder == OWN_WORDS && hit.path == "glossary.md");
    assert_eq!(
        (
            did.folders,
            did.rebuilt,
            did.passages > 0,
            glossary.map(|hit| hit.rev.as_str())
        ),
        (1, 1, true, Some(revision.as_str())),
        "{hits:?}"
    );
    drop(index);
    door.close();
}

/// `KB-start`: a second start at the same build indexes nothing again: the
/// folder's revision stands, and the passages stay as they were.
#[test]
fn kb_start_a_second_start_at_the_same_build_rebuilds_nothing() {
    use thread_flow_ports::knowledge::Knowledge as _;
    use thread_flow_server::registry::OWN_WORDS;
    let scratch = Scratch::new("door-kb-again");
    let first = door_over(&scratch);
    let once = first.indexed().expect("the first run ends");
    first.close();
    drop(first);
    let second = door_over(&scratch);
    let again = second.indexed().expect("the second run ends");
    let knowledge = second.knowledge();
    let state = knowledge
        .lock()
        .expect("the index")
        .state(OWN_WORDS)
        .expect("the state");
    let revision = thread_flow_server::own_words::revision().expect("the revision");
    assert_eq!(
        (
            once.rebuilt,
            again.rebuilt,
            again.passages,
            state.rev_of(OWN_WORDS).cloned()
        ),
        (1, 0, once.passages, Some(revision)),
    );
    second.close();
}

/// `KB-builtin`: a built-in base ships once, and only over a folder that
/// exists.
#[test]
fn kb_builtin_a_base_ships_once_and_only_over_a_folder_that_exists() {
    use thread_flow_server::registry::own_words_base;
    use thread_flow_service::resources::Registry;
    let scratch = Scratch::new("door-kb-builtin-once");
    let mut registry = Registry::new(Vec::new(), Vec::new());
    let missing = registry.ship_knowledge(
        own_words_base().expect("the base"),
        &scratch.join("not-there"),
    );
    std::fs::create_dir_all(scratch.join("set")).expect("the folder can be made");
    let first = registry.ship_knowledge(own_words_base().expect("the base"), &scratch.join("set"));
    let second = registry.ship_knowledge(own_words_base().expect("the base"), &scratch.join("set"));
    assert_eq!(
        (missing.is_err(), first, second.is_err()),
        (true, Ok(()), true)
    );
}
