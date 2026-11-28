// SPDX-License-Identifier: LicenseRef-Proprietary
//! Reading one command line of thread-flow's command-line program: steps 1
//! to 7 of `CLI-order` (`specs/02-command-line-program.md`, sections 2.2 and
//! 2.3). This file opens no store and reads no environment: `src/main.rs`
//! hands in the arguments, the two variables, and standard input.
//!
//! # Words
//!
//! - The **value options** are `--store`, `--as`, `--doer`, `--when`, and
//!   `--limit`. Each takes a value: the rest of the same argument after the
//!   first `=`, as in `--doer=haiku`, or else the whole next argument,
//!   whatever that argument looks like, `--` and `--help` included.
//! - The **flags** are `--help`, `-h`, `--version`, and `-V`. A flag takes no
//!   value, so `--help=x` is an option the program does not know.
//! - The **end mark** is the first argument `--` that is not an option's
//!   value. Every argument after it is an operand.
//! - An **option argument** is an argument before the end mark that starts
//!   with `-`, is not `-` alone, and is not an option's value. Its **name**
//!   is the argument up to its first `=`, or the whole argument without one.
//! - An **operand** is every other argument except the end mark and the
//!   options' values. The **subcommand** is the first operand.
//! - To **quote** an argument is to print it as Rust's `{:?}` prints a
//!   `str`: in double quotes, with `\"`, `\\`, `\n`, and `\t` inside.
//!
//! # The steps, in order; the first that holds decides
//!
//! **Step 1, help.** Walk the arguments from the left. A value option with
//! no `=` takes the next argument as its value; an option of any other name
//! takes none. When an option argument is exactly `--help` or `-h`, or when
//! the subcommand is exactly `help`, the answer is [`Asked::Help`], whatever
//! else the command line holds. An argument that is not UTF-8 is never an
//! option here, and is never `help`.
//!
//! **Step 2, version.** With the same walk, when an option argument is
//! exactly `--version` or `-V`, the answer is [`Asked::Version`].
//!
//! **Step 3, the options.** Walk the arguments from the left, and stop with
//! an error at the first of these, the leftmost:
//!
//! - An argument that is not UTF-8, in any place, after the end mark too:
//!   `an argument is not UTF-8`.
//! - An option argument whose name is not a value option's, with the whole
//!   argument quoted: `"--jsn" is not an option; the options are --store,
//!   --as, --doer, --when, --limit, --help and --version; put -- before a
//!   text that starts with a dash`.
//! - A value option whose name came earlier: `--doer is given twice`.
//! - A value option with no `=` as the last argument:
//!   `--doer needs a value: --doer WHO`. The forms are `--store PATH`,
//!   `--as WHO`, `--doer WHO`, `--when WHEN`, and `--limit N`. When one
//!   argument is both given twice and without a value, given twice wins.
//!
//! **Step 4, the subcommand.** With no operand:
//! `no subcommand given; run thread-flow --help`. With a subcommand that is
//! none of the thirteen, quoted: `"promse" is not a subcommand; the
//! subcommands are add, link, promise, decline, release, withdraw, accept,
//! reject, counter, done, show, next and help`.
//!
//! **Step 5, the subcommand's own arguments.** Walk the arguments from the
//! left once more, and stop with an error at the first of these:
//!
//! - `--doer` with a subcommand other than `add` and `next`:
//!   `--doer goes with add and next, not with promise`. `--when` with one
//!   other than `add`: `--when goes with add, not with next`. `--limit` with
//!   one other than `next`: `--limit goes with next, not with add`.
//! - A bad value of `--when`, quoted:
//!   `--when takes check, larger-task or person, not "soon"`.
//! - A bad value of `--limit`, quoted:
//!   `--limit takes a number from 1 to 1000, not "0"`. A good value is
//!   digits only, zeros in front allowed, from 1 to 1000.
//! - A bad value of `--doer`, quoted:
//!   `--doer takes person or a name with no white space, not ""`. A good
//!   value is `person`, or a name of 1 to 100 bytes that holds no white
//!   space ([`char::is_whitespace`]) and no control character
//!   ([`char::is_control`]).
//! - An operand after the last one the subcommand takes, quoted: `"the" is
//!   one operand too many for add; put a text of two or more words in
//!   quotes`. Every subcommand has the same wording with its own name, as
//!   in `"4" is one operand too many for promise; put a text of two or more
//!   words in quotes`. Such an operand is not checked further, so one that
//!   is also a bad number is one operand too many.
//! - An operand that is a bad task number, quoted. Not digits only, or
//!   empty: `"two" is not a task number; a task number is digits only, such
//!   as 3`. Digits that do not fit a `u64`:
//!   `"99999999999999999999" is over the largest task number`. Zeros in
//!   front are allowed. Here and in `--limit`, a digit is one of the ten
//!   ASCII digits, `0` to `9`, and no other character.
//! - An operand that is a bad text, by the first of three checks. Empty:
//!   `the text is empty`. Over 1,000 bytes:
//!   `the text is 1204 bytes, and the largest is 1000`. Holding a control
//!   character ([`char::is_control`], so U+007F too) other than a line
//!   break (`\n`) or a tab:
//!   `the text holds a control character`. A text of white space alone is
//!   good. The operand `-` in a text's place is no text: step 7 reads the
//!   text from standard input.
//! - A bad kind of link, quoted:
//!   `the kind of link is part-of or waits-on, not "blocks"`.
//!
//! After the last argument, a missing operand is the error, and the message
//! names the first one missing:
//!
//! | the subcommand | the operands | missing the first | the second | the third |
//! |---|---|---|---|---|
//! | `add` | `WHAT` | `add needs a text: add WHAT` | | |
//! | `link` | `N KIND M` | `link needs a task number: link N part-of M` | `link needs a kind of link: link N part-of M` | `link needs a second task number: link N part-of M` |
//! | `promise`, `decline`, `release`, `withdraw`, `accept`, `reject`, `show` | `N` | `promise needs a task number: promise N`, with the subcommand's own name twice | | |
//! | `counter` | `N WHAT` | `counter needs a task number: counter N WHAT` | `counter needs a text: counter N WHAT` | |
//! | `done` | `N RESULT` | `done needs a task number: done N RESULT` | `done needs a result: done N RESULT` | |
//! | `next` | none | | | |
//!
//! **Step 6, the store and the caller.** The store's path is the value of
//! `--store` when that is not empty, or else the store variable when that is
//! not empty; with neither:
//! `no store given; give --store PATH or set THREAD_FLOW_STORE`. The caller
//! is found the same way from `--as` and the caller variable; with neither:
//! `no caller given; give --as WHO or set THREAD_FLOW_AS`. The caller's name
//! follows the rule of `--doer`'s value; a bad one, quoted, whichever of the
//! two it came from:
//! `--as takes person or a name with no white space, not "my character"`.
//!
//! **Step 7, standard input.** Only when a text's operand was `-`, read
//! standard input to its end. A read that fails:
//! `standard input could not be read: REASON`, where REASON is the error as
//! its `Display` prints it, with a line break in it printed as `\n`, a
//! tab as `\t`, a carriage return as `\r`, and every other control
//! character ([`char::is_control`]) as `\u{1b}`, with its own code
//! between the braces in hexadecimal, in lower case and with no zeros in
//! front. A backslash in REASON prints as itself. Bytes that are not UTF-8:
//! `standard input is not UTF-8`. Then turn each carriage return followed by
//! a line break into one line break, drop one line break at the end when
//! there is one, and hold the text to step 5's three checks, with the same
//! messages. In every other case standard input is never read.

