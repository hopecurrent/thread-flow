// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The Settings operations on a weave (`specs/11-weaves.md`, `WEAVE-settings`,
//! `WEAVE-add`, `WEAVE-test`, `WEAVE-remove`): add, test, and remove, through
//! the weave port, what the registry then answers, and the weave rows the
//! Settings view holds (`SET-view`).
//!
//! The port's double is its fake, `thread_flow_testkit::weave::FakeWeave`.

mod common;

use common::at;
use rstest::rstest;
use serde_json::json;
use std::sync::{Arc, Mutex, PoisonError};
use thread_flow_domain::resource::{Kind, Resource, Source};
use thread_flow_persistence::MemoryStore;
use thread_flow_ports::weave::{Fields, Health, Post, Reason, Running};
use thread_flow_ports::{Store, Weave, WeaveError};
use thread_flow_protocol::{
    ErrorKind, Failed, Intent, SettingsOp, View, WeaveInput, WeaveRow, WeaveSettingRow,
    WeaveTestView,
};
use thread_flow_service::core::Settings;
use thread_flow_service::core::{Core, Event};
use thread_flow_service::fakes::{FakeMail, FakeProbe};
use thread_flow_service::resources::{Registry, SettingValue, WeaveBody, WeaveSetting, WeaveTest};
use thread_flow_service::weaves::NotWired;
use thread_flow_testkit::weave::{Asked, Call, FakeWeave};

const ADDRESS: &str = "http://127.0.0.1:7711";

/// A weave of two states, as written: one a record starts in, and one it
/// rests in.
const WRITTEN: &[u8] =
    br#"{"weavecode":0.1,"start":"alpha","state":{"alpha":{"move":[{"completed":"beta"}]},"beta":{"rests":"finished"}}}"#;

/// A fake running weave that answers.
fn answering() -> FakeWeave {
    FakeWeave::following(WRITTEN)
}

/// A fake running weave whose every call that sends a token fails with
/// `reason`, and whose health call fails with it too when it is not about a
/// token.
fn failing(reason: Reason) -> FakeWeave {
    let fake = answering();
    fake.trouble(reason);
    fake
}

/// The fake's log as one call to the design loop's address, naming
/// `token_variable`.
fn one_call(call: Call, token_variable: Option<&str>) -> Vec<Asked> {
    vec![Asked {
        at: Running::at(ADDRESS, token_variable),
        call,
    }]
}

/// A registry and its store, with the port a test hands each operation.
struct Desk {
    registry: Registry,
    store: MemoryStore,
}

impl Desk {
    fn empty() -> Desk {
        Desk {
            registry: Registry::new(Vec::new(), Vec::new()),
            store: MemoryStore::new(),
        }
    }

    fn with_the_loop() -> Desk {
        let mut desk = Desk::empty();
        desk.apply(&answering(), add(input("loop", "Design loop")))
            .expect("add");
        desk
    }

    fn apply(&mut self, port: &dyn Weave, op: SettingsOp) -> Result<(), String> {
        thread_flow_service::settings::apply(
            &mut self.registry,
            &mut self.store,
            &FakeProbe::new(),
            &FakeMail::new(),
            port,
            op,
            at(),
        )
    }

    fn weaves(&self) -> Vec<WeaveBody> {
        self.registry.weaves().to_vec()
    }

    fn last_test(&self) -> Option<WeaveTest> {
        self.registry.weave_test("loop").cloned()
    }

    fn rows(&self) -> Vec<Resource> {
        self.store.resources(Kind::Weave).expect("rows")
    }
}

fn input(id: &str, name: &str) -> WeaveInput {
    WeaveInput {
        id: id.to_owned(),
        name: name.to_owned(),
        address: String::from(ADDRESS),
        token_env: Some(String::from("LOOP_TOKEN")),
        runs: None,
        settings: Vec::new(),
    }
}

fn add(weave: WeaveInput) -> SettingsOp {
    SettingsOp::AddWeave { weave }
}

fn test(id: &str) -> SettingsOp {
    SettingsOp::TestWeave { id: id.to_owned() }
}

fn remove(id: &str) -> SettingsOp {
    SettingsOp::RemoveWeave { id: id.to_owned() }
}

