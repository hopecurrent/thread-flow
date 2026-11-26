// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the app recorded, kept as a regression fixture. A view it drew, from
//! its dumps: `cargo xtask keep-dump [--name N] DUMP FIXTURE`. A tape of the
//! core's edge: `cargo xtask keep-tape [--name N] TAPE FIXTURE`, into
//! `crates/program/tests/tapes/FIXTURE/`, which the program's tests replay.
//! For a dump: DUMP is a dump's number in
//! the instance's data folder, or the path of its `.view.json`; FIXTURE names
//! the file under the screens' `test/views/kept/`. The screens' tests then
//! draw it and keep its HTML, so the fault it shows stays a test.

use crate::live::data_folder;
use crate::run::{self, Failed};
use std::path::{Path, PathBuf};

/// The usage of `cargo xtask keep-dump`.
pub const USAGE: &str = "usage: cargo xtask keep-dump [--name N] [--plan] DUMP FIXTURE";

/// The usage of `cargo xtask keep-tape`.
pub const TAPE_USAGE: &str = "usage: cargo xtask keep-tape [--name N] [--plan] TAPE FIXTURE";

/// Where kept tapes go, from the repo's root.
pub const KEPT_TAPES: &str = "crates/program/tests/tapes";

/// Where kept views go, from the repo's root.
pub const KEPT: &str = "app/screens/test/views/kept";

/// What `cargo xtask keep-dump` was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The instance whose data folder holds a dump given by number.
    pub name: String,
    /// The dump: a number, or a path.
    pub dump: String,
    /// The fixture's name.
    pub fixture: String,
    /// Whether to print what it would do and do nothing.
    pub plan: bool,
}

/// Reads the arguments after `keep-dump`.
pub fn parse(args: &[String]) -> Result<Asked, Failed> {
    let refuse = |why: &str| Failed::new(format!("xtask keep-dump: {why}\n{USAGE}"), 2);
    let mut name = String::from("live");
    let mut plan = false;
    let mut words = Vec::new();
    let mut rest = args.iter();
    while let Some(word) = rest.next() {
        match word.as_str() {
            "--name" => {
                name = rest
                    .next()
                    .cloned()
                    .ok_or_else(|| refuse("--name needs a value"))?
            }
            "--plan" => plan = true,
            other if other.starts_with("--") => {
                return Err(refuse(&format!("no option '{other}'")));
            }
            other => words.push(other.to_owned()),
        }
    }
    let [dump, fixture] = <[String; 2]>::try_from(words)
        .map_err(|_| refuse("it takes a dump and a fixture's name"))?;
    let fits = !fixture.is_empty()
        && fixture
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if !fits {
        return Err(refuse(
            "a fixture's name is lowercase letters, digits and dashes",
        ));
    }
    Ok(Asked {
        name,
        dump,
        fixture,
        plan,
    })
}

/// The `.view.json` a dump names: by number in `home`'s data folder for the
/// instance, or as a path.
#[must_use]
pub fn view_file(asked: &Asked, home: &Path) -> PathBuf {
    match asked.dump.parse::<u64>() {
        Ok(number) => data_folder(home, &asked.name)
            .join("dumps")
            .join(format!("{number:06}.view.json")),
        Err(_) => PathBuf::from(&asked.dump),
    }
}

/// Runs `cargo xtask keep-dump`: copies the view, formats it, and runs the
/// screens' rendered tests, which keep its HTML.
pub fn keep(args: &[String]) -> Result<(), Failed> {
    let asked = parse(args)?;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| Failed::new("xtask keep-dump: HOME is not set", 2))?;
    let from = view_file(&asked, &home);
    let to = format!("{KEPT}/{}.json", asked.fixture);
    println!("== keep {} as {to}", from.display());
    if asked.plan {
        return Ok(());
    }
    std::env::set_current_dir(crate::live::root())
        .map_err(|err| Failed::new(format!("xtask keep-dump: the repo: {err}"), 1))?;
    std::fs::copy(&from, &to)
        .map_err(|err| Failed::new(format!("xtask keep-dump: {}: {err}", from.display()), 1))?;
    // `npm exec` runs in this folder, the repo's root.
    run::run(&[
        "npm", "--prefix", "app", "exec", "--", "prettier", "--write", &to,
    ])?;
    run::run(&[
        "npm",
        "--prefix",
        "app",
        "test",
        "-w",
        "screens",
        "--",
        "test/rendered.test.ts",
    ])?;
    println!(
        "== kept: review {to} and its HTML under app/screens/test/rendered/kept/, then commit"
    );
    Ok(())
}

/// The folder a tape names: by number in `home`'s data folder for the
/// instance, or as a path.
#[must_use]
pub fn tape_folder(asked: &Asked, home: &Path) -> PathBuf {
    match asked.dump.parse::<u64>() {
        Ok(number) => data_folder(home, &asked.name)
            .join("tapes")
            .join(format!("{number:06}")),
        Err(_) => PathBuf::from(&asked.dump),
    }
}

/// Runs `cargo xtask keep-tape`: copies the tape and the store it started
/// from, and runs the program's tests of the kept tapes.
pub fn keep_tape(args: &[String]) -> Result<(), Failed> {
    let asked = parse(args).map_err(|failed| {
        Failed::new(
            failed
                .message
                .replace(USAGE, TAPE_USAGE)
                .replace("keep-dump", "keep-tape"),
            failed.code,
        )
    })?;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| Failed::new("xtask keep-tape: HOME is not set", 2))?;
    let from = tape_folder(&asked, &home);
    let to = format!("{KEPT_TAPES}/{}", asked.fixture);
    println!("== keep {} as {to}", from.display());
    if asked.plan {
        return Ok(());
    }
    std::env::set_current_dir(crate::live::root())
        .map_err(|err| Failed::new(format!("xtask keep-tape: the repo: {err}"), 1))?;
    std::fs::create_dir_all(&to)
        .map_err(|err| Failed::new(format!("xtask keep-tape: {to}: {err}"), 1))?;
    for file in ["tape.jsonl", "start.sqlite"] {
        let source = from.join(file);
        if file == "start.sqlite" && !source.exists() {
            continue;
        }
        std::fs::copy(&source, format!("{to}/{file}")).map_err(|err| {
            Failed::new(format!("xtask keep-tape: {}: {err}", source.display()), 1)
        })?;
    }
    // rstest finds the tapes when the test compiles.
    let test = "crates/program/tests/tapes.rs";
    std::fs::File::options()
        .append(true)
        .open(test)
        .and_then(|file| file.set_modified(std::time::SystemTime::now()))
        .map_err(|err| Failed::new(format!("xtask keep-tape: {test}: {err}"), 1))?;
    run::run(&[
        "cargo",
        "test",
        "-p",
        "thread-flow-program",
        "--test",
        "tapes",
    ])?;
    println!("== kept: commit {to}");
    Ok(())
}