use std::ffi::OsString;
use std::io::Read;

use thread_flow_domain::commitment::{BadWhat, Move, Party, Terms, WHAT_MAX_BYTES, What};
use thread_flow_domain::entry::{Change, Writer};
use thread_flow_domain::graph::{Edge, TaskId};
use thread_flow_domain::task::{Doer, DoneWhen};

/// The value options, each with the word its missing value is named by.
const VALUE_OPTIONS: [(&str, &str); 5] = [
    ("--store", "PATH"),
    ("--as", "WHO"),
    ("--doer", "WHO"),
    ("--when", "WHEN"),
    ("--limit", "N"),
];

/// The subcommands, in the order the error lists them.
const SUBCOMMANDS: [&str; 14] = [
    "add", "link", "promise", "decline", "release", "withdraw", "accept", "reject", "counter",
    "done", "show", "next", "usage", "help",
];

/// The error for no subcommand.
const NO_SUBCOMMAND: &str = "no subcommand given; run thread-flow-cli --help";

/// The error for an argument that is not UTF-8.
const NOT_UTF8: &str = "an argument is not UTF-8";

/// The error for no store.
const NO_STORE: &str = "no store given; give --store PATH or set THREAD_FLOW_STORE";

/// The error for no caller.
const NO_CALLER: &str = "no caller given; give --as WHO or set THREAD_FLOW_AS";

