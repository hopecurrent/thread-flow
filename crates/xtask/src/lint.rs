// SPDX-License-Identifier: LicenseRef-Proprietary
//! Every check that holds the code to this repo's standards:
//! `cargo xtask lint [--fix]`. Cheapest first; it stops at the first check
//! that finds anything. A tool that is missing is skipped and named, and the
//! last line says how many checks were skipped and that `cargo xtask setup`
//! installs them.

use crate::run::{self, Failed};
use crate::setup;
use std::fs;
use std::path::{Path, PathBuf};

/// Checks the tree, or with `--fix` lets the formatters rewrite what they own
/// first.
pub fn lint(args: &[String]) -> Result<(), Failed> {
    let fix = args.iter().any(|arg| arg == "--fix");
    let mut skips = Vec::new();
    let sh = files(&["*.sh", ".githooks/*"]);
    let rs = files(&["*.rs"]);
    let ts = files(&["*.ts"]);
    let code = files(&[
        "*.rs",
        "*.sh",
        "*.py",
        "*.js",
        "*.ts",
        "*.go",
        ".githooks/*",
    ]);

    step("License: SPDX-License-Identifier in every code file (G-spdx)");
    let mut bad = false;
    for file in &code {
        if !has_spdx(file) {
            println!("{file}:1: G-spdx: no SPDX-License-Identifier in the first 2000 characters");
            bad = true;
        }
    }
    if bad {
        return Err(Failed::new("lint: the license line is missing", 1));
    }

    step("Shell: shfmt and shellcheck (Google's Shell guide)");
    if !run::have("shfmt") {
        skipped(&mut skips, "shfmt", "cargo xtask setup");
    } else {
        let mut words = vec![
            "shfmt",
            "-i",
            "2",
            "-ci",
            "-bn",
            if fix { "-w" } else { "-d" },
        ];
        words.extend(sh.iter().map(String::as_str));
        run::run(&words)?;
    }
    if run::have("shellcheck") {
        let mut words = vec!["shellcheck", "-x"];
        words.extend(sh.iter().map(String::as_str));
        run::run(&words)?;
    } else {
        skipped(&mut skips, "shellcheck", "cargo xtask setup");
    }

    step("TypeScript: tsc, prettier, eslint (Google's TypeScript guide)");
    if !Path::new("app/package.json").exists() {
        nothing();
    } else if !run::have("npm") {
        skipped(&mut skips, "npm", "https://nodejs.org");
    } else if !Path::new("app/node_modules").is_dir() {
        skipped(&mut skips, "app/node_modules", "cargo xtask setup");
    } else {
        run::run(&[
            "npm",
            "--prefix",
            "app",
            "run",
            "--silent",
            "typecheck",
            "-ws",
        ])?;
        if fix {
            run::run(&["npm", "--prefix", "app", "run", "--silent", "lint:fix"])?;
        } else {
            run::run(&["npm", "--prefix", "app", "run", "--silent", "lint"])?;
        }
    }

    step("Clones: jscpd over every language (the spec, D-no-twice)");
    if run::have("jscpd") {
        let files: Vec<&str> = sh
            .iter()
            .chain(&rs)
            .chain(&ts)
            .map(String::as_str)
            .collect();
        clones(&files)?;
    } else {
        skipped(&mut skips, "jscpd", "cargo xtask setup");
    }

    step("Rust: rustfmt, clippy, cargo-semver-checks (Google's Rust guide)");
    if !run::have("cargo") {
        skipped(&mut skips, "cargo", "https://rustup.rs");
    } else if rs.is_empty() {
        nothing();
    } else {
        if fix {
            run::run(&["cargo", "fmt", "--all"])?;
        }
        run::run(&["cargo", "fmt", "--all", "--check"])?;
        run::run(&[
            "cargo",
            "clippy",
            "--workspace",
            "--all-targets",
            "--quiet",
            "--",
            "-D",
            "warnings",
        ])?;
        let release = newest_release();
        if release.is_empty() {
            // Before the first release there is nothing to compare with.
        } else if run::have_cargo("semver-checks") {
            run::run(&["cargo", "semver-checks", "--baseline-rev", &release])?;
        } else {
            skipped(
                &mut skips,
                "cargo-semver-checks",
                "cargo install cargo-semver-checks --locked",
            );
        }
    }

    println!("{}", closing(&skips));
    Ok(())
}

/// Runs jscpd over `files` with the repo's `.jscpd.json`. The files go in a
/// copy of that configuration, as its `path`, written outside the tree for
/// this run alone: as words they pass what a command line holds on Windows,
/// where npm's `jscpd.cmd` starts through `cmd.exe` and its 8191 characters.
fn clones(files: &[&str]) -> Result<(), Failed> {
    let refuse = |why: String| Failed::new(format!("lint: jscpd: {why}"), 1);
    let here = std::env::current_dir().map_err(|err| refuse(err.to_string()))?;
    let written =
        fs::read_to_string(".jscpd.json").map_err(|err| refuse(format!(".jscpd.json: {err}")))?;
    let config = with_paths(&written, &here, files).map_err(refuse)?;
    let run = std::env::temp_dir().join(format!("xtask-jscpd-{}.json", std::process::id()));
    fs::write(&run, config).map_err(|err| refuse(format!("{}: {err}", run.display())))?;
    let ran = run::run(&["jscpd", "--config", &run.display().to_string()]);
    // The copy is this run's alone; one already gone is no failure.
    drop(fs::remove_file(&run));
    ran
}

