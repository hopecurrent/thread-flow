// SPDX-License-Identifier: LicenseRef-Proprietary
//! The shell's entry point. Everything is in the library, so the tests drive
//! what the app runs; the library sets up the log the core writes. The shell
//! is built for macOS, Linux and Windows alone (`one_system`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    thread_flow_shell_lib::run()
}