/// The error for a text with a control character.
const CONTROL: &str = "the text holds a control character";

/// The end of the error for an unknown option.
const OPTION_TAIL: &str = " is not an option; the options are --store, --as, --doer, --when, --limit, --help and --version; put -- before a text that starts with a dash";

/// The end of the error for an unknown subcommand.
const SUBCOMMAND_TAIL: &str = " is not a subcommand; the subcommands are add, link, promise, decline, release, withdraw, accept, reject, counter, done, show, next, usage and help";

/// One argument, sorted by its role: a value option takes the argument after it.
#[derive(Clone, Copy)]
enum Piece<'a> {
    /// An argument that is not UTF-8 and is no value.
    Bad,
    /// The end mark.
    End,
    /// An operand, or any argument after the end mark.
    Operand(&'a str),
    /// An option that takes no value, known or not: the whole argument.
    Flag(&'a str),
    /// A value option: its name, the word its value is named by, and its value.
    Value {
        name: &'static str,
        word: &'static str,
        value: Val<'a>,
    },
}

/// The value of a value option.
#[derive(Clone, Copy)]
enum Val<'a> {
    /// No argument follows the option.
    Missing,
    /// The value is not UTF-8.
    Bad,
    /// The value.
    Text(&'a str),
}

/// The options that step 5 reads, each at most once.
#[derive(Default)]
struct Opts<'a> {
    /// The value of `--store`.
    store: Option<&'a str>,
    /// The value of `--as`.
    caller: Option<&'a str>,
    /// The doer of `--doer`.
    doer: Option<Doer>,
    /// The mark of `--when`.
    when: Option<DoneWhen>,
    /// The number of `--limit`.
    limit: Option<usize>,
}

/// The kind of one operand slot of a subcommand.
#[derive(Clone, Copy)]
enum Slot {
    /// A task number.
    Number,
    /// A kind of link.
    Kind,
    /// A text, which may be `-`.
    Words,
}

/// One operand, checked in its order. `Words(None)` is a `-`, read later.
enum Got {
    /// A task number.
    Number(TaskId),
    /// A kind of link.
    Kind(Edge),
    /// A text, or none when it is `-`.
    Words(Option<What>),
}

/// A command whose text is still to come from standard input when it is `None`.
enum Ask {
    /// `add`.
    Add {
        text: Option<What>,
        done_when: DoneWhen,
        doer: Doer,
    },
    /// `link`.
    Link {
        from: TaskId,
        kind: Edge,
        to: TaskId,
    },
    /// A move by one party: `promise`, `decline`, `release`, `withdraw`, `accept` or `reject`.
    Make { task: TaskId, by: Party, mv: Move },
    /// `counter`.
    Counter { task: TaskId, offer: Option<What> },
    /// `done`.
    Done { task: TaskId, result: Option<What> },
    /// `show`.
    Show(TaskId),
    /// `next`.
    Next { doer: Option<Doer>, limit: usize },
    /// `usage`.
    Usage,
}

/// The help, as `CLI-help` gives it: its lines joined by `\n`, with no line
/// break after the last.
pub const HELP: &str = "\
thread-flow-cli records tasks and the promises made about them.

usage: thread-flow-cli [--store PATH] [--as WHO] SUBCOMMAND [OPERANDS]

A task is work that a requester asks for and a doer does. Its state moves:
requested, promised, reported-done, accepted. A task can also be
countered, declined, withdrawn, released or lapsed.

