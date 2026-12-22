// SPDX-License-Identifier: LicenseRef-Proprietary
//! The full run (T-one-workflow): `cargo xtask check`. Lint, then every
//! test, then the coverage report and the mutation check. Every run leaves
//! one JUnit XML record in the store outside the tree (T-record, K-records).

use crate::machine::Machine;
use crate::record::{self, Case, Facts};
use crate::run::{self, Failed};
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Runs the check. `--fast` runs lint and tests and skips the coverage report
/// and the mutation check: the per-branch loop. The full check runs once on
/// the integration branch. `--mutation-only` runs just the mutation check
/// (the pipeline's per-pull-request job). `--allow-skip TOOL`, repeated,
/// names a lint tool whose absence is deliberately accepted; every other
/// skip fails the run (finding 2 of the audit note).
pub fn check(args: &[String]) -> Result<(), Failed> {
    let fast = args.iter().any(|arg| arg == "--fast");
    let mutation_only = args.iter().any(|arg| arg == "--mutation-only");
    let allowed = allowed_skips(args);
    let facts = facts();
    let scratch = scratch();
    let mut state = State {
        facts,
        scratch,
        fast,
        mutation_only,
        allowed,
        cases: Vec::new(),
        passed: 0,
        failed: 0,
        skips: Vec::new(),
        coverage: String::new(),
        mutation: String::new(),
        status: 0,
    };
    let outcome = state.go();
    state.finish();
    outcome
}

/// The tools named by `--allow-skip` on the command line, each a skip the
/// run accepts deliberately. A skip that is not named here fails the run.
fn allowed_skips(args: &[String]) -> Vec<String> {
    let mut allowed = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg != "--allow-skip" {
            continue;
        }
        if let Some(tool) = rest.next() {
            allowed.push(tool.clone());
        }
    }
    allowed
}

/// Everything the run accumulates.
struct State {
    facts: Facts,
    scratch: PathBuf,
    fast: bool,
    /// Run only the mutation check (`--mutation-only`).
    mutation_only: bool,
    /// The skips `--allow-skip` named; every other skip fails the run.
    allowed: Vec<String>,
    cases: Vec<Case>,
    passed: u64,
    failed: u64,
    skips: Vec<String>,
    coverage: String,
    mutation: String,
    status: u8,
}

impl State {
    /// Runs the steps in order and gives the run's result.
    fn go(&mut self) -> Result<(), Failed> {
        if self.mutation_only {
            if !self.mutation() {
                self.record(&format!("mutation failed: {}", self.mutation));
                return Err(Failed::new("", 1));
            }
            self.record(&format!("mutation: {}", self.mutation));
            return Ok(());
        }
        if !self.lint() {
            self.case("lint.sh", "failed", "lint.sh found something");
            self.record("lint failed");
            return Err(Failed::new("", 1));
        }
        self.case("lint.sh", "passed", "");
        self.tests();
        if self.status != 0 {
            self.record(&format!(
                "tests failed: {} passed, {} failed",
                self.passed, self.failed
            ));
            return Err(Failed::new("", 1));
        }
        if self.fast {
            self.record(&format!(
                "passed: {} tests; --fast: coverage and mutation skipped",
                self.passed
            ));
            return Ok(());
        }
        if !self.coverage() {
            self.record(&format!(
                "{} tests passed; coverage failed: {}",
                self.passed, self.coverage
            ));
            return Err(Failed::new("", 1));
        }
        if !self.mutation() {
            self.record(&format!(
                "{} tests passed; {}mutation failed: {}",
                self.passed, self.coverage, self.mutation
            ));
            return Err(Failed::new("", 1));
        }
        let mut skips = String::new();
        for (index, tool) in self.skips.iter().enumerate() {
            if index == 0 {
                skips = format!("; skipped: {tool}");
            } else {
                skips = format!("{skips}, {tool}");
            }
        }
        self.record(&format!(
            "passed: {} tests; {}{}{skips}",
            self.passed, self.coverage, self.mutation
        ));
        Ok(())
    }

    /// Runs lint and captures its output; gives whether it passed. A lint
    /// tool that was skipped and not named by `--allow-skip` fails the run:
    /// a skip that was not asked for cannot pass a merge (finding 2).
    fn lint(&mut self) -> bool {
        let Ok((status, text)) = run_self(&["lint"]) else {
            return false;
        };
        for line in text.lines() {
            if let Some(tool) = skipped_tool(line) {
                self.case("check.sh", &tool, "skipped");
                self.skips.push(tool);
            }
        }
        for line in text.lines() {
            println!("{line}");
        }
        let unallowed: Vec<String> = self
            .skips
            .iter()
            .filter(|tool| !self.allowed.iter().any(|allowed| allowed == *tool))
            .cloned()
            .collect();
        if !unallowed.is_empty() {
            eprintln!(
                "lint: skipped {} without being allowed: {}; a skip that was not asked for \
                 cannot pass. Name it deliberately with `--allow-skip <tool>` to accept it.",
                unallowed.len(),
                unallowed.join(", ")
            );
            return false;
        }
        status.success()
    }

