// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The command line: every option, every default, and every way a command
//! line can be wrong.

use rstest::rstest;
use std::path::PathBuf;
use thread_flow_ports::host::Model;
use thread_flow_server::args::{
    Asked, DEFAULT_CHARACTER, DEFAULT_PORT, HELP, Options, VERSION, default_data, model, read,
};
use thread_flow_server::log::Level;

fn none(_: &str) -> Option<String> {
    None
}

fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_owned())
    }
}

fn words(line: &[&str]) -> Vec<String> {
    line.iter().map(|word| (*word).to_owned()).collect()
}

/// Reads a command line that names its data folder first, with nothing in
/// the environment.
fn read_with_data(line: &[&str]) -> Result<Asked, String> {
    let mut all = vec!["--data", "/d"];
    all.extend_from_slice(line);
    read(&words(&all), "linux", &none)
}

fn options(line: &[&str]) -> Options {
    match read_with_data(line) {
        Ok(Asked::Run(options)) => *options,
        other => panic!("expected a run, got {other:?}"),
    }
}

fn refusal(line: &[&str]) -> String {
    match read_with_data(line) {
        Err(why) => why,
        Ok(asked) => panic!("expected a refusal, got {asked:?}"),
    }
}

// The constants.

#[test]
fn the_default_port_is_1421() {
    assert_eq!(DEFAULT_PORT, 1421);
}

#[test]
fn the_default_character_is_named_character() {
    assert_eq!(DEFAULT_CHARACTER, "character");
}

/// The version is `thread-flow-hub ` and the package's version (`PROG-version`).
#[test]
fn the_version_names_the_program_and_the_package_version() {
    assert_eq!(
        VERSION,
        format!("thread-flow-hub {}", env!("CARGO_PKG_VERSION"))
    );
}

#[rstest]
fn the_help_names_every_option(
    #[values(
        "--data",
        "--folder",
        "--port",
        "--screens",
        "--node",
        "--sandbox",
        "--script-read",
        "--model",
        "--character",
        "--allow-origin",
        "--log",
        "--network",
        "-h, --help",
        "-V, --version"
    )]
    option: &str,
) {
    assert!(HELP.contains(option), "the help leaves out {option}");
}

#[test]
fn the_help_names_the_default_port() {
    assert!(HELP.contains(&format!("Default: {DEFAULT_PORT}.")));
}

#[test]
fn the_help_names_the_default_character() {
    assert!(HELP.contains(&format!("Default: {DEFAULT_CHARACTER}.")));
}

#[test]
fn the_help_names_the_model_variable() {
    assert!(HELP.contains("$THREAD_FLOW_MODEL"));
}

#[test]
fn the_help_ends_without_a_newline() {
    assert!(!HELP.ends_with('\n'));
}

/// The options, addresses, and exit statuses this doc gives are kept, and the help
/// holds them (`PROG-contract`).
#[test]
fn prog_tests_help_the_help_text_is_the_specs() {
    let spec = include_str!("../../../specs/04-server.md");
    let after = spec
        .split_once("**`PROG-help`.**")
        .expect("the id is in the spec")
        .1;
    let block = after.split_once("```text\n").expect("a block").1;
    let help = block.split_once("\n```").expect("the block ends").0;
    assert_eq!(HELP, help);
}

// model.

#[rstest]
#[case("anthropic/claude", "anthropic", "claude")]
#[case("router/vendor/name", "router", "vendor/name")]
fn a_model_name_of_provider_and_model_reads_as_both(
    #[case] name: &str,
    #[case] provider: &str,
    #[case] id: &str,
) {
    assert_eq!(
        model(name),
        Ok(Model {
            provider: provider.to_owned(),
            model: id.to_owned(),
        })
    );
}

#[rstest]
#[case("")]
#[case("x")]
#[case("/m")]
#[case("p/")]
#[case("Practice")]
fn a_model_name_that_is_no_provider_and_model_is_refused(#[case] name: &str) {
    let why = model(name).expect_err("no model");
    assert!(why.contains(name), "{why}");
}

// default_data.

/// Without `--data` the folder is `%APPDATA%\\thread-flow` on Windows, Application
/// Support on a Mac, and XDG on the other systems (`PROG-data-default`).
#[test]
fn on_windows_the_data_folder_is_under_appdata() {
    let env = env_of(&[("APPDATA", "C:\\Users\\p\\AppData\\Roaming")]);
    assert_eq!(
        default_data("windows", &env),
        Ok(PathBuf::from("C:\\Users\\p\\AppData\\Roaming").join("thread-flow"))
    );
}