read:
  next [--doer WHO] [--limit N]   the tasks that can be worked on, first one first
  show N                          one task, what it is part of, and what it waits on
  usage                           what the models cost, by key, character, and card

ask for work:
  add WHAT [--doer WHO] [--when check|larger-task|person]
  link N part-of M                task N is a part of task M
  link N waits-on M               task N cannot start until task M is accepted

the doer's moves:
  promise N         take the task on
  decline N         say no to it
  counter N WHAT    offer other terms
  done N RESULT     report it done, with a short result
  release N         give up a promise

the requester's moves:
  accept N          accept a result, or a counter
  reject N          send a result back; the task is promised again
  withdraw N        take the request back

N and M are task numbers. WHAT and RESULT are one text of 1 to 1000 bytes:
quote it, or give - to read it from standard input. An option may appear
anywhere, and -- ends the options.

  --store PATH   the store, a file; or set THREAD_FLOW_STORE
  --as WHO       the caller: person, or a character's name; or set THREAD_FLOW_AS
  --help         this help
  --version      the program's version

example, with both variables set:
  thread-flow-cli next --doer haiku
  thread-flow-cli promise 3
  thread-flow-cli done 3 \"the list draws, and cargo test passes\"

exit status: 0 done. 1 the tasks' rules refused the change; change the command.
2 the command line could not be read; see this help. 3 the store failed; tell
the person.";

/// What `--version` prints: the program's name, a space, and the package's
/// version, as in `thread-flow 0.1.0`.
pub const VERSION: &str = concat!("thread-flow-cli ", env!("CARGO_PKG_VERSION"));

/// How many lines `next` prints when no `--limit` says.
pub const DEFAULT_LIMIT: usize = 20;

/// What one command line asks for.
// A run holds one command at a time, and the variant's size costs nothing
// here; boxing the command would add an allocation to every run.
#[allow(
    clippy::large_enum_variant,
    reason = "one command a run; boxing it would add an allocation for nothing"
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Print the help (step 1).
    Help,
    /// Print the version (step 2).
    Version,
    /// Run one command against a store.
    Run {
        /// The store's path (step 6).
        store: String,
        /// The caller (step 6): `person` is [`Writer::Person`], and any
        /// other name is [`Writer::Character`] with that name.
        caller: Writer,
        /// The command.
        command: Command,
    },
}

/// One command, with every text in hand.
///
/// - `add WHAT` is [`Command::Write`] with a [`Change::Add`]: terms that
///   hold the text and no time; the mark of `--when`, and
///   [`thread_flow_domain::task::DoneWhen::Person`] without that option; the doer of
///   `--doer`, and [`Doer::Person`] without that option. A `--doer` of
///   `person` is [`Doer::Person`], and any other name is [`Doer::Character`]
///   with that name as its model.
/// - `link N part-of M` and `link N waits-on M` are a [`Change::Link`] from
///   N to M.
/// - `promise N`, `decline N`, and `release N` are a [`Change::Make`] by
///   [`thread_flow_domain::commitment::Party::Performer`]; `withdraw N`, `accept N`, and
///   `reject N` are one by [`thread_flow_domain::commitment::Party::Requester`].
/// - `counter N WHAT` is a [`Change::Counter`] whose offer holds the text
///   and no time.
/// - `done N RESULT` is a [`Change::ReportDone`].
/// - `show N` is [`Command::Show`].
/// - `next` is [`Command::Next`], with the doer of `--doer` or none, and the
///   limit of `--limit` or [`DEFAULT_LIMIT`].
/// - `usage` is [`Command::Usage`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Add one entry that holds this change.
    Write(Change),
    /// Print one task.
    Show(TaskId),
    /// Print the ready tasks.
    Next {
        /// Only this doer's tasks, or every doer's.
        doer: Option<Doer>,
        /// The most lines to print, from 1 to 1000.
        limit: usize,
    },
    /// Print what the models cost.
    Usage,
}