    /// Runs the Rust tests, the tooling tests, and the TypeScript tests.
    fn tests(&mut self) {
        let nextest = run::have_cargo("nextest");
        let (status, text) = if nextest {
            println!("== cargo nextest run (the Rust tests)");
            capture(&["cargo", "nextest", "run", "--workspace", "--no-tests=fail"])
        } else {
            self.skips.push(String::from("cargo-nextest"));
            self.case("check.sh", "cargo-nextest", "skipped");
            capture(&[
                "cargo",
                "test",
                "--workspace",
                "--all-targets",
                "--no-fail-fast",
            ])
        };
        for line in text.lines() {
            println!("{line}");
        }
        let cases = if nextest {
            record::nextest_cases(&text)
        } else {
            record::cargo_cases(&text)
        };
        self.count(&cases);
        self.cases.extend(cases);
        if !status.success() {
            self.status = 1;
        }

        for test in tooling_tests() {
            println!("== {test}");
            let ok = run::script(&test)
                .and_then(|mut script| script.stdin(std::process::Stdio::null()).status())
                .is_ok_and(|status| status.success());
            if ok {
                self.passed += 1;
                self.case(&test, "passed", "");
            } else {
                self.failed += 1;
                self.status = 1;
                self.case(&test, "failed", &format!("{test} exited non-zero"));
            }
        }

        if run::have("npm") && Path::new("app/node_modules").is_dir() {
            println!("== npm --prefix app test");
            let (status, text) = capture(&[
                "npm",
                "--prefix",
                "app",
                "test",
                "--workspaces",
                "--if-present",
            ]);
            for line in text.lines() {
                println!("{line}");
            }
            let node_passed = count_lines(&text, ". pass ");
            let node_failed = count_lines(&text, ". fail ");
            self.passed += node_passed;
            self.failed += node_failed;
            if status.success() {
                self.case(
                    &format!("tests/npm test, {node_passed} tests"),
                    "passed",
                    "",
                );
            } else {
                self.status = 1;
                self.case(
                    "tests/npm test",
                    "failed",
                    &format!("{node_failed} TypeScript tests failed"),
                );
            }
        } else if Path::new("app/package.json").exists() {
            self.skips.push(String::from("app/node_modules"));
            self.case("check.sh", "npm test", "skipped");
        }

        // The page in a browser: the one check that sees the token in the
        // fragment, the session cookie, the stream, and the built screens.
        let target = env::var("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("target"));
        let hub = crate::live::executable_in(&target.join("debug"), "thread-flow-hub").exists();
        if run::have("npm") && Path::new("app/node_modules").is_dir() && hub {
            println!("== npm --prefix app run e2e (the page in a browser)");
            let (status, text) = capture(&["npm", "--prefix", "app", "run", "--silent", "e2e"]);
            for line in text.lines() {
                println!("{line}");
            }
            if status.success() {
                self.passed += 1;
                self.case("tests/npm e2e", "passed", "");
            } else {
                self.failed += 1;
                self.status = 1;
                self.case(
                    "tests/npm e2e",
                    "failed",
                    "the page did not open in a browser",
                );
            }
        } else {
            if !hub {
                self.skips.push(String::from("thread-flow-hub"));
            }
            self.case("check.sh", "npm e2e", "skipped");
        }
    }

    /// Runs the coverage report and prints it; gives whether it was
    /// measured. The share it measures is a view, not a gate; a run that
    /// could not measure is a failure, since a check that passes without
    /// its coverage says more than it saw.
    fn coverage(&mut self) -> bool {
        println!(
            "== coverage: cargo-llvm-cov over the Rust tests; its share is a report, not a gate"
        );
        if !run::have_cargo("llvm-cov") {
            return self.no_coverage(NO_LLVM_COV);
        }
        let lcov = self.scratch.join("lcov.info");
        let text = capture_to(&[
            "cargo",
            "llvm-cov",
            "--workspace",
            "--all-targets",
            "--lcov",
            "--output-path",
            lcov.to_str().unwrap_or("lcov.info"),
            "--color",
            "never",
        ]);
        if text.is_none() {
            return self.no_coverage("cargo-llvm-cov failed");
        }
        let Ok(data) = fs::read_to_string(&lcov) else {
            return self.no_coverage("cargo-llvm-cov left no report to read");
        };
        let root = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let lines = coverage_lines(&data, &root);
        for line in &lines {
            println!("{line}");
        }
        if let Some(share) = lines.last() {
            let share = share
                .strip_prefix("coverage: ")
                .unwrap_or(share)
                .split(" (")
                .next()
                .unwrap_or(share);
            self.coverage = format!("coverage {share}; ");
        }
        self.case("check.sh", "coverage", "passed");
        true
    }

    /// Says why coverage was not measured, and fails the step.
    fn no_coverage(&mut self, why: &str) -> bool {
        println!("   coverage not measured: {why}");
        self.case("check.sh", "coverage", "failed");
        self.coverage = why.to_owned();
        false
    }

    /// Runs the mutation check; gives whether every mutant was caught.
    fn mutation(&mut self) -> bool {
        println!("== mutation: cargo-mutants over the Rust lines changed since origin/main");
        if !run::have_cargo("mutants") {
            println!("   mutation not run: {NO_MUTANTS}");
            self.case("check.sh", "mutation", "failed");
            self.mutation = String::from(NO_MUTANTS);
            return false;
        }
        // A branch that is not there makes git fail, with words that are
        // no commit: only what a merge base that was found says counts.
        let base = base_of(&|branch| {
            capture_to(&["git", "merge-base", "HEAD", branch]).unwrap_or_default()
        });
        let Some(base) = base else {
            eprintln!("   skipped: no origin/main and no main branch to compare with");
            self.case("check.sh", "mutation", "skipped");
            self.mutation = String::from("mutation skipped, no main branch");
            return true;
        };
        let base = base.as_str();
        let diff = self.scratch.join("change.diff");
        let Ok(file) = fs::File::create(&diff) else {
            self.mutation = String::from("no Rust lines changed");
            return true;
        };
        // The tooling crate is the checker itself; a second checker would be
        // needed to mutate it, so the mutation check covers the product's Rust
        // code only.
        let _git = run::command("git")
            .args(["diff", base, "--", "*.rs", ":(exclude)crates/xtask/*"])
            .stdout(file)
            .status();
        let empty = fs::metadata(&diff)
            .map(|meta| meta.len() == 0)
            .unwrap_or(true);
        if empty {
            self.mutation = String::from("no Rust lines changed");
            return true;
        }
        let (status, text) = capture(&[
            "cargo",
            "mutants",
            "--in-diff",
            diff.to_str().unwrap_or("change.diff"),
            "--output",
            self.scratch.to_str().unwrap_or("."),
            "--colors",
            "never",
        ]);
        for line in text.lines() {
            println!("{line}");
        }
        if status.success() {
            self.mutation = if text.contains("No mutants") {
                String::from("no mutants in the changed lines")
            } else {
                String::from("every mutant caught")
            };
            self.case("check.sh", "mutation", "passed");
            true
        } else {
            self.case("check.sh", "mutation", "failed");
            self.mutation = String::from("a mutant survived or timed out");
            false
        }
    }

    /// Adds a case with its seconds set to zero.
    fn case(&mut self, name: &str, result: &str, message: &str) {
        self.cases.push(Case {
            suite: String::from("check.sh"),
            name: name.to_owned(),
            result: result.to_owned(),
            seconds: String::from("0"),
            message: message.to_owned(),
        });
    }

    /// Adds the cases' counts to the run's totals.
    fn count(&mut self, cases: &[Case]) {
        for case in cases {
            if case.result == "failed" {
                self.failed += 1;
            } else {
                self.passed += 1;
            }
        }
    }

    /// Prints the record line for the run.
    fn record(&self, message: &str) {
        println!(
            "record: {}, {}, commit {}, tree {}, {message}",
            self.facts.when, self.facts.machine, self.facts.commit, self.facts.tree
        );
    }

    /// Writes the run's JUnit record and prints where it went.
    fn finish(&self) {
        let store = store(&self.facts);
        drop(fs::create_dir_all(&store));
        let stamp = self.facts.when.replace(['-', ':'], "");
        let file = store.join(format!("{stamp}-{}.xml", self.facts.commit));
        let xml = record::xml(&self.cases, &self.facts);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        if let Ok(mut handle) = options.open(&file) {
            drop(handle.write_all(xml.as_bytes()));
            println!("record file: {}", file.display());
        }
        drop(fs::remove_dir_all(&self.scratch));
    }
}

/// Why the mutation check did not run, where the tool is missing.
const NO_MUTANTS: &str = "cargo-mutants is not installed; `cargo xtask setup` installs it";

/// Why coverage was not measured, where the tool is missing.
const NO_LLVM_COV: &str = "cargo-llvm-cov is not installed; `cargo xtask setup` installs it";

/// The branches the changed lines are measured from, the first that is
/// there: the remote's `main` as last fetched, then the local `main`,
/// which is often behind it.
const BASES: [&str; 2] = ["origin/main", "main"];

/// The commit the mutation check compares with: the merge base of `HEAD`
/// with the first of [`BASES`] that has one. `merge_base` answers what
/// `git merge-base HEAD BRANCH` says, which is empty for a branch that is
/// not there.
fn base_of(merge_base: &dyn Fn(&str) -> String) -> Option<String> {
    BASES
        .iter()
        .map(|branch| merge_base(branch).trim().to_owned())
        .find(|base| !base.is_empty())
}

/// The run's facts: when, the machine, the commit, and whether the tree is
/// clean.
fn facts() -> Facts {
    let when = humantime::format_rfc3339_seconds(SystemTime::now()).to_string();
    let system = Machine::this().name();
    let commit = capture(&["git", "rev-parse", "--short", "HEAD"]).1;
    let porcelain = capture(&["git", "status", "--porcelain"]).1;
    Facts {
        when: when.trim().to_owned(),
        machine: system.to_owned(),
        commit: commit.trim().to_owned(),
        tree: if porcelain.trim().is_empty() {
            String::from("clean")
        } else {
            String::from("changed")
        },
    }
}

/// The store the records go under, beside the main checkout.
fn store(facts: &Facts) -> PathBuf {
    if let Ok(dir) = env::var("THREAD_FLOW_RECORDS") {
        return PathBuf::from(dir).join(facts.when.split('T').next().unwrap_or(""));
    }
    let common = capture(&["git", "rev-parse", "--git-common-dir"]).1;
    let main = Path::new(common.trim()).parent().unwrap_or(Path::new("."));
    main.join("../records/thread-flow")
        .join(facts.when.split('T').next().unwrap_or(""))
}

/// A unique folder for this run's scratch files.
fn scratch() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_nanos())
        .unwrap_or(0);
    let dir = env::temp_dir().join(format!("xtask-{}-{nanos}", std::process::id()));
    drop(fs::create_dir_all(&dir));
    dir
}