fn the_loop() -> WeaveBody {
    WeaveBody {
        id: String::from("loop"),
        name: String::from("Design loop"),
        address: String::from(ADDRESS),
        token_env: Some(String::from("LOOP_TOKEN")),
        source: Source::User,
        runs: None,
        settings: Vec::new(),
    }
}

/// A core as it starts, with no weave port wired, and the registry it
/// shares with the test.
fn core_not_wired() -> (Core, Arc<Mutex<Registry>>) {
    let registry = Arc::new(Mutex::new(Registry::default()));
    let core = Core::new(
        common::plain_ports(Vec::new()),
        Settings {
            registry: Arc::clone(&registry),
            ..common::settings()
        },
    );
    (core, registry)
}

/// A core over `port`, and the registry it shares with the test.
fn core_over(port: Box<dyn Weave + Send>) -> (Core, Arc<Mutex<Registry>>) {
    let (mut core, registry) = core_not_wired();
    core.set_weave(port);
    (core, registry)
}

/// A core over a port that answers, with the design loop added.
fn core_with_the_loop() -> (Core, Arc<Mutex<Registry>>) {
    let (mut core, registry) = core_over(Box::new(answering()));
    core.handle(Event::Intent(Intent::Settings {
        op: add(input("loop", "Design loop")),
    }));
    (core, registry)
}

fn weaves_of(registry: &Arc<Mutex<Registry>>) -> Vec<WeaveBody> {
    registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .weaves()
        .to_vec()
}

fn answered_with_settings(views: &[View]) -> bool {
    views.iter().any(|view| matches!(view, View::Settings(_)))
}

/// The weave rows of the Settings view among `views`.
fn weave_rows_of(views: Vec<View>) -> Vec<WeaveRow> {
    views
        .into_iter()
        .find_map(|view| match view {
            View::Settings(settings) => Some(settings.weaves),
            _ => None,
        })
        .expect("the Settings view")
}

/// The design loop as the Settings view holds it, not tested.
fn the_loop_row() -> WeaveRow {
    WeaveRow {
        id: String::from("loop"),
        name: String::from("Design loop"),
        address: String::from(ADDRESS),
        token_env: Some(String::from("LOOP_TOKEN")),
        last_test: None,
        runs: None,
        fault: None,
        settings: Vec::new(),
    }
}

fn failure_of(views: Vec<View>) -> Failed {
    views
        .into_iter()
        .find_map(|view| match view {
            View::Failed(failed) => Some(failed),
            _ => None,
        })
        .expect("the Failed view")
}

#[test]
fn weave_settings_an_added_weave_is_in_the_registry_with_its_parts_and_no_test() {
    let desk = Desk::with_the_loop();

    assert_eq!(desk.weaves(), [the_loop()]);
    assert_eq!(desk.last_test(), None);
}

#[test]
fn weave_settings_the_registry_holds_every_weave_in_name_order() {
    let mut desk = Desk::with_the_loop();

    desk.apply(&answering(), add(input("angles", "Angles")))
        .expect("add");

    let ids: Vec<String> = desk.weaves().into_iter().map(|weave| weave.id).collect();
    assert_eq!(ids, ["angles", "loop"]);
}

#[test]
fn weave_settings_a_weave_that_asks_no_token_is_kept_with_no_token_variable() {
    let mut desk = Desk::empty();
    let open = WeaveInput {
        token_env: None,
        ..input("loop", "Design loop")
    };

    desk.apply(&answering(), add(open)).expect("add");

    assert_eq!(desk.weaves()[0].token_env, None);
}

#[test]
fn weave_add_keeps_the_weave_as_a_resource() {
    let desk = Desk::with_the_loop();

    let rows = desk.rows();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, "loop");
    assert_eq!(rows[0].name, "Design loop");
}

#[test]
fn weave_add_asks_the_running_weave_for_its_weave_and_nothing_else() {
    let port = answering();
    let mut desk = Desk::empty();

    desk.apply(&port, add(input("loop", "Design loop")))
        .expect("add");

    assert_eq!(port.log(), one_call(Call::Weave, Some("LOOP_TOKEN")));
}