/// Reads one command line, by the steps of this file's head.
///
/// `args` are the arguments after the program's name. `store_var` and
/// `as_var` are the values of `THREAD_FLOW_STORE` and `THREAD_FLOW_AS`, or
/// none for a variable that is not set. `stdin` is standard input; step 7
/// alone reads it.
///
/// The error is the error message without `thread-flow: ` in front. Every
/// error here ends a run with exit status 2.
pub fn read(
    args: &[OsString],
    store_var: Option<&str>,
    as_var: Option<&str>,
    stdin: &mut dyn Read,
) -> Result<Asked, String> {
    let pieces = sort_args(args);
    if asks_help(&pieces) {
        return Ok(Asked::Help);
    }
    if asks_version(&pieces) {
        return Ok(Asked::Version);
    }
    check_options(&pieces)?;
    let sub = subcommand(&pieces)?;
    let (opts, ops) = walk_operands(sub, &pieces)?;
    let (store_opt, caller_opt) = (opts.store, opts.caller);
    let ask = ask_of(sub, ops, opts)?;
    let store = given(store_opt, store_var).ok_or_else(|| NO_STORE.to_owned())?;
    let caller = caller_of(given(caller_opt, as_var).ok_or_else(|| NO_CALLER.to_owned())?)?;
    let command = finish(ask, stdin)?;
    Ok(Asked::Run {
        store: store.to_owned(),
        caller,
        command,
    })
}

/// Sorts each argument by its role, where a value option takes the argument after it.
fn sort_args(args: &[OsString]) -> Vec<Piece<'_>> {
    let mut out = Vec::with_capacity(args.len());
    let mut ended = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let piece = match arg.to_str() {
            None => Piece::Bad,
            Some(text) if ended => Piece::Operand(text),
            Some("--") => {
                ended = true;
                Piece::End
            }
            Some(text) if text.starts_with('-') && text != "-" => option_piece(text, &mut rest),
            Some(text) => Piece::Operand(text),
        };
        out.push(piece);
    }
    out
}

/// Sorts an option argument, taking the argument after a value option that has no `=`.
fn option_piece<'a>(text: &'a str, rest: &mut std::slice::Iter<'a, OsString>) -> Piece<'a> {
    let (name, inline) = match text.split_once('=') {
        Some((name, value)) => (name, Some(value)),
        None => (text, None),
    };
    let Some(&(known, word)) = VALUE_OPTIONS.iter().find(|(known, _)| *known == name) else {
        return Piece::Flag(text);
    };
    let value = match inline {
        Some(value) => Val::Text(value),
        None => match rest.next() {
            None => Val::Missing,
            Some(next) => next.to_str().map_or(Val::Bad, Val::Text),
        },
    };
    Piece::Value {
        name: known,
        word,
        value,
    }
}

/// Step 1: whether `--help` or `-h` is given, or the subcommand is `help`.
fn asks_help(pieces: &[Piece]) -> bool {
    let first = pieces
        .iter()
        .find(|piece| matches!(piece, Piece::Operand(_) | Piece::Bad));
    pieces
        .iter()
        .any(|piece| matches!(piece, Piece::Flag("--help" | "-h")))
        || matches!(first, Some(Piece::Operand("help")))
}

/// Step 2: whether `--version` or `-V` is given.
fn asks_version(pieces: &[Piece]) -> bool {
    pieces
        .iter()
        .any(|piece| matches!(piece, Piece::Flag("--version" | "-V")))
}

