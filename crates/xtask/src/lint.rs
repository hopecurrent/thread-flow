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

/// Runs jscpd over `files` with the repo's `.jscpd.json`, and fails unless
/// jscpd compared them. The files go in a copy of that configuration, as
/// its `path`, written outside the tree for this run alone: as words they
/// pass what a command line holds on Windows, where npm's `jscpd.cmd` starts
/// through `cmd.exe` and its 8191 characters. Before the run, jscpd's
/// `--debug`, which prints the configuration it will use and runs nothing,
/// must name exactly the paths handed to it; after it, its JSON report must
/// count at least one file analyzed and no more than were handed. A file
/// with fewer tokens than `minTokens` cannot hold a clone and is not counted,
/// so the count is no more than the files handed, and seldom equal (D-no-twice).
fn clones(files: &[&str]) -> Result<(), Failed> {
    let refuse = |why: String| Failed::new(format!("lint: jscpd: {why}"), 1);
    if files.is_empty() {
        return Err(refuse(String::from(
            "git listed no file to compare, so jscpd would compare the folder instead",
        )));
    }
    let here = std::env::current_dir().map_err(|err| refuse(err.to_string()))?;
    let written =
        fs::read_to_string(".jscpd.json").map_err(|err| refuse(format!(".jscpd.json: {err}")))?;
    let scratch = std::env::temp_dir().join(format!("xtask-jscpd-{}", std::process::id()));
    let config = with_paths(&written, &here, files)
        .and_then(|config| with_report(&config, &scratch))
        .map_err(refuse)?;
    let run = scratch.join("jscpd.json");
    let made = fs::create_dir_all(&scratch).and_then(|()| fs::write(&run, config));
    let compared = made
        .map_err(|err| refuse(format!("{}: {err}", run.display())))
        .and_then(|()| compare(&run, &scratch, files.len(), &handed(&here, files)));
    // The scratch folder is this run's alone; one already gone is no failure.
    drop(fs::remove_dir_all(&scratch));
    compared
}

/// The paths jscpd is handed for `files`, each absolute under `here` and
/// written a part at a time, with this system's one separator.
fn handed(here: &Path, files: &[&str]) -> Vec<PathBuf> {
    files
        .iter()
        .map(|file| crate::live::under(here, file))
        .collect()
}

/// Runs jscpd with the configuration `run`, whose report goes to `scratch`,
/// after checking it takes the paths `handed`, and checks its report counts
/// what it compared of the `count` files.
fn compare(run: &Path, scratch: &Path, count: usize, handed: &[PathBuf]) -> Result<(), Failed> {
    let refuse = |why: String| Failed::new(format!("lint: jscpd: {why}"), 1);
    let config = run.display().to_string();
    let (_, said) = run::capture(&["jscpd", "--config", &config, "--debug"])
        .map_err(|err| refuse(err.to_string()))?;
    let taken = taken_paths(&said).map_err(refuse)?;
    let handed: Vec<String> = handed
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    if taken != handed {
        return Err(refuse(format!(
            "it would compare {} paths, not the {} it was handed in its configuration's path",
            taken.len(),
            handed.len()
        )));
    }
    run::run(&["jscpd", "--config", &config])?;
    let report = scratch.join("jscpd-report.json");
    let text = fs::read_to_string(&report)
        .map_err(|err| refuse(format!("{}: {err}", report.display())))?;
    let analyzed = analyzed(&text).map_err(refuse)?;
    match analyzed {
        0 => Err(refuse(format!(
            "it analyzed none of the {count} files it was handed"
        ))),
        many if many > count => Err(refuse(format!(
            "it analyzed {many} files, more than the {count} it was handed"
        ))),
        many => {
            println!(
                "   jscpd compared {many} of the {count} files handed it; the rest are too short to hold a clone"
            );
            Ok(())
        }
    }
}

/// The paths jscpd says it would compare, from what its `--debug` printed:
/// the configuration it would use, as JSON, after a line that names the
/// file it read.
fn taken_paths(said: &str) -> Result<Vec<String>, String> {
    let start = said
        .find('{')
        .ok_or_else(|| format!("--debug printed no configuration: {said}"))?;
    let config: serde_json::Value = serde_json::Deserializer::from_str(&said[start..])
        .into_iter()
        .next()
        .ok_or_else(|| String::from("--debug printed no configuration"))?
        .map_err(|err| format!("--debug: {err}"))?;
    config
        .get("paths")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| String::from("--debug names no paths"))?
        .iter()
        .map(|path| {
            path.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("--debug names a path that is no text: {path}"))
        })
        .collect()
}

