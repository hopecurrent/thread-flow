// SPDX-License-Identifier: LicenseRef-Proprietary
//! What `cargo xtask lint` and `cargo xtask check` need beyond Rust and
//! Node, installed by one command: `cargo xtask setup [--check] [TOOL...]`.
//! Each tool and its version is written once, in [`TOOLS`]. Run again, it
//! leaves alone what is already here. `--check` installs nothing: it says,
//! one line each, what is here and what is missing, and fails when
//! something is missing.
//!
//! On macOS `shfmt` and `shellcheck` come from Homebrew, which cannot hold a
//! formula at one version: the version here is the oldest that will do, and
//! a newer one is named and left alone. `jscpd` comes from npm at exactly its
//! version, and the screens' packages from `app/package-lock.json`. The
//! check's own tools, `cargo-nextest`, `cargo-llvm-cov`, and
//! `cargo-mutants`, come from `cargo install --locked` at exactly their
//! versions. The browser the page's test opens is the one the Playwright in
//! `app/package-lock.json` asks for, fetched by that Playwright. All but the
//! first two install the same way on every system. `shfmt` and `shellcheck`
//! are the system's own packages: where xtask drives no package manager for
//! them, on Linux and Windows or on macOS without Homebrew, they are left to
//! the person, with the versions and the reason said ([`Machine::by_hand`]).
//! It asks no question, runs nothing as another user, accepts no agreement,
//! and edits no shell profile.

use crate::machine::{Machine, PackageManager};
use crate::run::{self, Failed};
use std::path::Path;

/// The usage printed when the command line is refused.
pub const USAGE: &str = "usage: cargo xtask setup [--check] \
[shfmt|shellcheck|jscpd|app/node_modules|cargo-nextest|cargo-llvm-cov|cargo-mutants|playwright-chromium]...";

/// Where a tool comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// A Homebrew formula: its version here or a newer one.
    Brew,
    /// A package installed globally by npm, at exactly its version.
    Npm,
    /// The screens' packages, as `app/package-lock.json` pins them.
    Lockfile,
    /// A cargo subcommand installed by `cargo install --locked`, at exactly
    /// its version.
    Cargo,
    /// The browser the page's test opens: the build the Playwright in
    /// `app/package-lock.json` asks for, in Playwright's own cache.
    Browser,
}

/// One thing lint needs: its name, its version, and where it comes from.
#[derive(Debug, Clone, Copy)]
struct Tool {
    /// The program's name, or the folder's.
    name: &'static str,
    /// The version it is held at; empty where the lockfile holds it.
    version: &'static str,
    /// Where it comes from.
    source: Source,
}

/// Everything this command installs, each at its one version.
const TOOLS: [Tool; 8] = [
    Tool {
        name: "shfmt",
        version: "3.15.0",
        source: Source::Brew,
    },
    Tool {
        name: "shellcheck",
        version: "0.12.0",
        source: Source::Brew,
    },
    Tool {
        name: "jscpd",
        version: "5.4.3",
        source: Source::Npm,
    },
    Tool {
        name: "app/node_modules",
        version: "",
        source: Source::Lockfile,
    },
    Tool {
        name: "cargo-nextest",
        version: "0.9.152",
        source: Source::Cargo,
    },
    Tool {
        name: "cargo-llvm-cov",
        version: "0.9.4",
        source: Source::Cargo,
    },
    Tool {
        name: "cargo-mutants",
        version: "27.1.0",
        source: Source::Cargo,
    },
    Tool {
        name: BROWSER,
        version: "",
        source: Source::Browser,
    },
];

/// The name of the browser the page's test opens, as a tool of this
/// command. It comes after `app/node_modules`, which holds the Playwright
/// that fetches it.
pub const BROWSER: &str = "playwright-chromium";

/// The words that ask the screens' Playwright about its browser, or with
/// no `--dry-run` fetch it. `--no` keeps npm from fetching a Playwright of
/// its own, or asking whether to, when the screens' packages are not here.
const PLAYWRIGHT: [&str; 8] = [
    "npm",
    "--prefix",
    "app",
    "exec",
    "--no",
    "--",
    "playwright",
    "install",
];

