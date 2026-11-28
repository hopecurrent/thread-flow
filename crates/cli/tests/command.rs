// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! Tests of `thread_flow_cli::command::read`: one command line read by steps 1 to
//! 7 of `CLI-order` (`specs/02-cli.md`, sections 2.2 and
//! 2.3): help, version, the options, the subcommand, the subcommand's own
//! arguments, the store and the caller, and standard input.

use std::ffi::OsString;
use std::io::{self, Cursor, Read};

use thread_flow_cli::command::{Asked, Command, DEFAULT_LIMIT, HELP, VERSION, read};
use thread_flow_domain::commitment::{Move, Party, Terms, What};
use thread_flow_domain::entry::{Change, Writer};
use thread_flow_domain::graph::{Edge, TaskId};
use thread_flow_domain::task::{Doer, DoneWhen};

const OPTION_TAIL: &str = " is not an option; the options are --store, --as, --doer, --when, --limit, --help and --version; put -- before a text that starts with a dash";
const SUBCOMMAND_TAIL: &str = " is not a subcommand; the subcommands are add, link, promise, decline, release, withdraw, accept, reject, counter, done, show, next, usage and help";
const NOT_UTF8: &str = "an argument is not UTF-8";
const NO_SUBCOMMAND: &str = "no subcommand given; run thread-flow-cli --help";
const NO_STORE: &str = "no store given; give --store PATH or set THREAD_FLOW_STORE";
const NO_CALLER: &str = "no caller given; give --as WHO or set THREAD_FLOW_AS";
const CONTROL: &str = "the text holds a control character";
const EMPTY: &str = "the text is empty";

// ---- helpers ----

const EVERY_SUBCOMMAND: [&[&str]; 6] = [
    &["add", "x"],
    &["link", "1", "part-of", "2"],
    &["promise", "1"],
    &["counter", "1", "x"],
    &["done", "1", "x"],
    &["show", "1"],
];

/// What `add -` gives when standard input gives `head`, then fails with `error`.
fn fails(head: &[u8], error: fn() -> io::Error) -> Result<Asked, String> {
    let mut failing = Failing {
        head: head.to_vec(),
        error,
    };
    read(&os(&["add", "-"]), Some("s"), Some("person"), &mut failing)
}

fn boom() -> io::Error {
    io::Error::other("boom")
}

/// Standard input that fails the test when it is read.
struct NoRead;

impl Read for NoRead {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        panic!("standard input was read");
    }
}

/// Standard input that gives one byte at a time.
struct Trickle {
    bytes: Vec<u8>,
    at: usize,
}

impl Read for Trickle {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.bytes.len() || buf.is_empty() {
            return Ok(0);
        }
        buf[0] = self.bytes[self.at];
        self.at += 1;
        Ok(1)
    }
}

/// Standard input that gives its head, then fails.
struct Failing {
    head: Vec<u8>,
    error: fn() -> io::Error,
}

impl Read for Failing {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.head.is_empty() {
            return Err((self.error)());
        }
        let n = self.head.len().min(buf.len());
        buf[..n].copy_from_slice(&self.head[..n]);
        self.head.drain(..n);
        Ok(n)
    }
}