/// How many files jscpd's JSON report `text` says it analyzed.
fn analyzed(text: &str) -> Result<usize, String> {
    let report: serde_json::Value =
        serde_json::from_str(text).map_err(|err| format!("its report: {err}"))?;
    report
        .pointer("/statistics/total/sources")
        .and_then(serde_json::Value::as_u64)
        .and_then(|sources| usize::try_from(sources).ok())
        .ok_or_else(|| String::from("its report counts no files analyzed"))
}

/// The jscpd configuration `written` with `files` as its `path`, each made
/// absolute under `here` and written with this system's one separator, so
/// no path depends on the folder jscpd reads a relative one from.
fn with_paths(written: &str, here: &Path, files: &[&str]) -> Result<String, String> {
    let mut config: serde_json::Value =
        serde_json::from_str(written).map_err(|err| format!(".jscpd.json: {err}"))?;
    let object = config
        .as_object_mut()
        .ok_or_else(|| String::from(".jscpd.json: it is not an object"))?;
    object.insert(String::from("path"), serde_json::json!(handed(here, files)));
    Ok(config.to_string())
}

/// The jscpd configuration `config` that also writes its JSON report into
/// `folder`, beside the reporters it names, so what it analyzed is read.
fn with_report(config: &str, folder: &Path) -> Result<String, String> {
    let mut config: serde_json::Value =
        serde_json::from_str(config).map_err(|err| format!(".jscpd.json: {err}"))?;
    let object = config
        .as_object_mut()
        .ok_or_else(|| String::from(".jscpd.json: it is not an object"))?;
    let mut reporters: Vec<serde_json::Value> = object
        .get("reporters")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_else(|| vec![serde_json::json!("console")]);
    if !reporters.contains(&serde_json::json!("json")) {
        reporters.push(serde_json::json!("json"));
    }
    object.insert(String::from("reporters"), serde_json::json!(reporters));
    object.insert(String::from("output"), serde_json::json!(folder));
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
                "path": [here.join("a.rs"), here.join("b").join("c.sh")],
            })))
        );
    }

    /// D-no-twice: the paths jscpd says it would compare are read from what
    /// its `--debug` prints, after the line that names the configuration.
    #[test]
    fn the_paths_jscpd_takes_are_read_from_its_debug() {
        let said = "Using config from C:\\t\\jscpd.json\n{\n  \"paths\": [\"C:\\\\r\\\\a.rs\", \"C:\\\\r\\\\b.ts\"],\n  \"min_tokens\": 70\n}\n";
        assert_eq!(
            [
                taken_paths(said),
                taken_paths("{\"paths\": []}"),
                taken_paths("Error: path does not exist")
                    .map_err(|why| why.contains("no configuration").to_string()),
            ],
            [
                Ok(vec![
                    String::from("C:\\r\\a.rs"),
                    String::from("C:\\r\\b.ts")
                ]),
                Ok(Vec::new()),
                Err(String::from("true")),
            ]
        );
    }

    /// D-no-twice: how many files jscpd analyzed is read from its JSON
    /// report, and a report without that count is refused.
    #[test]
    fn the_files_analyzed_are_read_from_the_report() {
        assert_eq!(
            [
                analyzed(r#"{"duplicates": [], "statistics": {"total": {"sources": 435}}}"#),
                analyzed(r#"{"statistics": {}}"#),
            ],
            [
                Ok(435),
                Err(String::from("its report counts no files analyzed")),
            ]
        );
    }

    /// The report's copy of the configuration adds the JSON reporter beside
    /// those it names, once, and writes into the folder given.
    #[test]
    fn the_report_goes_beside_the_reporters_named() {
        let folder = Path::new("scratch");
        let read = |config: &str| {
            with_report(config, folder)
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        };
        assert_eq!(
            [
                read(r#"{"reporters": ["console"], "minLines": 5}"#),
                read(r#"{"reporters": ["json"]}"#),
                read("{}"),
            ],
            [
                Some(
                    serde_json::json!({"reporters": ["console", "json"], "minLines": 5, "output": folder})
                ),
                Some(serde_json::json!({"reporters": ["json"], "output": folder})),
                Some(serde_json::json!({"reporters": ["console", "json"], "output": folder})),
            ]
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