/// What is on this machine of one tool.
#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    /// It is here as it should be; the words say its version.
    Here(String),
    /// It is here at a version that will not do.
    Wrong(String),
    /// It is not here.
    Missing,
}

/// Whether this command installs the thing lint names as `name`.
#[must_use]
pub fn installs(name: &str) -> bool {
    TOOLS.iter().any(|tool| tool.name == name)
}

/// Installs what is missing of the tools named, or of all of them, and says
/// what is here; with `--check` it only says.
pub fn setup(args: &[String]) -> Result<(), Failed> {
    let (check, tools) = chosen(args).ok_or_else(|| Failed::new(USAGE, 2))?;
    let machine = Machine::this();
    let brew = machine.package_manager() == Some(PackageManager::Homebrew) && run::have("brew");
    let installs = |tool: &Tool| tool.source != Source::Brew || brew;
    if !check {
        for tool in tools.iter().filter(|tool| installs(tool)) {
            if !matches!(state(tool), State::Here(_)) {
                install(tool)?;
            }
        }
    }
    let (mut missing, mut left) = (Vec::new(), Vec::new());
    for tool in &tools {
        let found = state(tool);
        println!("{}", line(tool, &found));
        if !matches!(found, State::Here(_)) {
            if installs(tool) {
                missing.push(tool.name);
            } else {
                left.push(tool.name);
            }
        }
    }
    if missing.is_empty() && left.is_empty() {
        return Ok(());
    }
    Err(Failed::new(
        closing(check, &missing, &left, machine.by_hand()),
        1,
    ))
}

/// The last line when something is missing: what this command installs,
/// or with `check` would install, of the tools `missing`, and the tools
/// `left` to the person, for the reason `why`.
fn closing(check: bool, missing: &[&str], left: &[&str], why: &str) -> String {
    let mut said = Vec::new();
    if !missing.is_empty() {
        let named = missing.join(", ");
        said.push(if check {
            format!("missing: {named}; `cargo xtask setup` installs them")
        } else {
            format!("still missing after installing: {named}")
        });
    }
    if !left.is_empty() {
        said.push(format!(
            "{} {} left to you: install {} by hand, since {why}",
            left.join(", "),
            if left.len() == 1 { "is" } else { "are" },
            by_hand()
        ));
    }
    format!("setup: {}", said.join("; "))
}

/// The command line's meaning: whether it only checks, and which tools.
/// `None` when a word is neither `--check` nor a tool's name.
fn chosen(args: &[String]) -> Option<(bool, Vec<Tool>)> {
    let mut check = false;
    let mut tools = Vec::new();
    for arg in args {
        if arg == "--check" {
            check = true;
        } else {
            tools.push(*TOOLS.iter().find(|tool| tool.name == arg)?);
        }
    }
    if tools.is_empty() {
        tools = TOOLS.to_vec();
    }
    Some((check, tools))
}

/// The system's own packages this command may leave to the person, each
/// with the oldest version that will do.
fn by_hand() -> String {
    TOOLS
        .iter()
        .filter(|tool| tool.source == Source::Brew)
        .map(|tool| format!("{} {} or newer", tool.name, tool.version))
        .collect::<Vec<_>>()
        .join(" and ")
}

/// Installs one tool from where it comes from.
fn install(tool: &Tool) -> Result<(), Failed> {
    let pinned = format!("{}@{}", tool.name, tool.version);
    match tool.source {
        Source::Brew => {
            // A formula already here but too old is upgraded, never reinstalled.
            let verb = if state(tool) == State::Missing {
                "install"
            } else {
                "upgrade"
            };
            println!("setup: brew {verb} {}", tool.name);
            run::run(&["brew", verb, tool.name])
        }
        Source::Npm => {
            println!("setup: npm install --global {pinned}");
            run::run(&["npm", "install", "--global", &pinned])
        }
        Source::Lockfile => {
            println!("setup: npm ci in app/, as app/package-lock.json says");
            run::run(&["npm", "--prefix", "app", "ci", "--ignore-scripts"])
        }
        Source::Cargo => {
            println!("setup: cargo install --locked {pinned}");
            run::run(&["cargo", "install", "--locked", &pinned])
        }
        Source::Browser => {
            println!("setup: the browser the page's test opens, as the screens' Playwright asks");
            let mut words = PLAYWRIGHT.to_vec();
            words.push("chromium");
            run::run(&words)
        }
    }
}

