// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The threading of a weave Thread Flow runs
//! (`crates/server/src/threading.rs`): `WEAVE-threading` and `WEAVE-token`,
//! `specs/11-weaves.md`. No test here starts a process or reaches the
//! network.

mod common;

use common::Scratch;
use rstest::rstest;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use thread_flow_server::disk::DiskFiles;
use thread_flow_server::threading::{
    FILE, FOLDER, LISTEN, NotWritten, RECORDS, Refused, Run, Threading, folder, of, path, records,
    write,
};
use thread_flow_service::fakes::{FileRequest, MemoryFiles};
use thread_flow_testkit::place;

/// `rest`, a path written with `/`, under the root of this system's
/// absolute paths: `/` on Unix, the disk of the temporary folder on
/// Windows. What a threading must hold is an absolute path, whichever
/// system writes it.
fn absolute(rest: &str) -> PathBuf {
    let root: PathBuf = std::env::temp_dir()
        .components()
        .take_while(|part| matches!(part, Component::Prefix(_) | Component::RootDir))
        .collect();
    rest.split('/').fold(root, |path, part| path.join(part))
}

/// The data folder of these tests.
fn data() -> PathBuf {
    absolute("data")
}

/// The weave's file of [`run`].
fn weave_file() -> PathBuf {
    absolute("weaves/design loop.stol.json")
}

/// A weave with a token variable.
fn run() -> Run {
    Run {
        id: String::from("design-loop"),
        weave: weave_file(),
        port: 4250,
        token_env: Some(String::from("DESIGN_LOOP_TOKEN")),
        settings: Vec::new(),
        model: None,
    }
}

/// `path` as the threading writes it: its text, as a JSON string.
fn json(path: &Path) -> String {
    serde_json::to_string(&path.display().to_string()).expect("a path that is text is JSON")
}

/// The text of [`run`]'s threading with the data folder [`data`].
fn with_a_token() -> String {
    format!(
        "{{\n  \"weave\": {},\n  \"listen\": \"127.0.0.1\",\n  \"port\": 4250,\n  \"data\": {},\n  \"token\": {{ \"env\": \"DESIGN_LOOP_TOKEN\" }}\n}}\n",
        json(&weave_file()),
        json(&records(&data(), "design-loop"))
    )
}

/// The same with no token variable.
fn with_no_token() -> String {
    format!(
        "{{\n  \"weave\": {},\n  \"listen\": \"127.0.0.1\",\n  \"port\": 4250,\n  \"data\": {}\n}}\n",
        json(&weave_file()),
        json(&records(&data(), "design-loop"))
    )
}

/// An absolute path that is not text: `rest` under the root, and then a
/// unit that is no text.
fn not_text(rest: &str) -> PathBuf {
    PathBuf::from(place::not_text(&absolute(rest).display().to_string()))
}

/// `WEAVE-threading`: the threading names the weave's file, a loopback
/// address, the port, a data file under the data folder, and the token
/// variable.
#[test]
fn weave_threading_names_the_file_loopback_the_port_the_data_file_and_the_token_variable() {
    let threading = of(&data(), &run());
    assert_eq!(
        threading,
        Ok(Threading {
            weave: weave_file().display().to_string(),
            listen: "127.0.0.1",
            port: 4250,
            data: records(&data(), "design-loop").display().to_string(),
            token_env: Some(String::from("DESIGN_LOOP_TOKEN")),
        })
    );
}

/// `WEAVE-threading`, `WEAVE-token`: the text is the keys the pinned
/// `stol` reads, with the variable's name under `token` and no adapter.
#[test]
fn weave_threading_text_is_what_stol_reads_with_the_token_variables_name() {
    let threading = of(&data(), &run()).expect("a threading");
    assert_eq!(threading.text(), with_a_token());
}

/// `WEAVE-threading`: a weave that names no token variable has no `token`
/// key, so the running weave asks none.
#[test]
fn weave_threading_text_has_no_token_key_when_the_weave_names_no_variable() {
    let open = Run {
        token_env: None,
        ..run()
    };
    let threading = of(&data(), &open).expect("a threading");
    assert_eq!(threading.text(), with_no_token());
}

