// SPDX-License-Identifier: LicenseRef-Proprietary
//! The `stol` binary at the pin, made by one command: `cargo xtask stol
//! [--name N] [--data DIR] [--plan]` (`WEAVE-pin`, `specs/11-weaves.md`).
//!
//! The pin is the one commit id in `stol.pin`, read by [`crate::pin`], the
//! module the server reads it with. The command fetches `hopecurrent/stol`
//! with the desk's own `gh`, checks out the pin, builds `stol` there, and
//! keeps the binary in the data folder as `DATA/stol/COMMIT/stol`. A binary
//! already there is left alone and nothing is fetched or built; a new pin is
//! a new path, so it builds anew. The folder it builds in, beside the
//! binary's, goes when the binary is kept. The last line it prints is the
//! binary's path. It names no address and holds no token: `gh` knows both.

use crate::pin::{self, Built};
use crate::run::{self, Failed};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The usage of `cargo xtask stol`.
pub const USAGE: &str = "usage: cargo xtask stol [--name N] [--data DIR] [--plan]";

/// The repository `stol` is fetched from, as GitHub names it.
const REPOSITORY: &str = "hopecurrent/stol";

/// What `cargo xtask stol` was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Options {
    /// The data folder, when one is named.
    data: Option<PathBuf>,
    /// The instance's name, as `cargo xtask live` takes it.
    name: String,
    /// Whether to print the steps and run nothing.
    plan: bool,
}

/// Reads the arguments after `stol`.
fn parse(args: &[String]) -> Result<Options, Failed> {
    let refuse = |why: &str| Failed::new(format!("xtask stol: {why}\n{USAGE}"), 2);
    let mut options = Options {
        data: None,
        name: String::from("live"),
        plan: false,
    };
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--plan" => options.plan = true,
            "--data" => {
                let folder = words
                    .next()
                    .ok_or_else(|| refuse("--data needs a folder"))?;
                options.data = Some(PathBuf::from(folder));
            }
            "--name" => {
                let name = words.next().ok_or_else(|| refuse("--name needs a name"))?;
                if name.is_empty() || name.contains('/') {
                    return Err(refuse(&format!("'{name}' is not a name for a data folder")));
                }
                options.name.clone_from(name);
            }
            other => return Err(refuse(&format!("no option '{other}'"))),
        }
    }
    Ok(options)
}

/// One command of the build, and the folder it runs in when it needs one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    /// The folder the command runs in, or none for this one.
    folder: Option<PathBuf>,
    /// The program and its arguments.
    words: Vec<String>,
}

impl Step {
    /// The step as one line of the plan.
    fn line(&self) -> String {
        let words = self.words.join(" ");
        match &self.folder {
            Some(folder) => format!("(in {}) {words}", folder.display()),
            None => words,
        }
    }
}

/// The folder `stol` is fetched into and built in: beside the folder of the
/// binary, and named for the same commit.
fn workshop(built: &Built) -> PathBuf {
    let folder = built.path.parent().unwrap_or(&built.path);
    folder.with_extension("build")
}

/// The commands that make the binary, in order: none when it is here.
fn steps(built: &Built) -> Vec<Step> {
    if built.here {
        return Vec::new();
    }
    let workshop = workshop(built);
    let at = workshop.display().to_string();
    let words = |words: &[&str]| words.iter().map(|&word| word.to_owned()).collect();
    vec![
        Step {
            folder: None,
            words: words(&[
                "gh",
                "repo",
                "clone",
                REPOSITORY,
                &at,
                "--",
                "--no-checkout",
            ]),
        },
        Step {
            folder: None,
            words: words(&[
                "git",
                "-C",
                &at,
                "-c",
                "advice.detachedHead=false",
                "checkout",
                "--quiet",
                built.pin.id(),
            ]),
        },
        Step {
            folder: Some(workshop),
            words: words(&[
                "cargo",
                "build",
                "--release",
                "--locked",
                "--bin",
                pin::BINARY,
            ]),
        },
    ]
}

/// Runs `cargo xtask stol`.
pub fn stol(args: &[String]) -> Result<(), Failed> {
    let options = parse(args)?;
    let data = match options.data {
        Some(data) => data,
        None => {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or_else(|| Failed::new("xtask stol: HOME is not set", 2))?;
            crate::live::data_folder(&home, &options.name)
        }
    };
    let built =
        pin::built(&data).map_err(|refused| Failed::new(format!("xtask stol: {refused}"), 2))?;
    let steps = steps(&built);
    println!("== stol at {}", built.pin.id());
    if steps.is_empty() {
        println!("   already built");
    } else {
        let workshop = workshop(&built);
        let made = workshop.join("target/release").join(pin::BINARY);
        for step in &steps {
            println!("   {}", step.line());
        }
        println!("   keep {} as {}", made.display(), built.path.display());
        if !options.plan {
            make(&steps, &workshop, &made, &built.path)?;
        }
    }
    println!("{}", built.path.display());
    Ok(())
}