#[rstest]
#[case(Reason::NoToken)]
#[case(Reason::Unreachable)]
#[case(Reason::TimedOut)]
#[case(Reason::Unauthorized)]
#[case(Reason::Refused)]
#[case(Reason::TooLarge)]
#[case(Reason::Unreadable)]
fn weave_add_a_call_that_fails_refuses_the_add_names_the_reason_and_changes_no_resource(
    #[case] reason: Reason,
) {
    let mut desk = Desk::empty();

    let refusal = desk.apply(&failing(reason), add(input("loop", "Design loop")));

    assert_eq!(
        refusal,
        Err(format!(
            "the weave loop did not give its weave: {reason}: the fake was told to fail as {reason}"
        ))
    );
    assert_eq!(desk.weaves(), []);
    assert_eq!(desk.rows(), []);
}

/// `WEAVE-add`, `WEAVE-read`: a weave whose words do not read is added all
/// the same, its words handed on unparsed. The app parses nothing, so a
/// document it cannot read stays visible rather than refusing the add.
#[test]
fn weave_add_a_weave_whose_words_do_not_read_is_added_all_the_same() {
    let mut desk = Desk::empty();

    let added = desk.apply(
        &FakeWeave::following(b"not a weave"),
        add(input("loop", "Design loop")),
    );

    assert_eq!(added, Ok(()));
    assert_eq!(desk.weaves(), [the_loop()]);
    assert_eq!(desk.rows().len(), 1);
}

#[test]
fn weave_validate_a_weave_that_does_not_fit_is_refused_before_any_call() {
    let port = answering();
    let mut desk = Desk::empty();
    let bad = WeaveInput {
        address: String::from("http://person:word@127.0.0.1:7711"),
        ..input("loop", "Design loop")
    };

    let refusal = desk.apply(&port, add(bad));

    assert_eq!(
        refusal,
        Err(String::from("a weave's address holds a user or a password"))
    );
    assert_eq!(port.log(), []);
    assert_eq!(desk.rows(), []);
}

#[test]
fn weave_add_an_id_already_known_is_refused_and_changes_no_resource() {
    let mut desk = Desk::with_the_loop();
    let before = desk.rows();

    let refusal = desk.apply(&answering(), add(input("loop", "Another")));

    assert_eq!(
        refusal,
        Err(String::from("the weave loop is already known"))
    );
    assert_eq!(desk.rows(), before);
}

#[test]
fn weave_test_makes_the_health_call_and_no_other_and_names_no_token_variable() {
    let port = answering();
    let mut desk = Desk::with_the_loop();

    desk.apply(&port, test("loop")).expect("test");

    assert_eq!(port.log(), one_call(Call::Health, None));
}

#[test]
fn weave_test_an_answer_means_the_weave_is_running() {
    let mut desk = Desk::with_the_loop();
    let port = answering();
    port.says(Health {
        build: String::from("b1"),
        weavecode: String::from("0.1"),
        name: String::from("design-loop"),
        sha256: "0".repeat(64),
    });

    desk.apply(&port, test("loop")).expect("test");

    assert_eq!(
        desk.last_test(),
        Some(WeaveTest {
            ok: true,
            text: String::from("design-loop is running: build b1, weavecode 0.1"),
            at: String::from("2026-11-21T12:00:00Z"),
        })
    );
}

#[test]
fn weave_test_a_call_that_fails_is_a_result_that_names_the_reason() {
    let mut desk = Desk::with_the_loop();

    desk.apply(&failing(Reason::TimedOut), test("loop"))
        .expect("test");

    assert_eq!(
        desk.last_test(),
        Some(WeaveTest {
            ok: false,
            text: String::from("TimedOut: the fake was told to fail as TimedOut"),
            at: String::from("2026-11-21T12:00:00Z"),
        })
    );
}

#[test]
fn weave_test_changes_no_resource() {
    let mut desk = Desk::with_the_loop();
    let before = desk.rows();

    desk.apply(&answering(), test("loop")).expect("test");

    assert_eq!(desk.rows(), before);
}

#[test]
fn weave_test_of_a_weave_that_is_not_there_is_refused_with_no_call() {
    let port = answering();
    let mut desk = Desk::with_the_loop();

    let refusal = desk.apply(&port, test("other"));

    assert_eq!(refusal, Err(String::from("there is no weave other")));
    assert_eq!(port.log(), []);
}

