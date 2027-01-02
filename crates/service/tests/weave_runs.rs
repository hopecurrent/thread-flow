// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A weave Thread Flow runs itself, as the service holds it
//! (`specs/11-weaves.md`, section 2.8: `WEAVE-runs`, `WEAVE-runs-fault`; and
//! what they add to `WEAVE-body`, `WEAVE-validate`, `WEAVE-add`,
//! `WEAVE-test`, `WEAVE-settings`, and `SET-view`).
//!
//! The port's double is its fake, and the device is the memory one: no
//! process starts here.

mod common;

use common::Kit;
use rstest::rstest;
use std::sync::{Arc, Mutex, PoisonError};
use thread_flow_domain::resource::{Kind, Source};
use thread_flow_ports::Store;
use thread_flow_ports::host::{Outcome, Question};
use thread_flow_ports::weave::Running;
use thread_flow_protocol::{
    DoerChoice, ErrorKind, Failed, Intent, SettingsOp, View, ViewRef, WeaveInput, WeaveRow,
    WeaveRuns, WeaveView,
};
use thread_flow_service::resources::{Registry, WEAVE_FILE_BYTES, WeaveBody};
use thread_flow_testkit::weave::{Asked, Call, FakeWeave};

/// A weave of two made-up states, as written.
const WRITTEN: &[u8] =
    br#"{"weavecode":0.1,"start":"plover","state":{"plover":{"move":[{"completed":"dunlin"}]},"dunlin":{"rests":"finished"}}}"#;

/// `rest` under the root of this device's disk that holds the current
/// folder: `/` on Unix, a drive such as `C:\` on Windows. `WEAVE-validate`
/// asks for a path that is absolute on this device, which a path written
/// from `/` is on Unix and is not on Windows.
fn on_this_device(rest: &str) -> String {
    let here = std::env::current_dir().expect("a current folder");
    let root = here
        .ancestors()
        .last()
        .expect("a root")
        .display()
        .to_string();
    format!("{root}{rest}")
}

/// The weave's file, at a path absolute on this device.
fn shore() -> String {
    on_this_device("woven/shore.stol.json")
}
const PORT: u16 = 7801;
const DERIVED: &str = "http://127.0.0.1:7801";
const FAULT: &str = "the weave shore did not start: stol ended with status 2: no such file";

/// A core over a fake running weave and a device that holds the weave's
/// file, with the registry the test shares.
fn desk() -> (Kit, FakeWeave, Arc<Mutex<Registry>>) {
    let (mut kit, registry) = common::kit_sharing();
    let fake = FakeWeave::following(WRITTEN);
    kit.core.set_weave(Box::new(fake.clone()));
    kit.files.put(&shore(), WRITTEN);
    (kit, fake, registry)
}

fn runs(file: &str, port: u16) -> Option<WeaveRuns> {
    Some(WeaveRuns {
        file: file.to_owned(),
        port,
    })
}

fn input(address: &str, runs: Option<WeaveRuns>) -> WeaveInput {
    WeaveInput {
        id: String::from("shore"),
        name: String::from("The shore"),
        address: address.to_owned(),
        token_env: None,
        runs,
        settings: Vec::new(),
    }
}

fn add(kit: &mut Kit, weave: WeaveInput) -> Vec<View> {
    kit.intent(Intent::Settings {
        op: SettingsOp::AddWeave { weave },
    })
}

/// A desk with the weave `shore` added as one Thread Flow runs.
fn added() -> (Kit, FakeWeave, Arc<Mutex<Registry>>) {
    let (mut kit, fake, registry) = desk();
    add(&mut kit, input("", runs(&shore(), PORT)));
    (kit, fake, registry)
}

/// The same desk, where Thread Flow did not start the weave.
fn faulted() -> (Kit, FakeWeave, Arc<Mutex<Registry>>) {
    let (kit, fake, registry) = added();
    fault(&registry, "shore", Some(FAULT));
    (kit, fake, registry)
}

fn fault(registry: &Arc<Mutex<Registry>>, id: &str, text: Option<&str>) {
    registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .set_weave_fault(id, text.map(str::to_owned));
}

fn fault_of(registry: &Arc<Mutex<Registry>>, id: &str) -> Option<String> {
    registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .weave_fault(id)
        .map(str::to_owned)
}