/// Each place the screens' Playwright says its browser is kept, from what
/// its dry run says.
fn browser_places(said: &str) -> Vec<&str> {
    said.lines()
        .filter_map(|line| line.trim().strip_prefix("Install location:"))
        .map(str::trim)
        .collect()
}

/// Whether the browser the page's test opens is here: the screens'
/// Playwright names each place it keeps a part of it, and each is a folder.
fn browser() -> State {
    browser_with(Path::new("app/node_modules"), &|words| {
        run::capture(words)
            .map(|(_, text)| text)
            .unwrap_or_default()
    })
}

/// Whether the browser is here, with the screens' packages at `packages`
/// and `ask` to run a command and give what it said. With no packages there
/// is no Playwright of the screens' to ask, and nothing is asked.
fn browser_with(packages: &Path, ask: &dyn Fn(&[&str]) -> String) -> State {
    if !packages.is_dir() {
        return State::Missing;
    }
    let mut words = PLAYWRIGHT.to_vec();
    words.extend(["--dry-run", "chromium"]);
    let said = ask(&words);
    let places = browser_places(&said);
    if !places.is_empty() && places.iter().all(|place| Path::new(place).is_dir()) {
        State::Here(String::from("as the screens' Playwright asks"))
    } else {
        State::Missing
    }
}

/// What is on this machine of `tool`.
fn state(tool: &Tool) -> State {
    if tool.source == Source::Lockfile {
        return if Path::new(tool.name).is_dir() {
            State::Here(String::from("as app/package-lock.json says"))
        } else {
            State::Missing
        };
    }
    if tool.source == Source::Browser {
        return browser();
    }
    // A cargo subcommand says its version as `cargo NAME --version`.
    let words = match tool.name.strip_prefix("cargo-") {
        Some(subcommand) if tool.source == Source::Cargo => vec!["cargo", subcommand, "--version"],
        _ => vec![tool.name, "--version"],
    };
    let found = run::capture(&words)
        .ok()
        .filter(|(status, _)| status.success())
        .and_then(|(_, text)| version_in(&text));
    judge(tool, found)
}

/// Whether the version `found` of `tool` will do.
fn judge(tool: &Tool, found: Option<String>) -> State {
    let Some(found) = found else {
        return State::Missing;
    };
    let (have, want) = (numbers(&found), numbers(tool.version));
    if have == want {
        State::Here(found)
    } else if tool.source == Source::Brew && have > want {
        State::Here(format!("{found}, newer than {}", tool.version))
    } else {
        State::Wrong(found)
    }
}

/// The one line that says what is here of `tool`.
fn line(tool: &Tool, state: &State) -> String {
    match state {
        State::Here(version) => format!("setup: {} {version}", tool.name),
        State::Wrong(version) => {
            format!("setup: {} {version}, not {}", tool.name, tool.version)
        }
        State::Missing => format!("setup: {} is missing", tool.name),
    }
}

/// The first `X.Y.Z` in what a tool says of its version.
fn version_in(text: &str) -> Option<String> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map(|word| word.trim_matches('.'))
        .find(|word| word.split('.').count() == 3 && numbers(word).len() == 3)
        .map(str::to_owned)
}