#[test]
fn on_windows_without_appdata_there_is_no_data_folder() {
    let why = default_data("windows", &none).expect_err("nothing names a home");
    assert!(why.contains("APPDATA"), "{why}");
}

#[test]
fn on_windows_an_empty_appdata_counts_as_not_set() {
    let env = env_of(&[("APPDATA", "")]);
    assert!(default_data("windows", &env).is_err());
}

#[test]
fn on_windows_home_does_not_stand_in_for_appdata() {
    let env = env_of(&[("HOME", "/home/p"), ("XDG_DATA_HOME", "/x")]);
    assert!(default_data("windows", &env).is_err());
}

/// On a Mac the folder is under Application Support (`PROG-data-default`).
#[test]
fn on_a_mac_the_data_folder_is_under_application_support() {
    let env = env_of(&[("HOME", "/Users/p")]);
    assert_eq!(
        default_data("macos", &env),
        Ok(PathBuf::from(
            "/Users/p/Library/Application Support/thread-flow"
        ))
    );
}

#[test]
fn on_a_mac_without_home_there_is_no_data_folder() {
    let why = default_data("macos", &none).expect_err("nothing names a home");
    assert!(why.contains("HOME"), "{why}");
}

#[test]
fn on_a_mac_an_empty_home_counts_as_not_set() {
    let env = env_of(&[("HOME", "")]);
    assert!(default_data("macos", &env).is_err());
}

#[test]
fn on_a_mac_xdg_data_home_is_not_used() {
    let env = env_of(&[("HOME", "/Users/p"), ("XDG_DATA_HOME", "/x")]);
    assert_eq!(
        default_data("macos", &env),
        Ok(PathBuf::from(
            "/Users/p/Library/Application Support/thread-flow"
        ))
    );
}

/// Elsewhere the folder is under `$XDG_DATA_HOME` or `~/.local/share`
/// (`PROG-data-default`).
#[test]
fn on_linux_the_data_folder_is_under_xdg_data_home() {
    let env = env_of(&[("HOME", "/home/p"), ("XDG_DATA_HOME", "/x/data")]);
    assert_eq!(
        default_data("linux", &env),
        Ok(PathBuf::from("/x/data/thread-flow"))
    );
}

#[test]
fn on_linux_xdg_data_home_is_enough_without_home() {
    let env = env_of(&[("XDG_DATA_HOME", "/x/data")]);
    assert_eq!(
        default_data("linux", &env),
        Ok(PathBuf::from("/x/data/thread-flow"))
    );
}

#[test]
fn on_linux_without_xdg_data_home_the_data_folder_is_under_local_share() {
    let env = env_of(&[("HOME", "/home/p")]);
    assert_eq!(
        default_data("linux", &env),
        Ok(PathBuf::from("/home/p/.local/share/thread-flow"))
    );
}

#[test]
fn on_linux_an_empty_xdg_data_home_counts_as_not_set() {
    let env = env_of(&[("HOME", "/home/p"), ("XDG_DATA_HOME", "")]);
    assert_eq!(
        default_data("linux", &env),
        Ok(PathBuf::from("/home/p/.local/share/thread-flow"))
    );
}

#[test]
fn on_linux_without_xdg_data_home_and_home_there_is_no_data_folder() {
    let why = default_data("linux", &none).expect_err("nothing names a home");
    assert!(why.contains("HOME"), "{why}");
}

#[test]
fn on_linux_an_empty_home_counts_as_not_set() {
    let env = env_of(&[("HOME", ""), ("XDG_DATA_HOME", "")]);
    assert!(default_data("linux", &env).is_err());
}

#[test]
fn a_system_with_another_name_is_read_as_linux_is() {
    let env = env_of(&[("HOME", "/home/p")]);
    assert_eq!(
        default_data("freebsd", &env),
        Ok(PathBuf::from("/home/p/.local/share/thread-flow"))
    );
}

// read: what is asked.

#[test]
fn long_help_asks_for_the_help() {
    assert_eq!(read(&words(&["--help"]), "linux", &none), Ok(Asked::Help));
}