fn os(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

#[cfg(windows)]
fn bad() -> OsString {
    std::os::windows::ffi::OsStringExt::from_wide(&[0xD800])
}

#[cfg(unix)]
fn bad() -> OsString {
    std::os::unix::ffi::OsStringExt::from_vec(vec![0xff])
}

/// Both variables given, standard input never read.
fn go(list: &[&str]) -> Result<Asked, String> {
    read(&os(list), Some("s"), Some("person"), &mut NoRead)
}

fn vars(list: &[&str], store: Option<&str>, caller: Option<&str>) -> Result<Asked, String> {
    read(&os(list), store, caller, &mut NoRead)
}

fn piped(list: &[&str], bytes: &[u8]) -> Result<Asked, String> {
    read(
        &os(list),
        Some("s"),
        Some("person"),
        &mut Cursor::new(bytes.to_vec()),
    )
}

fn ok(list: &[&str]) -> Asked {
    go(list).expect("the command line is good")
}

fn err(list: &[&str]) -> String {
    go(list).expect_err("the command line is bad")
}

fn err_os(args: &[OsString]) -> String {
    read(args, Some("s"), Some("person"), &mut NoRead).expect_err("the command line is bad")
}

fn err_piped(list: &[&str], bytes: &[u8]) -> String {
    piped(list, bytes).expect_err("the command line is bad")
}

fn err_vars(list: &[&str], store: Option<&str>, caller: Option<&str>) -> String {
    vars(list, store, caller).expect_err("the command line is bad")
}

fn terms(text: &str) -> Terms {
    Terms {
        what: What::new(text).expect("a good what"),
        by: None,
    }
}

fn id(number: u64) -> TaskId {
    TaskId::numbered(number)
}

fn asked(store: &str, caller: Writer, command: Command) -> Asked {
    Asked::Run {
        store: store.to_owned(),
        caller,
        command,
    }
}

/// What a good run with the default store and caller asks for.
fn run(command: Command) -> Asked {
    asked("s", Writer::Person, command)
}

fn character(name: &str) -> Doer {
    Doer::Character {
        model: name.to_owned(),
    }
}

fn add_of(text: &str, done_when: DoneWhen, doer: Doer) -> Command {
    Command::Write(Change::Add {
        terms: terms(text),
        done_when,
        doer,
    })
}

fn plain_add(text: &str) -> Command {
    add_of(text, DoneWhen::Person, Doer::Person)
}

fn make(number: u64, by: Party, mv: Move) -> Command {
    Command::Write(Change::Make {
        task: id(number),
        by,
        mv,
    })
}

fn next_of(doer: Option<Doer>, limit: usize) -> Command {
    Command::Next { doer, limit }
}

fn link_of(from: u64, kind: Edge, to: u64) -> Command {
    Command::Write(Change::Link {
        from: id(from),
        kind,
        to: id(to),
    })
}

fn unknown_option(arg: &str) -> String {
    format!("{arg:?}{OPTION_TAIL}")
}

fn unknown_subcommand(arg: &str) -> String {
    format!("{arg:?}{SUBCOMMAND_TAIL}")
}

fn bad_name(option: &str, name: &str) -> String {
    format!("{option} takes person or a name with no white space, not {name:?}")
}

fn bad_number(arg: &str) -> String {
    format!("{arg:?} is not a task number; a task number is digits only, such as 3")
}

fn bad_limit(arg: &str) -> String {
    format!("--limit takes a number from 1 to 1000, not {arg:?}")
}

fn too_long(bytes: usize) -> String {
    format!("the text is {bytes} bytes, and the largest is 1000")
}

fn too_many(arg: &str) -> String {
    format!("{arg:?} is one operand too many for add; put a text of two or more words in quotes")
}

fn text_of(n: usize) -> String {
    "a".repeat(n)
}

// ---- the constants ----

#[test]
fn cli_help_the_help_text_is_the_specs() {
    let spec = include_str!("../../../specs/02-cli.md");
    let from = spec.find("**`CLI-help`.**").expect("the id is in the spec");
    let block = &spec[from..];
    let start = block.find("```text\n").expect("a block") + "```text\n".len();
    let end = block[start..].find("\n```").expect("the block ends");
    assert_eq!(HELP, &block[start..start + end]);
}

#[test]
fn cli_version_the_version_text_is_the_name_a_space_and_the_package_version() {
    assert_eq!(
        VERSION,
        format!("thread-flow-cli {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn cli_subcommands_the_default_limit_is_twenty() {
    assert_eq!(DEFAULT_LIMIT, 20);
}

// ---- step 1: help ----

#[test]
fn cli_help_the_long_flag_asks_for_help() {
    assert_eq!(ok(&["--help"]), Asked::Help);
}

#[test]
fn cli_help_the_short_flag_asks_for_help() {
    assert_eq!(ok(&["-h"]), Asked::Help);
}

#[test]
fn cli_help_the_subcommand_help_asks_for_help() {
    assert_eq!(ok(&["help"]), Asked::Help);
}

#[test]
fn cli_help_the_flag_works_after_the_subcommand() {
    assert_eq!(ok(&["next", "--help"]), Asked::Help);
}

#[test]
fn cli_help_the_flag_works_after_the_operands() {
    assert_eq!(ok(&["add", "x", "-h"]), Asked::Help);
}

#[test]
fn cli_help_the_flag_works_between_operands() {
    assert_eq!(ok(&["link", "1", "--help", "part-of", "2"]), Asked::Help);
}

#[test]
fn cli_help_the_flag_needs_no_store_and_no_caller() {
    assert_eq!(vars(&["--help"], None, None), Ok(Asked::Help));
}

#[test]
fn cli_help_the_subcommand_needs_no_store_and_no_caller() {
    assert_eq!(vars(&["help"], None, None), Ok(Asked::Help));
}

#[test]
fn cli_help_the_subcommand_wins_over_every_other_argument() {
    assert_eq!(ok(&["help", "foo", "--jsn", "--doer"]), Asked::Help);
}

#[test]
fn cli_help_a_text_that_says_help_is_no_subcommand() {
    assert_eq!(ok(&["add", "help"]), run(plain_add("help")));
}

#[test]
fn cli_help_an_option_value_that_says_help_is_no_subcommand() {
    let want = asked("help", Writer::Person, plain_add("x"));
    assert_eq!(ok(&["--store", "help", "add", "x"]), want);
}

#[test]
fn cli_help_the_long_flag_as_an_option_value_is_no_flag() {
    let want = asked("--help", Writer::Person, plain_add("x"));
    assert_eq!(ok(&["--store", "--help", "add", "x"]), want);
}

#[test]
fn cli_help_the_short_flag_as_an_option_value_is_no_flag() {
    let want = asked("s", Writer::Character("-h".to_owned()), plain_add("x"));
    assert_eq!(ok(&["--as", "-h", "add", "x"]), want);
}

#[test]
fn cli_help_the_flag_with_a_value_after_equals_is_an_unknown_option() {
    assert_eq!(err(&["--help=x"]), unknown_option("--help=x"));
}

#[test]
fn cli_help_the_short_flag_with_more_letters_is_an_unknown_option() {
    assert_eq!(err(&["-hx"]), unknown_option("-hx"));
}

#[test]
fn cli_help_the_flag_is_exact_in_case() {
    assert_eq!(err(&["--Help"]), unknown_option("--Help"));
}

#[test]
fn cli_help_the_subcommand_is_exact_in_case() {
    assert_eq!(err(&["Help"]), unknown_subcommand("Help"));
}

#[test]
fn cli_help_the_flag_after_the_end_mark_is_an_operand() {
    assert_eq!(err(&["--", "--help"]), unknown_subcommand("--help"));
}

#[test]
fn cli_help_the_flag_after_the_end_mark_can_be_a_text() {
    assert_eq!(ok(&["add", "--", "--help"]), run(plain_add("--help")));
}

#[test]
fn cli_help_the_subcommand_after_the_end_mark_asks_for_help() {
    assert_eq!(ok(&["--", "help"]), Asked::Help);
}

#[test]
fn cli_help_the_flag_twice_is_no_error() {
    assert_eq!(ok(&["--help", "-h", "--help"]), Asked::Help);
}

#[test]
fn cli_order_help_wins_over_an_unknown_option() {
    assert_eq!(ok(&["--jsn", "--help"]), Asked::Help);
}

#[test]
fn cli_order_help_wins_over_an_unknown_option_after_it() {
    assert_eq!(ok(&["--help", "--jsn"]), Asked::Help);
}

#[test]
fn cli_order_help_wins_over_an_unknown_subcommand() {
    assert_eq!(ok(&["promse", "--help"]), Asked::Help);
}

#[test]
fn cli_order_help_wins_over_version_when_help_is_first() {
    assert_eq!(ok(&["--help", "--version"]), Asked::Help);
}

#[test]
fn cli_order_help_wins_over_version_when_version_is_first() {
    assert_eq!(ok(&["-V", "-h"]), Asked::Help);
}

#[test]
fn cli_order_help_wins_over_an_option_that_does_not_go_with_the_subcommand() {
    assert_eq!(ok(&["promise", "--limit", "0", "--help"]), Asked::Help);
}

#[test]
fn cli_order_help_wins_over_an_option_with_no_value() {
    assert_eq!(ok(&["--help", "--doer"]), Asked::Help);
}

#[test]
fn cli_order_help_wins_over_an_option_given_twice() {
    assert_eq!(ok(&["--as", "a", "--as", "b", "--help"]), Asked::Help);
}

#[test]
fn cli_order_help_wins_over_an_argument_that_is_not_utf8() {
    let args = [bad(), OsString::from("--help")];
    assert_eq!(read(&args, None, None, &mut NoRead), Ok(Asked::Help));
}

#[test]
fn cli_order_help_wins_over_an_option_value_that_is_not_utf8() {
    let args = [OsString::from("--store"), bad(), OsString::from("--help")];
    assert_eq!(read(&args, None, None, &mut NoRead), Ok(Asked::Help));
}

#[test]
fn cli_order_an_argument_that_is_not_utf8_is_never_the_subcommand_help() {
    let args = [bad(), OsString::from("help")];
    assert_eq!(err_os(&args), NOT_UTF8);
}

#[test]
fn cli_order_a_value_option_takes_the_next_argument_in_the_help_step() {
    assert_eq!(
        err(&["--store", "--help"]),
        "no subcommand given; run thread-flow-cli --help"
    );
}

// ---- step 2: version ----

#[test]
fn cli_version_the_long_flag_asks_for_the_version() {
    assert_eq!(ok(&["--version"]), Asked::Version);
}

#[test]
fn cli_version_the_short_flag_asks_for_the_version() {
    assert_eq!(ok(&["-V"]), Asked::Version);
}

#[test]
fn cli_version_the_flag_works_after_the_operands() {
    assert_eq!(ok(&["add", "x", "--version"]), Asked::Version);
}

#[test]
fn cli_version_the_flag_needs_no_store_and_no_caller() {
    assert_eq!(vars(&["-V"], None, None), Ok(Asked::Version));
}

#[test]
fn cli_version_the_flag_after_the_end_mark_is_an_operand() {
    assert_eq!(err(&["--", "--version"]), unknown_subcommand("--version"));
}

#[test]
fn cli_version_the_flag_as_an_option_value_is_no_flag() {
    let want = asked("--version", Writer::Person, plain_add("x"));
    assert_eq!(ok(&["--store", "--version", "add", "x"]), want);
}

#[test]
fn cli_version_the_short_flag_is_exact_in_case() {
    assert_eq!(err(&["-v"]), unknown_option("-v"));
}

#[test]
fn cli_version_the_flag_with_a_value_after_equals_is_an_unknown_option() {
    assert_eq!(err(&["--version=1"]), unknown_option("--version=1"));
}

#[test]
fn cli_order_version_wins_over_an_unknown_option() {
    assert_eq!(ok(&["--jsn", "--version"]), Asked::Version);
}

#[test]
fn cli_order_version_wins_over_an_unknown_subcommand() {
    assert_eq!(ok(&["promse", "-V"]), Asked::Version);
}

#[test]
fn cli_order_version_wins_over_an_option_with_no_value() {
    assert_eq!(ok(&["--version", "--limit"]), Asked::Version);
}

#[test]
fn cli_order_version_wins_over_an_argument_that_is_not_utf8() {
    let args = [bad(), OsString::from("-V")];
    assert_eq!(read(&args, None, None, &mut NoRead), Ok(Asked::Version));
}

#[test]
fn cli_order_version_wins_over_a_bad_value_for_the_subcommand() {
    assert_eq!(ok(&["promise", "two", "--version"]), Asked::Version);
}

// ---- step 3: the options ----

#[test]
fn cli_options_strict_an_unknown_option_is_an_error() {
    assert_eq!(err(&["--jsn", "next"]), unknown_option("--jsn"));
}

#[test]
fn cli_options_strict_the_whole_unknown_argument_is_quoted() {
    assert_eq!(err(&["--jsn=3", "next"]), unknown_option("--jsn=3"));
}

#[test]
fn cli_options_strict_the_unknown_option_message_is_whole() {
    assert_eq!(
        err(&["--jsn"]),
        "\"--jsn\" is not an option; the options are --store, --as, --doer, --when, --limit, --help and --version; put -- before a text that starts with a dash"
    );
}

#[test]
fn cli_options_strict_a_short_unknown_option_is_an_error() {
    assert_eq!(err(&["next", "-x"]), unknown_option("-x"));
}

#[test]
fn cli_options_strict_a_short_form_of_a_value_option_is_unknown() {
    assert_eq!(err(&["-s", "x", "next"]), unknown_option("-s"));
}

#[test]
fn cli_options_strict_a_double_dash_name_cut_at_the_first_equals_is_unknown() {
    assert_eq!(err(&["--=x", "next"]), unknown_option("--=x"));
}

#[test]
fn cli_options_strict_an_unknown_option_is_quoted_with_escapes() {
    assert_eq!(
        err(&["--a\"b\\c\td\ne", "next"]),
        "\"--a\\\"b\\\\c\\td\\ne\" is not an option; the options are --store, --as, --doer, --when, --limit, --help and --version; put -- before a text that starts with a dash"
    );
}

#[test]
fn cli_options_strict_an_unknown_option_after_the_operands_is_an_error() {
    assert_eq!(err(&["add", "x", "--jsn"]), unknown_option("--jsn"));
}

#[test]
fn cli_options_strict_a_text_that_starts_with_a_dash_is_an_unknown_option() {
    assert_eq!(err(&["add", "-x"]), unknown_option("-x"));
}

#[test]
fn cli_options_strict_a_negative_number_is_an_unknown_option() {
    assert_eq!(err(&["show", "-3"]), unknown_option("-3"));
}

#[test]
fn cli_options_strict_the_store_given_twice_is_an_error() {
    assert_eq!(
        err(&["--store", "a", "--store", "b", "next"]),
        "--store is given twice"
    );
}

#[test]
fn cli_options_strict_the_caller_given_twice_is_an_error() {
    assert_eq!(
        err(&["--as", "a", "next", "--as", "b"]),
        "--as is given twice"
    );
}

#[test]
fn cli_options_strict_the_doer_given_twice_is_an_error() {
    assert_eq!(
        err(&["--doer", "a", "--doer", "b", "next"]),
        "--doer is given twice"
    );
}

#[test]
fn cli_options_strict_the_mark_given_twice_is_an_error() {
    assert_eq!(
        err(&["add", "x", "--when", "check", "--when", "person"]),
        "--when is given twice"
    );
}

#[test]
fn cli_options_strict_the_limit_given_twice_is_an_error() {
    assert_eq!(
        err(&["next", "--limit", "1", "--limit", "2"]),
        "--limit is given twice"
    );
}

#[test]
fn cli_options_strict_an_option_given_twice_in_both_forms_is_an_error() {
    assert_eq!(
        err(&["next", "--doer=a", "--doer", "b"]),
        "--doer is given twice"
    );
}

#[test]
fn cli_options_strict_an_option_given_twice_in_the_equals_form_is_an_error() {
    assert_eq!(
        err(&["next", "--doer", "a", "--doer=b"]),
        "--doer is given twice"
    );
}

#[test]
fn cli_options_strict_an_option_given_twice_beats_one_the_subcommand_does_not_use() {
    assert_eq!(
        err(&["promise", "1", "--doer", "a", "--doer", "b"]),
        "--doer is given twice"
    );
}

#[test]
fn cli_options_strict_an_option_name_as_a_value_is_no_second_option() {
    let want = asked("s", Writer::Character("--as".to_owned()), plain_add("x"));
    assert_eq!(ok(&["--as", "--as", "add", "x"]), want);
}

#[test]
fn cli_options_strict_the_store_with_no_value_is_an_error() {
    assert_eq!(
        err(&["next", "--store"]),
        "--store needs a value: --store PATH"
    );
}

#[test]
fn cli_options_strict_the_caller_with_no_value_is_an_error() {
    assert_eq!(err(&["next", "--as"]), "--as needs a value: --as WHO");
}

#[test]
fn cli_options_strict_the_doer_with_no_value_is_an_error() {
    assert_eq!(err(&["next", "--doer"]), "--doer needs a value: --doer WHO");
}

#[test]
fn cli_options_strict_the_mark_with_no_value_is_an_error() {
    assert_eq!(
        err(&["add", "x", "--when"]),
        "--when needs a value: --when WHEN"
    );
}

#[test]
fn cli_options_strict_the_limit_with_no_value_is_an_error() {
    assert_eq!(
        err(&["next", "--limit"]),
        "--limit needs a value: --limit N"
    );
}

#[test]
fn cli_options_strict_an_option_with_no_value_comes_before_the_missing_subcommand() {
    assert_eq!(err(&["--store"]), "--store needs a value: --store PATH");
}

#[test]
fn cli_options_strict_an_empty_value_after_equals_is_a_value() {
    assert_eq!(err(&["next", "--limit="]), bad_limit(""));
}

#[test]
fn cli_options_strict_not_utf8_as_the_subcommand_is_an_error() {
    assert_eq!(err_os(&[bad()]), NOT_UTF8);
}

#[test]
fn cli_options_strict_not_utf8_as_an_operand_is_an_error() {
    assert_eq!(err_os(&[OsString::from("show"), bad()]), NOT_UTF8);
}

#[test]
fn cli_options_strict_not_utf8_after_the_end_mark_is_an_error() {
    let args = os(&["add", "--"]);
    let args = [args, vec![bad()]].concat();
    assert_eq!(err_os(&args), NOT_UTF8);
}

#[test]
fn cli_options_strict_not_utf8_as_an_option_value_is_an_error() {
    let args = [OsString::from("--store"), bad(), OsString::from("next")];
    assert_eq!(err_os(&args), NOT_UTF8);
}

#[test]
fn cli_options_strict_not_utf8_as_the_last_argument_is_an_error() {
    let args = [OsString::from("next"), OsString::from("--limit"), bad()];
    assert_eq!(err_os(&args), NOT_UTF8);
}

#[test]
fn cli_order_the_leftmost_error_of_step_3_wins_when_not_utf8_is_first() {
    let args = [bad(), OsString::from("--jsn")];
    assert_eq!(err_os(&args), NOT_UTF8);
}

#[test]
fn cli_order_the_leftmost_error_of_step_3_wins_when_an_unknown_option_is_first() {
    let args = [OsString::from("--jsn"), bad()];
    assert_eq!(err_os(&args), unknown_option("--jsn"));
}

#[test]
fn cli_order_the_leftmost_error_of_step_3_wins_when_an_option_twice_is_first() {
    let args = os(&["--as", "a", "--as", "b", "--jsn"]);
    assert_eq!(err_os(&args), "--as is given twice");
}

#[test]
fn cli_order_the_leftmost_error_of_step_3_wins_when_an_unknown_option_is_before_a_twice() {
    let args = os(&["--jsn", "--as", "a", "--as", "b"]);
    assert_eq!(err_os(&args), unknown_option("--jsn"));
}

#[test]
fn cli_order_the_leftmost_error_of_step_3_wins_over_an_option_with_no_value() {
    let args = os(&["--jsn", "--store"]);
    assert_eq!(err_os(&args), unknown_option("--jsn"));
}

#[test]
fn cli_order_an_option_with_no_value_loses_to_an_earlier_not_utf8() {
    let args = [bad(), OsString::from("--store")];
    assert_eq!(err_os(&args), NOT_UTF8);
}

#[test]
fn cli_order_step_3_beats_the_missing_subcommand() {
    assert_eq!(err(&["--jsn"]), unknown_option("--jsn"));
}

#[test]
fn cli_order_step_3_beats_an_unknown_subcommand() {
    assert_eq!(err(&["promse", "--jsn"]), unknown_option("--jsn"));
}

#[test]
fn cli_order_step_3_beats_an_option_that_goes_with_no_subcommand_of_step_5() {
    assert_eq!(
        err(&["promise", "--doer", "x", "--limit"]),
        "--limit needs a value: --limit N"
    );
}

#[test]
fn cli_order_step_3_beats_a_bad_operand_of_step_5() {
    assert_eq!(err(&["show", "two", "--jsn"]), unknown_option("--jsn"));
}

#[test]
fn cli_order_step_3_beats_a_missing_store() {
    assert_eq!(
        err_vars(&["--jsn", "next"], None, None),
        unknown_option("--jsn")
    );
}

// ---- the end mark and the dash alone ----

#[test]
fn cli_end_of_options_an_argument_after_the_end_mark_is_an_operand() {
    assert_eq!(ok(&["add", "--", "-x"]), run(plain_add("-x")));
}

#[test]
fn cli_end_of_options_an_option_after_the_end_mark_is_an_operand() {
    assert_eq!(err(&["add", "--", "x", "--doer"]), too_many("--doer"));
}

#[test]
fn cli_end_of_options_the_end_mark_before_the_subcommand_makes_it_an_operand() {
    assert_eq!(ok(&["--", "next"]), run(next_of(None, DEFAULT_LIMIT)));
}

#[test]
fn cli_end_of_options_an_option_before_the_end_mark_still_counts() {
    assert_eq!(
        ok(&["--doer", "a", "--", "next"]),
        run(next_of(Some(character("a")), DEFAULT_LIMIT))
    );
}

#[test]
fn cli_end_of_options_a_second_end_mark_is_an_operand() {
    assert_eq!(ok(&["add", "--", "--"]), run(plain_add("--")));
}

#[test]
fn cli_end_of_options_the_end_mark_as_an_option_value_is_no_end_mark() {
    let want = asked("--", Writer::Person, plain_add("x"));
    assert_eq!(ok(&["--store", "--", "add", "x"]), want);
}

#[test]
fn cli_end_of_options_an_option_after_a_value_that_is_the_end_mark_still_counts() {
    assert_eq!(err(&["--store", "--", "add", "-x"]), unknown_option("-x"));
}

#[test]
fn cli_end_of_options_the_end_mark_after_equals_is_a_value() {
    let want = asked("--", Writer::Person, plain_add("x"));
    assert_eq!(ok(&["--store=--", "add", "x"]), want);
}

#[test]
fn cli_end_of_options_the_end_mark_after_the_subcommand_is_no_operand() {
    assert_eq!(ok(&["next", "--"]), run(next_of(None, DEFAULT_LIMIT)));
}

#[test]
fn cli_end_of_options_the_dash_alone_is_no_option() {
    assert_eq!(err(&["-"]), unknown_subcommand("-"));
}

#[test]
fn cli_end_of_options_the_dash_alone_as_a_number_is_a_bad_number() {
    assert_eq!(err(&["show", "-"]), bad_number("-"));
}

#[test]
fn cli_end_of_options_the_dash_alone_as_a_kind_is_a_bad_kind() {
    assert_eq!(
        err(&["link", "1", "-", "2"]),
        "the kind of link is part-of or waits-on, not \"-\""
    );
}

#[test]
fn cli_end_of_options_the_dash_alone_as_an_option_value_is_a_value() {
    let want = asked("-", Writer::Person, plain_add("x"));
    assert_eq!(ok(&["--store", "-", "add", "x"]), want);
}

#[test]
fn cli_end_of_options_the_dash_alone_as_a_doer_is_a_name() {
    assert_eq!(
        ok(&["next", "--doer", "-"]),
        run(next_of(Some(character("-")), DEFAULT_LIMIT))
    );
}

// ---- step 4: the subcommand ----

#[test]
fn cli_no_subcommand_no_argument_is_an_error() {
    assert_eq!(err(&[]), NO_SUBCOMMAND);
}

#[test]
fn cli_no_subcommand_only_options_is_an_error() {
    assert_eq!(err(&["--store", "a", "--as=b"]), NO_SUBCOMMAND);
}

#[test]
fn cli_no_subcommand_only_the_end_mark_is_an_error() {
    assert_eq!(err(&["--"]), NO_SUBCOMMAND);
}

#[test]
fn cli_no_subcommand_the_error_needs_no_store() {
    assert_eq!(err_vars(&[], None, None), NO_SUBCOMMAND);
}

#[test]
fn cli_shape_an_unknown_subcommand_is_quoted_with_the_fourteen() {
    assert_eq!(
        err(&["promse"]),
        "\"promse\" is not a subcommand; the subcommands are add, link, promise, decline, release, withdraw, accept, reject, counter, done, show, next, usage and help"
    );
}

#[test]
fn cli_shape_the_subcommand_is_in_lower_case_only() {
    assert_eq!(err(&["Add", "x"]), unknown_subcommand("Add"));
}

#[test]
fn cli_shape_the_subcommand_is_matched_exactly() {
    assert_eq!(err(&["add ", "x"]), unknown_subcommand("add "));
}

#[test]
fn cli_shape_an_empty_subcommand_is_unknown() {
    assert_eq!(err(&[""]), unknown_subcommand(""));
}

#[test]
fn cli_shape_an_unknown_subcommand_is_quoted_with_escapes() {
    assert_eq!(
        err(&["a\"b\\c\td\ne"]),
        "\"a\\\"b\\\\c\\td\\ne\" is not a subcommand; the subcommands are add, link, promise, decline, release, withdraw, accept, reject, counter, done, show, next, usage and help"
    );
}

#[test]
fn cli_shape_the_subcommand_is_the_first_operand_after_options() {
    assert_eq!(
        ok(&["--store", "a", "--as", "b", "show", "1"]),
        asked("a", Writer::Character("b".to_owned()), Command::Show(id(1)))
    );
}

#[test]
fn cli_shape_the_first_operand_decides_even_when_a_later_one_is_a_subcommand() {
    assert_eq!(err(&["x", "show", "1"]), unknown_subcommand("x"));
}

#[test]
fn cli_order_step_4_beats_a_bad_option_of_step_5() {
    assert_eq!(
        err(&["promse", "--doer", "x"]),
        unknown_subcommand("promse")
    );
}

#[test]
fn cli_order_step_4_beats_a_missing_store() {
    assert_eq!(
        err_vars(&["promse"], None, None),
        unknown_subcommand("promse")
    );
}

// ---- the fourteen subcommands, each good ----

#[test]
fn cli_subcommands_add_adds_a_task_with_the_defaults() {
    assert_eq!(ok(&["add", "write it"]), run(plain_add("write it")));
}

#[test]
fn cli_subcommands_add_takes_a_doer_and_a_mark() {
    assert_eq!(
        ok(&["add", "write it", "--doer", "haiku", "--when", "check"]),
        run(add_of("write it", DoneWhen::Check, character("haiku")))
    );
}

#[test]
fn cli_subcommands_add_takes_the_mark_larger_task() {
    assert_eq!(
        ok(&["add", "x", "--when", "larger-task"]),
        run(add_of("x", DoneWhen::LargerTask, Doer::Person))
    );
}

#[test]
fn cli_subcommands_add_takes_the_mark_person() {
    assert_eq!(
        ok(&["add", "x", "--when", "person"]),
        run(add_of("x", DoneWhen::Person, Doer::Person))
    );
}

#[test]
fn cli_subcommands_add_takes_the_doer_person_as_the_person() {
    assert_eq!(ok(&["add", "x", "--doer", "person"]), run(plain_add("x")));
}

#[test]
fn cli_subcommands_add_holds_no_time() {
    let Asked::Run {
        command: Command::Write(Change::Add { terms, .. }),
        ..
    } = ok(&["add", "x"])
    else {
        panic!("add is a write of an add");
    };
    assert_eq!(terms.by, None);
}

#[test]
fn cli_subcommands_link_part_of_links_from_n_to_m() {
    assert_eq!(
        ok(&["link", "4", "part-of", "2"]),
        run(link_of(4, Edge::PartOf, 2))
    );
}

#[test]
fn cli_subcommands_link_waits_on_links_from_n_to_m() {
    assert_eq!(
        ok(&["link", "4", "waits-on", "2"]),
        run(link_of(4, Edge::WaitsOn, 2))
    );
}

#[test]
fn cli_subcommands_promise_is_a_performer_move() {
    assert_eq!(
        ok(&["promise", "3"]),
        run(make(3, Party::Performer, Move::Promise))
    );
}

#[test]
fn cli_subcommands_decline_is_a_performer_move() {
    assert_eq!(
        ok(&["decline", "3"]),
        run(make(3, Party::Performer, Move::Decline))
    );
}

#[test]
fn cli_subcommands_release_is_a_performer_move() {
    assert_eq!(
        ok(&["release", "3"]),
        run(make(3, Party::Performer, Move::Release))
    );
}

#[test]
fn cli_subcommands_withdraw_is_a_requester_move() {
    assert_eq!(
        ok(&["withdraw", "3"]),
        run(make(3, Party::Requester, Move::Withdraw))
    );
}

#[test]
fn cli_subcommands_accept_is_a_requester_move() {
    assert_eq!(
        ok(&["accept", "3"]),
        run(make(3, Party::Requester, Move::Accept))
    );
}

#[test]
fn cli_subcommands_reject_is_a_requester_move() {
    assert_eq!(
        ok(&["reject", "3"]),
        run(make(3, Party::Requester, Move::Reject))
    );
}

#[test]
fn cli_subcommands_counter_offers_a_text_and_no_time() {
    assert_eq!(
        ok(&["counter", "3", "other terms"]),
        run(Command::Write(Change::Counter {
            task: id(3),
            offer: terms("other terms"),
        }))
    );
}

#[test]
fn cli_subcommands_done_reports_a_result() {
    assert_eq!(
        ok(&["done", "3", "it works"]),
        run(Command::Write(Change::ReportDone {
            task: id(3),
            result: What::new("it works").expect("a good what"),
        }))
    );
}

#[test]
fn cli_subcommands_show_prints_one_task() {
    assert_eq!(ok(&["show", "3"]), run(Command::Show(id(3))));
}

#[test]
fn cli_subcommands_show_task_zero() {
    assert_eq!(ok(&["show", "0"]), run(Command::Show(id(0))));
}

#[test]
fn cli_subcommands_next_has_the_default_limit_and_no_doer() {
    assert_eq!(ok(&["next"]), run(next_of(None, 20)));
}

#[test]
fn cli_subcommands_next_takes_a_doer() {
    assert_eq!(
        ok(&["next", "--doer", "haiku"]),
        run(next_of(Some(character("haiku")), 20))
    );
}

#[test]
fn cli_subcommands_next_takes_the_doer_person_as_the_person() {
    assert_eq!(
        ok(&["next", "--doer", "person"]),
        run(next_of(Some(Doer::Person), 20))
    );
}

#[test]
fn cli_subcommands_next_takes_a_limit() {
    assert_eq!(ok(&["next", "--limit", "5"]), run(next_of(None, 5)));
}

// ---- the options in both forms and every place ----

#[test]
fn cli_options_the_store_before_the_subcommand_in_two_arguments() {
    assert_eq!(
        ok(&["--store", "a.db", "next"]),
        asked("a.db", Writer::Person, next_of(None, 20))
    );
}

#[test]
fn cli_options_the_store_before_the_subcommand_after_equals() {
    assert_eq!(
        ok(&["--store=a.db", "next"]),
        asked("a.db", Writer::Person, next_of(None, 20))
    );
}

#[test]
fn cli_options_the_store_value_is_cut_at_the_first_equals_only() {
    assert_eq!(
        ok(&["--store=a=b", "next"]),
        asked("a=b", Writer::Person, next_of(None, 20))
    );
}

#[test]
fn cli_options_the_store_between_operands() {
    assert_eq!(
        ok(&["counter", "1", "--store", "a.db", "x"]),
        asked(
            "a.db",
            Writer::Person,
            Command::Write(Change::Counter {
                task: id(1),
                offer: terms("x")
            })
        )
    );
}

#[test]
fn cli_options_the_store_after_the_operands_after_equals() {
    assert_eq!(
        ok(&["show", "1", "--store=a.db"]),
        asked("a.db", Writer::Person, Command::Show(id(1)))
    );
}

#[test]
fn cli_options_the_caller_before_the_subcommand_in_two_arguments() {
    assert_eq!(
        ok(&["--as", "haiku", "next"]),
        asked(
            "s",
            Writer::Character("haiku".to_owned()),
            next_of(None, 20)
        )
    );
}

#[test]
fn cli_options_the_caller_between_operands_after_equals() {
    assert_eq!(
        ok(&["link", "1", "--as=haiku", "part-of", "2"]),
        asked(
            "s",
            Writer::Character("haiku".to_owned()),
            link_of(1, Edge::PartOf, 2)
        )
    );
}

#[test]
fn cli_options_the_caller_after_the_operands() {
    assert_eq!(
        ok(&["show", "1", "--as", "haiku"]),
        asked(
            "s",
            Writer::Character("haiku".to_owned()),
            Command::Show(id(1))
        )
    );
}

#[test]
fn cli_options_the_doer_before_the_subcommand_in_two_arguments() {
    assert_eq!(
        ok(&["--doer", "haiku", "add", "x"]),
        run(add_of("x", DoneWhen::Person, character("haiku")))
    );
}

#[test]
fn cli_options_the_doer_between_the_subcommand_and_its_operand_after_equals() {
    assert_eq!(
        ok(&["add", "--doer=haiku", "x"]),
        run(add_of("x", DoneWhen::Person, character("haiku")))
    );
}

#[test]
fn cli_options_the_doer_after_the_operands() {
    assert_eq!(
        ok(&["add", "x", "--doer", "haiku"]),
        run(add_of("x", DoneWhen::Person, character("haiku")))
    );
}

#[test]
fn cli_options_the_doer_after_equals_with_a_second_equals_in_the_name() {
    assert_eq!(
        ok(&["next", "--doer=a=b"]),
        run(next_of(Some(character("a=b")), 20))
    );
}

#[test]
fn cli_options_the_mark_before_the_subcommand_in_two_arguments() {
    assert_eq!(
        ok(&["--when", "check", "add", "x"]),
        run(add_of("x", DoneWhen::Check, Doer::Person))
    );
}

#[test]
fn cli_options_the_mark_after_equals_after_the_operands() {
    assert_eq!(
        ok(&["add", "x", "--when=larger-task"]),
        run(add_of("x", DoneWhen::LargerTask, Doer::Person))
    );
}

#[test]
fn cli_options_the_limit_before_the_subcommand_in_two_arguments() {
    assert_eq!(ok(&["--limit", "7", "next"]), run(next_of(None, 7)));
}

#[test]
fn cli_options_the_limit_after_equals_after_the_subcommand() {
    assert_eq!(ok(&["next", "--limit=7"]), run(next_of(None, 7)));
}

#[test]
fn cli_options_an_option_value_may_look_like_an_option() {
    assert_eq!(
        ok(&["next", "--doer", "--limit", "--limit", "3"]),
        run(next_of(Some(character("--limit")), 3))
    );
}

#[test]
fn cli_options_an_option_value_may_be_the_end_mark_when_it_is_a_name() {
    assert_eq!(
        ok(&["next", "--doer", "--"]),
        run(next_of(Some(character("--")), 20))
    );
}

#[test]
fn cli_options_an_option_value_may_be_empty_in_two_arguments() {
    assert_eq!(err(&["next", "--doer", ""]), bad_name("--doer", ""));
}

#[test]
fn cli_options_several_options_in_every_place_together() {
    assert_eq!(
        ok(&[
            "--store",
            "a",
            "add",
            "--when=check",
            "x",
            "--doer",
            "h",
            "--as=b"
        ]),
        asked(
            "a",
            Writer::Character("b".to_owned()),
            add_of("x", DoneWhen::Check, character("h"))
        )
    );
}

// ---- step 5: options the subcommand does not use ----

#[test]
fn cli_options_strict_the_doer_does_not_go_with_promise() {
    assert_eq!(
        err(&["promise", "1", "--doer", "x"]),
        "--doer goes with add and next, not with promise"
    );
}

#[test]
fn cli_options_strict_the_doer_does_not_go_with_link() {
    assert_eq!(
        err(&["link", "--doer=x", "1", "part-of", "2"]),
        "--doer goes with add and next, not with link"
    );
}

#[test]
fn cli_options_strict_the_doer_does_not_go_with_show() {
    assert_eq!(
        err(&["--doer", "x", "show", "1"]),
        "--doer goes with add and next, not with show"
    );
}

#[test]
fn cli_options_strict_the_doer_does_not_go_with_done() {
    assert_eq!(
        err(&["done", "1", "r", "--doer", "x"]),
        "--doer goes with add and next, not with done"
    );
}

#[test]
fn cli_options_strict_the_mark_does_not_go_with_next() {
    assert_eq!(
        err(&["next", "--when", "check"]),
        "--when goes with add, not with next"
    );
}

#[test]
fn cli_options_strict_the_mark_does_not_go_with_counter() {
    assert_eq!(
        err(&["counter", "1", "x", "--when=check"]),
        "--when goes with add, not with counter"
    );
}

#[test]
fn cli_options_strict_the_limit_does_not_go_with_add() {
    assert_eq!(
        err(&["add", "x", "--limit", "5"]),
        "--limit goes with next, not with add"
    );
}

#[test]
fn cli_options_strict_the_limit_does_not_go_with_show() {
    assert_eq!(
        err(&["show", "1", "--limit=5"]),
        "--limit goes with next, not with show"
    );
}

#[test]
fn cli_options_strict_the_store_goes_with_every_subcommand() {
    assert_eq!(
        ok(&["accept", "1", "--store", "a", "--as", "b"]),
        asked(
            "a",
            Writer::Character("b".to_owned()),
            make(1, Party::Requester, Move::Accept)
        )
    );
}

#[test]
fn cli_options_strict_an_option_that_does_not_go_beats_its_own_bad_value() {
    assert_eq!(
        err(&["promise", "1", "--doer", ""]),
        "--doer goes with add and next, not with promise"
    );
}

#[test]
fn cli_options_strict_a_mark_that_does_not_go_beats_its_own_bad_value() {
    assert_eq!(
        err(&["next", "--when", "soon"]),
        "--when goes with add, not with next"
    );
}

#[test]
fn cli_options_strict_a_limit_that_does_not_go_beats_its_own_bad_value() {
    assert_eq!(
        err(&["add", "x", "--limit", "0"]),
        "--limit goes with next, not with add"
    );
}

// ---- step 5: bad values ----

#[test]
fn cli_options_the_mark_soon_is_bad() {
    assert_eq!(
        err(&["add", "x", "--when", "soon"]),
        "--when takes check, larger-task or person, not \"soon\""
    );
}

#[test]
fn cli_options_the_mark_is_exact_in_case() {
    assert_eq!(
        err(&["add", "x", "--when=Check"]),
        "--when takes check, larger-task or person, not \"Check\""
    );
}

#[test]
fn cli_options_the_mark_empty_is_bad() {
    assert_eq!(
        err(&["add", "x", "--when="]),
        "--when takes check, larger-task or person, not \"\""
    );
}

#[test]
fn cli_options_the_limit_one_is_good() {
    assert_eq!(ok(&["next", "--limit", "1"]), run(next_of(None, 1)));
}

#[test]
fn cli_options_the_limit_one_thousand_is_good() {
    assert_eq!(ok(&["next", "--limit", "1000"]), run(next_of(None, 1000)));
}

#[test]
fn cli_options_the_limit_zero_is_bad() {
    assert_eq!(err(&["next", "--limit", "0"]), bad_limit("0"));
}

#[test]
fn cli_options_the_limit_one_thousand_and_one_is_bad() {
    assert_eq!(err(&["next", "--limit", "1001"]), bad_limit("1001"));
}

#[test]
fn cli_options_the_limit_with_zeros_in_front_is_good() {
    assert_eq!(ok(&["next", "--limit", "007"]), run(next_of(None, 7)));
}

#[test]
fn cli_options_the_limit_with_zeros_in_front_is_checked_by_value() {
    assert_eq!(err(&["next", "--limit=0001001"]), bad_limit("0001001"));
}

#[test]
fn cli_options_the_limit_of_only_zeros_is_bad() {
    assert_eq!(err(&["next", "--limit=000"]), bad_limit("000"));
}

#[test]
fn cli_options_the_limit_that_overflows_a_u64_is_bad() {
    assert_eq!(
        err(&["next", "--limit", "99999999999999999999999"]),
        bad_limit("99999999999999999999999")
    );
}

#[test]
fn cli_options_the_limit_with_a_plus_is_bad() {
    assert_eq!(err(&["next", "--limit", "+5"]), bad_limit("+5"));
}

#[test]
fn cli_options_the_limit_with_a_minus_is_bad() {
    assert_eq!(err(&["next", "--limit", "-1"]), bad_limit("-1"));
}

#[test]
fn cli_options_the_limit_with_letters_is_bad() {
    assert_eq!(err(&["next", "--limit", "5x"]), bad_limit("5x"));
}

#[test]
fn cli_options_the_limit_with_a_space_is_bad() {
    assert_eq!(err(&["next", "--limit", " 5"]), bad_limit(" 5"));
}

#[test]
fn cli_options_the_limit_empty_is_bad() {
    assert_eq!(err(&["next", "--limit", ""]), bad_limit(""));
}

#[test]
fn cli_names_the_empty_doer_is_bad() {
    assert_eq!(err(&["add", "x", "--doer="]), bad_name("--doer", ""));
}

#[test]
fn cli_names_a_doer_of_one_hundred_bytes_is_good() {
    let name = text_of(100);
    assert_eq!(
        ok(&["next", "--doer", &name]),
        run(next_of(Some(character(&name)), 20))
    );
}

#[test]
fn cli_names_a_doer_of_one_hundred_and_one_bytes_is_bad() {
    let name = text_of(101);
    assert_eq!(err(&["next", "--doer", &name]), bad_name("--doer", &name));
}

#[test]
fn cli_names_a_doer_of_one_byte_is_good() {
    assert_eq!(
        ok(&["next", "--doer", "h"]),
        run(next_of(Some(character("h")), 20))
    );
}

#[test]
fn cli_names_a_doer_counts_bytes_not_characters_at_the_edge() {
    let name = "é".repeat(50);
    assert_eq!(
        ok(&["next", "--doer", &name]),
        run(next_of(Some(character(&name)), 20))
    );
}

#[test]
fn cli_names_a_doer_counts_bytes_not_characters_over_the_edge() {
    let name = "é".repeat(51);
    assert_eq!(err(&["next", "--doer", &name]), bad_name("--doer", &name));
}

#[test]
fn cli_names_a_doer_with_a_space_is_bad() {
    assert_eq!(
        err(&["next", "--doer", "my character"]),
        bad_name("--doer", "my character")
    );
}

#[test]
fn cli_names_a_doer_with_a_non_ascii_space_is_bad() {
    assert_eq!(
        err(&["next", "--doer", "a\u{a0}b"]),
        bad_name("--doer", "a\u{a0}b")
    );
}

#[test]
fn cli_names_a_doer_with_a_control_character_is_bad() {
    assert_eq!(
        err(&["next", "--doer", "a\u{1b}b"]),
        bad_name("--doer", "a\u{1b}b")
    );
}

#[test]
fn cli_names_a_doer_with_a_tab_is_bad_and_quoted_with_an_escape() {
    assert_eq!(err(&["next", "--doer", "a\tb"]), bad_name("--doer", "a\tb"));
}

#[test]
fn cli_names_a_doer_of_a_leading_space_is_bad() {
    assert_eq!(err(&["next", "--doer", " a"]), bad_name("--doer", " a"));
}

#[test]
fn cli_names_a_doer_of_a_trailing_line_break_is_bad_and_quoted_with_an_escape() {
    assert_eq!(err(&["next", "--doer", "a\n"]), bad_name("--doer", "a\n"));
}

#[test]
fn cli_names_a_doer_is_person_only_in_lower_case() {
    assert_eq!(
        ok(&["next", "--doer", "Person"]),
        run(next_of(Some(character("Person")), 20))
    );
}

#[test]
fn cli_names_a_doer_with_a_quote_is_a_name() {
    assert_eq!(
        ok(&["next", "--doer", "a\"b"]),
        run(next_of(Some(character("a\"b")), 20))
    );
}

// ---- step 5: operands ----

#[test]
fn cli_order_a_second_operand_of_add_is_one_too_many() {
    assert_eq!(err(&["add", "x", "the"]), too_many("the"));
}

#[test]
fn cli_order_a_third_operand_of_add_is_the_one_too_many_named() {
    assert_eq!(err(&["add", "x", "the", "cat"]), too_many("the"));
}

#[test]
fn cli_order_the_operand_too_many_is_quoted_with_escapes() {
    assert_eq!(
        err(&["add", "x", "a\"b\\c\td\ne"]),
        "\"a\\\"b\\\\c\\td\\ne\" is one operand too many for add; put a text of two or more words in quotes"
    );
}

#[test]
fn cli_order_an_operand_too_many_is_named_even_when_it_is_empty() {
    assert_eq!(err(&["add", "x", ""]), too_many(""));
}

#[test]
fn cli_order_an_operand_too_many_is_named_even_when_it_would_be_a_bad_text() {
    assert_eq!(err(&["add", "x", "\u{1b}"]), too_many("\u{1b}"));
}

#[test]
fn cli_order_an_operand_too_many_beats_a_missing_store() {
    assert_eq!(err_vars(&["add", "x", "y"], None, None), too_many("y"));
}

#[test]
fn cli_order_a_bad_task_number_is_an_error() {
    assert_eq!(err(&["promise", "two"]), bad_number("two"));
}

#[test]
fn cli_numbers_an_empty_task_number_is_bad() {
    assert_eq!(err(&["show", ""]), bad_number(""));
}

#[test]
fn cli_numbers_a_task_number_with_a_plus_is_bad() {
    assert_eq!(err(&["show", "+3"]), bad_number("+3"));
}

#[test]
fn cli_numbers_a_task_number_with_a_point_is_bad() {
    assert_eq!(err(&["show", "3.0"]), bad_number("3.0"));
}

#[test]
fn cli_numbers_a_task_number_with_a_space_is_bad() {
    assert_eq!(err(&["show", "3 "]), bad_number("3 "));
}

#[test]
fn cli_numbers_a_task_number_with_a_letter_after_digits_is_bad() {
    assert_eq!(err(&["show", "3a"]), bad_number("3a"));
}

#[test]
fn cli_numbers_the_largest_u64_is_good() {
    assert_eq!(
        ok(&["show", "18446744073709551615"]),
        run(Command::Show(id(u64::MAX)))
    );
}

#[test]
fn cli_numbers_one_more_than_the_largest_u64_is_over() {
    assert_eq!(
        err(&["show", "18446744073709551616"]),
        "\"18446744073709551616\" is over the largest task number"
    );
}

#[test]
fn cli_numbers_twenty_nines_are_over() {
    assert_eq!(
        err(&["show", "99999999999999999999"]),
        "\"99999999999999999999\" is over the largest task number"
    );
}

#[test]
fn cli_numbers_zeros_in_front_are_good() {
    assert_eq!(ok(&["show", "007"]), run(Command::Show(id(7))));
}

#[test]
fn cli_numbers_zeros_alone_are_task_zero() {
    assert_eq!(ok(&["show", "000"]), run(Command::Show(id(0))));
}

#[test]
fn cli_numbers_many_zeros_in_front_of_the_largest_are_good() {
    assert_eq!(
        ok(&["show", "000000000018446744073709551615"]),
        run(Command::Show(id(u64::MAX)))
    );
}

#[test]
fn cli_numbers_many_zeros_in_front_of_one_more_are_over() {
    assert_eq!(
        err(&["show", "0018446744073709551616"]),
        "\"0018446744073709551616\" is over the largest task number"
    );
}

#[test]
fn cli_numbers_a_task_number_is_quoted_with_escapes() {
    assert_eq!(err(&["show", "a\"b"]), bad_number("a\"b"));
}

#[test]
fn cli_numbers_the_second_number_of_link_is_checked() {
    assert_eq!(err(&["link", "1", "part-of", "two"]), bad_number("two"));
}

#[test]
fn cli_numbers_the_second_number_of_link_may_overflow() {
    assert_eq!(
        err(&["link", "1", "waits-on", "18446744073709551616"]),
        "\"18446744073709551616\" is over the largest task number"
    );
}

#[test]
fn cli_numbers_the_number_of_counter_is_checked() {
    assert_eq!(err(&["counter", "x", "y"]), bad_number("x"));
}

#[test]
fn cli_numbers_the_number_of_done_is_checked() {
    assert_eq!(err(&["done", "x", "y"]), bad_number("x"));
}

#[test]
fn cli_numbers_the_number_of_each_move_is_checked() {
    [
        "promise", "decline", "release", "withdraw", "accept", "reject", "show",
    ]
    .into_iter()
    .for_each(|name| {
        assert_eq!(err(&[name, "x"]), bad_number("x"), "{name}");
    });
}

#[test]
fn cli_error_wording_a_bad_kind_of_link_is_quoted() {
    assert_eq!(
        err(&["link", "1", "blocks", "2"]),
        "the kind of link is part-of or waits-on, not \"blocks\""
    );
}

#[test]
fn cli_subcommands_the_kind_of_link_is_exact_in_case() {
    assert_eq!(
        err(&["link", "1", "Part-Of", "2"]),
        "the kind of link is part-of or waits-on, not \"Part-Of\""
    );
}

#[test]
fn cli_error_wording_an_empty_kind_of_link_is_quoted() {
    assert_eq!(
        err(&["link", "1", "", "2"]),
        "the kind of link is part-of or waits-on, not \"\""
    );
}

#[test]
fn cli_order_a_bad_kind_of_link_beats_a_missing_second_number() {
    assert_eq!(
        err(&["link", "1", "blocks"]),
        "the kind of link is part-of or waits-on, not \"blocks\""
    );
}

#[test]
fn cli_error_wording_the_kind_of_link_is_quoted_with_escapes() {
    assert_eq!(
        err(&["link", "1", "a\nb", "2"]),
        "the kind of link is part-of or waits-on, not \"a\\nb\""
    );
}

#[test]
fn cli_order_the_leftmost_operand_error_wins_when_the_number_is_first() {
    assert_eq!(err(&["link", "two", "blocks", "x"]), bad_number("two"));
}

#[test]
fn cli_order_the_leftmost_operand_error_wins_when_the_kind_is_first() {
    assert_eq!(
        err(&["link", "1", "blocks", "x"]),
        "the kind of link is part-of or waits-on, not \"blocks\""
    );
}

#[test]
fn cli_order_the_leftmost_error_of_step_5_wins_when_an_operand_is_first() {
    assert_eq!(err(&["promise", "two", "--doer", "x"]), bad_number("two"));
}

#[test]
fn cli_order_the_leftmost_error_of_step_5_wins_when_an_option_is_first() {
    assert_eq!(
        err(&["promise", "--doer", "x", "two"]),
        "--doer goes with add and next, not with promise"
    );
}

#[test]
fn cli_order_the_leftmost_error_of_step_5_wins_when_a_bad_text_is_first() {
    assert_eq!(err(&["add", "", "--doer", ""]), EMPTY);
}

#[test]
fn cli_order_the_leftmost_error_of_step_5_wins_when_a_bad_doer_is_first() {
    assert_eq!(err(&["add", "--doer", "", ""]), bad_name("--doer", ""));
}

#[test]
fn cli_order_the_leftmost_error_of_step_5_wins_when_a_bad_mark_is_before_a_bad_doer() {
    assert_eq!(
        err(&["add", "x", "--when", "soon", "--doer", ""]),
        "--when takes check, larger-task or person, not \"soon\""
    );
}

#[test]
fn cli_order_the_leftmost_error_of_step_5_wins_when_a_bad_doer_is_before_a_bad_mark() {
    assert_eq!(
        err(&["add", "x", "--doer", "", "--when", "soon"]),
        bad_name("--doer", "")
    );
}

#[test]
fn cli_order_the_leftmost_error_of_step_5_wins_when_a_bad_limit_is_before_a_bad_doer() {
    assert_eq!(err(&["next", "--limit", "0", "--doer", ""]), bad_limit("0"));
}

#[test]
fn cli_order_the_leftmost_error_of_step_5_wins_when_a_bad_text_is_before_too_many() {
    assert_eq!(err(&["add", "", "x"]), EMPTY);
}

#[test]
fn cli_order_the_leftmost_error_of_step_5_wins_when_too_many_is_before_a_bad_option() {
    assert_eq!(err(&["add", "x", "y", "--when", "soon"]), too_many("y"));
}

#[test]
fn cli_order_the_leftmost_error_of_step_5_wins_when_a_bad_option_is_before_too_many() {
    assert_eq!(
        err(&["add", "x", "--when", "soon", "y"]),
        "--when takes check, larger-task or person, not \"soon\""
    );
}

#[test]
fn cli_order_an_error_of_step_5_beats_a_missing_operand() {
    assert_eq!(
        err(&["counter", "1", "--doer", "x"]),
        "--doer goes with add and next, not with counter"
    );
}

#[test]
fn cli_order_a_bad_given_operand_beats_a_missing_operand() {
    assert_eq!(err(&["counter", "two"]), bad_number("two"));
}

#[test]
fn cli_order_step_5_beats_a_missing_store() {
    assert_eq!(err_vars(&["show", "two"], None, None), bad_number("two"));
}

#[test]
fn cli_order_step_5_beats_a_missing_caller() {
    assert_eq!(
        err_vars(&["show", "two"], Some("s"), None),
        bad_number("two")
    );
}

#[test]
fn cli_order_step_5_beats_a_bad_caller_name() {
    assert_eq!(
        err_vars(&["show", "two"], Some("s"), Some("my character")),
        bad_number("two")
    );
}

#[test]
fn cli_order_step_5_beats_reading_standard_input() {
    assert_eq!(err(&["add", "-", "x"]), too_many("x"));
}

// ---- the text checks ----

#[test]
fn cli_text_an_empty_text_is_an_error() {
    assert_eq!(err(&["add", ""]), EMPTY);
}

#[test]
fn cli_text_a_text_of_one_byte_is_good() {
    assert_eq!(ok(&["add", "a"]), run(plain_add("a")));
}

#[test]
fn cli_text_a_text_of_one_thousand_bytes_is_good() {
    let text = text_of(1000);
    assert_eq!(ok(&["add", &text]), run(plain_add(&text)));
}

#[test]
fn cli_text_a_text_of_one_thousand_and_one_bytes_is_too_long() {
    assert_eq!(err(&["add", &text_of(1001)]), too_long(1001));
}

#[test]
fn cli_text_a_text_of_twelve_hundred_and_four_bytes_is_too_long() {
    assert_eq!(
        err(&["add", &text_of(1204)]),
        "the text is 1204 bytes, and the largest is 1000"
    );
}

#[test]
fn cli_text_the_size_counts_bytes_at_the_edge() {
    let text = "é".repeat(500);
    assert_eq!(ok(&["add", &text]), run(plain_add(&text)));
}

#[test]
fn cli_text_the_size_counts_bytes_over_the_edge() {
    let text = "é".repeat(501);
    assert_eq!(err(&["add", &text]), too_long(1002));
}

#[test]
fn cli_text_a_control_character_is_an_error() {
    assert_eq!(err(&["add", "a\u{1b}b"]), CONTROL);
}

#[test]
fn cli_text_a_null_character_is_an_error() {
    assert_eq!(err(&["add", "a\0b"]), CONTROL);
}

#[test]
fn cli_text_a_carriage_return_is_an_error() {
    assert_eq!(err(&["add", "a\rb"]), CONTROL);
}

#[test]
fn cli_text_a_line_break_is_good() {
    assert_eq!(ok(&["add", "a\nb"]), run(plain_add("a\nb")));
}

#[test]
fn cli_text_a_tab_is_good() {
    assert_eq!(ok(&["add", "a\tb"]), run(plain_add("a\tb")));
}

#[test]
fn cli_text_white_space_alone_is_good() {
    assert_eq!(ok(&["add", " \t\n "]), run(plain_add(" \t\n ")));
}

#[test]
fn cli_text_a_text_with_a_trailing_line_break_keeps_it_from_the_command_line() {
    assert_eq!(ok(&["add", "a\n"]), run(plain_add("a\n")));
}

#[test]
fn cli_text_a_text_with_a_carriage_return_and_a_line_break_is_an_error() {
    assert_eq!(err(&["add", "a\r\nb"]), CONTROL);
}

#[test]
fn cli_text_the_size_check_comes_before_the_control_character_check() {
    let text = format!("{}\u{1b}", text_of(1000));
    assert_eq!(err(&["add", &text]), too_long(1001));
}

#[test]
fn cli_text_a_text_of_one_thousand_bytes_with_a_control_character_is_a_control_error() {
    let text = format!("{}\u{1b}", text_of(999));
    assert_eq!(err(&["add", &text]), CONTROL);
}

#[test]
fn cli_text_the_counter_offer_is_held_to_the_size() {
    assert_eq!(err(&["counter", "1", &text_of(1001)]), too_long(1001));
}

#[test]
fn cli_text_the_counter_offer_of_one_thousand_bytes_is_good() {
    let text = text_of(1000);
    assert_eq!(
        ok(&["counter", "1", &text]),
        run(Command::Write(Change::Counter {
            task: id(1),
            offer: terms(&text)
        }))
    );
}

#[test]
fn cli_text_the_counter_offer_is_held_to_the_empty_check() {
    assert_eq!(err(&["counter", "1", ""]), EMPTY);
}

#[test]
fn cli_text_the_counter_offer_is_held_to_the_control_check() {
    assert_eq!(err(&["counter", "1", "a\u{7}"]), CONTROL);
}

#[test]
fn cli_text_the_result_is_held_to_the_size() {
    assert_eq!(err(&["done", "1", &text_of(1001)]), too_long(1001));
}

#[test]
fn cli_text_the_result_of_one_thousand_bytes_is_good() {
    let text = text_of(1000);
    assert_eq!(
        ok(&["done", "1", &text]),
        run(Command::Write(Change::ReportDone {
            task: id(1),
            result: What::new(&text).expect("a good what")
        }))
    );
}

#[test]
fn cli_text_the_result_is_held_to_the_empty_check() {
    assert_eq!(err(&["done", "1", ""]), EMPTY);
}

#[test]
fn cli_text_the_result_is_held_to_the_control_check() {
    assert_eq!(err(&["done", "1", "a\u{7}"]), CONTROL);
}

// ---- the missing operands ----

#[test]
fn cli_order_add_with_no_text_needs_a_text() {
    assert_eq!(err(&["add"]), "add needs a text: add WHAT");
}

#[test]
fn cli_order_link_with_no_operand_needs_a_task_number() {
    assert_eq!(err(&["link"]), "link needs a task number: link N part-of M");
}

#[test]
fn cli_order_link_with_one_operand_needs_a_kind_of_link() {
    assert_eq!(
        err(&["link", "1"]),
        "link needs a kind of link: link N part-of M"
    );
}

#[test]
fn cli_order_link_with_two_operands_needs_a_second_task_number() {
    assert_eq!(
        err(&["link", "1", "waits-on"]),
        "link needs a second task number: link N part-of M"
    );
}

#[test]
fn cli_order_each_single_number_subcommand_needs_a_task_number() {
    [
        "promise", "decline", "release", "withdraw", "accept", "reject", "show",
    ]
    .into_iter()
    .for_each(|name| {
        let want = format!("{name} needs a task number: {name} N");
        assert_eq!(err(&[name]), want);
    });
}

#[test]
fn cli_order_counter_with_no_operand_needs_a_task_number() {
    assert_eq!(
        err(&["counter"]),
        "counter needs a task number: counter N WHAT"
    );
}

#[test]
fn cli_order_counter_with_a_number_needs_a_text() {
    assert_eq!(
        err(&["counter", "1"]),
        "counter needs a text: counter N WHAT"
    );
}

#[test]
fn cli_order_done_with_no_operand_needs_a_task_number() {
    assert_eq!(err(&["done"]), "done needs a task number: done N RESULT");
}

#[test]
fn cli_order_done_with_a_number_needs_a_result() {
    assert_eq!(err(&["done", "1"]), "done needs a result: done N RESULT");
}

#[test]
fn cli_order_a_missing_operand_comes_after_the_last_argument_with_options_given() {
    assert_eq!(
        err(&["add", "--doer", "x", "--when", "check"]),
        "add needs a text: add WHAT"
    );
}

#[test]
fn cli_order_a_missing_operand_beats_a_missing_store() {
    assert_eq!(
        err_vars(&["show"], None, None),
        "show needs a task number: show N"
    );
}

#[test]
fn cli_order_next_needs_no_operand() {
    assert_eq!(ok(&["next"]), run(next_of(None, 20)));
}

// ---- step 6: the store and the caller ----

#[test]
fn cli_env_the_store_comes_from_the_option() {
    assert_eq!(
        vars(&["--store", "a", "next"], None, Some("person")),
        Ok(asked("a", Writer::Person, next_of(None, 20)))
    );
}

#[test]
fn cli_env_the_store_comes_from_the_variable() {
    assert_eq!(
        vars(&["next"], Some("v"), Some("person")),
        Ok(asked("v", Writer::Person, next_of(None, 20)))
    );
}

#[test]
fn cli_env_the_store_option_wins_over_the_variable() {
    assert_eq!(
        vars(&["--store=a", "next"], Some("v"), Some("person")),
        Ok(asked("a", Writer::Person, next_of(None, 20)))
    );
}

#[test]
fn cli_env_an_empty_store_option_falls_back_to_the_variable() {
    assert_eq!(
        vars(&["--store=", "next"], Some("v"), Some("person")),
        Ok(asked("v", Writer::Person, next_of(None, 20)))
    );
}

#[test]
fn cli_env_an_empty_store_option_in_two_arguments_falls_back_to_the_variable() {
    assert_eq!(
        vars(&["--store", "", "next"], Some("v"), Some("person")),
        Ok(asked("v", Writer::Person, next_of(None, 20)))
    );
}

#[test]
fn cli_env_an_empty_store_variable_is_not_given() {
    assert_eq!(err_vars(&["next"], Some(""), Some("person")), NO_STORE);
}

#[test]
fn cli_env_an_empty_store_option_and_an_empty_variable_are_not_given() {
    assert_eq!(
        err_vars(&["--store=", "next"], Some(""), Some("person")),
        NO_STORE
    );
}

#[test]
fn cli_env_no_store_is_an_error() {
    assert_eq!(
        err_vars(&["next"], None, Some("person")),
        "no store given; give --store PATH or set THREAD_FLOW_STORE"
    );
}

#[test]
fn cli_env_no_store_is_an_error_for_every_subcommand() {
    EVERY_SUBCOMMAND.into_iter().for_each(|list| {
        assert_eq!(err_vars(list, None, Some("person")), NO_STORE, "{list:?}");
    });
}

#[test]
fn cli_env_the_caller_comes_from_the_option() {
    assert_eq!(
        vars(&["--as", "haiku", "next"], Some("s"), None),
        Ok(asked(
            "s",
            Writer::Character("haiku".to_owned()),
            next_of(None, 20)
        ))
    );
}

#[test]
fn cli_env_the_caller_comes_from_the_variable() {
    assert_eq!(
        vars(&["next"], Some("s"), Some("haiku")),
        Ok(asked(
            "s",
            Writer::Character("haiku".to_owned()),
            next_of(None, 20)
        ))
    );
}

#[test]
fn cli_env_the_caller_option_wins_over_the_variable() {
    assert_eq!(
        vars(&["--as=haiku", "next"], Some("s"), Some("sonnet")),
        Ok(asked(
            "s",
            Writer::Character("haiku".to_owned()),
            next_of(None, 20)
        ))
    );
}

#[test]
fn cli_env_the_caller_option_person_wins_over_an_character_variable() {
    assert_eq!(
        vars(&["--as=person", "next"], Some("s"), Some("sonnet")),
        Ok(asked("s", Writer::Person, next_of(None, 20)))
    );
}

#[test]
fn cli_env_the_caller_variable_person_is_the_person() {
    assert_eq!(
        vars(&["next"], Some("s"), Some("person")),
        Ok(asked("s", Writer::Person, next_of(None, 20)))
    );
}

#[test]
fn cli_env_an_empty_caller_option_falls_back_to_the_variable() {
    assert_eq!(
        vars(&["--as=", "next"], Some("s"), Some("haiku")),
        Ok(asked(
            "s",
            Writer::Character("haiku".to_owned()),
            next_of(None, 20)
        ))
    );
}

#[test]
fn cli_env_an_empty_caller_variable_is_not_given() {
    assert_eq!(err_vars(&["next"], Some("s"), Some("")), NO_CALLER);
}

#[test]
fn cli_env_no_caller_is_an_error() {
    assert_eq!(
        err_vars(&["next"], Some("s"), None),
        "no caller given; give --as WHO or set THREAD_FLOW_AS"
    );
}

#[test]
fn cli_env_no_caller_is_an_error_for_every_subcommand() {
    EVERY_SUBCOMMAND.into_iter().for_each(|list| {
        assert_eq!(err_vars(list, Some("s"), None), NO_CALLER, "{list:?}");
    });
}

#[test]
fn cli_order_no_store_comes_before_no_caller() {
    assert_eq!(err_vars(&["next"], None, None), NO_STORE);
}

#[test]
fn cli_order_no_caller_comes_before_a_bad_name() {
    assert_eq!(err_vars(&["next", "--as", ""], Some("s"), None), NO_CALLER);
}

#[test]
fn cli_order_no_store_comes_before_a_bad_caller_name() {
    assert_eq!(
        err_vars(&["--as", "my character", "next"], None, None),
        NO_STORE
    );
}

#[test]
fn cli_names_a_bad_caller_option_is_an_error() {
    assert_eq!(
        err(&["--as", "my character", "next"]),
        "--as takes person or a name with no white space, not \"my character\""
    );
}

#[test]
fn cli_names_a_bad_caller_variable_is_an_error_with_the_same_message() {
    assert_eq!(
        err_vars(&["next"], Some("s"), Some("my character")),
        "--as takes person or a name with no white space, not \"my character\""
    );
}

#[test]
fn cli_names_a_bad_caller_option_wins_over_a_good_variable_in_the_message() {
    assert_eq!(
        err_vars(&["--as=a b", "next"], Some("s"), Some("haiku")),
        bad_name("--as", "a b")
    );
}

#[test]
fn cli_names_a_good_caller_option_hides_a_bad_variable() {
    assert_eq!(
        vars(&["--as=haiku", "next"], Some("s"), Some("a b")),
        Ok(asked(
            "s",
            Writer::Character("haiku".to_owned()),
            next_of(None, 20)
        ))
    );
}

#[test]
fn cli_names_a_caller_of_one_hundred_bytes_is_good() {
    let name = text_of(100);
    assert_eq!(
        vars(&["next"], Some("s"), Some(&name)),
        Ok(asked(
            "s",
            Writer::Character(name.clone()),
            next_of(None, 20)
        ))
    );
}

#[test]
fn cli_names_a_caller_of_one_hundred_and_one_bytes_is_bad() {
    let name = text_of(101);
    assert_eq!(
        err_vars(&["next"], Some("s"), Some(&name)),
        bad_name("--as", &name)
    );
}

#[test]
fn cli_names_a_caller_option_of_one_hundred_and_one_bytes_is_bad() {
    let name = text_of(101);
    assert_eq!(err(&["next", "--as", &name]), bad_name("--as", &name));
}

#[test]
fn cli_names_a_caller_with_a_control_character_is_bad() {
    assert_eq!(
        err(&["next", "--as", "a\u{1b}"]),
        bad_name("--as", "a\u{1b}")
    );
}

#[test]
fn cli_names_a_caller_with_a_tab_is_bad() {
    assert_eq!(
        err_vars(&["next"], Some("s"), Some("a\tb")),
        bad_name("--as", "a\tb")
    );
}

#[test]
fn cli_names_a_caller_with_a_non_ascii_space_is_bad() {
    assert_eq!(
        err_vars(&["next"], Some("s"), Some("a\u{2003}b")),
        bad_name("--as", "a\u{2003}b")
    );
}

#[test]
fn cli_names_a_caller_counts_bytes_not_characters() {
    let good = "é".repeat(50);
    let over = "é".repeat(51);
    assert_eq!(
        vars(&["next"], Some("s"), Some(&good)),
        Ok(asked(
            "s",
            Writer::Character(good.clone()),
            next_of(None, 20)
        ))
    );
    assert_eq!(
        err_vars(&["next"], Some("s"), Some(&over)),
        bad_name("--as", &over)
    );
}

#[test]
fn cli_names_a_caller_called_person_in_other_case_is_an_character() {
    assert_eq!(
        vars(&["next"], Some("s"), Some("PERSON")),
        Ok(asked(
            "s",
            Writer::Character("PERSON".to_owned()),
            next_of(None, 20)
        ))
    );
}

#[test]
fn cli_order_step_6_comes_before_step_7() {
    let got = read(&os(&["add", "-"]), None, Some("person"), &mut NoRead);
    assert_eq!(got, Err(NO_STORE.to_owned()));
}

#[test]
fn cli_order_a_missing_caller_comes_before_step_7() {
    let got = read(&os(&["add", "-"]), Some("s"), None, &mut NoRead);
    assert_eq!(got, Err(NO_CALLER.to_owned()));
}

#[test]
fn cli_order_a_bad_caller_name_comes_before_step_7() {
    let got = read(&os(&["add", "-"]), Some("s"), Some("a b"), &mut NoRead);
    assert_eq!(got, Err(bad_name("--as", "a b")));
}

// ---- step 7: standard input ----

#[test]
fn cli_stdin_a_dash_as_the_text_of_add_reads_standard_input() {
    assert_eq!(piped(&["add", "-"], b"hello"), Ok(run(plain_add("hello"))));
}

#[test]
fn cli_stdin_a_dash_as_the_offer_of_counter_reads_standard_input() {
    assert_eq!(
        piped(&["counter", "2", "-"], b"hello"),
        Ok(run(Command::Write(Change::Counter {
            task: id(2),
            offer: terms("hello")
        })))
    );
}

#[test]
fn cli_stdin_a_dash_as_the_result_of_done_reads_standard_input() {
    assert_eq!(
        piped(&["done", "2", "-"], b"hello"),
        Ok(run(Command::Write(Change::ReportDone {
            task: id(2),
            result: What::new("hello").expect("a good what")
        })))
    );
}

#[test]
fn cli_stdin_a_dash_after_the_end_mark_reads_standard_input() {
    assert_eq!(
        piped(&["add", "--", "-"], b"hello"),
        Ok(run(plain_add("hello")))
    );
}

#[test]
fn cli_stdin_a_dash_with_options_around_it_reads_standard_input() {
    assert_eq!(
        piped(&["--doer", "h", "add", "-", "--when=check"], b"hello"),
        Ok(run(add_of("hello", DoneWhen::Check, character("h"))))
    );
}

#[test]
fn cli_stdin_the_text_is_read_to_the_end() {
    let mut slow = Trickle {
        bytes: b"hello world".to_vec(),
        at: 0,
    };
    let got = read(&os(&["add", "-"]), Some("s"), Some("person"), &mut slow);
    assert_eq!(got, Ok(run(plain_add("hello world"))));
}

#[test]
fn cli_stdin_one_line_break_at_the_end_is_dropped() {
    assert_eq!(
        piped(&["add", "-"], b"hello\n"),
        Ok(run(plain_add("hello")))
    );
}

#[test]
fn cli_stdin_a_carriage_return_and_a_line_break_at_the_end_are_dropped() {
    assert_eq!(
        piped(&["add", "-"], b"hello\r\n"),
        Ok(run(plain_add("hello")))
    );
}

#[test]
fn cli_stdin_only_one_line_break_at_the_end_is_dropped() {
    assert_eq!(
        piped(&["add", "-"], b"hello\n\n"),
        Ok(run(plain_add("hello\n")))
    );
}

#[test]
fn cli_stdin_a_line_break_inside_is_kept() {
    assert_eq!(piped(&["add", "-"], b"a\nb"), Ok(run(plain_add("a\nb"))));
}

#[test]
fn cli_stdin_each_carriage_return_and_line_break_inside_becomes_one_line_break() {
    assert_eq!(
        piped(&["add", "-"], b"a\r\nb\r\nc\r\n"),
        Ok(run(plain_add("a\nb\nc")))
    );
}

#[test]
fn cli_stdin_a_lone_carriage_return_stays_and_is_a_control_character() {
    assert_eq!(err_piped(&["add", "-"], b"a\rb"), CONTROL);
}

#[test]
fn cli_stdin_a_carriage_return_at_the_end_stays_and_is_a_control_character() {
    assert_eq!(err_piped(&["add", "-"], b"a\r"), CONTROL);
}

#[test]
fn cli_stdin_two_carriage_returns_before_a_line_break_leave_one() {
    assert_eq!(err_piped(&["add", "-"], b"a\r\r\n"), CONTROL);
}

#[test]
fn cli_stdin_a_line_break_then_a_carriage_return_is_no_pair() {
    assert_eq!(err_piped(&["add", "-"], b"a\n\rb"), CONTROL);
}

#[test]
fn cli_stdin_a_tab_inside_is_kept() {
    assert_eq!(piped(&["add", "-"], b"a\tb"), Ok(run(plain_add("a\tb"))));
}

#[test]
fn cli_stdin_a_line_break_alone_is_an_empty_text() {
    assert_eq!(err_piped(&["add", "-"], b"\n"), EMPTY);
}

#[test]
fn cli_stdin_a_carriage_return_and_a_line_break_alone_are_an_empty_text() {
    assert_eq!(err_piped(&["add", "-"], b"\r\n"), EMPTY);
}

#[test]
fn cli_stdin_nothing_is_an_empty_text() {
    assert_eq!(err_piped(&["add", "-"], b""), EMPTY);
}

#[test]
fn cli_stdin_two_line_breaks_are_a_text_of_white_space() {
    assert_eq!(piped(&["add", "-"], b"\n\n"), Ok(run(plain_add("\n"))));
}

#[test]
fn cli_stdin_white_space_alone_is_good() {
    assert_eq!(
        piped(&["add", "-"], b"  \t \n"),
        Ok(run(plain_add("  \t ")))
    );
}

#[test]
fn cli_stdin_a_text_of_one_thousand_bytes_is_good() {
    let text = text_of(1000);
    assert_eq!(
        piped(&["add", "-"], text.as_bytes()),
        Ok(run(plain_add(&text)))
    );
}

#[test]
fn cli_stdin_a_text_of_one_thousand_bytes_and_a_line_break_is_good() {
    let text = text_of(1000);
    let bytes = format!("{text}\n");
    assert_eq!(
        piped(&["add", "-"], bytes.as_bytes()),
        Ok(run(plain_add(&text)))
    );
}

#[test]
fn cli_stdin_a_text_of_one_thousand_bytes_and_a_carriage_return_and_a_line_break_is_good() {
    let text = text_of(1000);
    let bytes = format!("{text}\r\n");
    assert_eq!(
        piped(&["add", "-"], bytes.as_bytes()),
        Ok(run(plain_add(&text)))
    );
}

#[test]
fn cli_stdin_a_text_of_one_thousand_and_one_bytes_is_too_long() {
    assert_eq!(
        err_piped(&["add", "-"], text_of(1001).as_bytes()),
        too_long(1001)
    );
}

#[test]
fn cli_stdin_a_text_of_one_thousand_and_one_bytes_and_a_line_break_is_too_long() {
    let bytes = format!("{}\n", text_of(1001));
    assert_eq!(err_piped(&["add", "-"], bytes.as_bytes()), too_long(1001));
}

#[test]
fn cli_stdin_the_size_is_counted_after_the_carriage_returns_are_turned() {
    let bytes = format!("{}\r\n{}", text_of(500), text_of(499));
    assert_eq!(
        piped(&["add", "-"], bytes.as_bytes()),
        Ok(run(plain_add(&format!(
            "{}\n{}",
            text_of(500),
            text_of(499)
        ))))
    );
}

#[test]
fn cli_stdin_the_size_check_comes_before_the_control_check() {
    let bytes = format!("{}\u{1b}", text_of(1000));
    assert_eq!(err_piped(&["add", "-"], bytes.as_bytes()), too_long(1001));
}

#[test]
fn cli_stdin_a_control_character_is_an_error() {
    assert_eq!(err_piped(&["add", "-"], b"a\x1bb"), CONTROL);
}

#[test]
fn cli_stdin_the_counter_offer_is_held_to_the_size() {
    assert_eq!(
        err_piped(&["counter", "1", "-"], text_of(1001).as_bytes()),
        too_long(1001)
    );
}

#[test]
fn cli_stdin_the_result_is_held_to_the_empty_check() {
    assert_eq!(err_piped(&["done", "1", "-"], b""), EMPTY);
}

#[test]
fn cli_stdin_the_result_is_held_to_the_control_check() {
    assert_eq!(err_piped(&["done", "1", "-"], b"\x07"), CONTROL);
}

#[test]
fn cli_stdin_bytes_that_are_not_utf8_are_an_error() {
    assert_eq!(
        err_piped(&["add", "-"], &[0xff, 0xfe]),
        "standard input is not UTF-8"
    );
}

#[test]
fn cli_stdin_a_cut_multibyte_character_is_not_utf8() {
    assert_eq!(
        err_piped(&["add", "-"], &[b'a', 0xc3]),
        "standard input is not UTF-8"
    );
}

#[test]
fn cli_stdin_a_multibyte_text_is_good() {
    assert_eq!(
        piped(&["add", "-"], "héllo\n".as_bytes()),
        Ok(run(plain_add("héllo")))
    );
}

#[test]
fn cli_stdin_a_read_that_fails_is_an_error_with_its_reason() {
    assert_eq!(
        fails(b"", boom),
        Err("standard input could not be read: boom".to_owned())
    );
}

#[test]
fn cli_stdin_a_read_that_fails_after_some_bytes_is_an_error() {
    assert_eq!(
        fails(b"abc", boom),
        Err("standard input could not be read: boom".to_owned())
    );
}

#[test]
fn cli_stdin_the_reason_is_the_display_of_the_error() {
    let denied = || io::Error::from(io::ErrorKind::PermissionDenied);
    assert_eq!(
        fails(b"", denied),
        Err(format!("standard input could not be read: {}", denied()))
    );
}

#[test]
fn cli_stdin_a_failing_read_comes_before_the_utf8_check() {
    assert_eq!(
        fails(&[0xff], boom),
        Err("standard input could not be read: boom".to_owned())
    );
}

#[test]
fn cli_stdin_the_utf8_check_comes_before_the_text_checks() {
    assert_eq!(
        err_piped(&["add", "-"], &[0xff, 0x1b]),
        "standard input is not UTF-8"
    );
}

// ---- standard input is read only for a dash in a text's place ----

#[test]
fn cli_no_prompt_a_text_on_the_command_line_does_not_read_standard_input() {
    assert_eq!(ok(&["add", "x"]), run(plain_add("x")));
}

#[test]
fn cli_no_prompt_a_counter_offer_on_the_command_line_does_not_read_standard_input() {
    assert!(go(&["counter", "1", "x"]).is_ok());
}

#[test]
fn cli_no_prompt_a_result_on_the_command_line_does_not_read_standard_input() {
    assert!(go(&["done", "1", "x"]).is_ok());
}

#[test]
fn cli_no_prompt_show_does_not_read_standard_input() {
    assert!(go(&["show", "1"]).is_ok());
}

#[test]
fn cli_no_prompt_next_does_not_read_standard_input() {
    assert!(go(&["next"]).is_ok());
}

#[test]
fn cli_no_prompt_a_move_does_not_read_standard_input() {
    assert!(go(&["promise", "1"]).is_ok());
}

#[test]
fn cli_no_prompt_help_does_not_read_standard_input() {
    assert_eq!(ok(&["help"]), Asked::Help);
}

#[test]
fn cli_no_prompt_version_does_not_read_standard_input() {
    assert_eq!(ok(&["--version"]), Asked::Version);
}

#[test]
fn cli_no_prompt_a_dash_as_the_store_does_not_read_standard_input() {
    assert!(go(&["--store", "-", "next"]).is_ok());
}

#[test]
fn cli_no_prompt_a_dash_as_the_doer_does_not_read_standard_input() {
    assert!(go(&["add", "x", "--doer", "-"]).is_ok());
}

#[test]
fn cli_no_prompt_a_dash_as_a_task_number_does_not_read_standard_input() {
    assert_eq!(err(&["promise", "-"]), bad_number("-"));
}

#[test]
fn cli_no_prompt_a_dash_in_the_number_place_of_counter_does_not_read_standard_input() {
    assert_eq!(err(&["counter", "-", "-"]), bad_number("-"));
}

#[test]
fn cli_no_prompt_a_dash_in_the_number_place_of_done_does_not_read_standard_input() {
    assert_eq!(err(&["done", "-", "-"]), bad_number("-"));
}

#[test]
fn cli_no_prompt_a_second_dash_for_add_does_not_read_standard_input() {
    assert_eq!(err(&["add", "-", "-"]), too_many("-"));
}

#[test]
fn cli_no_prompt_a_missing_text_does_not_read_standard_input() {
    assert_eq!(err(&["done", "1"]), "done needs a result: done N RESULT");
}

#[test]
fn cli_no_prompt_a_dash_with_an_error_in_step_5_does_not_read_standard_input() {
    assert_eq!(
        err(&["add", "-", "--when", "soon"]),
        "--when takes check, larger-task or person, not \"soon\""
    );
}

#[test]
fn cli_no_prompt_a_dash_with_an_error_in_step_3_does_not_read_standard_input() {
    assert_eq!(err(&["add", "-", "--jsn"]), unknown_option("--jsn"));
}

#[test]
fn cli_no_prompt_a_dash_for_a_missing_store_does_not_read_standard_input() {
    assert_eq!(err_vars(&["add", "-"], None, Some("person")), NO_STORE);
}

// ---- the cases the outline settled ----

fn too_many_for(name: &str, arg: &str) -> String {
    format!("{arg:?} is one operand too many for {name}; put a text of two or more words in quotes")
}

#[test]
fn cli_options_strict_a_last_option_given_twice_and_with_no_value_is_given_twice() {
    assert_eq!(
        err(&["next", "--doer", "a", "--doer"]),
        "--doer is given twice"
    );
}

#[test]
fn cli_order_one_operand_too_many_for_a_move_names_the_move() {
    assert_eq!(err(&["promise", "3", "4"]), too_many_for("promise", "4"));
}

#[test]
fn cli_order_one_operand_too_many_for_link_names_link() {
    assert_eq!(
        err(&["link", "1", "part-of", "2", "3"]),
        too_many_for("link", "3")
    );
}

#[test]
fn cli_order_one_operand_too_many_for_counter_names_counter() {
    assert_eq!(
        err(&["counter", "1", "x", "y"]),
        too_many_for("counter", "y")
    );
}

#[test]
fn cli_order_one_operand_too_many_for_done_names_done() {
    assert_eq!(err(&["done", "1", "x", "y"]), too_many_for("done", "y"));
}

#[test]
fn cli_order_one_operand_too_many_for_show_names_show() {
    assert_eq!(err(&["show", "1", "2"]), too_many_for("show", "2"));
}

#[test]
fn cli_order_one_operand_too_many_for_next_names_next() {
    assert_eq!(err(&["next", "3"]), too_many_for("next", "3"));
}

#[test]
fn cli_order_a_move_operand_too_many_that_is_a_bad_number_is_too_many() {
    assert_eq!(
        err(&["promise", "1", "two"]),
        too_many_for("promise", "two")
    );
}

#[test]
fn cli_order_a_link_operand_too_many_that_is_a_bad_number_is_too_many() {
    assert_eq!(
        err(&["link", "1", "part-of", "2", "x"]),
        too_many_for("link", "x")
    );
}

#[test]
fn cli_order_a_counter_operand_too_many_that_is_a_bad_text_is_too_many() {
    assert_eq!(err(&["counter", "1", "x", ""]), too_many_for("counter", ""));
}

#[test]
fn cli_order_a_done_operand_too_many_that_is_a_bad_text_is_too_many() {
    assert_eq!(
        err(&["done", "1", "x", "\u{1b}"]),
        too_many_for("done", "\u{1b}")
    );
}

#[test]
fn cli_numbers_an_arabic_indic_digit_is_no_task_number() {
    assert_eq!(err(&["show", "\u{663}"]), bad_number("\u{663}"));
}

#[test]
fn cli_numbers_a_full_width_digit_is_no_task_number() {
    assert_eq!(err(&["show", "\u{ff13}"]), bad_number("\u{ff13}"));
}

#[test]
fn cli_numbers_a_full_width_digit_after_ascii_digits_is_no_task_number() {
    assert_eq!(err(&["show", "1\u{ff13}"]), bad_number("1\u{ff13}"));
}

#[test]
fn cli_numbers_an_arabic_indic_digit_is_a_bad_limit() {
    assert_eq!(err(&["next", "--limit", "\u{663}"]), bad_limit("\u{663}"));
}

#[test]
fn cli_numbers_a_full_width_digit_is_a_bad_limit() {
    assert_eq!(err(&["next", "--limit=\u{ff13}"]), bad_limit("\u{ff13}"));
}

#[test]
fn cli_text_a_delete_character_is_an_error() {
    assert_eq!(err(&["add", "a\u{7f}b"]), CONTROL);
}

#[test]
fn cli_text_a_next_line_character_is_an_error() {
    assert_eq!(err(&["add", "a\u{85}b"]), CONTROL);
}

#[test]
fn cli_stdin_a_delete_character_is_an_error() {
    assert_eq!(err_piped(&["add", "-"], b"a\x7fb"), CONTROL);
}

#[test]
fn cli_stdin_a_next_line_character_is_an_error() {
    assert_eq!(err_piped(&["add", "-"], "a\u{85}b".as_bytes()), CONTROL);
}

#[test]
fn cli_stdin_a_carriage_return_before_text_is_an_error() {
    assert_eq!(err_piped(&["add", "-"], b"\ra"), CONTROL);
}

// ---- the reason of a failed read, on one line ----

fn reason(text: &'static str) -> Result<Asked, String> {
    let error = match text {
        "a\nb" => || io::Error::other("a\nb"),
        "a\tb" => || io::Error::other("a\tb"),
        "a\rb" => || io::Error::other("a\rb"),
        "a\u{1b}b" => || io::Error::other("a\u{1b}b"),
        "a\0b" => || io::Error::other("a\0b"),
        "a\u{7f}b" => || io::Error::other("a\u{7f}b"),
        _ => || io::Error::other("a\x5cb"),
    };
    fails(b"", error)
}

fn unreadable(shown: &str) -> Result<Asked, String> {
    Err(format!("standard input could not be read: {shown}"))
}

#[test]
fn cli_stdin_a_line_break_in_the_reason_prints_as_backslash_n() {
    assert_eq!(reason("a\nb"), unreadable("a\x5cnb"));
}

#[test]
fn cli_stdin_a_tab_in_the_reason_prints_as_backslash_t() {
    assert_eq!(reason("a\tb"), unreadable("a\x5ctb"));
}

#[test]
fn cli_stdin_a_carriage_return_in_the_reason_prints_as_backslash_r() {
    assert_eq!(reason("a\rb"), unreadable("a\x5crb"));
}

#[test]
fn cli_stdin_an_escape_in_the_reason_prints_as_its_code() {
    assert_eq!(reason("a\u{1b}b"), unreadable("a\x5cu{1b}b"));
}

#[test]
fn cli_stdin_a_null_in_the_reason_prints_with_no_zeros_in_front() {
    assert_eq!(reason("a\0b"), unreadable("a\x5cu{0}b"));
}

#[test]
fn cli_stdin_a_delete_in_the_reason_prints_in_lower_case_hexadecimal() {
    assert_eq!(reason("a\u{7f}b"), unreadable("a\x5cu{7f}b"));
}

#[test]
fn cli_stdin_a_backslash_in_the_reason_prints_as_itself() {
    assert_eq!(reason("a\x5cb"), unreadable("a\x5cb"));
}