/// Runs the steps in a fresh `workshop`, keeps the binary they made at `kept`
/// with one rename, so a file there is always a whole binary, and removes the
/// workshop.
fn make(steps: &[Step], workshop: &Path, made: &Path, kept: &Path) -> Result<(), Failed> {
    let failed = |path: &Path, err: std::io::Error| {
        Failed::new(format!("xtask stol: {}: {err}", path.display()), 1)
    };
    // A workshop left by a run that stopped half way is not this run's.
    if let Err(err) = fs::remove_dir_all(workshop)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        return Err(failed(workshop, err));
    }
    let folder = kept.parent().unwrap_or(kept);
    fs::create_dir_all(folder).map_err(|err| failed(folder, err))?;
    for step in steps {
        run_step(step)?;
    }
    let part = kept.with_extension("part");
    fs::copy(made, &part).map_err(|err| failed(made, err))?;
    fs::rename(&part, kept).map_err(|err| failed(kept, err))?;
    fs::remove_dir_all(workshop).map_err(|err| failed(workshop, err))
}

/// Runs one step and fails when it does.
fn run_step(step: &Step) -> Result<(), Failed> {
    let words: Vec<&str> = step.words.iter().map(String::as_str).collect();
    let Some(folder) = &step.folder else {
        return run::run(&words);
    };
    let (program, rest) = words
        .split_first()
        .ok_or_else(|| Failed::new("xtask: a command needs a program", 1))?;
    // The toolchain is the one the fetched tree names, not this workspace's,
    // which `cargo xtask` put in the environment.
    let status = Command::new(program)
        .args(rest)
        .current_dir(folder)
        .env_remove("RUSTUP_TOOLCHAIN")
        .status()
        .map_err(|err| Failed::new(format!("xtask stol: {program}: {err}"), 1))?;
    if status.success() {
        Ok(())
    } else {
        Err(Failed::new(
            format!("xtask stol: {program} failed in {}", folder.display()),
            1,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pin::Pin;

    /// A binary for a pin of forty `a`s under `/d`, here or not.
    fn built(here: bool) -> Result<Built, pin::NotAPin> {
        Pin::read(&"a".repeat(40)).map(|pin| Built {
            path: pin::binary(Path::new("/d"), &pin),
            pin,
            here,
        })
    }

    /// `WEAVE-pin`: a second run with the same pin builds nothing.
    #[test]
    fn a_binary_already_here_needs_no_step() {
        assert_eq!(built(true).map(|built| steps(&built)), Ok(Vec::new()));
    }

    /// `WEAVE-pin`: the build is of the pinned commit, by its full id.
    #[test]
    fn a_missing_binary_is_cloned_checked_out_at_the_pin_and_built() {
        let (id, shop) = ("a".repeat(40), format!("/d/stol/{}.build", "a".repeat(40)));
        let lines = built(false).map(|built| steps(&built).iter().map(Step::line).collect());
        assert_eq!(
            lines,
            Ok(vec![
                format!("gh repo clone hopecurrent/stol {shop} -- --no-checkout"),
                format!("git -C {shop} -c advice.detachedHead=false checkout --quiet {id}"),
                format!("(in {shop}) cargo build --release --locked --bin stol"),
            ])
        );
    }

    /// `WEAVE-pin`: the folder it builds in is outside the tree, beside the
    /// binary's folder, and named for the commit.
    #[test]
    fn the_workshop_is_beside_the_binarys_folder_and_named_for_the_commit() {
        assert_eq!(
            built(false).map(|built| workshop(&built)),
            Ok(Path::new("/d/stol").join(format!("{}.build", "a".repeat(40))))
        );
    }

    /// What `parse` makes of `args`.
    fn read(args: &[&str]) -> Result<Options, String> {
        let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        parse(&args).map_err(|failed| failed.message)
    }

    /// `WEAVE-pin`: the command names a data folder by name or by path.
    #[test]
    fn the_options_name_the_data_folder_and_the_plan() {
        assert_eq!(
            read(&["--plan", "--name", "demo", "--data", "/d"]),
            Ok(Options {
                data: Some(PathBuf::from("/d")),
                name: String::from("demo"),
                plan: true,
            })
        );
    }

    /// `WEAVE-pin`: a word the command does not know is refused with the usage.
    #[test]
    fn an_unknown_word_or_a_missing_value_is_refused_with_the_usage() {
        assert_eq!(
            read(&["main"]),
            Err(format!("xtask stol: no option 'main'\n{USAGE}"))
        );
        assert_eq!(
            read(&["--data"]),
            Err(format!("xtask stol: --data needs a folder\n{USAGE}"))
        );
        assert_eq!(
            read(&["--name"]),
            Err(format!("xtask stol: --name needs a name\n{USAGE}"))
        );
        assert_eq!(
            read(&["--name", "a/b"]),
            Err(format!(
                "xtask stol: 'a/b' is not a name for a data folder\n{USAGE}"
            ))
        );
    }
}
