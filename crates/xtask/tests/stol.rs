// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The stol command over a data folder that already holds the binary for
//! the pin (`WEAVE-pin`, `specs/11-weaves.md`). It reaches no network and
//! fetches nothing: the line that runs `gh` and `tar` has no test.

use std::fs;
use std::process::Command;

/// The pin's tag as `stol.pin` writes it: its first line that is no comment.
fn pin() -> &'static str {
    include_str!("../../../stol.pin")
        .lines()
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .expect("the tag's line")
}

/// The file name of the `stol` binary on this system, as `cargo xtask stol`
/// keeps it (`stol.exe` on Windows).
fn binary() -> String {
    format!("stol{}", std::env::consts::EXE_SUFFIX)
}

/// `WEAVE-pin`: a second run with the same pin fetches nothing,
/// and its last line is the binary's path.
#[test]
fn a_binary_already_kept_for_the_pin_is_left_alone_and_its_path_is_the_last_line() {
    let data = std::env::temp_dir().join(format!("xtask-stol-kept-{}", std::process::id()));
    // A folder left from an earlier run goes first; none is no failure.
    drop(fs::remove_dir_all(&data));
    let folder = data.join("stol").join(pin());
    fs::create_dir_all(&folder).expect("the binary's folder");
    fs::write(folder.join(binary()), b"kept").expect("a binary");

    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["stol", "--data"])
        .arg(&data)
        // With no program to find, a fetch would fail.
        .env("PATH", "")
        .output()
        .expect("the binary runs");
    let kept = fs::read(folder.join(binary())).expect("the binary is still there");
    let left: Vec<_> = fs::read_dir(data.join("stol"))
        .expect("the folder of binaries")
        .collect();
    fs::remove_dir_all(&data).expect("the data folder goes");

    assert_eq!(
        String::from_utf8_lossy(&output.stdout)
            .replace(&data.display().to_string(), "DATA")
            .replace(pin(), "PIN"),
        format!(
            "== stol at PIN\n   already here\n{}\n",
            std::path::Path::new("DATA")
                .join("stol")
                .join("PIN")
                .join(binary())
                .display()
        )
    );
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(kept, b"kept");
    assert_eq!(left.len(), 1);
}