fn weaves_of(registry: &Arc<Mutex<Registry>>) -> Vec<WeaveBody> {
    registry
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .weaves()
        .to_vec()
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

fn rows_of(views: Vec<View>) -> Vec<WeaveRow> {
    views
        .into_iter()
        .find_map(|view| match view {
            View::Settings(settings) => Some(settings.weaves),
            _ => None,
        })
        .expect("the Settings view")
}

fn settings_rows(kit: &mut Kit) -> Vec<WeaveRow> {
    rows_of(kit.intent(Intent::Show {
        view: ViewRef::Settings,
    }))
}

fn weave_view(kit: &mut Kit) -> WeaveView {
    kit.intent(Intent::Show {
        view: ViewRef::Weave {
            id: String::from("shore"),
        },
    })
    .into_iter()
    .find_map(|view| match view {
        View::Weave(weave) => Some(*weave),
        _ => None,
    })
    .expect("the Weave view")
}

fn test(kit: &mut Kit) -> Vec<WeaveRow> {
    rows_of(kit.intent(Intent::Settings {
        op: SettingsOp::TestWeave {
            id: String::from("shore"),
        },
    }))
}

/// The body of a weave Thread Flow runs, with `file`, `port`, and the
/// address `address`.
fn body(file: &str, port: u16, address: &str) -> WeaveBody {
    WeaveBody {
        id: String::from("shore"),
        name: String::from("The shore"),
        address: address.to_owned(),
        token_env: None,
        source: Source::User,
        runs: Some(thread_flow_service::resources::WeaveRuns {
            file: file.to_owned(),
            port,
        }),
        settings: Vec::new(),
    }
}

/// `WEAVE-runs`: the address of a weave Thread Flow runs is derived,
/// loopback at its port, whatever the person typed.
#[rstest]
#[case("")]
#[case(DERIVED)]
#[case("https://elsewhere.example:9")]
#[case("not an address")]
fn weave_runs_the_address_is_loopback_at_the_port_whatever_was_typed(#[case] typed: &str) {
    let (mut kit, _fake, registry) = desk();

    add(&mut kit, input(typed, runs(&shore(), PORT)));

    assert_eq!(weaves_of(&registry), [body(&shore(), PORT, DERIVED)]);
}

/// `WEAVE-add`: a weave Thread Flow runs is not running when it is added, so
/// adding it asks the port nothing.
#[test]
fn weave_add_a_weave_thread_flow_runs_is_added_with_no_call_of_the_port() {
    let (_kit, fake, _registry) = added();

    assert_eq!(fake.log(), Vec::<Asked>::new());
}

/// `WEAVE-add`: a weave somebody else started is still asked for its weave.
#[test]
fn weave_add_a_weave_somebody_else_started_is_still_asked_for_its_weave() {
    let (mut kit, fake, _registry) = desk();

    add(&mut kit, input(DERIVED, None));

    assert_eq!(
        fake.log(),
        [Asked {
            at: Running::at(DERIVED, None),
            call: Call::Weave,
        }]
    );
}

/// `WEAVE-add`: a weave somebody else started has no file to read.
#[test]
fn weave_add_a_weave_somebody_else_started_has_no_file_to_read() {
    let (kit, _fake, _registry) = desk();
    let other = WeaveBody {
        runs: None,
        ..body(&on_this_device("woven/absent.stol.json"), PORT, DERIVED)
    };

    let read = thread_flow_service::weaves::read_file(&kit.files, &other);

    assert_eq!(read, Ok(Vec::new()));
}

/// `WEAVE-add`: the file of a weave Thread Flow runs is read when it is
/// added, and a file that is not there refuses the add.
#[test]
fn weave_add_a_file_that_is_not_there_refuses_the_add_and_changes_no_resource() {
    let (mut kit, _fake, registry) = desk();

    let failed = failure_of(add(
        &mut kit,
        input("", runs(&on_this_device("woven/absent.stol.json"), PORT)),
    ));

    assert_eq!(
        (
            failed.error,
            failed
                .text
                .contains(&on_this_device("woven/absent.stol.json")),
            weaves_of(&registry),
            kit.store.resources(Kind::Weave).expect("rows").len(),
        ),
        (ErrorKind::SettingsFailed, true, Vec::new(), 0),
        "{failed:?}"
    );
}

/// `WEAVE-add`, `WEAVE-read`: a file that does not read as a weave is added
/// all the same, its words handed on unparsed. The app parses nothing, so a
/// format it cannot read stays visible rather than refusing the add.
#[test]
fn weave_add_a_file_that_does_not_read_as_a_weave_is_added_with_its_words_unparsed() {
    let (mut kit, _fake, registry) = desk();
    let torn = on_this_device("woven/torn.stol.json");
    kit.files.put(&torn, b"{\"state\":{}}");

    let words = thread_flow_service::weaves::read_file(&kit.files, &body(&torn, PORT, DERIVED));
    let views = add(&mut kit, input("", runs(&torn, PORT)));

    assert_eq!(words, Ok(b"{\"state\":{}}".to_vec()));
    assert!(
        !views.iter().any(|view| matches!(view, View::Failed(_))),
        "{views:?}"
    );
    assert_eq!(weaves_of(&registry), [body(&torn, PORT, DERIVED)]);
}

/// `WEAVE-validate`: each part of `runs` that does not fit refuses the
/// weave, with nothing changed.
#[rstest]
#[case::a_path_that_is_not_absolute("woven/shore.stol.json", PORT, "absolute")]
#[case::a_name_that_does_not_end_as_a_weave_does(&on_this_device("woven/shore.json"), PORT, ".stol.json")]
#[case::a_control_character(&on_this_device("woven/sh\nore.stol.json"), PORT, "control character")]
#[case::port_zero(&shore(), 0, "1 to 65535")]
fn weave_validate_a_runs_part_that_does_not_fit_is_refused(
    #[case] file: &str,
    #[case] port: u16,
    #[case] names: &str,
) {
    let (mut kit, _fake, registry) = desk();

    let failed = failure_of(add(&mut kit, input("", runs(file, port))));

    assert_eq!(
        (failed.text.contains(names), weaves_of(&registry)),
        (true, Vec::new()),
        "{failed:?}"
    );
}

/// `WEAVE-validate`: a file's path over its largest size is refused.
#[test]
fn weave_validate_a_file_path_over_its_largest_size_is_refused() {
    let long = format!(
        "{}{}.stol.json",
        on_this_device(""),
        "w".repeat(WEAVE_FILE_BYTES)
    );

    let checked = body(&long, PORT, DERIVED).check();

    assert_eq!(
        checked,
        Err(format!(
            "a weave's file is a path of over {WEAVE_FILE_BYTES} bytes"
        ))
    );
}

/// `WEAVE-validate`: a file's path of exactly its largest size is taken.
#[test]
fn weave_validate_a_file_path_of_exactly_its_largest_size_is_taken() {
    let end = ".stol.json";
    let root = on_this_device("");
    let longest = format!(
        "{root}{}{end}",
        "w".repeat(WEAVE_FILE_BYTES - root.len() - end.len())
    );

    let checked = body(&longest, PORT, DERIVED).check();

    assert_eq!((longest.len(), checked), (WEAVE_FILE_BYTES, Ok(())));
}

/// `WEAVE-validate`: a kept body whose address is not loopback at its port
/// is refused.
#[test]
fn weave_validate_a_runs_body_whose_address_disagrees_is_refused() {
    let checked = body(&shore(), PORT, "http://127.0.0.1:7802").check();

    assert_eq!(
        checked,
        Err(String::from(
            "a weave Thread Flow runs answers at http://127.0.0.1:7801, not at http://127.0.0.1:7802"
        ))
    );
}

/// `WEAVE-body`: the body of a weave Thread Flow runs holds its file and its
/// port, and comes back from the store as it went.
#[test]
fn weave_body_a_runs_weave_is_kept_with_its_file_and_port_and_read_back_the_same() {
    let kept = body(&shore(), PORT, DERIVED);

    let json = kept.to_json().expect("the body as JSON");

    assert_eq!(
        (
            json.contains(&format!(
                r#""runs":{{"file":{},"port":7801}}"#,
                serde_json::to_string(&shore()).expect("a path as JSON")
            )),
            WeaveBody::from_json(&json),
        ),
        (true, Ok(kept)),
        "{json}"
    );
}

/// `WEAVE-body`: the body of a weave somebody else started says nothing of
/// `runs`, so a body kept before this part reads as it did.
#[test]
fn weave_body_a_weave_somebody_else_started_says_nothing_of_runs() {
    let other = WeaveBody {
        runs: None,
        ..body(&shore(), PORT, DERIVED)
    };

    let json = other.to_json().expect("the body as JSON");

    assert_eq!(
        (json.contains("runs"), WeaveBody::from_json(&json)),
        (false, Ok(other)),
        "{json}"
    );
}

/// `WEAVE-settings`, `SET-view`: the weave's row holds its file and its
/// port, and no fault while none is kept.
#[test]
fn set_view_the_row_of_a_weave_thread_flow_runs_holds_its_file_and_port() {
    let (mut kit, _fake, _registry) = added();

    let rows = settings_rows(&mut kit);

    assert_eq!(
        rows,
        [WeaveRow {
            id: String::from("shore"),
            name: String::from("The shore"),
            address: String::from(DERIVED),
            token_env: None,
            last_test: None,
            runs: runs(&shore(), PORT),
            fault: None,
            settings: Vec::new(),
        }]
    );
}

/// `WEAVE-runs-fault`: why Thread Flow did not start a weave is on the
/// weave's row in Settings.
#[test]
fn weave_runs_fault_the_fault_is_on_the_weaves_row() {
    let (mut kit, _fake, _registry) = faulted();

    let rows = settings_rows(&mut kit);

    assert_eq!(
        rows.first().and_then(|row| row.fault.as_deref()),
        Some(FAULT)
    );
}

/// `WEAVE-runs-fault`: the fault is on the weave's own view too.
#[test]
fn weave_runs_fault_the_fault_is_on_the_weaves_own_view() {
    let (mut kit, _fake, _registry) = faulted();

    let view = weave_view(&mut kit);

    assert_eq!(view.fault.as_deref(), Some(FAULT));
}

/// `WEAVE-runs-fault`: a weave with no fault kept shows none on its view.
#[test]
fn weave_runs_fault_a_weave_that_started_shows_no_fault_on_its_view() {
    let (mut kit, _fake, _registry) = added();

    let view = weave_view(&mut kit);

    assert_eq!(view.fault, None);
}

/// `WEAVE-runs-fault`: the test of a weave Thread Flow did not start says
/// why it did not start, even when something answers at its address.
#[test]
fn weave_runs_fault_the_test_of_a_weave_that_did_not_start_shows_the_fault() {
    let (mut kit, _fake, _registry) = faulted();

    let rows = test(&mut kit);

    let result = rows
        .first()
        .and_then(|row| row.last_test.as_ref())
        .map(|test| (test.ok, test.text.as_str()));
    assert_eq!(result, Some((false, FAULT)));
}

/// `WEAVE-test`: that test still makes the health call and no other.
#[test]
fn weave_test_of_a_weave_that_did_not_start_still_makes_only_the_health_call() {
    let (mut kit, fake, _registry) = faulted();

    test(&mut kit);

    assert_eq!(
        fake.log(),
        [Asked {
            at: Running::at(DERIVED, None),
            call: Call::Health,
        }]
    );
}

/// `WEAVE-runs-fault`: a fault let go is gone from the registry.
#[test]
fn weave_runs_fault_a_fault_let_go_is_no_longer_kept() {
    let (_kit, _fake, registry) = faulted();

    fault(&registry, "shore", None);

    assert_eq!(fault_of(&registry, "shore"), None);
}

/// `WEAVE-runs-fault`: no fault is kept for a weave the registry does not
/// hold.
#[test]
fn weave_runs_fault_no_fault_is_kept_for_a_weave_that_is_not_there() {
    let (_kit, _fake, registry) = added();

    fault(&registry, "absent", Some(FAULT));

    assert_eq!(fault_of(&registry, "absent"), None);
}

/// `WEAVE-runs-fault`: removing a weave lets its fault go, so a weave added
/// again starts with none.
#[test]
fn weave_runs_fault_removing_a_weave_lets_its_fault_go() {
    let (mut kit, _fake, registry) = faulted();

    kit.intent(Intent::Settings {
        op: SettingsOp::RemoveWeave {
            id: String::from("shore"),
        },
    });
    add(&mut kit, input("", runs(&shore(), PORT)));

    assert_eq!(fault_of(&registry, "shore"), None);
}

/// `WEAVE-list-tool`: a character's `weaves` tool reads the weave from the same row, with
/// its file's name alone outside the working folder, and the fault the person sees.
#[rstest]
#[case(None, "started".to_owned())]
#[case(Some(FAULT), format!("faulted: {FAULT}"))]
fn weave_list_tool_tells_the_state_the_settings_row_shows(
    #[case] kept: Option<&str>,
    #[case] state: String,
) {
    let (mut kit, _fake, registry) = added();
    fault(&registry, "shore", kept);
    kit.ready();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    let _ = kit.permit(card, "weaves", serde_json::json!({}));

    assert_eq!(
        kit.ask(card, Question::Weaves),
        Outcome::Lines {
            lines: vec![format!(
                "shore: The shore; at {DERIVED}; run by Thread Flow from shore.stol.json; {state}"
            )],
            more: false,
        }
    );
}

/// `WEAVE-list-tool`: a weave's file in the working folder is its path from there.
#[test]
fn weave_list_tool_gives_a_file_in_the_folder_by_its_path_from_there() {
    let (mut kit, _fake, _registry) = desk();
    let place = std::path::Path::new(common::FOLDER);
    // The folder of the tests is a path from the root, which Windows does not take as absolute.
    if !place.is_absolute() {
        return;
    }
    let file = place.join("woven/shore.stol.json").display().to_string();
    kit.files.put(&file, WRITTEN);
    add(&mut kit, input("", runs(&file, PORT)));
    kit.ready();
    let card = kit.new_card("do the work", DoerChoice::Character, &[]);
    let _ = kit.permit(card, "weaves", serde_json::json!({}));

    let Outcome::Lines { lines, .. } = kit.ask(card, Question::Weaves) else {
        panic!("the list");
    };

    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].ends_with("run by Thread Flow from woven/shore.stol.json; started"),
        "{lines:?}"
    );
}
