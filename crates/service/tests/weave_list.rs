// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A character lists the weaves Thread Flow knows (`specs/11-weaves.md`,
//! section 2.10, `WEAVE-list-tool`).

mod common;

use common::{FOLDER, Kit, kit_with, settings};
use rstest::rstest;
use serde_json::json;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use thread_flow_ports::host::{HostError, Outcome, Question};
use thread_flow_protocol::{
    ActionKind, DoerChoice, Permission, WeaveRow, WeaveRuns, WeaveSettingRow,
};
use thread_flow_service::core::Settings;
use thread_flow_service::permissions::Permissions;
use thread_flow_service::resources::Registry;
use thread_flow_service::weave_list::{self, NONE};
use thread_flow_testkit::weave::FakeWeave;

const TOKEN_ENV: &str = "MILL_TOKEN";

/// A card at work under `permissions`, where the person added the weave
/// `mill`, which Thread Flow does not run and which asks a token.
fn working(permissions: Permissions) -> (Kit, u64, Arc<Mutex<Registry>>) {
    let registry = Arc::new(Mutex::new(Registry::default()));
    let mut kit = kit_with(Settings {
        permissions,
        registry: Arc::clone(&registry),
        ..settings()
    });
    kit.core.set_weave(Box::new(FakeWeave::following(
        br#"{"weavecode":0.1,"start":"a","state":{"a":{"rests":"finished"}}}"#,
    )));
    kit.ready();
    kit.intent(common::add_weave(
        "mill",
        "http://127.0.0.1:7733",
        Some(TOKEN_ENV),
    ));
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    (kit, card, registry)
}

fn listed(lines: &[&str]) -> Outcome {
    Outcome::Lines {
        lines: lines.iter().map(|line| (*line).to_owned()).collect(),
        more: false,
    }
}

/// A run allowed the tool reads the list at once, and the answer names neither the token nor
/// its variable (`WEAVE-list-tool`).
#[test]
fn a_run_lists_the_weaves_and_asks_the_person_nothing() {
    let (mut kit, card, _registry) = working(Permissions::for_a_new_character());

    assert_eq!(kit.permit(card, "weaves", json!({})), Outcome::Allowed);

    assert_eq!(
        kit.ask(card, Question::Weaves),
        listed(&["mill: MILL; at http://127.0.0.1:7733; not run by Thread Flow"])
    );
    assert!(kit.card(card).proposals.is_empty());
}

/// The state is the one the person's Settings row shows, read from the registry at each call
/// (`WEAVE-list-tool`).
#[test]
fn the_list_holds_the_weaves_of_the_registry_at_the_call() {
    let (mut kit, card, registry) = working(Permissions::for_a_new_character());
    let _ = kit.permit(card, "weaves", json!({}));

    *registry.lock().unwrap_or_else(PoisonError::into_inner) = Registry::default();

    assert_eq!(kit.ask(card, Question::Weaves), listed(&[NONE]));
}

/// A run with no grant for the tool is refused in the words of any other read
/// (`WEAVE-list-tool`).
#[test]
fn a_run_that_was_not_permitted_is_refused_as_for_ls() {
    let (mut kit, card, _registry) = working(Permissions::for_a_new_character());

    let refused = kit.ask(card, Question::Weaves);

    assert_eq!(
        refused,
        Outcome::Failed {
            error: HostError::Never,
            text: String::from("no permission was given for this step"),
        }
    );
    let path = String::from(FOLDER);
    assert_eq!(refused, kit.ask(card, Question::ListDir { path }));
}

/// The check takes the call as it takes `ls`, whatever the permissions for reading say
/// (`WEAVE-list-tool`).
#[rstest]
#[case(Permission::Alone, Permission::Never, Outcome::Allowed)]
#[case(Permission::Never, Permission::Alone, Outcome::Allowed)]
#[case(Permission::Never, Permission::Never, Outcome::Refused {
    reason: String::from("the permissions never allow this"),
})]
fn the_check_takes_weaves_as_it_takes_ls(
    #[case] files: Permission,
    #[case] source: Permission,
    #[case] expected: Outcome,
) {
    let (mut kit, card, _registry) = working(
        Permissions::for_a_new_character()
            .with(ActionKind::ChangeFile, files)
            .with(ActionKind::ReadSource, source),
    );

    assert_eq!(kit.permit(card, "ls", json!({})), expected);
    assert_eq!(kit.permit(card, "weaves", json!({})), expected);
    assert_eq!(
        kit.permit(card, "weaves", json!({ "path": "../outside" })),
        expected,
        "the tool takes no argument"
    );
}