/// Step 3: the first argument that is not UTF-8, unknown option, repeated value option, or value option with no value.
fn check_options(pieces: &[Piece]) -> Result<(), String> {
    let mut seen: Vec<&str> = Vec::new();
    for piece in pieces {
        match *piece {
            Piece::Bad => return Err(NOT_UTF8.to_owned()),
            Piece::Flag(arg) => return Err(unknown_option(arg)),
            Piece::Value { name, word, value } => {
                if seen.contains(&name) {
                    return Err(format!("{name} is given twice"));
                }
                seen.push(name);
                match value {
                    Val::Missing => return Err(format!("{name} needs a value: {name} {word}")),
                    Val::Bad => return Err(NOT_UTF8.to_owned()),
                    Val::Text(_) => {}
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The message for an unknown option, with the whole argument quoted.
fn unknown_option(arg: &str) -> String {
    format!("{arg:?}{OPTION_TAIL}")
}

/// Step 4: the first operand, which must be one of the subcommands.
fn subcommand<'a>(pieces: &[Piece<'a>]) -> Result<&'a str, String> {
    let first = pieces.iter().find_map(|piece| match *piece {
        Piece::Operand(text) => Some(text),
        _ => None,
    });
    let Some(sub) = first else {
        return Err(NO_SUBCOMMAND.to_owned());
    };
    if SUBCOMMANDS.contains(&sub) {
        Ok(sub)
    } else {
        Err(format!("{sub:?}{SUBCOMMAND_TAIL}"))
    }
}

/// Step 5's walk: the options the subcommand uses, and its operands, each checked as it stands.
fn walk_operands<'a>(sub: &str, pieces: &[Piece<'a>]) -> Result<(Opts<'a>, Vec<Got>), String> {
    let slots = slots_of(sub);
    let mut opts = Opts::default();
    let mut ops = Vec::new();
    let mut named = false;
    for piece in pieces {
        match *piece {
            Piece::Operand(_) if !named => named = true,
            Piece::Operand(text) => {
                let have = ops.len();
                ops.push(operand(sub, text, slots, have)?);
            }
            Piece::Value {
                name,
                value: Val::Text(text),
                ..
            } => set_option(sub, name, text, &mut opts)?,
            _ => {}
        }
    }
    Ok((opts, ops))
}

/// The operand slots of a subcommand, in order.
fn slots_of(sub: &str) -> &'static [Slot] {
    match sub {
        "add" => &[Slot::Words],
        "link" => &[Slot::Number, Slot::Kind, Slot::Number],
        "counter" | "done" => &[Slot::Number, Slot::Words],
        "next" => &[],
        _ => &[Slot::Number],
    }
}

/// One option of step 5: whether the subcommand takes it, and its value checked.
fn set_option<'a>(sub: &str, name: &str, text: &'a str, opts: &mut Opts<'a>) -> Result<(), String> {
    match name {
        "--store" => opts.store = Some(text),
        "--as" => opts.caller = Some(text),
        "--doer" => {
            check_goes(sub, name, "add and next", matches!(sub, "add" | "next"))?;
            opts.doer = Some(doer_named(text).ok_or_else(|| bad_name(name, text))?);
        }
        "--when" => {
            check_goes(sub, name, "add", sub == "add")?;
            opts.when = Some(mark_of(text)?);
        }
        _ => {
            check_goes(sub, name, "next", sub == "next")?;
            opts.limit = Some(limit_of(text)?);
        }
    }
    Ok(())
}

/// The error when an option does not go with the subcommand.
fn check_goes(sub: &str, name: &str, phrase: &str, goes: bool) -> Result<(), String> {
    if goes {
        Ok(())
    } else {
        Err(format!("{name} goes with {phrase}, not with {sub}"))
    }
}

/// The error for a bad name of a doer or caller.
fn bad_name(option: &str, name: &str) -> String {
    format!("{option} takes person or a name with no white space, not {name:?}")
}

/// `--when`'s value as a mark.
fn mark_of(text: &str) -> Result<DoneWhen, String> {
    match text {
        "check" => Ok(DoneWhen::Check),
        "larger-task" => Ok(DoneWhen::LargerTask),
        "person" => Ok(DoneWhen::Person),
        _ => Err(format!(
            "--when takes check, larger-task or person, not {text:?}"
        )),
    }
}

/// `--limit`'s value as a number from 1 to 1000, zeros in front allowed.
fn limit_of(text: &str) -> Result<usize, String> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    match text.parse::<usize>() {
        Ok(n) if digits && (1..=1000).contains(&n) => Ok(n),
        _ => Err(format!(
            "--limit takes a number from 1 to 1000, not {text:?}"
        )),
    }
}

/// A name of a doer or caller: `person`, or 1 to 100 bytes with no white space or control character.
fn doer_named(name: &str) -> Option<Doer> {
    if name == "person" {
        return Some(Doer::Person);
    }
    let fits = (1..=100).contains(&name.len())
        && !name.chars().any(|c| c.is_whitespace() || c.is_control());
    fits.then(|| Doer::Character {
        model: name.to_owned(),
    })
}