#[test]
fn short_help_asks_for_the_help() {
    assert_eq!(read(&words(&["-h"]), "linux", &none), Ok(Asked::Help));
}

#[test]
fn long_version_asks_for_the_version() {
    assert_eq!(
        read(&words(&["--version"]), "linux", &none),
        Ok(Asked::Version)
    );
}

#[test]
fn short_version_asks_for_the_version() {
    assert_eq!(read(&words(&["-V"]), "linux", &none), Ok(Asked::Version));
}

#[test]
fn help_is_answered_even_when_nothing_names_a_data_folder() {
    assert_eq!(read(&words(&["--help"]), "macos", &none), Ok(Asked::Help));
}

#[test]
fn help_after_good_options_asks_for_the_help() {
    assert_eq!(read_with_data(&["--port", "9", "--help"]), Ok(Asked::Help));
}

/// An option the server does not know is an error, and it never guesses a near one
/// (`PROG-options-strict`).
#[test]
fn an_unknown_option_before_help_is_refused() {
    assert!(read_with_data(&["--bogus", "--help"]).is_err());
}

/// Each option takes its value from the next argument and has the default the doc
/// gives (`PROG-options`).
#[test]
fn no_arguments_run_with_every_default() {
    let env = env_of(&[("HOME", "/home/p")]);
    assert_eq!(
        read(&[], "linux", &env),
        Ok(Asked::Run(Box::new(Options::with_defaults(PathBuf::from(
            "/home/p/.local/share/thread-flow"
        )))))
    );
}

#[test]
fn no_data_option_and_no_home_is_refused() {
    let why = read(&[], "macos", &none).expect_err("nothing names a data folder");
    assert!(why.contains("--data"), "{why}");
}

#[test]
fn the_data_option_needs_no_home() {
    assert_eq!(options(&[]).data, PathBuf::from("/d"));
}

#[test]
fn the_data_option_wins_over_the_environment() {
    let env = env_of(&[("HOME", "/home/p"), ("XDG_DATA_HOME", "/x")]);
    let asked = read(&words(&["--data", "/mine"]), "linux", &env);
    let Ok(Asked::Run(options)) = asked else {
        panic!("expected a run, got {asked:?}");
    };
    assert_eq!(options.data, PathBuf::from("/mine"));
}

#[test]
fn the_folder_option_sets_the_working_folder() {
    assert_eq!(
        options(&["--folder", "/w"]).folder,
        Some(PathBuf::from("/w"))
    );
}

#[test]
fn the_screens_option_sets_the_screens_folder() {
    assert_eq!(
        options(&["--screens", "/s"]).screens,
        Some(PathBuf::from("/s"))
    );
}

#[test]
fn the_node_option_sets_the_node_program() {
    assert_eq!(options(&["--node", "/opt/node"]).node, "/opt/node");
}

#[test]
fn the_port_option_sets_the_port() {
    assert_eq!(options(&["--port", "8080"]).port, 8080);
}

#[test]
fn the_largest_port_is_read() {
    assert_eq!(options(&["--port", "65535"]).port, 65535);
}

#[test]
fn the_character_option_sets_the_characters_name() {
    assert_eq!(options(&["--character", "robin"]).character, "robin");
}

#[test]
fn an_character_name_of_64_bytes_is_read() {
    let name = "a".repeat(64);
    assert_eq!(options(&["--character", &name]).character, name);
}

/// An option may stand anywhere in the command line, and a later one wins
/// (`PROG-options`).
#[test]
fn an_option_given_twice_keeps_the_last_value() {
    assert_eq!(options(&["--port", "1", "--port", "2"]).port, 2);
}

// read: the model.

#[test]
fn the_model_option_sets_the_model() {
    assert_eq!(
        options(&["--model", "p/m"]).model,
        Some(Model {
            provider: String::from("p"),
            model: String::from("m"),
        })
    );
}

#[test]
fn the_log_says_errors_and_warnings_unless_told_otherwise() {
    assert_eq!(options(&[]).log, Level::Warn);
    assert_eq!(Options::with_defaults(PathBuf::from("/d")).log, Level::Warn);
    assert!(HELP.contains("Default: warn."));
}

#[rstest]
#[case("error", Level::Error)]
#[case("warn", Level::Warn)]
#[case("info", Level::Info)]
#[case("verbose", Level::Verbose)]
fn the_log_option_sets_how_much_the_log_says(#[case] word: &str, #[case] level: Level) {
    assert_eq!(options(&["--log", word]).log, level);
}

