// SPDX-License-Identifier: LicenseRef-Proprietary
//! Every check that holds the code to this repo's standards:
//! `cargo xtask lint [--fix]`. Cheapest first; it stops at the first check
//! that finds anything. A tool that is missing is skipped and named, and the
//! last line says how many checks were skipped and that `cargo xtask setup`
//! installs them.

use crate::run::{self, Failed};
use crate::setup;
use std::collections::BTreeMap;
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

    step("Prose: Vale over the repository's Markdown (the org's rules)");
    prose()?;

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

/// Runs the org's prose check: Vale, with the rules' `vale.ini`, over the
/// repository's Markdown, gating only on the lines this branch changes (the
/// org's rule: the old text stays quiet until someone edits it). A check that
/// cannot run is a failure, never a skip and never clean: no Vale, no config,
/// a config Vale refuses, or a warning or error on a changed line all fail.
fn prose() -> Result<(), Failed> {
    let refuse = |why: String| Failed::new(format!("lint: prose: {why}"), 1);
    let Some(config) = prose_config() else {
        return Err(refuse(String::from(
            "the rules' vale.ini is not beside this repo (../rules/vale/vale.ini), so the prose was not checked; git clone --depth 1 --branch v1 https://github.com/hopecurrent/rules.git ../rules",
        )));
    };
    if !run::have("vale") {
        return Err(refuse(String::from(
            "vale is not installed, so the prose was not checked (https://vale.sh)",
        )));
    }
    if let Some(version) = rules_version(&config) {
        println!("   the rules: {version}");
    }
    let changed = changed_markdown().map_err(refuse)?;
    let files = files(&["*.md"]);
    if files.is_empty() {
        println!("   no Markdown in this tree yet");
        return Ok(());
    }
    // The config is handed Vale as a native absolute path: a Unix path (as
    // `pwd -P` gives on MSYS) is one only a Unix machine has, and the native
    // Windows Vale refuses it with `E100 [--config] Runtime error`.
    let config = config.display().to_string();
    let mut words = vec!["--config", config.as_str(), "--output=JSON"];
    words.extend(files.iter().map(String::as_str));
    let output = run::command("vale")
        .args(&words)
        .output()
        .map_err(|err| refuse(format!("vale could not start: {err}")))?;
    let said = String::from_utf8_lossy(&output.stderr);
    if output.status.code().unwrap_or(2) >= 2 {
        return Err(refuse(format!(
            "vale refused the config or failed: {}",
            said.lines().next().unwrap_or("no message")
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let (findings, totals) = gating(&text, &changed).map_err(refuse)?;
    for line in &findings {
        println!("{line}");
    }
    println!(
        "   vale checked {} Markdown files; {} errors, {} warnings, {} suggestions; {} on a changed line",
        files.len(),
        totals.error,
        totals.warning,
        totals.suggestion,
        findings.len()
    );
    if findings.is_empty() {
        Ok(())
    } else {
        Err(refuse(format!(
            "{} warning(s) or error(s) stand on a changed line; rewrite those lines",
            findings.len()
        )))
    }
}

/// The rules' `vale.ini`, as a native absolute path. The rules sit beside
/// the main checkout, never beside a worktree, so the main checkout is found
/// from git's common directory, as `.githooks/pre-commit` finds it.
fn prose_config() -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok((status, text)) = run::capture(&["git", "rev-parse", "--git-common-dir"])
        && status.success()
        && let Some(line) = text.lines().next()
    {
        let common = PathBuf::from(line.trim());
        let common = if common.is_absolute() {
            common
        } else {
            std::env::current_dir().ok()?.join(common)
        };
        if let Some(main) = common.parent() {
            roots.push(main.to_path_buf());
        }
    }
    if let Ok(here) = std::env::current_dir() {
        roots.push(here);
    }
    for root in roots {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(parent) = root.parent() {
            candidates.push(parent.join("rules").join("vale").join("vale.ini"));
            candidates.push(parent.join("spec").join("vale").join("vale.ini"));
        }
        candidates.push(root.join("rules").join("vale").join("vale.ini"));
        candidates.push(root.join("spec").join("vale").join("vale.ini"));
        for candidate in candidates {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// The version of the rules a run read: the tag the repository pins, or the
/// commit where the checkout sits on no tag, marked `-dirty` when the files
/// differ from it. A run that says which rules it read cannot quietly read
/// another set (the rules repository's README says how a repository pins one).
///
/// Git hands a hook `GIT_DIR`, so those are cleared: the answer is the rules'
/// own version, never the caller's.
fn rules_version(config: &Path) -> Option<String> {
    let repo = config.parent()?.parent()?;
    let ran = run::command("git")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .arg("-C")
        .arg(repo)
        .args(["describe", "--tags", "--always", "--dirty"])
        .output()
        .ok()?;
    if !ran.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&ran.stdout);
    Some(text.lines().next()?.trim().to_string())
}

/// The lines of each Markdown file this branch changes, as `start count`
/// pairs in the new file's numbering: the change since the merge base with
/// `origin/main` (or `main`), and every line of a file git does not track yet.
fn changed_markdown() -> Result<BTreeMap<String, Vec<(u64, u64)>>, String> {
    let mut changed = BTreeMap::new();
    let base = merge_base();
    let mut words = vec!["git", "diff", "--unified=0"];
    match &base {
        Some(base) => words.push(base.as_str()),
        None => words.push("HEAD"),
    }
    words.push("--");
    words.push("*.md");
    if let Ok((status, text)) = run::capture(&words)
        && status.success()
    {
        changed = hunks(&text);
    }
    // A file git does not track yet is new in full.
    if let Ok((status, text)) = run::capture(&[
        "git",
        "ls-files",
        "--others",
        "--exclude-standard",
        "--",
        "*.md",
    ]) && status.success()
    {
        for file in text.lines().filter(|line| !line.is_empty()) {
            changed.insert(file.to_owned(), vec![(1, u64::MAX)]);
        }
    }
    Ok(changed)
}

/// The commit this branch forked from, the merge base with `origin/main` or
/// `main`, or none when neither branch is there.
fn merge_base() -> Option<String> {
    for branch in ["origin/main", "main"] {
        if let Ok((status, text)) = run::capture(&["git", "merge-base", "HEAD", branch])
            && status.success()
            && let Some(line) = text.lines().next()
            && !line.trim().is_empty()
        {
            return Some(line.trim().to_owned());
        }
    }
    None
}

/// The changed lines of each file in a unified diff, as `start count` pairs in
/// the new file's numbering, by the file's path after `+++ b/`.
fn hunks(diff: &str) -> BTreeMap<String, Vec<(u64, u64)>> {
    let mut changed: BTreeMap<String, Vec<(u64, u64)>> = BTreeMap::new();
    let mut file = String::new();
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("+++ b/") {
            file = rest.to_owned();
        } else if let Some(rest) = line.strip_prefix("@@ ")
            && let Some(range) = new_range(rest)
        {
            changed.entry(file.clone()).or_default().push(range);
        }
    }
    changed
}

/// The `start count` of the new file from a hunk header's `+start,count` word.
fn new_range(hunk: &str) -> Option<(u64, u64)> {
    let plus = hunk.split_whitespace().find(|word| word.starts_with('+'))?;
    let mut parts = plus.trim_start_matches('+').split(',');
    let start: u64 = parts.next()?.parse().ok()?;
    let count: u64 = parts.next().map_or(Some(1), |count| count.parse().ok())?;
    Some((start, count))
}

/// How many alerts Vale gave, by severity.
struct Totals {
    error: u64,
    warning: u64,
    suggestion: u64,
}

/// The findings that gate: a warning or error whose line this branch changes,
/// as `file:line: severity (check): message`. Every alert is counted, whether
/// or not it gates, so the run reports what Vale found over the whole repo.
fn gating(
    json: &str,
    changed: &BTreeMap<String, Vec<(u64, u64)>>,
) -> Result<(Vec<String>, Totals), String> {
    let report: serde_json::Value =
        serde_json::from_str(json).map_err(|err| format!("vale printed no JSON report: {err}"))?;
    let object = report
        .as_object()
        .ok_or_else(|| String::from("vale's report is not an object"))?;
    let mut findings = Vec::new();
    let mut totals = Totals {
        error: 0,
        warning: 0,
        suggestion: 0,
    };
    for (path, alerts) in object {
        let key = path.replace('\\', "/");
        let Some(alerts) = alerts.as_array() else {
            continue;
        };
        for alert in alerts {
            let severity = alert
                .get("Severity")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            match severity {
                "error" => totals.error += 1,
                "warning" => totals.warning += 1,
                "suggestion" => totals.suggestion += 1,
                _ => {}
            }
            if severity != "error" && severity != "warning" {
                continue;
            }
            let Some(ranges) = changed.get(&key) else {
                continue;
            };
            let line = alert
                .get("Line")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let on_a_change = ranges
                .iter()
                .any(|(start, count)| line >= *start && line < start.saturating_add(*count));
            if !on_a_change {
                continue;
            }
            let check = alert
                .get("Check")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let message = alert
                .get("Message")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            findings.push(format!("{key}:{line}: {severity} ({check}): {message}"));
        }
    }
    findings.sort();
    Ok((findings, totals))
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

    /// The prose run says which rules it read: the tag a checkout pins, or the
    /// commit where it sits off a tag.
    #[test]
    fn the_rules_version_is_the_tag_the_checkout_pins() -> Result<(), Box<dyn std::error::Error>> {
        let at = std::env::temp_dir().join(format!("xtask-rules-version-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&at));
        std::fs::create_dir_all(at.join("vale"))?;
        let ini = at.join("vale").join("vale.ini");
        std::fs::write(&ini, "")?;
        let commit = [
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@test",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "the rules",
        ];
        for words in [&["init", "-q"][..], &commit[..], &["tag", "v1"][..]] {
            let ran = std::process::Command::new("git")
                .arg("-C")
                .arg(&at)
                .args(words)
                .output()?;
            assert!(ran.status.success(), "git {words:?}: {ran:?}");
        }
        assert_eq!(
            rules_version(&ini),
            Some(String::from("v1")),
            "the tag the checkout pins"
        );
        drop(std::fs::remove_dir_all(&at));
        Ok(())
    }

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

    /// The prose check gates on the lines a change touches: the hunks give
    /// each file's new lines, from a two-hunk diff and a new file.
    #[test]
    fn the_hunks_of_a_diff_are_the_lines_the_change_touches() {
        let diff = "\
diff --git a/note.md b/note.md
--- a/note.md
+++ b/note.md
@@ -1,0 +2,1 @@
+line two changed
@@ -7,0 +8,2 @@
+line eight changed
+line nine added
diff --git a/new.md b/new.md
--- /dev/null
+++ b/new.md
@@ -0,0 +1,3 @@
+one
+two
+three
";
        let changed = hunks(diff);
        assert_eq!(changed.get("note.md"), Some(&vec![(2, 1), (8, 2)]));
        assert_eq!(changed.get("new.md"), Some(&vec![(1, 3)]));
        assert_eq!(new_range("-1,0 +2,1 @@ fn"), Some((2, 1)));
        assert_eq!(new_range("-7,0 +8 @@ fn"), Some((8, 1)));
    }

    /// A warning or error on a changed line is a finding; one off the change,
    /// or a suggestion anywhere, is not. Every alert is still counted.
    #[test]
    fn only_a_warning_or_error_on_a_changed_line_is_a_finding() {
        let mut changed = BTreeMap::new();
        changed.insert(String::from("note.md"), vec![(2, 1)]);
        let json = r#"{
            "note.md": [
                {"Line": 2, "Severity": "warning", "Check": "write-good.Passive", "Message": "is set"},
                {"Line": 9, "Severity": "error", "Check": "Google.EmDash", "Message": "a dash"},
                {"Line": 2, "Severity": "suggestion", "Check": "Google.Parens", "Message": "parens"}
            ],
            "other.md": [
                {"Line": 2, "Severity": "error", "Check": "Google.Units", "Message": "a unit"}
            ]
        }"#;
        let got = gating(json, &changed).map(|(findings, totals)| {
            (findings, [totals.error, totals.warning, totals.suggestion])
        });
        assert_eq!(
            got,
            Ok((
                vec![String::from(
                    "note.md:2: warning (write-good.Passive): is set"
                )],
                [2, 1, 1]
            ))
        );
    }
}