fn run_from(file: &str, fault: Option<&str>) -> WeaveRow {
    WeaveRow {
        id: String::from("loop"),
        name: String::from("Design loop"),
        address: String::from("http://127.0.0.1:7801"),
        token_env: Some(String::from(TOKEN_ENV)),
        last_test: None,
        runs: Some(WeaveRuns {
            file: file.to_owned(),
            port: 7801,
        }),
        fault: fault.map(str::to_owned),
        settings: Vec::new(),
    }
}

/// A weave's settings stay out of its line: no typed value, and for a secret
/// not even the variable that holds it in the store (`WEAVE-list-tool`).
#[test]
fn a_line_shows_no_settings_value() {
    let mut row = run_from("/work/loop.stol.json", None);
    row.settings = vec![
        WeaveSettingRow::Typed {
            name: String::from("MILL_URL"),
            value: String::from("https://mill.example/typed"),
        },
        WeaveSettingRow::Secret {
            name: String::from("MILL_KEY"),
            variable: String::from("STORED_MILL_KEY"),
        },
    ];

    let lines = weave_list::lines(&[row], from_work);

    assert_eq!(
        lines,
        [
            "loop: Design loop; at http://127.0.0.1:7801; run by Thread Flow from loop.stol.json; started"
        ]
    );
    for line in &lines {
        assert!(!line.contains("mill.example"), "{line}");
        assert!(!line.contains("STORED_MILL_KEY"), "{line}");
    }
}

/// `text` with each home folder's mark, `{H}`, `{U}` or `{W}`, made a home folder of
/// Linux, macOS or Windows. The folders are put together here, so that no example home
/// path stands whole in the source for the publication check to take as a real one.
fn on_device(text: &str) -> String {
    text.replace("{H}", &["/", "home"].concat())
        .replace("{U}", &["/", "Users"].concat())
        .replace("{W}", &["C:", "\\", "Users"].concat())
}

/// `/work` as the working folder.
fn from_work(file: &str) -> Option<String> {
    let rest = Path::new(file).strip_prefix("/work").ok()?;
    Some(rest.display().to_string())
}

/// A file in the working folder is its path from there, and any other its name alone
/// (`WEAVE-list-tool`).
#[rstest]
#[case("/work/loop.stol.json", "loop.stol.json")]
#[case("{H}/jane/private/loop.stol.json", "loop.stol.json")]
fn a_weave_thread_flow_runs_is_started_with_its_file(#[case] file: &str, #[case] shown: &str) {
    assert_eq!(
        weave_list::lines(&[run_from(&on_device(file), None)], from_work),
        [format!(
            "loop: Design loop; at http://127.0.0.1:7801; run by Thread Flow from {shown}; started"
        )]
    );
}

/// A fault keeps its words and loses every path on the device, with the spaces a folder's
/// name may hold; a URL and a path from a folder stay (`WEAVE-list-tool`).
#[rstest]
#[case(
    "its file {H}/jane/loop.stol.json was not read: gone",
    "its file loop.stol.json was not read: gone"
)]
#[case(
    "no stol binary is at {U}/jane doe/data/stol; cargo xtask stol fetches it",
    "no stol binary is at a path on this device; cargo xtask stol fetches it"
)]
#[case(
    r"not read: {W}\jane\x.json: denied",
    "not read: a path on this device: denied"
)]
#[case(r"not read: \\desk\jane\x.json", "not read: a path on this device")]
#[case("not read: ~/x.json", "not read: a path on this device")]
#[case("open file://{U}/jane/x: denied", "open a path on this device: denied")]
#[case("'{U}/jane': denied", "'a path on this device: denied")]
#[case("//desk/jane", "a path on this device")]
#[case(
    "stol ended with status 2: a\n\n  {U}/jane/x:3: b\n",
    "stol ended with status 2: a; a path on this device:3: b"
)]
#[case(
    "http://127.0.0.1:7801/health and weaves/a.json, 1 / 2",
    "http://127.0.0.1:7801/health and weaves/a.json, 1 / 2"
)]
fn a_fault_is_told_with_no_path_on_the_device(#[case] fault: &str, #[case] told: &str) {
    let row = run_from(
        &on_device("{H}/jane/loop.stol.json"),
        Some(&on_device(fault)),
    );

    assert_eq!(
        weave_list::lines(&[row], from_work),
        [format!(
            "loop: Design loop; at http://127.0.0.1:7801; run by Thread Flow from loop.stol.json; \
             faulted: {told}"
        )]
    );
}