/// The jscpd configuration `written` with `files` as its `path`, each made
/// absolute under `here`, since jscpd reads a configuration's paths from
/// the folder the configuration is in.
fn with_paths(written: &str, here: &Path, files: &[&str]) -> Result<String, String> {
    let mut config: serde_json::Value =
        serde_json::from_str(written).map_err(|err| format!(".jscpd.json: {err}"))?;
    let paths: Vec<PathBuf> = files.iter().map(|file| here.join(file)).collect();
    let object = config
        .as_object_mut()
        .ok_or_else(|| String::from(".jscpd.json: it is not an object"))?;
    object.insert(String::from("path"), serde_json::json!(paths));
    Ok(config.to_string())
}

/// Every file git knows or would take that matches one of `patterns`, once
/// each and only those still on disk.
fn files(patterns: &[&str]) -> Vec<String> {
    let mut words = vec![
        "git",
        "ls-files",
        "--cached",
        "--others",
        "--exclude-standard",
        "--",
    ];
    words.extend(patterns.iter().copied());
    let Ok((status, text)) = run::capture(&words) else {
        return Vec::new();
    };
    if !status.success() {
        return Vec::new();
    }
    let mut found: Vec<String> = text
        .lines()
        .filter(|line| !line.is_empty() && Path::new(line).is_file())
        .map(str::to_owned)
        .collect();
    found.sort();
    found.dedup();
    found
}

/// Whether `file` carries the SPDX line in its first 2000 characters.
fn has_spdx(file: &str) -> bool {
    let Ok(bytes) = fs::read(file) else {
        return false;
    };
    let head = &bytes[..bytes.len().min(2000)];
    String::from_utf8_lossy(head).contains("SPDX-License-Identifier:")
}

/// The newest release tag, or the empty string when there is none.
fn newest_release() -> String {
    let Ok((status, text)) = run::capture(&["git", "tag", "--list", "v*", "--sort=-v:refname"])
    else {
        return String::new();
    };
    if !status.success() {
        return String::new();
    }
    text.lines().next().unwrap_or("").to_owned()
}

/// Prints a step's heading.
fn step(name: &str) {
    println!("== {name}");
}

/// Prints a skipped tool's name and what installs it, and keeps the name for
/// the last line.
fn skipped(skips: &mut Vec<&'static str>, tool: &'static str, install: &str) {
    eprintln!("   skipped: {tool} is not installed; {install}");
    skips.push(tool);
}

/// The last line: all clean when every check ran; else how many were
/// skipped, their names, and the command that installs them.
fn closing(skips: &[&str]) -> String {
    if skips.is_empty() {
        return String::from("lint: all clean");
    }
    let ours: Vec<&str> = skips
        .iter()
        .copied()
        .filter(|tool| setup::installs(tool))
        .collect();
    let installs = if ours.len() == skips.len() {
        String::from("`cargo xtask setup` installs them")
    } else if ours.is_empty() {
        String::from("what installs each is named above")
    } else {
        format!(
            "`cargo xtask setup` installs {}; what installs the rest is named above",
            ours.join(", ")
        )
    };
    format!(
        "lint: clean in what ran; {} {} skipped: {}; {installs}",
        skips.len(),
        if skips.len() == 1 { "check" } else { "checks" },
        skips.join(", ")
    )
}

/// Prints that this tree has nothing of a kind yet.
fn nothing() {
    println!("   none in this tree yet");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// jscpd takes the files from its configuration, each absolute, with
    /// every setting of `.jscpd.json` kept.
    #[test]
    fn jscpd_takes_the_files_from_a_copy_of_its_configuration() {
        let here = Path::new("root");
        let config = with_paths(
            r#"{"minLines": 5, "threshold": 0}"#,
            here,
            &["a.rs", "b/c.sh"],
        )
        .map(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
        assert_eq!(
            config,
            Ok(Some(serde_json::json!({
                "minLines": 5,
                "threshold": 0,
                "path": [here.join("a.rs"), here.join("b/c.sh")],
            })))
        );
    }

    /// A configuration that is no JSON object is refused in words.
    #[test]
    fn a_configuration_that_is_no_object_is_refused() {
        assert_eq!(
            [
                with_paths("[1]", Path::new("root"), &[]),
                with_paths("{", Path::new("root"), &[])
                    .map_err(|why| why.starts_with(".jscpd.json: ").to_string()),
            ],
            [
                Err(String::from(".jscpd.json: it is not an object")),
                Err(String::from("true")),
            ]
        );
    }

    #[test]
    fn the_last_line_says_all_clean_only_when_nothing_was_skipped() {
        assert_eq!(closing(&[]), "lint: all clean");
    }

    #[test]
    fn the_last_line_counts_and_names_what_was_skipped_and_the_command() {
        assert_eq!(
            closing(&["shfmt", "shellcheck", "app/node_modules", "jscpd"]),
            "lint: clean in what ran; 4 checks skipped: shfmt, shellcheck, app/node_modules, \
             jscpd; `cargo xtask setup` installs them"
        );
        assert_eq!(
            closing(&["jscpd"]),
            "lint: clean in what ran; 1 check skipped: jscpd; `cargo xtask setup` installs them"
        );
    }

    #[test]
    fn the_last_line_does_not_promise_what_setup_does_not_install() {
        assert_eq!(
            closing(&["jscpd", "cargo-semver-checks"]),
            "lint: clean in what ran; 2 checks skipped: jscpd, cargo-semver-checks; \
             `cargo xtask setup` installs jscpd; what installs the rest is named above"
        );
        assert_eq!(
            closing(&["cargo"]),
            "lint: clean in what ran; 1 check skipped: cargo; what installs each is named above"
        );
    }
}