#[test]
fn weave_settings_the_last_test_is_none_once_the_registry_is_loaded_again() {
    let mut desk = Desk::with_the_loop();
    desk.apply(&answering(), test("loop")).expect("test");

    desk.registry = Registry::load(&desk.store, Vec::new(), Vec::new()).expect("load");

    assert_eq!(desk.weaves(), [the_loop()]);
    assert_eq!(desk.last_test(), None);
}

#[test]
fn weave_settings_a_test_result_for_a_weave_that_is_not_there_is_refused() {
    let mut desk = Desk::empty();
    let result = WeaveTest {
        ok: true,
        text: String::from("it answered"),
        at: String::from("2026-11-21T12:00:00Z"),
    };

    let refusal = desk.registry.set_weave_test("loop", result);

    assert_eq!(refusal, Err(String::from("there is no weave loop")));
    assert_eq!(desk.registry.weave_test("loop"), None);
}

#[test]
fn weave_remove_takes_the_weave_from_the_view_and_the_store() {
    let mut desk = Desk::with_the_loop();

    desk.apply(&answering(), remove("loop")).expect("remove");

    assert_eq!(desk.weaves(), []);
    assert_eq!(desk.rows(), []);
}

#[test]
fn weave_remove_sends_nothing_to_the_running_weave() {
    let port = answering();
    let mut desk = Desk::with_the_loop();

    desk.apply(&port, remove("loop")).expect("remove");

    assert_eq!(port.log(), []);
}

#[test]
fn weave_remove_of_a_weave_that_is_not_there_is_refused() {
    let mut desk = Desk::with_the_loop();

    let refusal = desk.apply(&answering(), remove("other"));

    assert_eq!(refusal, Err(String::from("there is no weave other")));
    assert_eq!(desk.weaves(), [the_loop()]);
}

#[test]
fn weave_remove_drops_the_last_test_so_a_weave_added_again_has_none() {
    let mut desk = Desk::with_the_loop();
    desk.apply(&answering(), test("loop")).expect("test");
    desk.apply(&answering(), remove("loop")).expect("remove");

    desk.apply(&answering(), add(input("loop", "Design loop")))
        .expect("add again");

    assert_eq!(desk.last_test(), None);
}

#[test]
fn weave_settings_the_settings_intent_adds_a_weave_and_answers_the_settings_view() {
    let (mut core, registry) = core_over(Box::new(answering()));

    let views = core.handle(Event::Intent(Intent::Settings {
        op: add(input("loop", "Design loop")),
    }));

    assert!(answered_with_settings(&views));
    assert_eq!(weaves_of(&registry), [the_loop()]);
}

#[test]
fn weave_settings_the_settings_intent_tests_a_weave_and_keeps_the_result() {
    let (mut core, registry) = core_with_the_loop();

    let views = core.handle(Event::Intent(Intent::Settings { op: test("loop") }));

    assert!(answered_with_settings(&views));
    assert_eq!(
        registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .weave_test("loop")
            .map(|result| result.ok),
        Some(true)
    );
}

#[test]
fn weave_settings_the_settings_intent_removes_a_weave() {
    let (mut core, registry) = core_with_the_loop();

    let views = core.handle(Event::Intent(Intent::Settings { op: remove("loop") }));

    assert!(answered_with_settings(&views));
    assert_eq!(weaves_of(&registry), []);
}

#[test]
fn weave_settings_the_settings_view_holds_an_added_weave_with_its_parts_and_no_test() {
    let (mut core, _registry) = core_over(Box::new(answering()));

    let views = core.handle(Event::Intent(Intent::Settings {
        op: add(input("loop", "Design loop")),
    }));

    assert_eq!(weave_rows_of(views), [the_loop_row()]);
}

#[test]
fn set_view_the_settings_view_holds_every_weave_in_name_order() {
    let (mut core, _registry) = core_with_the_loop();

    let views = core.handle(Event::Intent(Intent::Settings {
        op: add(input("angles", "Angles")),
    }));

    let ids: Vec<String> = weave_rows_of(views).into_iter().map(|row| row.id).collect();
    assert_eq!(ids, ["angles", "loop"]);
}