/// `WEAVE-threading`: a path's quote and backslash are written as JSON
/// writes them, so the text reads back as the same paths.
#[test]
fn weave_threading_text_reads_back_as_json_with_the_same_paths() {
    let odd = Run {
        weave: absolute("weaves/a \"b\" \\ c.json"),
        ..run()
    };
    let odd_data = absolute("da\"ta");
    let text = of(&odd_data, &odd).expect("a threading").text();
    let read: serde_json::Value = serde_json::from_str(&text).expect("the text is JSON");
    assert_eq!(
        read,
        serde_json::json!({
            "weave": odd.weave.display().to_string(),
            "listen": "127.0.0.1",
            "port": 4250,
            "data": records(&odd_data, "design-loop").display().to_string(),
            "token": { "env": "DESIGN_LOOP_TOKEN" },
        })
    );
}

/// `WEAVE-threading`: the listen address is loopback.
#[test]
fn weave_threading_listens_on_loopback() {
    let address: std::net::IpAddr = LISTEN.parse().expect("an address");
    assert!(address.is_loopback());
}

/// `WEAVE-threading`: the threading and the records are in the weave's own
/// folder under the data folder.
#[test]
fn weave_threading_and_the_records_are_in_the_weaves_folder_under_the_data_folder() {
    let data = &data();
    assert_eq!(
        (folder(data, "a"), path(data, "a"), records(data, "a")),
        (
            data.join(FOLDER).join("a"),
            data.join(FOLDER).join("a").join(FILE),
            data.join(FOLDER).join("a").join(RECORDS),
        )
    );
}

/// `WEAVE-threading`: a run a threading cannot hold is refused, and says
/// which part.
#[rstest]
#[case::an_id_with_a_slash(Run { id: String::from("a/b"), ..run() }, data(), Refused::Id(String::from("a/b")))]
#[case::an_id_that_climbs(Run { id: String::from(".."), ..run() }, data(), Refused::Id(String::from("..")))]
#[case::no_id(Run { id: String::new(), ..run() }, data(), Refused::Id(String::new()))]
#[case::a_relative_weave(
    Run { weave: PathBuf::from("weaves/a.json"), ..run() },
    data(),
    Refused::WeaveNotAbsolute(PathBuf::from("weaves/a.json"))
)]
#[case::a_relative_data_folder(
    run(),
    PathBuf::from("data"),
    Refused::DataNotAbsolute(PathBuf::from("data"))
)]
#[case::port_zero(Run { port: 0, ..run() }, data(), Refused::NoPort)]
#[case::an_empty_variable(
    Run { token_env: Some(String::new()), ..run() },
    data(),
    Refused::TokenEnv(String::new())
)]
#[case::a_lowercase_variable(
    Run { token_env: Some(String::from("token")), ..run() },
    data(),
    Refused::TokenEnv(String::from("token"))
)]
#[case::a_variable_with_a_value(
    Run { token_env: Some(String::from("A=b")), ..run() },
    data(),
    Refused::TokenEnv(String::from("A=b"))
)]
#[case::a_variable_one_byte_too_long(
    Run { token_env: Some("T".repeat(129)), ..run() },
    data(),
    Refused::TokenEnv("T".repeat(129))
)]
fn weave_threading_refuses_a_run_it_cannot_hold(
    #[case] run: Run,
    #[case] data: PathBuf,
    #[case] why: Refused,
) {
    assert_eq!(of(&data, &run), Err(why));
}

/// `WEAVE-threading`: a token variable of the largest size is taken.
#[test]
fn weave_threading_takes_a_token_variable_of_the_largest_size() {
    let longest = Run {
        token_env: Some("T".repeat(128)),
        ..run()
    };
    let threading = of(&data(), &longest).expect("a threading");
    assert_eq!(threading.token_env, Some("T".repeat(128)));
}

/// `WEAVE-threading`: a path that is not text is refused, since a
/// threading is JSON.
#[rstest]
#[case::the_weave(Run { weave: not_text("weaves/a"), ..run() }, data(), not_text("weaves/a"))]
#[case::the_data_folder(
    run(),
    not_text("data"),
    not_text("data").join(FOLDER).join("design-loop").join(RECORDS)
)]
fn weave_threading_refuses_a_path_that_is_not_text(
    #[case] run: Run,
    #[case] data: PathBuf,
    #[case] named: PathBuf,
) {
    assert_eq!(of(&data, &run), Err(Refused::NotText(named)));
}

