// SPDX-License-Identifier: LicenseRef-Proprietary
//! Every check that holds the code to this repo's standards:
//! `cargo xtask lint [--fix]`. Cheapest first; it stops at the first check
//! that finds anything. A tool that is missing is skipped and named.

use crate::run::{self, Failed};
use std::fs;
use std::path::Path;

/// Checks the tree, or with `--fix` lets the formatters rewrite what they own
/// first.
pub fn lint(args: &[String]) -> Result<(), Failed> {
    let fix = args.iter().any(|arg| arg == "--fix");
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
        skipped("shfmt", "pip install shfmt-py");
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
        skipped("shellcheck", "pip install shellcheck-py");
    }

    step("TypeScript: tsc, prettier, eslint (Google's TypeScript guide)");
    if !Path::new("app/package.json").exists() {
        nothing();
    } else if !run::have("npm") {
        skipped("npm", "https://nodejs.org");
    } else if !Path::new("app/node_modules").is_dir() {
        skipped("app/node_modules", "npm --prefix app install");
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
        let mut words = vec!["jscpd", "--config", ".jscpd.json"];
        words.extend(sh.iter().map(String::as_str));
        words.extend(rs.iter().map(String::as_str));
        words.extend(ts.iter().map(String::as_str));
        run::run(&words)?;
    } else {
        skipped("jscpd", "npm install --global jscpd");
    }

    step("Rust: rustfmt, clippy, cargo-semver-checks (Google's Rust guide)");
    if !run::have("cargo") {
        skipped("cargo", "https://rustup.rs");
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
                "cargo-semver-checks",
                "cargo install cargo-semver-checks --locked",
            );
        }
    }

    println!("lint: all clean");
    Ok(())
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

/// Prints a skipped tool's name and what installs it.
fn skipped(tool: &str, install: &str) {
    eprintln!("   skipped: {tool} is not installed; {install}");
}

/// Prints that this tree has nothing of a kind yet.
fn nothing() {
    println!("   none in this tree yet");
}