#[test]
fn weave_settings_the_settings_view_holds_the_result_of_a_weave_s_last_test() {
    let (mut core, _registry) = core_with_the_loop();

    let views = core.handle(Event::Intent(Intent::Settings { op: test("loop") }));

    assert_eq!(
        weave_rows_of(views)[0].last_test,
        Some(WeaveTestView {
            ok: true,
            text: String::from("fake is running: build fake, weavecode 0.1"),
            at: String::from("2026-11-21T12:00:00Z"),
        })
    );
}

#[test]
fn weave_settings_the_settings_view_holds_no_token_variable_for_a_weave_that_asks_no_token() {
    let (mut core, _registry) = core_over(Box::new(answering()));
    let open = WeaveInput {
        token_env: None,
        ..input("loop", "Design loop")
    };

    let views = core.handle(Event::Intent(Intent::Settings { op: add(open) }));

    assert_eq!(weave_rows_of(views)[0].token_env, None);
}

#[test]
fn weave_token_a_weave_row_crosses_with_the_name_of_its_token_variable_and_its_last_test() {
    common::round_trip(
        &WeaveRow {
            last_test: Some(WeaveTestView {
                ok: false,
                text: String::from("TimedOut: no answer"),
                at: String::from("2026-11-21T12:00:00Z"),
            }),
            ..the_loop_row()
        },
        &json!({
            "id": "loop",
            "name": "Design loop",
            "address": ADDRESS,
            "tokenEnv": "LOOP_TOKEN",
            "lastTest": {
                "ok": false,
                "text": "TimedOut: no answer",
                "at": "2026-11-21T12:00:00Z",
            },
        }),
    );
}

#[test]
fn weave_settings_a_weave_row_leaves_out_the_token_variable_and_the_test_it_does_not_have() {
    common::round_trip(
        &WeaveRow {
            token_env: None,
            ..the_loop_row()
        },
        &json!({"id": "loop", "name": "Design loop", "address": ADDRESS}),
    );
}

#[test]
fn weave_add_a_core_whose_port_is_not_wired_refuses_the_add_with_a_failed_view_and_keeps_no_weave()
{
    let (mut core, registry) = core_not_wired();

    let refused = core.handle(Event::Intent(Intent::Settings {
        op: add(input("loop", "Design loop")),
    }));

    assert_eq!(
        failure_of(refused),
        Failed {
            error: ErrorKind::SettingsFailed,
            text: String::from(
                "the weave loop did not give its weave: Unreachable: the weave port is not wired yet"
            ),
        }
    );
    assert_eq!(weaves_of(&registry), []);
}

#[test]
fn weave_error_a_port_that_is_not_wired_fails_every_call_as_unreachable() {
    let at = Running::at(ADDRESS, None);
    let unreachable = WeaveError::new(Reason::Unreachable, "the weave port is not wired yet");

    assert_eq!(NotWired.health(&at), Err(unreachable.clone()));
    assert_eq!(NotWired.weave(&at), Err(unreachable.clone()));
    assert_eq!(
        NotWired.post(&at, &Post::to_start(Fields::new(), "key")),
        Err(unreachable.clone())
    );
    assert_eq!(NotWired.record(&at, "r1"), Err(unreachable.clone()));
    assert_eq!(
        NotWired.patch(&at, "r1", &Fields::new()),
        Err(unreachable.clone())
    );
    assert_eq!(NotWired.records(&at, "start"), Err(unreachable));
}

#[test]
fn weave_settings_the_add_operation_crosses_as_add_weave_with_the_weave_s_parts() {
    common::round_trip(
        &add(input("loop", "Design loop")),
        &json!({
            "kind": "add-weave",
            "weave": {
                "id": "loop",
                "name": "Design loop",
                "address": ADDRESS,
                "tokenEnv": "LOOP_TOKEN",
            },
        }),
    );
}

#[test]
fn weave_settings_the_test_operation_crosses_as_test_weave_with_the_id() {
    common::round_trip(&test("loop"), &json!({"kind": "test-weave", "id": "loop"}));
}

#[test]
fn weave_settings_the_remove_operation_crosses_as_remove_weave_with_the_id() {
    common::round_trip(
        &remove("loop"),
        &json!({"kind": "remove-weave", "id": "loop"}),
    );
}