#[test]
fn the_network_option_turns_the_network_trace_on_and_takes_no_value() {
    assert!(!options(&[]).network);
    assert!(options(&["--network"]).network);
    assert!(options(&["--network", "--log", "warn"]).network);
    assert_eq!(options(&["--network", "--log", "warn"]).log, Level::Warn);
    assert!(!Options::with_defaults(std::path::PathBuf::from("/d")).network);
}

#[test]
fn the_help_says_a_line_is_json_and_what_the_network_trace_never_holds() {
    assert!(HELP.contains("Each\n                     line is one JSON object."));
    assert!(HELP.contains("DATA/logs"));
    assert!(HELP.contains("Never a header, a query string or a body."));
}

/// A `--log` that names no level is an error (`PROG-options-strict`).
#[test]
fn the_log_option_refuses_a_word_that_is_no_level() {
    assert_eq!(
        refusal(&["--log", "debug"]),
        "--log \"debug\" is not error, warn, info or verbose"
    );
    assert_eq!(refusal(&["--log"]), "--log needs a value");
}

#[test]
fn the_model_option_reads_a_providers_model() {
    assert_eq!(
        options(&["--model", "p/m"]).model,
        Some(Model {
            provider: String::from("p"),
            model: String::from("m"),
        })
    );
}

#[test]
fn the_model_comes_from_the_environment_when_no_option_names_one() {
    let env = env_of(&[("THREAD_FLOW_MODEL", "p/m")]);
    let asked = read(&words(&["--data", "/d"]), "linux", &env);
    let Ok(Asked::Run(options)) = asked else {
        panic!("expected a run, got {asked:?}");
    };
    assert_eq!(
        options.model,
        Some(Model {
            provider: String::from("p"),
            model: String::from("m"),
        })
    );
}

#[test]
fn the_model_option_wins_over_the_environment() {
    let env = env_of(&[("THREAD_FLOW_MODEL", "p/m")]);
    let asked = read(&words(&["--data", "/d", "--model", "q/n"]), "linux", &env);
    let Ok(Asked::Run(options)) = asked else {
        panic!("expected a run, got {asked:?}");
    };
    assert_eq!(
        options.model,
        Some(Model {
            provider: String::from("q"),
            model: String::from("n"),
        })
    );
}

#[test]
fn a_good_model_option_wins_over_a_bad_model_in_the_environment() {
    let env = env_of(&[("THREAD_FLOW_MODEL", "nonsense")]);
    let asked = read(&words(&["--data", "/d", "--model", "p/m"]), "linux", &env);
    assert!(matches!(asked, Ok(Asked::Run(_))), "{asked:?}");
}

#[test]
fn an_empty_model_in_the_environment_counts_as_not_set() {
    let env = env_of(&[("THREAD_FLOW_MODEL", "")]);
    let asked = read(&words(&["--data", "/d"]), "linux", &env);
    let Ok(Asked::Run(options)) = asked else {
        panic!("expected a run, got {asked:?}");
    };
    assert_eq!(options.model, None);
}

#[test]
fn a_bad_model_in_the_environment_is_refused() {
    let env = env_of(&[("THREAD_FLOW_MODEL", "nonsense")]);
    assert!(read(&words(&["--data", "/d"]), "linux", &env).is_err());
}

#[test]
fn an_empty_model_option_is_refused() {
    assert!(read_with_data(&["--model", ""]).is_err());
}

#[test]
fn a_model_option_with_no_slash_is_refused() {
    assert!(read_with_data(&["--model", "x"]).is_err());
}

#[test]
fn a_model_option_with_no_provider_is_refused() {
    assert!(read_with_data(&["--model", "/m"]).is_err());
}

#[test]
fn a_model_option_with_no_model_is_refused() {
    assert!(read_with_data(&["--model", "p/"]).is_err());
}

// read: what is wrong.

#[rstest]
#[case("--data")]
#[case("--folder")]
#[case("--port")]
#[case("--screens")]
#[case("--node")]
#[case("--model")]
#[case("--character")]
#[case("--allow-origin")]
#[case("--sandbox")]
fn an_option_without_a_value_is_refused(#[case] option: &str) {
    assert_eq!(refusal(&[option]), format!("{option} needs a value"));
}