/// A task number: digits only, and no larger than a `u64`.
fn task_number(text: &str) -> Result<TaskId, String> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!(
            "{text:?} is not a task number; a task number is digits only, such as 3"
        ));
    }
    match text.parse::<u64>() {
        Ok(number) => Ok(TaskId::numbered(number)),
        Err(_) => Err(format!("{text:?} is over the largest task number")),
    }
}

/// A kind of link, `part-of` or `waits-on`.
fn edge_named(text: &str) -> Result<Edge, String> {
    match text {
        "part-of" => Ok(Edge::PartOf),
        "waits-on" => Ok(Edge::WaitsOn),
        _ => Err(format!(
            "the kind of link is part-of or waits-on, not {text:?}"
        )),
    }
}

/// A text that is not `-`, checked: not empty, not over the largest size, and no control character but a line break or a tab.
fn what_of(text: &str) -> Result<What, String> {
    let what = What::new(text).map_err(|bad| match bad {
        BadWhat::Empty => "the text is empty".to_owned(),
        BadWhat::TooLong { bytes } => {
            format!("the text is {bytes} bytes, and the largest is {WHAT_MAX_BYTES}")
        }
    })?;
    if text
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(CONTROL.to_owned());
    }
    Ok(what)
}

/// One operand, checked against the slot it fills; past the last slot, it is one too many.
fn operand(sub: &str, text: &str, slots: &[Slot], have: usize) -> Result<Got, String> {
    let Some(slot) = slots.get(have) else {
        return Err(format!(
            "{text:?} is one operand too many for {sub}; put a text of two or more words in quotes"
        ));
    };
    match slot {
        Slot::Number => task_number(text).map(Got::Number),
        Slot::Kind => edge_named(text).map(Got::Kind),
        Slot::Words if text == "-" => Ok(Got::Words(None)),
        Slot::Words => what_of(text).map(|what| Got::Words(Some(what))),
    }
}

/// The command's shape: each operand taken in order, a missing one named, and the options.
fn ask_of(sub: &str, ops: Vec<Got>, opts: Opts<'_>) -> Result<Ask, String> {
    let mut ops = ops.into_iter();
    let ask = match sub {
        "add" => Ask::Add {
            text: take_text(ops.next(), "add needs a text: add WHAT")?,
            done_when: opts.when.unwrap_or(DoneWhen::Person),
            doer: opts.doer.unwrap_or(Doer::Person),
        },
        "link" => {
            let from = take_number(ops.next(), "link needs a task number: link N part-of M")?;
            let kind = take_edge(ops.next(), "link needs a kind of link: link N part-of M")?;
            let to = take_number(
                ops.next(),
                "link needs a second task number: link N part-of M",
            )?;
            Ask::Link { from, kind, to }
        }
        "promise" => Ask::Make {
            task: take_one(&mut ops, sub)?,
            by: Party::Performer,
            mv: Move::Promise,
        },
        "decline" => Ask::Make {
            task: take_one(&mut ops, sub)?,
            by: Party::Performer,
            mv: Move::Decline,
        },
        "release" => Ask::Make {
            task: take_one(&mut ops, sub)?,
            by: Party::Performer,
            mv: Move::Release,
        },
        "withdraw" => Ask::Make {
            task: take_one(&mut ops, sub)?,
            by: Party::Requester,
            mv: Move::Withdraw,
        },
        "accept" => Ask::Make {
            task: take_one(&mut ops, sub)?,
            by: Party::Requester,
            mv: Move::Accept,
        },
        "reject" => Ask::Make {
            task: take_one(&mut ops, sub)?,
            by: Party::Requester,
            mv: Move::Reject,
        },
        "show" => Ask::Show(take_one(&mut ops, sub)?),
        "usage" => Ask::Usage,
        "counter" => {
            let task = take_number(ops.next(), "counter needs a task number: counter N WHAT")?;
            let offer = take_text(ops.next(), "counter needs a text: counter N WHAT")?;
            Ask::Counter { task, offer }
        }
        "done" => {
            let task = take_number(ops.next(), "done needs a task number: done N RESULT")?;
            let result = take_text(ops.next(), "done needs a result: done N RESULT")?;
            Ask::Done { task, result }
        }
        _ => Ask::Next {
            doer: opts.doer,
            limit: opts.limit.unwrap_or(DEFAULT_LIMIT),
        },
    };
    Ok(ask)
}