/// Runs this program with `args` and captures its output.
fn run_self(args: &[&str]) -> std::io::Result<(std::process::ExitStatus, String)> {
    let exe = env::current_exe()?;
    let output = Command::new(exe).args(args).output()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok((output.status, text))
}

/// Runs a command and captures its output and error together.
/// Runs a command with `CI=1`, so a baseline the tests lack fails the check
/// instead of being written: insta and vitest both write a new snapshot
/// otherwise. A command that cannot be launched is a failure, not a success
/// (finding 7): it gives [`failed_status`], never `ExitStatus::default()`.
fn capture(words: &[&str]) -> (std::process::ExitStatus, String) {
    match run::capture_in_ci(words) {
        Ok((status, text)) => (status, text),
        Err(err) => {
            eprintln!("{}: {err}", words.first().copied().unwrap_or("a command"));
            (failed_status(), String::new())
        }
    }
}

/// A status that is not success, for a command that could not be launched.
/// `ExitStatus::default()` is success, so a failed launch would otherwise
/// read as a clean run (finding 7).
fn failed_status() -> std::process::ExitStatus {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        // Wait status 1<<8: exited with code 1.
        std::process::ExitStatus::from_raw(1 << 8)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::ExitStatusExt;
        // Exit code 1.
        std::process::ExitStatus::from_raw(1)
    }
}