#[test]
fn an_unknown_option_is_refused_by_name() {
    let why = refusal(&["--bogus"]);
    assert!(why.contains("\"--bogus\""), "{why}");
}

#[test]
fn an_unknown_option_points_at_the_help() {
    assert!(refusal(&["--bogus"]).contains("--help"));
}

#[test]
fn a_bare_word_is_refused() {
    assert!(read_with_data(&["serve"]).is_err());
}

#[test]
fn port_zero_is_refused() {
    let why = refusal(&["--port", "0"]);
    assert!(why.contains("\"0\""), "{why}");
}

#[test]
fn a_port_that_is_text_is_refused() {
    assert!(read_with_data(&["--port", "http"]).is_err());
}

#[test]
fn a_port_over_65535_is_refused() {
    assert!(read_with_data(&["--port", "70000"]).is_err());
}

#[test]
fn a_negative_port_is_refused() {
    assert!(read_with_data(&["--port", "-1"]).is_err());
}

#[test]
fn an_empty_port_is_refused() {
    assert!(read_with_data(&["--port", ""]).is_err());
}

#[test]
fn an_empty_character_name_is_refused() {
    assert!(read_with_data(&["--character", ""]).is_err());
}

#[test]
fn an_character_name_of_65_bytes_is_refused() {
    let name = "a".repeat(65);
    assert!(read_with_data(&["--character", &name]).is_err());
}

#[test]
fn an_character_name_is_measured_in_bytes_not_characters() {
    // 33 characters of two bytes each: 66 bytes.
    let name = "é".repeat(33);
    assert!(read_with_data(&["--character", &name]).is_err());
}

// read: the origins allowed by name.

#[test]
fn no_origin_is_allowed_by_name_unless_one_is_given() {
    assert!(options(&[]).origins.is_empty());
}

#[test]
fn the_allow_origin_option_names_an_origin() {
    assert_eq!(
        options(&["--allow-origin", "http://localhost:1420"]).origins,
        ["http://localhost:1420"]
    );
}

#[test]
fn an_https_origin_is_read() {
    assert_eq!(
        options(&["--allow-origin", "https://dev.example:8443"]).origins,
        ["https://dev.example:8443"]
    );
}

#[test]
fn the_allow_origin_option_given_twice_names_both_in_order() {
    assert_eq!(
        options(&[
            "--allow-origin",
            "http://b:2",
            "--allow-origin",
            "http://a:1"
        ])
        .origins,
        ["http://b:2", "http://a:1"]
    );
}

#[test]
fn eight_origins_are_read() {
    let line = repeated("--allow-origin", 8, |n| {
        format!("http://localhost:{}", 2000 + n)
    });
    assert_eq!(options_of(&line).origins.len(), 8);
}

#[test]
fn a_ninth_origin_is_refused() {
    let line = repeated("--allow-origin", 9, |n| {
        format!("http://localhost:{}", 2000 + n)
    });
    assert!(refusal_of(&line).contains("--allow-origin"));
}

#[test]
fn an_origin_that_ends_with_a_slash_is_refused() {
    let why = refusal(&["--allow-origin", "http://localhost:1420/"]);
    assert!(why.contains("\"http://localhost:1420/\""), "{why}");
}

#[test]
fn an_origin_with_no_scheme_is_refused() {
    assert!(read_with_data(&["--allow-origin", "localhost:1420"]).is_err());
}

#[test]
fn an_origin_of_another_scheme_is_refused() {
    assert!(read_with_data(&["--allow-origin", "tauri://localhost"]).is_err());
}

#[test]
fn an_empty_origin_is_refused() {
    assert!(read_with_data(&["--allow-origin", ""]).is_err());
}

#[test]
fn an_origin_scheme_in_capitals_is_refused() {
    assert!(read_with_data(&["--allow-origin", "HTTP://localhost:1420"]).is_err());
}

/// An origin is a scheme, a host and a port, and no more.
#[test]
fn an_origin_that_is_only_a_scheme_is_refused() {
    assert!(read_with_data(&["--allow-origin", "http://"]).is_err());
}

// read: the protocol's token.

/// A token of the fewest characters a token may have.
const TOKEN: &str = "0123456789abcdef0123456789abcdef";

/// Reads a command line that names only its data folder, with `token` in
/// the environment.
fn read_with_token(token: &'static str) -> Result<Asked, String> {
    read(&words(&["--data", "/d"]), "linux", &move |name| {
        (name == "THREAD_FLOW_TOKEN").then(|| token.to_owned())
    })
}