/// `WEAVE-threading`: each refusal says what is wrong in words.
#[rstest]
#[case(
    Refused::Id(String::from("a/b")),
    "the weave's id \"a/b\" is not a resource id"
)]
#[case(
    Refused::WeaveNotAbsolute(PathBuf::from("a.json")),
    "the weave's file a.json is not an absolute path"
)]
#[case(
    Refused::DataNotAbsolute(PathBuf::from("data")),
    "the data folder data is not an absolute path"
)]
#[case(Refused::NotText(PathBuf::from("/a")), "the path /a is not text")]
#[case(Refused::NoPort, "a weave's port is 1 to 65535, never 0")]
#[case(
    Refused::TokenEnv(String::from("a")),
    "the token variable \"a\" is not 1 to 128 uppercase letters, digits, and _"
)]
fn weave_threading_refusal_says_what_is_wrong(#[case] why: Refused, #[case] words: &str) {
    assert_eq!(why.to_string(), words);
}

/// `WEAVE-threading`: the write is one write of the files port, of the
/// whole text, at the threading's place.
#[test]
fn weave_threading_is_written_with_one_write_of_the_files_port() {
    let mut files = MemoryFiles::new();
    let at = path(&data(), "design-loop");
    let written = write(&mut files, &data(), &run()).expect("the write works");
    assert_eq!(
        (
            written,
            files.requests(),
            files.text(&at.display().to_string())
        ),
        (at.clone(), vec![FileRequest::Write(at)], with_a_token())
    );
}

/// `WEAVE-threading`: a refused run writes nothing.
#[test]
fn weave_threading_of_a_refused_run_writes_nothing() {
    let mut files = MemoryFiles::new();
    let zero = Run { port: 0, ..run() };
    let written = write(&mut files, &data(), &zero);
    assert!(matches!(written, Err(NotWritten::Refused(Refused::NoPort))));
    assert_eq!(files.requests(), Vec::new());
}

/// `WEAVE-threading`: a write the device refuses names the file.
#[test]
fn weave_threading_the_device_refuses_names_the_file() {
    let mut files = MemoryFiles::new();
    let at = path(&data(), "design-loop");
    files.refuse(&at.display().to_string());
    let written = write(&mut files, &data(), &run());
    let Err(NotWritten::Device(file, err)) = written else {
        panic!("the write was refused: {written:?}");
    };
    assert_eq!((file, err.kind()), (at, ErrorKind::PermissionDenied));
}

/// `WEAVE-threading`: why a threading was not written, in words.
#[rstest]
#[case(
    NotWritten::Refused(Refused::NoPort),
    "no threading: a weave's port is 1 to 65535, never 0"
)]
#[case(
    NotWritten::Device(PathBuf::from("/t.json"), std::io::Error::other("full")),
    "the threading /t.json was not written: full"
)]
fn weave_threading_not_written_says_why(#[case] why: NotWritten, #[case] words: &str) {
    assert_eq!(why.to_string(), words);
}

/// `WEAVE-threading`: on the real disk the write is atomic: it replaces an
/// older threading whole, makes the weave's folder, and leaves no other
/// file beside it.
#[test]
fn weave_threading_on_the_real_disk_replaces_the_file_whole_and_leaves_nothing_beside_it() {
    let scratch = Scratch::new("threading-disk");
    let data = scratch.join("data");
    let older = Run {
        port: 4251,
        token_env: None,
        ..run()
    };
    write(&mut DiskFiles, &data, &older).expect("the first write works");
    let file = write(&mut DiskFiles, &data, &run()).expect("the second write works");
    let names: Vec<_> = fs::read_dir(data.join(FOLDER).join("design-loop"))
        .expect("the weave's folder is there")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(
        (
            fs::read_to_string(&file).expect("the threading is there"),
            names
        ),
        (
            of(&data, &run()).expect("a threading").text(),
            vec![FILE.into()]
        )
    );
}