/// Runs a command and gives its text when it succeeded.
fn capture_to(words: &[&str]) -> Option<String> {
    let (status, text) = capture(words);
    if status.success() { Some(text) } else { None }
}

/// The name of a tool a lint line says is not installed.
fn skipped_tool(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("skipped: ")?;
    let tool = rest.split_whitespace().next()?;
    Some(tool.to_owned())
}

/// Counts the lines that start with `prefix` and take the number after it.
fn count_lines(text: &str, prefix: &str) -> u64 {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix(prefix))
        .filter_map(|rest| rest.split_whitespace().next())
        .filter_map(|number| number.parse::<u64>().ok())
        .sum()
}

/// The tooling tests git knows about.
fn tooling_tests() -> Vec<String> {
    let (_, text) = capture(&[
        "git",
        "ls-files",
        "--cached",
        "--others",
        "--exclude-standard",
        "--",
        "tests/*test_*.sh",
    ]);
    text.lines().map(str::to_owned).collect()
}

/// The coverage report's lines: each file's uncovered lines, then the share.
fn coverage_lines(lcov: &str, root: &Path) -> Vec<String> {
    let mut all: u64 = 0;
    let mut ran: u64 = 0;
    let mut file = String::new();
    let mut miss: Vec<String> = Vec::new();
    let mut first: i64 = -1;
    let mut last: i64 = -1;
    let mut run: i64 = -1;
    let mut out: Vec<String> = Vec::new();
    let root = format!("{}/", root.display().to_string().replace('\\', "/"));
    for line in lcov.lines() {
        if let Some(rest) = line.strip_prefix("SF:") {
            file = rest.replace('\\', "/");
            if file.to_lowercase().starts_with(&root.to_lowercase()) {
                file = file[root.len()..].to_owned();
            }
            miss.clear();
            first = -1;
            last = -1;
            run = -1;
        } else if let Some(rest) = line.strip_prefix("DA:") {
            let mut parts = rest.split(',');
            let number: i64 = parts.next().and_then(|text| text.parse().ok()).unwrap_or(0);
            let count: i64 = parts.next().and_then(|text| text.parse().ok()).unwrap_or(0);
            all += 1;
            if count > 0 {
                ran += 1;
                continue;
            }
            if number == last + 1 {
                last = number;
                run = first;
                continue;
            }
            if run >= 0 {
                miss.push(range(first, last));
            }
            first = number;
            last = number;
            run = number;
        } else if line.starts_with("end_of_record") {
            if run >= 0 {
                miss.push(range(first, last));
            }
            if !miss.is_empty() {
                out.push(format!("   {file}: {}", miss.join(", ")));
            }
        }
    }
    if all == 0 {
        out.push(String::from("coverage: no Rust lines measured"));
    } else {
        out.push(format!(
            "coverage: {:.1}% of lines ({ran} of {all})",
            100.0 * ran as f64 / all as f64
        ));
    }
    out
}

