// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! A command made runnable (`thread_flow_system::mark_runnable`;
//! `design/seams/system.md`, "What it offers"): a file whose name holds no
//! dot is a command `stol` runs, and the system marks it so; a file whose
//! name holds a dot is data, and is left as it was.

mod common;

use common::Scratch;
use thread_flow_system::mark_runnable;

#[test]
fn a_command_is_made_runnable_and_data_is_left_as_it_was() {
    let scratch = Scratch::new("mark-runnable");
    let command = scratch.join("read-issue");
    let data = scratch.join("ask-model.json");
    std::fs::write(&command, b"#!/bin/sh\n").expect("the command is written");
    std::fs::write(&data, b"{}").expect("the data is written");

    mark_runnable(&command).expect("the command is made runnable");
    mark_runnable(&data).expect("the data is left as it was");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |path: &std::path::Path| {
            std::fs::metadata(path)
                .expect("the file is there")
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode(&command), 0o755, "the command runs");
        // A mode set before the call, so the answer does not depend on the
        // account's mask.
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o644))
            .expect("the data's mode is set");
        mark_runnable(&data).expect("the data is left as it was");
        assert_eq!(mode(&data), 0o644, "the data is not a command");
    }
}
