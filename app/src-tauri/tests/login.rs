// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    reason = "a test fails loudly with expect; this crate is test code, not shipped source (ADR 0016)"
)]
//! The `PATH` the shell takes from the person's login shell. This is about a
//! Mac: an app started from the Finder is handed launchd's bare `PATH`, and
//! only a Mac's shell takes the person's own (`one_system::take_the_persons_path`).
//! What decides it is the same code on every system, so it is run here on
//! every system. Each test's login shell is a script of its own, made a
//! program by the test kit, never the one of whoever runs it, and each sets
//! its `PATH` whole, so what it says is the same on every system.

use std::path::PathBuf;
use std::time::{Duration, Instant};
use thread_flow_shell_lib::login::path_for;
use thread_flow_testkit::program::{gone, program, word};

const FROM_FINDER: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
const LIMIT: Duration = Duration::from_secs(10);

/// A login shell whose start-up file is `startup`, and which then runs the
/// words after `-ilc` as any shell does.
fn login_shell(test: &str, startup: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("thread-flow-login-{test}-{}", std::process::id()));
    program(
        dir.join("shell"),
        &format!("[ \"$1\" = -ilc ] || exit 9\n{startup}\neval \"$2\"\n"),
    )
}

#[test]
fn an_app_from_finder_takes_the_login_shells_path() {
    let shell = login_shell(
        "takes",
        "echo 'Welcome back.'; PATH=/opt/tools/bin:/usr/bin:/bin; export PATH",
    );
    assert_eq!(
        path_for(Some(FROM_FINDER), Some(&shell), LIMIT),
        Some(String::from("/opt/tools/bin:/usr/bin:/bin"))
    );
}

#[test]
fn an_app_started_with_a_path_of_its_own_keeps_it() {
    let shell = login_shell("keeps", "PATH=/opt/tools/bin:$PATH");
    assert_eq!(
        path_for(Some("/opt/homebrew/bin:/usr/bin:/bin"), Some(&shell), LIMIT),
        None
    );
}

/// The app starts again with the path it is given, so the bare one would
/// start it for ever.
#[test]
fn a_login_shell_with_the_same_bare_path_changes_nothing() {
    let shell = login_shell("bare", &format!("PATH={FROM_FINDER}"));
    assert_eq!(path_for(Some(FROM_FINDER), Some(&shell), LIMIT), None);
}

#[test]
fn a_login_shell_that_fails_changes_nothing() {
    let shell = login_shell("fails", "exit 1");
    assert_eq!(path_for(Some(FROM_FINDER), Some(&shell), LIMIT), None);
}

#[test]
fn a_login_shell_that_never_ends_is_left_after_the_limit() {
    let shell = login_shell("hangs", "exec sleep 3");
    let started = Instant::now();
    let path = path_for(Some(FROM_FINDER), Some(&shell), Duration::from_millis(300));
    assert!(
        path.is_none() && started.elapsed() < Duration::from_secs(10),
        "{path:?} after {:?}",
        started.elapsed()
    );
}

/// A login shell left at the limit is ended with what its start-up file
/// started: nothing of it is left running.
#[test]
fn what_a_login_shell_left_at_the_limit_started_ends_with_it() {
    let left = std::env::temp_dir().join(format!("thread-flow-login-left-{}", std::process::id()));
    let shell = login_shell(
        "starts",
        &format!("sleep 30 & echo $! > {}\nwait", word(&left)),
    );
    let path = path_for(Some(FROM_FINDER), Some(&shell), Duration::from_secs(3));
    let started = std::fs::read_to_string(&left).expect("the start-up file said what it started");
    assert!(path.is_none() && gone(&started), "{path:?}, {started}");
}

#[test]
fn no_login_shell_changes_nothing() {
    assert_eq!(path_for(Some(FROM_FINDER), None, LIMIT), None);
}