/// A line range as "first" or "first-last".
fn range(first: i64, last: i64) -> String {
    if first == last {
        format!("{first}")
    } else {
        format!("{first}-{last}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A git that knows the branches of `known`, each with its merge base.
    fn git(known: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> String {
        move |branch| {
            known
                .iter()
                .find(|(name, _)| *name == branch)
                .map(|(_, base)| (*base).to_owned())
                .unwrap_or_default()
        }
    }

    #[test]
    fn the_mutation_check_compares_with_the_remotes_main_before_the_local_one() {
        let base = base_of(&git(&[("main", "0ld\n"), ("origin/main", "new\n")]));
        assert_eq!(base.as_deref(), Some("new"));
    }

    #[test]
    fn with_no_remote_main_the_local_main_is_the_base() {
        let base = base_of(&git(&[("main", "0ld\n")]));
        assert_eq!(base.as_deref(), Some("0ld"));
    }

    #[test]
    fn with_neither_main_there_is_no_base() {
        assert_eq!(base_of(&git(&[])), None);
    }

    #[test]
    fn a_missing_tool_is_named_with_the_command_that_installs_it() {
        assert_eq!(
            (NO_MUTANTS, NO_LLVM_COV),
            (
                "cargo-mutants is not installed; `cargo xtask setup` installs it",
                "cargo-llvm-cov is not installed; `cargo xtask setup` installs it"
            )
        );
    }

    /// Finding 2: `--allow-skip` names the skips the run accepts, each once,
    /// and a word that follows no `--allow-skip` is not one.
    #[test]
    fn allow_skip_names_the_skips_the_run_accepts() {
        let read = |args: &[&str]| {
            allowed_skips(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(
            read(&["--fast", "--allow-skip", "app/node_modules"]),
            ["app/node_modules"]
        );
        assert_eq!(
            read(&["--allow-skip", "app/node_modules", "--allow-skip", "jscpd"]),
            ["app/node_modules", "jscpd"]
        );
        assert_eq!(read(&["--fast"]), Vec::<String>::new());
        // A trailing `--allow-skip` with nothing after it names no tool.
        assert_eq!(read(&["--allow-skip"]), Vec::<String>::new());
    }

    /// Finding 7: a command that cannot be launched must not read as success.
    #[test]
    fn a_failed_launch_is_not_success() {
        let status = failed_status();
        assert!(!status.success());
        assert_eq!(status.code(), Some(1));
    }
}
