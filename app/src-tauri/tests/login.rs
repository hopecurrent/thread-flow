// SPDX-License-Identifier: LicenseRef-Proprietary
#![cfg(unix)]
#![allow(
    clippy::expect_used,
    reason = "a test fails loudly with expect; this crate is test code, not shipped source (ADR 0016)"
)]
//! The `PATH` the shell takes from the person's login shell. Each test's
//! login shell is a script of its own, never the one of whoever runs it.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use thread_flow_shell_lib::login::path_for;

const FROM_FINDER: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
const LIMIT: Duration = Duration::from_secs(10);

/// A login shell whose start-up file is `startup`, and which then runs the
/// words after `-ilc` as any shell does.
fn login_shell(test: &str, startup: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("thread-flow-login-{test}-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("a folder");
    let file = dir.join("shell");
    fs::write(
        &file,
        format!("#!/bin/sh\n[ \"$1\" = -ilc ] || exit 9\n{startup}\neval \"$2\"\n"),
    )
    .expect("the shell");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).expect("its mode");
    file
}

#[test]
fn an_app_from_finder_takes_the_login_shells_path() {
    let shell = login_shell(
        "takes",
        "echo 'Welcome back.'; PATH=/opt/tools/bin:$PATH; export PATH",
    );
    assert_eq!(
        path_for(Some(FROM_FINDER), Some(&shell), LIMIT),
        Some(format!(
            "/opt/tools/bin:{}",
            std::env::var("PATH").expect("a PATH")
        ))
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
    let shell = login_shell("hangs", "exec sleep 30");
    let started = Instant::now();
    let path = path_for(Some(FROM_FINDER), Some(&shell), Duration::from_millis(300));
    assert!(
        path.is_none() && started.elapsed() < Duration::from_secs(10),
        "{path:?} after {:?}",
        started.elapsed()
    );
}

#[test]
fn no_login_shell_changes_nothing() {
    assert_eq!(path_for(Some(FROM_FINDER), None, LIMIT), None);
}