/// A version's numbers, in order; a part that is no number is left out.
fn numbers(version: &str) -> Vec<u64> {
    version
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_found_in_what_each_tool_says() {
        assert_eq!(version_in("v3.15.0\n").as_deref(), Some("3.15.0"));
        assert_eq!(
            version_in(
                "ShellCheck - shell script analysis tool\nversion: 0.12.0\nlicense: GPL 3\n"
            )
            .as_deref(),
            Some("0.12.0")
        );
        assert_eq!(version_in("5.4.3").as_deref(), Some("5.4.3"));
        assert_eq!(version_in("no such thing 1.2"), None);
        assert_eq!(version_in(""), None);
    }

    #[test]
    fn the_pinned_version_is_here_and_an_older_one_is_wrong() {
        let shfmt = TOOLS[0];
        assert_eq!(
            judge(&shfmt, Some(String::from("3.15.0"))),
            State::Here(String::from("3.15.0"))
        );
        assert_eq!(
            judge(&shfmt, Some(String::from("3.9.0"))),
            State::Wrong(String::from("3.9.0"))
        );
        assert_eq!(judge(&shfmt, None), State::Missing);
    }

    #[test]
    fn a_newer_formula_will_do_and_a_newer_npm_package_will_not() {
        let (shfmt, jscpd) = (TOOLS[0], TOOLS[2]);
        assert_eq!(
            judge(&shfmt, Some(String::from("3.16.1"))),
            State::Here(String::from("3.16.1, newer than 3.15.0"))
        );
        assert_eq!(
            judge(&jscpd, Some(String::from("5.5.0"))),
            State::Wrong(String::from("5.5.0"))
        );
    }

    #[test]
    fn each_state_reads_as_one_line() {
        let jscpd = TOOLS[2];
        assert_eq!(
            line(&jscpd, &State::Here(String::from("5.4.3"))),
            "setup: jscpd 5.4.3"
        );
        assert_eq!(
            line(&jscpd, &State::Wrong(String::from("4.0.5"))),
            "setup: jscpd 4.0.5, not 5.4.3"
        );
        assert_eq!(line(&jscpd, &State::Missing), "setup: jscpd is missing");
    }

    /// What `chosen` makes of `args`: whether it checks, and the names.
    fn read(args: &[&str]) -> Option<(bool, Vec<&'static str>)> {
        let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        chosen(&args).map(|(check, tools)| (check, tools.iter().map(|tool| tool.name).collect()))
    }

    #[test]
    fn no_name_means_every_tool_and_a_name_means_that_one() {
        assert_eq!(
            read(&[]),
            Some((
                false,
                vec![
                    "shfmt",
                    "shellcheck",
                    "jscpd",
                    "app/node_modules",
                    "cargo-nextest",
                    "cargo-llvm-cov",
                    "cargo-mutants",
                    "playwright-chromium"
                ]
            ))
        );
        assert_eq!(
            read(&["cargo-mutants"]),
            Some((false, vec!["cargo-mutants"]))
        );
        assert_eq!(read(&["--check", "jscpd"]), Some((true, vec!["jscpd"])));
        assert_eq!(read(&["fly"]), None);
    }

    #[test]
    fn the_sentence_for_another_system_names_each_tool_and_its_version() {
        assert_eq!(
            by_hand(),
            "install shfmt 3.15.0, shellcheck 0.12.0, jscpd 5.4.3 with this system's own \
             package manager, run `npm --prefix app ci`, `cargo install --locked \
             cargo-nextest@0.9.152 cargo-llvm-cov@0.9.4 cargo-mutants@27.1.0`, and `npm \
             --prefix app exec -- playwright install chromium`"
        );
    }

    /// `--check` says what this command would install, and what it leaves
    /// to the person and why, so its last line is true on every system.
    #[test]
    fn the_last_line_parts_what_setup_installs_from_what_it_leaves() {
        let why = "WHY";
        assert_eq!(
            [
                closing(true, &["jscpd", "cargo-nextest"], &[], why),
                closing(true, &["jscpd"], &["shellcheck"], why),
                closing(false, &[], &["shfmt", "shellcheck"], why),
                closing(false, &["jscpd"], &[], why),
            ],
            [
                String::from(
                    "setup: missing: jscpd, cargo-nextest; `cargo xtask setup` installs them"
                ),
                String::from(
                    "setup: missing: jscpd; `cargo xtask setup` installs them; shellcheck is \
                     left to you: install shfmt 3.15.0 or newer and shellcheck 0.12.0 or newer \
                     by hand, since WHY"
                ),
                String::from(
                    "setup: shfmt, shellcheck are left to you: install shfmt 3.15.0 or newer \
                     and shellcheck 0.12.0 or newer by hand, since WHY"
                ),
                String::from("setup: still missing after installing: jscpd"),
            ]
        );
    }

    /// Each system says why its own packages are left to the person.
    #[test]
    fn each_system_says_why_its_own_packages_are_left_to_the_person() {
        let why = |os| {
            crate::machine::Machine::of(os, "x86_64")
                .map(|machine| machine.by_hand())
                .map_err(|unhandled| unhandled.to_string())
        };
        assert_eq!(
            [why("macos"), why("linux"), why("windows")],
            [
                Ok(
                    "on macOS xtask installs them with Homebrew, which is not here: \
                    https://brew.sh"
                ),
                Ok(
                    "on Linux a system package is installed as root, and xtask never runs as \
                    another user"
                ),
                Ok(
                    "on Windows the package manager, winget, installs them only once its \
                    agreements are accepted, and xtask accepts no agreement for the person"
                ),
            ]
        );
    }

    #[test]
    fn lint_is_told_what_setup_installs() {
        assert!(installs("shfmt"));
        assert!(installs("app/node_modules"));
        assert!(installs("cargo-mutants"));
        assert!(installs("cargo-llvm-cov"));
        assert!(installs("cargo-nextest"));
        assert!(installs(BROWSER));
        assert!(!installs("cargo"));
    }

    #[test]
    fn a_cargo_tool_is_here_only_at_exactly_its_version() {
        let mutants = TOOLS[6];
        assert_eq!(
            (mutants.name, mutants.source),
            ("cargo-mutants", Source::Cargo)
        );
        assert_eq!(
            judge(&mutants, version_in("cargo-mutants 27.1.0\n")),
            State::Here(String::from("27.1.0"))
        );
        assert_eq!(
            judge(&mutants, Some(String::from("27.2.0"))),
            State::Wrong(String::from("27.2.0"))
        );
        assert_eq!(
            version_in("cargo-nextest 0.9.152 (d3a3ea0f7 2026-05-07)\nrelease: 0.9.152\n")
                .as_deref(),
            Some("0.9.152")
        );
    }

    #[test]
    fn the_browsers_places_are_read_from_what_playwright_says() {
        let said = "Chrome for Testing 159.0.8154.6 (playwright chromium v1255)\n  \
                    Install location:    /cache/chromium-1255\n  Download url:        \
                    https://cdn.example/chrome.zip\n\nFFmpeg (playwright ffmpeg v1013)\n  \
                    Install location:    /cache/ffmpeg-1013\n";
        assert_eq!(
            browser_places(said),
            ["/cache/chromium-1255", "/cache/ffmpeg-1013"]
        );
        assert_eq!(
            browser_places("npm error could not determine executable"),
            [""; 0]
        );
    }

    /// With the screens' packages not here, the browser is missing and no
    /// Playwright is asked, so npm neither fetches one nor waits on a
    /// question.
    #[test]
    fn with_no_screens_packages_no_playwright_is_asked() {
        let asked = std::cell::Cell::new(false);
        let state = browser_with(Path::new("no-such-folder"), &|_| {
            asked.set(true);
            String::new()
        });
        assert_eq!((state, asked.get()), (State::Missing, false));
    }

    /// npm runs only the screens' own Playwright, never one it fetches.
    #[test]
    fn npm_is_told_to_fetch_no_playwright_of_its_own() {
        assert_eq!(&PLAYWRIGHT[..5], ["npm", "--prefix", "app", "exec", "--no"]);
    }
}