/// Two settings as the person adds them: one typed, one a secret by its
/// variable.
fn two_settings() -> Vec<WeaveSettingRow> {
    vec![
        WeaveSettingRow::Typed {
            name: String::from("SERVICE_URL"),
            value: String::from("http://127.0.0.1:9000"),
        },
        WeaveSettingRow::Secret {
            name: String::from("SERVICE_KEY"),
            variable: String::from("SERVICE_API_KEY"),
        },
    ]
}

#[test]
fn weave_env_an_added_weave_keeps_its_settings_in_the_person_s_order() {
    let mut desk = Desk::empty();
    let with = WeaveInput {
        settings: two_settings(),
        ..input("loop", "Design loop")
    };

    desk.apply(&answering(), add(with)).expect("add");

    assert_eq!(
        desk.weaves()[0].settings,
        [
            WeaveSetting::typed("SERVICE_URL", "http://127.0.0.1:9000"),
            WeaveSetting::secret("SERVICE_KEY", "SERVICE_API_KEY"),
        ]
    );
}

#[test]
fn weave_env_the_settings_view_holds_a_weave_s_settings_and_a_secret_by_its_variable() {
    let (mut core, _registry) = core_over(Box::new(answering()));
    let with = WeaveInput {
        settings: two_settings(),
        ..input("loop", "Design loop")
    };

    let views = core.handle(Event::Intent(Intent::Settings { op: add(with) }));

    assert_eq!(weave_rows_of(views)[0].settings, two_settings());
}

#[test]
fn weave_validate_a_weave_whose_settings_the_service_refuses_is_not_added() {
    let mut desk = Desk::empty();
    let twice = WeaveInput {
        settings: vec![
            WeaveSettingRow::Typed {
                name: String::from("SERVICE_URL"),
                value: String::from("one"),
            },
            WeaveSettingRow::Secret {
                name: String::from("SERVICE_URL"),
                variable: String::from("SERVICE_API_KEY"),
            },
        ],
        ..input("loop", "Design loop")
    };

    let refusal = desk.apply(&answering(), add(twice));

    assert_eq!(
        refusal,
        Err(String::from("two settings are named SERVICE_URL"))
    );
    assert_eq!(desk.weaves(), []);
}

#[test]
fn weave_env_a_weave_row_crosses_with_its_settings_each_by_its_kind() {
    common::round_trip(
        &WeaveRow {
            settings: two_settings(),
            ..the_loop_row()
        },
        &json!({
            "id": "loop",
            "name": "Design loop",
            "address": ADDRESS,
            "tokenEnv": "LOOP_TOKEN",
            "settings": [
                {"kind": "typed", "name": "SERVICE_URL", "value": "http://127.0.0.1:9000"},
                {"kind": "secret", "name": "SERVICE_KEY", "variable": "SERVICE_API_KEY"},
            ],
        }),
    );
}

/// The two settings the program fills from the app's model, as the person
/// adds them: each a name and no value.
fn the_model_settings() -> Vec<WeaveSettingRow> {
    vec![
        WeaveSettingRow::ModelAddress {
            name: String::from("BASE_URL"),
        },
        WeaveSettingRow::ModelName {
            name: String::from("MODEL"),
        },
    ]
}

#[test]
fn weave_start_env_model_an_added_weave_keeps_the_model_kinds_with_no_value() {
    let mut desk = Desk::empty();
    let with = WeaveInput {
        settings: the_model_settings(),
        ..input("loop", "Design loop")
    };

    desk.apply(&answering(), add(with)).expect("add");

    assert_eq!(
        desk.weaves()[0].settings,
        [
            WeaveSetting {
                name: String::from("BASE_URL"),
                value: SettingValue::ModelAddress,
            },
            WeaveSetting {
                name: String::from("MODEL"),
                value: SettingValue::ModelName,
            },
        ]
    );
}

#[test]
fn weave_start_env_model_the_settings_view_holds_the_model_kinds_by_their_word() {
    let (mut core, _registry) = core_over(Box::new(answering()));
    let with = WeaveInput {
        settings: the_model_settings(),
        ..input("loop", "Design loop")
    };

    let views = core.handle(Event::Intent(Intent::Settings { op: add(with) }));

    assert_eq!(weave_rows_of(views)[0].settings, the_model_settings());
}