/// The next operand as a task number, or the missing message.
fn take_number(got: Option<Got>, missing: &str) -> Result<TaskId, String> {
    match got {
        Some(Got::Number(task)) => Ok(task),
        _ => Err(missing.to_owned()),
    }
}

/// The next operand as a kind of link, or the missing message.
fn take_edge(got: Option<Got>, missing: &str) -> Result<Edge, String> {
    match got {
        Some(Got::Kind(edge)) => Ok(edge),
        _ => Err(missing.to_owned()),
    }
}

/// The next operand as a text (`None` for `-`), or the missing message.
fn take_text(got: Option<Got>, missing: &str) -> Result<Option<What>, String> {
    match got {
        Some(Got::Words(text)) => Ok(text),
        _ => Err(missing.to_owned()),
    }
}

/// The only task number of a subcommand, or its missing message.
fn take_one(ops: &mut std::vec::IntoIter<Got>, sub: &str) -> Result<TaskId, String> {
    take_number(ops.next(), &format!("{sub} needs a task number: {sub} N"))
}

/// Step 6's caller: `person`, or else a name of a character.
fn caller_of(name: &str) -> Result<Writer, String> {
    match doer_named(name) {
        Some(Doer::Person) => Ok(Writer::Person),
        Some(Doer::Character { model }) => Ok(Writer::Character(model)),
        Some(Doer::Nobody) | None => Err(bad_name("--as", name)),
    }
}

/// The option's value, or else the variable's, when the one is not empty.
fn given<'a>(option: Option<&'a str>, var: Option<&'a str>) -> Option<&'a str> {
    option
        .filter(|value| !value.is_empty())
        .or(var.filter(|value| !value.is_empty()))
}

/// Step 7: the command, with a `-` text read from standard input.
fn finish(ask: Ask, stdin: &mut dyn Read) -> Result<Command, String> {
    let command = match ask {
        Ask::Add {
            text,
            done_when,
            doer,
        } => Command::Write(Change::Add {
            terms: terms_of(or_stdin(text, stdin)?),
            done_when,
            doer,
        }),
        Ask::Link { from, kind, to } => Command::Write(Change::Link { from, kind, to }),
        Ask::Make { task, by, mv } => Command::Write(Change::Make { task, by, mv }),
        Ask::Counter { task, offer } => Command::Write(Change::Counter {
            task,
            offer: terms_of(or_stdin(offer, stdin)?),
        }),
        Ask::Done { task, result } => Command::Write(Change::ReportDone {
            task,
            result: or_stdin(result, stdin)?,
        }),
        Ask::Show(task) => Command::Show(task),
        Ask::Next { doer, limit } => Command::Next { doer, limit },
        Ask::Usage => Command::Usage,
    };
    Ok(command)
}

/// The text, or standard input's text when the operand was `-`.
fn or_stdin(text: Option<What>, stdin: &mut dyn Read) -> Result<What, String> {
    match text {
        Some(what) => Ok(what),
        None => read_text(stdin),
    }
}

/// Text on one line: a line break, tab, or carriage return as its escape, other control characters as `\u{..}`.
fn one_line(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

/// Terms that hold the text and no time.
fn terms_of(what: What) -> Terms {
    Terms { what, by: None }
}

/// Standard input read to its end as a text: each CR LF becomes LF, and one LF at the end is dropped.
fn read_text(stdin: &mut dyn Read) -> Result<What, String> {
    let mut bytes = Vec::new();
    stdin.read_to_end(&mut bytes).map_err(|err| {
        format!(
            "standard input could not be read: {}",
            one_line(&err.to_string())
        )
    })?;
    let text = String::from_utf8(bytes).map_err(|_| "standard input is not UTF-8".to_owned())?;
    let text = text.replace("\r\n", "\n");
    what_of(text.strip_suffix('\n').unwrap_or(text.as_str()))
}