fn token_refusal(token: &'static str) -> String {
    match read_with_token(token) {
        Err(why) => why,
        Ok(asked) => panic!("expected a refusal, got {asked:?}"),
    }
}

#[test]
fn no_token_is_set_unless_the_environment_holds_one() {
    assert_eq!(options(&[]).token, None);
}

#[test]
fn the_token_comes_from_the_environment() {
    let asked = read_with_token(TOKEN);
    let Ok(Asked::Run(options)) = asked else {
        panic!("expected a run, got {asked:?}");
    };
    assert_eq!(options.token.as_deref(), Some(TOKEN));
}

#[test]
fn a_token_of_32_characters_is_the_shortest_read() {
    assert_eq!(TOKEN.len(), 32, "the test's own premise");
    assert!(read_with_token(TOKEN).is_ok());
}

#[test]
fn an_empty_token_in_the_environment_counts_as_not_set() {
    let asked = read_with_token("");
    let Ok(Asked::Run(options)) = asked else {
        panic!("expected a run, got {asked:?}");
    };
    assert_eq!(options.token, None);
}

#[test]
fn a_token_of_31_characters_is_refused_by_the_variables_name() {
    let why = token_refusal("0123456789abcdef0123456789abcde");
    assert!(why.contains("THREAD_FLOW_TOKEN"), "{why}");
}

#[test]
fn a_refused_token_is_not_repeated_in_the_refusal() {
    let why = token_refusal("0123456789abcdef0123456789abcde");
    assert!(!why.contains("0123456789abcdef"), "{why}");
}

#[test]
fn a_token_that_is_not_ascii_is_refused() {
    assert!(read_with_token("0123456789abcdef0123456789abcdé").is_err());
}

#[test]
fn a_token_holding_a_semicolon_is_refused() {
    assert!(read_with_token("0123456789abcdef;0123456789abcdef").is_err());
}

#[test]
fn a_token_holding_a_space_is_refused() {
    assert!(read_with_token("0123456789abcdef 0123456789abcdef").is_err());
}

#[test]
fn a_token_holding_an_equals_sign_is_refused() {
    assert!(read_with_token("0123456789abcdef=0123456789abcdef").is_err());
}

/// A token with a line break in it can go in no header: no screen could
/// ever show it, and the session's cookie could not be set.
#[test]
fn a_token_holding_a_line_break_is_refused() {
    assert!(read_with_token("0123456789abcdef\n0123456789abcdef").is_err());
}

#[test]
fn the_help_names_the_token_variable_and_the_token_file() {
    assert!(HELP.contains("THREAD_FLOW_TOKEN"));
    assert!(HELP.contains("DATA/protocol.token"));
}

/// The help is for a person whose command line or environment is wrong.
#[test]
fn help_is_answered_even_when_the_token_in_the_environment_is_bad() {
    let asked = read(&words(&["--help"]), "linux", &|name| {
        (name == "THREAD_FLOW_TOKEN").then(|| String::from("short"))
    });
    assert_eq!(asked, Ok(Asked::Help));
}

#[test]
fn a_token_of_letters_digits_hyphens_and_underscores_is_read() {
    assert!(read_with_token("ABCdef-0123456789_ABCdef-0123456789").is_ok());
}

#[test]
fn a_token_holding_a_dot_is_refused() {
    assert!(read_with_token("0123456789abcdef.0123456789abcdef").is_err());
}

// read: the sandbox.

#[test]
fn the_sandbox_option_names_the_runtimes_entry_file() {
    assert_eq!(
        options(&["--sandbox", "/s/cli.js"]).sandbox,
        Some(PathBuf::from("/s/cli.js"))
    );
}

/// A command line that gives `option` `count` times, each with its own
/// value.
fn repeated(option: &str, count: usize, value: impl Fn(usize) -> String) -> Vec<String> {
    (0..count)
        .flat_map(|n| [option.to_owned(), value(n)])
        .collect()
}

fn options_of(line: &[String]) -> Options {
    let line: Vec<&str> = line.iter().map(String::as_str).collect();
    options(&line)
}

fn refusal_of(line: &[String]) -> String {
    let line: Vec<&str> = line.iter().map(String::as_str).collect();
    refusal(&line)
}
